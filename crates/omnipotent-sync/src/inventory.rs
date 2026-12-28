//! One signed index for both original publishers and redistributors. The root
//! authenticates availability. A portable proof binds the original publisher,
//! release and permission to redistribute, independently of the serving node.
use crate::{Error, Hash, Index, Release, Result, SignedIndex, VERSION, decode, hex};
use alloc::{string::String, vec::Vec};
use ed25519_dalek::{Signature, Signer, SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Proof {
    pub publisher: String,
    pub redistributable: bool,
    pub signature: String,
}

impl Release {
    /// Only a directly signed root can vouch for a row without a portable
    /// proof. Such rows (including the factory snapshot) cannot be relayed.
    pub fn issuer<'a>(&'a self, distributor: &'a str) -> &'a str {
        self.proof
            .as_ref()
            .map_or(distributor, |p| p.publisher.as_str())
    }
    pub fn shareable(&self) -> bool {
        self.proof.as_ref().is_some_and(|p| p.redistributable)
    }
    pub fn signing_message(&self, publisher: &str, redistributable: bool) -> Result<Vec<u8>> {
        let mut unsigned = self.clone();
        unsigned.proof = None;
        unsigned.validate()?;
        if unsigned.format != "omnibin"
            || unsigned.bytes < omnipotent_format::v1::HEADER_BYTES as u64
        {
            return Err(Error::Unsupported);
        }
        let mut message = b"omnipotent-release-v1\n".to_vec();
        message.extend(decode::<32>(publisher)?);
        message.push(u8::from(redistributable));
        message.extend(serde_json::to_vec(&unsigned).map_err(|_| Error::Invalid)?);
        Ok(message)
    }
    pub fn verify_proof(&self, pin: &str) -> Result<()> {
        let proof = self.proof.as_ref().ok_or(Error::Signature)?;
        if proof.publisher != pin {
            return Err(Error::Signature);
        }
        let key = VerifyingKey::from_bytes(&decode(pin)?).map_err(|_| Error::Signature)?;
        let message = self.signing_message(pin, proof.redistributable)?;
        key.verify_strict(&message, &Signature::from_bytes(&decode(&proof.signature)?))
            .map_err(|_| Error::Signature)
    }
    pub(crate) fn authenticate(&self, distributor: &str) -> Result<()> {
        self.validate()?;
        if let Some(proof) = &self.proof {
            if !proof.redistributable && proof.publisher != distributor {
                return Err(Error::Signature);
            }
            self.verify_proof(&proof.publisher)?;
        }
        Ok(())
    }
}

impl Index {
    pub fn publish(
        &self,
        write: impl FnMut(&crate::pages::Page, &[u8]) -> Result<()>,
        sign: impl FnOnce(&[u8]) -> [u8; 64],
    ) -> Result<Vec<u8>> {
        let index = self.paginate(write)?;
        let signature = hex(&sign(&index.message()?));
        serde_json::to_vec(&SignedIndex { index, signature }).map_err(|_| Error::Invalid)
    }
}

/// The local key authenticates the serving node only. Never issue a publisher
/// proof here, even when an installed object has a valid content digest.
pub fn snapshot<'a>(
    seed: &Hash,
    sequence: u64,
    installed: impl Iterator<Item = (&'a str, &'a Release)>,
    page: Option<&str>,
) -> Result<Vec<u8>> {
    let key = SigningKey::from_bytes(seed);
    let mut collections = Vec::new();
    for (publisher, r) in installed {
        if !r.shareable() {
            continue;
        }
        if r.issuer("") != publisher {
            return Err(Error::Conflict);
        }
        collections.push(r.clone());
    }
    collections.sort_by(|a, b| a.id.cmp(&b.id));
    let index = Index {
        publisher: hex(key.verifying_key().as_bytes()),
        version: VERSION,
        sequence,
        collections,
        pages: Vec::new(),
    };
    let mut found = None;
    let root = index.publish(
        |p, bytes| {
            if page == Some(p.digest.as_str()) {
                found = Some(bytes.to_vec());
            }
            Ok(())
        },
        |msg| key.sign(msg).to_bytes(),
    )?;
    if page.is_some() {
        found.ok_or(Error::NotFound)
    } else {
        Ok(root)
    }
}
