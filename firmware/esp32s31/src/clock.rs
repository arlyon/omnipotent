//! Certificate validity checks need UTC; the S31 has no battery-backed clock.
use chrono::{DateTime, Datelike, Timelike};
use core::sync::atomic::{AtomicU32, Ordering};
use embassy_net::{
    Stack,
    dns::DnsQueryType,
    udp::{PacketMetadata, UdpSocket},
};
use embassy_time::{Duration, Instant, with_timeout};
use mbedtls_rs::sys::{
    hook::{
        timer::{MbedtlsTimer, hook_timer},
        wall_clock::{MbedtlsWallClock, hook_wall_clock},
    },
    tm,
};
use omnipotent_sync::{Error, Result};

struct Clock;
static CLOCK: Clock = Clock;
static BOOT_UTC: AtomicU32 = AtomicU32::new(0);
static LAST_SYNC: AtomicU32 = AtomicU32::new(0);
impl MbedtlsTimer for Clock {
    fn now(&self) -> i64 {
        Instant::now().as_millis() as i64
    }
}
impl MbedtlsWallClock for Clock {
    fn instant(&self) -> Option<tm> {
        let boot = BOOT_UTC.load(Ordering::Relaxed);
        if boot == 0 {
            return None;
        }
        let time = DateTime::from_timestamp(i64::from(boot) + Instant::now().as_secs() as i64, 0)?;
        Some(tm {
            tm_sec: time.second() as i32,
            tm_min: time.minute() as i32,
            tm_hour: time.hour() as i32,
            tm_mday: time.day() as i32,
            tm_mon: time.month0() as i32,
            tm_year: time.year() - 1900,
            tm_wday: time.weekday().num_days_from_sunday() as i32,
            tm_yday: time.ordinal0() as i32,
            tm_isdst: 0,
        })
    }
}
pub fn install() {
    // SAFETY: called once before Tls::new; neither hook nor its static backing is replaced.
    unsafe {
        hook_timer(Some(&CLOCK));
        hook_wall_clock(Some(&CLOCK));
    }
}

pub async fn sync(stack: Stack<'static>) -> Result<()> {
    let elapsed = Instant::now().as_secs() as u32;
    if BOOT_UTC.load(Ordering::Relaxed) != 0
        && elapsed.saturating_sub(LAST_SYNC.load(Ordering::Relaxed)) < 86400
    {
        return Ok(());
    }
    for host in ["time.cloudflare.com", "pool.ntp.org"] {
        if let Ok(Ok(seconds)) = with_timeout(Duration::from_secs(5), sample(stack, host)).await {
            let now = Instant::now().as_secs() as u32;
            let boot = seconds.checked_sub(now).ok_or(Error::Invalid)?;
            let prior = BOOT_UTC.load(Ordering::Relaxed);
            if prior != 0 && prior.abs_diff(boot) > 300 {
                continue;
            }
            BOOT_UTC.store(boot, Ordering::Relaxed);
            LAST_SYNC.store(now, Ordering::Relaxed);
            return Ok(());
        }
    }
    Err(Error::Io)
}
async fn sample(stack: Stack<'static>, host: &str) -> Result<u32> {
    let address = *stack
        .dns_query(host, DnsQueryType::A)
        .await
        .map_err(|_| Error::Io)?
        .first()
        .ok_or(Error::Io)?;
    let mut rx = [0; 128];
    let mut tx = [0; 48];
    let mut incoming = [PacketMetadata::EMPTY];
    let mut outgoing = [PacketMetadata::EMPTY];
    let mut socket = UdpSocket::new(stack, &mut incoming, &mut rx, &mut outgoing, &mut tx);
    socket.bind(0).map_err(|_| Error::Io)?;
    let mut request = [0u8; 48];
    request[0] = 0x23;
    esp_hal::rng::Rng::new().read(&mut request[40..]);
    socket
        .send_to(&request, (address, 123))
        .await
        .map_err(|_| Error::Io)?;
    let mut reply = [0u8; 128];
    let (size, from) = socket.recv_from(&mut reply).await.map_err(|_| Error::Io)?;
    if size < 48
        || from.endpoint.addr != address
        || from.endpoint.port != 123
        || reply[0] & 7 != 4
        || reply[0] >> 6 == 3
        || !(1..=15).contains(&reply[1])
        || reply[24..32] != request[40..]
    {
        return Err(Error::Invalid);
    }
    // Wrapping subtraction covers the 2036 NTP era rollover.
    let seconds = u32::from_be_bytes(reply[40..44].try_into().unwrap()).wrapping_sub(2_208_988_800);
    if !(1_767_225_600..4_102_444_800).contains(&seconds) {
        return Err(Error::Invalid);
    }
    Ok(seconds)
}
