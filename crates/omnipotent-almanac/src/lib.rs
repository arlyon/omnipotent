//! Offline event times. The caller supplies the UTC day (days since Unix epoch),
//! never a device-local timestamp. No clock, location service or I/O required.
#![no_std]

mod tides;
pub use tides::{Model, Tide, nearest, stations};
#[cfg(target_arch = "wasm32")]
mod wasm;

use libm::{cos, sin};
const RAD: f64 = core::f64::consts::PI / 180.;

// Days from J2000.0, which was *noon* on 1 January 2000.
fn midnight(day: i32) -> Option<f64> {
    // Limit low-order astronomical approximations to 2000–2099.
    (10957..47482)
        .contains(&day)
        .then_some(day as f64 - 10957.5)
}

/// Find crossings of a smooth function on one UTC day, refining to sub-minute
/// precision. Use half-minute boundaries so events round onto exactly one day.
fn crossings(step: i32, value: impl Fn(f64) -> f64, mut event: impl FnMut(u16, bool)) {
    let mut prev = value(-0.5);
    for i in 1..=1440 / step {
        let mut hi = (i * step) as f64 - 0.5;
        let mut lo = hi - step as f64;
        let next = value(hi);
        if (prev < 0.) != (next < 0.) {
            while hi - lo > 1. {
                let mid = libm::floor((lo + hi) * 0.5) + 0.5;
                if (value(mid) < 0.) == (prev < 0.) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            event((lo + 0.5) as u16, next >= 0.);
        }
        prev = next;
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sun {
    /// Minutes after UTC midnight. Either event can be absent at high latitudes.
    pub rise: Option<u16>,
    pub set: Option<u16>,
    pub above_at_midnight: bool,
}

/// USNO low-precision solar coordinates and standard apparent horizon (-0.833°).
/// Longitude is positive east. No terrain or local atmospheric correction.
/// https://aa.usno.navy.mil/faq/sun_approx
pub fn solar(day: i32, latitude: f64, longitude: f64) -> Option<Sun> {
    let start = midnight(day)?;
    if !(-90.0..=90.0).contains(&latitude) || !(-180.0..=180.0).contains(&longitude) {
        return None;
    }
    let lat = latitude * RAD;
    let vertical = sin(lat);
    let horizontal = cos(lat);
    let altitude = |minute: f64| {
        let d = start + minute / 1440.;
        let anomaly = RAD * (357.529 + 0.98560028 * d);
        let lambda =
            RAD * (280.459 + 0.98564736 * d + 1.915 * sin(anomaly) + 0.020 * sin(2. * anomaly));
        let epsilon = RAD * (23.439 - 0.00000036 * d);
        let sidereal = RAD * (280.46061837 + 360.98564736629 * d + longitude);
        // Dot the Sun's equatorial unit vector with the observer's zenith.
        vertical * sin(epsilon) * sin(lambda)
            + horizontal
                * (cos(sidereal) * cos(lambda) + sin(sidereal) * cos(epsilon) * sin(lambda))
            + sin(0.833 * RAD)
    };
    let mut sun = Sun {
        rise: None,
        set: None,
        above_at_midnight: altitude(0.) >= 0.,
    };
    crossings(5, altitude, |minute, rising| {
        if rising {
            sun.rise = Some(minute);
        } else {
            sun.set = Some(minute);
        }
    });
    Some(sun)
}
