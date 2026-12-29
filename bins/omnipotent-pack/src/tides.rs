//! Source: https://www.seanoe.org/data/00980/109129/data/122848.csv
use anyhow::{Context, Result, ensure};
use omnipotent_format::{
    License, LocalId, Provenance, ResourceId, ResourceKey, Revision, RevisionId, SourceId,
    geo::Point,
    package::{ObjectRef, Resource, ResourceKind, TIDE_STATIONS_MEDIA_TYPE},
    resources,
    stations::{self, Gauge, Harmonic, Station},
};
use std::{fs, io::Write, path::Path};

const HEADER: &str = "lat,lon,con,amp,pha,amp_std,pha_std,missing_obs,no_of_obs,years_of_obs,start_date,end_date,gesla_source,tide_gauge_name,type,country,record_quality,datum_information";

fn convert(csv: &str) -> Result<Vec<u8>> {
    let mut lines = csv.lines();
    ensure!(lines.next() == Some(HEADER), "unexpected TICON-4 header");
    let mut columns = Vec::new();
    let mut groups = Vec::new();
    let mut samples = Vec::new();
    let mut position = 0;
    for (i, line) in lines.enumerate() {
        // The published table is unquoted. Reject dialect changes rather than silently shifting columns.
        ensure!(!line.contains('"'), "quoted field on line {}", i + 2);
        let f: [&str; 18] = line
            .split(',')
            .collect::<Vec<_>>()
            .try_into()
            .ok()
            .context("expected 18 TICON fields")?;
        let point =
            Point::new(f[0].parse()?, f[1].parse()?).context("invalid gauge coordinates")?;
        let gauge = Gauge {
            source: f[12],
            country: f[15],
            kind: f[14],
            quality: f[16],
            datum: f[17],
            start: f[10],
            end: f[11],
        };
        let key = (f[13], point, gauge);
        if groups.last() != Some(&key) {
            ensure!(
                position == columns.len(),
                "incomplete gauge before line {}",
                i + 2
            );
            groups.push(key);
            position = 0;
        }
        // TICON lists one row per constituent. The first complete gauge
        // defines the ordered columns; subsequent gauges must match exactly.
        if groups.len() == 1 {
            columns.push(f[2]);
        } else {
            ensure!(
                columns.get(position) == Some(&f[2]),
                "constituent order changed on line {}",
                i + 2
            );
        }
        position += 1;
        // Amplitude in centimetres; negative phase lags wrap through Greenwich zero.
        let amplitude = f[3].parse::<f64>()? * 10.;
        let phase = f[4].parse::<f64>()?;
        ensure!(
            (0.0..=65535.).contains(&amplitude) && (-180.0..=180.).contains(&phase),
            "invalid harmonic on line {}",
            i + 2
        );
        samples.push(Harmonic::new(
            amplitude.round() as u16,
            ((phase * 100.).round() as i32).rem_euclid(36000) as u16,
        )?);
    }
    ensure!(
        !columns.is_empty() && position == columns.len(),
        "incomplete gauge"
    );
    let stations = groups
        .into_iter()
        .zip(samples.chunks_exact(columns.len()))
        .map(|((id, point, gauge), harmonics)| Station {
            id,
            name: id,
            point,
            gauge,
            harmonics,
        })
        .collect::<Vec<_>>();
    Ok(stations::encode(&columns, &stations)?)
}

pub fn pack(input: &Path, output: &Path) -> Result<()> {
    let csv = fs::read_to_string(input)?;
    let payload = convert(&csv)?;
    let revision = omnipotent_sync::hex(&omnipotent_sync::sha256(csv.as_bytes()));
    let attribution = "Hart-Davis, Dettmering & Seitz (2025), TICON-4: TIdal CONstants based on GESLA-4 sea-level records, SEANOE, doi:10.17882/109129. Adapted to OMNIBIN; amplitudes rounded to millimetres and phases to 0.01 degrees.";
    let resource = Resource {
        id: ResourceId {
            source: SourceId::new("seanoe")?,
            key: ResourceKey::new("10.17882/109129")?,
        },
        title: "TICON-4 global tidal constants".into(),
        kind: ResourceKind::TideStations,
        media_type: TIDE_STATIONS_MEDIA_TYPE.into(),
        provenance: Provenance {
            origin_uri: Some("https://doi.org/10.17882/109129".into()),
            language: None,
            revision: Some(Revision {
                id: RevisionId::new(revision)?,
                modified: None,
            }),
            licenses: vec![License {
                identifier: "CC-BY-4.0".into(),
                name: Some("Creative Commons Attribution 4.0 International".into()),
                url: Some("https://creativecommons.org/licenses/by/4.0/".into()),
                attribution: Some(attribution.into()),
            }],
            extra: Default::default(),
        },
        payload: ObjectRef {
            object: LocalId::new("stations")?,
            length: payload.len() as u64,
        },
    };
    let mut file = resources::encode_directory(&[resource])?;
    file.extend(payload);
    resources::validate(&file)?;
    let mut temp =
        tempfile::NamedTempFile::new_in(output.parent().context("missing output directory")?)?;
    temp.write_all(&file)?;
    temp.as_file().sync_all()?;
    temp.persist_noclobber(output)?;
    Ok(())
}

#[test]
fn ticon_units_metadata_and_incomplete_gauges() {
    use std::fmt::Write;
    let mut csv = format!("{HEADER}\n");
    for n in 0..257 {
        writeln!(
            csv,
            "51.5,-1.5,C{n},12.34,-1.25,0,0,0,100,1,2020,2021,gesla4,port,Coastal,GBR,Good,MSL"
        )
        .unwrap();
    }
    let second = csv.split_once('\n').unwrap().1.replace(",port,", ",other,");
    csv.push_str(&second);
    let bytes = convert(&csv).unwrap();
    let table = stations::Stations::parse(&bytes).unwrap();
    let gauge = table.get("port").unwrap();
    assert_eq!(table.columns().len(), 257);
    assert_eq!(table.iter().len(), 2);
    assert_eq!(gauge.gauge.datum, "MSL");
    assert_eq!(gauge.harmonics[0], Harmonic::new(123, 35875).unwrap());
    assert!(convert(&csv.replacen("C1,", "C0,", 1)).is_err());
    assert!(convert(&csv.replacen("port,", "other,", 1)).is_err());
    assert!(convert(csv.trim_end().rsplit_once('\n').unwrap().0).is_err());
}
