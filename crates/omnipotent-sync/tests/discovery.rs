use omnipotent_format::{License, Manifest, Provenance};
use omnipotent_sync::{
    CollectionSummary, Error, Release, SignedIndex,
    catalog::{CENTRAL_PUBLISHER, CatalogSource, Collection, LibraryState, advertised, central},
    decode,
    discovery::{Member, encode_pack},
    hex,
    selection::Filter,
};
fn m(p: u8, id: &str) -> Member {
    Member {
        publisher: hex(&[p; 32]),
        id: id.into(),
    }
}
fn pack(id: &str, members: &[Member]) -> Vec<u8> {
    let manifest = Manifest {
        id: id.into(),
        title: "Expedition".into(),
        description: Some("Remote coast".into()),
        creator: Some("A curator".into()),
        tags: vec!["sailing".into()],
        kind: "pack".into(),
        provenance: Provenance {
            language: Some("en".into()),
            licenses: vec![License {
                identifier: "CC0-1.0".into(),
                name: None,
                url: None,
                attribution: Some("Selection only".into()),
            }],
            ..Default::default()
        },
        subjects: Default::default(),
        geography: Default::default(),
        search: None,
    };
    encode_pack(&manifest, members).unwrap()
}
fn state() -> LibraryState {
    LibraryState {
        queue: Default::default(),
        sharing: true,
        native: central(),
        pages: 1,
        flash: None,
        visible: false,
        sources: vec![],
        available: vec![],
        installed: vec![],
        free: 250,
        capacity: 500,
        largest: None,
        partial: 0,
        transfer: None,
        busy: None,
        error: None,
    }
}
fn add(state: &mut LibraryState, member: Member, members: &[Member]) {
    let summary = if members.is_empty() {
        None
    } else {
        CollectionSummary::from_object(&member.id, &pack(&member.id, members)).unwrap()
    };
    let r = Release {
        id: member.id,
        bytes: 100,
        generation: 2,
        sha256: hex(&[3; 32]),
        format: "omnibin".into(),

        proof: None,
        summary,
    };
    let url = format!("https://{}.example.org", &member.publisher[..2]);
    state.sources.push(CatalogSource {
        sequence: Some(1),
        url: url.clone(),
        publisher: member.publisher.clone(),
    });
    let mut a = advertised(&url, &member.publisher, &r, &[0; 8], "");
    a.compatible = true;
    state.available.push(a);
}
#[test]
fn portable_membership_and_offline_licences() {
    let members: Vec<_> = (0..1000).map(|i| m(1, &format!("place-{i}"))).collect();
    let bytes = pack("region", &members);
    let s = CollectionSummary::from_object("region", &bytes)
        .unwrap()
        .unwrap();
    assert_eq!(s.members, members);
    assert_eq!(
        s.provenance.licenses[0].attribution.as_deref(),
        Some("Selection only")
    );
    assert_eq!(
        CollectionSummary::from_object("wrong", &bytes),
        Err(Error::Conflict)
    );
    assert!(CollectionSummary::from_object("region", &bytes[..bytes.len() - 1]).is_err());
    assert!(
        serde_json::from_str::<Member>(&format!(
            r#"{{"id":"test","publisher":"{}","generation":1}}"#,
            members[0].publisher
        ))
        .is_err()
    );
}
#[test]
fn nested_cross_publisher_packs_share_leaves_but_not_similarly_named_content() {
    let mut s = state();
    add(
        &mut s,
        m(1, "world"),
        &[m(2, "europe"), m(3, "france"), m(4, "france")],
    );
    add(&mut s, m(2, "europe"), &[m(3, "france"), m(3, "spain")]);
    add(&mut s, m(3, "france"), &[]);
    add(&mut s, m(4, "france"), &[]);
    let roots = vec![m(1, "world"), m(2, "europe")];
    let partial = s.plan(roots.clone()).unwrap();
    assert_eq!(partial.missing, [m(3, "spain")]);
    assert!(!partial.fits);
    add(&mut s, m(3, "spain"), &[]);
    assert!(!s.plan(roots.clone()).unwrap().fits);
    s.installed.push(Collection {
        auto: false,
        publisher: m(3, "france").publisher,
        release: s.available[2].release.clone(),
    });
    s.available[4].staged = Some(60);
    s.available[4].required = 40;
    let plan = s.plan(roots).unwrap();
    assert_eq!(plan.leaves.len(), 3);
    assert_eq!((plan.download, plan.required), (140, 140));
    assert!(plan.fits);
    let filter = Filter {
        query: "COAST".into(),
        tag: "sailing".into(),
        source: s.sources[1].url.clone(),
        language: "en".into(),
        kind: "pack".into(),
        ..Default::default()
    };
    let found = s.search_catalog(&filter).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found[0].release.id, "europe");
    let summary = s.available[1].release.summary.as_mut().unwrap();
    summary.subjects.push("Navigation".into());
    summary.geography.push("Mediterranean".into());
    let mut scoped = Filter {
        query: "mediter".into(),
        subject: "Navigation".into(),
        geography: "Mediterranean".into(),
        ..Default::default()
    };
    assert_eq!(s.search_catalog(&scoped).unwrap().len(), 1);
    scoped.subject = "sailing".into(); // Tags do not grant subject membership.
    assert!(s.search_catalog(&scoped).unwrap().is_empty());
}
#[test]
fn cycles_and_conflicting_mirrors_fail_closed() {
    let mut s = state();
    add(&mut s, m(1, "a"), &[m(2, "b")]);
    add(&mut s, m(2, "b"), &[m(1, "a")]);
    assert!(matches!(s.plan(vec![m(1, "a")]), Err(Error::Conflict)));
    add(&mut s, m(2, "b"), &[]);
    assert!(matches!(
        s.search_catalog(&Filter::default()),
        Err(Error::Conflict)
    ));
}
#[test]
fn native_snapshot_is_signed_by_the_provisioned_key() {
    let raw = include_bytes!("../../../bins/omnipotent-browser/central.json");
    let root = SignedIndex::verify(raw, &decode(CENTRAL_PUBLISHER).unwrap()).unwrap();
    assert!(root.sequence >= 10);
    for row in &root.collections {
        row.verify_proof(CENTRAL_PUBLISHER).unwrap();
        let summary = row.summary.as_ref().unwrap();
        assert!(!summary.provenance.licenses.is_empty());
        assert!(summary.description.is_some());
    }
    assert_eq!(SignedIndex::verify(raw, &[1; 32]), Err(Error::Signature));
}
