//! Approximate astronomical extremes, not a navigational tide table. No surge,
//! river discharge, barometric pressure or meteorological correction.
extern crate alloc;
use super::{RAD, crossings, midnight};
use alloc::vec::Vec;
use libm::{cos, sin};
use omnipotent_format::{
    RecordError,
    geo::Point,
    package::ResourceKind,
    resources::Directory,
    stations::{Harmonic, Station, Stations},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Tide {
    pub minute: u16,
    pub high: bool,
}

/// Borrow the station table from an installed OMNIBIN collection.
pub fn stations(file: &[u8]) -> Result<Stations<'_>, RecordError> {
    let dir = Directory::parse(file, file.len() as u64)?;
    for i in 0..dir.count() {
        let item = dir.item(i)?;
        if item.kind == ResourceKind::TideStations {
            return Stations::parse(item.payload(file)?);
        }
    }
    Err(RecordError::Invalid)
}

/// Distance does not imply tidal similarity. Show the gauge identity to the user.
pub fn nearest<'a>(table: &Stations<'a>, point: Point) -> Option<(Station<'a>, f64)> {
    table
        .iter()
        .map(|s| (s, omnipotent_index::geo::metres(point, s.point)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

// Retain only coefficients used by the short-period model, not the whole archive.
const NAMES: [&str; 22] = [
    "M2", "S2", "N2", "K1", "M4", "O1", "M6", "MK3", "MN4", "NU2", "MU2", "2N2", "LAMBDA2", "J1",
    "Q1", "T2", "P1", "L2", "2MK3", "K2", "M8", "MS4",
];
pub struct Model([Harmonic; NAMES.len()]);
impl Model {
    pub fn new<'a>(terms: impl IntoIterator<Item = (&'a str, Harmonic)>) -> Option<Self> {
        let mut coefficients = [Harmonic::default(); NAMES.len()];
        for (name, h) in terms {
            if let Some(i) = NAMES.iter().position(|&n| n == name) {
                coefficients[i] = h;
            }
        }
        coefficients
            .iter()
            .any(|h| h.amplitude_mm() > 0)
            .then_some(Self(coefficients))
    }
    pub fn at(table: &Stations<'_>, station: &Station<'_>) -> Option<Self> {
        Self::new(table.columns().zip(station.harmonics.iter().copied()))
    }
    /// Equilibrium arguments follow Schureman, Manual of Harmonic Analysis and
    /// Prediction of Tides. Nodal modulations are held constant over one day.
    pub fn events(&self, day: i32) -> Option<Vec<Tide>> {
        let d = midnight(day)?;
        let s = (218.31645 + 13.17639648 * d) % 360.;
        let h = (280.46645 + 0.98564736 * d) % 360.;
        let p = (83.35325 + 0.11140353 * d) % 360.;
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
        // Speeds (degrees/hour), nodal factors and astronomical phases, in NAMES order.
        let mut terms: [(f64, f64, f64); NAMES.len()] = [
            (28.984104, fm, moon),
            (30., 1., 0.),
            (28.43973, fm, elliptic),
            (15.041069, fk, k),
            (57.96821, fm * fm, 2. * moon),
            (13.943035, fo, o),
            (86.95232, fm * fm * fm, 3. * moon),
            (44.025173, fm * fk, moon + k),
            (57.423832, fm * fm, moon + elliptic),
            (28.512583, fm, moon - s + 2. * h - p),
            (27.968208, fm, 2. * m + um),
            (27.895355, fm, moon - 2. * s + 2. * p),
            (29.455626, fm, -s + p + 180. + um),
            (15.5854435, fo, h + s - p + 90. + uo),
            (13.398661, fo, o - s + p),
            (29.958933, 1., -h + 282.94),
            (14.958931, 1., -h - 90.),
            (29.528479, fm, moon + s - p + 180.),
            (42.92714, fm * fm * fk, 2. * moon - k),
            (30.082138, 1.024 + 0.286 * c, 2. * h - 17.74 * n),
            (115.93642, fm * fm * fm * fm, 4. * moon),
            (58.984104, fm, moon),
        ];
        for ((_, factor, phase), constant) in terms.iter_mut().zip(self.0) {
            *factor *= f64::from(constant.amplitude_mm());
            *phase -= f64::from(constant.phase_centidegrees()) / 100.;
        }
        let slope = |minute: f64| {
            terms
                .iter()
                .map(|&(speed, mm, phase)| -speed * mm * sin(RAD * (phase + speed * minute / 60.)))
                .sum()
        };
        let mut events = Vec::new();
        crossings(30, slope, |minute, rising| {
            events.push(Tide {
                minute,
                high: !rising,
            });
        });
        Some(events)
    }
}
