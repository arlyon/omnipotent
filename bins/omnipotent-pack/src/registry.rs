//! Static release publisher and host adapter for the same sync transaction as firmware.
use anyhow::{Context, Result, bail, ensure};
use omnipotent_format::{
    Collection, DocumentId, bundle,
    package::{MAX_RECORD_BYTES, ResourceKind},
    pmtiles, stations, v1,
};
use omnipotent_sync::{
    self as sync, Error, Hash, Index, MAX_INDEX, Release, SLOT, SignedIndex, Store, Watch, decode,
    hex,
};
use ring::{
    digest,
    signature::{Ed25519KeyPair, KeyPair},
};
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::Duration,
};
use tempfile::NamedTempFile;

#[derive(clap::Args)]
pub struct Options {
    #[command(subcommand)]
    action: Action,
}
#[derive(clap::Subcommand)]
enum Action {
    /// Stage a local immutable release; no network access. PKCS#8 DER key must be outside the root.
    Stage {
        #[arg(long)]
        root: PathBuf,
        #[arg(long)]
        key: PathBuf,
        #[arg(long)]
        id: String,
        #[arg(long)]
        input: PathBuf,
        /// Declare a 512px Terrarium DEM, not an ordinary WebP imagery archive.
        #[arg(long)]
        terrarium: bool,
    },
    /// Export verified active objects without fetching upstream data.
    Mirror {
        #[arg(long)]
        store: PathBuf,
        #[arg(long)]
        root: PathBuf,
        #[arg(long)]
        key: PathBuf,
    },
    /// Check trusted indexes and inventories. Downloads require explicit --apply.
    Sync {
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        store: PathBuf,
        #[arg(long)]
        apply: bool,
    },
}
use sync::Origin;

mod inventory;

pub mod desktop;

fn flush_dir(dir: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    File::open(dir)?.sync_all()?;
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}
fn publish(file: NamedTempFile, path: &Path, replace: bool) -> Result<()> {
    let parent = path.parent().context("no parent")?;
    fs::create_dir_all(parent)?;
    file.as_file().sync_all()?;
    if replace {
        file.persist(path)?;
    } else {
        file.persist_noclobber(path)?;
    }
    flush_dir(parent)?;
    Ok(())
}
fn atomic(path: &Path, data: &[u8], replace: bool) -> Result<()> {
    let dir = path.parent().context("missing parent")?;
    fs::create_dir_all(dir)?;
    let mut file = NamedTempFile::new_in(dir)?;
    file.write_all(data)?;
    publish(file, path, replace)
}
fn lock(dir: &Path) -> Result<File> {
    fs::create_dir_all(dir)?;
    let f = OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(dir.join(".writer.lock"))?;
    f.try_lock().context("another writer is active")?;
    Ok(f)
}
fn hash_copy(input: &mut impl Read, mut output: impl Write) -> Result<String> {
    let mut hash = digest::Context::new(&digest::SHA256);
    let mut buf = vec![0; 128 * 1024];
    loop {
        let n = input.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
        output.write_all(&buf[..n])?;
    }
    Ok(hex(hash.finish().as_ref()))
}
fn signing_key(root: &Path, key: &Path) -> Result<Ed25519KeyPair> {
    ensure!(
        !key.canonicalize()?.starts_with(root.canonicalize()?),
        "signing key inside public root"
    );
    Ed25519KeyPair::from_pkcs8_maybe_unchecked(&fs::read(key)?)
        .map_err(|_| anyhow::anyhow!("invalid Ed25519 PKCS#8"))
}

fn stage(root: &Path, key: &Path, id: String, input: &Path, terrarium: bool) -> Result<()> {
    ensure!(sync::valid_id(&id), "invalid collection id");
    let _guard = lock(root)?;
    let signing = signing_key(root, key)?;
    let pin: &Hash = signing.public_key().as_ref().try_into()?;
    let current = root.join("index.json");
    let mut index = if current.try_exists()? {
        SignedIndex::verify(&fs::read(&current)?, pin)?.into_index()
    } else {
        Index {
            publisher: hex(pin),
            version: sync::VERSION,
            sequence: 0,
            collections: vec![],
        }
    };
    let mut temp = NamedTempFile::new_in(root)?;
    let mut source = File::open(input)?;
    let mut head = [0; 127];
    source.read_exact(&mut head)?;
    source.rewind()?;
    let wrap = if terrarium || head.starts_with(b"PMTiles") {
        pmtiles::wrap(&id, &head, source.metadata()?.len(), terrarium)?
    } else {
        Vec::new()
    };
    let sha256 = hash_copy(&mut wrap.as_slice().chain(source), &mut temp)?;
    let bytes = temp.as_file().metadata()?.len();
    temp.rewind()?;
    let mut prefix = vec![0; v1::HEADER_BYTES];
    temp.read_exact(&mut prefix)?;
    let summary = sync::CollectionSummary::from_page(&id, &prefix)
        .context("invalid collection manifest or mismatched collection id")?;
    prefix.resize(Collection::prefix_bytes(&prefix, bytes)?, 0);
    temp.read_exact(&mut prefix[v1::HEADER_BYTES..])?;
    let model_tag = match Collection::parse(&prefix, bytes)? {
        Collection::Resources(directory) => {
            directory.validate()?;
            for i in 0..directory.count() {
                let item = directory.item(i)?;
                let length = item.range.end - item.range.start;
                temp.seek(SeekFrom::Start(item.range.start))?;
                match item.kind {
                    ResourceKind::Map => {
                        let encoding =
                            pmtiles::encoding(item.media_type).context("unknown map encoding")?;
                        ensure!(length >= 127, "short map");
                        temp.read_exact(&mut head)?;
                        pmtiles::Header::parse_format(&head, length, encoding)?;
                    }
                    ResourceKind::TideStations | ResourceKind::Article => {
                        ensure!(length <= MAX_RECORD_BYTES as u64, "oversize record");
                        let mut raw = vec![0; length as usize];
                        temp.read_exact(&mut raw)?;
                        if item.kind == ResourceKind::TideStations {
                            stations::Stations::parse(&raw)?;
                        } else {
                            ensure!(
                                omnipotent_format::Record::parse(&raw)?.resource_id()? == item.id,
                                "article identity mismatch"
                            );
                        }
                    }
                    _ => {}
                }
            }
            None
        }
        Collection::ArticleSearch(_) => {
            let header = bundle::Header::parse(&prefix[v1::HEADER_BYTES..])?;
            let mut reader = crate::grouped::Reader::open(temp.as_file_mut())?;
            let rows = reader.layout.rows();
            let documents = reader.layout.articles();
            ensure!(rows > 0 && documents > 0, "empty grouped bundle");
            for row in [0, rows - 1] {
                reader.group(row)?;
            }
            for id in [0, documents - 1] {
                reader.article(DocumentId(id))?;
            }
            Some(hex(&header.model_tag()))
        }
    };
    let old = index.collections.iter().find(|v| v.id == id);
    let generation = old
        .map_or(0, |r| r.generation)
        .checked_add(1)
        .context("generation overflow")?;
    let unchanged = old.is_some_and(|r| r.sha256 == sha256);
    let r = Release {
        id: id.clone(),
        format: "omnibin".into(),
        model_tag,
        summary,
        generation,
        bytes,
        sha256,
    };
    let object = root.join(r.path()?);
    if object.try_exists()? {
        ensure!(
            hash_copy(&mut File::open(&object)?, std::io::sink())? == r.sha256,
            "corrupt object already present"
        );
    } else {
        publish(temp, &object, false)?;
    }
    if unchanged {
        inventory::stage_inventory(root, &signing, &index)?;
        println!("unchanged {id}");
        return Ok(());
    }
    index.collections.retain(|r| r.id != id);
    index.collections.push(r);
    index.collections.sort_by(|a, b| a.id.cmp(&b.id));
    index.sequence = index.sequence.checked_add(1).context("sequence overflow")?;
    let signature = hex(signing.sign(&index.message()?).as_ref());
    let signed = serde_json::to_vec(&SignedIndex { index, signature })?;
    let checked = SignedIndex::verify(&signed, pin)?;
    let history = root.join(format!("collections/{id}/releases/{generation}.json"));
    if history.try_exists()? {
        ensure!(
            fs::read(&history)? == signed,
            "immutable release already exists with different bytes"
        );
    } else {
        atomic(&history, &signed, false)?;
    }
    // A failed inventory validation must not advance the publisher index.
    inventory::stage_inventory(root, &signing, &checked)?;
    atomic(&current, &signed, true)?;
    println!(
        "publisher={} sequence={} id={id} generation={generation} bytes={bytes}",
        checked.publisher, checked.sequence
    );
    Ok(())
}

struct Disk(PathBuf);
fn io<T>(_: T) -> Error {
    Error::Io
}
impl Disk {
    fn object(&self, key: &Hash) -> PathBuf {
        self.0.join(hex(key))
    }
    fn partial(&self, key: &Hash) -> PathBuf {
        self.object(key).with_extension("part")
    }
    fn path(&self, key: &Hash) -> sync::Result<PathBuf> {
        let path = self.object(key);
        Ok(if path.try_exists().map_err(io)? {
            path
        } else {
            self.partial(key)
        })
    }
    fn pointer(&self, scope: &Hash, slot: usize) -> PathBuf {
        self.0.join(format!("active-{}-{slot}", hex(scope)))
    }
}
impl Store for Disk {
    fn slots(&mut self, scope: &Hash) -> sync::Result<[[u8; SLOT]; 2]> {
        let mut result = [[0; SLOT]; 2];
        for (slot, record) in result.iter_mut().enumerate() {
            let path = self.pointer(scope, slot);
            if path.try_exists().map_err(io)? {
                let mut f = File::open(path).map_err(io)?;
                if f.metadata().map_err(io)?.len() == SLOT as u64 {
                    f.read_exact(record).map_err(io)?;
                }
            }
        }
        Ok(result)
    }
    fn available(&self) -> sync::Result<u64> {
        fs2::available_space(&self.0).map_err(io)
    }
    fn staged_len(&self, d: &Hash) -> sync::Result<u64> {
        let p = self.path(d)?;
        if !p.try_exists().map_err(io)? {
            return Ok(0);
        }
        Ok(fs::metadata(p).map_err(io)?.len())
    }
    fn read(&mut self, d: &Hash, offset: u64, dst: &mut [u8]) -> sync::Result<usize> {
        let mut f = File::open(self.path(d)?).map_err(io)?;
        f.seek(SeekFrom::Start(offset)).map_err(io)?;
        f.read(dst).map_err(io)
    }
    fn append(&mut self, d: &Hash, offset: u64, data: &[u8]) -> sync::Result<()> {
        if self.object(d).try_exists().map_err(io)? {
            return Err(Error::Integrity);
        }
        let mut f = OpenOptions::new()
            .create(true)
            .append(true)
            .open(self.partial(d))
            .map_err(io)?;
        if f.metadata().map_err(io)?.len() != offset {
            return Err(Error::Conflict);
        }
        f.write_all(data).map_err(io)
    }
    fn discard_staging(&mut self, d: &Hash) -> sync::Result<()> {
        let p = self.partial(d);
        if p.try_exists().map_err(io)? {
            fs::remove_file(p).map_err(io)?;
        }
        Ok(())
    }
    fn promote(&mut self, d: &Hash) -> sync::Result<()> {
        let object = self.object(d);
        if !object.try_exists().map_err(io)? {
            let part = self.partial(d);
            File::open(&part).map_err(io)?.sync_all().map_err(io)?;
            fs::rename(part, object).map_err(io)?;
        }
        flush_dir(&self.0).map_err(io)
    }
    fn commit(&mut self, scope: &Hash, slot: usize, record: &[u8; SLOT]) -> sync::Result<()> {
        atomic(&self.pointer(scope, slot), record, true).map_err(io)
    }
}

struct Http<'a> {
    agent: &'a ureq::Agent,
    base: &'a str,
    body: Option<ureq::BodyReader<'static>>,
}
impl sync::Remote for Http<'_> {
    async fn open(&mut self, path: &str, offset: u64, size: u64) -> sync::Result<()> {
        let mut req = self
            .agent
            .get(format!("{}/{path}", self.base))
            .header("Accept-Encoding", "identity");
        if offset > 0 {
            req = req.header("Range", format!("bytes={offset}-"));
        }
        let res = req.call().map_err(io)?;
        if offset == 0 && res.status() != 200 {
            return Err(Error::Invalid);
        }
        if offset > 0
            && (res.status() != 206
                || res
                    .headers()
                    .get("Content-Range")
                    .and_then(|v| v.to_str().ok())
                    != Some(&format!("bytes {offset}-{}/{size}", size - 1)))
        {
            return Err(Error::Invalid);
        }
        self.body = Some(res.into_body().into_reader());
        Ok(())
    }
    async fn read(&mut self, dst: &mut [u8]) -> sync::Result<usize> {
        self.body.as_mut().ok_or(Error::Io)?.read(dst).map_err(io)
    }
}
#[derive(serde::Serialize, serde::Deserialize)]
struct Cache {
    etag: Option<String>,
    signed: String,
}
fn watch_path(origin: &Origin, dir: &Path) -> PathBuf {
    let name = hex(&sync::sha256(
        format!("{}:{}/index.json", origin.publisher, origin.url).as_bytes(),
    ));
    dir.join(format!("watch-{name}.json"))
}
fn cached(origin: &Origin, dir: &Path) -> Result<Watch> {
    let path = watch_path(origin, dir);
    if !path.try_exists()? {
        return Ok(Watch::default());
    }
    let c: Cache = serde_json::from_slice(&fs::read(path)?)?;
    Ok(Watch {
        bytes: c.signed.into_bytes(),
        etag: c.etag,
    })
}
fn poll(origin: &Origin, agent: &ureq::Agent, dir: &Path) -> Result<sync::Verified> {
    fetch_index(&origin.url, Some(origin), agent, dir)
}
fn fetch_index(
    base: &str,
    origin: Option<&Origin>,
    agent: &ureq::Agent,
    dir: &Path,
) -> Result<sync::Verified> {
    let url = format!("{base}/index.json");
    let uri: ureq::http::Uri = url.parse()?;
    ensure!(
        uri.scheme_str() == Some("https")
            || (uri.scheme_str() == Some("http")
                && matches!(uri.host(), Some("127.0.0.1" | "localhost" | "[::1]"))),
        "expected HTTPS or localhost"
    );
    let mut watch = origin
        .map(|o| cached(o, dir))
        .transpose()?
        .unwrap_or_default();
    let publisher = origin.map(|o| o.publisher.as_str());
    let mut req = agent.get(&url);
    if let Some(tag) = &watch.etag {
        req = req.header("If-None-Match", tag);
    }
    let res = req.call()?;
    if res.status() == 304 {
        return Ok(watch.observe(publisher, None)?);
    }
    ensure!(res.status() == 200, "unexpected index status");
    let etag = res
        .headers()
        .get("ETag")
        .and_then(|v| v.to_str().ok())
        .map(String::from);
    let mut bytes = Vec::new();
    res.into_body()
        .into_reader()
        .take(MAX_INDEX as u64 + 1)
        .read_to_end(&mut bytes)?;
    let discovered;
    let source = if let Some(source) = origin {
        source
    } else {
        discovered = Origin {
            url: base.into(),
            publisher: SignedIndex::claimed_publisher(&bytes)?,
        };
        watch = cached(&discovered, dir)?;
        &discovered
    };
    let path = watch_path(source, dir);
    let index = watch.observe(Some(&source.publisher), Some((etag, bytes)))?;
    let c = Cache {
        etag: watch.etag,
        signed: String::from_utf8(watch.bytes)?,
    };
    atomic(&path, &serde_json::to_vec(&c)?, true)?;
    Ok(index)
}
fn sync_config(config: &Path, store: PathBuf, apply: bool) -> Result<()> {
    let config: inventory::Config = serde_json::from_slice(&fs::read(config)?)?;
    ensure!(
        (!config.indexes.is_empty() || !config.nodes.is_empty())
            && !config.subscriptions.is_empty(),
        "empty watch list"
    );
    let _guard = lock(&store)?;
    let mut disk = Disk(store);
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_body(Some(Duration::from_secs(60)))
        .build()
        .into();
    let mut indexes = Vec::new();
    let mut origins = Vec::new();
    let mut failed = false;
    for origin in &config.indexes {
        match poll(origin, &agent, &disk.0) {
            Ok(index) => {
                indexes.push(index);
                origins.push(origin);
            }
            Err(e) => {
                eprintln!("index unavailable: {e}");
            }
        }
    }
    let model = bundle::Header::new(
        1,
        1,
        &format!(
            "{}@{}",
            omnipotent_embed::MODEL,
            omnipotent_embed::MODEL_REVISION
        ),
        0,
        0,
    )
    .model_tag();
    let mut buf = vec![0; 64 * 1024];
    let nodes = inventory::poll_nodes(&config.nodes, &agent, &disk.0);
    for sub in config.subscriptions {
        let selected = sub.select(&indexes)?;
        let node = inventory::select(&sub, &indexes, &nodes)?;
        let node = node.filter(|(_, _, statement)| {
            selected.is_none_or(|(_, r)| r.generation <= statement.release.generation)
        });
        if let Some((i, proof, verified)) = node {
            let r = &verified.release;
            inventory::check_floor(&disk.0, &sub, r)?;
            let pending = sync::needed(&mut disk, &sub, r, &model)?;
            println!(
                "{} generation={} bytes={} update={pending}",
                r.id, r.generation, r.bytes
            );
            inventory::retain(&disk.0, &sub, &proof)?;
            if pending && apply {
                let mut remote = Http {
                    agent: &agent,
                    base: &config.nodes[i].url,
                    body: None,
                };
                embassy_futures::block_on(sync::install_statement(
                    &mut disk,
                    &mut remote,
                    &sub,
                    &verified,
                    &model,
                    &mut buf,
                ))?;
                println!("activated {} {}", r.id, r.sha256);
            }
            continue;
        }
        let Some((i, r)) = selected else {
            eprintln!("{} not advertised", sub.id);
            failed = true;
            continue;
        };
        inventory::check_floor(&disk.0, &sub, r)?;
        let pending = sync::needed(&mut disk, &sub, r, &model)?;
        println!(
            "{} generation={} bytes={} update={pending}",
            r.id, r.generation, r.bytes
        );
        if pending && apply {
            let mut remote = Http {
                agent: &agent,
                base: &origins[i].url,
                body: None,
            };
            embassy_futures::block_on(sync::install(
                &mut disk,
                &mut remote,
                &sub,
                &indexes[i],
                &model,
                &mut buf,
            ))?;
            println!("activated {} {}", r.id, r.sha256);
        }
    }
    if failed {
        bail!("one or more subscriptions unavailable");
    }
    Ok(())
}
pub fn run(options: Options) -> Result<()> {
    match options.action {
        Action::Mirror { store, root, key } => inventory::mirror(&store, &root, &key),
        Action::Stage {
            root,
            key,
            id,
            input,
            terrarium,
        } => stage(&root, &key, id, &input, terrarium),
        Action::Sync {
            config,
            store,
            apply,
        } => sync_config(&config, store, apply),
    }
}
