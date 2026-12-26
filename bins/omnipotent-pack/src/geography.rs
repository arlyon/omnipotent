use anyhow::{Context, Result, bail, ensure};
use omnipotent_format::{
    geo::{Bounds, CAPACITY, FAN, MAGIC, PAGE, Point},
    pmtiles::{self, Entry, Header, Section},
};
use omnipotent_index::geo::Spatial;
use serde_json::json;
use std::{
    collections::BTreeSet,
    fs::File,
    io::{BufRead, BufReader, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
};

#[derive(clap::Args)]
pub struct Options {
    #[command(subcommand)]
    command: Action,
}
#[derive(clap::Subcommand)]
enum Action {
    /// Headerless CSV: local document ID, latitude, longitude.
    Build {
        input: PathBuf,
        output: PathBuf,
        #[arg(long)]
        generation: String,
    },
    /// Resolve a coordinate to nearby resources in a generation-bound sidecar.
    Near {
        input: PathBuf,
        #[arg(long)]
        generation: String,
        #[arg(long)]
        at: Point,
        #[arg(long, default_value_t = 20_100_000.)]
        metres: f64,
    },
    /// West, south, east, north in degrees; west > east crosses the date line.
    Viewport {
        input: PathBuf,
        #[arg(long)]
        generation: String,
        #[arg(long, num_args = 4, allow_negative_numbers = true)]
        bbox: Vec<f64>,
    },
    /// Describe PMTiles v3 maps or extract a local MVT tile at a geo: URI.
    Map {
        #[arg(required = true)]
        input: Vec<PathBuf>,
        #[arg(long)]
        at: Option<Point>,
        #[arg(long, default_value_t = 31)]
        zoom: u8,
        #[arg(long, requires = "at")]
        output: Option<PathBuf>,
    },
    /// Generate a local review catalog for maps, search bundles and typed resource collections.
    Catalog {
        #[arg(required = true)]
        input: Vec<PathBuf>,
    },
}
fn generation(text: &str) -> Result<[u8; 32]> {
    ensure!(text.len() == 64 && text.is_ascii(), "expected SHA-256 hex");
    let mut bytes = [0; 32];
    for (i, v) in bytes.iter_mut().enumerate() {
        *v = u8::from_str_radix(&text[i * 2..i * 2 + 2], 16)?;
    }
    Ok(bytes)
}
fn build(input: impl BufRead, out: &mut impl Write, digest: [u8; 32]) -> Result<()> {
    let mut points = Vec::new();
    let mut seen = BTreeSet::new();
    for row in input.lines() {
        let row = row?;
        let mut fields = row.split(',');
        let id: u32 = fields.next().context("missing ID")?.parse()?;
        let point = Point::new(
            fields.next().context("missing lat")?.parse()?,
            fields.next().context("missing lon")?.parse()?,
        )
        .context("invalid coordinate")?;
        ensure!(
            fields.next().is_none() && seen.insert(id),
            "extra column or duplicate ID {id}"
        );
        points.push((point.key(), id, point));
    }
    points.sort_unstable_by_key(|p| (p.0, p.1));
    out.write_all(MAGIC)?;
    out.write_all(&digest)?;
    out.write_all(&[1])?;
    out.write_all(&u32::try_from(points.len())?.to_le_bytes())?;
    let mut boxes = Vec::new();
    for group in points.chunks(CAPACITY as usize) {
        let mut page = [0; PAGE];
        let mut bounds = Bounds::point(group[0].2);
        for (row, (_, id, p)) in page.as_chunks_mut::<12>().0.iter_mut().zip(group) {
            row[..8].copy_from_slice(&p.bytes());
            row[8..].copy_from_slice(&id.to_le_bytes());
            bounds = bounds.envelope(Bounds::point(*p));
        }
        out.write_all(&page)?;
        boxes.push(bounds);
    }
    while boxes.len() > 1 {
        let mut next = Vec::new();
        for group in boxes.chunks(FAN as usize) {
            let mut page = [0; PAGE];
            let mut bounds = group[0];
            for (row, b) in page.as_chunks_mut::<16>().0.iter_mut().zip(group) {
                row.copy_from_slice(&b.bytes());
                bounds = bounds.envelope(*b);
            }
            out.write_all(&page)?;
            next.push(bounds);
        }
        boxes = next;
    }
    Ok(())
}
fn header(file: &mut File) -> Result<Header> {
    let mut raw = [0; 127];
    file.rewind()?;
    file.read_exact(&mut raw)?;
    Ok(Header::parse(&raw, file.metadata()?.len())?)
}
fn block(file: &mut File, s: Section, gzip: bool) -> Result<Vec<u8>> {
    const MAX: u64 = 8 << 20;
    ensure!(s.len <= MAX, "oversized map block");
    file.seek(SeekFrom::Start(s.start))?;
    let mut data = vec![0; s.len as usize];
    file.read_exact(&mut data)?;
    if gzip {
        let mut decoded = Vec::new();
        flate2::read::GzDecoder::new(data.as_slice())
            .take(MAX + 1)
            .read_to_end(&mut decoded)?;
        ensure!(
            !decoded.is_empty() && decoded.len() <= MAX as usize,
            "invalid decompressed size"
        );
        return Ok(decoded);
    }
    Ok(data)
}
fn tile(file: &mut File, h: &Header, p: Point, z: u8) -> Result<Option<(u32, u32, Vec<u8>)>> {
    if !h.bounds.contains(p) || !(h.min..=h.max).contains(&z) || p.lat().abs() > 85.0511287798066 {
        return Ok(None);
    }
    let n = 1u32 << z;
    let x = (((p.lon() + 180.) / 360. * f64::from(n)) as u32).min(n - 1);
    let y =
        (((1. - p.lat().to_radians().tan().asinh() / std::f64::consts::PI) * 0.5 * f64::from(n))
            as u32)
            .min(n - 1);
    let target = pmtiles::tile_id(z, x, y)?;
    let mut section = h.root;
    for _ in 0..4 {
        let bytes = block(file, section, h.directory_gzip)?;
        match pmtiles::lookup(h, &bytes, target)? {
            None => return Ok(None),
            Some(Entry::Directory(s)) => section = s,
            Some(Entry::Tile(s)) => return Ok(Some((x, y, block(file, s, h.tile_gzip)?))),
        }
    }
    bail!("excessive PMTiles directory depth")
}
fn describe(h: Header) -> serde_json::Value {
    json!({"format":"pmtiles","version":3,"tile_type":"mvt","bbox":h.bounds.degrees(),"min_zoom":h.min,"max_zoom":h.max})
}
fn binary_catalog(f: &mut File) -> Result<serde_json::Value> {
    use omnipotent_format::{Collection, DocumentId, Record, bundle, v1};
    let size = f.metadata()?.len();
    f.rewind()?;
    let mut raw = vec![0; 32];
    f.read_exact(&mut raw)?;
    if raw.starts_with(&v1::MAGIC) {
        raw.resize(v1::HEADER_BYTES, 0);
        f.read_exact(&mut raw[32..])?;
        raw.resize(Collection::prefix_bytes(&raw, size)?, 0);
        f.read_exact(&mut raw[v1::HEADER_BYTES..])?;
        let mut info = match Collection::parse(&raw, size)? {
            Collection::Resources(directory) => {
                directory.validate()?;
                let mut kinds = std::collections::BTreeMap::new();
                for i in 0..directory.count() {
                    *kinds.entry(directory.item(i)?.kind).or_insert(0u32) += 1;
                }
                json!({"format":"omnibin", "version":1,
                    "resources":directory.count(), "kinds":kinds})
            }
            Collection::ArticleSearch(layout) => {
                let h = bundle::Header::parse(&raw[v1::HEADER_BYTES..])?;
                json!({"format":"omnibin", "version":1, "model_tag":h.model_tag(),
                    "articles":layout.articles(), "passages":layout.rows(), "dimensions":bundle::DIMENSIONS})
            }
        };
        if let Some(manifest) = omnipotent_format::Manifest::read(&raw)? {
            info["manifest"] = serde_json::to_value(manifest)?;
        }
        return Ok(info);
    }
    let h = bundle::Header::parse(&raw)?;
    raw.resize(h.directory_len(), 0);
    f.read_exact(&mut raw[32..])?;
    let directory = bundle::Directory::parse(&raw)?;
    let mut info = json!({"format":"omnipq8", "model_tag": h.model_tag(),
        "articles": h.article_count(), "passages": directory.rows,
        "dimensions": bundle::DIMENSIONS});
    if h.article_count() > 0 {
        for id in [DocumentId(h.article_count() - 1), DocumentId(0)] {
            f.seek(SeekFrom::Start(directory.article_pair_offset(id)?))?;
            let mut pair = [0; 16];
            f.read_exact(&mut pair)?;
            let range = directory.article_range(id, pair, size)?;
            if id.0 == 0 {
                let len = usize::try_from(range.end - range.start)?;
                ensure!(
                    len <= omnipotent_format::package::MAX_ARTICLE_BYTES,
                    "oversize article"
                );
                let mut article = vec![0; len];
                f.seek(SeekFrom::Start(range.start))?;
                f.read_exact(&mut article)?;
                info["first_resource_source"] = json!(Record::parse(&article)?.resource_id()?.0);
            }
        }
    }
    Ok(info)
}

fn catalog(path: &Path) -> Result<serde_json::Value> {
    let mut f = File::open(path)?;
    let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
    let mut buf = vec![0; 128 * 1024];
    loop {
        let n = f.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    let mut info = match path.extension().and_then(|v| v.to_str()) {
        Some("pmtiles") => describe(header(&mut f)?),
        Some("geojson") => json!({"format":"geojson"}),
        Some("bin") => binary_catalog(&mut f)?,
        Some("geo") => {
            f.rewind()?;
            let mut raw = [0; 45];
            f.read_exact(&mut raw)?;
            ensure!(&raw[..8] == MAGIC && raw[40] == 1, "invalid sidecar");
            let generation: &[u8; 32] = raw[8..40].try_into()?;
            embassy_futures::block_on(Spatial::open(
                crate::index::Source::plain(f.try_clone()?),
                generation,
            ))?;
            json!({"format":"omnigeo1","parent_sha256":hex(generation)})
        }
        _ => bail!("unknown artifact type"),
    };
    info["file"] = json!(
        path.file_name()
            .and_then(|n| n.to_str())
            .context("invalid filename")?
    );
    info["bytes"] = json!(f.metadata()?.len());
    info["sha256"] = json!(hex(hash.finish().as_ref()));
    Ok(info)
}
fn hex(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

pub fn run(options: Options) -> Result<()> {
    match options.command {
        Action::Build {
            input,
            output,
            generation: text,
        } => {
            let mut tmp =
                tempfile::NamedTempFile::new_in(output.parent().unwrap_or(Path::new(".")))?;
            build(
                BufReader::new(File::open(input)?),
                &mut tmp,
                generation(&text)?,
            )?;
            tmp.persist_noclobber(output)?;
        }
        Action::Near {
            input,
            generation: text,
            at,
            metres,
        } => {
            let mut idx = embassy_futures::block_on(Spatial::open(
                crate::index::Source::plain(File::open(input)?),
                &generation(&text)?,
            ))?;
            for hit in embassy_futures::block_on(idx.nearest::<10>(at, metres))? {
                println!("{} {:.3} {}", hit.document, hit.distance, hit.point);
            }
        }
        Action::Viewport {
            input,
            generation: text,
            bbox: b,
        } => {
            let mut idx = embassy_futures::block_on(Spatial::open(
                crate::index::Source::plain(File::open(input)?),
                &generation(&text)?,
            ))?;
            let area = Bounds::new(b[0], b[1], b[2], b[3]).context("invalid bounds")?;
            embassy_futures::block_on(idx.viewport(area, |id, p| println!("{id} {p}")))?;
        }
        Action::Map {
            input,
            at,
            zoom,
            output,
        } => {
            ensure!(zoom <= 31, "invalid zoom");
            let mut maps = Vec::new();
            for path in input {
                let mut f = File::open(&path)?;
                let h = header(&mut f)?;
                if at.is_none() {
                    println!("{}", json!({"file":path,"map":describe(h)}));
                }
                maps.push((path, f, h));
            }
            if let Some(p) = at {
                for z in (0..=zoom).rev() {
                    for (path, f, h) in &mut maps {
                        if let Some((x, y, data)) = tile(f, h, p, z)? {
                            if let Some(dest) = output {
                                File::create_new(dest)?.write_all(&data)?;
                            }
                            println!("{}", json!({"file":path,"zxy":[z,x,y],"bytes":data.len()}));
                            return Ok(());
                        }
                    }
                }
                bail!("no installed map covers {p}");
            }
        }
        Action::Catalog { input } => {
            let mut names = BTreeSet::new();
            let mut entries = Vec::new();
            for path in input {
                ensure!(
                    names.insert(path.file_name().context("invalid filename")?.to_owned()),
                    "duplicate artifact name"
                );
                entries.push(catalog(&path)?);
            }
            for entry in &entries {
                if let Some(parent) = entry.get("parent_sha256") {
                    ensure!(
                        entries.iter().any(|item| &item["sha256"] == parent),
                        "spatial index has no matching generation in catalog"
                    );
                }
            }
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &json!({"version":1,"status":"local-review","artifacts":entries})
                )?
            );
        }
    }
    Ok(())
}
