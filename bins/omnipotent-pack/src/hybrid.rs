//! v3 only: one independent Zstd frame per article, one nonempty span array
//! per group key. Group IDs also key the pending tokens and committed vectors.
use super::*;
use omnipotent_embed::chunkers::GroupedArticle;
use zstd::{
    bulk::{Compressor, Decompressor},
    zstd_safe,
};

pub(super) const MARKER: &str = "omnipotent-worker-v3";
const LEVEL: i32 = 15;

#[derive(Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
struct Layout {
    chunker: String,
    codec: String,
    dictionary_sha256: [u8; 32],
}

fn layout(dict: &[u8]) -> Layout {
    let hash = ring::digest::digest(&ring::digest::SHA256, dict);
    let mut dictionary_sha256 = [0; 32];
    dictionary_sha256.copy_from_slice(hash.as_ref());
    Layout {
        chunker: "hybrid128-v1".into(),
        codec: format!("zstd-{LEVEL}-checksum"),
        dictionary_sha256,
    }
}

pub(super) fn store_profile(meta: &Keyspace, batch: &mut WriteBatch, dict: &[u8]) -> Result<()> {
    batch.insert(meta, "dictionary", dict);
    batch.insert(meta, "hybrid", serde_json::to_vec(&layout(dict))?);
    Ok(())
}

pub(super) struct Codec {
    encoder: Compressor<'static>,
    decoder: Decompressor<'static>,
    id: std::num::NonZeroU32,
    raw: u64,
    stored: u64,
    elapsed: Duration,
}

impl Codec {
    pub(super) fn new(dict: &[u8]) -> Result<Self> {
        ensure!(dict.len() <= 1024 * 1024, "dictionary exceeds 1 MiB");
        let id =
            zstd_safe::get_dict_id_from_dict(dict).context("expected a trained Zstd dictionary")?;
        let mut encoder = Compressor::with_dictionary(LEVEL, dict)?;
        encoder.include_checksum(true)?;
        Ok(Self {
            encoder,
            decoder: Decompressor::with_dictionary(dict)?,
            id,
            raw: 0,
            stored: 0,
            elapsed: Duration::ZERO,
        })
    }
    pub(super) fn open(meta: &Keyspace) -> Result<Self> {
        let dict = meta.get("dictionary")?.context("missing dictionary")?;
        let stored: Layout =
            serde_json::from_slice(&meta.get("hybrid")?.context("missing hybrid profile")?)?;
        ensure!(
            stored == layout(&dict),
            "incompatible chunker, codec or dictionary fingerprint"
        );
        Self::new(&dict)
    }
    pub(super) fn encode(&mut self, bytes: &[u8]) -> Result<Vec<u8>> {
        let start = Instant::now();
        let frame = self.encoder.compress(bytes)?;
        self.elapsed += start.elapsed();
        self.raw += bytes.len() as u64;
        self.stored += frame.len() as u64;
        Ok(frame)
    }
    pub(super) fn decode(&mut self, frame: &[u8]) -> Result<Vec<u8>> {
        ensure!(
            zstd_safe::get_dict_id_from_frame(frame) == Some(self.id) && frame[4] & 4 != 0,
            "missing checksum or incorrect dictionary ID"
        );
        ensure!(
            zstd_safe::find_frame_compressed_size(frame) == Ok(frame.len()),
            "invalid or trailing compressed data"
        );
        let size = zstd_safe::get_frame_content_size(frame)
            .ok()
            .flatten()
            .context("invalid or absent article size")?;
        ensure!(
            (1..=MAX_ARTICLE_BYTES as u64).contains(&size),
            "invalid article size"
        );
        let bytes = self.decoder.decompress(frame, size as usize)?;
        ensure!(bytes.len() as u64 == size, "decoded length mismatch");
        Ok(bytes)
    }
}

impl Package {
    pub fn create_hybrid(path: &Path, profile: &EmbeddingProfile, dict: &[u8]) -> Result<Self> {
        Self::create_inner(path, profile, Some(dict))
    }
    pub fn add_grouped(&mut self, article: &Article, prepared: &GroupedArticle) -> Result<()> {
        ensure!(
            self.stage() == Stage::Preparing && self.hybrid.is_some(),
            "expected a preparing v3 worker"
        );
        let bytes = omnipotent_format::record::encode(article)?;
        let view = Record::parse(&bytes)?;
        let mut batch = self.batch();
        self.insert_article(&mut batch, &bytes)?;
        let mut progress = self.progress;
        let mut next = 0;
        for group in &prepared.groups {
            ensure!(
                group.spans.start == next && !group.spans.is_empty(),
                "non-contiguous span table"
            );
            let spans = prepared
                .spans
                .get(group.spans.clone())
                .context("invalid group span range")?;
            for span in spans {
                ensure!(
                    span.resource() == self.next_document(),
                    "cross-article group"
                );
                view.excerpt(span.node(), span.start(), span.end())?;
            }
            batch_len([group.tokens.len()], omnipotent_embed::MAX_BATCH_SIZE)?;
            let key = progress.passages.to_be_bytes();
            batch.insert(&self.passages, key, spans.as_bytes());
            let tokens: Vec<_> = group.tokens.iter().copied().map(U32::new).collect();
            batch.insert(&self.tokens, key, tokens.as_bytes());
            progress.passages = progress
                .passages
                .checked_add(1)
                .context("too many groups")?;
            next = group.spans.end;
        }
        ensure!(next == prepared.spans.len(), "unreferenced spans");
        progress.documents = progress
            .documents
            .checked_add(1)
            .context("too many articles")?;
        self.advance(batch, progress)
    }
    pub fn report_preparation(&self) {
        if let Some(codec) = &self.hybrid {
            eprintln!(
                "hybrid128 groups={} article_bytes={} compressed_bytes={} compression_ms={}",
                self.progress.passages,
                codec.raw,
                codec.stored,
                codec.elapsed.as_millis()
            );
        }
    }
    /// Validate persisted data independently of the encoder, including on restart.
    pub fn verify_hybrid(&self) -> Result<()> {
        self.checked_spans().map(|_| ())
    }

    pub(super) fn checked_spans(&self) -> Result<u32> {
        self.visit_grouped(|_, _| Ok(()), |_, _, _| Ok(()))
    }

    pub(super) fn visit_grouped(
        &self,
        mut article: impl FnMut(u32, &[u8]) -> Result<()>,
        mut group: impl FnMut(u32, &[u8], &[u8]) -> Result<()>,
    ) -> Result<u32> {
        ensure!(self.hybrid.is_some(), "expected a v3 worker");
        let mut codec = Codec::open(&self.meta)?;
        ensure!(
            self.progress.stage != Stage::Preparing,
            "incomplete preparation"
        );
        let mut rows = self.passages.iter();
        let mut tokens = self.tokens.iter();
        let mut vectors = self.vectors.iter();
        let mut next_token = tokens.next().map(|r| r.into_inner()).transpose()?;
        let mut next_vector = vectors.next().map(|r| r.into_inner()).transpose()?;
        let mut docs = 0u32;
        let mut groups = 0u64;
        let mut total = 0u64;
        let mut embedded = 0u64;
        let mut pending = rows.next().map(|r| r.into_inner()).transpose()?;
        for row in self.articles.iter() {
            let (key, frame) = row.into_inner()?;
            ensure!(
                key.as_ref() == docs.to_be_bytes(),
                "non-contiguous article IDs"
            );
            let bytes = codec.decode(&frame)?;
            let record = Record::parse(&bytes)?;
            let identity = serde_json::to_vec(&record.resource_id()?)?;
            ensure!(
                self.identities.get(identity)?.as_deref() == Some(key.as_ref()),
                "incorrect article identity"
            );
            article(docs, &frame)?;
            while let Some((id, payload)) = &pending {
                ensure!(
                    id.as_ref() == groups.to_be_bytes(),
                    "non-contiguous group IDs"
                );
                let (spans, remainder) = payload.as_chunks::<16>();
                ensure!(
                    !spans.is_empty() && remainder.is_empty(),
                    "invalid span array"
                );
                let doc = PassageRef::parse(&spans[0])?.resource().0;
                if doc > docs {
                    break;
                }
                for chunk in spans {
                    let span = PassageRef::parse(chunk)?;
                    ensure!(span.resource().0 == docs, "invalid group document");
                    record.excerpt(span.node(), span.start(), span.end())?;
                    total += 1;
                }
                match (
                    next_token.as_ref().filter(|(key, _)| key == id),
                    next_vector.as_ref().filter(|(key, _)| key == id),
                ) {
                    (Some((_, t)), None) => {
                        ensure!(t.len() % 4 == 0, "invalid token bytes");
                        batch_len([t.len() / 4], omnipotent_embed::MAX_BATCH_SIZE)?;
                        next_token = tokens.next().map(|r| r.into_inner()).transpose()?;
                    }
                    (None, Some((_, v))) => {
                        ensure!(
                            v.len() == 4 * self.profile.dimensions
                                && v.as_chunks::<4>()
                                    .0
                                    .iter()
                                    .all(|b| f32::from_le_bytes(*b).is_finite()),
                            "invalid worker vector"
                        );
                        group(docs, payload, v)?;
                        embedded += 1;
                        next_vector = vectors.next().map(|r| r.into_inner()).transpose()?;
                    }
                    _ => anyhow::bail!("expected exactly one pending or embedded row"),
                }
                groups += 1;
                pending = rows.next().map(|r| r.into_inner()).transpose()?;
            }
            docs += 1;
        }
        ensure!(
            pending.is_none()
                && next_token.is_none()
                && next_vector.is_none()
                && docs == self.progress.documents
                && groups == self.progress.passages
                && embedded == self.progress.embedded,
            "worker counts disagree"
        );
        ensure!(
            self.progress.stage != Stage::Complete || embedded == groups,
            "incomplete vectors"
        );
        eprintln!(
            "verified v3 stage={:?} articles={docs} groups={groups} spans={total} embedded={embedded} width={}",
            self.progress.stage, self.profile.dimensions
        );
        u32::try_from(total).context("too many spans for one bundle")
    }
}
