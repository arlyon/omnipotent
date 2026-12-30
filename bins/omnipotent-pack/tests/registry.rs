use omnipotent_format::{
    Article, DocumentId, Provenance, ResourceId, ResourceKey, SourceId, Text, bundle,
    package::PassageRef, v1,
};
use omnipotent_pack::grouped::Reader;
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
use zerocopy::IntoBytes;

#[test]
fn grouped_preview_stages_and_installs_from_a_separate_prefix() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let samples: Vec<_> = (0..256)
        .map(|i| {
            format!(
                "Preview article {i}: some test content and a reference {}",
                i * 7
            )
        })
        .collect();
    let dictionary = zstd::dict::from_samples(&samples, 1024).unwrap();
    let model = format!(
        "{}@{}",
        omnipotent_embed::MODEL,
        omnipotent_embed::MODEL_REVISION
    );
    let header = bundle::Header::new(1, 1, &model, 0, 0);
    let article = Article {
        id: ResourceId {
            source: SourceId::new("preview").unwrap(),
            key: ResourceKey::new("one").unwrap(),
        },
        title: "One".into(),
        description: None,
        abstract_text: Some(Text::plain("Sample text")),
        provenance: Provenance {
            origin_uri: None,
            language: None,
            revision: None,
            licenses: vec![],
            extra: Default::default(),
        },
        parts: vec![],
        tables: vec![],
        references: vec![],
        assets: vec![],
        links: vec![],
        extra: Default::default(),
    };
    let mut encoder = zstd::bulk::Compressor::with_dictionary(15, &dictionary).unwrap();
    encoder.include_checksum(true).unwrap();
    let frame = encoder
        .compress(&omnipotent_format::record::encode(&article).unwrap())
        .unwrap();
    let mut body = v1::Header {
        spans: 1,
        dictionary_bytes: dictionary.len().try_into().unwrap(),
        dictionary_sha256: sha256(&dictionary),
    }
    .encode()
    .to_vec();
    body.extend_from_slice(header.as_bytes());
    for n in [0u32, 1, 1] {
        // Cluster boundaries and inverse norm.
        body.extend_from_slice(&n.to_le_bytes());
    }
    let search_columns = size_of::<bundle::Vector>()
        + size_of::<bundle::Books>()
        + size_of::<bundle::Code>()
        + size_of::<bundle::Vector>()
        + size_of::<u32>();
    body.resize(
        v1::HEADER_BYTES + header.directory_len() + search_columns,
        0,
    );
    body.extend_from_slice(
        &v1::Group {
            document: DocumentId(0),
            first: 0,
            count: 1,
        }
        .encode(),
    );
    body.extend_from_slice(&0u64.to_le_bytes());
    body.extend_from_slice(&(frame.len() as u64).to_le_bytes());
    body.extend_from_slice(&frame);
    body.extend_from_slice(
        &PassageRef::new(DocumentId(0), None, 0, 11)
            .unwrap()
            .as_bytes()[4..],
    );
    body.extend_from_slice(&dictionary);
    let manifest = omnipotent_format::Manifest {
        id: "wikipedia-preview".into(),
        title: "Wikipedia preview".into(),
        description: Some("Preview of selected encyclopedia articles".into()),
        kind: "encyclopedia".into(),
        creator: None,
        provenance: article.provenance.clone(),
        tags: vec![],
        subjects: Default::default(),
        geography: Default::default(),
        search: Some(omnipotent_format::SearchRequirement {
            embedding_model: omnipotent_embed::MODEL.into(),
            revision: omnipotent_embed::MODEL_REVISION.into(),
        }),
    };
    manifest.write(&mut body).unwrap();
    let input = dir.join("preview.bin");
    fs::write(&input, &body).unwrap();
    let secret = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
    let pair = Ed25519KeyPair::from_pkcs8(secret.as_ref()).unwrap();
    let publisher = hex(pair.public_key().as_ref());
    fs::write(dir.join("signing.der"), secret.as_ref()).unwrap();
    let stage = [
        "stage",
        "--root",
        "public",
        "--key",
        "signing.der",
        "--input",
        "preview.bin",
        "--id",
        "wikipedia-preview",
    ];
    pack(dir, &stage, true);
    let signed = fs::read(dir.join("public/index.json")).unwrap();
    let verified = SignedIndex::verify(&signed, &decode(&publisher).unwrap()).unwrap();
    let release = &verified.collections[0];
    assert_eq!(release.format, "omnibin");
    assert_eq!(release.sha256, hex(&sha256(&body)));
    let summary = release.summary.as_ref().unwrap();
    assert_eq!(summary.title, manifest.title);
    assert_eq!(summary.kind, manifest.kind);
    assert_eq!(summary.description, manifest.description);
    assert_eq!(summary.provenance, manifest.provenance);
    assert_eq!(summary.search, manifest.search);
    assert!(summary.capabilities.contains("search.semantic"));
    let mut wrong_id = stage;
    wrong_id[8] = "another-id";
    pack(dir, &wrong_id, false);
    assert_eq!(fs::read(dir.join("public/index.json")).unwrap(), signed);
    let mut inconsistent = body.clone();
    let mut wrong_identity = manifest.clone();
    wrong_identity.search.as_mut().unwrap().revision = "wrong-build".into();
    wrong_identity.write(&mut inconsistent).unwrap();
    fs::write(&input, inconsistent).unwrap();
    pack(dir, &stage, false);
    assert_eq!(fs::read(dir.join("public/index.json")).unwrap(), signed);
    let mut corrupt = body.clone();
    *corrupt.last_mut().unwrap() ^= 1;
    fs::write(input, corrupt).unwrap();
    pack(dir, &stage, false);
    assert_eq!(fs::read(dir.join("public/index.json")).unwrap(), signed);

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let config = serde_json::json!({"indexes":[{"url":format!("http://{}/previews/wikipedia",listener.local_addr().unwrap()),"publisher":publisher}],"subscriptions":[{"publisher":publisher,"id":"wikipedia-preview","pinned":null}]});
    fs::write(dir.join("watch.json"), config.to_string()).unwrap();
    let object_path = release.path().unwrap();
    let server = thread::spawn(move || {
        for (path, bytes) in [
            ("index.json", signed.as_slice()),
            (object_path.as_str(), body.as_slice()),
        ] {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let requests = BufReader::new(&mut stream)
                .lines()
                .map(Result::unwrap)
                .take_while(|line| !line.is_empty())
                .collect::<Vec<_>>();
            assert!(requests[0].starts_with(&format!("GET /previews/wikipedia/{path} HTTP/1.1")));
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                bytes.len()
            )
            .unwrap();
            stream.write_all(bytes).unwrap();
        }
    });
    pack(
        dir,
        &[
            "sync",
            "--config",
            "watch.json",
            "--store",
            "installed",
            "--apply",
        ],
        true,
    );
    server.join().unwrap();
    let file = fs::File::open(dir.join("installed").join(&release.sha256)).unwrap();
    let mut reader = Reader::open(file).unwrap();
    assert_eq!(reader.group(0).unwrap().document, DocumentId(0));
    assert_eq!(
        reader.article(DocumentId(0)).unwrap(),
        omnipotent_format::record::encode(&article).unwrap()
    );
}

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
    let mut wrapped =
        omnipotent_format::pmtiles::wrap("city", &bytes, bytes.len() as u64, false).unwrap();
    wrapped.extend(bytes);
    wrapped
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
    let native = &bytes[bytes.len() - 512..];
    fs::write(dir.join("map.pmtiles"), native).unwrap();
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
    let index = fs::read(dir.join("public/index.json")).unwrap();
    let signed: SignedIndex = serde_json::from_slice(&index).unwrap();
    let release = &signed.index.collections[0];
    assert_eq!(release.format, "omnibin");
    assert!(release.summary.as_ref().unwrap().search.is_none());
    assert_eq!(release.summary.as_ref().unwrap().kind, "map");
    assert_eq!(
        fs::read(dir.join("public").join(release.path().unwrap())).unwrap(),
        bytes
    );
    index
}

#[test]
fn batch_commits_one_snapshot_only_after_every_input_verifies() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let key = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
    fs::write(dir.join("key.der"), key.as_ref()).unwrap();
    let sources = dir.join("sources");
    fs::create_dir(&sources).unwrap();
    let write_map = |name: &str, value| {
        let bytes = map(value);
        fs::write(sources.join(name), &bytes[bytes.len() - 512..]).unwrap();
    };
    let batch = sources.join("batch.json");
    let args = [
        "stage",
        "--root",
        "public",
        "--key",
        "key.der",
        "--batch",
        "sources/batch.json",
    ];
    let root = dir.join("public/index.json");
    write_map("a", 1);
    fs::write(
        &batch,
        br#"[{"id":"city","input":"a"},{"id":"town","input":"b"}]"#,
    )
    .unwrap();
    pack(dir, &args, false);
    assert!(!root.exists());
    assert!(!dir.join("public/collections").exists());
    write_map("b", 2);
    pack(dir, &args, true);
    let first = fs::read(&root).unwrap();
    // The same signing material from a secret manager must produce identical bytes.
    let mut child = Command::new(env!("CARGO_BIN_EXE_omnipotent-pack"))
        .args([
            "registry",
            "stage",
            "--root",
            "streamed",
            "--key",
            "-",
            "--batch",
            "sources/batch.json",
        ])
        .current_dir(dir)
        .stdin(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(key.as_ref()).unwrap();
    assert!(child.wait().unwrap().success());
    assert_eq!(fs::read(dir.join("streamed/index.json")).unwrap(), first);
    for id in ["city", "town"] {
        assert_eq!(
            fs::read(dir.join(format!("public/collections/{id}/releases/1.json"))).unwrap(),
            first
        );
    }
    pack(dir, &args, true);
    assert_eq!(fs::read(&root).unwrap(), first);
    write_map("a", 3);
    pack(dir, &args, true);
    let second = fs::read(&root).unwrap();
    let signed: SignedIndex = serde_json::from_slice(&second).unwrap();
    assert_eq!(signed.index.sequence, 2);
    assert_eq!(signed.index.collections[0].generation, 2);
    assert_eq!(signed.index.collections[1].generation, 1);
    assert!(!dir.join("public/collections/town/releases/2.json").exists());
    fs::write(
        &batch,
        br#"[{"id":"city","input":"a"},{"id":"city","input":"b"}]"#,
    )
    .unwrap();
    pack(dir, &args, false);
    assert_eq!(fs::read(&root).unwrap(), second);
}

#[test]
fn desktop_pause_resume_cancel_and_unattended_update() {
    use omnipotent_pack::registry::desktop::Desktop;
    use omnipotent_sync::catalog::{Action, LibraryState};
    use std::{sync::mpsc, time::Instant};
    fn wait(store: &mut Desktop, done: impl Fn(&LibraryState) -> bool) -> LibraryState {
        let start = Instant::now();
        loop {
            store.finish();
            let s = store.status().unwrap();
            assert!(s.error.is_none(), "{:?}", s.error);
            if done(&s) {
                return s;
            }
            assert!(
                start.elapsed() < Duration::from_secs(8),
                "timed out waiting for {:?}",
                s.busy
            );
            thread::sleep(Duration::from_millis(5));
        }
    }
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let secret = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
    let publisher = hex(Ed25519KeyPair::from_pkcs8(secret.as_ref())
        .unwrap()
        .public_key()
        .as_ref());
    fs::write(dir.join("signing.der"), secret.as_ref()).unwrap();
    let first = map(10);
    let second = map(20);
    let one = stage(dir, &first);
    let two = stage(dir, &second);
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let size = first.len() as u64;
    let (release, gate) = mpsc::channel();
    let server = thread::spawn(move || {
        for (i, bytes) in [one.as_slice(), &first, &first, &first[128..], &two, &second]
            .into_iter()
            .enumerate()
        {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let request = BufReader::new(&stream)
                .lines()
                .map(|line| line.unwrap())
                .take_while(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join("\n")
                .to_lowercase();
            assert_eq!(request.contains("range: bytes=128-"), i == 3);
            let status = if i == 3 {
                format!(
                    "206 Partial Content\r\nContent-Range: bytes 128-{}/{size}",
                    size - 1
                )
            } else {
                "200 OK".to_owned()
            };
            write!(
                stream,
                "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                bytes.len()
            )
            .unwrap();
            if i == 1 || i == 2 {
                stream.write_all(&bytes[..128]).unwrap();
                gate.recv_timeout(Duration::from_secs(8)).unwrap();
            } else {
                stream.write_all(bytes).unwrap();
            }
        }
    });
    let root = dir.join("desktop");
    let open = || Desktop::open(root.clone(), "local").unwrap();
    let mut store = open();
    let idle = |s: &LibraryState| s.busy.is_none();
    store.start(Action::Add { url }).unwrap();
    wait(&mut store, idle);
    let download = || Action::Download {
        publisher: publisher.clone(),
        id: "city".into(),
    };
    for cancel in [true, false] {
        store.start(download()).unwrap();
        let s = wait(&mut store, |s| {
            s.transfer.as_ref().is_some_and(|t| t.bytes == 128)
        })
        .transfer
        .unwrap();
        assert_eq!(s.total, size);
        let job = s.job;
        assert!(store.start(Action::Cancel { job: job + 1 }).is_err());
        store
            .start(if cancel {
                Action::Cancel { job }
            } else {
                Action::Pause { job }
            })
            .unwrap();
        release.send(()).unwrap();
        let state = wait(&mut store, idle);
        assert_eq!(state.partial, if cancel { 0 } else { 128 });
        assert!(state.installed.is_empty());
    }
    drop(store);
    let mut store = open();
    let paused = store.status().unwrap();
    assert_eq!(paused.available[0].staged, Some(128));
    assert_eq!(paused.available[0].required, size - 128);
    store.start(download()).unwrap();
    assert_eq!(wait(&mut store, idle).installed[0].release.generation, 1);
    store
        .start(Action::AutoUpdate {
            publisher,
            id: "city".into(),
            enabled: true,
        })
        .unwrap();
    assert!(wait(&mut store, idle).installed[0].auto);
    drop(store);
    let updated = wait(&mut open(), idle);
    assert_eq!(updated.installed[0].release.generation, 2);
    assert!(updated.installed[0].auto);
    server.join().unwrap();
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
    let range = format!(
        "Content-Range: bytes 128-{}/{}\r\n",
        first.len() - 1,
        first.len()
    );
    let server = thread::spawn(move || {
        for (path, status, headers, body) in [
            ("index.json", 200, "ETag: \"a\"\r\n", one.as_slice()),
            ("index.json", 304, "", &[]),
            (first_path.as_str(), 200, "", &first),
            ("index.json", 200, "ETag: \"b\"\r\n", &two),
            (second_path.as_str(), 200, "", &second[..128]),
            ("index.json", 304, "", &[]),
            (second_path.as_str(), 206, range.as_str(), &first[128..]),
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
