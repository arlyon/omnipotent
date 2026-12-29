//! OMNITIDE v1. The root references one array of constituent names. Each row
//! contains an ID, name, WGS84 point, gauge metadata and one harmonic per name.
use super::*;
use crate::geo::Point;
use zerocopy::byteorder::little_endian::U16;

const STATION_MAGIC: [u8; 8] = *b"OMNITIDE";

/// Millimetres and Greenwich phase lag in hundredths of a degree.
#[repr(C)]
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    FromBytes,
    IntoBytes,
    KnownLayout,
    Immutable,
    Unaligned,
)]
pub struct Harmonic {
    mm: U16,
    centidegrees: U16,
}
impl Harmonic {
    pub fn new(mm: u16, centidegrees: u16) -> Result<Self> {
        if centidegrees >= 36000 {
            return Err(RecordError::Invalid);
        }
        Ok(Self {
            mm: U16::new(mm),
            centidegrees: U16::new(centidegrees),
        })
    }
    pub fn amplitude_mm(self) -> u16 {
        self.mm.get()
    }
    pub fn phase_centidegrees(self) -> u16 {
        self.centidegrees.get()
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Gauge<'a> {
    pub source: &'a str,
    pub country: &'a str,
    pub kind: &'a str,
    pub quality: &'a str,
    pub datum: &'a str,
    pub start: &'a str,
    pub end: &'a str,
}
#[derive(Clone, Copy)]
pub struct Station<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub point: Point,
    pub gauge: Gauge<'a>,
    pub harmonics: &'a [Harmonic],
}

#[repr(C)]
#[derive(FromBytes, IntoBytes, KnownLayout, Immutable, Unaligned)]
struct Row {
    id: Ref,
    name: Ref,
    point: [u8; 8],
}
const FIELDS: usize = 7;

pub fn encode(columns: &[&str], stations: &[Station<'_>]) -> Result<Vec<u8>> {
    if stations.is_empty() || columns.is_empty() {
        return Err(RecordError::Invalid);
    }
    let mut e = Encoder::new();
    let mut names = Vec::new();
    let mut seen = BTreeSet::new();
    for name in columns {
        if name.trim().is_empty() || !seen.insert(*name) {
            return Err(RecordError::Invalid);
        }
        names.push(String::from(*name).encode(&mut e)?);
    }
    let root = e.records(&names)?;
    let mut sorted: Vec<_> = stations.iter().collect();
    sorted.sort_unstable_by_key(|s| s.id);
    let mut previous = "";
    let mut rows = Vec::new();
    for s in &sorted {
        if s.id <= previous
            || s.name.trim().is_empty()
            || s.harmonics.len() != columns.len()
            || s.harmonics.iter().any(|h| h.phase_centidegrees() >= 36000)
        {
            return Err(RecordError::Invalid);
        }
        previous = s.id;
        let row = Row {
            id: String::from(s.id).encode(&mut e)?,
            name: String::from(s.name).encode(&mut e)?,
            point: s.point.bytes(),
        };
        let g = s.gauge;
        let fields = [
            g.source, g.country, g.kind, g.quality, g.datum, g.start, g.end,
        ];
        let mut refs = [Ref::EMPTY; FIELDS];
        for (slot, field) in refs.iter_mut().zip(fields) {
            *slot = String::from(field).encode(&mut e)?;
        }
        rows.push((row, refs));
    }
    let nodes = Ref::new(e.bytes.len(), rows.len())?;
    for ((row, fields), station) in rows.into_iter().zip(sorted) {
        e.bytes(row.as_bytes())?;
        e.bytes(fields.as_bytes())?;
        e.bytes(station.harmonics.as_bytes())?;
    }
    let header = Header {
        magic: STATION_MAGIC,
        version: U32::new(1),
        length: U32::new(e.bytes.len() as u32),
        root,
        nodes,
    };
    e.bytes[..HEADER_SIZE].copy_from_slice(header.as_bytes());
    Ok(e.bytes)
}

pub struct Stations<'a> {
    decoder: Decoder<'a>,
    columns: &'a [Ref],
    rows: &'a [u8],
    width: usize,
}
impl<'a> Stations<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self> {
        let h = Header::ref_from_bytes(bytes.get(..HEADER_SIZE).ok_or(RecordError::Truncated)?)
            .map_err(|_| RecordError::Invalid)?;
        if h.magic != STATION_MAGIC || h.version.get() != 1 {
            return Err(RecordError::Version);
        }
        let start = h.nodes.a.get() as usize;
        if h.length.get() as usize != bytes.len()
            || start < HEADER_SIZE
            || start >= bytes.len()
            || bytes.len() > package::MAX_RECORD_BYTES
        {
            return Err(RecordError::Size);
        }
        let (strings, rows) = bytes.split_at(start);
        let decoder = Decoder {
            bytes: strings,
            data_start: HEADER_SIZE,
            nodes: &[],
            depth: 0,
            budget: None,
        };
        let columns = decoder.records(h.root)?;
        if columns.is_empty() {
            return Err(RecordError::Invalid);
        }
        let width = columns
            .len()
            .checked_mul(size_of::<Harmonic>())
            .and_then(|n| n.checked_add(size_of::<Row>() + size_of::<[Ref; FIELDS]>()))
            .ok_or(RecordError::Size)?;
        if width.checked_mul(h.nodes.b.get() as usize) != Some(rows.len()) {
            return Err(RecordError::Size);
        }
        let mut seen = BTreeSet::new();
        for r in columns {
            let name = decoder.string(*r)?;
            if name.trim().is_empty() || !seen.insert(name) {
                return Err(RecordError::Invalid);
            }
        }
        let table = Self {
            decoder,
            columns,
            rows,
            width,
        };
        let mut previous = "";
        for bytes in rows.chunks_exact(width) {
            let s = table.station(bytes)?;
            if s.id <= previous
                || s.name.trim().is_empty()
                || s.harmonics.iter().any(|h| h.phase_centidegrees() >= 36000)
            {
                return Err(RecordError::Invalid);
            }
            previous = s.id;
        }
        Ok(table)
    }
    pub fn columns(&self) -> impl ExactSizeIterator<Item = &'a str> + '_ {
        self.columns
            .iter()
            .map(|r| self.decoder.string(*r).expect("validated column"))
    }
    pub fn iter(&self) -> impl ExactSizeIterator<Item = Station<'a>> + '_ {
        self.rows
            .chunks_exact(self.width)
            .map(|row| self.station(row).expect("validated row"))
    }
    pub fn get(&self, id: &str) -> Option<Station<'a>> {
        let (mut lo, mut hi) = (0, self.rows.len() / self.width);
        while lo < hi {
            let mid = lo + (hi - lo) / 2;
            let s = self
                .station(&self.rows[mid * self.width..(mid + 1) * self.width])
                .ok()?;
            match s.id.cmp(id) {
                core::cmp::Ordering::Less => lo = mid + 1,
                core::cmp::Ordering::Greater => hi = mid,
                core::cmp::Ordering::Equal => return Some(s),
            }
        }
        None
    }
    fn station(&self, bytes: &'a [u8]) -> Result<Station<'a>> {
        let (row, rest) = Row::ref_from_prefix(bytes).map_err(|_| RecordError::Size)?;
        let d = self.decoder;
        let (fields, rest) =
            <[Ref; FIELDS]>::ref_from_prefix(rest).map_err(|_| RecordError::Size)?;
        let gauge = {
            let [source, country, kind, quality, datum, start, end] = fields.map(|r| d.string(r));
            Gauge {
                source: source?,
                country: country?,
                kind: kind?,
                quality: quality?,
                datum: datum?,
                start: start?,
                end: end?,
            }
        };
        Ok(Station {
            id: d.string(row.id)?,
            name: d.string(row.name)?,
            point: Point::from_bytes(&row.point).ok_or(RecordError::Invalid)?,
            gauge,
            harmonics: <[Harmonic]>::ref_from_bytes(rest).map_err(|_| RecordError::Size)?,
        })
    }
}
