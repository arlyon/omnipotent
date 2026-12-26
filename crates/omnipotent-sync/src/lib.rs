//! Signed, single-object releases and the device-side update transaction.
//! The caller supplies transport and durable storage; neither is trusted for integrity.
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;
#[cfg(feature = "library")]
pub mod api;
pub mod catalog;
#[cfg(feature = "device")]
pub mod device;
pub mod lan;
#[cfg(feature = "library")]
pub mod library;
#[cfg(feature = "library")]
mod maps;
#[cfg(feature = "library")]
mod routes;
#[cfg(feature = "schema")]
mod schema;
use alloc::{string::String, vec::Vec};
use core::fmt::Write;
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const MAX_INDEX: usize = 16 * 1024;
pub const MAX_COLLECTIONS: usize = 32;
pub const VERSION: u8 = 1;
pub type Hash = [u8; 32];

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Error {
    Invalid,
    Signature,
    Rollback,
    Conflict,
    Unsupported,
    TooLarge,
    Space,
    Io,
    Integrity,
    Interrupted,
    NotFound,
}
impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "sync: {self:?}")
    }
}
impl core::error::Error for Error {}
pub type Result<T> = core::result::Result<T, Error>;

pub fn hex(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        write!(&mut text, "{b:02x}").expect("string write");
    }
    text
}
pub fn decode<const N: usize>(s: &str) -> Result<[u8; N]> {
    if s.len() != 2 * N
        || !s
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err(Error::Invalid);
    }
    let mut a = [0; N];
    for (i, b) in a.iter_mut().enumerate() {
        *b = u8::from_str_radix(&s[2 * i..2 * i + 2], 16).map_err(|_| Error::Invalid)?;
    }
    Ok(a)
}
pub fn sha256(data: &[u8]) -> Hash {
    Sha256::digest(data).into()
}
pub fn valid_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id.as_bytes()[0].is_ascii_lowercase()
        && id
            .bytes()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Release {
    pub id: String,
    pub generation: u64,
    pub bytes: u64,
    pub sha256: String,
    pub format: String,
    pub model_tag: Option<String>,
}
impl Release {
    pub fn path(&self) -> Result<String> {
        decode::<32>(&self.sha256)?;
        Ok(alloc::format!(
            "objects/sha256/{}/{}",
            &self.sha256[..2],
            self.sha256
        ))
    }
    fn validate(&self) -> Result<()> {
        if !valid_id(&self.id) || self.generation == 0 || self.bytes == 0 || self.format.is_empty()
        {
            return Err(Error::Invalid);
        }
        decode::<32>(&self.sha256)?;
        if let Some(tag) = &self.model_tag {
            decode::<8>(tag)?;
        }
        Ok(())
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Index {
    pub version: u8,
    pub publisher: String,
    pub sequence: u64,
    pub collections: Vec<Release>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SignedIndex {
    pub index: Index,
    pub signature: String,
}

impl Index {
    /// Sign these bytes, not arbitrary JSON. Schema order is part of v1.
    pub fn message(&self) -> Result<Vec<u8>> {
        if self.version != VERSION || self.sequence == 0 || self.collections.len() > MAX_COLLECTIONS
        {
            return Err(Error::Invalid);
        }
        decode::<32>(&self.publisher)?;
        for (i, r) in self.collections.iter().enumerate() {
            r.validate()?;
            if self.collections[..i].iter().any(|old| old.id == r.id) {
                return Err(Error::Conflict);
            }
        }
        let mut bytes = b"omnipotent-index-v1\n".to_vec();
        bytes.extend(serde_json::to_vec(self).map_err(|_| Error::Invalid)?);
        Ok(bytes)
    }
}

/// Constructible only after verifying the publisher pin and signature.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Verified(Index);
impl core::ops::Deref for Verified {
    type Target = Index;
    fn deref(&self) -> &Index {
        &self.0
    }
}
impl Verified {
    pub fn into_index(self) -> Index {
        self.0
    }
}
impl SignedIndex {
    /// Read only the claimed publisher to select the verification key/cache.
    /// This is not evidence of authenticity; always verify the signed bytes.
    pub fn claimed_publisher(bytes: &[u8]) -> Result<String> {
        if bytes.len() > MAX_INDEX {
            return Err(Error::TooLarge);
        }
        let signed: Self = serde_json::from_slice(bytes).map_err(|_| Error::Invalid)?;
        decode::<32>(&signed.index.publisher)?;
        Ok(signed.index.publisher)
    }
    pub fn verify(bytes: &[u8], pin: &Hash) -> Result<Verified> {
        if bytes.len() > MAX_INDEX {
            return Err(Error::TooLarge);
        }
        let s: Self = serde_json::from_slice(bytes).map_err(|_| Error::Invalid)?;
        if s.index.publisher != hex(pin) {
            return Err(Error::Signature);
        }
        let key = VerifyingKey::from_bytes(pin).map_err(|_| Error::Signature)?;
        key.verify_strict(
            &s.index.message()?,
            &Signature::from_bytes(&decode(&s.signature)?),
        )
        .map_err(|_| Error::Signature)?;
        Ok(Verified(s.index))
    }
}

/// Persist the verified bytes and ETag together for each configured origin. A 304
/// reuses exactly this snapshot, so newly added subscriptions are still evaluated.
#[derive(Default)]
pub struct Watch {
    pub etag: Option<String>,
    pub bytes: Vec<u8>,
}
impl Watch {
    /// A new URL authenticates its first publisher via the transport. Only learn
    /// a key from a complete, valid signed response, never from a 304.
    pub fn observe(
        &mut self,
        publisher: Option<&str>,
        response: Option<(Option<String>, Vec<u8>)>,
    ) -> Result<Verified> {
        let pin = match publisher {
            Some(key) => decode(key)?,
            None => {
                let (_, data) = response.as_ref().ok_or(Error::Invalid)?;
                decode(&SignedIndex::claimed_publisher(data)?)?
            }
        };
        self.update(&pin, response)
    }
    pub fn update(
        &mut self,
        pin: &Hash,
        response: Option<(Option<String>, Vec<u8>)>,
    ) -> Result<Verified> {
        let Some((etag, bytes)) = response else {
            return SignedIndex::verify(&self.bytes, pin);
        };
        let next = SignedIndex::verify(&bytes, pin)?;
        if !self.bytes.is_empty() {
            let old = SignedIndex::verify(&self.bytes, pin)?;
            if next.sequence < old.sequence {
                return Err(Error::Rollback);
            }
            if next.sequence == old.sequence && next != old {
                return Err(Error::Conflict);
            }
            for release in &next.collections {
                if let Some(prior) = old.collections.iter().find(|x| x.id == release.id) {
                    if release.generation < prior.generation {
                        return Err(Error::Rollback);
                    }
                    if release.generation == prior.generation && release != prior {
                        return Err(Error::Conflict);
                    }
                }
            }
        }
        self.etag = etag;
        self.bytes = bytes;
        Ok(next)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub indexes: Vec<Origin>,
    pub subscriptions: Vec<Subscription>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Origin {
    pub url: String,
    pub publisher: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Subscription {
    pub publisher: String,
    pub id: String,
    pub pinned: Option<u64>,
}
impl Subscription {
    /// Publisher pin + collection ID, never a URL or a collection name alone.
    pub fn scope(&self) -> Result<Hash> {
        if !valid_id(&self.id) || self.pinned == Some(0) {
            return Err(Error::Invalid);
        }
        let mut hash = Sha256::new();
        hash.update(decode::<32>(&self.publisher)?);
        hash.update(self.id.as_bytes());
        Ok(hash.finalize().into())
    }
    pub fn select<'a>(&self, indexes: &'a [Verified]) -> Result<Option<(usize, &'a Release)>> {
        self.scope()?;
        let mut best: Option<(usize, &Release)> = None;
        for (i, index) in indexes
            .iter()
            .enumerate()
            .filter(|(_, v)| v.publisher == self.publisher)
        {
            for r in index
                .collections
                .iter()
                .filter(|r| r.id == self.id && self.pinned.is_none_or(|p| p == r.generation))
            {
                if let Some((_, old)) = best {
                    if old.generation == r.generation && old != r {
                        return Err(Error::Conflict);
                    }
                    if old.generation >= r.generation {
                        continue;
                    }
                }
                best = Some((i, r));
            }
        }
        Ok(best)
    }
}

/// Two independently flushed slots per subscription. Never overwrite the active slot.
pub const SLOT: usize = 112;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Active {
    pub slot: usize,
    pub generation: u64,
    pub digest: Hash,
    pub bytes: u64,
}
impl Active {
    fn encode(self, scope: &Hash) -> [u8; SLOT] {
        let mut b = [0; SLOT];
        b[..32].copy_from_slice(scope);
        b[32..40].copy_from_slice(&self.generation.to_le_bytes());
        b[40..72].copy_from_slice(&self.digest);
        b[72..80].copy_from_slice(&self.bytes.to_le_bytes());
        let hash = sha256(&b[..80]);
        b[80..].copy_from_slice(&hash);
        b
    }
    pub fn recover(scope: &Hash, slots: &[[u8; SLOT]; 2]) -> Option<Self> {
        slots
            .iter()
            .enumerate()
            .filter_map(|(slot, b)| {
                if &b[..32] != scope || b[80..] != sha256(&b[..80]) {
                    return None;
                }
                Some(Self {
                    slot,
                    generation: u64::from_le_bytes(b[32..40].try_into().ok()?),
                    digest: b[40..72].try_into().ok()?,
                    bytes: u64::from_le_bytes(b[72..80].try_into().ok()?),
                })
            })
            .max_by_key(|x| x.generation)
    }
}

/// A single writer owns the store. Implementations must flush an object before
/// returning from promote, and flush only the specified slot in commit.
pub trait Store {
    fn slots(&mut self, scope: &Hash) -> Result<[[u8; SLOT]; 2]>;
    fn available(&self) -> Result<u64>;
    fn staged_len(&self, digest: &Hash) -> Result<u64>;
    fn read(&mut self, digest: &Hash, offset: u64, dst: &mut [u8]) -> Result<usize>;
    fn append(&mut self, digest: &Hash, offset: u64, bytes: &[u8]) -> Result<()>;
    fn discard_staging(&mut self, digest: &Hash) -> Result<()>;
    fn promote(&mut self, digest: &Hash) -> Result<()>;
    fn commit(&mut self, scope: &Hash, slot: usize, bytes: &[u8; SLOT]) -> Result<()>;
}

/// Reader must start at exactly the requested offset (validate HTTP Content-Range).
pub trait Remote {
    fn open(&mut self, path: &str, offset: u64, size: u64) -> impl Future<Output = Result<()>>;
    fn read(&mut self, dst: &mut [u8]) -> impl Future<Output = Result<usize>>;
}

pub fn needed(
    store: &mut impl Store,
    sub: &Subscription,
    r: &Release,
    model: &[u8; 8],
) -> Result<bool> {
    r.validate()?;
    if sub.id != r.id || sub.pinned.is_some_and(|g| g != r.generation) {
        return Err(Error::Invalid);
    }
    match r.format.as_str() {
        "omnibin"
            if r.model_tag.as_deref() == Some(hex(model).as_str())
                && r.bytes >= omnipotent_format::v3::DIRECTORY_PREFIX_BYTES as u64 => {}
        "pmtiles-v3" | omnipotent_format::pmtiles::TERRARIUM
            if r.model_tag.is_none() && r.bytes >= 127 => {}
        _ => return Err(Error::Unsupported),
    }
    let scope = sub.scope()?;
    if let Some(old) = Active::recover(&scope, &store.slots(&scope)?) {
        if old.generation > r.generation {
            return Err(Error::Rollback);
        }
        if old.generation == r.generation {
            if old.digest != decode(&r.sha256)? || old.bytes != r.bytes {
                return Err(Error::Conflict);
            }
            return Ok(false);
        }
    }
    Ok(true)
}

/// Only call after explicit policy approval, with the result of `Subscription::select`.
pub async fn install(
    store: &mut impl Store,
    remote: &mut impl Remote,
    sub: &Subscription,
    index: &Verified,
    model: &[u8; 8],
    buf: &mut [u8],
) -> Result<bool> {
    install_controlled(store, remote, sub, index, model, buf, |_, _| Ok(())).await
}

/// Observe durable transfer boundaries and permit interruption before promotion.
/// Once the activation phase starts the commit must run to completion.
pub async fn install_controlled(
    store: &mut impl Store,
    remote: &mut impl Remote,
    sub: &Subscription,
    index: &Verified,
    model: &[u8; 8],
    buf: &mut [u8],
    mut report: impl FnMut(catalog::TransferPhase, u64) -> Result<()>,
) -> Result<bool> {
    use catalog::TransferPhase::*;
    let (_, r) = sub
        .select(core::slice::from_ref(index))?
        .ok_or(Error::Invalid)?;
    if !needed(store, sub, r, model)? {
        return Ok(false);
    }
    if buf.len() < 127 {
        return Err(Error::Space);
    }
    let digest = decode(&r.sha256)?;
    let mut offset = store.staged_len(&digest)?;
    if offset > r.bytes {
        store.discard_staging(&digest)?;
        return Err(Error::Integrity);
    }
    if store.available()? < r.bytes - offset {
        return Err(Error::Space);
    }
    if offset < r.bytes {
        report(Downloading, offset)?;
        remote.open(&r.path()?, offset, r.bytes).await?;
        while offset < r.bytes {
            let limit = (r.bytes - offset).min(buf.len() as u64) as usize;
            let n = remote.read(&mut buf[..limit]).await?;
            if n == 0 || n > limit {
                return Err(Error::Interrupted);
            }
            store.append(&digest, offset, &buf[..n])?;
            offset += n as u64;
            report(Downloading, offset)?;
            #[cfg(feature = "device")]
            embassy_futures::yield_now().await;
        }
        if remote.read(&mut buf[..1]).await? != 0 {
            store.discard_staging(&digest)?;
            return Err(Error::Integrity);
        }
    }
    // Re-read the stored bytes, including any prefix left by an earlier attempt.
    let mut hash = Sha256::new();
    let mut prefix = alloc::vec![0; if r.format == "omnibin" { omnipotent_format::v3::DIRECTORY_PREFIX_BYTES } else { 127 }];
    offset = 0;
    while offset < r.bytes {
        report(Verifying, r.bytes)?;
        let limit = (r.bytes - offset).min(buf.len() as u64) as usize;
        let n = store.read(&digest, offset, &mut buf[..limit])?;
        if n == 0 || n > limit {
            return Err(Error::Io);
        }
        if offset < prefix.len() as u64 {
            let start = offset as usize;
            let len = n.min(prefix.len() - start);
            prefix[start..start + len].copy_from_slice(&buf[..len]);
        }
        hash.update(&buf[..n]);
        offset += n as u64;
        #[cfg(feature = "device")]
        embassy_futures::yield_now().await;
    }
    if Hash::from(hash.finalize()) != digest || store.staged_len(&digest)? != r.bytes {
        store.discard_staging(&digest)?;
        return Err(Error::Integrity);
    }
    match r.format.as_str() {
        "omnibin"
            if {
                use omnipotent_format::{bundle, v3};
                v3::Layout::parse(&prefix, r.bytes)
                    .is_ok_and(|layout| layout.rows() > 0 && layout.articles() > 0)
                    && bundle::Header::parse(&prefix[v3::HEADER_BYTES..])
                        .is_ok_and(|header| header.model_tag() == *model)
            } => {}
        "pmtiles-v3" | omnipotent_format::pmtiles::TERRARIUM
            if omnipotent_format::pmtiles::Header::parse_format(&prefix, r.bytes, &r.format)
                .is_ok() => {}
        _ => {
            // This complete, hash-matched payload cannot become compatible by
            // resuming it. Release only its staging extent, never an active slot.
            store.discard_staging(&digest)?;
            return Err(Error::Unsupported);
        }
    }
    let scope = sub.scope()?;
    let slot = Active::recover(&scope, &store.slots(&scope)?).map_or(0, |a| 1 - a.slot);
    report(Activating, r.bytes)?;
    store.promote(&digest)?;
    let next = Active {
        slot,
        generation: r.generation,
        digest,
        bytes: r.bytes,
    };
    store.commit(&scope, slot, &next.encode(&scope))?;
    if Active::recover(&scope, &store.slots(&scope)?) != Some(next) {
        return Err(Error::Io);
    }
    Ok(true)
}
