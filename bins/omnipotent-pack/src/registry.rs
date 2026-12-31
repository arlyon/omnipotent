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
    /// Inspect local OMNIBIN metadata without reading the bulk payload.
    Inspect {
        #[arg(long)]
        input: PathBuf,
    },
    /// Stage releases offline. Supply a PKCS#8 DER key outside the root, or --key - for stdin.
    Stage {
        #[arg(long)]
        root: PathBuf,
        #[arg(long)]
        key: PathBuf,
        /// JSON array of {id, input, manifest?, terrarium?}; paths relative to the batch file.
        #[arg(long, conflicts_with_all = ["id", "input", "manifest", "terrarium"])]
        batch: Option<PathBuf>,
        #[arg(long, required_unless_present = "batch")]
        id: Option<String>,
        #[arg(long, required_unless_present = "batch")]
        input: Option<PathBuf>,
        /// Collection manifest JSON to embed before hashing, e.g. map attribution.
        #[arg(long)]
        manifest: Option<PathBuf>,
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
    let bytes = if key == Path::new("-") {
        let mut bytes = Vec::new();
        std::io::stdin().lock().read_to_end(&mut bytes)?;
        bytes
    } else {
        ensure!(
            !key.canonicalize()?.starts_with(root.canonicalize()?),
            "signing key inside public root"
        );
        fs::read(key)?
    };
    Ed25519KeyPair::from_pkcs8_maybe_unchecked(&bytes)
        .map_err(|_| anyhow::anyhow!("invalid Ed25519 PKCS#8"))
}

fn inspect(
    file: &mut File,
    expected: Option<&str>,
) -> Result<(String, sync::CollectionSummary, Vec<u8>)> {
    let bytes = file.metadata()?.len();
    let mut prefix = vec![0; v1::HEADER_BYTES];
    file.rewind()?;
    file.read_exact(&mut prefix)?;
    let manifest = omnipotent_format::Manifest::read(&prefix)?
        .context("missing collection metadata: provide --manifest FILE when staging")?;
    ensure!(
        expected.is_none_or(|id| id == manifest.id),
        "mismatched collection id"
    );
    prefix.resize(Collection::prefix_bytes(&prefix, bytes)?, 0);
    file.read_exact(&mut prefix[v1::HEADER_BYTES..])?;
    let summary = sync::CollectionSummary::inspect(&manifest.id, &prefix, bytes, |offset, dst| {
        file.seek(SeekFrom::Start(offset)).map_err(io)?;
        file.read_exact(dst).map_err(io)
    })?
    .context("missing collection metadata")?;
    Ok((manifest.id, summary, prefix))
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct StageInput {
    id: String,
    input: PathBuf,
    #[serde(default)]
    terrarium: bool,
    manifest: Option<PathBuf>,
}

/// Explicit digest-pinned withdrawals can accompany replacements in the same
/// signed snapshot. Nothing is deleted from immutable release history.
#[derive(serde::Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Change {
    Put(StageInput),
    Withdraw { withdraw: String, sha256: String },
}

fn stage(root: &Path, key: &Path, changes: Vec<Change>) -> Result<()> {
    let mut inputs = Vec::new();
    let mut withdrawals = std::collections::BTreeMap::new();
    for change in changes {
        match change {
            Change::Put(item) => inputs.push(item),
            Change::Withdraw { withdraw, sha256 } => {
                ensure!(
                    sync::valid_id(&withdraw) && withdrawals.insert(withdraw, sha256).is_none(),
                    "invalid or repeated withdrawal"
                );
            }
        }
    }
    let mut ids = std::collections::BTreeSet::new();
    ensure!(!inputs.is_empty(), "empty staging batch");
    for item in &inputs {
        ensure!(
            sync::valid_id(&item.id)
                && !withdrawals.contains_key(&item.id)
                && ids.insert(item.id.clone()),
            "invalid or repeated collection id: {}",
            item.id
        );
    }
    let _guard = lock(root)?;
    let signing = signing_key(root, key)?;
    let pin: &Hash = signing.public_key().as_ref().try_into()?;
    let current = root.join("index.json");
    let mut index = if current.try_exists()? {
        load_pages(SignedIndex::verify(&fs::read(&current)?, pin)?, root)?.into_index()
    } else {
        Index {
            publisher: hex(pin),
            version: sync::VERSION,
            sequence: 0,
            collections: vec![],
            pages: vec![],
        }
    };
    for (name, sha) in &withdrawals {
        ensure!(
            index
                .collections
                .iter()
                .any(|r| r.issuer(&index.publisher) == index.publisher
                    && r.id == *name
                    && r.sha256 == *sha),
            "missing or changed withdrawal: {name}"
        );
    }
    let mut changed = Vec::new();
    for item in inputs {
        let id = item.id.clone();
        if let Some(release) = prepare_release(root, &signing, &index, item)
            .with_context(|| format!("preparing {id}"))?
        {
            changed.push(release);
        }
    }
    if changed.is_empty() {
        ensure!(
            withdrawals.is_empty(),
            "withdrawals require a replacement release"
        );
        return Ok(());
    }
    index.collections.retain(|r| {
        r.issuer(&index.publisher) != index.publisher
            || (!withdrawals.contains_key(&r.id) && !changed.iter().any(|c| c.id == r.id))
    });
    let history: Vec<_> = changed
        .iter()
        .map(|r| {
            (
                root.join(format!(
                    "collections/{}/releases/{}.json",
                    r.id, r.generation
                )),
                r.id.clone(),
                r.generation,
                r.bytes,
            )
        })
        .collect();
    index.collections.extend(changed);
    index.collections.sort_by(|a, b| a.id.cmp(&b.id));
    index.sequence = index.sequence.checked_add(1).context("sequence overflow")?;
    let signed = inventory::publish_index(root, &signing, &index)?;
    for (file, ..) in &history {
        ensure!(
            !file.try_exists()? || fs::read(file)? == signed,
            "immutable release already exists with different bytes: {}",
            file.display()
        );
    }
    for (file, ..) in &history {
        if !file.try_exists()? {
            atomic(file, &signed, false)?;
        }
    }
    atomic(&current, &signed, true)?;
    for (_, id, generation, bytes) in history {
        println!(
            "publisher={} sequence={} id={id} generation={generation} bytes={bytes}",
            index.publisher, index.sequence
        );
    }
    Ok(())
}

fn prepare_release(
    root: &Path,
    signing: &Ed25519KeyPair,
    index: &Index,
    item: StageInput,
) -> Result<Option<Release>> {
    let StageInput {
        id,
        input,
        terrarium,
        manifest,
    } = item;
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
    // Inject editorial data before hashing. Native archives remain byte-for-byte
    // identical, and an upstream file is never rewritten in place.
    let mut stream = wrap.as_slice().chain(source);
    let mut page = vec![0; v1::HEADER_BYTES];
    stream.read_exact(&mut page)?;
    let mut redistributable = false;
    if let Some(path) = manifest {
        // Permission belongs to the signed release. Never infer it from the file type.
        let mut input: serde_json::Value = serde_json::from_reader(File::open(path)?)?;
        if let Some(value) = input
            .as_object_mut()
            .and_then(|obj| obj.remove("redistributable"))
        {
            redistributable = value.as_bool().context("redistributable must be boolean")?;
        }
        let description: omnipotent_format::Manifest = serde_json::from_value(input)?;
        ensure!(
            !redistributable || !description.provenance.licenses.is_empty(),
            "redistribution requires recorded rights"
        );
        ensure!(
            description.id == id,
            "manifest id differs from publication id"
        );
        if let Some(existing) = omnipotent_format::Manifest::read(&page)? {
            ensure!(
                existing.id == id && existing.kind == description.kind,
                "cannot change collection identity or kind"
            );
            ensure!(
                existing
                    .provenance
                    .licenses
                    .iter()
                    .all(|l| description.provenance.licenses.contains(l)),
                "cannot discard existing licence or attribution"
            );
        }
        description.write(&mut page)?;
    }
    let sha256 = hash_copy(&mut page.as_slice().chain(stream), &mut temp)?;
    let bytes = temp.as_file().metadata()?.len();
    let (_, metadata, prefix) = inspect(temp.as_file_mut(), Some(&id))?;
    ensure!(
        metadata
            .provenance
            .licenses
            .iter()
            .all(|l| !l.identifier.trim().is_empty()),
        "empty licence identifier"
    );
    ensure!(
        !metadata
            .members
            .iter()
            .any(|m| m.id == id && m.publisher == index.publisher),
        "pack references itself"
    );
    match Collection::parse(&prefix, bytes)? {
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
        }
        Collection::ArticleSearch(_) => {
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
        }
    };
    let old = index
        .collections
        .iter()
        .find(|v| v.id == id && v.issuer(&index.publisher) == index.publisher);
    let generation = old
        .map_or(0, |r| r.generation)
        .checked_add(1)
        .context("generation overflow")?;
    let unchanged = old.is_some_and(|r| {
        r.sha256 == sha256 && r.proof.is_some() && r.shareable() == redistributable
    });
    let mut r = Release {
        proof: None,
        id: id.clone(),
        format: "omnibin".into(),
        summary: Some(metadata),
        generation,
        bytes,
        sha256,
    };
    r.proof = Some(sync::inventory::Proof {
        publisher: index.publisher.clone(),
        redistributable,
        signature: hex(signing
            .sign(&r.signing_message(&index.publisher, redistributable)?)
            .as_ref()),
    });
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
        println!("unchanged {id}");
        return Ok(None);
    }
    Ok(Some(r))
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
fn load_pages(index: sync::Verified, root: &Path) -> sync::Result<sync::Verified> {
    index.hydrate(|p| fs::read(root.join(p.path())).map_err(io))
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
    let publisher =
        sync::catalog::native_pin(base).or_else(|| origin.map(|o| o.publisher.as_str()));
    let mut req = agent.get(&url);
    if let Some(tag) = &watch.etag {
        req = req.header("If-None-Match", tag);
    }
    let res = req.call()?;
    if res.status() == 304 {
        return Ok(load_pages(watch.observe(publisher, None)?, dir)?);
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
            publisher: match publisher {
                Some(key) => key.into(),
                None => SignedIndex::claimed_publisher(&bytes)?,
            },
        };
        watch = cached(&discovered, dir)?;
        &discovered
    };
    let path = watch_path(source, dir);
    let mut historical = None;
    let prior = if watch.bytes.is_empty() {
        None
    } else {
        match watch.observe(Some(&source.publisher), None) {
            Ok(index) => Some(load_pages(index, dir)?),
            Err(Error::Invalid) => {
                historical = Some(std::mem::take(&mut watch.bytes));
                None
            }
            Err(e) => return Err(e.into()),
        }
    };
    let index = watch.observe(publisher.or(Some(&source.publisher)), Some((etag, bytes)))?;
    for (position, page) in index.pages.iter().enumerate() {
        let local = dir.join(page.path());
        if local.try_exists()? {
            continue;
        }
        let response = agent.get(format!("{base}/{}", page.path())).call()?;
        ensure!(response.status() == 200, "unexpected page status");
        let mut raw = Vec::new();
        response
            .into_body()
            .into_reader()
            .take(page.bytes as u64 + 1)
            .read_to_end(&mut raw)?;
        index.page(position, &raw)?;
        atomic(&local, &raw, true)?;
    }
    let index = load_pages(index, dir)?;
    if let Some(raw) = historical {
        sync::migration::check_floor(&raw, &decode(&source.publisher)?, &index)?;
    }
    if let Some(old) = prior {
        index.check_releases(&old)?;
    }
    let c = Cache {
        etag: watch.etag,
        signed: String::from_utf8(watch.bytes)?,
    };
    atomic(&path, &serde_json::to_vec(&c)?, true)?;
    Ok(index)
}
pub fn registry_agent() -> ureq::Agent {
    ureq::Agent::config_builder()
        .max_redirects(0)
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(20)))
        // A body budget expires even while a large download is progressing.
        // Bound individual transport reads instead, so stalled peers still fail.
        .timeout_per_read(Some(Duration::from_secs(60)))
        .build()
        .into()
}

fn sync_config(config: &Path, store: PathBuf, apply: bool) -> Result<()> {
    let config: sync::Config = serde_json::from_slice(&fs::read(config)?)?;
    ensure!(
        !config.indexes.is_empty() && !config.subscriptions.is_empty(),
        "empty watch list"
    );
    let _guard = lock(&store)?;
    let mut disk = Disk(store);
    let agent = registry_agent();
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
    for sub in config.subscriptions {
        let selected = sub.select(&indexes)?;
        let Some((i, r)) = selected else {
            eprintln!("{} not advertised", sub.id);
            failed = true;
            continue;
        };
        inventory::retain(&disk.0, &sub, r)?;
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
        Action::Inspect { input } => {
            let mut file = File::open(input)?;
            let (id, summary, _) = inspect(&mut file, None)?;
            println!(
                "{}",
                serde_json::json!({"id":id,"bytes":file.metadata()?.len(),"summary":summary})
            );
            Ok(())
        }
        Action::Stage {
            root,
            key,
            id,
            input,
            terrarium,
            manifest,
            batch,
        } => {
            let entries = if let Some(path) = batch {
                let dir = path.parent().context("missing batch directory")?;
                let mut rows: Vec<Change> = serde_json::from_reader(File::open(&path)?)?;
                for row in &mut rows {
                    if let Change::Put(item) = row {
                        item.input = dir.join(&item.input);
                        item.manifest = item.manifest.as_ref().map(|m| dir.join(m));
                    }
                }
                rows
            } else {
                vec![Change::Put(StageInput {
                    id: id.context("expected collection id")?,
                    input: input.context("expected input")?,
                    terrarium,
                    manifest,
                })]
            };
            stage(&root, &key, entries)
        }
        Action::Sync {
            config,
            store,
            apply,
        } => sync_config(&config, store, apply),
    }
}

#[cfg(test)]
mod transport_tests {
    use super::*;
    use std::{net::TcpListener, thread};

    #[test]
    fn registry_transport_times_out_stalls_not_active_bodies() {
        let agent = registry_agent();
        assert_eq!(
            agent.config().timeout_per_read(),
            Some(Duration::from_secs(60))
        );
        assert_eq!(agent.config().timeouts().recv_body, None);
        assert_eq!(agent.config().timeouts().global, None);
        assert_eq!(agent.config().timeouts().per_call, None);
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/object", listener.local_addr().unwrap());
        let server = thread::spawn(move || {
            for stalled in [false, true] {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut request = Vec::new();
                while !request.ends_with(b"\r\n\r\n") {
                    let mut byte = [0];
                    stream.read_exact(&mut byte).unwrap();
                    request.push(byte[0]);
                }
                stream
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\n")
                    .unwrap();
                if stalled {
                    thread::sleep(Duration::from_secs(4));
                } else {
                    for _ in 0..5 {
                        thread::sleep(Duration::from_millis(550));
                        stream.write_all(b"x").unwrap();
                        stream.flush().unwrap();
                    }
                }
            }
        });
        // Compress the production read budget for a fast loopback regression.
        // The active body takes longer than this budget in total.
        let read = || {
            let mut bytes = Vec::new();
            agent
                .get(&url)
                .config()
                .timeout_per_read(Some(Duration::from_secs(2)))
                .build()
                .call()
                .unwrap()
                .into_body()
                .into_reader()
                .read_to_end(&mut bytes)
                .map(|_| bytes)
        };
        assert_eq!(read().unwrap(), b"xxxxx");
        assert!(read().is_err());
        server.join().unwrap();
    }

    #[test]
    fn registry_catalogue_scale_capacity() {
        use std::time::Instant;
        let key = Ed25519KeyPair::from_seed_unchecked(&[17; 32]).unwrap();
        let publisher = hex(key.public_key().as_ref());
        for count in [100, 1_000, 10_000] {
            let mut index = Index {
                version: 1,
                publisher: publisher.clone(),
                sequence: 1,
                collections: Vec::new(),
                pages: Vec::new(),
            };
            for i in 0..count {
                let mut row: Release = serde_json::from_value(serde_json::json!({
                    "id": format!("region-{i:05}-map"), "generation": 1,
                    "bytes": 2_641_755_724u64, "sha256": "ab".repeat(32),
                    "format": "omnibin",
                    "summary": {"title": format!("Region {i} offline map"), "kind": "map",
                        "description": "Full-detail vector tiles with source attribution and offline coverage"}
                })).unwrap();
                if i % 100 == 0 {
                    row.summary.as_mut().unwrap().kind = "pack".into();
                    row.summary.as_mut().unwrap().members = (0..200)
                        .map(|member| sync::discovery::Member {
                            publisher: publisher.clone(),
                            id: format!("region-{member:05}-map"),
                        })
                        .collect();
                }
                if i % 10 == 0 {
                    let other = Ed25519KeyPair::from_seed_unchecked(&[19; 32]).unwrap();
                    let issuer = hex(other.public_key().as_ref());
                    row.proof = Some(sync::inventory::Proof {
                        signature: hex(other
                            .sign(&row.signing_message(&issuer, true).unwrap())
                            .as_ref()),
                        publisher: issuer,
                        redistributable: true,
                    });
                }
                index.collections.push(row);
            }
            let started = Instant::now();
            let signed = index
                .publish(|message| key.sign(message).as_ref().try_into().unwrap())
                .unwrap();
            eprintln!(
                "scale releases={count} elapsed_ms={} root={}",
                started.elapsed().as_millis(),
                signed.len()
            );
            assert!(signed.len() <= MAX_INDEX);
            let verified = SignedIndex::verify(&signed, &decode(&publisher).unwrap()).unwrap();
            assert!(verified.pages.is_empty());
            assert_eq!(verified.collections, index.collections);
        }
    }
}
