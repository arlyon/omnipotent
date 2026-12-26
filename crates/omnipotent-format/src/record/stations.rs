//! A single TideStations resource holds the entire reference-station table.
//! IDs are source keys within the dataset. The 37 constituent slots follow
//! NOAA CO-OPS harmonic constituent numbers 1..=37, in order. Zero amplitude
//! denotes an absent contribution. Phases are Greenwich lags, not local time.
use super::*;
use crate::geo::Point;
use zerocopy::byteorder::little_endian::U16;

const STATION_MAGIC: [u8; 8] = *b"OMNITIDE";
pub const CONSTITUENTS: usize = 37;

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

#[derive(Clone, Copy)]
pub struct Station<'a> {
    pub id: &'a str,
    pub name: &'a str,
    pub point: Point,
    pub harmonics: &'a [Harmonic; CONSTITUENTS],
}

#[repr(C)]
#[derive(FromBytes, IntoBytes, KnownLayout, Immutable, Unaligned)]
struct Row {
    id: Ref,
    name: Ref,
    point: [u8; 8],
    harmonics: [Harmonic; CONSTITUENTS],
}
const _: [(); 172] = [(); size_of::<Row>()];

/// Store the string arena first, then fixed-size rows sorted by station ID.
pub fn encode(stations: &[Station<'_>]) -> Result<Vec<u8>> {
    if stations.is_empty() {
        return Err(RecordError::Invalid);
    }
    let mut sorted: Vec<_> = stations.iter().collect();
    sorted.sort_unstable_by_key(|s| s.id);
    let mut e = Encoder::new();
    let mut previous = None;
    let mut refs = Vec::new();
    for station in &sorted {
        if station.id.is_empty()
            || station.name.trim().is_empty()
            || previous == Some(station.id)
            || station
                .harmonics
                .iter()
                .any(|h| h.phase_centidegrees() >= 36000)
        {
            return Err(RecordError::Invalid);
        }
        previous = Some(station.id);
        refs.push((
            String::from(station.id).encode(&mut e)?,
            String::from(station.name).encode(&mut e)?,
        ));
    }
    let rows = Ref::new(e.bytes.len(), sorted.len())?;
    for (station, (id, name)) in sorted.into_iter().zip(refs) {
        e.bytes(
            Row {
                id,
                name,
                point: station.point.bytes(),
                harmonics: *station.harmonics,
            }
            .as_bytes(),
        )?;
    }
    let header = Header {
        magic: STATION_MAGIC,
        version: U32::new(1),
        length: U32::new(e.bytes.len() as u32),
        root: Ref::EMPTY,
        nodes: rows,
    };
    e.bytes[..HEADER_SIZE].copy_from_slice(header.as_bytes());
    Ok(e.bytes)
}

pub struct Stations<'a> {
    decoder: Decoder<'a>,
    rows: &'a [Row],
}
impl<'a> Stations<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self> {
        let h = Header::ref_from_bytes(bytes.get(..HEADER_SIZE).ok_or(RecordError::Truncated)?)
            .map_err(|_| RecordError::Invalid)?;
        if h.magic != STATION_MAGIC
            || h.version.get() != 1
            || h.root.a.get() != 0
            || h.root.b.get() != 0
        {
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
        let (strings, table) = bytes.split_at(start);
        let rows = <[Row]>::ref_from_bytes(table).map_err(|_| RecordError::Size)?;
        if rows.len() != h.nodes.b.get() as usize {
            return Err(RecordError::Size);
        }
        let decoder = Decoder {
            bytes: strings,
            data_start: HEADER_SIZE,
            nodes: &[],
            depth: 0,
            budget: None,
        };
        let mut previous = "";
        for row in rows {
            let id = decoder.string(row.id)?;
            if id <= previous
                || decoder.string(row.name)?.trim().is_empty()
                || Point::from_bytes(&row.point).is_none()
                || row
                    .harmonics
                    .iter()
                    .any(|h| h.phase_centidegrees() >= 36000)
            {
                return Err(RecordError::Invalid);
            }
            previous = id;
        }
        Ok(Self { decoder, rows })
    }
    pub fn iter(&self) -> impl ExactSizeIterator<Item = Station<'a>> + '_ {
        self.rows.iter().map(|row| self.station(row))
    }
    pub fn get(&self, id: &str) -> Option<Station<'a>> {
        let i = self
            .rows
            .binary_search_by(|row| self.decoder.string(row.id).expect("validated id").cmp(id))
            .ok()?;
        Some(self.station(&self.rows[i]))
    }
    fn station(&self, row: &'a Row) -> Station<'a> {
        Station {
            id: self.decoder.string(row.id).expect("validated id"),
            name: self.decoder.string(row.name).expect("validated name"),
            point: Point::from_bytes(&row.point).expect("validated point"),
            harmonics: &row.harmonics,
        }
    }
}
