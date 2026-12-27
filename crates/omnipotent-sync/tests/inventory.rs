use ed25519_dalek::{Signer, SigningKey};
use omnipotent_sync::{
    CollectionSummary, Error, Index, MAX_COLLECTIONS, MAX_INDEX, Release, SignedIndex, VERSION,
    hex,
    inventory::{Inventory, ReleaseStatement, SignedInventory, SignedRelease},
};

fn key(seed: u8) -> SigningKey {
    SigningKey::from_bytes(&[seed; 32])
}
fn release() -> Release {
    Release {
        id: "example".into(),
        generation: 1,
        bytes: 4096,
        sha256: hex(&[9; 32]),
        format: "omnibin".into(),
        model_tag: None,
        summary: Some(CollectionSummary {
            title: "Example".into(),
            kind: "map".into(),
        }),
    }
}
fn proof(publisher: &SigningKey, release: Release) -> SignedRelease {
    let statement = ReleaseStatement {
        version: VERSION,
        publisher: hex(&publisher.verifying_key().to_bytes()),
        release,
    };
    let signature = hex(&publisher.sign(&statement.message().unwrap()).to_bytes());
    SignedRelease {
        statement,
        signature,
    }
}
fn inventory(node: &SigningKey, sequence: u64, statements: Vec<SignedRelease>) -> SignedInventory {
    let inventory = Inventory {
        version: VERSION,
        distributor: hex(&node.verifying_key().to_bytes()),
        sequence,
        statements,
    };
    let signature = hex(&node.sign(&inventory.message().unwrap()).to_bytes());
    SignedInventory {
        inventory,
        signature,
    }
}

#[test]
fn old_index_signing_bytes_and_verification_are_unchanged() {
    let publisher = key(1);
    let index = Index {
        version: VERSION,
        publisher: hex(&publisher.verifying_key().to_bytes()),
        sequence: 1,
        collections: vec![release()],
    };
    let mut historical = b"omnipotent-index-v1\n".to_vec();
    historical.extend(serde_json::to_vec(&index).unwrap());
    assert_eq!(index.message().unwrap(), historical);
    let signed = SignedIndex {
        signature: hex(&publisher.sign(&historical).to_bytes()),
        index: index.clone(),
    };
    let verified = SignedIndex::verify(
        &serde_json::to_vec(&signed).unwrap(),
        &publisher.verifying_key().to_bytes(),
    )
    .unwrap();
    assert_eq!(*verified, index);
    assert_eq!(
        release().path().unwrap(),
        format!("objects/sha256/09/{}", hex(&[9; 32]))
    );
}

#[test]
fn mixed_publishers_have_independent_pins_and_canonical_domains() {
    let (alice, bob, node) = (key(1), key(2), key(3));
    let a = proof(&alice, release());
    let b = proof(&bob, release());
    assert!(
        a.statement
            .message()
            .unwrap()
            .starts_with(b"omnipotent-release-v1\n")
    );
    let signed = inventory(&node, 1, vec![a.clone(), b]);
    assert!(
        signed
            .inventory
            .message()
            .unwrap()
            .starts_with(b"omnipotent-inventory-v1\n")
    );
    let bytes = signed.to_bytes().unwrap();
    let verified = SignedInventory::verify(&bytes, &node.verifying_key().to_bytes()).unwrap();
    assert_eq!(
        verified
            .verify_release(0, &alice.verifying_key().to_bytes())
            .unwrap()
            .release,
        release()
    );
    assert!(
        verified
            .verify_release(1, &bob.verifying_key().to_bytes())
            .is_ok()
    );
    assert_eq!(
        verified.verify_release(0, &node.verifying_key().to_bytes()),
        Err(Error::Signature)
    );
    assert_eq!(
        verified.verify_release(1, &alice.verifying_key().to_bytes()),
        Err(Error::Signature)
    );
    assert_eq!(
        verified.verify_release(2, &alice.verifying_key().to_bytes()),
        Err(Error::NotFound)
    );
    assert_eq!(
        SignedInventory::verify(&bytes, &alice.verifying_key().to_bytes()),
        Err(Error::Signature)
    );
    assert!(
        SignedRelease::verify(&a.to_bytes().unwrap(), &alice.verifying_key().to_bytes()).is_ok()
    );
    // Input key order/whitespace is not signed; schema serialization is.
    let reordered =
        serde_json::to_vec_pretty(&serde_json::from_slice::<serde_json::Value>(&bytes).unwrap())
            .unwrap();
    assert_eq!(
        SignedInventory::verify(&reordered, &node.verifying_key().to_bytes()).unwrap(),
        verified
    );
}

#[test]
fn invalid_signatures_tampering_and_cross_domain_signatures_fail() {
    let (publisher, node) = (key(1), key(3));
    let proof = proof(&publisher, release());
    let mut signed = inventory(&node, 1, vec![proof.clone()]);
    signed.signature = hex(&[0; 64]);
    assert_eq!(
        SignedInventory::verify(
            &serde_json::to_vec(&signed).unwrap(),
            &node.verifying_key().to_bytes()
        ),
        Err(Error::Signature)
    );
    signed = inventory(&node, 1, vec![proof.clone()]);
    signed.inventory.statements[0].statement.release.sha256 = hex(&[8; 32]);
    assert_eq!(
        SignedInventory::verify(
            &serde_json::to_vec(&signed).unwrap(),
            &node.verifying_key().to_bytes()
        ),
        Err(Error::Signature)
    );
    // Even a newly signed distributor claim cannot bless an invalid publisher proof.
    let mut forged = proof.clone();
    forged.signature = hex(&node.sign(&forged.statement.message().unwrap()).to_bytes());
    let invalid = Inventory {
        statements: vec![forged],
        ..signed.inventory.clone()
    };
    assert_eq!(invalid.message(), Err(Error::Signature));
    let mut wrong_domain = proof;
    wrong_domain.signature = hex(&publisher
        .sign(&serde_json::to_vec(&wrong_domain.statement).unwrap())
        .to_bytes());
    assert_eq!(
        SignedRelease::verify(
            &serde_json::to_vec(&wrong_domain).unwrap(),
            &publisher.verifying_key().to_bytes()
        ),
        Err(Error::Signature)
    );
}

#[test]
fn duplicate_and_conflicting_identities_are_rejected() {
    let (publisher, node) = (key(1), key(3));
    let a = proof(&publisher, release());
    let mut inv = inventory(&node, 1, vec![a.clone()]).inventory;
    inv.statements.push(a.clone());
    assert_eq!(inv.message(), Err(Error::Conflict));
    let mut changed = release();
    changed.sha256 = hex(&[8; 32]);
    inv.statements[1] = proof(&publisher, changed);
    assert_eq!(inv.message(), Err(Error::Conflict));
    // Retaining two distinct generations is an availability claim, not rollback.
    let mut newer = release();
    newer.generation = 2;
    inv.statements[1] = proof(&publisher, newer);
    assert!(inv.message().is_ok());
}

#[test]
fn rollback_and_equivocation_floors_are_explicit_and_separate() {
    let (publisher, node) = (key(1), key(3));
    let a = proof(&publisher, release());
    let verify_inv = |sequence, statements| {
        SignedInventory::verify(
            &inventory(&node, sequence, statements).to_bytes().unwrap(),
            &node.verifying_key().to_bytes(),
        )
        .unwrap()
    };
    let old = verify_inv(2, vec![a.clone()]);
    assert_eq!(
        old.check_successor(&verify_inv(1, vec![a.clone()])),
        Err(Error::Rollback)
    );
    assert_eq!(
        old.check_successor(&verify_inv(2, vec![])),
        Err(Error::Conflict)
    );
    assert!(old.check_successor(&old).is_ok());
    assert!(old.check_successor(&verify_inv(3, vec![])).is_ok());
    let mut newer = release();
    newer.generation = 2;
    let verify_release = |r| {
        SignedRelease::verify(
            &proof(&publisher, r).to_bytes().unwrap(),
            &publisher.verifying_key().to_bytes(),
        )
        .unwrap()
    };
    let first = verify_release(release());
    let second = verify_release(newer);
    assert!(first.check_successor(&second).is_ok());
    assert_eq!(second.check_successor(&first), Err(Error::Rollback));
    let mut conflicting = release();
    conflicting.summary.as_mut().unwrap().title = "Other".into();
    assert_eq!(
        first.check_successor(&verify_release(conflicting)),
        Err(Error::Conflict)
    );
    let foreign = verify_inv(3, vec![proof(&key(4), release())])
        .verify_release(0, &key(4).verifying_key().to_bytes())
        .unwrap();
    assert_eq!(first.check_successor(&foreign), Err(Error::Conflict));
    let other_node = SignedInventory::verify(
        &inventory(&key(4), 3, vec![]).to_bytes().unwrap(),
        &key(4).verifying_key().to_bytes(),
    )
    .unwrap();
    assert_eq!(old.check_successor(&other_node), Err(Error::Conflict));
}

#[test]
fn bounds_and_invalid_wire_formats_are_rejected() {
    let (publisher, node) = (key(1), key(3));
    let a = proof(&publisher, release());
    let inv = inventory(&node, 1, vec![a.clone()]);
    let mut many = inv.inventory.clone();
    many.statements = vec![a.clone(); MAX_COLLECTIONS + 1];
    assert_eq!(many.message(), Err(Error::TooLarge));
    // A valid entry count must still obey the aggregate byte bound.
    many.statements = (0..MAX_COLLECTIONS)
        .map(|i| {
            let mut r = release();
            r.generation = i as u64 + 1;
            r.summary.as_mut().unwrap().title = "x".repeat(1024);
            proof(&publisher, r)
        })
        .collect();
    assert_eq!(many.message(), Err(Error::TooLarge));
    assert_eq!(
        SignedInventory::verify(&vec![b' '; MAX_INDEX + 1], &node.verifying_key().to_bytes()),
        Err(Error::TooLarge)
    );
    assert_eq!(
        SignedRelease::verify(
            &vec![b' '; MAX_INDEX + 1],
            &publisher.verifying_key().to_bytes()
        ),
        Err(Error::TooLarge)
    );
    let mut huge = a.statement.clone();
    huge.release.summary.as_mut().unwrap().title = "x".repeat(MAX_INDEX + 1);
    assert_eq!(huge.message(), Err(Error::TooLarge));
    // Construct correctly signed but unsupported wire data without using the
    // policy-enforcing signing helper; verification must reject it as well.
    let mut unsupported = a.clone();
    unsupported.statement.release.format = "pmtiles".into();
    let mut raw = b"omnipotent-release-v1\n".to_vec();
    raw.extend(serde_json::to_vec(&unsupported.statement).unwrap());
    unsupported.signature = hex(&publisher.sign(&raw).to_bytes());
    assert_eq!(
        SignedRelease::verify(
            &serde_json::to_vec(&unsupported).unwrap(),
            &publisher.verifying_key().to_bytes()
        ),
        Err(Error::Unsupported)
    );
    for format in ["pmtiles", "", "OMNIBIN"] {
        let mut invalid = a.statement.clone();
        invalid.release.format = format.into();
        assert!(invalid.message().is_err());
    }
    let mut invalid = a.statement.clone();
    invalid.release.bytes = 1;
    assert_eq!(invalid.message(), Err(Error::Invalid));
    invalid = a.statement.clone();
    invalid.release.sha256 = "FF".repeat(32);
    assert_eq!(invalid.message(), Err(Error::Invalid));
    invalid = a.statement.clone();
    invalid.version = 2;
    assert_eq!(invalid.message(), Err(Error::Invalid));
    let mut value = serde_json::to_value(&inv).unwrap();
    value["unexpected"] = true.into();
    assert_eq!(
        SignedInventory::verify(
            &serde_json::to_vec(&value).unwrap(),
            &node.verifying_key().to_bytes()
        ),
        Err(Error::Invalid)
    );
    let duplicate_key = format!(
        "{{\"signature\":\"{}\",{}",
        inv.signature,
        &String::from_utf8(inv.to_bytes().unwrap()).unwrap()[1..]
    );
    assert_eq!(
        SignedInventory::verify(duplicate_key.as_bytes(), &node.verifying_key().to_bytes()),
        Err(Error::Invalid)
    );
}
