//! Read-only MSPI1 access to the S31 benchmark partition. The legacy ROM
//! spiflash_read wraps after 24 address bits. DOUT4 uses a 32-bit address
//! without changing the flash's global addressing mode (XIP uses MSPI0).
use super::{
    Aligned, BASE, Budget, CASE_SIZE, CASES, Index, Kernel, Phase, Pie, Vector, WORK, WORK_BYTES,
    gather, now, wide, word,
};
use core::arch::asm;
use embedded_io_async::{ErrorKind, ErrorType, Read, Seek, SeekFrom};
use esp_println::println;
use omnipotent_core::jobs::CancellationToken;
use omnipotent_format::{DocumentId, Record, bundle::Directory};
use omnipotent_index::Storage;
#[cfg(feature = "cancel-bench")]
#[path = "cancel.rs"]
mod cancel;
#[cfg(feature = "http-bench")]
#[cfg_attr(feature = "wifi-search", path = "live.rs")]
#[cfg_attr(not(feature = "wifi-search"), path = "http_bench.rs")]
pub(super) mod http_bench;
use zerocopy::FromBytes;

const MANIFEST: usize = 40 + CASES * CASE_SIZE;
const QUERIES: usize = 0xf0000;
const END: usize = 32 * 1024 * 1024;

// esp-idf components/esp_rom/esp32s31/include/esp32s31/rom/opi_flash.h
#[repr(C)]
struct Command {
    cmd: u16,
    cmd_bits: u16,
    addr: *mut u32,
    addr_bits: u32,
    tx: *mut u32,
    tx_bits: u32,
    rx: *mut u32,
    rx_bits: u32,
    dummy_bits: u32,
}
unsafe extern "C" {
    fn esp_rom_spi_set_op_mode(spi: i32, mode: u32);
    fn esp_rom_spi_cmd_config(spi: i32, cmd: *mut Command);
    fn esp_rom_spi_cmd_start(spi: i32, buf: *mut u8, len: u16, cs: u8, write: bool);
}

// Called only on the search core; the worker never touches the controller.
pub(super) fn read(mut addr: usize, mut out: &mut [u8]) {
    assert!((QUERIES..=END).contains(&addr) && out.len() <= END - addr);
    let mut scratch = Aligned([0u8; 64]);
    // SAFETY: controller 1, ESP_ROM_SPIFLASH_DOUT_MODE. Command and
    // address remain single-line; only data uses both lines. No QE change.
    unsafe { esp_rom_spi_set_op_mode(1, 3) };
    while !out.is_empty() {
        let n = out.len().min(64);
        let mut address = addr as u32;
        let mut command = Command {
            cmd: 0x3c,
            cmd_bits: 8,
            addr: &raw mut address,
            addr_bits: 32,
            tx: core::ptr::null_mut(),
            tx_bits: 0,
            rx: scratch.0.as_mut_ptr().cast(),
            rx_bits: (n * 8) as u32,
            dummy_bits: 8,
        };
        // SAFETY: synchronous read on CS0, <=64 bytes into word-aligned
        // internal RAM. The addresses and buffer outlive both ROM calls.
        unsafe {
            esp_rom_spi_cmd_config(1, &raw mut command);
            esp_rom_spi_cmd_start(1, scratch.0.as_mut_ptr(), n as u16, 1, false);
        }
        out[..n].copy_from_slice(&scratch.0[..n]);
        out = &mut out[n..];
        addr += n;
    }
}

struct Flash<'a> {
    token: Option<CancellationToken<'a>>,
    length: usize,
    pos: usize,
    bytes: u64,
    calls: u32,
    micros: u64,
}
impl ErrorType for Flash<'_> {
    type Error = ErrorKind;
}
impl Read for Flash<'_> {
    async fn read(&mut self, out: &mut [u8]) -> Result<usize, ErrorKind> {
        let n = out.len().min(self.length - self.pos);
        let t = now();
        if let Some(token) = self.token {
            // Bound one blocking NOR burst, not the logical storage window.
            for (i, chunk) in out[..n].chunks_mut(2048).enumerate() {
                if token.is_cancelled() {
                    return Err(ErrorKind::Interrupted);
                }
                read(BASE + self.pos + i * 2048, chunk);
            }
        } else {
            read(BASE + self.pos, &mut out[..n]);
        }
        self.micros += now() - t;
        self.bytes += n as u64;
        self.calls += 1;
        self.pos += n;
        Ok(n)
    }
}
impl Seek for Flash<'_> {
    async fn seek(&mut self, from: SeekFrom) -> Result<u64, ErrorKind> {
        let pos = match from {
            SeekFrom::Start(n) => Some(n),
            SeekFrom::Current(n) => (self.pos as u64).checked_add_signed(n),
            SeekFrom::End(n) => (self.length as u64).checked_add_signed(n),
        }
        .filter(|&p| p <= self.length as u64)
        .ok_or(ErrorKind::InvalidInput)?;
        self.pos = pos as usize;
        Ok(pos)
    }
}
impl Storage for Flash<'_> {}

fn hash(initial: u32, data: &[u8]) -> u32 {
    data.iter()
        .fold(initial, |h, &b| (h ^ u32::from(b)).wrapping_mul(16777619))
}
const SEED: u32 = 0x811c9dc5;

fn validate(meta: &[u8], length: usize, scratch: &mut [u8]) {
    let mut edge = [0; 64];
    read((1 << 24) - 32, &mut edge);
    assert_eq!(hash(SEED, &edge), word(meta, 20) as u32);
    let mut sum = SEED;
    let t = now();
    for off in (0..length).step_by(8192) {
        let block = &mut scratch[..(length - off).min(8192)];
        read(BASE + off, block);
        sum = hash(sum, block);
    }
    println!(
        "flash bytes={} hash={:08x} verify_us={}",
        length,
        sum,
        now() - t
    );
    assert_eq!(sum, word(meta, 12) as u32);
    let mut head = [0; 2096];
    read(BASE, &mut head);
    let d = Directory::parse(&head).unwrap();
    let docs = word(meta, 16);
    assert_eq!(docs, word(&head, 12));
    assert!((1..=(meta.len() - MANIFEST) / 4).contains(&docs));
    println!(
        "flash manifest={:08x}",
        hash(SEED, &meta[..MANIFEST + 4 * docs])
    );
    let mut high = 0;
    for i in 0..docs {
        let id = DocumentId(i as u32);
        let mut pair = [0; 16];
        read(
            BASE + d.article_pair_offset(id).unwrap() as usize,
            &mut pair,
        );
        let range = d.article_range(id, pair, length as u64).unwrap();
        let offset = BASE + range.start as usize;
        let data = &mut scratch[..(range.end - range.start) as usize];
        read(offset, data);
        assert_eq!(hash(SEED, data), word(meta, MANIFEST + 4 * i) as u32);
        let title = Record::parse(data).unwrap().title().unwrap();
        high += usize::from(offset >= 1 << 24);
        if i == 0 || i + 1 == docs {
            println!(
                "article id={} offset={} bytes={} title={}",
                i,
                offset,
                data.len(),
                title
            );
        }
    }
    assert!(high > 0);
    println!(
        "S31 articles PASS count={} above16MiB={} rows={} index_end={}",
        docs,
        high,
        d.rows,
        d.index_end()
    );
}

fn cycles() -> u32 {
    let value;
    // SAFETY: read the current core's cycle counter only.
    unsafe { asm!("rdcycle {}", out(reg) value, options(nomem, nostack)) };
    value
}

// Same scoring path as search, but long lists amortize heap fills. Check
// PSRAM traffic independently of flash and the query-specific hit rate.
fn steady(arena: &mut [u8]) -> usize {
    use super::{Batch, Candidates, Lut};
    let mut head = [0; 2096];
    read(BASE, &mut head);
    let d = Directory::parse(&head).unwrap();
    let data = &mut arena[..5 * 1024 * 1024];
    let n = d.vectors_offset() as usize - d.codes_offset();
    assert!(n > 0 && n <= data.len());
    read(BASE + d.codes_offset(), &mut data[..n]);
    for i in (n..data.len()).step_by(n) {
        data.copy_within(..n.min(data.len() - i), i);
    }
    let mut state = 17u32;
    let lut: Lut = core::array::from_fn(|_| {
        core::array::from_fn(|_| {
            state = state.wrapping_mul(1664525).wrapping_add(1013904223);
            (state >> 24) as i8
        })
    });
    let mut table = [[0; 256]; 32];
    gather::expand(&lut, &mut table);
    gather::check(&lut, &table, data.as_chunks::<32>().0);
    let mut reference = Candidates::NEW;
    let mut top = Candidates::NEW;
    let mut local = Aligned([0u8; 8192]);
    for _ in 0..3 {
        let start = cycles();
        for page in data.as_chunks::<8192>().0 {
            local.0.copy_from_slice(page);
            core::hint::black_box(&local);
        }
        let copy = cycles().wrapping_sub(start);
        println!("psram bytes={} copy_cycles={}", data.len(), copy);
        for mode in ["mapped", "gather", "staged", "sram"] {
            // Only SRAM replays just the last page to isolate the compute ceiling.
            let out = if mode == "mapped" {
                &mut reference
            } else {
                &mut top
            };
            out.reset(128);
            let start = cycles();
            for (i, page) in data.as_chunks::<8192>().0.iter().enumerate() {
                if mode == "staged" {
                    local.0.copy_from_slice(page);
                }
                let batch = Batch::unscaled((i * 256) as u32);
                if mode == "gather" {
                    gather::scan(out, batch, &lut, &table, page.as_chunks::<32>().0);
                } else {
                    let src = if mode == "mapped" { page } else { &local.0 };
                    out.score(batch, &lut, src.as_chunks::<32>().0);
                }
            }
            let ticks = cycles().wrapping_sub(start);
            core::hint::black_box(&out);
            println!(
                "steady mode={} cycles={} updates={} rows={}",
                mode,
                ticks,
                out.updates(),
                data.len() / 32
            );
            if mode == "staged" || mode == "gather" {
                assert!(reference.same_ranks(&top));
                assert_eq!(reference.updates(), top.updates());
            }
        }
    }
    Index::prefix_padding(data, d.header.clusters())
}

fn throughput(length: usize, scratch: &mut [u8]) {
    let mut rng = 0x965a5d13u32;
    for n in [
        32, 256, 512, 1024, 2048, 4096, 8192, 16384, 32768, 65536, 131072,
    ] {
        for random in [false, true] {
            for misaligned in [false, true] {
                let shift = usize::from(misaligned);
                let mut latencies = [0u64; 128];
                let count = (524288 / n).clamp(16, 128);
                let out = &mut scratch[shift..shift + n];
                let mut total_cycles = 0u64;
                for (i, us) in latencies[..count].iter_mut().enumerate() {
                    rng ^= rng << 13;
                    rng ^= rng >> 17;
                    rng ^= rng << 5;
                    let offset = if random {
                        (rng as usize % ((length - n - 1) / 32)) * 32
                    } else {
                        i * n
                    };
                    let start = now();
                    let before = cycles();
                    read(BASE + offset + shift, out);
                    total_cycles += cycles().wrapping_sub(before) as u64;
                    *us = now() - start;
                    core::hint::black_box(&*out);
                }
                let times = &mut latencies[..count];
                times.sort_unstable();
                println!(
                    "flash_io size={} random={} shift={} count={} us={} cycles={} p50_us={} p95_us={}",
                    n,
                    random,
                    shift,
                    count,
                    times.iter().sum::<u64>(),
                    total_cycles,
                    times[count / 2 - 1],
                    times[(count * 95).div_ceil(100) - 1]
                );
            }
        }
    }
}

pub async fn run(memory: &'static mut [u8]) {
    // SAFETY: only core 1 executes the PIE query kernels.
    unsafe { asm!("csrwi 0x7f2, 1", options(nostack)) };
    // The 64 KiB manifest lies outside the swept arena. Validation and
    // transfer probes reuse the arena before mounting, never staging a file.
    let (arena, meta) = memory.split_at_mut(30 * 1024 * 1024);
    let meta = &mut meta[..65536];
    read(QUERIES, meta);
    assert_eq!(&meta[..8], b"OMNIFLS\x01");
    let length = word(meta, 8);
    assert!((16 * 1024 * 1024..=END - BASE).contains(&length));
    println!(
        "flash start bundle={} arena={} staged=0",
        length,
        arena.len()
    );
    validate(meta, length, arena);
    #[cfg(feature = "wifi-search")]
    let (arena, refs, prefix_end) = {
        // Stage locators before starting the radio. The live example only
        // accepts a fixture whose entire search prefix fits in the 8 MiB tier.
        let mut head = [0; 2096];
        read(BASE, &mut head);
        let dir = Directory::parse(&head).unwrap();
        let (cache, rest) = arena.split_at_mut(8 * 1024 * 1024);
        let refs = &mut rest[..dir.rows.checked_mul(16).unwrap()];
        let end = usize::try_from(dir.index_end()).unwrap();
        assert!(end + refs.len() <= length);
        read(BASE + end, refs);
        (cache, refs, end)
    };
    let offset = if cfg!(feature = "wifi-search") {
        let mut head = [0; 32];
        read(BASE, &mut head);
        Index::prefix_padding(
            arena,
            omnipotent_format::bundle::Header::parse(&head)
                .unwrap()
                .clusters(),
        )
    } else {
        let offset = steady(arena);
        throughput(length, arena);
        offset
    };
    let budget = Budget {
        roots: word(meta, 24),
        lists: word(meta, 28),
        shortlist: word(meta, 32),
        scan_bytes: word(meta, 36) as u64,
        block_bytes: 512,
    };
    let work = WORK.take();
    let mut io = [Flash {
        token: None,
        length,
        pos: 0,
        bytes: 0,
        calls: 0,
        micros: 0,
    }];
    for kib in [256, 512, 1024, 2048, 4096, 8192, 16384, 24576, 30720] {
        if cfg!(feature = "http-bench") && kib != 8192 {
            continue;
        }
        let ram = kib * 1024;
        const _: () = assert!(size_of::<super::Work>() + 8192 + 15 <= WORK_BYTES);
        let mut idx = Index::new(&mut arena[offset..offset + ram - WORK_BYTES], 1).unwrap();
        let start = now();
        idx.mount(0, &mut io[0], work).await.unwrap();
        let mount = now() - start;
        let mut encoded = 0;
        idx.encode(|s| encoded += s.len());
        println!(
            "ram kib={} mount_us={} cached={} digest={:016x}",
            kib,
            mount,
            encoded - 16,
            idx.digest()
        );
        #[cfg(feature = "http-bench")]
        if kib == 8192 {
            #[cfg(feature = "wifi-search")]
            {
                assert_eq!(io[0].bytes, prefix_end as u64, "index must fit in cache");
                http_bench::compute(&idx, work, budget, refs).await;
            }
            #[cfg(not(feature = "wifi-search"))]
            http_bench::compute(&idx, work, meta, budget).await;
        }
        #[cfg(feature = "cancel-bench")]
        if matches!(kib, 256 | 8192) {
            cancel::measure(&idx, work, meta, budget, kib).await;
        }
        for dual in [false, true] {
            let mut pie = Pie::new(dual);
            let mut times = [0; CASES];
            let mut pq = 0;
            let mut misses = 0;
            let mut reads = 0;
            let mut delegated = 0;
            io[0].bytes = 0;
            io[0].calls = 0;
            io[0].micros = 0;
            for (i, case) in meta[40..MANIFEST]
                .as_chunks::<CASE_SIZE>()
                .0
                .iter()
                .enumerate()
            {
                let q = Aligned(Vector::read_from_bytes(&case[..256]).unwrap());
                let t = now();
                pie.start = t;
                let result = idx
                    .search(&mut io, work, &mut pie, &q.0, budget)
                    .await
                    .unwrap();
                pie.begin(Phase::Route);
                times[i] = pie.start - t;
                assert_eq!(result.hits.len(), 10);
                for (h, expected) in result.hits.iter().zip(case[256..].as_chunks::<16>().0) {
                    assert_eq!(h.bundle as usize, word(expected, 0));
                    assert_eq!(h.row as usize, word(expected, 4));
                    assert_eq!(h.score, wide(expected, 8) as i64);
                }
                pq += result.stats.pq_bytes;
                misses += result.stats.misses;
                reads += result.stats.read_bytes;
                delegated += pie.delegated;
            }
            assert_eq!(io[0].bytes, reads);
            println!(
                "bench kib={} dual={} elapsed_us={:?} phases_us={:?} pq_bytes={} flash_bytes={} reads={} misses={} io_us={} delegated={}",
                kib,
                dual,
                times,
                pie.times,
                pq,
                reads,
                io[0].calls,
                misses,
                io[0].micros,
                delegated
            );
        }
    }
    println!("S31 flash PASS");
}
