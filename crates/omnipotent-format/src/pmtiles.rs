//! Native PMTiles v3 archive offsets. Decompression belongs to the caller.
/// Native payload types inside a signed OMNIBIN resource directory.
pub const VECTOR_MEDIA: &str = "application/vnd.pmtiles";
pub const TERRAIN_MEDIA: &str = "application/vnd.pmtiles;encoding=terrarium";

pub fn encoding(media: &str) -> Option<&'static str> {
    match media {
        VECTOR_MEDIA => Some("pmtiles-v3"),
        TERRAIN_MEDIA => Some(TERRARIUM),
        _ => None,
    }
}

/// Emit metadata only. The archive follows verbatim, including native attribution.
pub fn wrap(
    id: &str,
    header: &[u8],
    length: u64,
    terrain: bool,
) -> Result<alloc::vec::Vec<u8>, crate::RecordError> {
    use crate::{
        LocalId, Provenance, ResourceId, ResourceKey, SourceId,
        package::{ObjectRef, Resource, ResourceKind},
        resources,
    };
    let media = if terrain { TERRAIN_MEDIA } else { VECTOR_MEDIA };
    Header::parse_format(header, length, encoding(media).ok_or(Invalid)?)?;
    let mut prefix = resources::encode_directory(&[Resource {
        id: ResourceId {
            source: SourceId::new("pmtiles").map_err(|_| Invalid)?,
            key: ResourceKey::new(id).map_err(|_| Invalid)?,
        },
        title: id.into(),
        kind: ResourceKind::Map,
        media_type: media.into(),
        provenance: Provenance::default(),
        payload: ObjectRef {
            object: LocalId::new(id).map_err(|_| Invalid)?,
            length,
        },
    }])?;
    crate::Manifest {
        id: id.into(),
        title: id.into(),
        description: None,
        kind: "map".into(),
        creator: None,
        provenance: Provenance::default(),
        tags: alloc::vec![encoding(media).ok_or(Invalid)?.into()],
        subjects: Default::default(),
        geography: Default::default(),
        search: None,
    }
    .write(&mut prefix)?;
    Ok(prefix)
}

/// Encoding for 512px lossless WebP DEMs with Terrarium RGB encoding.
/// A WebP tile type alone cannot distinguish elevation from imagery.
pub const TERRARIUM: &str = "pmtiles-v3-terrarium";
use crate::{
    RecordError,
    geo::{Bounds, hilbert},
};
use RecordError::Invalid;

#[derive(Clone, Copy, Debug)]
pub struct Section {
    pub start: u64,
    pub len: u64,
}
impl Section {
    pub fn block(self, offset: u64, len: u64) -> Result<Self, RecordError> {
        if len == 0 || offset.checked_add(len).ok_or(Invalid)? > self.len {
            return Err(Invalid);
        }
        Ok(Self {
            start: self.start.checked_add(offset).ok_or(Invalid)?,
            len,
        })
    }
}
#[derive(Clone, Copy, Debug)]
pub struct Header {
    pub bounds: Bounds,
    pub min: u8,
    pub max: u8,
    pub root: Section,
    pub leaves: Section,
    pub tiles: Section,
    pub directory_gzip: bool,
    pub tile_gzip: bool,
}
impl Header {
    pub fn parse(raw: &[u8], size: u64) -> Result<Self, RecordError> {
        Self::parse_format(raw, size, "pmtiles-v3")
    }
    pub fn parse_format(raw: &[u8], size: u64, format: &str) -> Result<Self, RecordError> {
        let tile_type = match format {
            "pmtiles-v3" => 1,
            TERRARIUM => 4,
            _ => return Err(Invalid),
        };
        if raw.len() < 127
            || &raw[..8] != b"PMTiles\x03"
            || raw[99] != tile_type
            || (format == TERRARIUM && raw[98] != 1)
            || !matches!(raw[97], 1 | 2)
            || !matches!(raw[98], 1 | 2)
            || raw[100] > raw[101]
            || raw[101] > 31
        {
            return Err(Invalid);
        }
        let mut sections = [Section { start: 0, len: 0 }; 4];
        for (s, b) in sections.iter_mut().zip(raw[8..72].chunks_exact(16)) {
            s.start = u64::from_le_bytes(b[..8].try_into().unwrap());
            s.len = u64::from_le_bytes(b[8..].try_into().unwrap());
            if s.len > 0 && (s.start < 127 || s.start.checked_add(s.len).ok_or(Invalid)? > size) {
                return Err(Invalid);
            }
        }
        let [root, _, leaves, tiles] = sections;
        sections.sort_unstable_by_key(|s| s.start);
        let mut end = 127;
        for s in sections.iter().filter(|s| s.len != 0) {
            if s.start < end {
                return Err(Invalid);
            }
            end = s.start + s.len;
        }
        if root.len == 0 || tiles.len == 0 || root.start + root.len > 16384 {
            return Err(Invalid);
        }
        Ok(Self {
            bounds: Bounds::from_bytes(&raw[102..118]).ok_or(Invalid)?,
            min: raw[100],
            max: raw[101],
            root,
            leaves,
            tiles,
            directory_gzip: raw[97] == 2,
            tile_gzip: raw[98] == 2,
        })
    }
}

pub fn tile_id(z: u8, x: u32, y: u32) -> Result<u64, RecordError> {
    if z > 31 || x >= 1 << z || y >= 1 << z {
        return Err(Invalid);
    }
    Ok(((1u64 << (2 * z)) - 1) / 3 + hilbert(x, y, z))
}
fn varint(data: &mut &[u8]) -> Result<u64, RecordError> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let (&b, rest) = data.split_first().ok_or(Invalid)?;
        *data = rest;
        if shift == 63 && b > 1 {
            return Err(Invalid);
        }
        value |= u64::from(b & 127) << shift;
        if b < 128 {
            return Ok(value);
        }
    }
    Err(Invalid)
}
#[derive(Debug, Clone, Copy)]
pub enum Entry {
    Tile(Section),
    Directory(Section),
}
/// Traverse columnar varints without allocating arrays for the entire directory.
pub fn lookup(header: &Header, mut data: &[u8], target: u64) -> Result<Option<Entry>, RecordError> {
    let n = usize::try_from(varint(&mut data)?).map_err(|_| Invalid)?;
    if n == 0 || n > data.len() / 4 {
        return Err(Invalid);
    }
    let mut id = 0u64;
    let mut matched = None;
    for i in 0..n {
        let delta = varint(&mut data)?;
        if i > 0 && delta == 0 {
            return Err(Invalid);
        }
        id = id.checked_add(delta).ok_or(Invalid)?;
        if id <= target {
            matched = Some((i, id));
        }
    }
    let mut runs = data;
    for _ in 0..n {
        varint(&mut data)?;
    }
    let mut lengths = data;
    for _ in 0..n {
        varint(&mut data)?;
    }
    let mut end = 0;
    let mut hit = None;
    for i in 0..n {
        let len = varint(&mut lengths)?;
        let encoded = varint(&mut data)?;
        if len == 0 || (encoded == 0 && i == 0) {
            return Err(Invalid);
        }
        let offset = if encoded == 0 { end } else { encoded - 1 };
        end = offset.checked_add(len).ok_or(Invalid)?;
        let run = varint(&mut runs)?;
        let entry = if run == 0 {
            Entry::Directory(header.leaves.block(offset, len)?)
        } else {
            Entry::Tile(header.tiles.block(offset, len)?)
        };
        if matched.is_some_and(|(j, start)| j == i && (run == 0 || target - start < run)) {
            hit = Some(entry);
        }
    }
    if !data.is_empty() {
        return Err(Invalid);
    }
    Ok(hit)
}
