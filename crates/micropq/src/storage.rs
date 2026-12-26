use super::*;
use core::ops::{Deref, DerefMut, Range};

pub const PAGE: usize = 8192;

/// Decimal MB/s is bytes per microsecond. A zero cost still merges adjacent sectors.
#[derive(Clone, Copy)]
pub struct ReadCost {
    pub mbps: u32,
    pub seek_us: u32,
}

/// Exclusive ownership until the scorer (or a cancelled read) returns the page.
/// The pool must supply pages with alignment suitable for its own driver.
pub struct PageLease {
    page: Option<&'static mut [u8; PAGE]>,
    recycle: fn(&'static mut [u8; PAGE]),
}
impl PageLease {
    pub fn new(page: &'static mut [u8; PAGE], recycle: fn(&'static mut [u8; PAGE])) -> Self {
        Self {
            page: Some(page),
            recycle,
        }
    }
}
impl Deref for PageLease {
    type Target = [u8; PAGE];
    fn deref(&self) -> &Self::Target {
        self.page.as_deref().unwrap()
    }
}
impl DerefMut for PageLease {
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.page.as_deref_mut().unwrap()
    }
}
impl Drop for PageLease {
    fn drop(&mut self) {
        (self.recycle)(self.page.take().unwrap());
    }
}

pub enum Region<'a> {
    Borrowed(&'a [u8]),
    Shared(&'static [u8]),
    Owned(PageLease, usize),
}
impl AsRef<[u8]> for Region<'_> {
    fn as_ref(&self) -> &[u8] {
        match self {
            Self::Borrowed(b) | Self::Shared(b) => b,
            Self::Owned(page, n) => &page[..*n],
        }
    }
}

/// Immutable bundle source. Mount and metadata use ordinary embedded I/O.
/// A mapping must cover the same file as Read + Seek. A buffered source may
/// supply pool pages so reads land directly in transferable worker memory.
pub trait Storage: Read + Seek {
    fn mapping(&self) -> Option<Region<'_>> {
        None
    }
    fn cost(&self) -> Option<ReadCost> {
        None
    }
    fn try_page(&self) -> Option<PageLease> {
        None
    }
    fn acquire<'a>(
        &'a mut self,
        at: u64,
        dst: &'a mut [u8],
    ) -> impl Future<Output = Result<Region<'a>, Error>>
    where
        Self: Sized,
    {
        async move {
            at.checked_add(dst.len() as u64).ok_or(Error::Invalid)?;
            if dst.len() > PAGE {
                return Err(Error::Budget);
            }
            if let Some(mut page) = Self::try_page(self) {
                read_at(self, at, &mut page[..dst.len()]).await?;
                Ok(Region::Owned(page, dst.len()))
            } else {
                read_at(self, at, dst).await?;
                Ok(Region::Borrowed(dst))
            }
        }
    }
}
/// Opt into plain buffered I/O for any existing reader, including a mapped cursor.
impl<R: Read + Seek> Storage for &mut R {}
impl Storage for Cursor<'_> {
    fn mapping(&self) -> Option<Region<'_>> {
        Some(match self.shared {
            Some(data) => Region::Shared(data),
            None => Region::Borrowed(self.data),
        })
    }
}

/// Consume the scan budget in whole rows, before sorting spans for physical I/O.
pub(super) fn trim(span: &mut Span, remaining: u64) -> u64 {
    let rows = remaining.min(u64::from(span.end - span.first));
    span.end = span.first + rows as u32;
    remaining - rows
}

pub(super) fn address(base: u64, row: u32) -> u64 {
    base + u64::from(row) * 32
}

pub(super) fn direct(span: &Span, base: u64) -> Range<u64> {
    let start = address(base, span.first);
    start..address(base, span.end).min(start + PAGE as u64)
}

/// Consume only complete rows from the current span, excluding padding and gaps.
pub(super) fn chunk(span: &mut Span, base: u64, start: u64, len: usize) -> (u32, Range<usize>) {
    let offset = (address(base, span.first) - start) as usize;
    let rows = (span.end - span.first).min(((len - offset) / 32) as u32);
    span.first += rows;
    (rows, offset..offset + rows as usize * 32)
}

fn sector(pos: u64, block: u64) -> u64 {
    pos / block * block
}

fn sector_end(pos: u64, block: u64) -> u64 {
    pos.div_ceil(block) * block
}

/// Grow a physical read, never the set of scored rows. Sector padding may
/// touch metadata but must not run past the validated searchable extent.
pub(super) fn plan(
    spans: &[Span],
    base: u64,
    extent: u64,
    block: u64,
    cost: ReadCost,
) -> Range<u64> {
    let first = &spans[0];
    let start = sector(address(base, first.first), block);
    let cap = (start + PAGE as u64).min(extent);
    let gap = u64::from(cost.mbps) * u64::from(cost.seek_us);
    let mut end = sector_end(address(base, first.end), block);
    let mut i = 1;
    while i < spans.len() {
        let next = &spans[i];
        if end >= cap || next.slot != first.slot {
            break;
        }
        let at = address(base, next.first);
        if at + 32 > cap || sector(at, block).saturating_sub(end) > gap {
            break;
        }
        end = sector_end(address(base, next.end), block);
        i += 1;
    }
    start..end.min(cap)
}
