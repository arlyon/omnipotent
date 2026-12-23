//! Static release publisher and host adapter for the same sync transaction as firmware.
use anyhow::{Context, Result, bail, ensure};
use omnipotent_format::{bundle, pmtiles};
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
    },
    /// Check trusted indexes. Downloads require explicit --apply.
    Sync {
        #[arg(long)]
        config: PathBuf,
        #[arg(long)]
        store: PathBuf,
        #[arg(long)]
        apply: bool,
    },
}
use sync::{Config, Origin};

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
fn hash_copy(input: &mut File, mut output: impl Write) -> Result<String> {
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
fn stage(root: &Path, key: &Path, id: String, input: &Path) -> Result<()> {
    ensure!(sync::valid_id(&id), "invalid collection id");
    let _guard = lock(root)?;
    ensure!(
        !key.canonicalize()?.starts_with(root.canonicalize()?),
        "signing key inside registry"
    );
    let signing = Ed25519KeyPair::from_pkcs8_maybe_unchecked(&fs::read(key)?)
        .map_err(|_| anyhow::anyhow!("invalid Ed25519 PKCS#8"))?;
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
    let sha256 = hash_copy(&mut File::open(input)?, &mut temp)?;
    let bytes = temp.as_file().metadata()?.len();
    temp.rewind()?;
    let mut head = [0; 127];
    temp.read_exact(&mut head)?;
    let (format, model_tag) = if head.starts_with(b"PMTiles") {
        pmtiles::Header::parse(&head, bytes)?;
        ("pmtiles-v3", None)
    } else {
        let h = bundle::Header::parse(&head)?;
        ensure!(h.article_count() > 0 && h.clusters() > 0, "empty bundle");
        let mut prefix = vec![0; h.directory_len()];
        temp.rewind()?;
        temp.read_exact(&mut prefix)?;
        let dir = bundle::Directory::parse(&prefix)?;
        let last = omnipotent_format::DocumentId(h.article_count() - 1);
        temp.seek(SeekFrom::Start(dir.article_pair_offset(last)?))?;
        let mut pair = [0; 16];
        temp.read_exact(&mut pair)?;
        dir.article_range(last, pair, bytes)?;
        ("omnibin-v2", Some(hex(&h.model_tag())))
    };
    let old = index.collections.iter().find(|v| v.id == id);
    let generation = old
        .map_or(0, |r| r.generation)
        .checked_add(1)
        .context("generation overflow")?;
    let unchanged = old.is_some_and(|r| r.sha256 == sha256);
    let r = Release {
        id: id.clone(),
        format: format.into(),
        model_tag,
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
fn poll(origin: &Origin, agent: &ureq::Agent, dir: &Path) -> Result<sync::Verified> {
    let pin = decode(&origin.publisher)?;
    let url = format!("{}/index.json", origin.url);
    let uri: ureq::http::Uri = url.parse()?;
    ensure!(
        uri.scheme_str() == Some("https")
            || (uri.scheme_str() == Some("http")
                && matches!(uri.host(), Some("127.0.0.1" | "localhost" | "[::1]"))),
        "expected HTTPS or localhost"
    );
    let name = hex(&sync::sha256(
        format!("{}:{url}", origin.publisher).as_bytes(),
    ));
    let path = dir.join(format!("watch-{name}.json"));
    let mut watch = Watch::default();
    let mut req = agent.get(&url);
    if path.try_exists()? {
        let c: Cache = serde_json::from_slice(&fs::read(&path)?)?;
        watch.bytes = c.signed.into_bytes();
        watch.etag = c.etag;
        if let Some(tag) = &watch.etag {
            req = req.header("If-None-Match", tag);
        }
    }
    let res = req.call()?;
    if res.status() == 304 {
        return Ok(watch.update(&pin, None)?);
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
    let index = watch.update(&pin, Some((etag, bytes)))?;
    let c = Cache {
        etag: watch.etag,
        signed: String::from_utf8(watch.bytes)?,
    };
    atomic(&path, &serde_json::to_vec(&c)?, true)?;
    Ok(index)
}
fn sync_config(config: &Path, store: PathBuf, apply: bool) -> Result<()> {
    let config: Config = serde_json::from_slice(&fs::read(config)?)?;
    ensure!(
        !config.indexes.is_empty() && !config.subscriptions.is_empty(),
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
                failed = true;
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
        let Some((i, r)) = sub.select(&indexes)? else {
            eprintln!("{} not advertised", sub.id);
            failed = true;
            continue;
        };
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
        bail!("one or more indexes or subscriptions unavailable");
    }
    Ok(())
}
pub fn run(options: Options) -> Result<()> {
    match options.action {
        Action::Stage {
            root,
            key,
            id,
            input,
        } => stage(&root, &key, id, &input),
        Action::Sync {
            config,
            store,
            apply,
        } => sync_config(&config, store, apply),
    }
}
