use omnipotent_format::{
    Article, Collection, LocalId, Manifest, Provenance, ResourceId, ResourceKey, Revision,
    RevisionId, SourceId,
    geo::Point,
    package::{ARTICLE_MEDIA_TYPE, ObjectRef, Resource, ResourceKind, TIDE_STATIONS_MEDIA_TYPE},
    record, resources,
    stations::{self, Gauge, Harmonic, Station, Stations},
};

fn resource(key: &str, kind: ResourceKind, media: &str, length: u64) -> Resource {
    Resource {
        id: ResourceId {
            source: SourceId::new("test:archive").unwrap(),
            key: ResourceKey::new(key).unwrap(),
        },
        title: key.into(),
        kind,
        media_type: media.into(),
        payload: ObjectRef {
            object: LocalId::new(key).unwrap(),
            length,
        },
        provenance: Provenance {
            origin_uri: None,
            language: None,
            revision: Some(Revision {
                id: RevisionId::new("2026-01").unwrap(),
                modified: None,
            }),
            licenses: vec![],
            extra: Default::default(),
        },
    }
}

#[test]
fn first_page_manifest_preserves_native_payload_and_provenance() {
    let native = resource("model", ResourceKind::Data, "application/octet-stream", 3);
    let mut file = resources::encode_directory(core::slice::from_ref(&native)).unwrap();
    file.extend([1, 2, 3]);
    let original = file.clone();
    assert_eq!(Manifest::read(&file).unwrap(), None);
    let mut manifest = Manifest {
        id: "example-model".into(),
        title: "Modèle".into(),
        kind: "custom-model".into(),
        description: Some("An offline model".into()),
        creator: Some("Example".into()),
        provenance: native.provenance.clone(),
        tags: vec!["local".into(), "local".into()],
        subjects: Default::default(),
        geography: Default::default(),
        search: None,
    };
    manifest.provenance.extra.insert(
        LocalId::new("params").unwrap(),
        omnipotent_format::OpaqueData {
            media_type: "application/octet-stream".into(),
            bytes: vec![0, 255],
        },
    );
    manifest.write(&mut file).unwrap();
    assert_eq!(&file[..64], &original[..64]);
    assert_eq!(&file[4096..], &original[4096..]);
    assert_eq!(
        Manifest::read(&file[..4096]).unwrap(),
        Some(manifest.clone())
    );
    resources::validate(&file).unwrap();
    manifest.description = None;
    manifest.write(&mut file).unwrap();
    let mut clean = original;
    manifest.write(&mut clean).unwrap();
    assert_eq!(file, clean);

    let len = u32::from_le_bytes(file[64..68].try_into().unwrap()) as usize;
    file[68 + len] = 1;
    assert!(Manifest::read(&file).is_err());
    file[68 + len] = 0;
    // The last root reference (tags) must not point into the resource directory.
    file[68 + len - 8..68 + len - 4].copy_from_slice(&4096u32.to_le_bytes());
    assert!(Manifest::read(&file).is_err());
    assert!(resources::validate(&file).is_err());
}

#[test]
fn manifest_bounds_and_failed_writes_are_atomic() {
    use omnipotent_format::v1::{Header, MAX_MANIFEST_BYTES};
    let mut page = Header {
        spans: 1,
        dictionary_bytes: 1,
        dictionary_sha256: [0; 32],
    }
    .encode();
    let mut m = Manifest {
        id: "wiki".into(),
        title: "Wikipedia".into(),
        kind: "encyclopedia".into(),
        description: Some(String::new()),
        creator: None,
        provenance: Provenance::default(),
        tags: vec![],
        subjects: Default::default(),
        geography: Default::default(),
        search: None,
    };
    m.write(&mut page).unwrap();
    let used = u32::from_le_bytes(page[64..68].try_into().unwrap()) as usize;
    m.description = Some("a".repeat(MAX_MANIFEST_BYTES - used));
    m.write(&mut page).unwrap();
    assert_eq!(Manifest::read(&page).unwrap().as_ref(), Some(&m));
    assert_eq!(Header::parse(&page).unwrap().spans, 1);
    let full = page;
    m.description.as_mut().unwrap().push('!');
    assert!(m.write(&mut page).is_err());
    m.description = None;
    m.tags = vec!["a".repeat(1024); 32];
    assert!(m.write(&mut page).is_err());
    m.tags.clear();
    m.id = "../bad".into();
    assert!(m.write(&mut page).is_err());
    assert_eq!(page, full);
    assert!(Manifest::read(&page[..4095]).is_err());
    page[64..68].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(Manifest::read(&page).is_err());
}

fn station_table() -> Vec<u8> {
    let columns = ["M2", "K1"];
    let mut harmonics = [Harmonic::default(); 2];
    harmonics[0] = Harmonic::new(123, 456).unwrap();
    let east = Station {
        id: "B",
        name: "Test – East",
        point: Point::new(-15., -179.99).unwrap(),
        gauge: Gauge {
            country: "USA",
            kind: "Coastal",
            ..Gauge::default()
        },
        harmonics: &harmonics,
    };
    let other = Station {
        id: "A",
        name: "Test – West",
        point: Point::new(-15., 179.99).unwrap(),
        ..east
    };
    let bytes = stations::encode(&columns, &[other, east]).unwrap();
    assert_eq!(bytes, stations::encode(&columns, &[east, other]).unwrap());
    assert!(stations::encode(&columns, &[other, other]).is_err());
    assert!(stations::encode(&["M2", "M2"], &[other]).is_err());
    assert!(stations::encode(&["M2"], &[other]).is_err());
    bytes
}

#[test]
fn named_constituents_are_required_without_an_arbitrary_name_limit() {
    let mut table = station_table();
    table[16..24].fill(0);
    assert!(Stations::parse(&table).is_err());
    let name = "long-constituent-name-".repeat(4);
    let station = Station {
        id: "A",
        name: "Example",
        point: Point::new(1., 2.).unwrap(),
        gauge: Gauge::default(),
        harmonics: &[Harmonic::default()],
    };
    let bytes = stations::encode(&[&name], &[station]).unwrap();
    assert_eq!(
        Stations::parse(&bytes).unwrap().columns().next(),
        Some(name.as_str())
    );
}

#[test]
fn two_stations_are_one_resource_without_a_search_index() {
    let table = station_table();
    let tides = resource(
        "tides",
        ResourceKind::TideStations,
        TIDE_STATIONS_MEDIA_TYPE,
        table.len() as u64,
    );
    let mut file = resources::encode_directory(core::slice::from_ref(&tides)).unwrap();
    let prefix = file.len();
    assert_eq!(&file[..8], b"OMNIBIN\x01");
    assert_eq!(&file[8..48], &[0; 40]);
    assert_eq!(&file[48..52], &(prefix as u32).to_le_bytes());
    assert_eq!(&file[52..56], &1u32.to_le_bytes());
    assert_eq!(
        &file[56..64],
        &((prefix + table.len()) as u64).to_le_bytes()
    );
    assert!(file[64..4096].iter().all(|&b| b == 0));
    assert!(omnipotent_format::v1::Header::parse(&file).is_err());
    file.extend(&table);
    resources::validate(&file).unwrap();
    let total = file.len() as u64;
    assert_eq!(
        Collection::prefix_bytes(&file[..4096], total).unwrap(),
        prefix
    );
    let Collection::Resources(directory) = Collection::parse(&file[..prefix], total).unwrap()
    else {
        panic!("unexpected article index")
    };
    assert_eq!(directory.count(), 1);
    assert_eq!(directory.resource(0).unwrap(), tides);
    let item = directory.item(0).unwrap();
    assert_eq!(item.range, prefix as u64..total);
    assert!(directory.item(1).is_err());
    let stations = Stations::parse(item.payload(&file).unwrap()).unwrap();
    assert_eq!(stations.iter().len(), 2);
    let station = stations.get("B").unwrap();
    assert_eq!(station.name, "Test – East");
    assert_eq!(station.gauge.kind, "Coastal");
    assert_eq!(stations.columns().collect::<Vec<_>>(), ["M2", "K1"]);
    assert_eq!(station.point, Point::new(-15., -179.99).unwrap());
    assert_eq!(station.harmonics[0].amplitude_mm(), 123);
    assert_eq!(station.harmonics[0].phase_centidegrees(), 456);
    assert!(
        file.as_ptr_range()
            .contains(&station.harmonics.as_ptr().cast())
    );
    assert!(stations.get("unknown").is_none());
    assert_eq!(stations.get("A").unwrap().name, "Test – West");
}

#[test]
fn article_and_native_payloads_coexist_without_conversion() {
    let mut text = resource("text", ResourceKind::Article, ARTICLE_MEDIA_TYPE, 0);
    let article = record::encode(&Article {
        id: text.id.clone(),
        title: text.title.clone(),
        description: None,
        abstract_text: None,
        provenance: text.provenance.clone(),
        parts: vec![],
        tables: vec![],
        references: vec![],
        assets: vec![],
        links: vec![],
        extra: Default::default(),
    })
    .unwrap();
    text.payload.length = article.len() as u64;
    let file_data = b"\x00\xff\x00abc";
    let native = resource(
        "data",
        ResourceKind::Data,
        "application/octet-stream",
        file_data.len() as u64,
    );
    let mut file = resources::encode_directory(&[native.clone(), text.clone()]).unwrap();
    file.extend(file_data);
    file.extend(&article);
    resources::validate(&file).unwrap();
    let directory = resources::Directory::parse(&file, file.len() as u64).unwrap();
    assert_eq!(directory.resource(0).unwrap(), native);
    assert_eq!(
        directory.item(0).unwrap().payload(&file).unwrap(),
        file_data
    );
    assert_eq!(directory.resource(1).unwrap(), text);
    assert_eq!(directory.item(1).unwrap().payload(&file).unwrap(), article);
    let mut bad = native.clone();
    bad.payload.object = LocalId::new("different").unwrap();
    assert!(resources::encode_directory(&[native.clone(), bad]).is_err());
    text.payload.object = native.payload.object.clone();
    assert!(resources::encode_directory(&[native, text]).is_err());
}

#[test]
fn offsets_are_wide_and_checked() {
    let mut huge = resource("movie", ResourceKind::Media, "video/mp4", 1 << 34);
    let next = resource("manual", ResourceKind::Publication, "application/pdf", 10);
    let prefix = resources::encode_directory(&[huge.clone(), next]).unwrap();
    let end = prefix.len() as u64 + (1 << 34) + 10;
    let directory = resources::Directory::parse(&prefix, end).unwrap();
    assert_eq!(directory.item(1).unwrap().range, end - 10..end);
    assert!(directory.item(0).unwrap().payload(&prefix).is_err());
    huge.payload.length = u64::MAX;
    assert!(resources::encode_directory(&[huge]).is_err());
}

#[test]
fn reject_truncation_bad_offsets_unknown_versions_and_invalid_typed_data() {
    let table = station_table();
    let mut tides = resource(
        "water",
        ResourceKind::TideStations,
        "application/octet-stream",
        table.len() as u64,
    );
    assert!(resources::encode_directory(&[tides.clone()]).is_err());
    tides.media_type = TIDE_STATIONS_MEDIA_TYPE.into();
    let mut file = resources::encode_directory(&[tides]).unwrap();
    let n = file.len();
    file.extend(&table);
    for len in 0..file.len() {
        assert!(resources::validate(&file[..len]).is_err());
    }
    for len in 0..n {
        assert!(Collection::parse(&file[..len], file.len() as u64).is_err());
    }
    for offset in [
        7,
        8,
        12,
        16,
        24,
        48,
        52,
        56,
        64,
        4095,
        n - 16,
        n - 8,
        n,
        n + 8,
        n + 12,
        n + 24,
        n + 28,
    ] {
        let mut corrupt = file.clone();
        corrupt[offset] ^= 0xff;
        assert!(resources::validate(&corrupt).is_err(), "offset {offset}");
    }
    let end = file.len();
    file[end - 2..].copy_from_slice(&36000u16.to_le_bytes());
    assert!(resources::validate(&file).is_err());
    assert!(Harmonic::new(1, 36000).is_err());
}

#[test]
fn manifest_extension_preserves_legacy_bytes_and_open_taxonomy() {
    let mut page = omnipotent_format::v1::Header {
        spans: 0,
        dictionary_bytes: 0,
        dictionary_sha256: [0; 32],
    }
    .encode();
    let mut m = Manifest {
        id: "custom".into(),
        title: "Custom".into(),
        kind: "publisher.software".into(),
        description: None,
        creator: None,
        provenance: Provenance::default(),
        tags: vec![],
        subjects: vec![],
        geography: vec![],
        search: None,
    };
    m.write(&mut page).unwrap();
    let legacy = page;
    m.subjects = vec!["publisher.science".into(), "medicine".into()];
    m.geography = vec!["iso3166:GB".into(), "publisher.alps".into()];
    m.search = Some(omnipotent_format::SearchRequirement {
        embedding_model: "test/model".into(),
        revision: "actual-build".into(),
    });
    m.write(&mut page).unwrap();
    assert_eq!(Manifest::read(&page).unwrap(), Some(m.clone()));
    let extended = page;
    m.search.as_mut().unwrap().revision.clear();
    assert!(m.write(&mut page).is_err());
    assert_eq!(page, extended);
    m.subjects.clear();
    m.geography.clear();
    m.search = None;
    m.write(&mut page).unwrap();
    assert_eq!(page, legacy);
}
