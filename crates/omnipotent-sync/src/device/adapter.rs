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
        let active = self.transfer.borrow().as_ref().map(|t| t.id.clone());
        match action {
            Action::Enqueue { items } => {
                if items.is_empty() {
                    return Err(Error::Invalid);
                }
                let mut q = self.downloads();
                let mut pages = super::SelectionPages::default();
                for t in items {
                    self.add_download(&mut q, &t.publisher, &t.id, Some(&t), &mut pages)?;
                }
                return self.admit(q);
            }
            Action::EditDownload { target, operation } => {
                let mut q = self.downloads();
                q.edit(&target, operation, active.as_deref())?;
                return self.save_downloads(q);
            }
            Action::ClearQueue => {
                let mut q = self.downloads();
                q.clear_waiting(active.as_deref());
                return self.save_downloads(q);
            }
            Action::PauseQueue { paused } => {
                let mut q = self.downloads();
                q.paused = paused;
                self.save_downloads(q)?;
                if paused
                    && let Some(t) = self.transfer.borrow_mut().as_mut()
                    && t.stop(t.job, false).is_ok()
                {
                    self.cancel.set(true);
                }
                return Ok(());
            }
            Action::Download { publisher, id } => {
                let mut q = self.downloads();
                self.add_download(
                    &mut q,
                    &publisher,
                    &id,
                    None,
                    &mut super::SelectionPages::default(),
                )?;
                return self.admit(q);
            }
            _ if self.jobs.borrow().iter().any(|j| j.busy()) => return Err(Error::Conflict),
            Action::Sharing { enabled } => {
                let mut settings = self.volume.borrow().settings().clone();
                settings.sharing_disabled = !enabled;
                self.volume.borrow_mut().configure(settings)?;
            }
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
                self.queue(Kind::Discover, base, None)?;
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
                    self.queue(Kind::Refresh, &source.id, None)?;
                } else {
                    self.forget(&source.id)?;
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
            Action::ClearPartial => self.volume.borrow_mut().clear_partials()?,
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
        self.catalog_page(0)
    }
    fn page_may_contain(&self, page: usize, id: &str) -> bool {
        self.feeds
            .borrow()
            .iter()
            .filter_map(|feed| feed.index.as_ref())
            .any(|root| {
                (page == 0 && root.pages.is_empty() && root.collections.iter().any(|r| r.id == id))
                    || root.pages.get(page).is_some_and(|p| p.contains(id))
            })
    }
    fn catalog_page(&mut self, page: usize) -> Result<LibraryState> {
        let mut volume = self.volume.borrow_mut();
        let (free, largest) = volume.free()?;
        let pages = self
            .feeds
            .borrow()
            .iter()
            .filter_map(|f| f.index.as_ref())
            .map(|i| i.pages.len())
            .max()
            .unwrap_or(0)
            .max(1);
        if page >= pages {
            return Err(Error::NotFound);
        }
        let mut available = Vec::new();
        for feed in self.feeds.borrow().iter() {
            if feed
                .index
                .as_ref()
                .is_some_and(|root| page < root.pages.len().max(1))
            {
                let index = feed.page(&mut volume, page)?;
                for r in &index.collections {
                    let mut item = advertised(
                        &feed.source.url,
                        r.issuer(&index.publisher),
                        r,
                        &self.model,
                        "",
                    );
                    item.required = r
                        .bytes
                        .checked_next_multiple_of(super::flash::SECTOR as u64)
                        .unwrap_or(u64::MAX);
                    if let Some((_, bytes)) = volume.partials().find(|(pending, _)| {
                        pending.publisher == item.publisher && pending.release == *r
                    }) {
                        item.staged = Some(bytes as u64);
                        item.required = 0;
                    }
                    available.push(item);
                }
            }
        }
        let jobs = self.jobs.borrow();
        let busy = jobs.iter().find(|j| j.busy()).map(|j| &j.target);
        // Download failures belong to the durable row. A failed item must not
        // mask the outcome of a subsequent management request.
        let error = jobs
            .last()
            .filter(|j| j.kind != Kind::Download)
            .and_then(|j| j.error.as_ref());
        Ok(LibraryState {
            queue: volume.measure(&volume.settings().downloads)?,
            sharing: !volume.settings().sharing_disabled,
            native: crate::catalog::central(),
            pages,
            flash: volume.physical()?,
            visible: false,
            sources: self
                .feeds
                .borrow()
                .iter()
                .map(|feed| CatalogSource {
                    url: feed.source.url.clone(),
                    publisher: feed.source.publisher.clone(),
                    sequence: feed.index.as_ref().map(|index| index.sequence),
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
            partial: volume.partials().map(|(_, n)| n as u64).sum(),
        })
    }
    fn registry(&self, page: Option<&str>) -> Result<Vec<u8>> {
        let v = self.volume.borrow();
        if v.settings().sharing_disabled {
            return Err(Error::NotFound);
        }
        crate::inventory::snapshot(
            v.settings().node_seed.as_ref().ok_or(Error::Integrity)?,
            v.sequence(),
            v.installed()
                .iter()
                .map(|i| (i.publisher.as_str(), &i.release)),
            page,
        )
    }
    fn shared_object(&self, digest: &str) -> Result<Mount<Self::Source<'_>>> {
        let v = self.volume.borrow();
        if v.settings().sharing_disabled {
            return Err(Error::NotFound);
        }
        let item = v
            .installed()
            .iter()
            .find(|i| i.release.sha256 == digest && i.release.shareable())
            .ok_or(Error::NotFound)?;
        item.release.verify_proof(&item.publisher)?;
        Ok(Mount {
            id: item.release.id.clone(),
            generation: item.release.generation,
            bytes: item.release.bytes,
            source: Extent {
                device: self,
                item: item.clone(),
            },
        })
    }
    fn device_info(&self) -> Option<crate::api::DeviceInfo> {
        self.volume.borrow().flash.device_info()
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
