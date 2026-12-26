//! Stateless integer results. No shared mutable memory or JS runtime imports.
#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    core::arch::wasm32::unreachable()
}

/// Each 11-bit minute is one-based (zero = absent); bit 22 = above at midnight.
#[unsafe(no_mangle)]
pub extern "C" fn sun(day: i32, lat: f64, lon: f64) -> u32 {
    let Some(s) = super::solar(day, lat, lon) else {
        return u32::MAX;
    };
    let encode = |t: Option<u16>| t.map_or(0, |m| u32::from(m) + 1);
    encode(s.rise) | encode(s.set) << 11 | (s.above_at_midnight as u32) << 22
}

/// Up to five 12-bit events in chronological order, bit 11 marks high water.
#[unsafe(no_mangle)]
pub extern "C" fn boston(day: i32) -> u64 {
    let Some(events) = super::boston(day) else {
        return u64::MAX;
    };
    events.into_iter().flatten().rev().fold(0, |packed, t| {
        (packed << 12) | ((t.high as u64) << 11) | (u64::from(t.minute) + 1)
    })
}
