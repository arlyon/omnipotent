use embassy_futures::block_on;
use omnipotent_format::{
    geo::{Bounds, Point},
    pmtiles::{Entry, Header, lookup, tile_id},
};
use omnipotent_index::{
    Cursor,
    geo::{Spatial, metres},
};
use std::{fs, process::Command};

#[test]
fn catalog_accepts_resources_without_a_search_index() {
    use omnipotent_format::{package::Resource, resources};
    let resource: Resource = serde_json::from_value(serde_json::json!({
        "id":{"source":"test", "key":"measurements"}, "kind":"data",
        "title":"Measurements", "media_type":"application/octet-stream",
        "provenance":{"licenses":[], "extra":{}}, "payload":{"object":"table", "length":3}
    }))
    .unwrap();
    let mut bytes = resources::encode_directory(&[resource]).unwrap();
    bytes.extend_from_slice(b"abc");
    let temp = tempfile::tempdir().unwrap();
    let path = temp.path().join("measurements.bin");
    fs::write(&path, &bytes).unwrap();
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_omnipotent-pack"))
            .args(["geo", "catalog"])
            .arg(&path)
            .output()
            .unwrap()
    };
    let output = run();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let catalog: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let entry = &catalog["artifacts"][0];
    assert_eq!(entry["format"], "omnibin");
    assert_eq!(entry["version"], 1);
    assert_eq!(entry["kinds"]["data"], 1);
    assert!(entry.get("model_tag").is_none());
    assert!(entry.get("manifest").is_none());
    let manifest = omnipotent_format::Manifest {
        id: "measurements".into(),
        title: "Measurements".into(),
        kind: "observations".into(),
        description: None,
        creator: None,
        provenance: Default::default(),
        tags: vec!["temperature".into()],
        subjects: Default::default(),
        geography: Default::default(),
        search: None,
    };
    manifest.write(&mut bytes).unwrap();
    fs::write(&path, &bytes).unwrap();
    let catalog: serde_json::Value = serde_json::from_slice(&run().stdout).unwrap();
    assert_eq!(
        catalog["artifacts"][0]["manifest"],
        serde_json::to_value(manifest).unwrap()
    );
    bytes.pop();
    fs::write(&path, bytes).unwrap();
    assert!(!run().status.success());
}

#[test]
fn uri_and_wrapping() {
    let p: Point = "geo:-12.0000001,180".parse().unwrap();
    assert_eq!(p.to_string(), "geo:-12.0000001,180.0000000");
    assert_eq!(Point::from_bytes(&p.bytes()), Some(p));
    for bad in [
        "geo:-91,0",
        "geo:0,NaN",
        "geo:1,181",
        "geo:1,2,3",
        "geo:1e1,0",
    ] {
        assert!(bad.parse::<Point>().is_err());
    }
    let area = Bounds::new(170., -45., -170., 45.).unwrap();
    assert!(area.contains(p));
    assert!(!area.contains(Point::new(0., 0.).unwrap()));
    assert_eq!(metres(p, Point::new(p.lat(), -180.).unwrap()), 0.);
    assert_eq!(
        metres(Point::new(90., 4.).unwrap(), Point::new(90., 8.).unwrap()),
        0.
    );
}

#[test]
fn sidecar_through_cli_and_embedded_reader() {
    use std::fmt::Write;
    let temp = tempfile::tempdir().unwrap();
    let input = temp.path().join("points.csv");
    let output = temp.path().join("test.geo");
    let mut csv = String::new();
    let mut rows = Vec::new();
    for i in 0..88_000u32 {
        let lat = f64::from((i * 31) % 18000) / 100. - 90.;
        let lon = f64::from((i * 251) % 36000) / 100. - 180.;
        writeln!(csv, "{i},{lat},{lon}").unwrap();
        rows.push(Point::new(lat, lon).unwrap());
    }
    fs::write(&input, csv).unwrap();
    let run = || {
        Command::new(env!("CARGO_BIN_EXE_omnipotent-pack"))
            .args(["geo", "build"])
            .arg(&input)
            .arg(&output)
            .arg("--generation")
            .arg("fe".repeat(32))
            .output()
            .unwrap()
    };
    assert!(run().status.success());
    assert!(!run().status.success());
    let bytes = fs::read(output).unwrap();
    block_on(async {
        assert!(Spatial::open(Cursor::new(&bytes), &[0; 32]).await.is_err());
        assert!(
            Spatial::open(Cursor::new(&bytes[1..]), &[254; 32])
                .await
                .is_err()
        );
        let mut index = Spatial::open(Cursor::new(&bytes), &[254; 32])
            .await
            .unwrap();
        let area = Bounds::new(175., -10., -175., 10.).unwrap();
        let mut docs = Vec::new();
        index
            .viewport(area, |id, _| docs.push(id as usize))
            .await
            .unwrap();
        docs.sort_unstable();
        assert_eq!(
            docs,
            rows.iter()
                .enumerate()
                .filter_map(|(i, p)| area.contains(*p).then_some(i))
                .collect::<Vec<_>>()
        );
        for center in ["geo:0,179.99", "geo:89.99,25", "geo:43.77,11.25"] {
            let center = center.parse().unwrap();
            let mut truth = rows
                .iter()
                .enumerate()
                .map(|(id, p)| (metres(center, *p), id as u32))
                .collect::<Vec<_>>();
            truth.sort_by(|a, b| a.partial_cmp(b).unwrap());
            for radius in [0., truth[4].0, 20_100_000.] {
                let hits = index.nearest::<10>(center, radius).await.unwrap();
                let got = hits
                    .iter()
                    .map(|h| (h.distance, h.document))
                    .collect::<Vec<_>>();
                assert_eq!(
                    got,
                    truth
                        .iter()
                        .take(10)
                        .copied()
                        .filter(|h| h.0 <= radius)
                        .collect::<Vec<_>>()
                );
            }
        }
    });
}

#[test]
fn map_directory_runs_offsets_and_limits() {
    let mut bytes = [0; 127];
    bytes[..8].copy_from_slice(b"PMTiles\x03");
    for (i, x) in [127u64, 9, 136, 2, 138, 5, 143, 12].iter().enumerate() {
        bytes[8 + 8 * i..16 + 8 * i].copy_from_slice(&x.to_le_bytes());
    }
    bytes[97..102].copy_from_slice(&[1, 1, 1, 0, 3]);
    assert!(Header::parse(&bytes, 154).is_err());
    let h = Header::parse(&bytes, 155).unwrap();
    let data = [2, 1, 4, 2, 3, 7, 5, 1, 0];
    assert_eq!(tile_id(1, 1, 1).unwrap(), 3);
    assert!(lookup(&h, &data, 4).unwrap().is_none());
    let Some(Entry::Tile(s)) = lookup(&h, &data, 7).unwrap() else {
        panic!()
    };
    assert_eq!((s.start, s.len), (150, 5));
    assert!(matches!(
        lookup(&h, &[1, 0, 0, 5, 1], 1),
        Ok(Some(Entry::Directory(_)))
    ));
    for bad in [&data[..8], &[128; 12], &[1, 0, 1, 20, 1]] {
        assert!(lookup(&h, bad, 1).is_err());
    }
}
