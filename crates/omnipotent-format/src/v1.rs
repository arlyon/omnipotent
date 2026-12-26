//! OMNIBIN v1, little endian. The first 4 KiB page holds the magic, search
//! fields (8..48), resource directory descriptor (48..64), manifest byte count
//! (64..68) and optional binary manifest. Unused bytes are zero.
//! Search collections follow the page with a PQ8I search prefix,
//! (document, first, count) triples, u64 frame boundaries,
//! independent Zstd frames, (node, start, end) triples and the shared dictionary.
//! All positions are absolute u64 file offsets, even on a 32-bit reader.
mod address;
use crate::{DocumentId, RecordError, bundle::Directory, package::PassageRef};
use core::ops::Range;

pub const MAGIC: [u8; 8] = *b"OMNIBIN\x01";
// Keep the original page alignment of every search read.
pub const HEADER_BYTES: usize = 4096;
/// The envelope and the largest supported inner search directory (256 clusters).
pub const DIRECTORY_PREFIX_BYTES: usize = HEADER_BYTES + 2112;
pub const ENTRY_BYTES: usize = 12;
pub const MAX_DICT: u32 = 1 << 20;

pub(crate) const RESOURCE_FIELDS: Range<usize> = 48..64;
pub(crate) const MANIFEST_LENGTH: Range<usize> = 64..68;
pub const MAX_MANIFEST_BYTES: usize = HEADER_BYTES - MANIFEST_LENGTH.end;

pub(crate) fn page(bytes: &[u8]) -> Result<&[u8; HEADER_BYTES], RecordError> {
    page_and_manifest(bytes).map(|(page, _)| page)
}

pub(crate) fn page_and_manifest(bytes: &[u8]) -> Result<(&[u8; HEADER_BYTES], &[u8]), RecordError> {
    let h = bytes
        .first_chunk::<HEADER_BYTES>()
        .ok_or(RecordError::Truncated)?;
    if h[..8] != MAGIC {
        return Err(RecordError::Version);
    }
    let len = u32::from_le_bytes(h[MANIFEST_LENGTH].try_into().unwrap()) as usize;
    let (data, padding) = h[MANIFEST_LENGTH.end..]
        .split_at_checked(len)
        .ok_or(RecordError::Size)?;
    if padding.iter().any(|&b| b != 0) {
        return Err(RecordError::Invalid);
    }
    if !data.is_empty() {
        crate::record::manifest::validate_root(data)?;
    }
    Ok((h, data))
}

#[derive(Clone, Copy, Debug)]
pub struct Header {
    pub spans: u32,
    pub dictionary_bytes: u32,
    pub dictionary_sha256: [u8; 32],
}

impl Header {
    pub fn encode(self) -> [u8; HEADER_BYTES] {
        let mut bytes = [0; HEADER_BYTES];
        bytes[..8].copy_from_slice(&MAGIC);
        bytes[8..12].copy_from_slice(&self.spans.to_le_bytes());
        bytes[12..16].copy_from_slice(&self.dictionary_bytes.to_le_bytes());
        bytes[16..48].copy_from_slice(&self.dictionary_sha256);
        bytes
    }
    pub fn parse(bytes: &[u8]) -> Result<Self, RecordError> {
        let h = page(bytes)?;
        if h[RESOURCE_FIELDS].iter().any(|b| *b != 0) {
            return Err(RecordError::Invalid);
        }
        let dictionary_bytes = u32::from_le_bytes(h[12..16].try_into().unwrap());
        if !(1..=MAX_DICT).contains(&dictionary_bytes) {
            return Err(RecordError::Size);
        }
        Ok(Self {
            spans: u32::from_le_bytes(h[8..12].try_into().unwrap()),
            dictionary_bytes,
            dictionary_sha256: h[16..48].try_into().unwrap(),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Group {
    pub document: DocumentId,
    pub first: u32,
    pub count: u32,
}
impl Group {
    pub fn encode(self) -> [u8; ENTRY_BYTES] {
        let mut bytes = [0; ENTRY_BYTES];
        bytes[..4].copy_from_slice(&self.document.0.to_le_bytes());
        bytes[4..8].copy_from_slice(&self.first.to_le_bytes());
        bytes[8..].copy_from_slice(&self.count.to_le_bytes());
        bytes
    }
    pub fn span(self, bytes: &[u8; ENTRY_BYTES]) -> Result<PassageRef, RecordError> {
        let mut raw = [0; 16];
        raw[..4].copy_from_slice(&self.document.0.to_le_bytes());
        raw[4..].copy_from_slice(bytes);
        PassageRef::parse(&raw).copied()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    header: Header,
    rows: u32,
    docs: u32,
    groups: u64,
    offsets: u64,
    frames: u64,
    spans: u64,
    dictionary: u64,
}
/// Disjoint physical byte counts, derived from the validated section boundaries.
#[derive(Debug, Clone, Copy, serde::Serialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct SectionBytes {
    pub records: u64,
    pub routing: u64,
    pub codebooks: u64,
    pub codes: u64,
    pub vectors: u64,
    pub norms: u64,
    pub mappings: u64,
    pub directory: u64,
    pub dictionary: u64,
}

impl Layout {
    /// Inspect a search collection without reading the frames or loading Zstd.
    pub fn inspect(prefix: &[u8], len: u64) -> Result<(Self, SectionBytes), RecordError> {
        let (layout, dir) = Self::parse_directory(prefix, len)?;
        let sections = SectionBytes {
            records: layout.spans - layout.frames,
            routing: dir.books_offset() as u64,
            codebooks: (dir.codes_offset() - dir.books_offset()) as u64,
            codes: dir.vectors_offset() - dir.codes_offset() as u64,
            vectors: dir.norms_offset() - dir.vectors_offset(),
            norms: dir.index_end() - dir.norms_offset(),
            mappings: (layout.offsets - layout.groups) + (layout.dictionary - layout.spans),
            directory: HEADER_BYTES as u64 + (layout.frames - layout.offsets),
            dictionary: len - layout.dictionary,
        };
        Ok((layout, sections))
    }

    /// Only the envelope and inner search directory are required to mount.
    pub fn parse(prefix: &[u8], len: u64) -> Result<Self, RecordError> {
        Self::parse_directory(prefix, len).map(|(layout, _)| layout)
    }
    fn parse_directory(prefix: &[u8], len: u64) -> Result<(Self, Directory<'_>), RecordError> {
        let header = Header::parse(prefix)?;
        let dir = Directory::parse(&prefix[HEADER_BYTES..])?;
        let rows = u32::try_from(dir.rows).map_err(|_| RecordError::Size)?;
        let docs = dir.header.article_count();
        if header.spans < rows || (rows == 0 && header.spans != 0) || (rows != 0 && docs == 0) {
            return Err(RecordError::Invalid);
        }
        // Row/document counts are u32; the only unbounded operand is file length.
        let groups = HEADER_BYTES as u64 + dir.index_end();
        let offsets = groups + u64::from(rows) * 12;
        let frames = offsets + (u64::from(docs) + 1) * 8;
        let dictionary = len
            .checked_sub(u64::from(header.dictionary_bytes))
            .ok_or(RecordError::Size)?;
        let spans = dictionary
            .checked_sub(u64::from(header.spans) * 12)
            .ok_or(RecordError::Size)?;
        if spans < frames + u64::from(docs) || (docs == 0 && frames != spans) {
            return Err(RecordError::Size);
        }
        Ok((
            Self {
                header,
                rows,
                docs,
                groups,
                offsets,
                frames,
                spans,
                dictionary,
            },
            dir,
        ))
    }
    pub fn header(&self) -> Header {
        self.header
    }
    pub fn search(&self) -> Range<u64> {
        HEADER_BYTES as u64..self.groups
    }
    pub fn rows(&self) -> u32 {
        self.rows
    }
    pub fn articles(&self) -> u32 {
        self.docs
    }
    pub fn dictionary(&self) -> Range<u64> {
        self.dictionary..self.dictionary + u64::from(self.header.dictionary_bytes)
    }
    pub fn group_offset(&self, row: u32) -> Result<u64, RecordError> {
        if row >= self.rows {
            return Err(RecordError::Invalid);
        }
        Ok(self.groups + 12 * u64::from(row))
    }
    pub fn group(&self, bytes: &[u8; ENTRY_BYTES]) -> Result<(Group, Range<u64>), RecordError> {
        let document = DocumentId(u32::from_le_bytes(bytes[..4].try_into().unwrap()));
        let first = u32::from_le_bytes(bytes[4..8].try_into().unwrap());
        let count = u32::from_le_bytes(bytes[8..].try_into().unwrap());
        let (start, end) = address::spans(self.spans, self.dictionary, first, count)
            .ok_or(RecordError::Invalid)?;
        if document.0 >= self.docs {
            return Err(RecordError::Invalid);
        }
        Ok((
            Group {
                document,
                first,
                count,
            },
            start..end,
        ))
    }
    pub fn pair_offset(&self, id: DocumentId) -> Result<u64, RecordError> {
        if id.0 >= self.docs {
            return Err(RecordError::Invalid);
        }
        Ok(self.offsets + 8 * u64::from(id.0))
    }
    pub fn frame(&self, id: DocumentId, pair: &[u8; 16]) -> Result<Range<u64>, RecordError> {
        let start = u64::from_le_bytes(pair[..8].try_into().unwrap());
        let stop = u64::from_le_bytes(pair[8..].try_into().unwrap());
        let (lo, hi) = address::frame(self.frames, self.spans, id.0, self.docs, start, stop)
            .ok_or(RecordError::Invalid)?;
        Ok(lo..hi)
    }
}
