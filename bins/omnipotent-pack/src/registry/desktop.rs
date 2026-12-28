//! Local library owner. Only files created under this store can be unlinked.
use super::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::VecDeque,
    sync::{Arc, Mutex},
    thread::{self, JoinHandle},
    time::Instant,
};
use sync::catalog::{CatalogSource, Collection as Entry, LibraryState};
use sync::catalog::{Transfer, TransferPhase};
use sync::downloads::{Queue, Target};

use sync::catalog::{Action, ORIGIN, advertised};

#[derive(Clone, Serialize, Deserialize)]
struct Source {
    url: String,
    publisher: String,
}
impl Source {
    fn origin(&self) -> Origin {
        Origin {
            url: self.url.clone(),
            publisher: self.publisher.clone(),
        }
    }
    fn index(&self, root: &Path) -> Result<sync::Verified> {
        Ok(load_pages(
            cached(&self.origin(), root)?.update(&decode(&self.publisher)?, None)?,
            root,
        )?)
    }
}

#[derive(Default, Clone, Serialize, Deserialize)]
struct Catalog {
    #[serde(default)]
    sharing_disabled: bool,
    #[serde(default)]
    sequence: u64,
    sources: Vec<Source>,
    installed: Vec<Entry>,
    hidden: bool,
}

struct Job {
    download: Option<Target>,
    name: String,
    transfer: Arc<Mutex<Option<Transfer>>>,
    check_updates: bool,
    handle: JoinHandle<Result<Catalog>>,
}

pub struct Desktop {
    downloads: Queue,
    node_seed: Hash,
    root: PathBuf,
    _lock: File,
    catalog: Catalog,
    job: Option<Job>,
    serial: u64,
    next_poll: Instant,
    scheduled: VecDeque<Action>,
    error: Option<String>,
    local: String,
}

fn base(input: &str) -> Result<String> {
    let url = input.trim().trim_end_matches('/');
    let url = url.strip_suffix("/index.json").unwrap_or(url);
    let uri: ureq::http::Uri = url.parse()?;
    ensure!(
        uri.authority().is_some()
            && !url.contains(['@', '?', '#', '\\'])
            && (uri.scheme_str() == Some("https")
                || (uri.scheme_str() == Some("http")
                    && matches!(uri.host(), Some("127.0.0.1" | "localhost" | "[::1]")))),
        "Use an HTTPS index URL or a local mirror."
    );
    Ok(url.to_owned())
}

// Only the content-addressed partials belonging to this store are disposable.
fn partials(root: &Path, clear: bool) -> Result<u64> {
    let mut total = 0;
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let path = entry.path();
        if path.extension().is_none_or(|ext| ext != "part")
            || !path
                .file_stem()
                .and_then(|stem| stem.to_str())
                .is_some_and(|s| decode::<32>(s).is_ok())
        {
            continue;
        }
        // A worker can promote or cancel the partial during a status poll.
        let metadata = match entry.metadata() {
            Ok(metadata) if metadata.is_file() => metadata,
            Ok(_) => continue,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            Err(error) => return Err(error.into()),
        };
        total += metadata.len();
        if clear {
            fs::remove_file(path)?;
        }
    }
    Ok(total)
}

#[test]
fn cleanup_only_removes_digest_partials() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ab".repeat(32));
    let unrelated = dir.path().join("other.part");
    for p in [&path, &path.with_extension("part"), &unrelated] {
        fs::write(p, b"data").unwrap();
    }
    assert_eq!(partials(dir.path(), false).unwrap(), 4);
    assert_eq!(partials(dir.path(), true).unwrap(), 4);
    assert!(path.exists() && unrelated.exists() && !path.with_extension("part").exists());
}

fn model() -> [u8; 8] {
    bundle::Header::new(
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
    .model_tag()
}

impl Desktop {
    pub fn open(root: PathBuf, local: &str) -> Result<Self> {
        let guard = lock(&root)?;
        let path = root.join("library.json");
        let new_store = !path.try_exists()?;
        let catalog = if !new_store {
            serde_json::from_slice(&fs::read(path)?)?
        } else {
            Catalog::default()
        };
        let identity = root.join("distributor.seed");
        if !identity.try_exists()? {
            use ring::rand::{SecureRandom, SystemRandom};
            let mut bytes = [0u8; 32];
            SystemRandom::new()
                .fill(&mut bytes)
                .map_err(|_| anyhow::anyhow!("No secure random source"))?;
            // atomic() uses a private NamedTempFile and refuses to replace an identity.
            atomic(&identity, &bytes, false)?;
        }
        let node_seed = fs::read(identity)?
            .try_into()
            .map_err(|_| anyhow::anyhow!("Invalid distributor key"))?;
        let queue_path = root.join("downloads.json");
        let mut downloads: Queue = if queue_path.try_exists()? {
            serde_json::from_slice(&fs::read(&queue_path)?)?
        } else {
            Queue::default()
        };
        // If power was lost after activating a release but before acknowledging
        // its queue item, never repeat the completed transfer.
        let original_count = downloads.items.len();
        downloads.items.retain(|i| {
            !catalog
                .installed
                .iter()
                .any(|c| i.target.check(&c.publisher, &c.release).is_ok())
        });
        let mut store = Self {
            downloads,
            node_seed,
            root,
            _lock: guard,
            catalog,
            job: None,
            serial: 0,
            next_poll: Instant::now(),
            scheduled: VecDeque::new(),
            error: None,
            local: local.into(),
        };
        if original_count != store.downloads.items.len() {
            atomic(&queue_path, &serde_json::to_vec(&store.downloads)?, true)?;
        }
        if new_store && local.is_empty() {
            store.start(Action::Add {
                url: ORIGIN.to_owned(),
            })?;
        }
        Ok(store)
    }
    pub fn registry(&self, page: Option<&str>) -> sync::Result<Vec<u8>> {
        if self.catalog.sharing_disabled {
            return Err(Error::NotFound);
        }
        sync::inventory::snapshot(
            &self.node_seed,
            self.catalog.sequence.max(1),
            self.catalog
                .installed
                .iter()
                .map(|i| (i.publisher.as_str(), &i.release)),
            page,
        )
    }
    pub fn shared_object(&self, digest: &str) -> sync::Result<(&Release, File)> {
        if self.catalog.sharing_disabled {
            return Err(Error::NotFound);
        }
        let item = self
            .catalog
            .installed
            .iter()
            .find(|i| i.release.sha256 == digest && i.release.shareable())
            .ok_or(Error::NotFound)?;
        item.release.verify_proof(&item.publisher)?;
        let file = File::open(Disk(self.root.clone()).object(&decode(digest)?)).map_err(io)?;
        if file.metadata().map_err(io)?.len() != item.release.bytes {
            return Err(Error::Integrity);
        }
        Ok((&item.release, file))
    }
    pub fn local_visible(&self) -> bool {
        !self.local.is_empty() && !self.catalog.hidden
    }
    pub fn collections(&self, format: &str) -> impl Iterator<Item = (&str, u64, PathBuf)> {
        self.catalog
            .installed
            .iter()
            .filter(move |e| e.release.format == format)
            .map(|e| {
                let r = &e.release;
                (r.id.as_str(), r.generation, self.root.join(&r.sha256))
            })
    }
    pub fn finish(&mut self) {
        if self
            .job
            .as_ref()
            .is_some_and(|job| job.handle.is_finished())
        {
            let job = self.job.take().unwrap();
            let result = job
                .handle
                .join()
                .unwrap_or_else(|_| Err(anyhow::anyhow!("Library worker stopped")));
            let is_download = job.download.is_some();
            if let Some(target) = job.download {
                let phase = job
                    .transfer
                    .lock()
                    .expect("transfer lock")
                    .as_ref()
                    .map(|t| t.phase);
                let mut q = self.downloads.clone();
                q.finish(
                    &target.id,
                    phase == Some(TransferPhase::Pausing),
                    phase == Some(TransferPhase::Cancelling),
                    result.as_ref().err().map(|e| e.to_string()),
                );
                if let Err(e) = self.save_queue(q) {
                    self.error = Some(e.to_string());
                    self.downloads.paused = true;
                }
            }
            match result {
                Ok(catalog) => {
                    self.catalog = catalog;
                    if job.check_updates
                        && let Err(err) = self.schedule_updates()
                    {
                        self.error = Some(err.to_string());
                    }
                }
                // Download failures are already on their persistent queue entries.
                Err(_) if is_download => {}
                Err(err) => self.error = Some(format!("{}: {err}", job.name)),
            }
        }
        if self.job.is_none() {
            if Instant::now() >= self.next_poll {
                self.next_poll = Instant::now() + Duration::from_secs(900);
                for source in &self.catalog.sources {
                    if self.catalog.installed.iter().any(|item| item.auto) {
                        self.scheduled.push_back(Action::Refresh {
                            url: source.url.clone(),
                        });
                    }
                }
            }
            if let Err(err) = self.pump() {
                self.error = Some(err.to_string());
            }
        }
    }
    fn schedule_updates(&mut self) -> Result<()> {
        let indexes = self
            .catalog
            .sources
            .iter()
            .map(|s| s.index(&self.root))
            .collect::<Result<Vec<_>>>()?;
        let mut q = self.downloads.clone();
        for item in self.catalog.installed.iter().filter(|item| item.auto) {
            let sub = sync::Subscription {
                publisher: item.publisher.clone(),
                id: item.release.id.clone(),
                pinned: None,
            };
            let Some((_, release)) = sub.select(&indexes)? else {
                continue;
            };
            if release.generation > item.release.generation
                && !q.items.iter().any(|i| i.target.id == sub.id)
            {
                q.add(&sub.publisher, release, false)?;
            }
        }
        self.admit(q)
    }
    fn measure(&self, q: &Queue) -> Result<Queue> {
        let disk = Disk(self.root.clone());
        Ok(q.measure(|entry| {
            let digest = decode(&entry.target.sha256)?;
            let n = disk.staged_len(&digest)?;
            let additional = if disk.object(&digest).try_exists().map_err(io)? {
                0
            } else {
                entry.bytes.saturating_sub(n)
            };
            Ok((n, additional))
        })?)
    }
    fn save_queue(&mut self, q: Queue) -> Result<()> {
        // Worker commits replace library.json. Keep user queue edits independent
        // so a worker with an older catalogue snapshot cannot overwrite them.
        if q != self.downloads {
            atomic(
                &self.root.join("downloads.json"),
                &serde_json::to_vec(&q)?,
                true,
            )?;
            self.downloads = q;
        }
        Ok(())
    }
    fn admit(&mut self, q: Queue) -> Result<()> {
        ensure!(
            self.measure(&q)?.reserved <= fs2::available_space(&self.root)?,
            "Not enough storage for queue"
        );
        self.save_queue(q)
    }
    fn enqueue(&mut self, requests: Vec<(String, String, Option<Target>)>) -> Result<()> {
        ensure!(!requests.is_empty(), "Empty selection");
        let indexes = self
            .catalog
            .sources
            .iter()
            .map(|s| s.index(&self.root))
            .collect::<Result<Vec<_>>>()?;
        let mut q = self.downloads.clone();
        for (publisher, id, target) in requests {
            ensure!(id != self.local, "Local collection name in use");
            let sub = sync::Subscription {
                publisher,
                id,
                pinned: None,
            };
            let (_, r) = sub.select(&indexes)?.context("Collection unavailable")?;
            if let Some(t) = &target {
                t.check(&sub.publisher, r)?;
            }
            ensure!(r.compatible(&model()), "Incompatible collection");
            if let Some(old) = self
                .catalog
                .installed
                .iter()
                .find(|c| c.release.id == sub.id)
            {
                ensure!(old.publisher == sub.publisher, "Different publisher");
                if old.release == *r {
                    continue;
                }
                ensure!(
                    r.generation > old.release.generation,
                    "Conflicting or older collection"
                );
            }
            q.add(&sub.publisher, r, target.is_none())?;
        }
        self.admit(q)?;
        self.pump()
    }
    fn pump(&mut self) -> Result<()> {
        if self.job.is_some() {
            return Ok(());
        }
        if let Some(row) = self.downloads.next() {
            let target = row.target.clone();
            self.launch(
                Action::Download {
                    publisher: target.publisher.clone(),
                    id: target.id.clone(),
                },
                Some(target),
            )
        } else if let Some(action) = self.scheduled.pop_front() {
            self.launch(action, None)
        } else {
            Ok(())
        }
    }
    pub fn status(&self) -> Result<LibraryState> {
        let mut available = Vec::new();
        let mut sources = Vec::new();
        let disk = Disk(self.root.clone());
        for source in &self.catalog.sources {
            let index = source.index(&self.root)?;
            sources.push(CatalogSource {
                url: source.url.clone(),
                publisher: source.publisher.clone(),
                sequence: Some(index.sequence),
            });
            for release in &index.collections {
                let mut item = advertised(
                    &source.url,
                    release.issuer(&source.publisher),
                    release,
                    &model(),
                    &self.local,
                );
                let key = decode(&release.sha256)?;
                match fs::metadata(disk.partial(&key)) {
                    Ok(metadata) => {
                        item.staged = Some(metadata.len());
                        item.required = release.bytes.saturating_sub(metadata.len());
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        if disk.object(&key).try_exists()? {
                            item.required = 0;
                        }
                    }
                    Err(error) => return Err(error.into()),
                }
                available.push(item);
            }
        }
        Ok(LibraryState {
            queue: self.measure(&self.downloads)?,
            sharing: !self.catalog.sharing_disabled,
            native: sync::catalog::central(),
            pages: 1,
            flash: None,
            visible: self.local_visible(),
            sources,
            available,
            installed: self.catalog.installed.clone(),
            free: fs2::available_space(&self.root)?,
            capacity: fs2::total_space(&self.root)?,
            largest: None,
            partial: partials(&self.root, false)?,
            transfer: self
                .job
                .as_ref()
                .and_then(|j| j.transfer.lock().expect("transfer lock").clone()),
            busy: self.job.as_ref().map(|j| j.name.clone()),
            error: self.error.clone(),
        })
    }
    pub fn start(&mut self, action: Action) -> Result<()> {
        if let Action::Pause { job } | Action::Cancel { job } = action {
            let active = self.job.as_ref().context("No active transfer")?;
            active
                .transfer
                .lock()
                .expect("transfer lock")
                .as_mut()
                .context("No active transfer")?
                .stop(job, matches!(action, Action::Cancel { .. }))?;
            return Ok(());
        }
        let active = self
            .job
            .as_ref()
            .and_then(|j| j.download.as_ref())
            .map(|t| t.id.as_str());
        let mut q = self.downloads.clone();
        match action {
            Action::Enqueue { items } => {
                return self.enqueue(
                    items
                        .into_iter()
                        .map(|t| (t.publisher.clone(), t.id.clone(), Some(t)))
                        .collect(),
                );
            }
            Action::Download { publisher, id } => return self.enqueue(vec![(publisher, id, None)]),
            Action::EditDownload { target, operation } => q.edit(&target, operation, active)?,
            Action::ClearQueue => q.clear_waiting(active),
            Action::PauseQueue { paused } => {
                q.paused = paused;
                self.save_queue(q)?;
                if paused
                    && let Some(j) = &self.job
                    && let Some(t) = j.transfer.lock().expect("transfer lock").as_mut()
                    && matches!(
                        t.phase,
                        TransferPhase::Downloading | TransferPhase::Verifying
                    )
                {
                    t.stop(t.job, false)?;
                }
                return self.pump();
            }
            _ => {
                ensure!(self.job.is_none(), "Library busy");
                if let Action::Remove { ref id, .. } = action {
                    ensure!(
                        !q.items.iter().any(|i| i.target.id == *id),
                        "Remove queued update first"
                    );
                }
                return self.launch(action, None);
            }
        }
        let removed = self
            .downloads
            .items
            .iter()
            .filter(|i| !q.items.iter().any(|j| j.target.sha256 == i.target.sha256))
            .map(|i| i.target.sha256.clone())
            .collect::<Vec<_>>();
        self.save_queue(q)?;
        for hash in removed {
            Disk(self.root.clone()).discard_staging(&decode(&hash)?)?;
        }
        self.pump()
    }
    fn launch(&mut self, action: Action, download: Option<Target>) -> Result<()> {
        let name = match &action {
            Action::EditDownload { .. }
            | Action::Enqueue { .. }
            | Action::ClearQueue
            | Action::PauseQueue { .. } => bail!("Queue action is not a background job"),
            Action::Sharing { .. } => "Updating registry sharing",
            Action::ClearPartial => "Clearing incomplete downloads",
            Action::Add { .. } => "Adding source",
            Action::Refresh { .. } => "Refreshing source",
            Action::Forget { .. } => "Removing source",
            Action::Download { .. } => "Downloading and verifying collection",
            Action::Remove { .. } | Action::SetLocal { .. } | Action::AutoUpdate { .. } => {
                "Updating collections"
            }
            Action::Cancel { .. } | Action::Pause { .. } => bail!("No active transfer"),
        }
        .to_string();
        let mut catalog = self.catalog.clone();
        let root = self.root.clone();
        let local = self.local.clone();
        self.error = None;
        self.serial += 1;
        let serial = self.serial;
        let initial = if let Some(t) = &download {
            let row = self.downloads.next().context("Queue paused")?;
            Some(Transfer {
                job: serial,
                id: t.id.clone(),
                generation: t.generation,
                bytes: Disk(self.root.clone()).staged_len(&decode(&t.sha256)?)?,
                total: row.bytes,
                phase: TransferPhase::Downloading,
            })
        } else {
            None
        };
        let transfer = Arc::new(Mutex::new(initial));
        self.job = Some(Job {
            download: download.clone(),
            name,
            check_updates: matches!(
                action,
                Action::Refresh { .. } | Action::AutoUpdate { enabled: true, .. }
            ),
            transfer: Arc::clone(&transfer),
            handle: thread::spawn(move || {
                let agent = ureq::Agent::config_builder()
                    .max_redirects(0)
                    .timeout_connect(Some(Duration::from_secs(15)))
                    .timeout_recv_response(Some(Duration::from_secs(20)))
                    .timeout_recv_body(Some(Duration::from_secs(60)))
                    .build()
                    .into();
                let mut cleanup = None;
                match action {
                    Action::EditDownload { .. }
                    | Action::Enqueue { .. }
                    | Action::ClearQueue
                    | Action::PauseQueue { .. } => bail!("Unexpected queue command"),
                    Action::Sharing { enabled } => catalog.sharing_disabled = !enabled,
                    Action::Pause { .. } | Action::Cancel { .. } => bail!("No active transfer"),
                    Action::AutoUpdate {
                        publisher,
                        id,
                        enabled,
                    } => {
                        let entry = catalog
                            .installed
                            .iter_mut()
                            .find(|e| e.publisher == publisher && e.release.id == id)
                            .context("Not installed")?;
                        entry.auto = enabled;
                    }
                    Action::SetLocal { visible } => {
                        ensure!(!local.is_empty(), "No local file mounted");
                        catalog.hidden = !visible;
                    }
                    Action::ClearPartial => {
                        partials(&root, true)?;
                    }
                    Action::Add { url } => {
                        let url = base(&url)?;
                        ensure!(
                            !catalog.sources.iter().any(|s| s.url == url),
                            "Source already added"
                        );
                        let index = fetch_index(&url, None, &agent, &root)
                            .context("Could not load a valid signed index at that URL")?;
                        catalog.sources.push(Source {
                            url,
                            publisher: index.publisher.clone(),
                        });
                    }
                    Action::Refresh { url } => {
                        let source = catalog
                            .sources
                            .iter()
                            .find(|s| s.url == url)
                            .context("Unknown source")?;
                        poll(&source.origin(), &agent, &root)
                            .context("Could not verify the latest index. Previous index kept.")?;
                    }
                    Action::Forget { url } => catalog.sources.retain(|s| s.url != url),
                    Action::Download { publisher, id } => {
                        ensure!(
                            id != local
                                && !catalog
                                    .installed
                                    .iter()
                                    .any(|e| e.release.id == id && e.publisher != publisher),
                            "Collection name already in use"
                        );
                        let sub = sync::Subscription {
                            publisher: publisher.clone(),
                            id: id.clone(),
                            pinned: None,
                        };
                        let indexes = catalog
                            .sources
                            .iter()
                            .map(|s| s.index(&root))
                            .collect::<Result<Vec<_>>>()?;
                        let (i, release) =
                            sub.select(&indexes)?.context("Collection unavailable")?;
                        download
                            .as_ref()
                            .context("No approved release")?
                            .check(&publisher, release)?;
                        let mut disk = Disk(root.clone());
                        let mut remote = Http {
                            agent: &agent,
                            base: &catalog.sources[i].url,
                            body: None,
                        };
                        let digest = decode(&release.sha256)?;
                        // The owner installed the control handle before spawning. Do
                        // not erase a pause or cancellation received during lookup.
                        let result = embassy_futures::block_on(sync::install_controlled(
                            &mut disk,
                            &mut remote,
                            &sub,
                            &indexes[i],
                            &model(),
                            &mut vec![0; 65536],
                            |phase, bytes| {
                                transfer
                                    .lock()
                                    .expect("transfer lock")
                                    .as_mut()
                                    .ok_or(Error::Conflict)?
                                    .report(phase, bytes)
                            },
                        ));
                        let phase = transfer
                            .lock()
                            .expect("transfer lock")
                            .as_ref()
                            .context("Missing transfer")?
                            .phase;
                        let old = catalog.installed.iter_mut().find(|e| e.release.id == id);
                        if matches!(phase, TransferPhase::Pausing | TransferPhase::Cancelling) {
                            if phase == TransferPhase::Cancelling {
                                disk.discard_staging(&digest)?;
                            } else if disk.partial(&digest).try_exists()? {
                                File::open(disk.partial(&digest))?.sync_all()?;
                            }
                            if let Some(entry) = old {
                                entry.auto = false;
                            }
                        } else {
                            result?;
                            if let Some(entry) = old {
                                entry.release = release.clone();
                            } else {
                                catalog.installed.push(Entry {
                                    publisher,
                                    release: release.clone(),
                                    auto: false,
                                });
                            }
                        }
                    }
                    Action::Remove { publisher, id } => {
                        let i = catalog
                            .installed
                            .iter()
                            .position(|e| e.publisher == publisher && e.release.id == id)
                            .context("Not installed")?;
                        ensure!(
                            !catalog.installed[i].auto,
                            "Turn off automatic updates first"
                        );
                        let removed = catalog.installed.remove(i);
                        let scope = sync::Subscription {
                            publisher,
                            id,
                            pinned: None,
                        }
                        .scope()?;
                        cleanup = Some((scope, decode::<32>(&removed.release.sha256)?));
                    }
                }
                catalog.sequence = catalog
                    .sequence
                    .max(1)
                    .checked_add(1)
                    .context("sequence overflow")?;
                atomic(
                    &root.join("library.json"),
                    &serde_json::to_vec(&catalog)?,
                    true,
                )?;
                if let Some((scope, digest)) = cleanup {
                    let disk = Disk(root);
                    for slot in 0..2 {
                        let path = disk.pointer(&scope, slot);
                        if path.try_exists()? {
                            fs::remove_file(path)?;
                        }
                    }
                    if !catalog
                        .installed
                        .iter()
                        .any(|e| e.release.sha256 == hex(&digest))
                    {
                        fs::remove_file(disk.object(&digest))?;
                    }
                }
                Ok(catalog)
            }),
        });
        Ok(())
    }
}
