use ed25519_dalek::{Signer, SigningKey};
use omnipotent_sync::{
    Error, Index, MAX_INDEX, Release, SignedIndex, Subscription, Verified, Watch, hex,
    inventory::{Proof, snapshot},
};
fn key(n: u8) -> SigningKey {
    SigningKey::from_bytes(&[n; 32])
}
fn id(n: u8) -> String {
    hex(key(n).verifying_key().as_bytes())
}
fn signed(n: u8, generation: u64, byte: u8, redistributable: bool) -> Release {
    let mut release = Release {
        id: "city".into(),
        generation,
        bytes: 4096,
        sha256: hex(&[byte; 32]),
        format: "omnibin".into(),

        summary: None,
        proof: None,
    };
    let message = release.signing_message(&id(n), redistributable).unwrap();
    release.proof = Some(Proof {
        publisher: id(n),
        redistributable,
        signature: hex(&key(n).sign(&message).to_bytes()),
    });
    release
}
fn root(n: u8, sequence: u64, collections: Vec<Release>) -> Index {
    Index {
        version: 1,
        publisher: id(n),
        sequence,
        collections,
        pages: vec![],
    }
}
fn sign(n: u8, i: &Index) -> Vec<u8> {
    i.publish(|_, _| Ok(()), |msg| key(n).sign(msg).to_bytes())
        .unwrap()
}
fn verify(n: u8, bytes: &[u8]) -> Verified {
    SignedIndex::verify(bytes, key(n).verifying_key().as_bytes()).unwrap()
}
#[test]
fn historical_signatures_only_authenticate_rollback_floors() {
    use omnipotent_sync::migration::{check_floor, proof_floor};
    let publisher = id(1);
    let pin = key(1).verifying_key().to_bytes();
    let sha = hex(&[3; 32]);
    let row = format!(
        r#"{{"id":"city","generation":2,"bytes":4096,"sha256":"{sha}","format":"omnibin","model_tag":null}}"#
    );
    let mut msg = b"omnipotent-release-v1\n".to_vec();
    msg.extend(pin);
    msg.push(1);
    msg.extend(row.as_bytes());
    let proof = Proof {
        publisher: publisher.clone(),
        redistributable: true,
        signature: hex(&key(1).sign(&msg).to_bytes()),
    };
    let proven = format!(
        "{},\"proof\":{}}}",
        row.strip_suffix('}').unwrap(),
        serde_json::to_string(&proof).unwrap()
    );
    assert_eq!(
        proof_floor(proven.as_bytes()).unwrap(),
        (publisher.clone(), "city".into(), 2)
    );
    assert_eq!(
        proof_floor(proven.replace("city", "port").as_bytes()),
        Err(Error::Signature)
    );
    let index = format!(
        r#"{{"version":1,"publisher":"{publisher}","sequence":9,"collections":[{proven}]}}"#
    );
    let signature = hex(&key(1)
        .sign(format!("omnipotent-index-v1\n{index}").as_bytes())
        .to_bytes());
    let raw = format!(r#"{{"index":{index},"signature":"{signature}"}}"#);
    let next = |seq, generation| {
        verify(
            1,
            &sign(1, &root(1, seq, vec![signed(1, generation, 4, true)])),
        )
    };
    assert!(SignedIndex::verify(raw.as_bytes(), &pin).is_err());
    assert_eq!(check_floor(raw.as_bytes(), &pin, &next(10, 3)), Ok(()));
    assert_eq!(
        check_floor(raw.as_bytes(), &pin, &next(9, 3)),
        Err(Error::Rollback)
    );
    assert_eq!(
        check_floor(raw.as_bytes(), &pin, &next(10, 2)),
        Err(Error::Rollback)
    );
    assert_eq!(
        check_floor(raw.replace("city", "port").as_bytes(), &pin, &next(10, 3)),
        Err(Error::Signature)
    );
}
fn sub(n: u8) -> Subscription {
    Subscription {
        publisher: id(n),
        id: "city".into(),
        pinned: None,
    }
}
#[test]
fn mixed_publishers_have_independent_pins_and_canonical_domains() {
    let a = signed(1, 2, 1, true);
    let b = signed(2, 3, 2, true);
    let direct = verify(1, &sign(1, &root(1, 2, vec![a.clone()])));
    let bytes = snapshot(
        &[3; 32],
        8,
        [(id(1), &a), (id(2), &b)]
            .iter()
            .map(|(p, r)| (p.as_str(), *r)),
        None,
    )
    .unwrap();
    let peer = verify(3, &bytes);
    assert_eq!(
        SignedIndex::verify(&bytes, key(1).verifying_key().as_bytes()),
        Err(Error::Signature)
    );
    let sources = [peer, direct];
    assert_eq!(sub(1).select(&sources).unwrap().unwrap().1, &a);
    assert_eq!(sub(2).select(&sources).unwrap().unwrap().1, &b);
    assert!(sub(3).select(&sources).unwrap().is_none());
    assert_eq!(a.verify_proof(&id(2)), Err(Error::Signature));
}
#[test]
fn direct_only_and_unproven_objects_never_appear_on_a_peer() {
    let private = signed(1, 1, 2, false);
    let mut direct = private.clone();
    direct.proof = None;
    assert_eq!(
        root(2, 1, vec![private.clone()]).message(),
        Err(Error::Signature)
    );
    let raw = snapshot(
        &[2; 32],
        1,
        [&private, &direct].into_iter().map(|r| (r.issuer(""), r)),
        None,
    )
    .unwrap();
    assert!(verify(2, &raw).collections.is_empty());
    let mut forged = private;
    forged.proof.as_mut().unwrap().redistributable = true;
    assert_eq!(root(2, 2, vec![forged]).message(), Err(Error::Signature));
}
#[test]
fn invalid_signatures_tampering_and_cross_domain_signatures_fail() {
    let a = signed(1, 1, 1, true);
    let bytes = sign(2, &root(2, 1, vec![a.clone()]));
    let mut envelope: SignedIndex = serde_json::from_slice(&bytes).unwrap();
    envelope.index.sequence += 1;
    assert_eq!(
        SignedIndex::verify(
            &serde_json::to_vec(&envelope).unwrap(),
            key(2).verifying_key().as_bytes()
        ),
        Err(Error::Signature)
    );
    let mut bad = a.clone();
    bad.bytes += 1;
    assert_eq!(root(2, 2, vec![bad]).message(), Err(Error::Signature));
    let mut bad = a;
    bad.proof.as_mut().unwrap().signature = envelope.signature;
    assert_eq!(bad.verify_proof(&id(1)), Err(Error::Signature));
}
#[test]
fn duplicate_and_conflicting_identities_are_rejected() {
    let a = signed(1, 1, 1, true);
    assert_eq!(
        root(2, 1, vec![a.clone(), a.clone()]).message(),
        Err(Error::Conflict)
    );
    let sources = [a, signed(1, 2, 2, true), signed(1, 1, 3, true)]
        .into_iter()
        .map(|r| verify(2, &sign(2, &root(2, 1, vec![r]))))
        .collect::<Vec<_>>();
    assert_eq!(sub(1).select(&sources), Err(Error::Conflict));
}
#[test]
fn rollback_and_equivocation_floors_are_explicit_and_separate() {
    let mut watch = Watch::default();
    let pin = key(2).verifying_key().to_bytes();
    let mut next = |seq, generation, byte| {
        watch.update(
            &pin,
            Some((
                None,
                sign(2, &root(2, seq, vec![signed(1, generation, byte, true)])),
            )),
        )
    };
    next(4, 2, 2).unwrap();
    assert_eq!(next(3, 3, 3), Err(Error::Rollback));
    assert_eq!(next(4, 3, 3), Err(Error::Conflict));
    assert_eq!(next(5, 1, 1), Err(Error::Rollback));
    assert_eq!(next(5, 2, 3), Err(Error::Conflict));
    next(5, 3, 3).unwrap();
}
#[test]
fn bounds_and_invalid_wire_formats_are_rejected() {
    assert_eq!(
        SignedIndex::verify(&vec![0; MAX_INDEX + 1], &[0; 32]),
        Err(Error::TooLarge)
    );
    let mut a = signed(1, 1, 3, true);
    a.format = "pmtiles".into();
    assert_eq!(root(2, 1, vec![a]).message(), Err(Error::Unsupported));
    let mut b = signed(1, 1, 2, true);
    b.generation = 0;
    assert_eq!(root(2, 1, vec![b]).message(), Err(Error::Invalid));
}
