use super::*;
use ring::rand::SystemRandom;
fn key() -> (Vec<u8>, Ed25519KeyPair) {
    let bytes = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
    (
        bytes.as_ref().to_vec(),
        Ed25519KeyPair::from_pkcs8(bytes.as_ref()).unwrap(),
    )
}
fn release(k: &Ed25519KeyPair, generation: u64, byte: u8) -> Release {
    let publisher = hex(k.public_key().as_ref());
    let mut r = Release {
        id: "city".into(),
        generation,
        bytes: 4096,
        sha256: hex(&[byte; 32]),
        format: "omnibin".into(),

        summary: None,
        proof: None,
    };
    let signature = hex(k
        .sign(&r.signing_message(&publisher, true).unwrap())
        .as_ref());
    r.proof = Some(sync::inventory::Proof {
        publisher,
        redistributable: true,
        signature,
    });
    r
}
#[test]
fn retained_proofs_reject_rollback_conflict_and_preserve_snapshot() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let (_, k) = key();
    let sub = sync::Subscription {
        publisher: hex(k.public_key().as_ref()),
        id: "city".into(),
        pinned: None,
    };
    let r = release(&k, 2, 3);
    retain(dir, &sub, &r).unwrap();
    retain(dir, &sub, &r).unwrap();
    for bad in [
        release(&k, 1, 3),
        release(&k, 2, 4),
        release(&key().1, 3, 4),
    ] {
        assert!(retain(dir, &sub, &bad).is_err());
    }
    for file in [
        floor_path(dir, &sub).unwrap(),
        proof_path(dir, &sub, 2).unwrap(),
    ] {
        let StoredProof::Current(saved) = proof(&file).unwrap() else {
            panic!("newly retained release was treated as historical");
        };
        assert_eq!(saved, r);
    }
}
#[test]
fn mirror_rejects_key_inside_public_tree() {
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path().join("public");
    fs::create_dir(&root).unwrap();
    let path = root.join("node.der");
    fs::write(&path, key().0).unwrap();
    assert!(mirror(&tmp.path().join("private"), &root, &path).is_err());
}
#[test]
fn changing_a_retained_proof_cannot_publish_an_object() {
    let tmp = tempfile::tempdir().unwrap();
    let dir = tmp.path();
    let (bytes, k) = key();
    let path = dir.join("node.der");
    fs::write(&path, bytes).unwrap();
    let mut r = release(&k, 1, 3);
    r.bytes += 1;
    let private = dir.join("private");
    fs::create_dir(&private).unwrap();
    fs::write(
        private.join("proof-blind.json"),
        serde_json::to_vec(&r).unwrap(),
    )
    .unwrap();
    assert!(mirror(&private, &dir.join("public"), &path).is_err());
    assert!(!dir.join("public/index.json").exists());
}
