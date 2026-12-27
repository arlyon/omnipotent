//! Single-executor library manager. Run `work` on a background task; HTTP never
//! waits for a network transfer. New URLs are pinned after their first verified fetch.
mod adapter;
pub mod flash;
mod http;
use crate::{
    Error, Release, Remote, Result, Subscription, Verified, Watch,
    catalog::{Transfer, TransferPhase},
    decode, install_controlled, valid_id,
};
pub use adapter::Extent;
use alloc::{string::String, vec, vec::Vec};
use core::cell::{Cell, RefCell};
use flash::{Flash, Volume, Writer};
pub use http::{
    Bundles, Current, Download, ManagementApi, Preferences, Queued, Registered, Saved, Storage,
};
use serde::{Deserialize, Serialize};

const MAX_JOBS: usize = 16;
const MAX_BUNDLES: usize = 16;

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Source {
    pub id: String,
    pub url: String,
    pub publisher: String,
}
impl Source {
    fn validate(&self) -> Result<()> {
        if !valid_id(&self.id) || crate::lan::Endpoint::parse(&self.url)?.base != self.url {
            return Err(Error::Invalid);
        }
        decode::<32>(&self.publisher)?;
        Ok(())
    }
}
#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Settings {
    indexes: Vec<Source>,
    subscriptions: Vec<Policy>,
    // Persist anti-rollback high water, not an unbounded archive of signed roots.
    observed: Vec<Observed>,
}
impl Settings {
    // Persist the pin and high-water mark in the same metadata transaction.
    fn record(&mut self, id: &str, index: &Verified) -> Result<bool> {
        let digest = crate::hex(&crate::sha256(&index.message()?));
        if let Some(old) = self.observed.iter().find(|o| o.id == id) {
            if old.sequence > index.sequence {
                return Err(Error::Rollback);
            }
            if old.sequence == index.sequence {
                return if old.digest == digest {
                    Ok(false)
                } else {
                    Err(Error::Conflict)
                };
            }
        }
        self.observed.retain(|o| o.id != id);
        self.observed.push(Observed {
            id: id.into(),
            sequence: index.sequence,
            digest,
        });
        Ok(true)
    }
}
#[derive(Clone, Serialize, Deserialize)]
struct Observed {
    id: String,
    sequence: u64,
    digest: String,
}
#[derive(Clone, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Policy {
    id: String,
    publisher: String,
    pinned: Option<u64>,
    auto: bool,
}
impl Policy {
    fn subscription(&self) -> Subscription {
        Subscription {
            id: self.id.clone(),
            publisher: self.publisher.clone(),
            pinned: self.pinned,
        }
    }
}
#[derive(Clone, Serialize, Deserialize, Debug)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Installed {
    pub publisher: String,
    pub release: Release,
    pub offset: usize,
    slot: usize,
}
impl Installed {
    pub fn subscription(&self) -> Subscription {
        Subscription {
            publisher: self.publisher.clone(),
            id: self.release.id.clone(),
            pinned: None,
        }
    }
}

/// Implementations must enforce request timeouts and validate response ranges.
pub trait Network {
    type Body<'a>: Remote
    where
        Self: 'a;
    fn poll(
        &mut self,
        url: &str,
        publisher: Option<&str>,
        cache: &mut Watch,
    ) -> impl Future<Output = Result<Verified>>;
    fn body<'a>(&'a mut self, source: &Source) -> impl Future<Output = Result<Self::Body<'a>>>;
}
#[derive(Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
enum Kind {
    Discover,
    Refresh,
    Download,
}
#[derive(Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
enum Phase {
    Queued,
    Running,
    Complete,
    Paused,
    Failed,
    Cancelled,
}
#[derive(Clone, Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Job {
    id: u64,
    kind: Kind,
    target: String,
    state: Phase,
    bytes: usize,
    total: u64,
    error: Option<String>,
}
impl Job {
    fn busy(&self) -> bool {
        matches!(self.state, Phase::Running | Phase::Queued)
    }
}
struct Feed {
    source: Source,
    watch: Watch,
    index: Option<Verified>,
}

pub struct Device<F> {
    status: fn() -> crate::api::DeviceStatus,
    volume: RefCell<Volume<F>>,
    feeds: RefCell<Vec<Feed>>,
    jobs: RefCell<Vec<Job>>,
    next: Cell<u64>,
    cancel: Cell<bool>,
    transfer: RefCell<Option<Transfer>>,
    model: [u8; 8],
}
impl<F: Flash> Device<F> {
    pub fn open(
        flash: F,
        model: [u8; 8],
        status: fn() -> crate::api::DeviceStatus,
    ) -> Result<Self> {
        let volume = Volume::open(flash)?;
        for s in &volume.settings().indexes {
            s.validate()?;
        }
        let feeds = volume
            .settings()
            .indexes
            .iter()
            .map(|s| Feed {
                source: s.clone(),
                watch: Watch::default(),
                index: None,
            })
            .collect();
        Ok(Self {
            status,
            volume: RefCell::new(volume),
            feeds: RefCell::new(feeds),
            jobs: RefCell::new(Vec::new()),
            next: Cell::new(1),
            cancel: Cell::new(false),
            transfer: RefCell::new(None),
            model,
        })
    }
    pub fn into_flash(self) -> F {
        self.volume.into_inner().into_flash()
    }
    pub fn installed(&self) -> Vec<Installed> {
        self.volume.borrow().installed().to_vec()
    }
    fn queue(&self, kind: Kind, target: &str) -> Result<u64> {
        let mut jobs = self.jobs.borrow_mut();
        if let Some(j) = jobs
            .iter()
            .find(|j| j.busy() && j.kind == kind && j.target == target)
        {
            return Ok(j.id);
        }
        if jobs.len() >= MAX_JOBS {
            let i = jobs.iter().position(|j| !j.busy()).ok_or(Error::Space)?;
            jobs.remove(i);
        }
        let id = self.next.get();
        self.next.set(id.checked_add(1).ok_or(Error::Space)?);
        jobs.push(Job {
            id,
            kind,
            target: target.into(),
            state: Phase::Queued,
            bytes: 0,
            total: 0,
            error: None,
        });
        Ok(id)
    }
    /// Call at boot and on the polling interval. Subscriptions default to notify only.
    pub fn refresh_all(&self) -> Result<()> {
        for feed in self.feeds.borrow().iter() {
            self.queue(Kind::Refresh, &feed.source.id)?;
        }
        Ok(())
    }
    fn subscription(&self, id: &str) -> Result<Subscription> {
        if let Some(policy) = self
            .volume
            .borrow()
            .settings()
            .subscriptions
            .iter()
            .find(|p| p.id == id)
        {
            return Ok(policy.subscription());
        }
        let feeds = self.feeds.borrow();
        let mut publishers = feeds
            .iter()
            .filter_map(|f| f.index.as_ref())
            .filter(|i| i.collections.iter().any(|r| r.id == id))
            .map(|i| &i.publisher);
        let publisher = publishers.next().ok_or(Error::Invalid)?;
        if publishers.any(|p| p != publisher) {
            return Err(Error::Conflict);
        }
        Ok(Subscription {
            publisher: publisher.clone(),
            id: id.into(),
            pinned: None,
        })
    }
    fn pick(&self, sub: &Subscription) -> Result<(Source, Verified, Release)> {
        let feeds = self.feeds.borrow();
        let (sources, indexes): (Vec<_>, Vec<_>) = feeds
            .iter()
            .filter_map(|f| f.index.as_ref().map(|i| (&f.source, i.clone())))
            .unzip();
        let (i, r) = sub.select(&indexes)?.ok_or(Error::Invalid)?;
        Ok((sources[i].clone(), indexes[i].clone(), r.clone()))
    }
    fn pending(&self, sub: &Subscription, r: &Release) -> Result<bool> {
        if self
            .volume
            .borrow()
            .installed()
            .iter()
            .any(|i| i.release.id == r.id && i.publisher != sub.publisher)
        {
            return Err(Error::Conflict);
        }
        crate::needed(&mut Writer(&self.volume, &self.cancel), sub, r, &self.model)
    }
    fn source_id(url: &str) -> String {
        alloc::format!(
            "source-{}",
            crate::hex(&crate::sha256(url.as_bytes())[..16])
        )
    }
    /// Supply a pinned, signed catalogue at startup without scheduling network
    /// work. Forgetting a source keeps its high-water mark, so it stays removed.
    pub fn seed_catalog(&mut self, url: &str, publisher: &str, bytes: &[u8]) -> Result<()> {
        let id = Self::source_id(url);
        let mut cfg = self.volume.get_mut().settings().clone();
        let feeds = self.feeds.get_mut();
        let existing = feeds.iter_mut().find(|f| f.source.url == url);
        if existing.is_none() && cfg.observed.iter().any(|o| o.id == id) {
            return Ok(());
        }
        let mut watch = Watch::default();
        let index = watch.observe(Some(publisher), Some((None, bytes.to_vec())))?;
        if let Some(feed) = existing {
            if feed.source.publisher != publisher {
                return Err(Error::Signature);
            }
            match cfg.record(&feed.source.id, &index) {
                Err(Error::Rollback) => return Ok(()), // A newer signed release was seen.
                Ok(true) => self.volume.get_mut().configure(cfg)?,
                Ok(false) => (),
                Err(e) => return Err(e),
            }
            feed.watch = watch;
            feed.index = Some(index);
            return Ok(());
        }
        self.save_discovery(url, watch, index)
    }
    async fn discover(&self, net: &mut impl Network, url: &str) -> Result<()> {
        let mut watch = Watch::default();
        let index = net.poll(url, None, &mut watch).await?;
        if self.cancel.get() {
            return Err(Error::Interrupted);
        }
        self.save_discovery(url, watch, index)?;
        self.automatic()
    }
    fn save_discovery(&self, url: &str, watch: Watch, index: Verified) -> Result<()> {
        let id = Self::source_id(url);
        let source = Source {
            id: id.clone(),
            url: url.into(),
            publisher: index.publisher.clone(),
        };
        source.validate()?;
        let mut cfg = self.volume.borrow().settings().clone();
        if cfg.indexes.iter().any(|s| s.url == url || s.id == id) {
            return Err(Error::Conflict);
        }
        cfg.record(&id, &index)?;
        cfg.indexes.push(source.clone());
        self.volume.borrow_mut().configure(cfg)?;
        self.feeds.borrow_mut().push(Feed {
            source,
            watch,
            index: Some(index),
        });
        Ok(())
    }
    async fn refresh(&self, net: &mut impl Network, id: &str) -> Result<()> {
        let (source, mut watch) = {
            let feeds = self.feeds.borrow();
            let f = feeds
                .iter()
                .find(|f| f.source.id == id)
                .ok_or(Error::Invalid)?;
            (
                f.source.clone(),
                Watch {
                    etag: f.watch.etag.clone(),
                    bytes: f.watch.bytes.clone(),
                },
            )
        };
        let next = net
            .poll(&source.url, Some(&source.publisher), &mut watch)
            .await?;
        if self.cancel.get() {
            return Err(Error::Interrupted);
        }
        if next.publisher != source.publisher {
            return Err(Error::Signature);
        }
        let mut cfg = self.volume.borrow().settings().clone();
        if cfg.record(id, &next)? {
            self.volume.borrow_mut().configure(cfg)?;
        }
        {
            let mut feeds = self.feeds.borrow_mut();
            let f = feeds
                .iter_mut()
                .find(|f| f.source == source)
                .ok_or(Error::Conflict)?;
            f.watch = watch;
            f.index = Some(next);
        }
        self.automatic()
    }
    fn automatic(&self) -> Result<()> {
        let policies = self.volume.borrow().settings().subscriptions.clone();
        for policy in policies.iter().filter(|p| p.auto) {
            let sub = policy.subscription();
            if let Ok((_, _, r)) = self.pick(&sub) {
                if self.pending(&sub, &r)? {
                    self.queue(Kind::Download, &sub.id)?;
                }
            }
        }
        Ok(())
    }
    async fn download(&self, net: &mut impl Network, job: &Job) -> Result<()> {
        let sub = self.subscription(&job.target)?;
        let (source, index, r) = self.pick(&sub)?;
        if !self.pending(&sub, &r)? {
            return Ok(());
        }
        {
            let mut v = self.volume.borrow_mut();
            if v.installed().len() >= MAX_BUNDLES
                && !v.installed().iter().any(|a| a.release.id == r.id)
            {
                return Err(Error::Space);
            }
            v.prepare(sub.publisher.clone(), r.clone())?;
            let bytes = v.progress().ok_or(Error::Integrity)?.1;
            self.transfer
                .replace(Some(Transfer::new(job.id, &r, bytes as u64)));
        }
        if let Some(j) = self.jobs.borrow_mut().iter_mut().find(|j| j.id == job.id) {
            j.total = r.bytes;
        }
        let mut remote = net.body(&source).await?;
        if self.cancel.get() {
            return Err(Error::Interrupted);
        }
        let mut buf = vec![0; flash::SECTOR];
        install_controlled(
            &mut Writer(&self.volume, &self.cancel),
            &mut remote,
            &sub,
            &index,
            &self.model,
            &mut buf,
            |phase, bytes| {
                self.transfer
                    .borrow_mut()
                    .as_mut()
                    .ok_or(Error::Conflict)?
                    .report(phase, bytes)
            },
        )
        .await?;
        Ok(())
    }
    /// Run at most one queued job. The HTTP handler and worker share a local executor.
    pub async fn work(&self, net: &mut impl Network) -> bool {
        let job = {
            let mut jobs = self.jobs.borrow_mut();
            if jobs.iter().any(|j| j.state == Phase::Running) {
                return false;
            }
            let Some(j) = jobs.iter_mut().find(|j| j.state == Phase::Queued) else {
                return false;
            };
            j.state = Phase::Running;
            j.clone()
        };
        self.cancel.set(false);
        let result = match job.kind {
            Kind::Discover => self.discover(net, &job.target).await,
            Kind::Refresh => self.refresh(net, &job.target).await,
            Kind::Download => self.download(net, &job).await,
        };
        let cancelled = self.cancel.replace(false);
        let paused = self
            .transfer
            .take()
            .is_some_and(|t| t.phase == TransferPhase::Pausing);
        if job.kind == Kind::Download && result.is_err() {
            let mut v = self.volume.borrow_mut();
            v.suspend();
            if cancelled
                && v.progress()
                    .is_some_and(|(p, _)| p.release.id == job.target)
            {
                if let Err(e) = v.stop_transfer(&job.target, !paused) {
                    let mut jobs = self.jobs.borrow_mut();
                    if let Some(j) = jobs.iter_mut().find(|j| j.id == job.id) {
                        j.state = Phase::Failed;
                        j.error = Some(alloc::format!("{e:?}"));
                    }
                    return true;
                }
            }
        }
        if let Some(j) = self.jobs.borrow_mut().iter_mut().find(|j| j.id == job.id) {
            if let Some((item, done)) = self
                .volume
                .borrow()
                .progress()
                .filter(|(i, _)| i.release.id == j.target)
            {
                j.bytes = done;
                j.total = item.release.bytes;
            }
            match result {
                Ok(()) => {
                    j.state = Phase::Complete;
                    j.bytes = j.total as usize;
                }
                Err(e) => {
                    j.state = if paused {
                        Phase::Paused
                    } else if cancelled {
                        Phase::Cancelled
                    } else {
                        j.error = Some(alloc::format!("{e:?}"));
                        Phase::Failed
                    };
                }
            }
        }
        true
    }
}
