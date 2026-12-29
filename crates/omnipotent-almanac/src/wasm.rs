//! Only the browser host owns a resizable input buffer. The embedded reader
//! borrows an existing collection and keeps just the selected model.
extern crate std;
use self::std::{cell::RefCell, vec::Vec};
use super::{Model, nearest, stations};
use omnipotent_format::geo::Point;

#[derive(Default)]
struct Input {
    file: Vec<u8>,
    name: Vec<u8>,
    selected: Option<Model>,
    events: Vec<u16>,
}
std::thread_local! {static DATA:RefCell<Input>=RefCell::default();}

/// The returned range is writable until the next reserve call. The host copies
/// the verified binary into it synchronously before asking for a station.
#[unsafe(no_mangle)]
pub extern "C" fn reserve(size: usize) -> *mut u8 {
    DATA.with_borrow_mut(|data| {
        data.selected = None;
        data.name.clear();
        data.file.clear();
        if size == 0 || data.file.try_reserve_exact(size).is_err() {
            return core::ptr::null_mut();
        }
        data.file.resize(size, 0);
        data.file.as_mut_ptr()
    })
}

/// Re-select only when the device position changes; changing date is cheap.
#[unsafe(no_mangle)]
pub extern "C" fn select_gauge(lat: f64, lon: f64) -> f64 {
    DATA.with_borrow_mut(|data| {
        data.selected = None;
        data.name.clear();
        let Ok(table) = stations(&data.file) else {
            return f64::NAN;
        };
        let Some(point) = Point::new(lat, lon) else {
            return f64::NAN;
        };
        let Some((gauge, distance)) = nearest(&table, point) else {
            return f64::NAN;
        };
        data.selected = Model::at(&table, &gauge);
        data.name.extend_from_slice(gauge.name.as_bytes());
        distance
    })
}
#[unsafe(no_mangle)]
pub extern "C" fn gauge_name() -> *const u8 {
    DATA.with_borrow(|d| d.name.as_ptr())
}
#[unsafe(no_mangle)]
pub extern "C" fn gauge_len() -> usize {
    DATA.with_borrow(|d| d.name.len())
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

/// Chronological 16-bit entries: one-based minute and a high-water bit.
/// The host borrows the array synchronously until the next tides call.
#[unsafe(no_mangle)]
pub extern "C" fn tides(day: i32) -> usize {
    DATA.with_borrow_mut(|d| {
        d.events.clear();
        if let Some(events) = d.selected.as_ref().and_then(|m| m.events(day)) {
            d.events.extend(
                events
                    .into_iter()
                    .map(|t| (u16::from(t.high) << 11) | (t.minute + 1)),
            );
        }
        d.events.len()
    })
}

#[unsafe(no_mangle)]
pub extern "C" fn tide_events() -> *const u16 {
    DATA.with_borrow(|d| d.events.as_ptr())
}
