//! The v1 manifest is a standalone record. References are relative to its
//! first byte, and the seven root fields occupy the end of the record.
use super::*;
use crate::v1::{HEADER_BYTES, MANIFEST_LENGTH, MAX_MANIFEST_BYTES};

const FIELDS: usize = 7;

fn root(data: &[u8]) -> Result<Ref> {
    let start = data
        .len()
        .checked_sub(FIELDS * size_of::<Ref>())
        .ok_or(RecordError::Truncated)?;
    Ref::new(start, FIELDS)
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
    let fields = d.fields(root(data)?, FIELDS)?;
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
    decoder(data, Some(&budget)).read(root(data)?)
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
        self.encode(&mut encoder)?;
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
