//! S31 core 1: 16 independent eight-term dot products per QACC tile.
use core::arch::asm;
use omnipotent_format::bundle::{Lut, Vector};
use omnipotent_index::Tiles;
use zerocopy::IntoBytes;

pub fn simd(a: &Vector, b: &Vector) -> i32 {
    assert_eq!((a.as_ptr() as usize | b.as_ptr() as usize) & 15, 0);
    let result;
    // SAFETY: core 1 owns PIE, both aligned inputs cover exactly 16 loads each.
    // XEspV 2.2 zero.xacc, vld.128.ip twice, vmulas.s8.xacc, movx.r.xacc.l.
    unsafe {
        asm!(".word 0x0000001b", ".rept 16", ".word 0x0311009f", ".word 0x0311849f", ".word 0x06a1a01b", ".endr", ".word 0x84c0211b",inout("a0") a.as_ptr()=>result,inout("a1") b.as_ptr()=>_,options(nostack))
    };
    result
}

pub fn prepare(q: &Vector, tiles: &Tiles, lut: &mut Lut, scratch: &mut [[i32; 256]; 32]) -> i32 {
    prepare_cancellable(q, tiles, lut, scratch, || false).unwrap()
}

pub fn prepare_cancellable(
    q: &Vector,
    tiles: &Tiles,
    lut: &mut Lut,
    scratch: &mut [[i32; 256]; 32],
    cancelled: impl Fn() -> bool,
) -> Option<i32> {
    assert_eq!(
        (tiles.as_ptr() as usize | scratch.as_ptr() as usize) & 15,
        0
    );
    for ((sub, blocks), row) in q.as_chunks::<8>().0.iter().zip(tiles).zip(&mut *scratch) {
        if cancelled() {
            return None;
        }
        // XEspV 2.2: broadcast eight query bytes against 16 transposed words.
        // SAFETY: core 1 exclusively owns PIE. Both tile and output start on
        // 16-byte boundaries. Each iteration consumes 128 bytes and writes 64.
        unsafe {
            asm!(
                "2:",
                ".word 0x0000021b", // esp.zero.qacc
                ".rept 8",
                ".word 0x0351019f", // esp.vldbc.8.ip q0, a0, 1
                ".word 0x0311849f", // esp.vld.128.ip q1, a1, 16
                ".word 0x06a5a01b", // esp.vmulas.s8.qacc q0, q1
                ".endr",
                ".word 0x1012021f", // esp.st.qacc.l.l.128.ip a2, 16
                ".word 0x1002021f", // esp.st.qacc.l.h.128.ip a2, 16
                ".word 0x1812021f", // esp.st.qacc.h.l.128.ip a2, 16
                ".word 0x1802021f", // esp.st.qacc.h.h.128.ip a2, 16
                "addi a0,a0,-8",
                "addi {n},{n},-1",
                "bnez {n},2b",
                inout("a0") sub.as_ptr()=>_, inout("a1") blocks.as_ptr()=>_,
                inout("a2") row.as_mut_ptr()=>_, n=inout(reg) 16usize=>_, options(nostack),
            );
        }
    }

    // The generic imafc target lowers abs/max to a branch per word. The S31
    // has Zbb: track both extrema with min/max and take the magnitude once.
    let mut low = 0i32;
    let mut high = 0i32;
    for row in &*scratch {
        if cancelled() {
            return None;
        }
        for &[a, b, c, d] in row.as_chunks::<4>().0 {
            // SAFETY: register-only Zbb instructions on the S31.
            unsafe {
                asm!(
                    ".option push", ".option arch, +zbb",
                    "min {lo},{lo},{a}", "max {hi},{hi},{a}",
                    "min {lo},{lo},{b}", "max {hi},{hi},{b}",
                    "min {lo},{lo},{c}", "max {hi},{hi},{c}",
                    "min {lo},{lo},{d}", "max {hi},{hi},{d}",
                    ".option pop", lo=inout(reg) low, hi=inout(reg) high,
                    a=in(reg) a, b=in(reg) b, c=in(reg) c, d=in(reg) d,
                    options(pure,nomem,nostack),
                );
            }
        }
    }
    let peak = high.max(-low);
    let step = ((peak + 126) / 127).max(1);
    // Shift into a nonnegative range to preserve Euclidean rounding for negatives.
    // For n <= 264k and step <= 1033, reciprocal error n/2^32 < 1/step,
    // so the high product gives the exact floor, including at multiples.
    for (out, values) in lut.iter_mut().zip(&*scratch) {
        if cancelled() {
            return None;
        }
        let out = out.as_mut_bytes();
        if step == 1 {
            for (dst, &v) in out.iter_mut().zip(values) {
                *dst = v as u8;
            }
        } else {
            let reciprocal = u32::MAX / (step as u32) + 1;
            let offset = 127 * step + step / 2;
            let scale = |v: i32| {
                let n = (v + offset) as u32;
                (((u64::from(n) * u64::from(reciprocal)) >> 32) as u8).wrapping_sub(127)
            };
            for (dst, &[a, b, c, d]) in out
                .as_chunks_mut::<4>()
                .0
                .iter_mut()
                .zip(values.as_chunks::<4>().0)
            {
                *dst = [scale(a), scale(b), scale(c), scale(d)];
            }
        }
    }
    Some(step)
}
