//! Flat HTTP inventory wire contract. Transport, signing keys and durable rollback
//! floors belong to the caller. All hex is lowercase; JSON field order below is
//! canonical for signing (input JSON whitespace and key order are insignificant).
//!
//! An inventory authenticates a distributor's availability claim, not possession
//! of an object or trust in its publishers. Only `SignedRelease::verify` and
//! `VerifiedInventory::verify_release` establish an explicit publisher pin.
use alloc::{string::String, vec::Vec};
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};

use crate::{Error, Hash, MAX_COLLECTIONS, MAX_INDEX, Release, Result, VERSION, decode, hex};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct ReleaseStatement {
    pub version: u8,
    pub publisher: String,
    pub release: Release,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SignedRelease {
    pub statement: ReleaseStatement,
    pub signature: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Inventory {
    pub version: u8,
    pub distributor: String,
    pub sequence: u64,
    pub statements: Vec<SignedRelease>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct SignedInventory {
    pub inventory: Inventory,
    pub signature: String,
}

// Bound raw strings before serialization too: escaping can expand each byte by
// at most six, so even caller-constructed values cannot cause unbounded scratch
// allocation. The final encoded message/envelope is limited to MAX_INDEX.
fn release_size(release: &Release) -> Result<()> {
    let strings = [
        release.id.as_str(),
        release.sha256.as_str(),
        release.format.as_str(),
        release.model_tag.as_deref().unwrap_or(""),
        release.summary.as_ref().map_or("", |s| s.title.as_str()),
        release.summary.as_ref().map_or("", |s| s.kind.as_str()),
    ];
    let mut size = 0usize;
    for s in strings {
        size = size.checked_add(s.len()).ok_or(Error::TooLarge)?;
        if size > MAX_INDEX {
            return Err(Error::TooLarge);
        }
    }
    Ok(())
}

fn encoded(value: &impl Serialize) -> Result<Vec<u8>> {
    let bytes = serde_json::to_vec(value).map_err(|_| Error::Invalid)?;
    if bytes.len() > MAX_INDEX {
        return Err(Error::TooLarge);
    }
    Ok(bytes)
}

fn message(domain: &[u8], value: &impl Serialize) -> Result<Vec<u8>> {
    let mut bytes = encoded(value)?;
    if bytes.len() + domain.len() > MAX_INDEX {
        return Err(Error::TooLarge);
    }
    bytes.splice(..0, domain.iter().copied());
    Ok(bytes)
}

fn verify_signature(message: &[u8], signature: &str, pin: &Hash) -> Result<()> {
    let signature = Signature::from_bytes(&decode(signature)?);
    VerifyingKey::from_bytes(pin)
        .map_err(|_| Error::Signature)?
        .verify_strict(message, &signature)
        .map_err(|_| Error::Signature)
}

fn parse<T: serde::de::DeserializeOwned>(bytes: &[u8]) -> Result<T> {
    if bytes.len() > MAX_INDEX {
        return Err(Error::TooLarge);
    }
    serde_json::from_slice(bytes).map_err(|_| Error::Invalid)
}

impl ReleaseStatement {
    fn validate(&self) -> Result<()> {
        if self.version != VERSION {
            return Err(Error::Invalid);
        }
        decode::<32>(&self.publisher)?;
        release_size(&self.release)?;
        self.release.validate()?;
        if self.release.format != "omnibin" {
            return Err(Error::Unsupported);
        }
        if self.release.bytes < omnipotent_format::v1::HEADER_BYTES as u64 {
            return Err(Error::Invalid);
        }
        Ok(())
    }

    /// Pass these bytes to the existing external Ed25519 signer, unchanged.
    pub fn message(&self) -> Result<Vec<u8>> {
        self.validate()?;
        message(b"omnipotent-release-v1\n", self)
    }
}

/// Original publisher authenticated against an explicit caller-supplied pin.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedRelease(ReleaseStatement);
impl core::ops::Deref for VerifiedRelease {
    type Target = ReleaseStatement;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl VerifiedRelease {
    /// Caller retains the highest accepted statement per (publisher, id), even
    /// when it disappears from inventories. Equal generation must be identical;
    /// lower generation is rollback. No hidden in-memory or persistence policy.
    pub fn check_successor(&self, next: &Self) -> Result<()> {
        if self.publisher != next.publisher || self.release.id != next.release.id {
            return Err(Error::Conflict);
        }
        if next.release.generation < self.release.generation {
            return Err(Error::Rollback);
        }
        if next.release.generation == self.release.generation && self != next {
            return Err(Error::Conflict);
        }
        Ok(())
    }
}
impl SignedRelease {
    fn authenticate(&self, pin: &Hash) -> Result<()> {
        if self.statement.publisher != hex(pin) {
            return Err(Error::Signature);
        }
        verify_signature(&self.statement.message()?, &self.signature, pin)
    }

    pub fn verify(bytes: &[u8], publisher_pin: &Hash) -> Result<VerifiedRelease> {
        let signed: Self = parse(bytes)?;
        signed.authenticate(publisher_pin)?;
        Ok(VerifiedRelease(signed.statement))
    }

    /// Bounded HTTP JSON envelope; attach the externally generated signature first.
    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        self.statement.validate()?;
        decode::<64>(&self.signature)?;
        encoded(self)
    }
}

impl Inventory {
    /// Input order is signed. Each (publisher, id, generation) occurs once;
    /// different generations and different publishers may coexist. Duplicate
    /// identities, even identical proofs, are rejected rather than normalized.
    pub fn message(&self) -> Result<Vec<u8>> {
        if self.statements.len() > MAX_COLLECTIONS {
            return Err(Error::TooLarge);
        }
        if self.version != VERSION || self.sequence == 0 {
            return Err(Error::Invalid);
        }
        decode::<32>(&self.distributor)?;
        let mut proof_bytes = 0usize;
        for (i, signed) in self.statements.iter().enumerate() {
            let statement = &signed.statement;
            // Reject bogus proofs even when the distributor signed the envelope.
            signed.authenticate(&decode(&statement.publisher)?)?;
            proof_bytes += encoded(signed)?.len();
            if proof_bytes > MAX_INDEX {
                return Err(Error::TooLarge);
            }
            if self.statements[..i].iter().any(|old| {
                old.statement.publisher == statement.publisher
                    && old.statement.release.id == statement.release.id
                    && old.statement.release.generation == statement.release.generation
            }) {
                return Err(Error::Conflict);
            }
        }
        message(b"omnipotent-inventory-v1\n", self)
    }
}

/// Distributor pin authenticated; included proofs are cryptographically valid,
/// but their publisher keys are NOT implicitly trusted. Use `verify_release`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedInventory(Inventory);
impl core::ops::Deref for VerifiedInventory {
    type Target = Inventory;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl VerifiedInventory {
    pub fn verify_release(&self, position: usize, publisher_pin: &Hash) -> Result<VerifiedRelease> {
        let signed = self.statements.get(position).ok_or(Error::NotFound)?;
        signed.authenticate(publisher_pin)?;
        Ok(VerifiedRelease(signed.statement.clone()))
    }

    /// Persist a floor per distributor. Lower sequence is rollback; equal sequence
    /// with different contents (including order) is equivocation. Availability
    /// may shrink or include older releases at a higher sequence. Publisher
    /// generation floors are separate: use `VerifiedRelease::check_successor`.
    pub fn check_successor(&self, next: &Self) -> Result<()> {
        if self.distributor != next.distributor {
            return Err(Error::Conflict);
        }
        if next.sequence < self.sequence {
            return Err(Error::Rollback);
        }
        if next.sequence == self.sequence && self != next {
            return Err(Error::Conflict);
        }
        Ok(())
    }
}
impl SignedInventory {
    pub fn verify(bytes: &[u8], node_pin: &Hash) -> Result<VerifiedInventory> {
        let signed: Self = parse(bytes)?;
        if signed.inventory.distributor != hex(node_pin) {
            return Err(Error::Signature);
        }
        verify_signature(&signed.inventory.message()?, &signed.signature, node_pin)?;
        Ok(VerifiedInventory(signed.inventory))
    }

    pub fn to_bytes(&self) -> Result<Vec<u8>> {
        self.inventory.message()?;
        decode::<64>(&self.signature)?;
        encoded(self)
    }
}
