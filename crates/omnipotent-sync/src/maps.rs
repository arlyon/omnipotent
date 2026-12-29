//! Read only the directory path and selected tile of a mounted PMTiles v3 archive.
use crate::{
    Error, Result,
    api::MapArchive,
    library::{App, Backend, Mount, ReadAt},
};
use alloc::{vec, vec::Vec};
use omnipotent_format::{
    package::ResourceKind,
    pmtiles::{self, Entry, Header, Section},
    resources,
};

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

// Mount checks payload-relative lengths; the parent independently checks file bounds.
struct Payload<'a, R>(&'a Mount<R>, u64);
impl<R: ReadAt> ReadAt for Payload<'_, R> {
    fn read_at(&self, at: u64, buf: &mut [u8]) -> Result<()> {
        self.0
            .read(self.1.checked_add(at).ok_or(Error::Invalid)?, buf)
    }
}

impl<B: Backend> App<'_, B> {
    fn visit_maps<T>(
        &self,
        mut visit: impl FnMut(
            Mount<Payload<'_, B::Source<'_>>>,
            &'static str,
            &[u8],
            u32,
        ) -> Result<Option<T>>,
    ) -> Result<Option<T>> {
        for parent in self.backend.mounts("omnibin")? {
            let Some(prefix) = parent.resource_prefix()? else {
                continue;
            };
            let directory =
                resources::Directory::parse(&prefix, parent.bytes).map_err(|_| Error::Integrity)?;
            for index in 0..directory.count() {
                let item = directory.item(index).map_err(|_| Error::Integrity)?;
                if item.kind != ResourceKind::Map {
                    continue;
                }
                let format = pmtiles::encoding(item.media_type).ok_or(Error::Unsupported)?;
                let map = Mount {
                    id: if directory.count() == 1 {
                        parent.id.clone()
                    } else {
                        alloc::format!("{}~{}", parent.id, index)
                    },
                    generation: parent.generation,
                    bytes: item.range.end - item.range.start,
                    source: Payload(&parent, item.range.start),
                };
                if let Some(value) = visit(map, format, &prefix, index)? {
                    return Ok(Some(value));
                }
            }
        }
        Ok(None)
    }
    pub(crate) fn maps(&self) -> Result<Vec<MapArchive>> {
        let mut archives = Vec::new();
        self.visit_maps::<()>(|map, format, prefix, index| {
            let h = header(&map, format)?;
            let directory = resources::Directory::parse(prefix, map.source.0.bytes)
                .map_err(|_| Error::Integrity)?;
            let resource = directory.resource(index).map_err(|_| Error::Integrity)?;
            let mut title = resource.title;
            let mut licenses = resource.provenance.licenses;
            if let Some(manifest) =
                omnipotent_format::Manifest::read(prefix).map_err(|_| Error::Integrity)?
            {
                if directory.count() == 1 {
                    title = manifest.title;
                }
                for license in manifest.provenance.licenses {
                    if !licenses.contains(&license) {
                        licenses.push(license);
                    }
                }
            }
            archives.push(MapArchive {
                title,
                licenses,
                terrarium: format == pmtiles::TERRARIUM,
                id: map.id,
                generation: map.generation,
                bounds: h.bounds.degrees(),
                min_zoom: h.min,
                max_zoom: h.max,
            });
            Ok(None)
        })?;
        Ok(archives)
    }
    pub(crate) fn tile(&self, id: &str, generation: u64, z: u8, x: u32, y: u32) -> Result<Tile> {
        let target = pmtiles::tile_id(z, x, y).map_err(|_| Error::NotFound)?;
        self.visit_maps(|map, format, _, _| {
            if map.id != id || map.generation != generation {
                return Ok(None);
            }
            let mime = if format == pmtiles::TERRARIUM {
                WEBP
            } else {
                MIME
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
                        return Ok(Some(Tile {
                            bytes,
                            mime,
                            gzip: h.tile_gzip,
                        }));
                    }
                }
            }
            Err(Error::Integrity)
        })?
        .ok_or(Error::NotFound)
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
