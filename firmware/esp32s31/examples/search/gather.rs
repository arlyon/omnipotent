//! Single-core XEspV 2.2 PQ8 lookup. Only the catalog's core 1 owns PIE and
//! the D-cache preload controller; this is not a concurrent SDK cache API.
use super::Aligned;
use core::arch::asm;
use omnipotent_format::bundle::{Code, Lut};
use omnipotent_index::{Batch, Candidates, Lookup, Scalar};

pub(super) type Expanded = [[i32; 256]; 32];

// VZIP.8 pairs each code byte with its table number as the high byte,
// producing word indices 256 * table + code. The dot mask selects only
// the signed low byte of each gathered word (little endian).
static OPERANDS: Aligned<[u8; 48]> = Aligned([
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25,
    26, 27, 28, 29, 30, 31, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0, 1, 0, 0, 0,
]);

pub(super) fn expand(lut: &Lut, scratch: &mut Expanded) {
    expand_cancellable(lut, scratch, || false).unwrap();
}

pub(super) fn expand_cancellable(
    lut: &Lut,
    scratch: &mut Expanded,
    cancelled: impl Fn() -> bool,
) -> Option<()> {
    for (row, values) in scratch.iter_mut().zip(lut) {
        if cancelled() {
            return None;
        }
        for (dst, src) in row.iter_mut().zip(values) {
            *dst = i32::from(*src);
        }
    }
    Some(())
}

struct Gather<'a>(&'a Expanded);

impl Lookup for Gather<'_> {
    #[inline(always)]
    fn sum(&self, _lut: &Lut, code: &Code) -> i32 {
        // A packed shard can start at an arbitrary address. Realign just that
        // row rather than silently switching an entire shard to scalar scoring.
        let aligned;
        let code = if code.as_ptr().align_offset(16) == 0 {
            code
        } else {
            aligned = Aligned(*code);
            &aligned.0
        };
        let sum: i32;
        // SAFETY: the two code loads and three operand loads are aligned and
        // in bounds. Each LDXQ.32 reads one aligned word at index 0..8191.
        // VZIP leaves consecutive groups of eight in q0, q2, q1, q3. Each
        // group gathers into q4/q5, then accumulates with q6 into XACC.
        unsafe {
            asm!(
                ".word 0x0000001b", // zero.xacc
                ".word 0x0311009f", ".word 0x0311049f", // vld.128.ip q0,q1 from a0
                ".word 0x0311889f", ".word 0x03118c9f", ".word 0x0311989f", // q2,q3,q6 from a1
                ".word 0x0a80201b", ".word 0x2e80201b", // vzip.8 q0,q2 and q1,q3
                ".irp q,0,2,1,3",
                ".word 0x4002709b | (\\q << 24)", ".word 0x4022719b | (\\q << 24)",
                ".word 0x4042729b | (\\q << 24)", ".word 0x4062739b | (\\q << 24)",
                ".word 0x4012749b | (\\q << 24)", ".word 0x4032759b | (\\q << 24)",
                ".word 0x4052769b | (\\q << 24)", ".word 0x4072779b | (\\q << 24)",
                ".word 0x9aa1a01b", ".word 0xbaa1a01b", // vmulas.s8.xacc
                ".endr",
                ".word 0x84c0211b", // movx.r.xacc.l a0
                inout("a0") code.as_ptr() => sum,
                inout("a1") OPERANDS.0.as_ptr() => _,
                in("a2") self.0.as_ptr(), options(nostack, readonly),
            );
        }
        sum
    }
}

unsafe extern "C" {
    fn Cache_Start_L1_DCache_Preload(addr: u32, size: u32, order: u32) -> u32;
    fn Cache_L1_DCache_Preload_Done() -> u32;
    fn Cache_End_L1_DCache_Preload(previous: u32);
}

pub(super) fn scan(
    top: &mut Candidates,
    batch: Batch,
    lut: &Lut,
    table: &Expanded,
    codes: &[Code],
) {
    // Preload only complete 64-byte lines inside this borrowed PSRAM page.
    // Internal SRAM, short tails and other mappings need no cache operation.
    let addr = codes.as_ptr() as usize;
    let start = addr.next_multiple_of(64);
    let end = (addr + size_of_val(codes)) & !63;
    // The ROM preload controller is not reserved for us with the radio active.
    if !cfg!(feature = "wifi-search")
        && addr >= 0x5000_0000
        && end <= 0x5200_0000
        && start < end
        && end - start <= 8192
    {
        // SAFETY: bare-metal, exclusive cache controller, bounded PSRAM range.
        // Finish before releasing the page and restore the previous autoload state.
        let previous =
            unsafe { Cache_Start_L1_DCache_Preload(start as u32, (end - start) as u32, 0) };
        top.score_with(batch, lut, codes, &Gather(table));
        unsafe {
            while Cache_L1_DCache_Preload_Done() == 0 {
                core::hint::spin_loop();
            }
            Cache_End_L1_DCache_Preload(previous);
        }
    } else {
        top.score_with(batch, lut, codes, &Gather(table));
    }
}

pub(super) fn check(lut: &Lut, table: &Expanded, codes: &[Code]) {
    let gather = Gather(table);
    for code in codes {
        assert_eq!(gather.sum(lut, code), Scalar.sum(lut, code));
    }
    for byte in 0..=255u8 {
        let code = Aligned(core::array::from_fn(|i| byte.wrapping_add(i as u8)));
        assert_eq!(gather.sum(lut, &code.0), Scalar.sum(lut, &code.0));
    }
}
