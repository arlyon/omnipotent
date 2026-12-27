//! Snapshot adapter for the shared library. No reads from staging extents.
use super::{Device, Installed, Kind, ManagementApi, flash::Flash};
use crate::{
    Error, Result,
    api::{Capabilities, DeviceStatus},
    catalog::{Action, CatalogSource, Collection, LibraryState, advertised},
    library::{Backend, Mount, ReadAt},
};
use alloc::vec::Vec;

pub struct Extent<'a, F> {
    device: &'a Device<F>,
    item: Installed,
}
impl<F: Flash> ReadAt for Extent<'_, F> {
    fn read_at(&self, at: u64, buf: &mut [u8]) -> Result<()> {
        if at
            .checked_add(buf.len() as u64)
            .is_none_or(|end| end > self.item.release.bytes)
        {
            return Err(Error::Invalid);
        }
        let offset = self
            .item
            .offset
            .checked_add(usize::try_from(at).map_err(|_| Error::Invalid)?)
            .ok_or(Error::Invalid)?;
        self.device.volume.borrow_mut().flash.read(offset, buf)
    }
    fn read_stream(&self, at: u64, buf: &mut [u8]) -> Result<()> {
        if !self
            .device
            .volume
            .borrow()
            .installed()
            .iter()
            .any(|active| {
                active.offset == self.item.offset
                    && active.release.sha256 == self.item.release.sha256
            })
        {
            return Err(Error::Conflict);
        }
        self.read_at(at, buf)
    }
}
impl<F: Flash> Device<F> {
    fn apply(&self, action: Action) -> Result<()> {
        if let Action::Pause { job } | Action::Cancel { job } = action {
            self.transfer
                .borrow_mut()
                .as_mut()
                .ok_or(Error::Conflict)?
                .stop(job, matches!(action, Action::Cancel { .. }))?;
            self.cancel.set(true);
            return Ok(());
        }
        if self.jobs.borrow().iter().any(|j| j.busy()) {
            return Err(Error::Conflict);
        }
        match action {
            Action::Pause { .. } | Action::Cancel { .. } => return Err(Error::Conflict),
            Action::AutoUpdate {
                publisher,
                id,
                enabled,
            } => {
                if !self
                    .installed()
                    .iter()
                    .any(|i| i.publisher == publisher && i.release.id == id)
                {
                    return Err(Error::NotFound);
                }
                let mut cfg = self.volume.borrow().settings().clone();
                if let Some(policy) = cfg.subscriptions.iter_mut().find(|p| p.id == id) {
                    if policy.publisher != publisher || (enabled && policy.pinned.is_some()) {
                        return Err(Error::Conflict);
                    }
                    policy.auto = enabled;
                } else if enabled {
                    if cfg.subscriptions.len() >= super::MAX_BUNDLES {
                        return Err(Error::Space);
                    }
                    cfg.subscriptions.push(super::Policy {
                        id,
                        publisher,
                        auto: true,
                        pinned: None,
                    });
                }
                self.volume.borrow_mut().configure(cfg)?;
                if enabled {
                    self.automatic()?;
                }
            }
            Action::Add { url } => {
                let base = crate::lan::Endpoint::parse(&url)?.base;
                if self.feeds.borrow().iter().any(|f| f.source.url == base) {
                    return Err(Error::Conflict);
                }
                self.queue(Kind::Discover, base)?;
            }
            Action::Refresh { ref url } | Action::Forget { ref url } => {
                let source = self
                    .feeds
                    .borrow()
                    .iter()
                    .find(|f| f.source.url == *url)
                    .map(|f| f.source.clone())
                    .ok_or(Error::Invalid)?;
                if matches!(action, Action::Refresh { .. }) {
                    self.queue(Kind::Refresh, &source.id)?;
                } else {
                    self.forget(&source.id)?;
                }
            }
            Action::Download { publisher, id } => {
                let sub = self.subscription(&id)?;
                if sub.publisher != publisher {
                    return Err(Error::Conflict);
                }
                let (_, _, release) = self.pick(&sub)?;
                if self.pending(&sub, &release)? {
                    let volume = self.volume.borrow();
                    if let Some((item, _)) = volume.progress() {
                        if item.publisher != publisher || item.release != release {
                            return Err(Error::Conflict);
                        }
                    } else if release.bytes > volume.free()?.1 as u64 {
                        return Err(Error::Space);
                    }
                    drop(volume);
                    self.queue(Kind::Download, &id)?;
                }
            }
            Action::Remove { publisher, id } => {
                if !self
                    .installed()
                    .iter()
                    .any(|i| i.publisher == publisher && i.release.id == id)
                {
                    return Err(Error::Invalid);
                }
                self.remove_bundle(&id)?;
            }
            Action::ClearPartial => self.volume.borrow_mut().cancel()?,
            Action::SetLocal { .. } => return Err(Error::Unsupported),
        }
        Ok(())
    }
}
impl<F: Flash> Backend for &Device<F> {
    type Source<'a>
        = Extent<'a, F>
    where
        Self: 'a;
    fn mounts(&self, format: &str) -> Result<Vec<Mount<Self::Source<'_>>>> {
        Ok(self
            .installed()
            .into_iter()
            .filter(|item| item.release.format == format)
            .map(|item| Mount {
                id: item.release.id.clone(),
                generation: item.release.generation,
                bytes: item.release.bytes,
                source: Extent { device: self, item },
            })
            .collect())
    }
    fn model(&self) -> [u8; 8] {
        self.model
    }
    fn catalog(&mut self, action: Option<Action>) -> Result<LibraryState> {
        if let Some(a) = action {
            self.apply(a)?;
        }
        let volume = self.volume.borrow();
        let (free, largest) = volume.free()?;
        let mut available = Vec::new();
        for feed in self.feeds.borrow().iter() {
            if let Some(index) = &feed.index {
                for r in &index.collections {
                    let mut item = advertised(&index.publisher, r, &self.model, "");
                    item.required = r
                        .bytes
                        .checked_next_multiple_of(super::flash::SECTOR as u64)
                        .unwrap_or(u64::MAX);
                    if let Some((pending, bytes)) = volume.progress() {
                        if pending.publisher == index.publisher && pending.release == *r {
                            item.staged = Some(bytes as u64);
                            item.required = 0;
                        } else {
                            item.blocked = true;
                        }
                    }
                    available.push(item);
                }
            }
        }
        let jobs = self.jobs.borrow();
        let busy = jobs.iter().find(|j| j.busy()).map(|j| &j.target);
        let error = jobs.last().and_then(|j| j.error.as_ref());
        Ok(LibraryState {
            flash: volume.physical()?,
            visible: false,
            sources: volume
                .settings()
                .indexes
                .iter()
                .map(|s| CatalogSource {
                    url: s.url.clone(),
                    publisher: s.publisher.clone(),
                })
                .collect(),
            available,
            installed: volume
                .installed()
                .iter()
                .map(|i| Collection {
                    auto: volume
                        .settings()
                        .subscriptions
                        .iter()
                        .any(|p| p.id == i.release.id && p.publisher == i.publisher && p.auto),
                    publisher: i.publisher.clone(),
                    release: i.release.clone(),
                })
                .collect(),
            free: free as u64,
            capacity: volume.capacity() as u64,
            largest: Some(largest as u64),
            transfer: self.transfer.borrow().clone(),
            busy: busy.cloned(),
            error: error.cloned(),
            partial: volume.progress().map_or(0, |(_, bytes)| bytes as u64),
        })
    }
    fn status(&self) -> DeviceStatus {
        (self.status)()
    }
    fn metadata(&self) -> Capabilities {
        Capabilities {
            management: true,
            registry_only: true,
            preview: None,
        }
    }
    fn management(&self) -> Result<&dyn ManagementApi> {
        Ok(*self)
    }
}
