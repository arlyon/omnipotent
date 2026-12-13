#![no_std]
#![no_main]

use core::{arch::asm, hint::black_box};
use esp_backtrace as _;
use esp_hal::{
    clock::{CpuClock, cpu_clock},
    system::{Cpu, CpuControl, Stack},
};
use esp_println::println;
use static_cell::ConstStaticCell;

esp_bootloader_esp_idf::esp_app_desc!();

const BYTES: usize = 512;
const BLOCKS: usize = BYTES / 16;
const REPEATS: u32 = 64;

#[repr(align(16))]
struct Block<T>(T);
type Bytes = Block<[i8; BYTES]>;
type Words = Block<[i16; BYTES / 2]>;

#[esp_hal::main]
fn main() -> ! {
    let p = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    println!("S31 SIMD: starting core 1");
    static STACK: ConstStaticCell<Stack<16384>> = ConstStaticCell::new(Stack::new());
    let mut control = CpuControl::new(p.CPU_CTRL);
    let _guard = control
        .start_app_core(STACK.take(), run)
        .expect("start core 1");
    idle()
}

fn idle() -> ! {
    loop {
        // No scheduler or other workload on either core.
        unsafe { asm!("wfi", options(nomem, nostack)) }
    }
}

fn run() {
    assert!(Cpu::current() == Cpu::AppCpu);
    println!(
        "S31 SIMD core=1 MHz={} buffer_bytes={}",
        cpu_clock().as_mhz(),
        BYTES
    );
    // ESP-IDF riscv/csr_pie.h: PIE state = Initial. Only core 1 has PIE on S31.
    let state: u32;
    unsafe { asm!("csrwi 0x7f2, 1", "csrr {}, 0x7f2", out(reg) state, options(nostack)) }
    assert_eq!(state & 3, 1, "PIE disabled");
    let a: Bytes = Block(core::array::from_fn(|i| (i * 17 % 101) as i8 - 50));
    let b: Bytes = Block(core::array::from_fn(|i| (i * 7 % 113) as i8 - 56));
    let x: Words = Block(core::array::from_fn(|i| (i * 31 % 1021) as i16 - 510));
    let y: Words = Block(core::array::from_fn(|i| (i * 13 % 997) as i16 - 498));
    let mut out: Bytes = Block([0; BYTES]);

    let dot8 = || dot(black_box(&a.0), black_box(&b.0));
    let dot16 = || dot(black_box(&x.0), black_box(&y.0));
    assert_eq!(pie_dot8(&a, &b), dot8());
    assert_eq!(pie_dot16(&x, &y), dot16());
    assert_eq!(
        register_mac(&a, &b),
        dot(&a.0[..16], &b.0[..16]) * BLOCKS as i32
    );
    pie_add(&a, &b, &mut out);
    for i in 0..BYTES {
        assert_eq!(out.0[i], a.0[i] + b.0[i]);
    }
    println!("PIE correctness PASS");
    measure("scalar dot i8", BYTES, dot8);
    measure("PIE dot i8", BYTES, || pie_dot8(&a, &b));
    measure("scalar dot i16", BYTES / 2, dot16);
    measure("PIE dot i16", BYTES / 2, || pie_dot16(&x, &y));
    measure("PIE register i8 MAC (incl setup)", BYTES, || {
        register_mac(&a, &b)
    });
    measure("scalar add i8", BYTES, || {
        for i in 0..BYTES {
            out.0[i] = a.0[i] + b.0[i];
        }
        black_box(&out);
    });
    measure("PIE add i8", BYTES, || pie_add(&a, &b, &mut out));
    measure("hot copy (payload bytes)", BYTES, || {
        out.0.copy_from_slice(black_box(&a.0));
        black_box(&out);
    });
    assert_eq!(out.0, a.0);
    println!("S31 SIMD complete");
    idle()
}

fn dot<T: Copy + Into<i32>>(a: &[T], b: &[T]) -> i32 {
    a.iter().zip(b).map(|(&x, &y)| x.into() * y.into()).sum()
}

#[inline(always)]
fn cycles() -> u32 {
    let value;
    // Keep the compiler memory barrier at both boundaries of the timed region.
    unsafe { asm!("rdcycle {}", out(reg) value, options(nostack)) }
    value
}

fn measure<T>(name: &str, units: usize, mut kernel: impl FnMut() -> T) {
    black_box(kernel());
    let mut best = u32::MAX;
    for _ in 0..7 {
        let start = cycles();
        for _ in 0..REPEATS {
            black_box(kernel());
        }
        best = best.min(cycles().wrapping_sub(start));
    }
    assert_ne!(best, 0, "cycle counter stopped");
    let count = units as u64 * u64::from(REPEATS);
    let rate = count * u64::from(cpu_clock().as_mhz()) / u64::from(best);
    println!(
        "{}: {} cycles/{} calls, {} milli-cycles/unit, {} Munit/s",
        name,
        best,
        REPEATS,
        u64::from(best) * 1000 / count,
        rate
    );
}

// LLVM does not expose Espressif's PIE mnemonics. XEspV 2.2 encoding tables:
// github.com/espressif/binutils-gdb/tree/esp-gdb-17.1/include/opcode/esp
// Each kernel owns q0..q2 and XACC on the dedicated core. Post-incrementing
// loads/stores advance by exactly 16 bytes, over fixed-size aligned blocks.
macro_rules! pie_dot {
    ($name:ident, $ty:ty, $mac:literal) => {
        fn $name(a: &$ty, b: &$ty) -> i32 {
            let result;
            unsafe {
                asm!(
                    ".word 0x0000001b", // esp.zero.xacc
                    "2:",
                    ".word 0x0311009f", // esp.vld.128.ip q0, a0, 16
                    ".word 0x0311849f", // esp.vld.128.ip q1, a1, 16
                    $mac,
                    "addi {n}, {n}, -1",
                    "bnez {n}, 2b",
                    ".word 0x84c0211b", // esp.movx.r.xacc.l a0
                    inout("a0") a.0.as_ptr() => result,
                    inout("a1") b.0.as_ptr() => _,
                    n = inout(reg) BLOCKS => _,
                    options(nostack),
                );
            }
            result
        }
    };
}

pie_dot!(pie_dot8, Bytes, ".word 0x06a1a01b"); // esp.vmulas.s8.xacc q0, q1
pie_dot!(pie_dot16, Words, ".word 0x06a3a01b"); // esp.vmulas.s16.xacc q0, q1

fn register_mac(a: &Bytes, b: &Bytes) -> i32 {
    let result;
    // Load one pair, then issue consecutive MACs without loop or memory traffic.
    unsafe {
        asm!(
            ".word 0x0000001b",
            ".word 0x0311009f",
            ".word 0x0311849f",
            ".rept {blocks}",
            ".word 0x06a1a01b",
            ".endr",
            ".word 0x84c0211b",
            inout("a0") a.0.as_ptr() => result,
            inout("a1") b.0.as_ptr() => _,
            blocks = const BLOCKS,
            options(nostack),
        );
    }
    result
}

fn pie_add(a: &Bytes, b: &Bytes, out: &mut Bytes) {
    // Input sums are in [-106, 106], so saturation cannot change the result.
    unsafe {
        asm!(
            "2:",
            ".word 0x0311009f",
            ".word 0x0311849f",
            ".word 0x06a3231b", // esp.vadd.s8 q2, q0, q1
            ".word 0x8312089f", // esp.vst.128.ip q2, a2, 16
            "addi {n}, {n}, -1",
            "bnez {n}, 2b",
            inout("a0") a.0.as_ptr() => _,
            inout("a1") b.0.as_ptr() => _,
            inout("a2") out.0.as_mut_ptr() => _,
            n = inout(reg) BLOCKS => _,
            options(nostack),
        );
    }
}
