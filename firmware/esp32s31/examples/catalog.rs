//! search.csv: either an OMNITEN control fixture or a complete OMNIBIN
//! bundle at 0x100000 with the lab's flash query manifest at 0xf0000.
#![no_std]
#![no_main]
use core::arch::asm;
use embassy_futures::block_on;
use esp_backtrace as _;
use esp_hal::{
    clock::CpuClock,
    psram::{Psram, PsramConfig},
    system::{CpuControl, Stack},
    time::Instant,
};
use esp_println::println;
use omnipotent_format::bundle::{Code, Lut, Vector};
use omnipotent_index::PageLease;
use omnipotent_index::{Batch, Candidates};
use omnipotent_index::{Budget, Cursor, Index, Kernel, Phase, Tiles, WORK_BYTES, Work};
use static_cell::ConstStaticCell;
use zerocopy::{FromBytes, IntoBytes};
#[cfg(feature = "article-bench")]
#[path = "search/article.rs"]
mod article;
#[path = "search/flash.rs"]
mod flash;
#[path = "search/gather.rs"]
mod gather;
#[cfg(feature = "http-bench")]
#[path = "../src/http.rs"]
mod http;
#[path = "search/lut.rs"]
mod lut;
#[path = "search/sweep.rs"]
mod sweep;
#[path = "search/worker.rs"]
mod worker;
esp_bootloader_esp_idf::esp_app_desc!();
const BASE: usize = 0x100000;
const SLOTS: usize = 10;
const CASES: usize = 32;
const CASE_SIZE: usize = 256 + 10 * 16;
const HEADER: usize = 84;
const DATA: usize = HEADER + CASES * CASE_SIZE;
#[repr(align(16))]
struct Aligned<T>(T);
struct Pie {
    #[cfg(feature = "cancel-bench")]
    injection: Option<(usize, u64, omnipotent_core::jobs::Request<'static>)>,
    phase: Phase,
    start: u64,
    times: [u64; 4],
    dual: bool,
    gather: bool,
    delegated: usize,
    local: usize,
    jobs: usize,
    wait: u64,
    copies: usize,
}
impl Pie {
    fn new(dual: bool) -> Self {
        Self {
            #[cfg(feature = "cancel-bench")]
            injection: None,
            phase: Phase::Route,
            start: 0,
            times: [0; 4],
            dual,
            gather: false,
            delegated: 0,
            local: 0,
            jobs: 0,
            wait: 0,
            copies: 0,
        }
    }
}
impl Kernel for Pie {
    // Two pages exceeded 1 ms under concurrent HTTP traffic.
    const SCAN_CHECK_PAGES: usize = 1;

    fn begin(&mut self, phase: Phase) {
        let t = now();
        self.times[self.phase as usize] += t - self.start;
        self.start = t;
        self.phase = phase;
        #[cfg(feature = "cancel-bench")]
        if let Some((target, delay, request)) = self.injection.take() {
            if target == phase as usize {
                worker::cancel_at(request, t + delay);
            } else {
                self.injection = Some((target, delay, request));
            }
        }
    }
    fn dot(&self, a: &Vector, b: &Vector) -> i32 {
        // Coarse centroid records have a four-byte norm prefix.
        let aligned = Aligned(*b);
        lut::simd(a, &aligned.0)
    }
    fn prepare(&mut self, q: &Vector, b: &mut Tiles, l: &mut Lut, s: &mut [[i32; 256]; 32]) -> i32 {
        let scale = lut::prepare(q, b, l, s);
        if self.dual {
            worker::table(l);
        } else if self.gather {
            gather::expand(l, s);
        }
        scale
    }
    fn prepare_cancellable(
        &mut self,
        q: &Vector,
        b: &mut Tiles,
        l: &mut Lut,
        s: &mut [[i32; 256]; 32],
        cancelled: impl Fn() -> bool,
    ) -> Option<i32> {
        let scale = lut::prepare_cancellable(q, b, l, s, &cancelled)?;
        if self.dual {
            worker::table(l);
        } else if self.gather {
            gather::expand_cancellable(l, s, cancelled)?;
        }
        Some(scale)
    }
    fn start_scan(&mut self, limit: usize) {
        self.local = 0;
        self.delegated = 0;
        if self.dual {
            worker::start(limit);
        }
    }
    fn scan_prepared(
        &mut self,
        top: &mut Candidates,
        batch: Batch,
        lut: &Lut,
        scratch: &gather::Expanded,
        codes: &[Code],
    ) {
        if self.gather && !self.dual {
            self.local += codes.len();
            gather::scan(top, batch, lut, scratch, codes);
        } else {
            self.scan(top, batch, lut, codes);
        }
    }
    fn scan(&mut self, top: &mut Candidates, batch: Batch, lut: &Lut, codes: &[Code]) {
        if self.dual
            && let Some(mut page) = worker::lease()
        {
            let n = codes.as_bytes().len();
            page[..n].copy_from_slice(codes.as_bytes());
            self.copies += n;
            self.scan_owned(top, batch, lut, page, 0..n);
        } else {
            self.local += codes.len();
            top.score(batch, lut, codes);
        }
    }
    fn scan_owned(
        &mut self,
        top: &mut Candidates,
        batch: Batch,
        lut: &Lut,
        page: PageLease,
        bytes: core::ops::Range<usize>,
    ) {
        if self.dual {
            self.jobs += 1;
            self.delegated += bytes.len() / 32;
            worker::owned(batch, page, bytes);
        } else {
            top.score(batch, lut, page[bytes].as_chunks::<32>().0);
        }
    }
    fn scan_shared(
        &mut self,
        top: &mut Candidates,
        batch: Batch,
        lut: &Lut,
        codes: &'static [Code],
    ) {
        if self.dual && self.delegated <= self.local && worker::mapped(batch, codes) {
            self.jobs += 1;
            self.delegated += codes.len();
        } else {
            self.local += codes.len();
            top.score(batch, lut, codes);
        }
    }
    fn finish_scan(&mut self, top: &mut Candidates) {
        if self.dual {
            let t = now();
            worker::finish(top);
            self.wait += now() - t;
        }
    }
}
fn now() -> u64 {
    Instant::now().duration_since_epoch().as_micros()
}
fn word(b: &[u8], i: usize) -> usize {
    u32::from_le_bytes(b[i..i + 4].try_into().unwrap()) as usize
}
fn wide(b: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(b[i..i + 8].try_into().unwrap())
}
unsafe extern "C" {
    fn esp_rom_spiflash_read(addr: u32, dst: *mut u32, len: u32) -> i32;
}
fn read(offset: usize, page: &mut Aligned<[u8; 4096]>, len: usize) {
    assert!(offset + len <= 0x1000000 - BASE && len <= 4096 && (offset | len) & 3 == 0);
    // SAFETY: aligned internal buffer and bounded 24-bit flash range before core 1 starts.
    assert_eq!(
        unsafe {
            esp_rom_spiflash_read(
                (BASE + offset) as u32,
                page.0.as_mut_ptr().cast(),
                len as u32,
            )
        },
        0
    );
}
static WORK: ConstStaticCell<Work> = ConstStaticCell::new(Work::NEW);
const STACK_BYTES: usize = if cfg!(feature = "wifi-search") {
    96 * 1024
} else {
    112 * 1024
};
static STACK: ConstStaticCell<Stack<STACK_BYTES>> = ConstStaticCell::new(Stack::new());

#[esp_hal::main]
fn main() -> ! {
    let p = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    // omnipotent-format also exposes allocating APIs; this benchmark uses fixed scratch.
    #[cfg(feature = "wifi-search")]
    {
        use esp_hal::ram;
        const RECLAIMED: usize = {
            let range = esp_metadata_generated::memory_range!("DRAM2_UNINIT");
            range.end - range.start
        };
        esp_alloc::heap_allocator!(#[ram(reclaimed)] size: RECLAIMED);
    }
    const HEAP_BYTES: usize = if cfg!(feature = "wifi-search") {
        28 * 1024
    } else if cfg!(feature = "http-bench") {
        36 * 1024
    } else {
        4096
    };
    esp_alloc::heap_allocator!(size: HEAP_BYTES);
    let ram = Psram::new(p.PSRAM, PsramConfig::default());
    let (ptr, cap) = ram.raw_parts();
    let mut page = Aligned([0; 4096]);
    read(0, &mut page, HEADER);
    #[cfg(feature = "article-bench")]
    if page.0.starts_with(&omnipotent_format::v3::MAGIC) {
        let bytes = article::arena_bytes();
        assert!(!ptr.is_null() && bytes <= cap);
        // SAFETY: before starting the other core, exclusively initialize and
        // borrow just the configured part of this unallocated PSRAM mapping.
        let arena = unsafe {
            ptr.write_bytes(0, bytes);
            core::slice::from_raw_parts_mut(ptr, bytes)
        };
        article::run(arena);
    }
    if &page.0[..8] == b"OMNIBIN\x02" {
        assert!(!ptr.is_null() && cap >= 32 * 1024 * 1024);
        // SAFETY: the PSRAM mapping is exclusive for the lifetime of this
        // benchmark. Initialize it before forming a mutable slice.
        let memory = unsafe {
            ptr.write_bytes(0, cap);
            core::slice::from_raw_parts_mut(ptr, cap)
        };
        let mut control = CpuControl::new(p.CPU_CTRL);
        #[cfg(feature = "http-bench")]
        {
            use esp_hal::interrupt::software::SoftwareInterrupt;
            esp_rtos::start(esp_hal::timer::timg::TimerGroup::new(p.TIMG0).timer0);
            flash::http_bench::host_irq(SoftwareInterrupt::new(p.FROM_CPU_INTR3));
        }
        let _guard = control
            .start_app_core(STACK.take(), move || {
                #[cfg(feature = "http-bench")]
                flash::http_bench::worker_irq(
                    esp_hal::interrupt::software::SoftwareInterrupt::new(p.FROM_CPU_INTR2),
                );
                block_on(flash::run(memory))
            })
            .expect("core 1");
        #[cfg(feature = "wifi-search")]
        flash::http_bench::start(
            p.WIFI,
            esp_hal::usb::usb_serial_jtag::UsbSerialJtag::new(
                p.USB_DEVICE,
                p.GPIO34,
                p.GPIO33,
                Default::default(),
            )
            .unwrap(),
        );
        #[cfg(all(feature = "http-bench", not(feature = "wifi-search")))]
        flash::http_bench::start();
        #[cfg(not(feature = "http-bench"))]
        worker::serve()
    }
    assert_eq!(&page.0[..8], b"OMNITEN\x02");
    let mut length = DATA;
    for i in 0..SLOTS {
        length = length.checked_add(word(&page.0, 40 + i * 4)).unwrap();
    }
    assert!(!ptr.is_null() && length <= 0x1000000 - BASE && length + 2 * 1024 * 1024 < cap);
    let ram_bytes = (cap - length - 2 * 1024 * 1024) & !1023;
    println!("PSRAM={} source={} auto_ram={}", cap, length, ram_bytes);
    // SAFETY: exclusive PSRAM mapping, no allocator, initialized before borrowing.
    unsafe { ptr.write_bytes(0, length + ram_bytes) };
    let memory = unsafe { core::slice::from_raw_parts_mut(ptr, length + ram_bytes) };
    let (source, arena) = memory.split_at_mut(length);
    for (i, chunk) in source.chunks_mut(4096).enumerate() {
        read(i * 4096, &mut page, chunk.len());
        chunk.copy_from_slice(&page.0[..chunk.len()]);
    }
    let mut control = CpuControl::new(p.CPU_CTRL);
    let _guard = control
        .start_app_core(STACK.take(), move || block_on(run(source, arena)))
        .expect("core 1");
    worker::serve()
}
async fn run(source: &'static [u8], arena: &'static mut [u8]) {
    unsafe { asm!("csrwi 0x7f2, 1", options(nostack)) };
    let work = WORK.take();
    let mut tail = &source[DATA..];
    let mut io: [Cursor<'_>; SLOTS] = core::array::from_fn(|i| {
        let (s, t) = tail.split_at(word(source, 40 + 4 * i));
        tail = t;
        Cursor::shared(s)
    });
    let budget = Budget {
        roots: word(source, 12),
        lists: word(source, 16),
        shortlist: word(source, 80),
        block_bytes: word(source, 20) as u32,
        scan_bytes: wide(source, 24),
    };
    println!("shortlist={}", budget.shortlist);
    let requested = word(source, 8);
    for ram in [requested, 256 * 1024, arena.len()] {
        assert!((WORK_BYTES..=arena.len()).contains(&ram));
        let start = now();
        let mut idx = Index::new(&mut arena[..ram - WORK_BYTES], SLOTS).unwrap();
        for (i, src) in io.iter_mut().enumerate() {
            idx.mount(i, src, work).await.unwrap();
        }
        let mount = now() - start;
        let digest = idx.digest();
        if ram == requested {
            assert_eq!(digest, wide(source, 32));
        }
        idx.remove(9).unwrap();
        let t = now();
        idx.mount(9, &mut io[9], work).await.unwrap();
        let add = now() - t;
        assert_eq!(idx.digest(), digest);
        println!(
            "ram={} mount_us={} readd_us={} digest={:016x}",
            ram, mount, add, digest
        );
        for dual in [false, true] {
            let mut elapsed = [0; CASES];
            let mut sim = [0; CASES];
            let mut total = 0;
            let mut bytes = 0;
            let mut preparations = 0;
            let mut delegated = 0;
            let mut pie = Pie::new(dual);
            for (j, case) in source[HEADER..DATA]
                .as_chunks::<CASE_SIZE>()
                .0
                .iter()
                .enumerate()
            {
                let q = Aligned(Vector::read_from_bytes(&case[..256]).unwrap());
                let t = now();
                pie.start = t;
                let r = idx
                    .search(&mut io, work, &mut pie, &q.0, budget)
                    .await
                    .unwrap();
                pie.begin(Phase::Route);
                elapsed[j] = pie.start - t;
                assert_eq!(r.hits.len(), 10);
                for (i, h) in r.hits.iter().enumerate() {
                    let off = 256 + 16 * i;
                    assert_eq!(h.bundle as usize, word(case, off));
                    assert_eq!(h.row as usize, word(case, off + 4));
                    assert_eq!(h.score, wide(case, off + 8) as i64);
                }
                sim[j] = r.stats.storage_us(20, 500).unwrap();
                assert_eq!(r.stats.pq_buffered_bytes + pie.copies as u64, 0);
                delegated += pie.delegated;
                total += r.stats.pq_bytes;
                bytes += r.stats.block_bytes;
                preparations += r.stats.books;
            }
            println!(
                "dual={} core0_rows={} LUTs={}/32 mean_us [route,books,scan,rerank]={:?}",
                dual,
                delegated,
                preparations,
                pie.times.map(|t| t / CASES as u64)
            );
            // Emit only after the timed region and all 320 hit assertions.
            println!(
                "lab_v1 ram={} dual={} elapsed_us={:?} phases_us={:?} pq_bytes={} backing_bytes={} jobs={} join_us={} delegated_rows={} books={}",
                ram,
                dual,
                elapsed,
                pie.times,
                total,
                bytes,
                pie.jobs,
                pie.wait,
                delegated,
                preparations
            );
            elapsed.sort_unstable();
            sim.sort_unstable();
            println!(
                "32 queries p50_us={} p95_us={} pq_bytes={} backing_bytes={} simulated_io_us={}/{}",
                elapsed[15],
                elapsed[30],
                total / 32,
                bytes / 32,
                sim[15],
                sim[30]
            );
            if dual {
                assert!(delegated > 0 && (delegated as u64) * 32 < total);
                println!(
                    "PQ copies=0 jobs={} join_us={}",
                    pie.jobs / 32,
                    pie.wait / 32
                );
            }
        }
    }
    println!("S31 catalog PASS");
    if arena.len() >= 22 * 1024 * 1024 {
        let (data, large) = arena.split_at_mut(16 * 1024 * 1024);
        sweep::global(source, large, work).await;
        sweep::run(&source[DATA..], data);
    } else {
        println!("Need 22 MiB free for synthetic sweep");
    }
}
