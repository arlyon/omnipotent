//! Opt-in library server, separate from the read-only benchmark layout. No
//! unbounded flash addresses, and no device-side formatting or partition changes.
use crate::mirror::Mirror;
use alloc::vec;
use core::sync::atomic::{AtomicI32, Ordering};
use omnipotent_sync::api::{BatteryStatus, DeviceStatus, WifiStatus};

const OFFLINE: i32 = i32::MIN;
const NO_SIGNAL_SAMPLE: i32 = i32::MAX;
static SIGNAL: AtomicI32 = AtomicI32::new(OFFLINE);
pub fn signal(sample: Option<i32>) {
    SIGNAL.store(sample.unwrap_or(NO_SIGNAL_SAMPLE), Ordering::Relaxed);
}
pub fn disconnected() {
    SIGNAL.store(OFFLINE, Ordering::Relaxed);
}
fn status() -> DeviceStatus {
    let wifi = match SIGNAL.load(Ordering::Relaxed) {
        OFFLINE => WifiStatus::Disconnected,
        sample => WifiStatus::Connected {
            dbm: i16::try_from(sample).ok(),
        },
    };
    // This board configuration has no battery attached or fuel gauge.
    DeviceStatus {
        wifi,
        battery: BatteryStatus::NotPresent,
    }
}
use embassy_net::Stack;
#[cfg(not(feature = "https-library"))]
use embassy_net::tcp::TcpSocket;
#[cfg(not(feature = "https-library"))]
use embassy_time::with_timeout;
use embassy_time::{Duration, Instant, Timer};
use esp_bootloader_esp_idf::partitions::{self, FlashRegion, FlashStorage};
use esp_hal::peripherals::FLASH;
use esp_println::println;
use omnipotent_index::Work;
use omnipotent_sync::{
    Error, Result,
    device::{
        Device,
        flash::{Flash, SECTOR},
    },
    library::{App, Search},
};

use crate::high_bank::{self, HighBank};
// Keep the original metadata and extents relative to the partition start.
#[cfg(not(feature = "https-library"))]
const BASE: u32 = 0x100000;
#[cfg(feature = "https-library")]
const BASE: u32 = 0x200000;
#[cfg(feature = "https-library")]
const END: u32 = high_bank::END;
#[cfg(not(feature = "https-library"))]
const END: u32 = high_bank::START;
#[cfg(not(feature = "https-library"))]
const TIMEOUT: Duration = Duration::from_secs(20);
struct Partition<'a> {
    region: FlashRegion<'a, 'static>,
    upper: Option<HighBank>,
    total: usize,
    firmware: usize,
    image_hash: Option<[u8; 32]>,
}
impl Flash for Partition<'_> {
    fn device_info(&self) -> Option<omnipotent_sync::api::DeviceInfo> {
        Some(omnipotent_sync::api::DeviceInfo {
            platform: "ESP32-S31",
            software: env!("CARGO_PKG_NAME"),
            version: env!("CARGO_PKG_VERSION"),
            image_sha256: self
                .image_hash
                .as_ref()
                .map(|bytes| omnipotent_sync::hex(bytes)),
        })
    }
    fn chip_and_firmware_bytes(&self) -> Option<(usize, usize)> {
        Some((self.total, self.firmware))
    }
    fn capacity(&self) -> usize {
        self.region.capacity()
    }
    fn read(&mut self, at: usize, dst: &mut [u8]) -> Result<()> {
        if at > self.capacity() || dst.len() > self.capacity() - at {
            return Err(Error::Space);
        }
        // Keep MSPI1 in one command family for the whole volume, including
        // checkpoints. Legacy ROM writes after DOUT4 can corrupt metadata.
        if let Some(bank) = &mut self.upper {
            return bank
                .read(BASE + at as u32, dst)
                .then_some(())
                .ok_or(Error::Io);
        }
        if dst.is_empty() {
            return Ok(());
        }
        self.region.read(at as u32, dst).map_err(|_| Error::Io)
    }
    fn replace(&mut self, at: usize, page: &[u8; SECTOR]) -> Result<()> {
        if !at.is_multiple_of(SECTOR) || at > self.capacity() - SECTOR {
            return Err(Error::Space);
        }
        let physical = BASE + at as u32;
        if let Some(bank) = &mut self.upper {
            // SAFETY: the partition table and bounds checks above exclude all
            // executable regions. Both the bank split and writes are sector-aligned.
            return unsafe { bank.replace(physical, page) }
                .then_some(())
                .ok_or(Error::Io);
        }
        self.region
            .erase(at as u32, (at + SECTOR) as u32)
            .map_err(|_| Error::Io)?;
        self.region.write(at as u32, page).map_err(|_| Error::Io)
    }
}
// ESP image format: 24-byte header, length-prefixed segments, checksum
// including padding to a 16-byte boundary, and optional appended SHA-256.
fn image_info(
    storage: &mut FlashStorage<'static>,
    start: u32,
    limit: u32,
) -> Result<(usize, Option<[u8; 32]>)> {
    let mut header = [0u32; 6];
    if start != 0x10000 || limit > BASE - start || limit < 24 {
        return Err(Error::Invalid);
    }
    storage.read(start, &mut header).map_err(|_| Error::Io)?;
    let segments = (header[0] >> 8) & 255;
    let hash = header[5] >> 24;
    if header[0] & 255 != 0xe9 || !(1..=16).contains(&segments) || hash > 1 {
        return Err(Error::Invalid);
    }
    let mut size = 24;
    for _ in 0..segments {
        if size > limit - 8 {
            return Err(Error::Invalid);
        }
        let mut segment = [0; 2];
        storage
            .read(start + size, &mut segment)
            .map_err(|_| Error::Io)?;
        size = (size + 8)
            .checked_add(segment[1])
            .filter(|n| *n <= limit)
            .ok_or(Error::Invalid)?;
    }
    let length = (size + 1).next_multiple_of(16) + 32 * hash;
    if length > limit {
        return Err(Error::Invalid);
    }
    // The optional ESP image trailer identifies this build; it is not a signature.
    let digest = if hash == 1 {
        let mut words = [0u32; 8];
        storage
            .read(start + length - 32, &mut words)
            .map_err(|_| Error::Io)?;
        let mut bytes = [0u8; 32];
        for (part, word) in bytes.chunks_exact_mut(4).zip(words) {
            part.copy_from_slice(&word.to_le_bytes());
        }
        Some(bytes)
    } else {
        None
    };
    Ok((length as usize, digest))
}
fn partition<'a>(storage: &'a mut FlashStorage<'static>) -> Result<Partition<'a>> {
    if storage.capacity() < END as usize {
        return Err(Error::Space);
    }
    let mut bytes = [0; partitions::PARTITION_TABLE_MAX_LEN];
    let table =
        partitions::read_partition_table(storage, &mut bytes).map_err(|_| Error::Invalid)?;
    let mut matches = table.iter().filter(|e| e.label_as_str() == "omni-library");
    let entry = matches.next().ok_or(Error::Invalid)?;
    if matches.next().is_some()
        || entry.raw_type() != 0x42
        || entry.raw_subtype() != 0
        || entry.flags() != 0
        || entry.offset() != BASE
        || entry.len() != END - BASE
    {
        return Err(Error::Invalid);
    }
    for other in table.iter().filter(|e| e.label_as_str() != "omni-library") {
        if other.offset() < END
            && other
                .offset()
                .checked_add(other.len())
                .ok_or(Error::Invalid)?
                > BASE
        {
            return Err(Error::Invalid);
        }
    }
    let factory = table
        .iter()
        .find(|e| e.raw_type() == 0 && e.raw_subtype() == 0)
        .ok_or(Error::Invalid)?;
    let (firmware, image_hash) = image_info(storage, factory.offset(), factory.len())?;
    let total = storage.capacity();
    let upper = if END > high_bank::START {
        // SAFETY: there is one FLASH owner, on core 0. No other task or core
        // uses MSPI1. Unsupported chips must never fall back to 24-bit writes.
        Some(unsafe { HighBank::detect() }.ok_or(Error::Unsupported)?)
    } else {
        None
    };
    let region = entry
        .as_flash_region(storage)
        .map_err(|_| Error::Unsupported)?;
    Ok(Partition {
        region,
        upper,
        total,
        firmware,
        image_hash,
    })
}

pub async fn run(stack: Stack<'static>, flash: FLASH<'static>) -> Result<()> {
    stack.wait_config_up().await;
    #[cfg(feature = "https-library")]
    let tls = crate::https::init();
    let mut storage = FlashStorage::new(flash, Default::default()).map_err(|_| Error::Io)?;
    let mut device = Device::open(
        partition(&mut storage)?,
        || {
            // Wi-Fi is already running (stack.wait_config_up above), providing
            // the RF entropy source required by the ESP hardware RNG.
            let rng = esp_hal::rng::Rng::new();
            let mut seed = [0; 32];
            for part in seed.chunks_exact_mut(4) {
                part.copy_from_slice(&rng.random().to_le_bytes());
            }
            Ok(seed)
        },
        [164, 20, 90, 10, 230, 157, 169, 55],
        status,
    )?;
    device.seed_catalog(
        omnipotent_sync::catalog::ORIGIN,
        omnipotent_sync::catalog::CENTRAL_PUBLISHER,
        include_bytes!("../../../bins/omnipotent-browser/central.json"),
    )?;
    let worker = async {
        // TCP receive window, not the size of the signed catalogue.
        let mut rx = vec![0; 16 * 1024];
        let mut net = Mirror {
            stack,
            rx: &mut rx,
            tx: [0; 2048],
            #[cfg(feature = "https-library")]
            tls: tls.reference(),
            #[cfg(feature = "https-library")]
            roots: None,
        };
        let mut next = Instant::now();
        loop {
            stack.wait_config_up().await;
            if Instant::now() >= next {
                if let Err(e) = device.refresh_all() {
                    println!("refresh queue: {:?}", e);
                }
                next = Instant::now() + Duration::from_secs(900);
            }
            if !device.work(&mut net).await {
                Timer::after_millis(100).await;
            }
        }
    };
    let server = async {
        static WORK: static_cell::ConstStaticCell<Work> =
            static_cell::ConstStaticCell::new(Work::NEW);
        let mut cache = vec![0; 512 * 1024];
        let mut arena = vec![0; 2 * 1024 * 1024];
        // This writable server runs on core 0 (no PIE). HighBank requires the
        // PIE-capable core 1 to stay stopped, so the shared app uses Scalar.
        let handler = App::new(
            &device,
            Search::embedded(WORK.take(), &mut cache, &mut arena, || {
                Instant::now().as_micros()
            }),
            1024 * 1024,
        );
        #[cfg(feature = "https-library")]
        crate::https::serve(stack, handler, &tls).await;
        #[cfg(not(feature = "https-library"))]
        {
            let mut handler = handler;
            let mut rx = [0; 4096];
            let mut tx = [0; 4096];
            let mut socket = TcpSocket::new(stack, &mut rx, &mut tx);
            socket.set_timeout(Some(TIMEOUT));
            loop {
                stack.wait_config_up().await;
                if socket.accept(80).await.is_err() {
                    Timer::after_millis(100).await;
                    continue;
                }
                if crate::http::serve_handler(&mut socket, &mut handler, TIMEOUT)
                    .await
                    .is_ok()
                {
                    socket.close();
                    let _ = with_timeout(Duration::from_secs(2), socket.flush()).await;
                }
                socket.abort();
                let _ = with_timeout(Duration::from_secs(1), socket.flush()).await;
            }
        }
    };
    if let Some(config) = stack.config_v4() {
        let scheme = if cfg!(feature = "https-library") {
            "https"
        } else {
            "http"
        };
        println!("library address: {}://{}", scheme, config.address.address());
    }
    embassy_futures::join::join(worker, server).await;
    Ok(())
}
