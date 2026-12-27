//! CLI redistribution contract: publisher proofs survive offline, pinned HTTP hops.
use omnipotent_sync::{SignedIndex, decode, hex, inventory::SignedInventory, sha256};
use ring::{
    rand::SystemRandom,
    signature::{Ed25519KeyPair, KeyPair},
};
use std::{
    collections::BTreeMap,
    fs,
    io::{BufRead, BufReader, Write},
    net::{SocketAddr, TcpListener, TcpStream},
    path::Path,
    process::{Command, Output},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

fn pack(dir: &Path, args: &[&str], success: bool) -> Output {
    let output = Command::new(env!("CARGO_BIN_EXE_omnipotent-pack"))
        .arg("registry")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert_eq!(
        output.status.success(),
        success,
        "{args:?}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    output
}

fn key(dir: &Path, name: &str) -> String {
    let secret = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
    let pair = Ed25519KeyPair::from_pkcs8(secret.as_ref()).unwrap();
    fs::write(dir.join(name), secret.as_ref()).unwrap();
    hex(pair.public_key().as_ref())
}

// A tiny native PMTiles input, wrapped by the actual stage command.
fn stage(dir: &Path, root: &str, value: u8) -> (String, Vec<u8>) {
    let mut bytes = vec![0; 512];
    bytes[..8].copy_from_slice(b"PMTiles\x03");
    for (i, n) in [127u64, 5, 132, 2, 134, 0, 134, 378]
        .into_iter()
        .enumerate()
    {
        bytes[8 + i * 8..16 + i * 8].copy_from_slice(&n.to_le_bytes());
    }
    bytes[97..102].copy_from_slice(&[1, 1, 1, 0, 1]);
    bytes[127..132].copy_from_slice(&[1, 0, 1, 1, 1]);
    bytes[132..134].copy_from_slice(b"{}");
    bytes[134..].fill(value);
    fs::write(dir.join("map.pmtiles"), bytes).unwrap();
    pack(
        dir,
        &[
            "stage",
            "--root",
            root,
            "--key",
            "publisher.der",
            "--input",
            "map.pmtiles",
            "--id",
            "city",
        ],
        true,
    );
    let index: SignedIndex =
        serde_json::from_slice(&fs::read(dir.join(root).join("index.json")).unwrap()).unwrap();
    let release = &index.index.collections[0];
    let object = fs::read(dir.join(root).join(release.path().unwrap())).unwrap();
    assert_eq!(release.sha256, hex(&sha256(&object)));
    (release.sha256.clone(), object)
}

fn object_url(hash: &str) -> String {
    format!("/objects/sha256/{}/{hash}", &hash[..2])
}

fn files(root: &Path) -> BTreeMap<String, Vec<u8>> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<String, Vec<u8>>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path == root.join(".writer.lock") {
                assert_eq!(fs::metadata(&path).unwrap().len(), 0);
                continue;
            }
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                assert!(path.is_file());
                out.insert(
                    path.strip_prefix(root)
                        .unwrap()
                        .to_str()
                        .unwrap()
                        .replace('\\', "/"),
                    fs::read(path).unwrap(),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

/// Snapshot server with explicit wake-and-join teardown, never an expected-count
/// accept loop: even a rejected sync or unexpected extra GET cannot strand it.
struct Server {
    addr: SocketAddr,
    stop: Arc<AtomicBool>,
    requests: Arc<Mutex<Vec<String>>>,
    thread: Option<JoinHandle<()>>,
}
impl Server {
    fn new(root: &Path) -> Self {
        let routes = files(root);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let requests = Arc::new(Mutex::new(Vec::new()));
        let stopping = stop.clone();
        let received = requests.clone();
        let thread = thread::spawn(move || {
            loop {
                let (mut stream, _) = listener.accept().unwrap();
                if stopping.load(Ordering::SeqCst) {
                    break;
                }
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                stream
                    .set_write_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut reader = BufReader::new(&stream);
                let mut first = String::new();
                reader.read_line(&mut first).unwrap();
                let path = first.split_whitespace().nth(1).unwrap().to_owned();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap() == 0 || line == "\r\n" {
                        break;
                    }
                }
                received.lock().unwrap().push(path.clone());
                let body = routes.get(path.trim_start_matches('/'));
                let (status, bytes) =
                    body.map_or(("404 Not Found", &[][..]), |b| ("200 OK", b.as_slice()));
                // A rejecting client may close without consuming a response.
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    bytes.len()
                )
                .and_then(|()| stream.write_all(bytes));
            }
        });
        Self {
            addr,
            stop,
            requests,
            thread: Some(thread),
        }
    }
    fn url(&self) -> String {
        format!("http://{}", self.addr)
    }
    fn requests(&self) -> Vec<String> {
        self.requests.lock().unwrap().clone()
    }
    fn downloads(&self, hash: &str) -> usize {
        self.requests()
            .iter()
            .filter(|p| **p == object_url(hash))
            .count()
    }
}
impl Drop for Server {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = TcpStream::connect(self.addr);
        let result = self.thread.take().unwrap().join();
        if !thread::panicking() {
            result.unwrap();
        }
    }
}

fn sync(dir: &Path, store: &str, nodes: &[(&Server, &str)], publisher: &str, success: bool) {
    let nodes: Vec<_> = nodes.iter().map(|(server, distributor)| serde_json::json!({"url":server.url(), "distributor":distributor})).collect();
    let config = serde_json::json!({
        "indexes": [], "nodes": nodes,
        "subscriptions": [{"publisher":publisher,"id":"city","pinned":null}]
    });
    fs::write(dir.join("watch.json"), serde_json::to_vec(&config).unwrap()).unwrap();
    pack(
        dir,
        &[
            "sync",
            "--config",
            "watch.json",
            "--store",
            store,
            "--apply",
        ],
        success,
    );
}

fn mirror(dir: &Path, store: &str, root: &str, key: &str) {
    pack(
        dir,
        &["mirror", "--store", store, "--root", root, "--key", key],
        true,
    );
}

fn inventory(root: &Path, distributor: &str) -> SignedInventory {
    let bytes = fs::read(root.join("inventory.json")).unwrap();
    SignedInventory::verify(&bytes, &decode(distributor).unwrap()).unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn assert_public(root: &Path, distributor: &str, publisher: &str, object: Option<(&str, &[u8])>) {
    let signed = inventory(root, distributor);
    let verified = SignedInventory::verify(
        &fs::read(root.join("inventory.json")).unwrap(),
        &decode(distributor).unwrap(),
    )
    .unwrap();
    let mut expected = BTreeMap::new();
    expected.insert(
        "inventory.json".into(),
        fs::read(root.join("inventory.json")).unwrap(),
    );
    if let Some((hash, bytes)) = object {
        assert_eq!(signed.inventory.statements.len(), 1);
        let proof = verified
            .verify_release(0, &decode(publisher).unwrap())
            .unwrap();
        assert_eq!(proof.release.sha256, hash);
        expected.insert(proof.release.path().unwrap(), bytes.to_vec());
    } else {
        assert!(signed.inventory.statements.is_empty());
    }
    // Exact allowlist derived from verified proofs: no keys, index, partials,
    // unverified store files, or transport-specific upstream metadata.
    assert_eq!(files(root), expected);
}

#[test]
fn publisher_to_node_to_node_offline_and_cycle_are_idempotent() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let publisher = key(dir, "publisher.der");
    let b = key(dir, "b.der");
    let c = key(dir, "c.der");
    let (hash, bytes) = stage(dir, "origin", 10);
    let origin_inventory = inventory(&dir.join("origin"), &publisher);
    assert_eq!(origin_inventory.inventory.statements.len(), 1);
    let staged = fs::read(dir.join("origin/inventory.json")).unwrap();
    stage(dir, "origin", 10);
    assert_eq!(fs::read(dir.join("origin/inventory.json")).unwrap(), staged);
    {
        let origin = Server::new(&dir.join("origin"));
        sync(dir, "b-store", &[(&origin, &publisher)], &publisher, true);
        assert_eq!(origin.requests(), ["/inventory.json", &object_url(&hash)]);
    } // A is now offline; no live origin server remains.
    assert_eq!(fs::read(dir.join("b-store").join(&hash)).unwrap(), bytes);
    mirror(dir, "b-store", "b-public", "b.der");
    assert_public(&dir.join("b-public"), &b, &publisher, Some((&hash, &bytes)));
    assert_eq!(
        inventory(&dir.join("b-public"), &b).inventory.statements,
        origin_inventory.inventory.statements
    );
    let b_before = files(&dir.join("b-public"));
    mirror(dir, "b-store", "b-public", "b.der");
    assert_eq!(files(&dir.join("b-public")), b_before);
    {
        let node_b = Server::new(&dir.join("b-public"));
        sync(dir, "c-store", &[(&node_b, &b)], &publisher, true);
        assert_eq!(node_b.downloads(&hash), 1);
    }
    assert_eq!(fs::read(dir.join("c-store").join(&hash)).unwrap(), bytes);
    mirror(dir, "c-store", "c-public", "c.der");
    assert_public(&dir.join("c-public"), &c, &publisher, Some((&hash, &bytes)));
    let node_c = Server::new(&dir.join("c-public"));
    sync(dir, "b-store", &[(&node_c, &c)], &publisher, true);
    sync(dir, "b-store", &[(&node_c, &c)], &publisher, true);
    assert_eq!(node_c.requests(), ["/inventory.json", "/inventory.json"]);
    mirror(dir, "b-store", "b-public", "b.der");
    assert_eq!(files(&dir.join("b-public")), b_before);
}

#[test]
fn duplicate_peers_download_one_object() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let publisher = key(dir, "publisher.der");
    let b = key(dir, "b.der");
    let c = key(dir, "c.der");
    let (hash, bytes) = stage(dir, "origin", 20);
    {
        let origin = Server::new(&dir.join("origin"));
        sync(dir, "seed", &[(&origin, &publisher)], &publisher, true);
    }
    mirror(dir, "seed", "b-public", "b.der");
    mirror(dir, "seed", "c-public", "c.der");
    let node_b = Server::new(&dir.join("b-public"));
    let node_c = Server::new(&dir.join("c-public"));
    let peers = [(&node_b, b.as_str()), (&node_c, c.as_str())];
    sync(dir, "receiver", &peers, &publisher, true);
    assert_eq!(node_b.downloads(&hash) + node_c.downloads(&hash), 1);
    assert!(node_b.requests().contains(&"/inventory.json".into()));
    assert!(node_c.requests().contains(&"/inventory.json".into()));
    assert_eq!(fs::read(dir.join("receiver").join(&hash)).unwrap(), bytes);
    sync(dir, "receiver", &peers, &publisher, true);
    assert_eq!(node_b.downloads(&hash) + node_c.downloads(&hash), 1);
}

#[test]
fn distributor_and_publisher_pins_reject_before_download() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let publisher = key(dir, "publisher.der");
    let wrong = key(dir, "wrong.der");
    let (hash, _) = stage(dir, "origin", 30);
    let origin = Server::new(&dir.join("origin"));
    sync(dir, "wrong-node", &[(&origin, &wrong)], &publisher, false);
    sync(
        dir,
        "wrong-publisher",
        &[(&origin, &publisher)],
        &wrong,
        false,
    );
    assert_eq!(origin.requests(), ["/inventory.json", "/inventory.json"]);
    for store in ["wrong-node", "wrong-publisher"] {
        assert!(!dir.join(store).join(&hash).exists());
        mirror(dir, store, &format!("{store}-public"), "wrong.der");
        assert_public(
            &dir.join(format!("{store}-public")),
            &wrong,
            &publisher,
            None,
        );
    }
}

#[test]
fn conflicting_publisher_generation_is_rejected_without_installing() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let publisher = key(dir, "publisher.der");
    let node = key(dir, "node.der");
    // Independent publisher roots each emit generation one under the same key.
    let (first, _) = stage(dir, "first", 40);
    let (second, _) = stage(dir, "second", 41);
    let a = inventory(&dir.join("first"), &publisher);
    let b = inventory(&dir.join("second"), &publisher);
    assert_eq!(
        a.inventory.statements[0].statement.release.generation,
        b.inventory.statements[0].statement.release.generation
    );
    assert_ne!(first, second);
    let other_node = key(dir, "other-node.der");
    {
        let one = Server::new(&dir.join("first"));
        let two = Server::new(&dir.join("second"));
        sync(dir, "first-seed", &[(&one, &publisher)], &publisher, true);
        sync(dir, "second-seed", &[(&two, &publisher)], &publisher, true);
    }
    mirror(dir, "first-seed", "first-peer", "node.der");
    mirror(dir, "second-seed", "second-peer", "other-node.der");
    // Distinct distributors isolate publisher equivocation from node sequence
    // equivocation: both inventory signatures and node pins are valid.
    let one = Server::new(&dir.join("first-peer"));
    let two = Server::new(&dir.join("second-peer"));
    sync(
        dir,
        "receiver",
        &[(&one, &node), (&two, &other_node)],
        &publisher,
        false,
    );
    assert_eq!(one.downloads(&first) + two.downloads(&second), 0);
    assert!(!dir.join("receiver").join(first).exists());
    assert!(!dir.join("receiver").join(second).exists());
    mirror(dir, "receiver", "public", "node.der");
    assert_public(&dir.join("public"), &node, &publisher, None);
}

#[test]
fn mirror_does_not_advertise_incomplete_tampered_or_unverified_local_data() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let publisher = key(dir, "publisher.der");
    let node = key(dir, "node.der");
    let (hash, bytes) = stage(dir, "origin", 50);
    {
        let origin = Server::new(&dir.join("origin"));
        for store in ["truncated", "tampered", "missing"] {
            sync(dir, store, &[(&origin, &publisher)], &publisher, true);
        }
    }
    // A failed refresh must not replace an independently verified public snapshot
    // or publish a corrupt copy into a fresh root.
    for store in ["truncated", "tampered", "missing"] {
        let root = format!("{store}-public");
        mirror(dir, store, &root, "node.der");
        assert_public(&dir.join(&root), &node, &publisher, Some((&hash, &bytes)));
        let before = files(&dir.join(&root));
        let path = dir.join(store).join(&hash);
        match store {
            "truncated" => fs::write(&path, &bytes[..bytes.len() / 2]).unwrap(),
            "tampered" => {
                let mut corrupt = bytes.clone();
                *corrupt.last_mut().unwrap() ^= 1;
                fs::write(&path, corrupt).unwrap();
            }
            "missing" => fs::remove_file(&path).unwrap(),
            _ => unreachable!(),
        }
        fs::write(dir.join(store).join(format!("{hash}.part")), &bytes).unwrap();
        fs::write(dir.join(store).join("unverified"), &bytes).unwrap();
        for target in [&root, &format!("{root}-fresh")] {
            pack(
                dir,
                &[
                    "mirror", "--store", store, "--root", target, "--key", "node.der",
                ],
                false,
            );
        }
        assert_eq!(files(&dir.join(&root)), before);
        assert!(files(&dir.join(format!("{root}-fresh"))).is_empty());
    }
    // Correctly hashed full bytes without a verified, active retained proof are
    // not publishable either, even when placed at the normal object location.
    fs::create_dir(dir.join("unverified-store")).unwrap();
    fs::write(dir.join("unverified-store").join(&hash), &bytes).unwrap();
    mirror(dir, "unverified-store", "unverified-public", "node.der");
    assert_public(&dir.join("unverified-public"), &node, &publisher, None);
}
