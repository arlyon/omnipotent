//! Ten-bundle benchmark. Use search.csv and `omnipotent-pack index --fixture`
//! at 0x100000. Flash contains searchable prefixes, not the article payloads.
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
use omnipotent_format::bundle::{Lut, Vector};
use omnipotent_index::{Budget, Cursor, Index, Kernel, Phase, Tiles, WORK_BYTES, Work};
use static_cell::ConstStaticCell;
use zerocopy::FromBytes;
#[path = "search/lut.rs"]
mod lut;
esp_bootloader_esp_idf::esp_app_desc!();
const BASE: usize = 0x100000;
const SLOTS: usize = 10;
const CASES: usize = 32;
const CASE_SIZE: usize = 256 + 10 * 16;
const DATA: usize = 80 + CASES * CASE_SIZE;
#[repr(align(16))]
struct Aligned<T>(T);
struct Pie {
    phase: Phase,
    start: u64,
    times: [u64; 4],
}
impl Kernel for Pie {
    fn begin(&mut self, phase: Phase) {
        let t = now();
        self.times[self.phase as usize] += t - self.start;
        self.start = t;
        self.phase = phase;
    }
    fn dot(&self, a: &Vector, b: &Vector) -> i32 {
        // Coarse centroid records have a four-byte norm prefix.
        let aligned = Aligned(*b);
        lut::simd(a, &aligned.0)
    }
    fn prepare(&mut self, q: &Vector, b: &mut Tiles, l: &mut Lut, s: &mut [[i32; 256]; 32]) -> i32 {
        lut::prepare(q, b, l, s)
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
#[esp_hal::main]
fn main() -> ! {
    let p = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    // omnipotent-format also exposes allocating APIs; this benchmark uses fixed scratch.
    esp_alloc::heap_allocator!(size: 4096);
    let ram = Psram::new(p.PSRAM, PsramConfig::default());
    let (ptr, cap) = ram.raw_parts();
    let mut page = Aligned([0; 4096]);
    read(0, &mut page, 80);
    assert_eq!(&page.0[..8], b"OMNITEN\x01");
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
    static STACK: ConstStaticCell<Stack<114688>> = ConstStaticCell::new(Stack::new());
    let mut control = CpuControl::new(p.CPU_CTRL);
    let _guard = control
        .start_app_core(STACK.take(), move || block_on(run(source, arena)))
        .expect("core 1");
    loop {
        unsafe { asm!("wfi", options(nomem, nostack)) }
    }
}
async fn run(source: &[u8], arena: &mut [u8]) {
    unsafe { asm!("csrwi 0x7f2, 1", options(nostack)) };
    static WORK: ConstStaticCell<Work> = ConstStaticCell::new(Work::NEW);
    let work = WORK.take();
    let mut tail = &source[DATA..];
    let mut io: [Cursor<'_>; SLOTS] = core::array::from_fn(|i| {
        let (s, t) = tail.split_at(word(source, 40 + 4 * i));
        tail = t;
        Cursor::new(s)
    });
    let budget = Budget {
        roots: word(source, 12),
        lists: word(source, 16),
        block_bytes: word(source, 20) as u32,
        scan_bytes: wide(source, 24),
    };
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
        let mut elapsed = [0; CASES];
        let mut sim = [0; CASES];
        let mut total = 0;
        let mut bytes = 0;
        let mut pie = Pie {
            phase: Phase::Route,
            start: 0,
            times: [0; 4],
        };
        for (j, case) in source[80..DATA]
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
            total += r.stats.pq_bytes;
            bytes += r.stats.block_bytes;
        }
        println!(
            "mean_us [route,books,scan,rerank]={:?}",
            pie.times.map(|t| t / CASES as u64)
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
    }
    println!("S31 catalog PASS");
}
