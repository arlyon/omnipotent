//! S31 MSPI1, CS0. Dedicated four-byte opcodes, never EN4B: MSPI0 still
//! executes the bootloader/application using its original addressing mode.
use core::ptr::null_mut;
use esp_hal::{
    ram,
    system::{self, Cpu},
};

pub const START: u32 = 0x0100_0000;
// The probe is upper-only. Production includes both metadata banks, but never
// the system or executable partitions.
#[cfg(feature = "https-library")]
const MIN: u32 = 0x200000;
#[cfg(not(feature = "https-library"))]
const MIN: u32 = START;
pub const END: u32 = 0x0200_0000;
const BURST: usize = 64;
const SECTOR: usize = 4096;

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
    fn Cache_Suspend_L1_CORE0_ICache() -> u32;
    fn Cache_Suspend_L1_CORE1_ICache() -> u32;
    fn Cache_Suspend_L1_DCache() -> u32;
    fn Cache_Resume_L1_CORE0_ICache(state: u32);
    fn Cache_Resume_L1_CORE1_ICache(state: u32);
    fn Cache_Resume_L1_DCache(state: u32);
    fn software_reset() -> !;
}

#[repr(align(4))]
struct Buffer([u8; BURST]);

// Never reference XIP constants, heap or PSRAM from this function. The ROM
// consumes the stack descriptors synchronously. Status/ID are single-line.
#[ram]
unsafe fn command(
    op: u16,
    mut addr: u32,
    bits: u32,
    tx: *mut u32,
    rx: *mut u32,
    len: u16,
    dummy: u32,
) {
    let mut cmd = Command {
        cmd: op,
        cmd_bits: 8,
        addr: if bits == 0 { null_mut() } else { &raw mut addr },
        addr_bits: bits,
        tx,
        tx_bits: if tx.is_null() { 0 } else { 512 },
        rx,
        rx_bits: u32::from(len) * 8,
        dummy_bits: dummy,
    };
    // SAFETY: MSPI1 is exclusively owned by this single-core driver. CS mask
    // bit 0 selects the flash, not PSRAM. All buffers are internal and aligned.
    unsafe {
        esp_rom_spi_set_op_mode(1, if op == 0x3c { 3 } else { 5 });
        esp_rom_spi_cmd_config(1, &raw mut cmd);
        esp_rom_spi_cmd_start(1, rx.cast(), len, 1, op == 0x12 || op == 0x21);
    }
}

#[inline(always)]
fn status() -> u32 {
    let mut s = 0;
    // SAFETY: only called with exclusive MSPI1 access, receiving a single status byte.
    unsafe { command(5, 0, 0, null_mut(), &raw mut s, 1, 0) };
    s
}

#[ram]
unsafe fn mutate(addr: u32, data: *mut u32) -> bool {
    // SAFETY: interrupts masked by caller, second core stopped. Same order
    // as esp-hal's S31 CacheGuard. The upper bank is never XIP-mapped.
    unsafe {
        let i0 = Cache_Suspend_L1_CORE0_ICache();
        let i1 = Cache_Suspend_L1_CORE1_ICache();
        let d = Cache_Suspend_L1_DCache();
        command(6, 0, 0, null_mut(), null_mut(), 0, 0);
        let enabled = status() & 3 == 2;
        if enabled {
            command(
                if data.is_null() { 0x21 } else { 0x12 },
                addr,
                32,
                data,
                null_mut(),
                0,
                0,
            );
            let mut limit = 2_000_000u32;
            while status() & 1 != 0 {
                // Never resume execution from a chip that is still busy.
                if limit == 0 {
                    software_reset()
                }
                limit -= 1;
            }
        }
        let done = enabled && status() & 3 == 0;
        if !done {
            command(4, 0, 0, null_mut(), null_mut(), 0, 0);
        }
        Cache_Resume_L1_DCache(d);
        Cache_Resume_L1_CORE1_ICache(i1);
        Cache_Resume_L1_CORE0_ICache(i0);
        done
    }
}

pub struct HighBank(());
impl HighBank {
    /// # Safety
    /// Caller must own FLASH exclusively and keep the application core stopped.
    pub unsafe fn detect() -> Option<Self> {
        if Cpu::current() != Cpu::ProCpu || system::is_running(Cpu::AppCpu) {
            return None;
        }
        let mut id = 0;
        let mut table = [0u32; 2];
        // SAFETY: JEDEC and SFDP reads fit their aligned stack buffers.
        critical_section::with(|_| unsafe {
            command(0x9f, 0, 0, null_mut(), &raw mut id, 3, 0);
            command(0x5a, 0xc0, 24, null_mut(), table.as_mut_ptr(), 8, 8);
        });
        // GD25Q256 on this board: SFDP 4BAIT at 0xc0, DOUT4, PP4, SE4.
        let supported = (1 << 2) | (1 << 6) | (1 << 9);
        (id & 0xffffff == 0x1940c8 && table[0] & supported == supported && table[1] & 255 == 0x21)
            .then_some(Self(()))
    }
    pub fn read(&mut self, mut address: u32, out: &mut [u8]) -> bool {
        if !(MIN..=END).contains(&address) || out.len() > (END - address) as usize {
            return false;
        }
        let mut buf = Buffer([0; BURST]);
        for chunk in out.chunks_mut(BURST) {
            let n = chunk.len();
            // SAFETY: the validated range and transfer fit the aligned internal buffer.
            critical_section::with(|_| unsafe {
                command(
                    0x3c,
                    address,
                    32,
                    null_mut(),
                    buf.0.as_mut_ptr().cast(),
                    n as u16,
                    8,
                )
            });
            chunk.copy_from_slice(&buf.0[..n]);
            address += n as u32;
        }
        true
    }
    /// # Safety
    /// Only for a sector exclusively reserved for writing, not mapped by MSPI0.
    pub unsafe fn replace(&mut self, address: u32, page: &[u8; SECTOR]) -> bool {
        if !(MIN..END).contains(&address)
            || !address.is_multiple_of(SECTOR as u32)
            || system::is_running(Cpu::AppCpu)
        {
            return false;
        }
        // SAFETY: aligned, unmapped sector; no interrupt can enter another flash operation.
        if !critical_section::with(|_| unsafe { mutate(address, null_mut()) }) {
            return false;
        }
        let mut buf = Buffer([0; BURST]);
        // Each 64-byte command stays within one 256-byte program page.
        for (i, chunk) in page.chunks_exact(BURST).enumerate() {
            let at = address + (i * BURST) as u32;
            if !chunk.iter().all(|&v| v == 0xff) {
                buf.0.copy_from_slice(chunk);
                // SAFETY: this burst is contained in the same sector; data is on the stack.
                if !critical_section::with(|_| unsafe { mutate(at, buf.0.as_mut_ptr().cast()) }) {
                    return false;
                }
            }
            if !self.read(at, &mut buf.0) || buf.0 != chunk {
                return false;
            }
        }
        true
    }
}
