//! Typed device operations. Routing and body decoding live at the shared HTTP boundary.
use super::{Device, Feed, Installed, Job, Kind, Phase, Policy, Source, flash::Flash};
use crate::{Error, Release, Result, Watch, valid_id};
use alloc::{string::String, vec::Vec};
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preferences {
    publisher: String,
    pinned: Option<u64>,
    #[serde(default)]
    auto: bool,
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
pub struct Storage {
    flash: Option<crate::catalog::PhysicalFlash>,
    capacity: usize,
    free: usize,
    largest: usize,
    staging: Option<(Installed, usize)>,
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
struct Indexed {
    index: String,
    publisher: String,
    release: Release,
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
pub struct Bundles {
    installed: Vec<Installed>,
    available: Vec<Indexed>,
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
pub struct Queued {
    job: u64,
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
pub struct Current {
    current: bool,
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
pub struct Registered {
    registered: bool,
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
pub struct Saved {
    ok: bool,
}
pub enum Download {
    Current(Current),
    Queued(Queued),
}

pub trait ManagementApi {
    fn storage(&self) -> Result<Storage>;
    fn indexes(&self) -> Result<Vec<Source>>;
    fn subscriptions(&self) -> Result<Vec<Policy>>;
    fn jobs(&self) -> Result<Vec<Job>>;
    fn bundles(&self, id: Option<&str>) -> Result<Bundles>;
    fn cancel_job(&self, number: u64) -> Result<Queued>;
    fn refresh_index(&self, id: &str) -> Result<Queued>;
    fn request_download(&self, id: &str) -> Result<Download>;
    fn register(&self, source: Source) -> Result<Registered>;
    fn forget(&self, id: &str) -> Result<Saved>;
    fn subscribe(&self, id: &str, prefs: Preferences) -> Result<Saved>;
    fn unsubscribe(&self, id: &str) -> Result<Saved>;
    fn remove_bundle(&self, id: &str) -> Result<Saved>;
}
impl<F: Flash> Device<F> {
    // Do not change routing, subscription policy or ownership under a queued job.
    fn editable(&self) -> Result<super::Settings> {
        if self.jobs.borrow().iter().any(Job::busy) {
            return Err(Error::Conflict);
        }
        Ok(self.volume.borrow().settings().clone())
    }
}
impl<F: Flash> ManagementApi for Device<F> {
    fn storage(&self) -> Result<Storage> {
        let v = self.volume.borrow();
        let (free, largest) = v.free()?;
        Ok(Storage {
            flash: v.physical()?,
            capacity: v.capacity(),
            free,
            largest,
            staging: v.progress().map(|(i, b)| (i.clone(), b)),
        })
    }
    fn indexes(&self) -> Result<Vec<Source>> {
        Ok(self.volume.borrow().settings().indexes.clone())
    }
    fn subscriptions(&self) -> Result<Vec<Policy>> {
        Ok(self.volume.borrow().settings().subscriptions.clone())
    }
    fn jobs(&self) -> Result<Vec<Job>> {
        let mut jobs = self.jobs.borrow().clone();
        if let Some((item, done)) = self.volume.borrow().progress() {
            for j in &mut jobs {
                if j.state == Phase::Running
                    && j.kind == Kind::Download
                    && j.target == item.release.id
                {
                    j.bytes = done;
                }
            }
        }
        Ok(jobs)
    }
    fn bundles(&self, id: Option<&str>) -> Result<Bundles> {
        let mut installed = self.installed();
        installed.retain(|i| id.is_none_or(|s| s == i.release.id));
        let mut available = Vec::new();
        for feed in self.feeds.borrow().iter() {
            let mut volume = self.volume.borrow_mut();
            let result = if let Some(key) = id {
                feed.lookup(&mut volume, key)?
            } else if feed.index.is_some() {
                Some(feed.page(&mut volume, 0)?)
            } else {
                None
            };
            if let Some(index) = result {
                for release in &index.collections {
                    if id.is_none_or(|s| s == release.id) {
                        available.push(Indexed {
                            index: feed.source.id.clone(),
                            publisher: release.issuer(&index.publisher).into(),
                            release: release.clone(),
                        });
                    }
                }
            }
        }
        if id.is_some() && installed.is_empty() && available.is_empty() {
            return Err(Error::NotFound);
        }
        Ok(Bundles {
            installed,
            available,
        })
    }
    fn cancel_job(&self, number: u64) -> Result<Queued> {
        let mut jobs = self.jobs.borrow_mut();
        let j = jobs
            .iter_mut()
            .find(|j| j.id == number)
            .ok_or(Error::NotFound)?;
        match j.state {
            Phase::Running => self.cancel.set(true),
            Phase::Queued => j.state = Phase::Cancelled,
            _ => return Err(Error::Conflict),
        }
        if j.kind == Kind::Download && j.state == Phase::Cancelled {
            let mut q = self.downloads();
            q.items.retain(|i| i.target.id != j.target);
            drop(jobs);
            self.save_downloads(q)?;
        }
        Ok(Queued { job: number })
    }
    fn refresh_index(&self, id: &str) -> Result<Queued> {
        if !self.feeds.borrow().iter().any(|f| f.source.id == id) {
            return Err(Error::NotFound);
        }
        Ok(Queued {
            job: self.queue(Kind::Refresh, id, None)?,
        })
    }
    fn request_download(&self, id: &str) -> Result<Download> {
        let sub = self.subscription(id)?;
        let (_, _, r) = self.pick(&sub)?;
        if !self.pending(&sub, &r)? {
            return Ok(Download::Current(Current { current: true }));
        }
        let mut q = self.downloads();
        if q.paused {
            return Err(Error::Conflict);
        }
        q.add(&sub.publisher, &r, true)?;
        self.save_downloads(q)?;
        let job = self
            .jobs
            .borrow()
            .iter()
            .find(|j| j.busy() && j.kind == Kind::Download && j.target == id)
            .ok_or(Error::Conflict)?
            .id;
        Ok(Download::Queued(Queued { job }))
    }
    fn register(&self, source: Source) -> Result<Registered> {
        let mut cfg = self.editable()?;
        source.validate()?;
        if cfg
            .indexes
            .iter()
            .any(|s| s.id == source.id || s.url == source.url)
        {
            return Err(Error::Conflict);
        }
        cfg.indexes.push(source.clone());
        self.volume.borrow_mut().configure(cfg)?;
        self.feeds.borrow_mut().push(Feed {
            source,
            watch: Watch::default(),
            index: None,
        });
        Ok(Registered { registered: true })
    }
    fn forget(&self, id: &str) -> Result<Saved> {
        let mut cfg = self.editable()?;
        if !cfg.indexes.iter().any(|i| i.id == id) {
            return Err(Error::NotFound);
        }
        cfg.indexes.retain(|i| i.id != id);
        self.volume.borrow_mut().configure(cfg)?;
        self.feeds.borrow_mut().retain(|i| i.source.id != id);
        Ok(Saved { ok: true })
    }
    fn subscribe(&self, id: &str, prefs: Preferences) -> Result<Saved> {
        let mut cfg = self.editable()?;
        if !valid_id(id)
            || (!cfg.indexes.iter().any(|i| i.publisher == prefs.publisher)
                && !self
                    .bundles(Some(id))?
                    .available
                    .iter()
                    .any(|a| a.publisher == prefs.publisher))
            || prefs.pinned == Some(0)
        {
            return Err(Error::Invalid);
        }
        cfg.subscriptions.retain(|p| p.id != id);
        cfg.subscriptions.push(Policy {
            id: id.into(),
            publisher: prefs.publisher,
            pinned: prefs.pinned,
            auto: prefs.auto,
        });
        self.volume.borrow_mut().configure(cfg)?;
        self.automatic()?;
        Ok(Saved { ok: true })
    }
    fn unsubscribe(&self, id: &str) -> Result<Saved> {
        let mut cfg = self.editable()?;
        if !cfg.subscriptions.iter().any(|p| p.id == id) {
            return Err(Error::NotFound);
        }
        cfg.subscriptions.retain(|p| p.id != id);
        self.volume.borrow_mut().configure(cfg)?;
        Ok(Saved { ok: true })
    }
    fn remove_bundle(&self, id: &str) -> Result<Saved> {
        if self
            .editable()?
            .subscriptions
            .iter()
            .any(|p| p.id == id && p.auto)
        {
            return Err(Error::Conflict);
        }
        self.volume.borrow_mut().remove(id)?;
        Ok(Saved { ok: true })
    }
}
