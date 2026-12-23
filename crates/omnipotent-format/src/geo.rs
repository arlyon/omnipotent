//! WGS84 geographic references and the packed OMNIGEO1 point layout.
use core::{fmt, str::FromStr};
pub const MAGIC: &[u8; 8] = b"OMNIGEO1";
pub const HEADER: usize = 45;
pub const PAGE: usize = 4096;
pub const CAPACITY: u32 = (PAGE / 12) as u32;
pub const FAN: u32 = (PAGE / 16) as u32;
const SCALE: f64 = 1e7;
const HALF: i32 = 1_800_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Point {
    lat: i32,
    lon: i32,
}
impl Point {
    pub fn new(lat: f64, lon: f64) -> Option<Self> {
        if !(-90.0..=90.0).contains(&lat) || !(-180.0..=180.0).contains(&lon) {
            return None;
        }
        let encode = |v: f64| (v * SCALE + 0.5f64.copysign(v)) as i32;
        Some(Self {
            lat: encode(lat),
            lon: encode(lon),
        })
    }
    pub fn lat(self) -> f64 {
        f64::from(self.lat) / SCALE
    }
    pub fn lon(self) -> f64 {
        f64::from(self.lon) / SCALE
    }
    pub fn bytes(self) -> [u8; 8] {
        let mut b = [0; 8];
        b[..4].copy_from_slice(&self.lat.to_le_bytes());
        b[4..].copy_from_slice(&self.lon.to_le_bytes());
        b
    }
    pub fn from_bytes(bytes: &[u8]) -> Option<Self> {
        let p = Self {
            lat: i32::from_le_bytes(bytes.get(..4)?.try_into().ok()?),
            lon: i32::from_le_bytes(bytes.get(4..)?.try_into().ok()?),
        };
        (p.lat.unsigned_abs() <= 900_000_000 && p.lon.unsigned_abs() <= HALF as u32).then_some(p)
    }
    pub fn key(self) -> u64 {
        hilbert(
            ((i64::from(self.lon) + i64::from(HALF)) >> 16) as u32,
            ((self.lat + HALF / 2) >> 15) as u32,
            16,
        )
    }
}
impl fmt::Display for Point {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "geo:{:.7},{:.7}", self.lat(), self.lon())
    }
}
impl FromStr for Point {
    type Err = crate::RecordError;
    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let invalid = crate::RecordError::Invalid;
        let (scheme, body) = s.split_once(':').ok_or(invalid)?;
        let (lat, lon) = body.split_once(',').ok_or(invalid)?;
        let valid = |part: &str, width: usize| {
            let s = part.strip_prefix('-').unwrap_or(part);
            let (whole, frac) = s.split_once('.').unwrap_or((s, "0"));
            (1..=width).contains(&whole.len())
                && !frac.is_empty()
                && whole
                    .bytes()
                    .chain(frac.bytes())
                    .all(|b| b.is_ascii_digit())
        };
        if !scheme.eq_ignore_ascii_case("geo") || !valid(lat, 2) || !valid(lon, 3) {
            return Err(invalid);
        }
        Self::new(
            lat.parse().map_err(|_| invalid)?,
            lon.parse().map_err(|_| invalid)?,
        )
        .ok_or(invalid)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bounds([i32; 4]);
impl Bounds {
    pub fn new(w: f64, s: f64, e: f64, n: f64) -> Option<Self> {
        let a = Point::new(s, w)?;
        let b = Point::new(n, e)?;
        (s <= n).then_some(Self([a.lon, a.lat, b.lon, b.lat]))
    }
    pub fn point(p: Point) -> Self {
        Self([p.lon, p.lat, p.lon, p.lat])
    }
    /// Union for ordinary non-wrapping packed tree nodes only.
    pub fn envelope(self, other: Self) -> Self {
        let [w, s, e, n] = self.0;
        let [a, b, c, d] = other.0;
        Self([w.min(a), s.min(b), e.max(c), n.max(d)])
    }
    pub fn contains(self, p: Point) -> bool {
        self.intersects(Self::point(p))
    }
    pub fn intersects(self, b: Self) -> bool {
        let [w, s, e, n] = self.0;
        let [l, y, r, z] = b.0;
        if y > n || z < s {
            return false;
        }
        if w > e {
            return l > r || r >= w || l <= e;
        }
        if l > r {
            return e >= l || w <= r;
        }
        (l <= e && r >= w) || (w == -HALF && r == HALF) || (e == HALF && l == -HALF)
    }
    pub fn degrees(self) -> [f64; 4] {
        self.0.map(|x| f64::from(x) / SCALE)
    }
    pub fn bytes(self) -> [u8; 16] {
        let mut out = [0; 16];
        for (chunk, v) in out.chunks_exact_mut(4).zip(self.0) {
            chunk.copy_from_slice(&v.to_le_bytes());
        }
        out
    }
    pub fn from_bytes(input: &[u8]) -> Option<Self> {
        if input.len() != 16 {
            return None;
        }
        let mut values = [0; 4];
        for (x, b) in values.iter_mut().zip(input.chunks_exact(4)) {
            *x = i32::from_le_bytes(b.try_into().ok()?);
        }
        let [w, s, e, n] = Self(values).degrees();
        Self::new(w, s, e, n)
    }
}

/// PMTiles uses zooms up to 31. Invalid bit depths return zero.
pub fn hilbert(x: u32, y: u32, bits: u8) -> u64 {
    if bits > 31 {
        return 0;
    }
    let (mut x, mut y) = (i64::from(x), i64::from(y));
    let mut index = 0;
    for bit in (0..bits).rev() {
        let s = 1i64 << bit;
        let rx = i64::from(x & s != 0);
        let ry = i64::from(y & s != 0);
        index += s * s * ((3 * rx) ^ ry);
        if ry == 0 {
            if rx != 0 {
                x = s - 1 - x;
                y = s - 1 - y;
            }
            core::mem::swap(&mut x, &mut y);
        }
    }
    index as u64
}
