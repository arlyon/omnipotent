//! Read only the directory path and selected tile of a mounted PMTiles v3 archive.
use crate::{
    Error, Result,
    api::MapArchive,
    library::{App, Backend, Mount, ReadAt},
};
use alloc::{vec, vec::Vec};
use omnipotent_format::pmtiles::{self, Entry, Header, Section};

pub(crate) const MIME: &str = "application/vnd.mapbox-vector-tile";
pub(crate) const WEBP: &str = "image/webp";
const MAX_DIRECTORY: usize = 256 * 1024;
const MAX_TILE: usize = 1024 * 1024;

pub(crate) struct Tile {
    pub bytes: Vec<u8>,
    pub gzip: bool,
    pub mime: &'static str,
}

fn header<R: ReadAt>(map: &Mount<R>, format: &str) -> Result<Header> {
    let mut raw = [0; 127];
    map.read(0, &mut raw)?;
    Header::parse_format(&raw, map.bytes, format).map_err(|_| Error::Integrity)
}

fn block<R: ReadAt>(map: &Mount<R>, section: Section, limit: usize) -> Result<Vec<u8>> {
    if section.len > limit as u64 {
        return Err(Error::TooLarge);
    }
    let mut bytes = vec![0; section.len as usize];
    map.read(section.start, &mut bytes)?;
    Ok(bytes)
}

// RFC 1952 single-member directory. Skip optional fields only inside the
// compressed section and cap expansion independently of the claimed size.
fn directory(raw: &[u8]) -> Result<Vec<u8>> {
    if raw.len() < 18 || raw[..3] != [31, 139, 8] || raw[3] & 0xe0 != 0 {
        return Err(Error::Integrity);
    }
    let flags = raw[3];
    let (input, trailer) = raw.split_at(raw.len() - 8);
    let mut at = 10;
    if flags & 4 != 0 {
        let extra = input.get(at..at + 2).ok_or(Error::Integrity)?;
        at += 2 + u16::from_le_bytes([extra[0], extra[1]]) as usize;
    }
    for bit in [8, 16] {
        if flags & bit != 0 {
            at += 1 + input
                .get(at..)
                .and_then(|s| s.iter().position(|&b| b == 0))
                .ok_or(Error::Integrity)?;
        }
    }
    if flags & 2 != 0 {
        let crc = input.get(at..at + 2).ok_or(Error::Integrity)?;
        if crc != &crc32fast::hash(&input[..at]).to_le_bytes()[..2] {
            return Err(Error::Integrity);
        }
        at += 2;
    }
    let data = miniz_oxide::inflate::decompress_to_vec_with_limit(
        input.get(at..).ok_or(Error::Integrity)?,
        MAX_DIRECTORY,
    )
    .map_err(|_| Error::Integrity)?;
    if trailer[..4] != crc32fast::hash(&data).to_le_bytes()
        || trailer[4..] != (data.len() as u32).to_le_bytes()
    {
        return Err(Error::Integrity);
    }
    Ok(data)
}

impl<B: Backend> App<'_, B> {
    pub(crate) fn maps(&self) -> Result<Vec<MapArchive>> {
        let mut archives = Vec::new();
        for format in ["pmtiles-v3", pmtiles::TERRARIUM] {
            for map in self.backend.mounts(format)? {
                let h = header(&map, format)?;
                archives.push(MapArchive {
                    terrarium: format == pmtiles::TERRARIUM,
                    id: map.id,
                    generation: map.generation,
                    bounds: h.bounds.degrees(),
                    min_zoom: h.min,
                    max_zoom: h.max,
                });
            }
        }
        Ok(archives)
    }
    pub(crate) fn tile(&self, id: &str, generation: u64, z: u8, x: u32, y: u32) -> Result<Tile> {
        let target = pmtiles::tile_id(z, x, y).map_err(|_| Error::NotFound)?;
        let matches = |m: &Mount<B::Source<'_>>| m.id == id && m.generation == generation;
        let (map, format, mime) =
            if let Some(map) = self.backend.mounts("pmtiles-v3")?.into_iter().find(matches) {
                (map, "pmtiles-v3", MIME)
            } else {
                let map = self
                    .backend
                    .mounts(pmtiles::TERRARIUM)?
                    .into_iter()
                    .find(matches)
                    .ok_or(Error::NotFound)?;
                (map, pmtiles::TERRARIUM, WEBP)
            };
        let h = header(&map, format)?;
        if !(h.min..=h.max).contains(&z) {
            return Err(Error::NotFound);
        }
        let mut section = h.root;
        for _ in 0..4 {
            let raw = block(&map, section, MAX_DIRECTORY)?;
            let bytes = if h.directory_gzip {
                directory(&raw)?
            } else {
                raw
            };
            match pmtiles::lookup(&h, &bytes, target).map_err(|_| Error::Integrity)? {
                None => return Err(Error::NotFound),
                Some(Entry::Directory(next)) => section = next,
                Some(Entry::Tile(tile)) => {
                    let bytes = block(&map, tile, MAX_TILE)?;
                    if mime == WEBP && !terrarium_tile(&bytes) {
                        return Err(Error::Integrity);
                    }
                    return Ok(Tile {
                        bytes,
                        mime,
                        gzip: h.tile_gzip,
                    });
                }
            }
        }
        Err(Error::Integrity)
    }
}

// Lossless VP8L stores width and height minus one in two 14-bit fields.
fn terrarium_tile(bytes: &[u8]) -> bool {
    bytes.len() >= 25
        && &bytes[..4] == b"RIFF"
        && &bytes[8..16] == b"WEBPVP8L"
        && bytes[20] == 0x2f
        && u32::from_le_bytes([bytes[21], bytes[22], bytes[23], bytes[24]]) & 0x0fff_ffff
            == (511 | 511 << 14)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn gzip_directory_rejects_corruption_and_truncation() {
        let data = [1, 0, 1, 1, 1];
        let mut raw = vec![31, 139, 8, 8, 0, 0, 0, 0, 0, 3, b'x', 0];
        raw.extend(miniz_oxide::deflate::compress_to_vec(&data, 1));
        raw.extend(crc32fast::hash(&data).to_le_bytes());
        raw.extend(5u32.to_le_bytes());
        assert_eq!(directory(&raw).unwrap(), data);
        for end in 0..raw.len() {
            assert!(directory(&raw[..end]).is_err());
        }
        let crc = raw.len() - 8;
        raw[crc] ^= 1;
        assert!(directory(&raw).is_err());
    }
}
