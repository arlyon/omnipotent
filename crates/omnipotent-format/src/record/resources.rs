//! OMNIBIN v1 resource directory followed by contiguous, unmodified payloads.
//! Bytes 48..64: directory length (including the 4 KiB page), entry count,
//! total file length. The directory ends with 16-byte
//! (metadata reference, absolute end offset) pairs in payload order. Metadata
//! uses the same wire codec as article records. No search model is implied.
use super::*;
use core::ops::Range;
use package::{Resource, ResourceKind};
use zerocopy::byteorder::little_endian::U64;

use crate::v1::{HEADER_BYTES, RESOURCE_FIELDS};

#[repr(C)]
#[derive(FromBytes, IntoBytes, KnownLayout, Immutable, Unaligned)]
struct Descriptor {
    length: U32,
    count: U32,
    total: U64,
}

#[repr(C)]
#[derive(FromBytes, IntoBytes, KnownLayout, Immutable, Unaligned)]
struct Entry {
    metadata: Ref,
    end: U64,
}

/// Emit just the prefix; append each object's declared number of bytes in
/// input order. This also supports streaming payloads larger than address space.
pub fn encode_directory(resources: &[Resource]) -> Result<Vec<u8>> {
    if resources.is_empty() {
        return Err(RecordError::Invalid);
    }
    let mut e = Encoder {
        bytes: vec![0; HEADER_BYTES],
        ..Encoder::default()
    };
    e.bytes[..8].copy_from_slice(&v1::MAGIC);
    let mut ids = BTreeSet::new();
    let mut objects = BTreeSet::new();
    let mut refs = Vec::new();
    for resource in resources {
        if !resource.is_valid()
            || !ids.insert(&resource.id)
            || !objects.insert(&resource.payload.object)
        {
            return Err(RecordError::Invalid);
        }
        refs.push(resource.encode(&mut e)?);
    }
    let table_size = refs
        .len()
        .checked_mul(size_of::<Entry>())
        .ok_or(RecordError::Size)?;
    let length = e
        .bytes
        .len()
        .checked_add(table_size)
        .ok_or(RecordError::Size)?;
    let mut end = length as u64;
    for (metadata, resource) in refs.into_iter().zip(resources) {
        end = end
            .checked_add(resource.payload.length)
            .ok_or(RecordError::Size)?;
        e.bytes(
            Entry {
                metadata,
                end: U64::new(end),
            }
            .as_bytes(),
        )?;
    }
    let descriptor = Descriptor {
        length: U32::new(length as u32),
        count: U32::new(resources.len() as u32),
        total: U64::new(end),
    };
    e.bytes[RESOURCE_FIELDS].copy_from_slice(descriptor.as_bytes());
    Ok(e.bytes)
}

fn descriptor(bytes: &[u8], total: u64) -> Result<&Descriptor> {
    let page = v1::page(bytes)?;
    if page[8..RESOURCE_FIELDS.start].iter().any(|b| *b != 0) {
        return Err(RecordError::Invalid);
    }
    let h = Descriptor::ref_from_bytes(&page[RESOURCE_FIELDS]).map_err(|_| RecordError::Invalid)?;
    let length = h.length.get() as usize;
    if h.total.get() != total
        || length as u64 > total
        || length > package::MAX_RECORD_BYTES
        || h.count.get() == 0
        || HEADER_BYTES as u64 + u64::from(h.count.get()) * size_of::<Entry>() as u64
            > length as u64
    {
        return Err(RecordError::Size);
    }
    Ok(h)
}

/// Length of the resource prefix, including the shared OMNIBIN page.
pub fn directory_bytes(prefix: &[u8], total: u64) -> Result<usize> {
    Ok(descriptor(prefix, total)?.length.get() as usize)
}

pub struct Directory<'a> {
    decoder: Decoder<'a>,
    entries: &'a [Entry],
    start: u64,
}

pub struct Item<'a> {
    pub id: (&'a str, &'a str),
    pub kind: ResourceKind,
    pub title: &'a str,
    pub media_type: &'a str,
    pub object: &'a str,
    pub range: Range<u64>,
}

impl<'a> Directory<'a> {
    /// Mount only the directory, never materializing the payloads. Validate
    /// metadata once at ingestion with `validate`; individual reads stay lazy.
    pub fn parse(prefix: &'a [u8], total: u64) -> Result<Self> {
        let h = descriptor(prefix, total)?;
        let length = h.length.get() as usize;
        let bytes = prefix.get(..length).ok_or(RecordError::Truncated)?;
        let (metadata, table) =
            bytes.split_at(length - h.count.get() as usize * size_of::<Entry>());
        let entries = <[Entry]>::ref_from_bytes(table).map_err(|_| RecordError::Invalid)?;
        let mut end = length as u64;
        for entry in entries {
            if entry.end.get() < end {
                return Err(RecordError::Invalid);
            }
            end = entry.end.get();
        }
        if end != total {
            return Err(RecordError::Size);
        }
        Ok(Self {
            decoder: Decoder {
                bytes: metadata,
                data_start: HEADER_BYTES,
                nodes: &[],
                depth: 0,
                budget: None,
            },
            entries,
            start: length as u64,
        })
    }

    pub fn count(&self) -> u32 {
        self.entries.len() as u32
    }

    /// Borrow the common fields without reconstructing provenance or allocating.
    pub fn item(&self, index: u32) -> Result<Item<'a>> {
        let i = index as usize;
        let entry = self.entries.get(i).ok_or(RecordError::Invalid)?;
        let start = if i == 0 {
            self.start
        } else {
            self.entries[i - 1].end.get()
        };
        let range = start..entry.end.get();
        let d = self.decoder;
        let f = d.fields(entry.metadata, 6)?;
        let id = d.fields(f[0], 2)?;
        let payload = d.fields(f[5], 2)?;
        if d.read::<u64>(payload[1])? != range.end - range.start {
            return Err(RecordError::Size);
        }
        let item = Item {
            id: (d.string(id[0])?, d.string(id[1])?),
            kind: d.read(f[1])?,
            title: d.string(f[2])?,
            media_type: d.string(f[3])?,
            object: d.string(payload[0])?,
            range,
        };
        if !SourceId::valid(item.id.0)
            || item.id.1.is_empty()
            || item.object.is_empty()
            || !item.kind.accepts(item.title, item.media_type)
        {
            return Err(RecordError::Invalid);
        }
        Ok(item)
    }

    pub fn resource(&self, index: u32) -> Result<Resource> {
        self.item(index)?;
        let budget = BudgetCell::new(package::MAX_RECORD_BYTES * 4);
        Decoder {
            budget: Some(&budget),
            ..self.decoder
        }
        .read(self.entries[index as usize].metadata)
    }

    /// Host-side validation of identities, object references and provenance.
    pub fn validate(&self) -> Result<()> {
        let mut ids = BTreeSet::new();
        let mut objects = BTreeSet::new();
        let budget = BudgetCell::new(package::MAX_RECORD_BYTES * 4);
        let d = Decoder {
            budget: Some(&budget),
            ..self.decoder
        };
        for (i, entry) in self.entries.iter().enumerate() {
            let item = self.item(i as u32)?;
            if !ids.insert(item.id) || !objects.insert(item.object) {
                return Err(RecordError::Invalid);
            }
            d.read::<Resource>(entry.metadata)?;
        }
        Ok(())
    }
}

/// Full ingestion check. Native formats remain opaque; typed records are
/// parsed by their own codecs rather than treated as article data.
pub fn validate(file: &[u8]) -> Result<()> {
    Manifest::read(file)?;
    let directory = Directory::parse(file, file.len() as u64)?;
    directory.validate()?;
    for i in 0..directory.count() {
        let item = directory.item(i)?;
        let bytes = item.payload(file)?;
        match item.kind {
            ResourceKind::Article => {
                let article = Record::parse(bytes)?;
                if article.resource_id()? != item.id {
                    return Err(RecordError::Invalid);
                }
            }
            ResourceKind::TideStations => {
                stations::Stations::parse(bytes)?;
            }
            ResourceKind::Publication
            | ResourceKind::Media
            | ResourceKind::Map
            | ResourceKind::Data => {}
        }
    }
    Ok(())
}

impl Item<'_> {
    pub fn payload<'b>(&self, file: &'b [u8]) -> Result<&'b [u8]> {
        let start = usize::try_from(self.range.start).map_err(|_| RecordError::Size)?;
        let end = usize::try_from(self.range.end).map_err(|_| RecordError::Size)?;
        file.get(start..end).ok_or(RecordError::Truncated)
    }
}
