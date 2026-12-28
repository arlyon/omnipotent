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
pub mod downloads;
pub mod inventory;
pub mod lan;
#[cfg(feature = "library")]
pub mod library;
#[cfg(feature = "library")]
mod maps;
#[cfg(feature = "library")]
mod mcp;
#[cfg(feature = "library")]
mod routes;
#[cfg(feature = "schema")]
mod schema;
use alloc::{string::String, vec::Vec};
use core::fmt::Write;
use ed25519_dalek::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

// The device reads a complete signed response before authentication, while
// keeping the last verified snapshot for rollback. The workbench transport
// (web/workbench/registry.mjs) and S31 mirror share this 16 KiB receive
// buffer contract. Enforce it before allocating a peer-supplied length. It
// bounds a single transfer, not the number of releases in a catalogue: larger
// indexes use authenticated content-addressed pages of the same size.
pub const MAX_INDEX: usize = 16 * 1024;
pub mod pages;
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
pub use omnipotent_format::valid_collection_id as valid_id;

pub mod discovery;
pub mod selection;
pub use discovery::CollectionSummary;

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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<CollectionSummary>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proof: Option<inventory::Proof>,
}
impl Release {
    pub fn compatible(&self, model: &[u8; 8]) -> bool {
        self.format == "omnibin"
            && self.bytes >= omnipotent_format::v1::HEADER_BYTES as u64
            && self
                .model_tag
                .as_deref()
                .is_none_or(|tag| tag == hex(model))
    }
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
        if let Some(summary) = &self.summary {
            if summary.kind == "pack" {
                discovery::check_members(&summary.members)?;
            }
            if summary.title.trim().is_empty()
                || summary.kind.trim().is_empty()
                || (summary.kind != "pack" && !summary.members.is_empty())
            {
                return Err(Error::Invalid);
            }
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
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pages: Vec<pages::Page>,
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
        self.check_formats()?;
        self.canonical_bytes()
    }

    fn check_formats(&self) -> Result<()> {
        if self.collections.iter().any(|r| r.format != "omnibin") {
            return Err(Error::Unsupported);
        }
        Ok(())
    }

    fn canonical_bytes(&self) -> Result<Vec<u8>> {
        if self.version != VERSION || self.sequence == 0 {
            return Err(Error::Invalid);
        }
        decode::<32>(&self.publisher)?;
        self.validate_pages()?;
        let mut ids = alloc::collections::BTreeSet::new();
        for r in &self.collections {
            r.authenticate(&self.publisher)?;
            if !ids.insert((r.issuer(&self.publisher), &r.id)) {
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
    pub fn check_releases(&self, old: &Index) -> Result<()> {
        let previous: alloc::collections::BTreeMap<_, _> = old
            .collections
            .iter()
            .map(|r| ((r.issuer(&old.publisher), &r.id), r))
            .collect();
        for release in &self.collections {
            if let Some(&prior) = previous.get(&(release.issuer(&self.publisher), &release.id)) {
                if release.generation < prior.generation {
                    return Err(Error::Rollback);
                }
                if release.generation == prior.generation && release != prior {
                    return Err(Error::Conflict);
                }
            }
        }
        Ok(())
    }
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
        let index = Self::authenticate(bytes, pin)?;
        index.check_formats()?;
        Ok(Verified(index))
    }
    // Historical signed caches supply the rollback floor only. They cannot
    // become a selectable Verified index without checking the current policy.
    fn authenticate(bytes: &[u8], pin: &Hash) -> Result<Index> {
        if bytes.len() > MAX_INDEX {
            return Err(Error::TooLarge);
        }
        let s: Self = serde_json::from_slice(bytes).map_err(|_| Error::Invalid)?;
        if s.index.publisher != hex(pin) {
            return Err(Error::Signature);
        }
        let key = VerifyingKey::from_bytes(pin).map_err(|_| Error::Signature)?;
        key.verify_strict(
            &s.index.canonical_bytes()?,
            &Signature::from_bytes(&decode(&s.signature)?),
        )
        .map_err(|_| Error::Signature)?;
        Ok(s.index)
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
            let old = SignedIndex::authenticate(&self.bytes, pin)?;
            if next.sequence < old.sequence {
                return Err(Error::Rollback);
            }
            if next.sequence == old.sequence && *next != old {
                return Err(Error::Conflict);
            }
            next.check_releases(&old)?;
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
        let mut seen = alloc::collections::BTreeMap::new();
        for (i, index) in indexes.iter().enumerate() {
            for r in index.collections.iter().filter(|r| {
                r.issuer(&index.publisher) == self.publisher
                    && r.id == self.id
                    && self.pinned.is_none_or(|p| p == r.generation)
            }) {
                if seen.insert(r.generation, r).is_some_and(|prior| prior != r) {
                    return Err(Error::Conflict);
                }
                if let Some((_, old)) = best {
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
    if !r.compatible(model) {
        return Err(Error::Unsupported);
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

// Read only the envelope and its directory. Never allocate the archive length.
fn prefix(total: u64, mut read: impl FnMut(u64, &mut [u8]) -> Result<()>) -> Result<Vec<u8>> {
    use omnipotent_format::{Collection, v1::HEADER_BYTES};
    let mut bytes = alloc::vec![0; HEADER_BYTES];
    read(0, &mut bytes)?;
    let len = Collection::prefix_bytes(&bytes, total).map_err(|_| Error::Unsupported)?;
    bytes
        .try_reserve_exact(len - HEADER_BYTES)
        .map_err(|_| Error::Space)?;
    bytes.resize(len, 0);
    read(HEADER_BYTES as u64, &mut bytes[HEADER_BYTES..])?;
    Ok(bytes)
}

fn check_object(store: &mut impl Store, digest: &Hash, r: &Release, model: &[u8; 8]) -> Result<()> {
    use omnipotent_format::{Collection, bundle, package::ResourceKind, pmtiles, v1};
    let mut read = |mut at: u64, mut dst: &mut [u8]| {
        while !dst.is_empty() {
            let n = store.read(digest, at, dst)?;
            if n == 0 || n > dst.len() {
                return Err(Error::Io);
            }
            dst = &mut dst[n..];
            at += n as u64;
        }
        Ok(())
    };
    let bytes = prefix(r.bytes, &mut read)?;
    let projected = CollectionSummary::inspect(&r.id, &bytes, r.bytes, &mut read)?;
    // The shipped Central snapshot signed just title and kind. Compare exactly
    // those claims when the optional resource projection is absent.
    let matches_header = projected.as_ref().is_some_and(|s| {
        r.summary.as_ref()
            == Some(&CollectionSummary {
                title: s.title.clone(),
                kind: s.kind.clone(),
                ..Default::default()
            })
    });
    if !matches_header && projected != r.summary {
        return Err(Error::Conflict);
    }
    match Collection::parse(&bytes, r.bytes).map_err(|_| Error::Unsupported)? {
        Collection::ArticleSearch(layout) => {
            if r.model_tag.is_none()
                || layout.rows() == 0
                || layout.articles() == 0
                || bundle::Header::parse(&bytes[v1::HEADER_BYTES..])
                    .map_err(|_| Error::Unsupported)?
                    .model_tag()
                    != *model
            {
                return Err(Error::Unsupported);
            }
        }
        Collection::Resources(dir) => {
            if r.model_tag.is_some() {
                return Err(Error::Unsupported);
            }
            for i in 0..dir.count() {
                let item = dir.item(i).map_err(|_| Error::Unsupported)?;
                if item.kind == ResourceKind::Map {
                    let format = pmtiles::encoding(item.media_type).ok_or(Error::Unsupported)?;
                    let length = item.range.end - item.range.start;
                    if length < 127 {
                        return Err(Error::Unsupported);
                    }
                    let mut head = [0; 127];
                    read(item.range.start, &mut head)?;
                    pmtiles::Header::parse_format(&head, length, format)
                        .map_err(|_| Error::Unsupported)?;
                }
            }
        }
    }
    Ok(())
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
    report: impl FnMut(catalog::TransferPhase, u64) -> Result<()>,
) -> Result<bool> {
    let (_, r) = sub
        .select(core::slice::from_ref(index))?
        .ok_or(Error::Invalid)?;
    install_release_controlled(store, remote, sub, r, model, buf, report).await
}

async fn install_release_controlled(
    store: &mut impl Store,
    remote: &mut impl Remote,
    sub: &Subscription,
    r: &Release,
    model: &[u8; 8],
    buf: &mut [u8],
    mut report: impl FnMut(catalog::TransferPhase, u64) -> Result<()>,
) -> Result<bool> {
    use catalog::TransferPhase::*;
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
    offset = 0;
    while offset < r.bytes {
        report(Verifying, r.bytes)?;
        let limit = (r.bytes - offset).min(buf.len() as u64) as usize;
        let n = store.read(&digest, offset, &mut buf[..limit])?;
        if n == 0 || n > limit {
            return Err(Error::Io);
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
    if let Err(error) = check_object(store, &digest, r, model) {
        // Retain resumable data for transient I/O failures, never promote invalid layouts.
        if matches!(error, Error::Unsupported | Error::Invalid | Error::Conflict) {
            store.discard_staging(&digest)?;
        }
        return Err(error);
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
