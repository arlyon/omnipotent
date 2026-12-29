//! Read-only migration of pre-descriptive-search local state. Historical
//! signatures authenticate rollback floors, never current offers or sharing.
use crate::{CollectionSummary, Error, Hash, Release, Result, decode, hex, inventory::Proof};
use alloc::{string::String, vec::Vec};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Deserializer, Serialize};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Historical {
    id: String,
    generation: u64,
    bytes: u64,
    sha256: String,
    format: String,
    #[serde(deserialize_with = "required_nullable")]
    model_tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    summary: Option<CollectionSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    proof: Option<Proof>,
}

fn required_nullable<'de, D: Deserializer<'de>>(
    d: D,
) -> core::result::Result<Option<String>, D::Error> {
    Option::deserialize(d)
}

impl Historical {
    fn installed(self) -> Result<Release> {
        if let Some(tag) = self.model_tag {
            decode::<8>(&tag)?;
        }
        let release = Release {
            id: self.id,
            generation: self.generation,
            bytes: self.bytes,
            sha256: self.sha256,
            format: self.format,
            summary: self.summary,
            proof: None,
        };
        release.validate()?;
        Ok(release)
    }
}

// Only attached to persisted installations, not Release or signed wire data.
pub(crate) fn installed<'de, D: Deserializer<'de>>(
    d: D,
) -> core::result::Result<Release, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Stored {
        Current(Release),
        Old(Historical),
    }
    match Stored::deserialize(d)? {
        Stored::Current(r) => Ok(r),
        Stored::Old(r) => r.installed().map_err(serde::de::Error::custom),
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OldIndex {
    version: u8,
    publisher: String,
    sequence: u64,
    collections: Vec<Historical>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    index: OldIndex,
    signature: String,
}

/// Only pre-migration inline caches use this path. Their releases are never
/// converted into a Verified index or returned to collection selection.
pub fn check_floor(bytes: &[u8], pin: &Hash, next: &crate::Verified) -> Result<()> {
    if bytes.len() > crate::MAX_INDEX {
        return Err(Error::TooLarge);
    }
    let old: Envelope = serde_json::from_slice(bytes).map_err(|_| Error::Invalid)?;
    if old.index.publisher != hex(pin)
        || next.publisher != old.index.publisher
        || old.index.version != crate::VERSION
        || old.index.sequence == 0
    {
        return Err(Error::Invalid);
    }
    let mut message = b"omnipotent-index-v1\n".to_vec();
    message.extend(serde_json::to_vec(&old.index).map_err(|_| Error::Invalid)?);
    verify(pin, &message, &old.signature)?;
    if next.sequence <= old.index.sequence {
        return Err(Error::Rollback);
    }
    for row in old.index.collections {
        let issuer = row
            .proof
            .as_ref()
            .map_or(&old.index.publisher, |p| &p.publisher);
        for current in &next.collections {
            if current.id == row.id
                && current.issuer(&next.publisher) == issuer
                && current.generation <= row.generation
            {
                return Err(Error::Rollback);
            }
        }
    }
    Ok(())
}

fn verify(pin: &Hash, message: &[u8], signature: &str) -> Result<()> {
    VerifyingKey::from_bytes(pin)
        .map_err(|_| Error::Signature)?
        .verify_strict(message, &Signature::from_bytes(&decode(signature)?))
        .map_err(|_| Error::Signature)
}

/// Authenticate an archived proof without reusing its permission on new bytes.
pub fn proof_floor(bytes: &[u8]) -> Result<(String, String, u64)> {
    let mut old: Historical = serde_json::from_slice(bytes).map_err(|_| Error::Invalid)?;
    let proof = old.proof.take().ok_or(Error::Signature)?;
    let pin = decode::<32>(&proof.publisher)?;
    let mut message = b"omnipotent-release-v1\n".to_vec();
    message.extend(pin);
    message.push(u8::from(proof.redistributable));
    message.extend(serde_json::to_vec(&old).map_err(|_| Error::Invalid)?);
    verify(&pin, &message, &proof.signature)?;
    Ok((proof.publisher, old.id, old.generation))
}
