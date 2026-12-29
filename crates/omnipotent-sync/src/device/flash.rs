//! Partition-relative NOR volume. The two metadata banks are copy-on-write;
//! payload sectors are never shared between an active and an incoming generation.
use super::{Installed, Settings};
use crate::{Active, Error, Hash, Release, Result, SLOT, Store, decode, sha256};
use alloc::{boxed::Box, string::String, vec, vec::Vec};
use core::cell::RefCell;
use serde::{Deserialize, Serialize};

pub const SECTOR: usize = 4096;
// OMF1 fixes the start of payload data at sector eight. Each atomic
// metadata bank owns half that prefix so a torn write cannot destroy the
// other epoch. Moving this boundary without relocating live extents could
// overwrite installed content. Large roots use the same atomic banks as
// pointers to two reserved, alternating copies in the allocation area.
const BANK: usize = SECTOR * 4;
const DATA: usize = BANK * 2;
const HEADER: usize = 48;
const MAGIC: &[u8; 4] = b"OMF1";
const EXTERNAL: &[u8; 4] = b"OMF2";
const CHECKPOINT: usize = SECTOR * 64;

/// An exclusively reserved partition, not an absolute address space. `replace`
/// must erase and durably program exactly one aligned sector before returning.
pub trait Flash {
    fn device_info(&self) -> Option<crate::api::DeviceInfo> {
        None
    }
    /// Whole chip and running application image sizes, if backed by physical NOR.
    fn chip_and_firmware_bytes(&self) -> Option<(usize, usize)>;
    fn capacity(&self) -> usize;
    fn read(&mut self, offset: usize, dst: &mut [u8]) -> Result<()>;
    fn replace(&mut self, offset: usize, sector: &[u8; SECTOR]) -> Result<()>;
    /// Uncommitted payload. Buffered media must persist these sectors before
    /// the next durable `replace` publishes a new metadata bank.
    fn stage(&mut self, offset: usize, sector: &[u8; SECTOR]) -> Result<()> {
        self.replace(offset, sector)
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct Pending {
    item: Installed,
    written: usize,
}
#[derive(Clone, Copy, Serialize, Deserialize)]
struct External {
    offset: usize,
    slot: usize,
    bytes: usize,
    digest: Hash,
}
impl External {
    fn extent(self, capacity: usize) -> Result<(usize, usize)> {
        if self.slot % SECTOR != 0 || self.bytes == 0 || self.bytes > self.slot {
            return Err(Error::Integrity);
        }
        let length = self.slot.checked_mul(2).ok_or(Error::Integrity)?;
        if self.offset < DATA
            || self.offset % SECTOR != 0
            || self
                .offset
                .checked_add(length)
                .is_none_or(|end| end > capacity)
        {
            return Err(Error::Integrity);
        }
        Ok((self.offset, length))
    }
    fn address(self, bank: usize, capacity: usize) -> Result<usize> {
        let (offset, length) = self.extent(capacity)?;
        Ok(offset + bank * (length / 2))
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
struct Root {
    #[serde(skip)]
    external: Option<External>,
    settings: Settings,
    active: Vec<Installed>,
    pending: Option<Pending>,
    // Only one writer runs. Incomplete transfers retain their own immutable
    // extent when that writer switches to a different collection.
    #[serde(default)]
    parked: Vec<Pending>,
}

fn occupied(bytes: u64) -> Result<usize> {
    usize::try_from(bytes)
        .ok()
        .and_then(|n| n.checked_next_multiple_of(SECTOR))
        .filter(|n| *n > 0)
        .ok_or(Error::Space)
}
impl Root {
    fn gaps(&self, capacity: usize) -> Result<Vec<(usize, usize)>> {
        let mut cursor = DATA;
        let mut gaps = Vec::new();
        let mut extents = Vec::new();
        if let Some(external) = self.external {
            extents.push(external.extent(capacity)?);
        }
        for item in self
            .active
            .iter()
            .chain(self.pending.iter().chain(&self.parked).map(|p| &p.item))
        {
            item.release.validate()?;
            item.subscription().scope()?;
            if item.slot > 1 {
                return Err(Error::Integrity);
            }
            extents.push((item.offset, occupied(item.release.bytes)?));
        }
        for c in &self.settings.cache {
            if c.root == 0
                || c.root > crate::MAX_INDEX
                || c.length < c.root
                || c.length % SECTOR != 0
            {
                return Err(Error::Integrity);
            }
            extents.push((c.offset, c.length));
        }
        extents.sort_unstable();
        for (offset, length) in extents {
            if offset % SECTOR != 0 || offset < cursor {
                return Err(Error::Integrity);
            }
            if offset > cursor {
                gaps.push((cursor, offset - cursor));
            }
            cursor = offset.checked_add(length).ok_or(Error::Space)?;
            if cursor > capacity {
                return Err(Error::Space);
            }
        }
        if cursor < capacity {
            gaps.push((cursor, capacity - cursor));
        }
        Ok(gaps)
    }
}

pub struct Volume<F> {
    pub(crate) flash: F,
    root: Root,
    epoch: u64,
    // Bytes after the most recent full sector are deliberately volatile.
    buffer: Box<[u8; SECTOR]>,
    poisoned: bool,
}
fn load<F: Flash>(flash: &mut F, bank: usize) -> Result<Option<(u64, Root)>> {
    let mut head = [0; HEADER];
    flash.read(bank * BANK, &mut head)?;
    if head.iter().all(|&b| b == 0xff) {
        return Ok(None);
    }
    let n = u32::from_le_bytes(head[12..16].try_into().unwrap()) as usize;
    if (&head[..4] != MAGIC && &head[..4] != EXTERNAL) || n > BANK - HEADER {
        return Err(Error::Integrity);
    }
    let mut data = vec![0; 16 + n];
    data[..16].copy_from_slice(&head[..16]);
    flash.read(bank * BANK + HEADER, &mut data[16..])?;
    if sha256(&data) != head[16..] {
        return Err(Error::Integrity);
    }
    let epoch = u64::from_le_bytes(head[4..12].try_into().unwrap());
    if epoch == 0 || epoch as usize % 2 != bank {
        return Err(Error::Integrity);
    }
    let root: Root = if &head[..4] == EXTERNAL {
        let pointer: External =
            serde_json::from_slice(&data[16..]).map_err(|_| Error::Integrity)?;
        let start = pointer.address(bank, flash.capacity())?;
        let mut body = Vec::new();
        body.try_reserve_exact(pointer.bytes)
            .map_err(|_| Error::Space)?;
        body.resize(pointer.bytes, 0);
        flash.read(start, &mut body)?;
        if sha256(&body) != pointer.digest {
            return Err(Error::Integrity);
        }
        let mut root: Root = serde_json::from_slice(&body).map_err(|_| Error::Integrity)?;
        root.external = Some(pointer);
        root
    } else {
        serde_json::from_slice(&data[16..]).map_err(|_| Error::Integrity)?
    };
    root.gaps(flash.capacity())?;
    for p in root.pending.iter().chain(&root.parked) {
        if p.written as u64 > p.item.release.bytes
            || (p.written % SECTOR != 0 && p.written as u64 != p.item.release.bytes)
        {
            return Err(Error::Integrity);
        }
    }
    Ok(Some((epoch, root)))
}
impl<F: Flash> Volume<F> {
    pub fn open(mut flash: F) -> Result<Self> {
        if flash.capacity() <= DATA || flash.capacity() % SECTOR != 0 {
            return Err(Error::Space);
        }
        let mut roots = Vec::new();
        let mut damaged = false;
        for bank in 0..2 {
            match load(&mut flash, bank) {
                Ok(Some(v)) => roots.push(v),
                Ok(None) => {}
                Err(Error::Integrity) => damaged = true,
                Err(e) => return Err(e),
            }
        }
        let (epoch, root) = match roots.into_iter().max_by_key(|r| r.0) {
            Some(v) => v,
            None if damaged => return Err(Error::Integrity),
            None => (0, Root::default()),
        };
        Ok(Self {
            flash,
            root,
            epoch,
            buffer: Box::new([0xff; SECTOR]),
            poisoned: false,
        })
    }
    pub fn into_flash(self) -> F {
        self.flash
    }
    pub fn installed(&self) -> &[Installed] {
        &self.root.active
    }
    pub(super) fn sequence(&self) -> u64 {
        self.epoch
    }
    pub fn settings(&self) -> &Settings {
        &self.root.settings
    }
    pub(super) fn reserve_cache(&self, length: usize) -> Result<usize> {
        self.root
            .gaps(self.flash.capacity())?
            .into_iter()
            // OPFS charges the logical high-water mark, even for sparse files.
            // Use the lowest free extent rather than extending to card capacity.
            .find(|(_, n)| *n >= length)
            .map(|(start, _)| start)
            .ok_or(Error::Space)
    }
    pub(super) fn stage_cache(&mut self, offset: usize, bytes: &[u8]) -> Result<()> {
        if self.poisoned {
            return Err(Error::Io);
        }
        let mut sector = Box::new([0xff; SECTOR]);
        for (i, chunk) in bytes.chunks(SECTOR).enumerate() {
            sector.fill(0xff);
            sector[..chunk.len()].copy_from_slice(chunk);
            self.flash.stage(offset + i * SECTOR, &sector)?;
        }
        Ok(())
    }
    pub fn free(&self) -> Result<(usize, usize)> {
        let gaps = self.root.gaps(self.flash.capacity())?;
        Ok((
            gaps.iter().map(|g| g.1).sum(),
            gaps.iter().map(|g| g.1).max().unwrap_or(0),
        ))
    }
    pub fn capacity(&self) -> usize {
        self.flash.capacity() - DATA
    }
    pub fn physical(&self) -> Result<Option<crate::catalog::PhysicalFlash>> {
        let Some((total, firmware)) = self.flash.chip_and_firmware_bytes() else {
            return Ok(None);
        };
        // Include boot space, spare application space and both metadata banks.
        let reserved = total
            .checked_sub(self.capacity())
            .and_then(|n| n.checked_sub(firmware))
            .ok_or(Error::Integrity)?;
        Ok(Some(crate::catalog::PhysicalFlash {
            total: total as u64,
            firmware: firmware as u64,
            reserved: reserved as u64,
        }))
    }
    pub fn progress(&self) -> Option<(&Installed, usize)> {
        self.root.pending.as_ref().map(|p| (&p.item, p.written))
    }
    pub(super) fn partials(&self) -> impl Iterator<Item = (&Installed, usize)> {
        self.root
            .pending
            .iter()
            .chain(&self.root.parked)
            .map(|p| (&p.item, p.written))
    }
    pub(super) fn measure(&self, q: &crate::downloads::Queue) -> Result<crate::downloads::Queue> {
        q.measure(|entry| {
            if let Some((_, done)) = self
                .partials()
                .find(|(i, _)| entry.target.check(&i.publisher, &i.release).is_ok())
            {
                return Ok((done as u64, 0));
            }
            Ok((0, occupied(entry.bytes)? as u64))
        })
    }
    /// Match prepare's first-fit allocation, including fragmentation. Do not
    /// count space an update might free: activation or verification can fail.
    pub(super) fn check_space(&self, q: &crate::downloads::Queue) -> Result<()> {
        let mut gaps = self.root.gaps(self.flash.capacity())?;
        for item in &q.items {
            if self
                .partials()
                .any(|(p, _)| item.target.check(&p.publisher, &p.release).is_ok())
            {
                continue;
            }
            let size = occupied(item.bytes)?;
            let gap = gaps
                .iter_mut()
                .find(|(_, length)| *length >= size)
                .ok_or(Error::Space)?;
            gap.1 -= size;
        }
        Ok(())
    }
    pub(super) fn set_downloads(&mut self, q: crate::downloads::Queue) -> Result<()> {
        let mut next = self.root.clone();
        let keep = |p: &Pending| {
            !self.settings().downloads.items.iter().any(|i| {
                i.target.check(&p.item.publisher, &p.item.release).is_ok()
                    && !q.items.iter().any(|row| row.target == i.target)
            })
        };
        next.parked.retain(keep);
        next.pending = next.pending.filter(keep);
        next.settings.downloads = q;
        self.save(next)
    }
    fn save(&mut self, mut next: Root) -> Result<()> {
        if self.poisoned {
            return Err(Error::Io);
        }
        next.gaps(self.flash.capacity())?;
        let epoch = self.epoch.checked_add(1).ok_or(Error::Space)?;
        // A queue edit can arrive between two short writes. Never persist
        // the buffered tail as completed bytes, or drop it from the live writer.
        let live = next.pending.as_ref().map(|p| p.written);
        if let Some(p) = &mut next.pending
            && p.written as u64 != p.item.release.bytes
        {
            p.written -= p.written % SECTOR;
        }
        let body = serde_json::to_vec(&next).map_err(|_| Error::Invalid)?;
        if let (Some(p), Some(n)) = (&mut next.pending, live) {
            p.written = n;
        }
        let bank = epoch as usize % 2;
        let capacity = self.flash.capacity();
        let (magic, body) = if body.len() > BANK - HEADER {
            let slot = occupied(body.len() as u64)?;
            let pair = slot.checked_mul(2).ok_or(Error::Space)?;
            let (offset, slot) = match self.root.external {
                // Keep the previous stride when shrinking, so removal on a full
                // volume never needs an extra extent or overwrites the live copy.
                Some(old) if old.slot >= slot => (old.offset, old.slot),
                _ => {
                    // A removed payload is still owned by the previous epoch until
                    // the final bank switch. Use space free in BOTH snapshots.
                    let old = self.root.gaps(capacity)?;
                    let new = next.gaps(capacity)?;
                    let mut i = 0;
                    let offset = new
                        .into_iter()
                        .find_map(|(start, length)| {
                            while i < old.len() && old[i].0 < start + length {
                                let (a, n) = old[i];
                                let at = start.max(a);
                                if (a + n).min(start + length).saturating_sub(at) >= pair {
                                    return Some(at);
                                }
                                if a + n > start + length {
                                    break;
                                }
                                i += 1;
                            }
                            None
                        })
                        .ok_or(Error::Space)?;
                    (offset, slot)
                }
            };
            let pointer = External {
                offset,
                slot,
                bytes: body.len(),
                digest: sha256(&body),
            };
            next.external = Some(pointer);
            next.gaps(capacity)?;
            self.stage_cache(pointer.address(bank, capacity)?, &body)?;
            (
                EXTERNAL,
                serde_json::to_vec(&pointer).map_err(|_| Error::Invalid)?,
            )
        } else {
            next.external = None;
            (MAGIC, body)
        };
        let mut data = Vec::with_capacity(BANK);
        data.extend(magic);
        data.extend(epoch.to_le_bytes());
        data.extend((body.len() as u32).to_le_bytes());
        data.extend(&body);
        let digest = sha256(&data);
        data.resize((HEADER + body.len()).next_multiple_of(SECTOR), 0xff);
        data.copy_within(16..16 + body.len(), HEADER);
        data[16..HEADER].copy_from_slice(&digest);
        // Write header last. On ambiguous I/O failure only a remount can safely
        // decide which generation owns each extent.
        self.poisoned = true;
        for (i, sector) in data.chunks_exact(SECTOR).enumerate().rev() {
            self.flash.replace(
                bank * BANK + i * SECTOR,
                sector.try_into().map_err(|_| Error::Invalid)?,
            )?;
        }
        if load(&mut self.flash, bank)?.map(|r| r.0) != Some(epoch) {
            return Err(Error::Integrity);
        }
        self.epoch = epoch;
        self.root = next;
        self.poisoned = false;
        Ok(())
    }
    pub fn configure(&mut self, mut settings: Settings) -> Result<()> {
        settings
            .cache
            .retain(|c| settings.indexes.iter().any(|s| s.id == c.id));
        let mut next = self.root.clone();
        next.settings = settings;
        self.save(next)
    }
    pub fn remove(&mut self, id: &str) -> Result<()> {
        let mut next = self.root.clone();
        if next
            .settings
            .downloads
            .items
            .iter()
            .any(|i| i.target.id == id)
        {
            return Err(Error::Conflict);
        }
        let old = next.active.len();
        next.active.retain(|x| x.release.id != id);
        if next
            .pending
            .as_ref()
            .is_some_and(|p| p.item.release.id == id)
        {
            next.pending = None;
        } else if old == next.active.len() {
            return Err(Error::Invalid);
        }
        self.save(next)
    }
    pub(super) fn prepare(&mut self, publisher: String, release: Release) -> Result<()> {
        if self.poisoned {
            return Err(Error::Io);
        }
        if let Some(old) = self.root.active.iter().find(|a| a.release.id == release.id) {
            if old.publisher != publisher {
                return Err(Error::Conflict);
            }
            if old.release.generation >= release.generation {
                return Err(Error::Rollback);
            }
        }
        if self
            .root
            .pending
            .as_ref()
            .is_some_and(|p| p.item.publisher == publisher && p.item.release == release)
        {
            return Ok(());
        }
        self.suspend();
        let mut next = self.root.clone();
        if let Some(p) = next.pending.take() {
            next.parked.push(p);
        }
        if let Some(i) = next
            .parked
            .iter()
            .position(|p| p.item.publisher == publisher && p.item.release == release)
        {
            next.pending = Some(next.parked.remove(i));
            self.buffer.fill(0xff);
            return self.save(next);
        }
        let n = occupied(release.bytes)?;
        let offset = self
            .root
            .gaps(self.flash.capacity())?
            .into_iter()
            .find(|g| g.1 >= n)
            .ok_or(Error::Space)?
            .0;
        next.pending = Some(Pending {
            item: Installed {
                publisher,
                release,
                offset,
                slot: 0,
            },
            written: 0,
        });
        self.buffer.fill(0xff);
        self.save(next)
    }
    /// Only sector-aligned, durable progress may enter the next configuration record.
    pub(super) fn suspend(&mut self) {
        if let Some(p) = &mut self.root.pending {
            if p.written as u64 != p.item.release.bytes {
                p.written -= p.written % SECTOR;
                self.buffer.fill(0xff);
            }
        }
    }
    /// Persist a manual stop together with its policy so reboot cannot restart it.
    pub(super) fn stop_transfer(&mut self, id: &str, discard: bool) -> Result<()> {
        self.suspend();
        let mut next = self.root.clone();
        if !next
            .pending
            .as_ref()
            .is_some_and(|p| p.item.release.id == id)
        {
            return Err(Error::Conflict);
        }
        if discard {
            next.pending = None;
        }
        next.settings.downloads.finish(id, !discard, discard, None);
        for policy in next
            .settings
            .subscriptions
            .iter_mut()
            .filter(|p| p.id == id)
        {
            policy.auto = false;
        }
        self.save(next)
    }
    pub(super) fn clear_partials(&mut self) -> Result<()> {
        let mut next = self.root.clone();
        next.settings.downloads.items.retain(|i| {
            !self
                .partials()
                .any(|(p, _)| i.target.check(&p.publisher, &p.release).is_ok())
        });
        next.pending = None;
        next.parked.clear();
        self.save(next)
    }
    pub(super) fn cancel(&mut self) -> Result<()> {
        if self.root.pending.is_some() {
            let mut next = self.root.clone();
            next.pending = None;
            self.save(next)?;
        }
        Ok(())
    }
    fn pending(&self, d: &Hash) -> Result<&Pending> {
        if self.poisoned {
            return Err(Error::Io);
        }
        let p = self.root.pending.as_ref().ok_or(Error::Invalid)?;
        if &decode::<32>(&p.item.release.sha256)? != d {
            return Err(Error::Conflict);
        }
        Ok(p)
    }
    fn append(&mut self, d: &Hash, offset: u64, mut bytes: &[u8]) -> Result<()> {
        let p = self.pending(d)?;
        let (start, total) = (p.item.offset, p.item.release.bytes as usize);
        if offset != p.written as u64 || bytes.len() > total - p.written {
            return Err(Error::Invalid);
        }
        while !bytes.is_empty() {
            let p = self.root.pending.as_mut().ok_or(Error::Invalid)?;
            let at = p.written % SECTOR;
            let take = bytes.len().min(SECTOR - at);
            self.buffer[at..at + take].copy_from_slice(&bytes[..take]);
            bytes = &bytes[take..];
            let end = p.written + take;
            if end % SECTOR == 0 || end == total {
                self.flash.stage(start + p.written - at, &self.buffer)?;
                self.buffer.fill(0xff);
            }
            p.written = end;
            if end % CHECKPOINT == 0 || end == total {
                self.save(self.root.clone())?;
            }
        }
        Ok(())
    }
}

/// Synchronous sector access only. No RefCell borrow survives network I/O.
pub(super) struct Writer<'a, F>(pub &'a RefCell<Volume<F>>, pub &'a core::cell::Cell<bool>);
impl<F: Flash> Store for Writer<'_, F> {
    fn slots(&mut self, scope: &Hash) -> Result<[[u8; SLOT]; 2]> {
        let mut slots = [[0; SLOT]; 2];
        for item in self.0.borrow().installed() {
            if &item.subscription().scope()? == scope {
                let r = &item.release;
                let slot = item.slot;
                slots[slot] = Active {
                    slot,
                    generation: r.generation,
                    digest: decode(&r.sha256)?,
                    bytes: r.bytes,
                }
                .encode(scope);
            }
        }
        Ok(slots)
    }
    fn available(&self) -> Result<u64> {
        let v = self.0.borrow();
        let p = v.root.pending.as_ref().ok_or(Error::Invalid)?;
        Ok(p.item.release.bytes - p.written as u64)
    }
    fn staged_len(&self, d: &Hash) -> Result<u64> {
        Ok(self.0.borrow().pending(d)?.written as u64)
    }
    fn read(&mut self, d: &Hash, offset: u64, buf: &mut [u8]) -> Result<usize> {
        if self.1.get() {
            return Err(Error::Interrupted);
        }
        let mut v = self.0.borrow_mut();
        let p = v.pending(d)?;
        if offset > p.written as u64 || buf.len() > p.written - offset as usize {
            return Err(Error::Invalid);
        }
        let at = p.item.offset + offset as usize;
        v.flash.read(at, buf)?;
        Ok(buf.len())
    }
    fn append(&mut self, d: &Hash, offset: u64, bytes: &[u8]) -> Result<()> {
        if self.1.get() {
            return Err(Error::Interrupted);
        }
        self.0.borrow_mut().append(d, offset, bytes)
    }
    fn discard_staging(&mut self, d: &Hash) -> Result<()> {
        self.0.borrow().pending(d)?;
        self.0.borrow_mut().cancel()
    }
    fn promote(&mut self, d: &Hash) -> Result<()> {
        let v = self.0.borrow();
        let p = v.pending(d)?;
        if p.written as u64 != p.item.release.bytes {
            return Err(Error::Interrupted);
        }
        Ok(())
    }
    fn commit(&mut self, scope: &Hash, slot: usize, record: &[u8; SLOT]) -> Result<()> {
        if self.1.get() {
            return Err(Error::Interrupted);
        }
        let mut slots = [[0; SLOT]; 2];
        slots[slot] = *record;
        let active = Active::recover(scope, &slots).ok_or(Error::Integrity)?;
        let mut v = self.0.borrow_mut();
        let p = v.pending(&active.digest)?;
        if p.item.subscription().scope()? != *scope
            || active.generation != p.item.release.generation
            || active.bytes != p.written as u64
        {
            return Err(Error::Conflict);
        }
        let mut next = v.root.clone();
        next.active.retain(|a| a.release.id != p.item.release.id);
        next.active.push(Installed {
            slot,
            ..p.item.clone()
        });
        next.pending = None;
        next.settings
            .downloads
            .finish(&p.item.release.id, false, false, None);
        v.save(next)
    }
}
