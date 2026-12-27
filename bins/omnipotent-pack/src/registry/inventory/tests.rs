use super::*;
use ring::rand::SystemRandom;

fn key() -> (Vec<u8>, Ed25519KeyPair) {
    let der = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
    let key = Ed25519KeyPair::from_pkcs8(der.as_ref()).unwrap();
    (der.as_ref().to_vec(), key)
}
fn object() -> Vec<u8> {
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
    let mut wrapped = pmtiles::wrap("city", &bytes, bytes.len() as u64, false).unwrap();
    wrapped.extend(bytes);
    wrapped
}
fn proof(key: &Ed25519KeyPair, generation: u64) -> SignedRelease {
    let bytes = object();
    let statement = ReleaseStatement {
        version: sync::VERSION,
        publisher: hex(key.public_key().as_ref()),
        release: Release {
            id: "city".into(),
            generation,
            bytes: bytes.len() as u64,
            sha256: hex(&sync::sha256(&bytes)),
            format: "omnibin".into(),
            model_tag: None,
            summary: sync::CollectionSummary::from_page("city", &bytes).unwrap(),
        },
    };
    let signature = hex(key.sign(&statement.message().unwrap()).as_ref());
    SignedRelease {
        statement,
        signature,
    }
}
fn subscription(proof: &SignedRelease) -> sync::Subscription {
    sync::Subscription {
        publisher: proof.statement.publisher.clone(),
        id: "city".into(),
        pinned: None,
    }
}
struct Bytes(Vec<u8>, usize);
impl sync::Remote for Bytes {
    async fn open(&mut self, _: &str, offset: u64, _: u64) -> sync::Result<()> {
        self.1 = offset as usize;
        Ok(())
    }
    async fn read(&mut self, dst: &mut [u8]) -> sync::Result<usize> {
        let n = dst.len().min(self.0.len() - self.1);
        dst[..n].copy_from_slice(&self.0[self.1..self.1 + n]);
        self.1 += n;
        Ok(n)
    }
}

#[test]
fn stage_inventory_is_portable_and_unchanged_sequence_is_stable() {
    let root = tempfile::tempdir().unwrap();
    let (_, publisher) = key();
    let proof = proof(&publisher, 1);
    let index = Index {
        version: sync::VERSION,
        publisher: proof.statement.publisher.clone(),
        sequence: 1,
        collections: vec![proof.statement.release.clone()],
    };
    stage_inventory(root.path(), &publisher, &index).unwrap();
    let bytes = fs::read(root.path().join("inventory.json")).unwrap();
    let inventory = SignedInventory::verify(&bytes, &decode(&index.publisher).unwrap()).unwrap();
    assert_eq!(
        inventory
            .verify_release(0, &decode(&index.publisher).unwrap())
            .unwrap()
            .release,
        index.collections[0]
    );
    stage_inventory(root.path(), &publisher, &index).unwrap();
    assert_eq!(fs::read(root.path().join("inventory.json")).unwrap(), bytes);
}

#[test]
fn retained_proofs_reject_rollback_conflict_and_preserve_snapshot() {
    let store = tempfile::tempdir().unwrap();
    let (_, publisher) = key();
    let first = proof(&publisher, 1);
    let sub = subscription(&first);
    retain(store.path(), &sub, &first).unwrap();
    let snapshot = fs::read(proof_path(store.path(), &sub, 1).unwrap()).unwrap();
    let next = proof(&publisher, 2);
    retain(store.path(), &sub, &next).unwrap();
    assert!(retain(store.path(), &sub, &first).is_err());
    let mut conflicting = next.statement.clone();
    conflicting.release.bytes += 1;
    let signature = hex(publisher.sign(&conflicting.message().unwrap()).as_ref());
    assert!(
        retain(
            store.path(),
            &sub,
            &SignedRelease {
                statement: conflicting,
                signature
            }
        )
        .is_err()
    );
    assert_eq!(
        fs::read(proof_path(store.path(), &sub, 1).unwrap()).unwrap(),
        snapshot
    );
}

#[test]
fn mirror_exports_only_active_verified_bytes_and_rechecks_digest_and_length() {
    let dir = tempfile::tempdir().unwrap();
    let store = dir.path().join("store");
    let public = dir.path().join("public");
    fs::create_dir(&store).unwrap();
    let (node_der, node) = key();
    let key_path = dir.path().join("node.der");
    fs::write(&key_path, node_der).unwrap();
    let (_, publisher) = key();
    let first = proof(&publisher, 1);
    let sub = subscription(&first);
    retain(&store, &sub, &first).unwrap();
    // A retained proof alone never grants permission to export local bytes.
    mirror(&store, &public, &key_path).unwrap();
    let pin: &Hash = node.public_key().as_ref().try_into().unwrap();
    let inventory =
        SignedInventory::verify(&fs::read(public.join("inventory.json")).unwrap(), pin).unwrap();
    assert!(inventory.statements.is_empty());
    let mut disk = Disk(store.clone());
    let verified = verified(&first, &sub).unwrap();
    let other = subscription(&proof(&node, 1));
    assert_eq!(
        embassy_futures::block_on(sync::install_statement(
            &mut disk,
            &mut Bytes(object(), 0),
            &other,
            &verified,
            &[0; 8],
            &mut [0; 1024]
        )),
        Err(Error::Signature)
    );
    embassy_futures::block_on(sync::install_statement(
        &mut disk,
        &mut Bytes(object(), 0),
        &sub,
        &verified,
        &[0; 8],
        &mut [0; 1024],
    ))
    .unwrap();
    mirror(&store, &public, &key_path).unwrap();
    let snapshot = fs::read(public.join("inventory.json")).unwrap();
    let inventory = SignedInventory::verify(&snapshot, pin).unwrap();
    assert_eq!(inventory.statements, vec![first.clone()]);
    assert_eq!(
        fs::read(public.join(first.statement.release.path().unwrap())).unwrap(),
        object()
    );
    mirror(&store, &public, &key_path).unwrap();
    assert_eq!(fs::read(public.join("inventory.json")).unwrap(), snapshot);
    let path = store.join(&first.statement.release.sha256);
    let mut corrupt = object();
    corrupt[200] ^= 1;
    fs::write(&path, corrupt).unwrap();
    assert!(mirror(&store, &public, &key_path).is_err());
    fs::write(&path, b"short").unwrap();
    assert!(mirror(&store, &public, &key_path).is_err());
    assert_eq!(fs::read(public.join("inventory.json")).unwrap(), snapshot);
}

#[test]
fn selection_requires_explicit_publisher_and_ignores_unrelated_proofs() {
    let root = tempfile::tempdir().unwrap();
    let (_, publisher) = key();
    let (_, unrelated) = key();
    let (_, node) = key();
    let trusted = proof(&publisher, 1);
    let untrusted = proof(&unrelated, 2);
    write_inventory(root.path(), &node, vec![untrusted.clone()]).unwrap();
    let pin = node.public_key().as_ref().try_into().unwrap();
    let inventory =
        SignedInventory::verify(&fs::read(root.path().join("inventory.json")).unwrap(), pin)
            .unwrap();
    assert!(
        select(&subscription(&trusted), &[], &[Some(inventory)])
            .unwrap()
            .is_none()
    );
    write_inventory(root.path(), &node, vec![untrusted, trusted.clone()]).unwrap();
    let inventory =
        SignedInventory::verify(&fs::read(root.path().join("inventory.json")).unwrap(), pin)
            .unwrap();
    assert_eq!(
        select(&subscription(&trusted), &[], &[None, Some(inventory)])
            .unwrap()
            .unwrap()
            .1,
        trusted
    );
}

#[test]
fn selection_rejects_conflicting_generations_even_when_a_newer_release_exists() {
    let root = tempfile::tempdir().unwrap();
    let (_, publisher) = key();
    let (_, node) = key();
    let first = proof(&publisher, 1);
    let mut conflict = first.statement.clone();
    conflict.release.bytes += 1;
    let signature = hex(publisher.sign(&conflict.message().unwrap()).as_ref());
    let conflict = SignedRelease {
        statement: conflict,
        signature,
    };
    write_inventory(
        root.path(),
        &node,
        vec![first.clone(), proof(&publisher, 2)],
    )
    .unwrap();
    let pin = node.public_key().as_ref().try_into().unwrap();
    let a = SignedInventory::verify(&fs::read(root.path().join("inventory.json")).unwrap(), pin)
        .unwrap();
    write_inventory(root.path(), &node, vec![conflict]).unwrap();
    let b = SignedInventory::verify(&fs::read(root.path().join("inventory.json")).unwrap(), pin)
        .unwrap();
    assert!(select(&subscription(&first), &[], &[Some(a), Some(b)]).is_err());
}

#[test]
fn mirror_rejects_key_inside_public_tree() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("public");
    fs::create_dir(&root).unwrap();
    let (der, _) = key();
    let key = root.join("private.der");
    fs::write(&key, der).unwrap();
    assert!(mirror(&dir.path().join("store"), &root, &key).is_err());
    assert!(!root.join("inventory.json").exists());
}
