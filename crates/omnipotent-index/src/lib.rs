//! A rebuildable catalog over immutable v2 search prefixes. Eight adjacent IVF
//! lists form a routing page. Only the directory and coarse layer must be resident.
#![no_std]
#![forbid(unsafe_code)]
use embedded_io_async::{ErrorKind, ErrorType, Read, Seek, SeekFrom};
use heapless::{
    Vec,
    binary_heap::{BinaryHeap, Max},
};
use omnipotent_format::bundle::{self, Books, Directory, Header, Lut, Vector, inverse_norm};
use zerocopy::{FromBytes, IntoBytes};

const FAN: usize = 8;
const MAX_SOURCES: usize = 32;
const MAX_ROOTS: usize = MAX_SOURCES * 256 / FAN;
mod search;
const MAX_LISTS: usize = 1024;
const ROOT: usize = 260;
const TOP: usize = 100;
const PAGE: usize = 8192;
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
    heap: BinaryHeap<Rank, Max, TOP>,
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
        heap: BinaryHeap::new(),
    };
}

/// Each group of sixteen consecutive words is transposed for the S31 QACC lanes.
pub type Tiles = [[[[i8; 16]; 8]; 16]; 32];
fn transpose(bytes: &mut [u8], reverse: bool) {
    for tile in bytes.as_chunks_mut::<128>().0 {
        let original = *tile;
        for j in 0..16 {
            for d in 0..8 {
                let (row, col) = (j * 8 + d, d * 16 + j);
                if reverse {
                    tile[row] = original[col];
                } else {
                    tile[col] = original[row];
                }
            }
        }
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

/// Backends may specialize these two kernels without changing selection or ranking.
pub trait Kernel {
    fn begin(&mut self, _phase: Phase) {}
    fn dot(&self, a: &Vector, b: &Vector) -> i32 {
        bundle::dot(a, b)
    }
    fn prepare(&mut self, q: &Vector, b: &mut Tiles, l: &mut Lut, s: &mut [[i32; 256]; 32]) -> i32 {
        // This is the per-query scratch copy, never the persistent cache.
        transpose(b.as_mut_bytes(), true);
        bundle::prepare_lut(q, Books::ref_from_bytes(b.as_bytes()).unwrap(), l, s)
    }
}
pub struct Scalar;
impl Kernel for Scalar {}

#[derive(Clone, Copy, Debug)]
pub struct Budget {
    pub roots: usize,
    pub lists: usize,
    pub scan_bytes: u64,
    pub block_bytes: u32,
}
#[derive(Clone, Copy, Debug, Default)]
pub struct Stats {
    pub pq_bytes: u64,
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

/// Each slot holds a length, coarse centroids (Q30 inverse norm + INT8
/// coordinates) and the longest prefix of its original file that fits. Fixed
/// strides allow removal and replacement without touching unrelated slots.
pub struct Index<'a> {
    memory: &'a mut [u8],
    stride: usize,
    slots: usize,
}
fn word(data: &[u8]) -> u32 {
    u32::from_le_bytes(data[..4].try_into().unwrap())
}
fn vector(data: &[u8]) -> &Vector {
    Vector::ref_from_bytes(&data[..256]).unwrap()
}
fn coarse_size(h: &Header) -> usize {
    h.clusters().div_ceil(FAN) * ROOT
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
        let end = addr + dst.len() as u64;
        if end > self.dir.index_end() {
            return Err(Error::Invalid);
        }
        if end <= self.prefix.len() as u64 {
            dst.copy_from_slice(&self.prefix[addr as usize..end as usize]);
            return Ok(());
        }
        let start = addr / block * block;
        let stop = end.div_ceil(block) * block;
        stats.misses += 1;
        stats.read_bytes += dst.len() as u64;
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
        read_at(io, addr, dst).await
    }
}
async fn read_at(io: &mut (impl Read + Seek), at: u64, out: &mut [u8]) -> Result<(), Error> {
    if io.seek(SeekFrom::Start(at)).await.map_err(|_| Error::Io)? != at {
        return Err(Error::Io);
    }
    io.read_exact(out).await.map_err(|_| Error::Io)
}

impl<'a> Index<'a> {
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
        let overhead = 8 + coarse_size(&h);
        if self.stride < overhead + dir_len {
            return Err(Error::Budget);
        }
        let cached = extent.min((self.stride - overhead) as u64) as usize;
        let data = &mut self.memory[i * self.stride..][..overhead + cached];
        let (meta, prefix) = data.split_at_mut(overhead);
        meta.fill(0);
        meta[4..8].copy_from_slice(&(coarse_size(&h) as u32).to_le_bytes());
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
            let count = (h.clusters() - r * FAN).min(FAN);
            let start = dir_len + r * FAN * 256;
            let stop = start + count * 256;
            let block = if stop <= cached {
                &prefix[start..stop]
            } else {
                read_at(io, start as u64, &mut work.page[..count * 256]).await?;
                &work.page[..count * 256]
            };
            let mut sum = [0i32; 256];
            for center in block.as_chunks::<256>().0 {
                for (s, &v) in sum.iter_mut().zip(vector(center)) {
                    *s += i32::from(v);
                }
            }
            let peak = sum.iter().map(|x| x.abs()).max().unwrap().max(1);
            let root = sum.map(|x| (x * 127 / peak) as i8);
            dest[..4].copy_from_slice(&inverse_norm(&root).to_le_bytes());
            dest[4..].copy_from_slice(root.as_bytes());
        }
        meta[..4].copy_from_slice(&((overhead + cached) as u32).to_le_bytes());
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
    pos: usize,
}
impl<'a> Cursor<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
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
