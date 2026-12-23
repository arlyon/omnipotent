use omnipotent_sync::{Active, Error, SignedIndex, Subscription, Watch, decode, hex, sha256};
use ring::{
    rand::SystemRandom,
    signature::{Ed25519KeyPair, KeyPair},
};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::Path,
    process::Command,
    thread,
    time::Duration,
};

fn map(value: u8) -> Vec<u8> {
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
    bytes
}
fn pack(dir: &Path, args: &[&str], success: bool) {
    let result = Command::new(env!("CARGO_BIN_EXE_omnipotent-pack"))
        .arg("registry")
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert_eq!(
        result.status.success(),
        success,
        "{:?}: {}",
        args,
        String::from_utf8_lossy(&result.stderr)
    );
}
fn stage(dir: &Path, bytes: &[u8]) -> Vec<u8> {
    fs::write(dir.join("map.pmtiles"), bytes).unwrap();
    pack(
        dir,
        &[
            "stage",
            "--root",
            "public",
            "--key",
            "signing.der",
            "--input",
            "map.pmtiles",
            "--id",
            "city",
        ],
        true,
    );
    fs::read(dir.join("public/index.json")).unwrap()
}

#[test]
fn two_generations_over_http() {
    let dir = tempfile::tempdir().unwrap();
    let dir = dir.path();
    let secret = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
    let pair = Ed25519KeyPair::from_pkcs8(secret.as_ref()).unwrap();
    let publisher = hex(pair.public_key().as_ref());
    let pin = decode(&publisher).unwrap();
    fs::write(dir.join("signing.der"), secret.as_ref()).unwrap();
    let first = map(10);
    let second = map(20);
    let one = stage(dir, &first);
    assert_eq!(one, stage(dir, &first));
    let two = stage(dir, &second);
    assert_eq!(
        one,
        fs::read(dir.join("public/collections/city/releases/1.json")).unwrap()
    );
    let a = SignedIndex::verify(&one, &pin).unwrap();
    let b = SignedIndex::verify(&two, &pin).unwrap();
    assert_eq!(b.sequence, 2);
    assert_eq!(b.collections[0].generation, 2);
    let mut corrupt: serde_json::Value = serde_json::from_slice(&two).unwrap();
    corrupt["index"]["sequence"] = 3.into();
    assert_eq!(
        SignedIndex::verify(&serde_json::to_vec(&corrupt).unwrap(), &pin),
        Err(Error::Signature)
    );
    assert_eq!(SignedIndex::verify(&one, &[1; 32]), Err(Error::Signature));
    let mut watch = Watch::default();
    watch.update(&pin, Some((None, two.clone()))).unwrap();
    assert_eq!(
        watch.update(&pin, Some((None, one.clone()))),
        Err(Error::Rollback)
    );
    assert_eq!(watch.update(&pin, None).unwrap(), b);
    let mut sub = Subscription {
        publisher: publisher.clone(),
        id: "city".into(),
        pinned: None,
    };
    let sources = [a, b];
    assert_eq!(sub.select(&sources).unwrap().unwrap().0, 1);
    sub.pinned = Some(1);
    assert_eq!(sub.select(&sources).unwrap().unwrap().0, 0);
    sub.pinned = None;
    let scope = sub.scope().unwrap();
    let slot = |n| dir.join(format!("device/active-{}-{n}", hex(&scope)));
    let active = || {
        let mut slots = [[0; omnipotent_sync::SLOT]; 2];
        for (i, s) in slots.iter_mut().enumerate() {
            if let Ok(v) = fs::read(slot(i)) {
                s[..v.len()].copy_from_slice(&v);
            }
        }
        Active::recover(&scope, &slots).map(|v| v.generation)
    };
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let config = serde_json::json!({"indexes":[{"url":format!("http://{}",listener.local_addr().unwrap()),"publisher":publisher}],"subscriptions":[sub]});
    fs::write(dir.join("watch.json"), config.to_string()).unwrap();
    let first_path = sources[0].collections[0].path().unwrap();
    let second_path = sources[1].collections[0].path().unwrap();
    let second_hash = hex(&sha256(&second));
    let server = thread::spawn(move || {
        for (path, status, headers, body) in [
            ("index.json", 200, "ETag: \"a\"\r\n", one.as_slice()),
            ("index.json", 304, "", &[]),
            (first_path.as_str(), 200, "", &first),
            ("index.json", 200, "ETag: \"b\"\r\n", &two),
            (second_path.as_str(), 200, "", &second[..128]),
            ("index.json", 304, "", &[]),
            (
                second_path.as_str(),
                206,
                "Content-Range: bytes 128-511/512\r\n",
                &first[128..],
            ),
            ("index.json", 304, "", &[]),
            (second_path.as_str(), 200, "", &second),
            ("index.json", 304, "", &[]),
        ] {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let req = BufReader::new(&stream)
                .lines()
                .map(|l| l.unwrap())
                .take_while(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            assert!(req.starts_with(&format!("GET /{path} HTTP/1.1")), "{req}");
            if status == 304 {
                assert!(req.to_lowercase().contains("if-none-match:"));
            }
            if status == 206 {
                assert!(req.to_lowercase().contains("range: bytes=128-"));
            }
            write!(stream,"HTTP/1.1 {status} Test\r\n{headers}Content-Length: {}\r\nConnection: close\r\n\r\n",body.len()).unwrap();
            stream.write_all(body).unwrap();
        }
    });
    let mut args = vec!["sync", "--config", "watch.json", "--store", "device"];
    pack(dir, &args, true);
    assert_eq!(active(), None);
    args.push("--apply");
    pack(dir, &args, true);
    assert_eq!(active(), Some(1));
    let part = dir.join(format!("device/{second_hash}.part"));
    pack(dir, &args, false);
    assert_eq!(active(), Some(1));
    assert_eq!(fs::metadata(&part).unwrap().len(), 128);
    pack(dir, &args, false);
    assert_eq!(active(), Some(1));
    assert!(!part.exists());
    pack(dir, &args, true);
    assert_eq!(active(), Some(2));
    assert_eq!(
        fs::read(dir.join("device").join(second_hash)).unwrap(),
        map(20)
    );
    pack(dir, &args, true);
    assert_eq!(active(), Some(2));
    server.join().unwrap();
    let record = fs::read(slot(1)).unwrap();
    for cut in 0..record.len() {
        fs::write(slot(1), &record[..cut]).unwrap();
        assert_eq!(active(), Some(1));
    }
}
