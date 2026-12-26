//! Hardware acceptance test, not a formatter. By default this only reads.
//! Only arm on the development board after independently checking both sectors
//! are unused. Test the very last sector, never a boot or metadata address.
#![no_std]
#![no_main]
use esp_backtrace as _;
use esp_hal::clock::CpuClock;
use esp_println::println;
#[path = "../src/high_bank.rs"]
mod high_bank;
use high_bank::{END, HighBank, START};
esp_bootloader_esp_idf::esp_app_desc!();

#[esp_hal::main]
fn main() -> ! {
    let _peripherals = esp_hal::init(esp_hal::Config::default().with_cpu_clock(CpuClock::max()));
    println!("High-bank probe");
    // SAFETY: this single-core probe exclusively owns FLASH and runs no radio.
    let mut bank = unsafe { HighBank::detect() }.expect("unsupported flash or second core active");
    let mut buf = [0u8; 4096];
    assert!(bank.read(START, &mut buf));
    let first = digest(&buf);
    println!("Upper first: {:08x}", first);
    let last = END - 4096;
    assert!(bank.read(last, &mut buf));
    println!("Upper last: {:08x}", digest(&buf));
    assert!(!bank.read(END - 1, &mut buf[..2]));
    assert!(!bank.read(START - 1, &mut buf[..2]));
    // Require the independent serial reader's digest of the first upper sector.
    let armed = option_env!("OMNIPOTENT_PROBE_DIGEST")
        .and_then(|v| u32::from_str_radix(v, 16).ok())
        == Some(first);
    if armed && option_env!("OMNIPOTENT_PROBE_CLEANUP") == Some("1") {
        // Never erase arbitrary data: only accept this probe's exact final pattern.
        if buf
            .iter()
            .enumerate()
            .all(|(i, &b)| b == !((i as u8).wrapping_mul(37) ^ (i >> 8) as u8))
        {
            buf.fill(255);
            // SAFETY: this is the reserved sector containing the verified test marker.
            assert!(unsafe { bank.replace(last, &buf) });
            println!("Probe sector restored");
        }
    } else if armed && buf.iter().all(|&v| v == 255) {
        for (i, b) in buf.iter_mut().enumerate() {
            *b = (i as u8).wrapping_mul(37) ^ (i >> 8) as u8;
        }
        // SAFETY: the operator reserved this blank 4 KiB sector for testing.
        assert!(unsafe { bank.replace(last, &buf) });
        println!("First pattern verified");
        for b in &mut buf {
            *b = !*b;
        }
        // The inverse requires a successful erase between writes.
        assert!(unsafe { bank.replace(last, &buf) });
        println!("Second pattern verified: {:08x}", digest(&buf));
    }
    println!("Probe complete");
    loop {
        core::hint::spin_loop()
    }
}
fn digest(bytes: &[u8]) -> u32 {
    bytes.iter().fold(2166136261, |h, b| {
        (h ^ u32::from(*b)).wrapping_mul(16777619)
    })
}
