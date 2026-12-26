//! A rebuildable catalog over immutable v2 search prefixes. Eight adjacent IVF
//! lists form a routing page. Only the directory and coarse layer must be resident.
#![no_std]
#![forbid(unsafe_code)]
use bundle::{Books, Directory, Header, Lut, Vector, inverse_norm};
use embedded_io_async::{ErrorKind, ErrorType, Read, Seek, SeekFrom};
use heapless::{
    Vec,
    binary_heap::{BinaryHeap, Max},
};
use zerocopy::{FromBytes, IntoBytes};

mod prefix;

const FAN: usize = 8;
const MAX_SOURCES: usize = 32;
const MAX_ROOTS: usize = MAX_SOURCES * 256 / FAN;
/// An independent search section ends at `Directory::index_end()`. No record
/// offsets, passage IDs or application trailers are required by this reader.
pub mod bundle {
    use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout, Unaligned, little_endian::U32};
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    pub enum RecordError {
        Invalid,
        Size,
        Version,
    }
    crate::define_pq8_prefix!();
}
mod search;
mod storage;
pub use search::{Batch, Candidates, Lookup};
pub use storage::{PAGE, PageLease, ReadCost, Region, Storage};
const MAX_LISTS: usize = 1024;
const ROOT: usize = 260;
pub const MAX_SHORTLIST: usize = 256;

/// Platform-independent allowance for Work plus the query's bounded lists.
/// Backing storage, platform stack and optional kernel storage are separate.
pub const WORK_BYTES: usize = 224 * 1024;
const _: () = assert!(size_of::<Work>() + 8192 <= WORK_BYTES);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Budget,
    Invalid,
    Incompatible,
    Io,
    Cancelled,
}
impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "index: {self:?}")
    }
}
impl core::error::Error for Error {}

/// Fixed memory for a query or a mount; can live in static SRAM.
#[repr(C, align(16))]
pub struct Work {
    books: Tiles,
    lut: Lut,
    scratch: [[i32; 256]; 32],
    page: [u8; PAGE],
    roots: Vec<Rank, MAX_ROOTS>,
    leaves: BinaryHeap<Rank, Max, MAX_LISTS>,
    spans: Vec<Span, MAX_LISTS>,
    heap: Candidates,
}
impl Work {
    pub const NEW: Self = Self {
        books: [[[[0; 16]; 8]; 16]; 32],
        lut: [[0; 256]; 32],
        scratch: [[0; 256]; 32],
        page: [0; PAGE],
        roots: Vec::new(),
        leaves: BinaryHeap::new(),
        spans: Vec::new(),
        heap: Candidates::NEW,
    };
}

/// Each group of sixteen consecutive words is transposed for the S31 QACC lanes.
pub type Tiles = [[[[i8; 16]; 8]; 16]; 32];
fn transpose(bytes: &mut [u8], reverse: bool) {
    for tile in bytes.as_chunks_mut::<128>().0 {
        transpose_tile(tile, reverse);
    }
}

#[inline(always)]
fn transpose_tile(tile: &mut [u8; 128], reverse: bool) {
    let original = *tile;
    let mut j = 0;
    while j < 16 {
        let mut d = 0;
        while d < 8 {
            let row = j * 8 + d;
            let col = d * 16 + j;
            if reverse {
                tile[row] = original[col];
            } else {
                tile[col] = original[row];
            }
            d += 1;
        }
        j += 1;
    }
}

/// Timing hooks use the platform's own clock. Book includes loading or transposing it.
#[derive(Clone, Copy)]
pub enum Phase {
    Route,
    Book,
    Scan,
    Rerank,
}

/// Backends may specialize arithmetic and distribute whole pages. A worker
/// owns its inputs until completion; reset must discard any abandoned query.
pub trait Kernel {
    /// Slower targets may poll more often. The driver caps this at 64 KiB.
    const SCAN_CHECK_PAGES: usize = 64 * 1024 / PAGE;

    fn start_scan(&mut self, _limit: usize) {}
    fn scan(&mut self, top: &mut Candidates, batch: Batch, lut: &Lut, codes: &[bundle::Code]) {
        top.score(batch, lut, codes);
    }
    /// Borrowed pages may reuse the workspace left by the most recent `prepare`.
    /// The scratch borrow ends before the next book can replace its contents.
    fn scan_prepared(
        &mut self,
        top: &mut Candidates,
        batch: Batch,
        lut: &Lut,
        _scratch: &[[i32; 256]; 32],
        codes: &[bundle::Code],
    ) {
        self.scan(top, batch, lut, codes);
    }
    /// Only immutable, permanent mappings can be queued without a scoped join.
    fn scan_shared(
        &mut self,
        top: &mut Candidates,
        batch: Batch,
        lut: &Lut,
        codes: &'static [bundle::Code],
    ) {
        self.scan(top, batch, lut, codes);
    }
    fn scan_owned(
        &mut self,
        top: &mut Candidates,
        batch: Batch,
        lut: &Lut,
        page: PageLease,
        bytes: core::ops::Range<usize>,
    ) {
        self.scan(top, batch, lut, page[bytes].as_chunks::<32>().0);
    }
    /// Join any dispatched work, including when a scan exits early.
    fn finish_scan(&mut self, _top: &mut Candidates) {}
    fn begin(&mut self, _phase: Phase) {}
    fn dot(&self, a: &Vector, b: &Vector) -> i32 {
        bundle::dot(a, b)
    }
    fn prepare(&mut self, q: &Vector, b: &mut Tiles, l: &mut Lut, s: &mut [[i32; 256]; 32]) -> i32 {
        // This is the per-query scratch copy, never the persistent cache.
        transpose(b.as_mut_bytes(), true);
        bundle::prepare_lut(q, Books::ref_from_bytes(b.as_bytes()).unwrap(), l, s)
    }
    /// Custom kernels with long-running table preparation should checkpoint
    /// between subquantizers. The default treats `prepare` as one operation.
    fn prepare_cancellable(
        &mut self,
        q: &Vector,
        b: &mut Tiles,
        l: &mut Lut,
        s: &mut [[i32; 256]; 32],
        cancelled: impl Fn() -> bool,
    ) -> Option<i32> {
        if cancelled() {
            None
        } else {
            Some(self.prepare(q, b, l, s))
        }
    }
}
pub struct Scalar;
impl Kernel for Scalar {
    fn prepare_cancellable(
        &mut self,
        q: &Vector,
        b: &mut Tiles,
        l: &mut Lut,
        s: &mut [[i32; 256]; 32],
        cancelled: impl Fn() -> bool,
    ) -> Option<i32> {
        for row in &mut *b {
            if cancelled() {
                return None;
            }
            transpose(row.as_mut_bytes(), true);
        }
        bundle::prepare_lut_cancellable(
            q,
            Books::ref_from_bytes(b.as_bytes()).unwrap(),
            l,
            s,
            cancelled,
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Budget {
    pub roots: usize,
    pub lists: usize,
    pub shortlist: usize,
    pub scan_bytes: u64,
    pub block_bytes: u32,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub pq_bytes: u64,
    pub pq_regions: u32,
    pub pq_buffered_bytes: u64,
    pub lists: u32,
    pub books: u32,
    pub misses: u32,
    pub read_bytes: u64,
    pub block_bytes: u64,
    pub seeks: u32,
    last: Option<(usize, u64)>,
}
impl Stats {
    /// Serialized transfer estimate, not a measured card latency. MB/s is decimal.
    pub fn storage_us(&self, mbps: u32, seek_us: u32) -> Option<u64> {
        if mbps == 0 {
            return None;
        }
        Some(
            self.block_bytes.div_ceil(u64::from(mbps)) + u64::from(self.seeks) * u64::from(seek_us),
        )
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Rank {
    negative: i64,
    slot: u16,
    id: u32,
    projection: i32,
}
#[derive(Clone, Copy)]
struct Span {
    slot: u16,
    leaf: u16,
    first: u32,
    end: u32,
    bias: i64,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub bundle: u16,
    pub row: u32,
    pub score: i64,
}
pub struct Results {
    pub hits: Vec<Hit, 10>,
    pub stats: Stats,
}

/// Per-section cost of the rebuildable cache, separate from `Work`, I/O pages
/// and the caller's stack. All slots have equal stride, so size for the largest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct CacheRequirements {
    pub routing_bytes: usize,
    pub directory_bytes: usize,
    pub index_bytes: u64,
}
impl CacheRequirements {
    pub fn inspect(prefix: &[u8]) -> Result<Self, Error> {
        let dir = Directory::parse(prefix).map_err(|_| Error::Invalid)?;
        let directory_bytes = dir.header.directory_len();
        let index_bytes = dir.index_end();
        let (routing_bytes, _) = cache_plan(
            usize::MAX,
            dir.header.clusters(),
            directory_bytes,
            index_bytes,
        )
        .ok_or(Error::Budget)?;
        Ok(Self {
            routing_bytes,
            directory_bytes,
            index_bytes,
        })
    }
    pub fn minimum_stride(&self) -> usize {
        (self.routing_bytes + self.directory_bytes)
            .max(64)
            .next_multiple_of(16)
    }
    /// One slot uses 32-bit byte counts even on 64-bit hosts.
    pub fn maximum_stride(&self) -> usize {
        (self.index_bytes + self.routing_bytes as u64)
            .next_multiple_of(16)
            .min(u64::from(u32::MAX) & !15) as usize
    }
}

/// Each slot holds a length, coarse centroids (Q30 inverse norm + INT8
/// coordinates) and the longest prefix of its original file that fits. Fixed
/// strides allow removal and replacement without touching unrelated slots.
pub struct Index<'a> {
    memory: &'a mut [u8],
    stride: usize,
    slots: usize,
    // Slot membership masks derived at mount, not part of the serialized cache.
    same_book: [u32; MAX_SOURCES],
}
fn word(data: &[u8]) -> u32 {
    u32::from_le_bytes(data[..4].try_into().unwrap())
}
fn vector(data: &[u8]) -> &Vector {
    Vector::ref_from_bytes(&data[..256]).unwrap()
}
// A slot must retain every coarse root and the complete directory. The
// optional prefix never extends into passage references or article data.
fn cache_plan(
    stride: usize,
    clusters: usize,
    directory: usize,
    extent: u64,
) -> Option<(usize, usize)> {
    let overhead = 8 + clusters.div_ceil(FAN) * ROOT;
    if stride < overhead + directory {
        return None;
    }
    Some((overhead, extent.min((stride - overhead) as u64) as usize))
}
fn root_group(clusters: usize, id: usize) -> (usize, usize) {
    let first = id * FAN;
    (first, FAN.min(clusters - first))
}

fn coarse_root(centers: &[Vector]) -> Vector {
    let mut sum = [0i32; 256];
    let mut j = 0;
    while j < centers.len() {
        let center = &centers[j];
        let mut i = 0;
        while i < 256 {
            sum[i] += i32::from(center[i]);
            i += 1;
        }
        j += 1;
    }
    let mut peak = 1;
    let mut i = 0;
    while i < 256 {
        peak = peak.max(sum[i].abs());
        i += 1;
    }
    let mut root = [0i8; 256];
    i = 0;
    while i < 256 {
        root[i] = (sum[i] * 127 / peak) as i8;
        i += 1;
    }
    root
}

struct Mounted<'a> {
    roots: &'a [u8],
    prefix: &'a [u8],
    dir: Directory<'a>,
}
impl Mounted<'_> {
    async fn fetch(
        &self,
        io: &mut (impl Read + Seek),
        slot: usize,
        addr: u64,
        dst: &mut [u8],
        stats: &mut Stats,
        block: u64,
    ) -> Result<(), Error> {
        if self.account(slot, addr, dst.len(), stats, block)? {
            dst.copy_from_slice(&self.prefix[addr as usize..][..dst.len()]);
            Ok(())
        } else {
            read_at(io, addr, dst).await
        }
    }
    fn account(
        &self,
        slot: usize,
        addr: u64,
        len: usize,
        stats: &mut Stats,
        block: u64,
    ) -> Result<bool, Error> {
        let end = addr.checked_add(len as u64).ok_or(Error::Invalid)?;
        if end > self.dir.index_end() {
            return Err(Error::Invalid);
        }
        if end <= self.prefix.len() as u64 {
            return Ok(true);
        }
        let start = addr / block * block;
        let stop = end.div_ceil(block) * block;
        stats.misses += 1;
        stats.read_bytes += len as u64;
        // One retained block at a contiguous or overlapping sector boundary.
        let mut transfer = stop - start;
        if let Some((last_slot, prev)) = stats.last
            && last_slot == slot
            && prev >= start
            && prev <= stop
            && start + block >= prev
        {
            transfer = stop - prev;
        } else {
            stats.seeks += 1;
        }
        stats.block_bytes += transfer;
        stats.last = Some((slot, stop));
        Ok(false)
    }
}
pub async fn read_at(io: &mut (impl Read + Seek), at: u64, out: &mut [u8]) -> Result<(), Error> {
    if io.seek(SeekFrom::Start(at)).await.map_err(|_| Error::Io)? != at {
        return Err(Error::Io);
    }
    io.read_exact(out).await.map_err(|_| Error::Io)
}

impl<'a> Index<'a> {
    /// Bytes (0..=15) to skip before `new` to align the first slot's cached
    /// prefix to 16 bytes. Optional; replacing a bundle can change its layout.
    pub fn prefix_padding(memory: &[u8], clusters: usize) -> usize {
        // Only the low four bits affect alignment, even for untrusted counts.
        let overhead = 8 + (clusters.div_ceil(FAN) % 16) * ROOT;
        memory.as_ptr().wrapping_add(overhead).align_offset(16)
    }

    pub fn new(memory: &'a mut [u8], slots: usize) -> Result<Self, Error> {
        if !(1..=MAX_SOURCES).contains(&slots) {
            return Err(Error::Invalid);
        }
        let stride = (memory.len() / slots).min(u32::MAX as usize) & !15;
        if stride < 64 {
            return Err(Error::Budget);
        }
        let mut index = Self {
            memory,
            stride,
            slots,
            same_book: [0; MAX_SOURCES],
        };
        for i in 0..slots {
            index.remove(i)?;
        }
        Ok(index)
    }
    fn slot(&self, i: usize) -> Result<&[u8], Error> {
        if i >= self.slots {
            return Err(Error::Invalid);
        }
        let start = i * self.stride;
        let s = &self.memory[start..start + self.stride];
        Ok(&s[..word(s) as usize])
    }
    fn mounted(&self, i: usize) -> Result<Option<Mounted<'_>>, Error> {
        let s = self.slot(i)?;
        if s.is_empty() {
            return Ok(None);
        }
        let (roots, prefix) = s[8..].split_at(word(&s[4..]) as usize);
        Ok(Some(Mounted {
            roots,
            prefix,
            dir: Directory::parse(prefix).map_err(|_| Error::Invalid)?,
        }))
    }
    pub fn remove(&mut self, i: usize) -> Result<(), Error> {
        if i >= self.slots {
            return Err(Error::Invalid);
        }
        self.memory[i * self.stride..][..4].fill(0);
        for mask in &mut self.same_book {
            *mask &= !(1u32 << i);
        }
        self.same_book[i] = 0;
        Ok(())
    }
    /// Publish the slot only after reading every required byte. A failed I/O
    /// during replacement leaves that slot empty; other slots remain usable.
    pub async fn mount(
        &mut self,
        i: usize,
        io: &mut (impl Read + Seek),
        work: &mut Work,
    ) -> Result<(), Error> {
        if i >= self.slots {
            return Err(Error::Invalid);
        }
        read_at(io, 0, &mut work.page[..32]).await?;
        let h = Header::parse(&work.page[..32]).map_err(|_| Error::Invalid)?;
        for j in 0..self.slots {
            if i != j
                && let Some(existing) = self.mounted(j)?
                && existing.dir.header.model_tag() != h.model_tag()
            {
                return Err(Error::Incompatible);
            }
        }
        let dir_len = h.directory_len();
        read_at(io, 32, &mut work.page[32..dir_len]).await?;
        let d = Directory::parse(&work.page[..dir_len]).map_err(|_| Error::Invalid)?;
        let extent = d.index_end();
        if io.seek(SeekFrom::End(0)).await.map_err(|_| Error::Io)? < extent {
            return Err(Error::Invalid);
        }
        let (overhead, cached) =
            cache_plan(self.stride, h.clusters(), dir_len, extent).ok_or(Error::Budget)?;
        self.remove(i)?;
        let data = &mut self.memory[i * self.stride..][..overhead + cached];
        let (meta, prefix) = data.split_at_mut(overhead);
        meta.fill(0);
        meta[4..8].copy_from_slice(&((overhead - 8) as u32).to_le_bytes());
        prefix[..dir_len].copy_from_slice(&work.page[..dir_len]);
        read_at(io, dir_len as u64, &mut prefix[dir_len..]).await?;
        let book_start = dir_len + h.clusters() * 256;
        if cached >= book_start + size_of::<Books>() {
            transpose(
                &mut prefix[book_start..book_start + size_of::<Books>()],
                false,
            );
        }
        for (r, dest) in meta[8..].as_chunks_mut::<ROOT>().0.iter_mut().enumerate() {
            let (first, count) = root_group(h.clusters(), r);
            let start = dir_len + first * 256;
            let stop = start + count * 256;
            let block = if stop <= cached {
                &prefix[start..stop]
            } else {
                read_at(io, start as u64, &mut work.page[..count * 256]).await?;
                &work.page[..count * 256]
            };
            let root = coarse_root(<[Vector]>::ref_from_bytes(block).unwrap());
            dest[..4].copy_from_slice(&inverse_norm(&root).to_le_bytes());
            dest[4..].copy_from_slice(root.as_bytes());
        }
        meta[..4].copy_from_slice(&((overhead + cached) as u32).to_le_bytes());
        // Only share after byte-for-byte comparison. A common model tag alone
        // does not imply equal codewords. Nonresident books stay independent.
        let mut members = 1u32 << i;
        if cached >= book_start + size_of::<Books>() {
            let book =
                &self.slot(i)?[overhead + book_start..overhead + book_start + size_of::<Books>()];
            for j in 0..self.slots {
                let group = self.same_book[j];
                if group.trailing_zeros() as usize != j {
                    continue;
                }
                if let Some(m) = self.mounted(j)?
                    && m.prefix.get(m.dir.books_offset()..m.dir.codes_offset()) == Some(book)
                {
                    members |= group;
                    break;
                }
            }
        }
        for (j, mask) in self.same_book.iter_mut().enumerate() {
            if members & (1u32 << j) != 0 {
                *mask = members;
            }
        }
        Ok(())
    }
    /// Canonical compact cache stream. Consumers can compare against a rebuild
    /// without trusting serialized offsets or allocating a second index.
    pub fn encode(&self, mut emit: impl FnMut(&[u8])) {
        emit(b"OMNIIDX\x01");
        emit(&(self.slots as u32).to_le_bytes());
        emit(&(self.stride as u32).to_le_bytes());
        for i in 0..self.slots {
            let slot = self.slot(i).unwrap();
            if slot.is_empty() {
                emit(&[0; 4])
            } else {
                emit(slot)
            }
        }
    }
    pub fn digest(&self) -> u64 {
        let mut h = 0xcbf29ce484222325u64;
        self.encode(|bytes| {
            for &x in bytes {
                h = (h ^ u64::from(x)).wrapping_mul(0x100000001b3)
            }
        });
        h
    }
}

/// In-memory read-only backend for the PSRAM emulator and host tests.
pub struct Cursor<'a> {
    data: &'a [u8],
    shared: Option<&'static [u8]>,
    pos: usize,
}
impl<'a> Cursor<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            shared: None,
            pos: 0,
        }
    }
    pub fn shared(data: &'static [u8]) -> Cursor<'static> {
        Cursor {
            data,
            shared: Some(data),
            pos: 0,
        }
    }
}
impl ErrorType for Cursor<'_> {
    type Error = ErrorKind;
}
impl Read for Cursor<'_> {
    async fn read(&mut self, out: &mut [u8]) -> Result<usize, ErrorKind> {
        let n = out.len().min(self.data.len() - self.pos);
        out[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}
impl Seek for Cursor<'_> {
    async fn seek(&mut self, from: SeekFrom) -> Result<u64, ErrorKind> {
        let pos = match from {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(d) => (self.pos as u64).checked_add_signed(d),
            SeekFrom::End(d) => (self.data.len() as u64).checked_add_signed(d),
        }
        .filter(|&n| n <= self.data.len() as u64)
        .ok_or(ErrorKind::InvalidInput)?;
        self.pos = pos as usize;
        Ok(pos)
    }
}
