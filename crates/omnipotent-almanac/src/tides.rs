//! Approximate astronomical extremes, not a navigational tide table. No surge,
//! river discharge, barometric pressure or meteorological correction.
use super::{RAD, crossings, midnight};
use libm::{cos, sin};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tide {
    pub minute: u16,
    pub high: bool,
}

/// Boston Harbor, Massachusetts (NOAA 8443970, 42.35389 N, 71.05028 W).
/// Amplitudes in mm, speeds in degrees/hour, phases relative to GMT, from
/// https://api.tidesandcurrents.noaa.gov/mdapi/prod/webapi/stations/8443970/harcon.json?units=metric
/// Only the significant short-period constituents are needed for event times.
/// Equilibrium arguments follow Schureman, *Manual of Harmonic Analysis and
/// Prediction of Tides*. Nodal modulations are held constant over one day.
pub fn boston(day: i32) -> Option<[Option<Tide>; 5]> {
    let d = midnight(day)?;
    let s = (218.31645 + 13.17639648 * d) % 360.; // lunar longitude
    let h = (280.46645 + 0.98564736 * d) % 360.; // solar longitude
    let p = (83.35325 + 0.11140353 * d) % 360.; // lunar perigee
    let node = (125.04455 - 0.05295377 * d) * RAD;
    let c = cos(node);
    let n = sin(node);
    let m = 2. * (h - s);
    let fm = 1.0004 - 0.0373 * c;
    let um = -2.14 * n;
    let fk = 1.006 + 0.115 * c - 0.009 * cos(2. * node);
    let uk = -8.86 * n + 0.68 * sin(2. * node);
    let fo = 1.009 + 0.187 * c - 0.015 * cos(2. * node);
    let uo = 10.8 * n - 1.34 * sin(2. * node);
    let k = h + 90. + uk;
    let o = h - 2. * s - 90. + uo;
    let moon = m + um;
    let elliptic = moon - s + p;
    // (speed, amplitude, Greenwich astronomical argument minus station lag)
    let terms = [
        (28.984104, 1371. * fm, moon - 109.2),                // M2
        (30., 208., -146.2),                                  // S2
        (28.43973, 305. * fm, elliptic - 76.7),               // N2
        (15.041069, 143. * fk, k - 205.6),                    // K1
        (57.96821, 23. * fm * fm, 2. * moon - 29.),           // M4
        (13.943035, 116. * fo, o - 187.1),                    // O1
        (86.95232, 29. * fm * fm * fm, 3. * moon - 281.3),    // M6
        (44.025173, 6. * fm * fk, moon + k - 231.8),          // MK3
        (57.423832, 11. * fm * fm, moon + elliptic - 13.7),   // MN4
        (28.512583, 66. * fm, moon - s + 2. * h - p - 84.),   // NU2
        (27.968208, 10. * fm, 2. * m + um - 53.3),            // MU2
        (27.895355, 41. * fm, moon - 2. * s + 2. * p - 53.7), // 2N2
        (29.455626, 20. * fm, -s + p + 180. + um - 140.1),    // LAM2
        (15.5854435, 10. * fo, h + s - p + 90. + uo - 210.),  // J1
        (13.398661, 19. * fo, o - s + p - 172.1),             // Q1
        (29.958933, 18., -h + 282.94 - 120.1),                // T2
        (14.958931, 47., -h - 90. - 204.8),                   // P1
        (29.528479, 68. * fm, moon + s - p + 180. - 160.4),   // L2
        (42.92714, 7. * fm * fm * fk, 2. * moon - k - 204.7), // 2MK3
        (
            30.082138,
            59. * (1.024 + 0.286 * c),
            2. * h - 17.74 * n - 146.1,
        ), // K2
        (115.93642, 6. * fm * fm * fm * fm, 4. * moon - 241.3), // M8
        (58.984104, 9. * fm, moon - 74.),                     // MS4
    ];
    // Zeros of the derivative of the harmonic sum are the tidal extremes.
    let slope = |minute: f64| {
        terms
            .iter()
            .map(|&(speed, mm, phase)| -speed * mm * sin(RAD * (phase + speed * minute / 60.)))
            .sum()
    };
    let mut events = [None; 5];
    let mut slots = events.iter_mut();
    crossings(30, slope, |minute, rising| {
        if let Some(slot) = slots.next() {
            *slot = Some(Tide {
                minute,
                high: !rising,
            });
        }
    });
    Some(events)
}
