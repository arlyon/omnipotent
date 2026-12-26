use omnipotent_format::{
    Article, Collection, LocalId, Provenance, ResourceId, ResourceKey, Revision, RevisionId,
    SourceId,
    geo::Point,
    package::{ARTICLE_MEDIA_TYPE, ObjectRef, Resource, ResourceKind, TIDE_STATIONS_MEDIA_TYPE},
    record, resources,
    stations::{self, CONSTITUENTS, Harmonic, Station, Stations},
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

fn station_table() -> Vec<u8> {
    let mut harmonics = [Harmonic::default(); CONSTITUENTS];
    harmonics[0] = Harmonic::new(1371, 10920).unwrap();
    let boston = Station {
        id: "8443970",
        name: "Boston",
        point: Point::new(42.35389, -71.05028).unwrap(),
        harmonics: &harmonics,
    };
    let other = Station {
        id: "A",
        name: "Test – West",
        point: Point::new(-15., 179.99).unwrap(),
        ..boston
    };
    let bytes = stations::encode(&[other, boston]).unwrap();
    assert_eq!(bytes, stations::encode(&[boston, other]).unwrap());
    assert!(stations::encode(&[other, other]).is_err());
    bytes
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
    assert!(omnipotent_format::v3::Header::parse(&file).is_err());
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
    let station = stations.get("8443970").unwrap();
    assert_eq!(station.name, "Boston");
    assert_eq!(station.point, Point::new(42.35389, -71.05028).unwrap());
    assert_eq!(station.harmonics[0].amplitude_mm(), 1371);
    assert_eq!(station.harmonics[0].phase_centidegrees(), 10920);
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
