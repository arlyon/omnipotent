use super::*;
use std::{io::BufRead, net::TcpListener, thread};

const COMMIT: &str = "0123456789abcdef0123456789abcdef01234567";
fn entry(path: &str, bytes: &[u8]) -> Entry {
    Entry {
        rfilename: path.into(),
        size: bytes.len() as u64,
        lfs: Some(Lfs {
            size: bytes.len() as u64,
            sha256: ring::digest::digest(&ring::digest::SHA256, bytes)
                .as_ref()
                .iter()
                .map(|b| format!("{b:02x}"))
                .collect(),
        }),
    }
}
fn options(output: Option<PathBuf>) -> Options {
    Options {
        repo: "owner/model".into(),
        revision: "main".into(),
        id: "test-model".into(),
        output,
        include: vec![],
        exclude: vec![],
        dry_run: false,
    }
}

/// Tiny local HTTP fixture; unexpected URLs fail rather than reaching the network.
fn server(routes: Vec<(String, Vec<u8>, usize)>) -> (String, thread::JoinHandle<()>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let handle = thread::spawn(move || {
        for (expected, body, length) in routes {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(std::time::Duration::from_secs(5)))
                .unwrap();
            let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
            let mut request = String::new();
            reader.read_line(&mut request).unwrap();
            assert_eq!(request.split_whitespace().nth(1).unwrap(), expected);
            loop {
                let mut line = String::new();
                reader.read_line(&mut line).unwrap();
                if line == "\r\n" {
                    break;
                }
            }
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {length}\r\nConnection: close\r\n\r\n"
            )
            .unwrap();
            stream.write_all(&body).unwrap();
        }
    });
    (origin, handle)
}
fn snapshot_json(files: &[(&str, &[u8])]) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({"sha": COMMIT, "pipeline_tag":"text-generation", "cardData":{"license":"apache-2.0"}, "siblings": files.iter().map(|(path, bytes)| {
        let entry = entry(path, bytes);
        serde_json::json!({"rfilename": path, "size": entry.size, "lfs": {"size": entry.size, "sha256": entry.lfs.unwrap().sha256}})
    }).collect::<Vec<_>>() })).unwrap()
}
fn routes(files: &[(&str, &[u8])]) -> Vec<(String, Vec<u8>, usize)> {
    let json = snapshot_json(files);
    let mut routes = vec![(
        "/api/models/owner/model/revision/main?blobs=true".into(),
        json.clone(),
        json.len(),
    )];
    let mut sorted = files.to_vec();
    sorted.sort_by_key(|(path, _)| *path);
    routes.extend(sorted.into_iter().map(|(path, bytes)| {
        (
            format!("/owner/model/resolve/{COMMIT}/{}", encode_path(path)),
            bytes.to_vec(),
            bytes.len(),
        )
    }));
    routes
}

#[test]
fn huggingface_roundtrip_is_deterministic_and_preserves_native_paths() {
    let files: &[(&str, &[u8])] = &[
        ("weights/model.gguf", b"native model bytes\0\xff"),
        ("README.md", b"model card"),
        ("LICENSE", b"terms"),
    ];
    let directory = tempfile::tempdir().unwrap();
    for name in ["a.omni", "b.omni"] {
        let (origin, handle) = server(routes(files));
        run_at(options(Some(directory.path().join(name))), &origin).unwrap();
        handle.join().unwrap();
    }
    let bytes = std::fs::read(directory.path().join("a.omni")).unwrap();
    assert_eq!(
        bytes,
        std::fs::read(directory.path().join("b.omni")).unwrap()
    );
    let manifest = Manifest::read(&bytes).unwrap().unwrap();
    assert_eq!(manifest.kind, "model");
    assert_eq!(manifest.provenance.licenses[0].identifier, "apache-2.0");
    assert!(manifest.tags.iter().any(|tag| tag == "text-generation"));
    assert_eq!(manifest.provenance.revision.unwrap().id.as_str(), COMMIT);
    let omnipotent_format::Collection::Resources(dir) =
        omnipotent_format::Collection::parse(&bytes, bytes.len() as u64).unwrap()
    else {
        panic!("expected resource directory")
    };
    dir.validate().unwrap();
    for i in 0..3 {
        let item = dir.item(i).unwrap();
        let expected = files.iter().find(|(path, _)| *path == item.id.1).unwrap();
        assert_eq!(
            &bytes[item.range.start as usize..item.range.end as usize],
            expected.1
        );
        assert_eq!(
            dir.resource(i).unwrap().payload.length,
            expected.1.len() as u64
        );
    }
}

#[test]
fn huggingface_matching_and_metadata_retention() {
    let entries = vec![
        entry("README.md", b""),
        entry("LICENSE", b""),
        entry("a/model.gguf", b""),
        entry("other.bin", b""),
    ];
    let names = |selected: Vec<&Entry>| {
        selected
            .iter()
            .map(|e| e.rfilename.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(
        names(select(&entries, &["*.gguf".into()], &[]).unwrap()),
        ["LICENSE", "README.md", "a/model.gguf"]
    );
    assert_eq!(
        names(
            select(
                &entries,
                &["*.gguf".into(), "*.bin".into()],
                &["LICENSE".into(), "*.bin".into()]
            )
            .unwrap()
        ),
        ["README.md", "a/model.gguf"]
    );
    assert!(select(&entries, &["missing*".into()], &[]).is_err());
    assert!(matches_pattern("a/?.*", "a/é.gguf"));
    assert!(!matches_pattern("model", "a/model"));
    assert!(matches_pattern("*a*b", "aaab"));
}

#[test]
fn huggingface_rejects_unsafe_and_malformed_snapshot_metadata() {
    for path in [
        "/root",
        "../escape",
        "a/../b",
        "a//b",
        "a/./b",
        "C:/file",
        "a\\b",
        "a\0b",
        "a/",
        "",
    ] {
        assert!(
            validate_snapshot(&Snapshot {
                sha: COMMIT.into(),
                siblings: vec![entry(path, b"")]
            })
            .is_err(),
            "{path:?}"
        );
    }
    assert!(
        validate_snapshot(&Snapshot {
            sha: "main".into(),
            siblings: vec![entry("ok", b"")]
        })
        .is_err()
    );
    for paths in [["a", "a"], ["a", "a/b"]] {
        assert!(
            validate_snapshot(&Snapshot {
                sha: COMMIT.into(),
                siblings: paths.iter().map(|p| entry(p, b"")).collect()
            })
            .is_err()
        );
    }
    let mut bad = entry("a", b"x");
    bad.lfs.as_mut().unwrap().size = 2;
    assert!(
        validate_snapshot(&Snapshot {
            sha: COMMIT.into(),
            siblings: vec![bad]
        })
        .is_err()
    );
    assert!(
        serde_json::from_str::<Snapshot>(r#"{"sha":"abc","siblings":[{"rfilename":"a"}]}"#)
            .is_err()
    );
}

#[test]
fn huggingface_rejects_corrupt_incomplete_and_pointer_payloads() {
    let expected = entry("model", b"abc");
    for body in [b"ab".as_slice(), b"abcd", b"xyz"] {
        assert!(copy_verified(body, Vec::new(), &expected).is_err());
    }
    let pointer = b"version https://git-lfs.github.com/spec/v1\noid sha256:abc\n";
    assert!(copy_verified(pointer.as_slice(), Vec::new(), &entry("model", pointer)).is_err());
    assert!(copy_verified(b"abc".as_slice(), Vec::new(), &expected).is_ok());
    let mut no_hash = entry("model", b"abc");
    no_hash.lfs = None;
    assert!(copy_verified(b"abc".as_slice(), Vec::new(), &no_hash).is_ok());
}

#[test]
fn huggingface_invalid_response_does_not_publish_output() {
    // Truncation, same-size corruption, and a conflicting HTTP length.
    for (body, length) in [(b"ab".as_slice(), 3), (b"xyz", 3), (b"abcd", 4)] {
        let mut fixture = routes(&[("model.bin", b"abc")]);
        fixture[1].1 = body.to_vec();
        fixture[1].2 = length;
        let (origin, handle) = server(fixture);
        let directory = tempfile::tempdir().unwrap();
        let output = directory.path().join("failed.omni");
        assert!(run_at(options(Some(output.clone())), &origin).is_err());
        handle.join().unwrap();
        assert!(!output.exists());
        assert_eq!(std::fs::read_dir(directory.path()).unwrap().count(), 0);
    }
}

#[test]
fn huggingface_dry_run_resolves_metadata_only_without_output() {
    let mut fixture = routes(&[("model.bin", b"abc")]);
    fixture.truncate(1);
    let (origin, handle) = server(fixture);
    let mut opts = options(None);
    opts.dry_run = true;
    run_at(opts, &origin).unwrap();
    handle.join().unwrap();
    use clap::Parser;
    assert!(
        crate::Cli::try_parse_from([
            "pack",
            "huggingface",
            "--repo",
            "owner/model",
            "--id",
            "model",
            "--dry-run",
            "--include",
            "*.gguf",
            "--include",
            "*.json",
            "--exclude",
            "*large*"
        ])
        .is_ok()
    );
    assert!(
        crate::Cli::try_parse_from([
            "pack",
            "huggingface",
            "--repo",
            "owner/model",
            "--id",
            "model"
        ])
        .is_err()
    );
}
