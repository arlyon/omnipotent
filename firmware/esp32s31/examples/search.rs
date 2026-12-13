//! S31 v2 benchmark. Use search.csv, wikipedia.bin at 0x100000 and the
//! s31_fixture output at 0xf0000. Only the searchable prefix is staged in PSRAM.
#![no_std]
#![no_main]
extern crate alloc;
use alloc::collections::BinaryHeap;
use core::{arch::asm, hint::black_box};
use embassy_futures::block_on;
use embassy_sync::{blocking_mutex::raw::CriticalSectionRawMutex, channel::Channel};
use embedded_io_async::{BufRead, ErrorKind, ErrorType, Read, Seek, SeekFrom};
use esp_backtrace as _;
use esp_hal::{
    clock::CpuClock,
    psram::{Psram, PsramConfig},
    system::{CpuControl, Stack},
    time::Instant,
};
use esp_println::println;
use omnipotent_format::bundle::{Books, Code, Directory, Hit, Lut, Vector, prepare_lut};
use static_cell::ConstStaticCell;
use zerocopy::{FromBytes, IntoBytes, little_endian::U32};

#[path = "search/lut.rs"]
mod lut;

esp_bootloader_esp_idf::esp_app_desc!();
const BASE: usize = 0x100000;
const QUERIES: usize = 0xf0000;
const CHUNK: usize = 8192;
const LIMIT: usize = 100;
const CASES: usize = 32;
const CASE_BYTES: usize = 256 + 2 * 10 * 12;
#[repr(align(16))]
struct Aligned<T>(T);
type Page = &'static mut Aligned<[u8; CHUNK]>;
type Queue<T> = Channel<CriticalSectionRawMutex, T, 2>;
enum Request {
    Read(usize, usize, Page),
    Score(&'static mut Job),
}
static READ: Queue<Request> = Queue::new();
static SCORED: Queue<&'static mut Job> = Queue::new();
static DONE: Queue<Page> = Queue::new();

unsafe extern "C" {
    fn esp_rom_spiflash_read(addr: u32, dst: *mut u32, len: u32) -> i32;
}
fn flash(addr: usize, out: &mut [u8]) {
    // This ROM API wraps at 16 MiB. Do not use it for the article arena.
    assert!(
        addr >= QUERIES
            && addr + out.len() <= 0x1000000
            && (addr | out.len() | out.as_ptr() as usize) & 3 == 0
    );
    for (i, b) in out.chunks_mut(4096).enumerate() {
        // SAFETY: word-aligned SRAM, bounded above, before the second core starts.
        assert_eq!(
            unsafe {
                esp_rom_spiflash_read(
                    (addr + i * 4096) as u32,
                    b.as_mut_ptr().cast(),
                    b.len() as u32,
                )
            },
            0
        );
    }
}
fn now() -> u64 {
    Instant::now().duration_since_epoch().as_micros()
}
fn u32_at(b: &[u8], offset: usize) -> u32 {
    u32::from_le_bytes(b[offset..offset + 4].try_into().unwrap())
}

#[esp_hal::main]
fn main() -> ! {
    let p = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    esp_alloc::heap_allocator!(size:16*1024);
    println!("S31 v2: staging flash index");
    let ram = Psram::new(p.PSRAM, PsramConfig::default());
    let (ptr, capacity) = ram.raw_parts();
    static CASE_DATA: ConstStaticCell<Aligned<[u8; 8 + CASES * CASE_BYTES]>> =
        ConstStaticCell::new(Aligned([0; 8 + CASES * CASE_BYTES]));
    let cases = &mut CASE_DATA.take().0;
    flash(QUERIES, cases);
    let len = u32_at(cases, 0) as usize;
    println!("PSRAM={} index={}", capacity, len);
    assert!(!ptr.is_null() && len <= capacity && len <= 0x1000000 - BASE && len > 0);
    let start = now();
    let mut tmp = Aligned([0u8; CHUNK]);
    for offset in (0..len).step_by(CHUNK) {
        let n = CHUNK.min(len - offset);
        flash(BASE + offset, &mut tmp.0[..n]);
        // SAFETY: no PSRAM allocator, exclusive mapped region, checked length.
        unsafe { core::ptr::copy_nonoverlapping(tmp.0.as_ptr(), ptr.add(offset), n) };
    }
    let loaded = now();
    // SAFETY: initialized above, mapping retained by main for the entire run.
    let data = unsafe { core::slice::from_raw_parts(ptr, len) };
    let hash = data.iter().fold(0x811c9dc5u32, |h, &b| {
        (h ^ u32::from(b)).wrapping_mul(16777619)
    });
    assert_eq!(hash, u32_at(cases, 4));
    println!("staging_us={} index hash PASS", loaded - start);
    let mut storage = Storage { data, pos: 0 };
    block_on(async {
        assert_eq!(
            storage.seek(SeekFrom::End(-1)).await.unwrap(),
            len as u64 - 1
        );
        assert!(storage.read_exact(&mut [0; 2]).await.is_err());
        assert!(storage.seek(SeekFrom::Current(1)).await.is_err());
        storage.rewind().await.unwrap();
    });
    static STACK: ConstStaticCell<Stack<98304>> = ConstStaticCell::new(Stack::new());
    let mut control = CpuControl::new(p.CPU_CTRL);
    let _guard = control
        .start_app_core(STACK.take(), move || run(data, &cases[8..]))
        .expect("core 1");
    block_on(serve(&mut storage))
}

/// A read-only, bounded cursor. Borrowing and copying both use the same backing bytes.
struct Storage<'a> {
    data: &'a [u8],
    pos: usize,
}
impl ErrorType for Storage<'_> {
    type Error = ErrorKind;
}
impl Read for Storage<'_> {
    async fn read(&mut self, out: &mut [u8]) -> Result<usize, ErrorKind> {
        let n = out.len().min(self.data.len() - self.pos);
        out[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}
impl BufRead for Storage<'_> {
    async fn fill_buf(&mut self) -> Result<&[u8], ErrorKind> {
        Ok(&self.data[self.pos..])
    }
    fn consume(&mut self, n: usize) {
        assert!(n <= self.data.len() - self.pos);
        self.pos += n;
    }
}
impl Seek for Storage<'_> {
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

// Core 0 owns the only mutable I/O cursor for the double-buffered path.
async fn serve(io: &mut (impl BufRead + Seek)) -> ! {
    let mut next = Some(0);
    loop {
        let (addr, len, page) = match READ.receive().await {
            Request::Read(addr, len, page) => (addr, len, page),
            Request::Score(job) => {
                job.top.clear();
                for span in &job.spans[..job.count] {
                    span.score(io, &job.lut, job.step, &mut job.top).await;
                }
                next = None;
                SCORED.send(job).await;
                continue;
            }
        };
        if Some(addr) != next {
            io.seek(SeekFrom::Start(addr as u64)).await.unwrap();
        }
        io.read_exact(&mut page.0[..len]).await.unwrap();
        next = Some(addr + len);
        DONE.send(page).await;
    }
}
struct Reader {
    pages: [Option<Page>; 2],
}
impl Reader {
    fn stream(&mut self, mut addr: usize, mut len: usize, mut consume: impl FnMut(&[u8])) {
        let mut pending = len;
        let mut slot = 0;
        while pending > 0 {
            for page in &mut self.pages {
                if len > 0
                    && let Some(buf) = page.take()
                {
                    let n = len.min(CHUNK);
                    assert!(READ.try_send(Request::Read(addr, n, buf)).is_ok());
                    addr += n;
                    len -= n;
                }
            }
            let buf = block_on(DONE.receive());
            let n = pending.min(CHUNK);
            consume(&buf.0[..n]);
            pending -= n;
            self.pages[slot] = Some(buf);
            slot ^= 1;
        }
    }
}

use lut::simd;

#[inline(always)]
fn score(lut: &Lut, code: &Code) -> i32 {
    // Eight tables fit within RISC-V load displacements without spilling registers.
    let mut sum = 0;
    for (t, x) in lut.as_chunks::<8>().0.iter().zip(code.as_chunks::<8>().0) {
        sum += i32::from(t[0][x[0] as usize])
            + i32::from(t[1][x[1] as usize])
            + i32::from(t[2][x[2] as usize])
            + i32::from(t[3][x[3] as usize])
            + i32::from(t[4][x[4] as usize])
            + i32::from(t[5][x[5] as usize])
            + i32::from(t[6][x[6] as usize])
            + i32::from(t[7][x[7] as usize]);
    }
    sum
}
fn scan(lut: &Lut, bytes: &[u8], bias: i64, step: i64, first: usize, top: &mut BinaryHeap<Hit>) {
    let codes = <[Code]>::ref_from_bytes(bytes).unwrap();
    // Rows arrive in ascending order, so a tie never evicts the previous row.
    // Adjust the cutoff only when the heap changes, not once per 32-byte code.
    // Divide out the bundle's binary scale first. Arithmetic right shift is
    // floor division, even for negative biases. The remaining divisor is <=1033,
    // so clipping at i32 limits still puts the threshold outside [-4096,4096].
    let shift = step.trailing_zeros();
    let divisor = (step >> shift) as i32;
    let cutoff = |heap: &BinaryHeap<Hit>| {
        if heap.len() < LIMIT {
            i32::MIN
        } else {
            let delta = (heap.peek().unwrap().score - bias) >> shift;
            (delta.clamp(i32::MIN as i64, i32::MAX as i64) as i32).div_euclid(divisor)
        }
    };
    let mut worst = cutoff(top);
    for (i, code) in codes.iter().enumerate() {
        let raw = score(lut, code);
        if raw > worst {
            let h = Hit {
                row: (first + i) as u32,
                score: bias + i64::from(raw) * step,
            };
            if top.len() < LIMIT {
                top.push(h)
            } else {
                *top.peek_mut().unwrap() = h;
            }
            worst = cutoff(top);
        }
    }
}

#[derive(Clone, Copy, Default)]
struct Span {
    addr: usize,
    row: usize,
    len: usize,
    bias: i64,
}
impl Span {
    async fn score(
        &self,
        io: &mut (impl BufRead + Seek),
        lut: &Lut,
        step: i64,
        top: &mut BinaryHeap<Hit>,
    ) {
        if self.len == 0 {
            return;
        }
        io.seek(SeekFrom::Start(self.addr as u64)).await.unwrap();
        let mut done = 0;
        while done < self.len {
            let b = io.fill_buf().await.unwrap();
            let n = (self.len - done).min(b.len()) / 32 * 32;
            assert!(n > 0, "PSRAM view must contain a complete PQ code");
            scan(lut, &b[..n], self.bias, step, self.row + done / 32, top);
            io.consume(n);
            done += n;
        }
    }
}
// Ownership crosses cores once per query, never per score. Each heap sees
// increasing row IDs, including when a cluster is split between cores.
struct Job {
    lut: Lut,
    step: i64,
    spans: [Span; 64],
    count: usize,
    top: BinaryHeap<Hit>,
}

fn run(data: &[u8], cases: &[u8]) {
    // esp-idf CSR_PIE_STATE_REG = Initial on core 1 only.
    unsafe { asm!("csrwi 0x7f2, 1", options(nostack)) };
    static A: ConstStaticCell<Aligned<[u8; CHUNK]>> = ConstStaticCell::new(Aligned([0; CHUNK]));
    static B: ConstStaticCell<Aligned<[u8; CHUNK]>> = ConstStaticCell::new(Aligned([0; CHUNK]));
    let mut reader = Reader {
        pages: [Some(A.take()), Some(B.take())],
    };
    let mut direct = Storage { data, pos: 0 };
    let mut prefix = [0; 2112];
    block_on(direct.read_exact(&mut prefix)).unwrap();
    let d = Directory::parse(&prefix).unwrap();
    assert_eq!(d.index_end(), data.len() as u64);
    let c = d.header.clusters();
    assert!(c <= 64 && d.rows <= 25000);
    static BOOKS: ConstStaticCell<Books> = ConstStaticCell::new([[[0; 8]; 256]; 32]);
    static NORMS: ConstStaticCell<[U32; 25000]> = ConstStaticCell::new([U32::new(0); 25000]);
    let books = BOOKS.take();
    let norms = &mut NORMS.take()[..d.rows];
    let mut centers = Aligned([[0i8; 256]; 64]);
    let start = now();
    block_on(async {
        direct
            .seek(SeekFrom::Start(d.header.directory_len() as u64))
            .await
            .unwrap();
        direct
            .read_exact(centers.0[..c].as_mut_bytes())
            .await
            .unwrap();
        direct.read_exact(books.as_mut_bytes()).await.unwrap();
        direct
            .seek(SeekFrom::Start(d.norms_offset()))
            .await
            .unwrap();
        direct.read_exact(norms.as_mut_bytes()).await.unwrap();
    });
    println!("rows={} clusters={} cache_us={}", d.rows, c, now() - start);
    let t = now();
    reader.stream(d.codes_offset(), d.rows * 32, |b| {
        black_box(b);
    });
    println!("async read bytes={} us={}", d.rows * 32, now() - t);
    static TILES: ConstStaticCell<Aligned<omnipotent_index::Tiles>> =
        ConstStaticCell::new(Aligned([[[[0; 16]; 8]; 16]; 32]));
    let tiles = TILES.take();
    let t = now();
    for (book, blocks) in books.iter().zip(&mut tiles.0) {
        for (words, tile) in book.as_chunks::<16>().0.iter().zip(blocks) {
            for (j, word) in words.iter().enumerate() {
                for (col, &x) in tile.iter_mut().zip(word) {
                    col[j] = x;
                }
            }
        }
    }
    println!("transpose_us={}", now() - t);
    static WORK: ConstStaticCell<Job> = ConstStaticCell::new(Job {
        lut: [[0; 256]; 32],
        step: 0,
        spans: [Span {
            addr: 0,
            row: 0,
            len: 0,
            bias: 0,
        }; 64],
        count: 0,
        top: BinaryHeap::new(),
    });
    let job = WORK.take();
    job.top.reserve(LIMIT);
    let mut available = Some(job);
    let mut lut = [[0i8; 256]; 32];
    let mut scratch = Aligned([[0i32; 256]; 32]);
    // Exercise the unit-step path and extreme signed broadcasts outside timings.
    for query in [[0; 256], [i8::MIN; 256], [i8::MAX; 256]] {
        let scale = lut::prepare(&query, &tiles.0, &mut lut, &mut scratch.0);
        let work = available.as_deref_mut().unwrap();
        assert_eq!(
            scale,
            prepare_lut(&query, books, &mut work.lut, &mut scratch.0)
        );
        assert!(lut == work.lut, "PIE boundary mismatch");
    }
    let mut sums = [[0u64; 5]; 6];
    let mut scalar_us = 0;
    let mut simd_us = 0;
    for (case, fixture) in cases.as_chunks::<CASE_BYTES>().0.iter().enumerate() {
        let q = Aligned(Vector::read_from_bytes(&fixture[..256]).unwrap());
        let mut rank = [Hit { score: 0, row: 0 }; 64];
        let mut bias = [0; 64];
        let start = now();
        for i in 0..c {
            let t = simd(&q.0, &centers.0[i]);
            bias[i] = d.header.bias(t);
            rank[i] = Hit {
                score: i64::from(t) * i64::from(d.center_norms[i].get()),
                row: i as u32,
            };
        }
        rank[..c].sort_unstable();
        let routed = now();
        let scale = lut::prepare(&q.0, &tiles.0, &mut lut, &mut scratch.0);
        let step = d.header.step(scale);
        let prepared = now();
        let prep = prepared - start;
        simd_us += prepared - routed;
        // Independent oracle outside the timing interval, reusing the worker LUT.
        let work = available.as_deref_mut().unwrap();
        let reference = prepare_lut(&q.0, books, &mut work.lut, &mut scratch.0);
        scalar_us += now() - prepared;
        assert_eq!(reference, scale);
        assert!(lut == work.lut, "PIE lookup mismatch");
        if case == 0 {
            reader.stream(d.codes_offset(), CHUNK, |b| {
                let mut top = BinaryHeap::with_capacity(LIMIT);
                let t = now();
                for i in 0..64 {
                    scan(
                        black_box(&lut),
                        black_box(b),
                        0,
                        step,
                        i * CHUNK / 32,
                        &mut top,
                    );
                }
                black_box(top.peek());
                println!("SRAM PQ+top100 bytes={} us={}", CHUNK * 64, now() - t);
            });
        }
        let mut shortlist = [[0u32; LIMIT]; 2];
        for (mode, totals) in sums.iter_mut().enumerate() {
            let probes = if mode % 2 == 0 { c } else { 2 };
            let dual = mode >= 4;
            let mut bytes = 0;
            let mut top = BinaryHeap::with_capacity(LIMIT);
            let t = now();
            let mut spans = [Span::default(); 64];
            let mut count = 0;
            for (i, &base) in bias[..c].iter().enumerate() {
                if probes < c && !rank[..probes].iter().any(|h| h.row as usize == i) {
                    continue;
                }
                let row = d.clusters[i].get() as usize;
                let len = (d.clusters[i + 1].get() as usize - row) * 32;
                bytes += len;
                spans[count] = Span {
                    row,
                    len,
                    addr: d.codes_offset() + row * 32,
                    bias: base,
                };
                count += 1;
            }
            if dual {
                let work = available.take().unwrap();
                work.lut = lut;
                work.step = step;
                work.count = 0;
                let mut remaining = bytes / 64 * 32;
                for s in &mut spans[..count] {
                    if remaining == 0 {
                        break;
                    }
                    let len = s.len.min(remaining);
                    work.spans[work.count] = Span { len, ..*s };
                    work.count += 1;
                    s.len -= len;
                    s.addr += len;
                    s.row += len / 32;
                    remaining -= len;
                }
                assert!(READ.try_send(Request::Score(work)).is_ok());
            }
            for s in &spans[..count] {
                if mode >= 2 {
                    block_on(s.score(&mut direct, &lut, step, &mut top));
                } else {
                    let mut row = s.row;
                    reader.stream(s.addr, s.len, |b| {
                        scan(&lut, b, s.bias, step, row, &mut top);
                        row += b.len() / 32;
                    });
                }
            }
            if dual {
                let work = block_on(SCORED.receive());
                for &hit in &work.top {
                    if top.len() < LIMIT {
                        top.push(hit)
                    } else if hit < *top.peek().unwrap() {
                        *top.peek_mut().unwrap() = hit;
                    }
                }
                available = Some(work);
            }
            let scanned = now();
            let mut hits = top.into_vec();
            hits.sort_unstable_by_key(|h| h.row);
            let sorted = now();
            assert_eq!(hits.len(), LIMIT, "fixture must fill the shortlist");
            let expected = &mut shortlist[mode % 2];
            for (row, hit) in expected.iter_mut().zip(&hits) {
                if mode < 2 {
                    *row = hit.row;
                } else {
                    assert_eq!(*row, hit.row, "shortlist mismatch");
                }
            }
            let checked = now();
            // Stage only shortlisted vectors in aligned SRAM, in ascending offset order.
            let mut v = Aligned([0i8; 256]);
            block_on(async {
                for h in &mut hits {
                    direct
                        .seek(SeekFrom::Start(d.vectors_offset() + u64::from(h.row) * 256))
                        .await
                        .unwrap();
                    direct.read_exact(v.0.as_mut_bytes()).await.unwrap();
                    h.score = i64::from(simd(&q.0, &v.0)) * i64::from(norms[h.row as usize].get());
                }
            });
            hits.sort_unstable();
            let end = now() - (checked - sorted);
            for (i, h) in hits[..10].iter().enumerate() {
                let o = 256 + (mode % 2 * 10 + i) * 12;
                assert_eq!(h.row, u32_at(fixture, o));
                assert_eq!(
                    h.score,
                    i64::from_le_bytes(fixture[o + 4..o + 12].try_into().unwrap())
                );
            }
            for (sum, x) in totals.iter_mut().zip([
                bytes as u64,
                prep,
                scanned - t,
                end - scanned,
                prep + end - t,
            ]) {
                *sum += x;
            }
        }
    }
    println!(
        "LUT scalar_us={} simd_us={} queries={}",
        scalar_us, simd_us, CASES
    );
    for (i, sum) in sums.iter().enumerate() {
        println!(
            "mode={} probes={} total_bytes={} prep_us={} scan_us={} rerank_us={} total_us={} ({} queries)",
            ["buffered", "borrowed", "dual"][i / 2],
            if i % 2 == 0 { c } else { 2 },
            sum[0],
            sum[1],
            sum[2],
            sum[3],
            sum[4],
            CASES
        );
    }
    println!("S31 search PASS");
}
