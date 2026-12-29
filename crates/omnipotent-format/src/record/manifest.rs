//! The v1 manifest is a standalone record. References are relative to its
//! first byte. Original records end with seven root fields. Extended records
//! append three fields and an OMNIMETA marker; empty extensions retain original
//! bytes. The marker cannot be a valid original root reference (out of bounds).
use super::*;
use crate::v1::{HEADER_BYTES, MANIFEST_LENGTH, MAX_MANIFEST_BYTES};

const FIELDS: usize = 7;
const EXTENSION: &[u8; 8] = b"OMNIMETA";

fn field_count(data: &[u8]) -> usize {
    if data.ends_with(EXTENSION) {
        10
    } else {
        FIELDS
    }
}

fn root(data: &[u8]) -> Result<Ref> {
    let start = data
        .len()
        .checked_sub(if field_count(data) == 10 { 8 } else { 0 })
        .and_then(|n| n.checked_sub(field_count(data) * size_of::<Ref>()))
        .ok_or(RecordError::Truncated)?;
    Ref::new(start, field_count(data))
}

fn decoder<'a>(data: &'a [u8], budget: Option<&'a BudgetCell<usize>>) -> Decoder<'a> {
    Decoder {
        bytes: data,
        data_start: 0,
        nodes: &[],
        depth: 0,
        budget,
    }
}

/// Mounting the search layout must not allocate or expand provenance.
pub(crate) fn validate_root(data: &[u8]) -> Result<()> {
    let d = decoder(data, None);
    let fields = d.fields(root(data)?, field_count(data))?;
    if !valid_collection_id(d.string(fields[0])?)
        || d.string(fields[1])?.trim().is_empty()
        || d.string(fields[3])?.trim().is_empty()
    {
        return Err(RecordError::Invalid);
    }
    Ok(())
}

fn decode(data: &[u8]) -> Result<Manifest> {
    // Reused string references can expand well beyond the size of a page.
    let budget = BudgetCell::new(4 * HEADER_BYTES);
    let d = decoder(data, Some(&budget));
    let fields = d.fields(root(data)?, field_count(data))?;
    let manifest = Manifest {
        id: d.read(fields[0])?,
        title: d.read(fields[1])?,
        description: d.read(fields[2])?,
        kind: d.read(fields[3])?,
        creator: d.read(fields[4])?,
        provenance: d.read(fields[5])?,
        tags: d.read(fields[6])?,
        subjects: if fields.len() == 10 {
            d.read(fields[7])?
        } else {
            Vec::new()
        },
        geography: if fields.len() == 10 {
            d.read(fields[8])?
        } else {
            Vec::new()
        },
        search: if fields.len() == 10 {
            d.read(fields[9])?
        } else {
            None
        },
    };
    if manifest.search.as_ref().is_some_and(|s| !s.valid()) {
        return Err(RecordError::Invalid);
    }
    Ok(manifest)
}

impl Manifest {
    /// Read the complete catalogue record from the first page only. Older
    /// search and resource collections have an all-zero manifest area.
    pub fn read(prefix: &[u8]) -> Result<Option<Self>> {
        let (_, bytes) = v1::page_and_manifest(prefix)?;
        if bytes.is_empty() {
            return Ok(None);
        }
        decode(bytes).map(Some)
    }

    /// Write only the manifest region. Invalid or oversized input leaves the
    /// entire destination unchanged, including any previous manifest.
    pub fn write(&self, prefix: &mut [u8]) -> Result<()> {
        v1::page(prefix)?;
        let mut encoder = Encoder::default();
        let mut fields = vec![
            self.id.encode(&mut encoder)?,
            self.title.encode(&mut encoder)?,
            self.description.encode(&mut encoder)?,
            self.kind.encode(&mut encoder)?,
            self.creator.encode(&mut encoder)?,
            self.provenance.encode(&mut encoder)?,
            self.tags.encode(&mut encoder)?,
        ];
        let extended =
            !self.subjects.is_empty() || !self.geography.is_empty() || self.search.is_some();
        if extended {
            fields.extend([
                self.subjects.encode(&mut encoder)?,
                self.geography.encode(&mut encoder)?,
                self.search.encode(&mut encoder)?,
            ]);
        }
        encoder.records(&fields)?;
        if extended {
            encoder.bytes.extend_from_slice(EXTENSION);
        }
        let bytes = encoder.bytes;
        if bytes.len() > MAX_MANIFEST_BYTES {
            return Err(RecordError::Size);
        }
        validate_root(&bytes)?;
        // Enforce the same expansion limit when writing as when reading.
        decode(&bytes)?;
        prefix[MANIFEST_LENGTH].copy_from_slice(&(bytes.len() as u32).to_le_bytes());
        let dst = &mut prefix[MANIFEST_LENGTH.end..HEADER_BYTES];
        dst[..bytes.len()].copy_from_slice(&bytes);
        dst[bytes.len()..].fill(0);
        Ok(())
    }
}
