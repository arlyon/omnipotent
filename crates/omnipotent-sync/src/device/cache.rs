//! Reserve an inactive extent for a catalogue snapshot. Its pointer, source
//! pin and rollback floor are committed in the same metadata transaction.
use super::{
    Device, Feed, Network, Settings, Source,
    flash::{Flash, SECTOR, Volume},
};
use crate::{Error, Remote, Result, Verified, Watch};
use alloc::{string::String, vec::Vec};
fn buffer(bytes: usize) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    out.try_reserve_exact(bytes).map_err(|_| Error::Space)?;
    out.resize(bytes, 0);
    Ok(out)
}
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Cache {
    pub id: String,
    pub offset: usize,
    pub root: usize,
    pub length: usize,
}
impl Cache {
    fn position(&self, index: &Verified, position: usize) -> Result<usize> {
        let mut at = self.root.next_multiple_of(SECTOR);
        for page in index.pages.get(..position).ok_or(Error::NotFound)? {
            at = at
                .checked_add(page.bytes.next_multiple_of(SECTOR))
                .ok_or(Error::Space)?;
        }
        if at > self.length {
            return Err(Error::Integrity);
        }
        self.offset.checked_add(at).ok_or(Error::Integrity)
    }
}
impl Feed {
    pub(super) fn restore<F: Flash>(source: Source, v: &mut Volume<F>) -> Result<Self> {
        let mut watch = Watch::default();
        let mut cfg = v.settings().clone();
        let index = if let Some(c) = cfg.cache.iter().find(|c| c.id == source.id) {
            watch.bytes.resize(c.root, 0);
            v.flash.read(c.offset, &mut watch.bytes)?;
            // Corrupt cache data must not prevent reading unrelated installed
            // collections. A refresh can repair it against the persisted floor.
            match watch.observe(Some(&source.publisher), None) {
                Ok(i) if matches!(cfg.record(&source.id, &i), Ok(false)) => Some(i),
                _ => {
                    watch = Watch::default();
                    None
                }
            }
        } else {
            None
        };
        Ok(Self {
            source,
            watch,
            index,
        })
    }
    pub(super) fn page<F: Flash>(&self, v: &mut Volume<F>, position: usize) -> Result<Verified> {
        let index = self.index.as_ref().ok_or(Error::NotFound)?;
        if index.pages.is_empty() && position == 0 {
            return Ok(index.clone());
        }
        let page = index.pages.get(position).ok_or(Error::NotFound)?;
        let c = v
            .settings()
            .cache
            .iter()
            .find(|c| c.id == self.source.id)
            .ok_or(Error::NotFound)?;
        let offset = c.position(index, position)?;
        c.position(index, position + 1)?;
        let mut bytes = buffer(page.bytes)?;
        v.flash.read(offset, &mut bytes)?;
        index.page(position, &bytes)
    }
    pub(super) fn lookup<F: Flash>(&self, v: &mut Volume<F>, id: &str) -> Result<Option<Verified>> {
        self.position(id).map(|i| self.page(v, i)).transpose()
    }
    pub(super) fn position(&self, id: &str) -> Option<usize> {
        let index = self.index.as_ref()?;
        if index.pages.is_empty() {
            return Some(0);
        }
        let i = index.pages.partition_point(|page| page.last.as_str() < id);
        index
            .pages
            .get(i)
            .filter(|page| page.contains(id))
            .map(|_| i)
    }
}
impl<F: Flash> Device<F> {
    // A signed root commits to page hashes, not individual generation floors.
    // Compare overlapping old ranges before committing a refreshed snapshot,
    // even if this refresh changed the page boundaries or became inline.
    fn check_page(&self, source: &Source, next: &Verified) -> Result<()> {
        let feeds = self.feeds.borrow();
        let Some(feed) = feeds.iter().find(|f| f.source == *source) else {
            return Ok(());
        };
        let Some(old) = &feed.index else {
            return Ok(());
        };
        if old.pages.is_empty() {
            return next.check_releases(old);
        }
        for (i, range) in old.pages.iter().enumerate() {
            if next.collections.iter().any(|r| range.contains(&r.id)) {
                let previous = feed.page(&mut self.volume.borrow_mut(), i)?;
                next.check_releases(&previous)?;
            }
        }
        Ok(())
    }
    pub(super) async fn cache_index(
        &self,
        net: &mut impl Network,
        source: &Source,
        watch: &Watch,
        index: &Verified,
        cfg: &mut Settings,
    ) -> Result<()> {
        if watch.bytes.is_empty() {
            return Err(Error::Integrity);
        }
        if index.pages.is_empty() {
            self.check_page(source, index)?;
        }
        let mut cache = Cache {
            id: source.id.clone(),
            offset: 0,
            root: watch.bytes.len(),
            length: usize::MAX,
        };
        cache.length = cache.position(index, index.pages.len())?;
        cache.offset = match self.volume.borrow().reserve_cache(cache.length) {
            Ok(offset) => offset,
            // A single inline root can still be served from the verified Watch
            // on a full device. Never displace user content to cache metadata.
            Err(Error::Space) if index.pages.is_empty() => {
                cfg.cache.retain(|c| c.id != source.id);
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        self.volume
            .borrow_mut()
            .stage_cache(cache.offset, &watch.bytes)?;
        for (i, p) in index.pages.iter().enumerate() {
            let mut remote = net.body(source).await?;
            remote.open(&p.path(), 0, p.bytes as u64).await?;
            let mut bytes = buffer(p.bytes)?;
            let mut at = 0;
            while at < bytes.len() {
                if self.cancel.get() {
                    return Err(Error::Interrupted);
                }
                let n = remote.read(&mut bytes[at..]).await?;
                if n == 0 || n > bytes.len() - at {
                    return Err(Error::Io);
                }
                at += n;
            }
            self.check_page(source, &index.page(i, &bytes)?)?;
            self.volume
                .borrow_mut()
                .stage_cache(cache.position(index, i)?, &bytes)?;
        }
        cfg.cache.retain(|c| c.id != source.id);
        cfg.cache.push(cache);
        Ok(())
    }
}
