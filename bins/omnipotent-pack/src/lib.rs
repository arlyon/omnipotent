//! Fjall workers and offline bundle assembly.
pub mod grouped;
pub mod registry;
mod hybrid;
mod output;
pub use output::{finalize_grouped_workers, recode, shard};
#[cfg(test)]
mod tests;

use anyhow::{Context, Result, ensure};
use fjall::{
    Database, Keyspace, KeyspaceCreateOptions, OwnedWriteBatch as WriteBatch, PersistMode,
};
use omnipotent_embed::{
    BATCH_TOKENS, DIMENSIONS, EmbedTiming, Encoder, PreparedPassage, batch_len,
    batch_len_with_budget,
};
use omnipotent_format::{
    Article, DocumentId, Record,
    package::{EmbeddingProfile, MAX_ARTICLE_BYTES, PassageRef, SearchLocation},
};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
    time::{Duration, Instant},
};
use zerocopy::{
    FromBytes, IntoBytes,
    little_endian::{F32, U32},
};

const WORKER_MARKER: &str = "omnipotent-worker-v1";
// Older packers always append 768 floats on resume. Keep them out of compact workers.
const COMPACT_MARKER: &str = "omnipotent-worker-v2";

fn worker_marker(width: usize) -> Result<&'static str> {
    let min = omnipotent_format::bundle::DIMENSIONS;
    ensure!(
        (min..=DIMENSIONS).contains(&width),
        "worker width must be {min}..={DIMENSIONS}"
    );
    Ok(if width == DIMENSIONS {
        WORKER_MARKER
    } else {
        COMPACT_MARKER
    })
}

const KEYSPACES: [&str; 6] = [
    "metadata",
    "articles",
    "identities",
    "passages",
    "tokens",
    "vectors",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
pub enum Stage {
    Preparing,
    Embedding,
    Complete,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Progress {
    stage: Stage,
    documents: u32,
    passages: u64,
    embedded: u64,
}

pub struct Package {
    db: Database,
    meta: Keyspace,
    articles: Keyspace,
    identities: Keyspace,
    passages: Keyspace,
    tokens: Keyspace,
    vectors: Keyspace,
    progress: Progress,
    profile: EmbeddingProfile,
    hybrid: Option<hybrid::Codec>,
}

impl Package {
    pub fn create(path: &Path, profile: &EmbeddingProfile) -> Result<Self> {
        Self::create_inner(path, profile, None)
    }

    fn create_inner(
        path: &Path,
        profile: &EmbeddingProfile,
        dictionary: Option<&[u8]>,
    ) -> Result<Self> {
        let mut marker = worker_marker(profile.dimensions)?;
        let hybrid = dictionary.map(hybrid::Codec::new).transpose()?;
        if hybrid.is_some() {
            marker = hybrid::MARKER;
        }
        fs::create_dir(path).with_context(|| {
            format!(
                "creating new worker {} (will not overwrite)",
                path.display()
            )
        })?;
        let db = Database::builder(path).open()?;
        let progress = Progress {
            stage: Stage::Preparing,
            documents: 0,
            passages: 0,
            embedded: 0,
        };
        let mut worker = Self::tables(db, progress, profile.clone())?;
        worker.hybrid = hybrid;
        let mut batch = worker.batch();
        if let Some(dict) = dictionary {
            hybrid::store_profile(&worker.meta, &mut batch, dict)?;
        }
        batch.insert(&worker.meta, "profile", serde_json::to_vec(profile)?);
        worker.commit(batch, progress)?;
        fs::File::create_new(path.join(marker))?.sync_all()?;
        Ok(worker)
    }

    pub fn open(path: &Path) -> Result<Self> {
        let full = path.join(WORKER_MARKER).is_file();
        let compact = path.join(COMPACT_MARKER).is_file();
        ensure!(
            [full, compact, path.join(hybrid::MARKER).is_file()]
                .into_iter()
                .filter(|flag| *flag)
                .count()
                == 1,
            "expected an Omnipotent worker directory: {}",
            path.display()
        );
        let db = Database::builder(path).open()?;
        ensure!(
            KEYSPACES.iter().all(|name| db.keyspace_exists(name)),
            "not an Omnipotent worker: {}",
            path.display()
        );
        let meta = db.keyspace(KEYSPACES[0], KeyspaceCreateOptions::default)?;
        let profile: EmbeddingProfile =
            serde_json::from_slice(&meta.get("profile")?.context("missing worker profile")?)?;
        let legacy = worker_marker(profile.dimensions)?;
        let grouped = path.join(hybrid::MARKER).is_file();
        ensure!(
            grouped == meta.contains_key("hybrid")?
                && grouped == meta.contains_key("dictionary")?,
            "worker marker and compression metadata disagree"
        );
        ensure!(
            grouped || path.join(legacy).is_file(),
            "worker marker and embedding width disagree"
        );
        let progress =
            serde_json::from_slice(&meta.get("progress")?.context("missing worker progress")?)?;
        let mut worker = Self::tables(db, progress, profile)?;
        if grouped {
            worker.hybrid = Some(hybrid::Codec::open(&worker.meta)?);
        }
        Ok(worker)
    }

    fn tables(db: Database, progress: Progress, profile: EmbeddingProfile) -> Result<Self> {
        let [meta, articles, identities, passages, tokens, vectors] = KEYSPACES;
        Ok(Self {
            meta: db.keyspace(meta, KeyspaceCreateOptions::default)?,
            articles: db.keyspace(articles, KeyspaceCreateOptions::default)?,
            identities: db.keyspace(identities, KeyspaceCreateOptions::default)?,
            passages: db.keyspace(passages, KeyspaceCreateOptions::default)?,
            tokens: db.keyspace(tokens, KeyspaceCreateOptions::default)?,
            vectors: db.keyspace(vectors, KeyspaceCreateOptions::default)?,
            db,
            progress,
            profile,
            hybrid: None,
        })
    }

    fn batch(&self) -> WriteBatch {
        self.db.batch().durability(Some(PersistMode::SyncAll))
    }
    fn commit(&self, mut batch: WriteBatch, progress: Progress) -> Result<()> {
        batch.insert(&self.meta, "progress", serde_json::to_vec(&progress)?);
        batch.commit()?;
        Ok(())
    }
    fn advance(&mut self, batch: WriteBatch, progress: Progress) -> Result<()> {
        self.commit(batch, progress)?;
        self.progress = progress;
        Ok(())
    }
    pub fn stage(&self) -> Stage {
        self.progress.stage
    }
    pub fn profile(&self) -> &EmbeddingProfile {
        &self.profile
    }
    pub fn next_document(&self) -> DocumentId {
        DocumentId(self.progress.documents)
    }

    fn new_identity_key(&self, bytes: &[u8]) -> Result<Vec<u8>> {
        ensure!(
            bytes.len() <= MAX_ARTICLE_BYTES,
            "article exceeds package size limit"
        );
        let (source, key) = Record::parse(bytes)?.resource_id()?;
        let identity = serde_json::to_vec(&(source, key))?;
        ensure!(
            !self.identities.contains_key(&identity)?,
            "duplicate resource {source}/{key}"
        );
        Ok(identity)
    }

    fn insert_identity(&self, batch: &mut WriteBatch, bytes: &[u8]) -> Result<()> {
        batch.insert(
            &self.identities,
            self.new_identity_key(bytes)?,
            self.progress.documents.to_be_bytes(),
        );
        Ok(())
    }

    fn insert_article(&mut self, batch: &mut WriteBatch, bytes: &[u8]) -> Result<()> {
        self.insert_identity(batch, bytes)?;
        let key = self.progress.documents.to_be_bytes();
        if let Some(codec) = &mut self.hybrid {
            batch.insert(&self.articles, key, codec.encode(bytes)?);
        } else {
            batch.insert(&self.articles, key, bytes);
        }
        Ok(())
    }

    pub fn add_article(&mut self, article: &Article, prepared: &[PreparedPassage]) -> Result<()> {
        ensure!(
            self.hybrid.is_none(),
            "use grouped preparation for v3 workers"
        );
        ensure!(self.stage() == Stage::Preparing, "preparation is closed");
        let bytes = omnipotent_format::record::encode(article)?;
        let view = Record::parse(&bytes)?;
        let mut batch = self.batch();
        self.insert_article(&mut batch, &bytes)?;
        let mut progress = self.progress;
        progress.documents = progress
            .documents
            .checked_add(1)
            .context("too many articles")?;
        for passage in prepared {
            let SearchLocation::Article { node, start, end } = passage.entry.location else {
                anyhow::bail!("article requires an article passage location");
            };
            ensure!(
                passage.entry.resource == self.next_document()
                    && view.excerpt(node, start, end)? == passage.entry.text,
                "passage location does not match article text"
            );
            batch_len([passage.tokens.len()], omnipotent_embed::MAX_BATCH_SIZE)?;
            let location = PassageRef::new(passage.entry.resource, node, start, end)?;
            let key = progress.passages.to_be_bytes();
            batch.insert(&self.passages, key, location.bytes());
            let tokens: Vec<_> = passage.tokens.iter().copied().map(U32::new).collect();
            batch.insert(&self.tokens, key, tokens.as_bytes());
            progress.passages = progress
                .passages
                .checked_add(1)
                .context("too many passages")?;
        }
        self.advance(batch, progress)
    }

    pub fn finish_preparation(&mut self) -> Result<()> {
        ensure!(self.stage() == Stage::Preparing, "not preparing");
        self.advance(
            self.batch(),
            Progress {
                stage: Stage::Embedding,
                ..self.progress
            },
        )
    }

    fn checked_vector<'a>(&self, bytes: &'a [u8]) -> Result<&'a [F32]> {
        let values =
            <[F32]>::ref_from_bytes(bytes).map_err(|_| anyhow::anyhow!("invalid worker vector"))?;
        ensure!(
            values.len() == self.profile.dimensions,
            "worker vector width differs from profile"
        );
        Ok(values)
    }

    fn store_embeddings(
        &mut self,
        rows: impl IntoIterator<Item = (u64, [f32; DIMENSIONS])>,
    ) -> Result<()> {
        let mut batch = self.batch();
        let mut progress = self.progress;
        for (id, vector) in rows {
            let key = id.to_be_bytes();
            ensure!(
                self.tokens.contains_key(key)? && !self.vectors.contains_key(key)?,
                "embedding row is not pending"
            );
            let raw = vector.map(F32::new);
            batch.insert(
                &self.vectors,
                key,
                raw[..self.profile.dimensions].as_bytes(),
            );
            batch.remove(&self.tokens, key);
            progress.embedded += 1;
        }
        self.advance(batch, progress)
    }

    pub fn embed(&mut self, encoder: &Encoder, maximum: usize) -> Result<()> {
        self.embed_with_budget(encoder, maximum, BATCH_TOKENS)
    }

    pub fn embed_with_budget(
        &mut self,
        encoder: &Encoder,
        maximum: usize,
        budget: usize,
    ) -> Result<()> {
        ensure!(
            self.stage() == Stage::Embedding,
            "finish preparation before embedding"
        );
        batch_len_with_budget([], maximum, budget)?;
        let mut timing = EmbedTiming::default();
        let mut read = Duration::ZERO;
        let mut commit = Duration::ZERO;
        let mut batches = 0usize;
        let start = Instant::now();
        let mut descriptors = Vec::new();
        for row in self.tokens.iter() {
            let (id, bytes) = row.into_inner()?;
            ensure!(bytes.len() % 4 == 0, "invalid prepared token row");
            descriptors.push((
                u32::try_from(bytes.len() / 4)?,
                u64::from_be_bytes(id.as_ref().try_into()?),
            ));
        }
        eprintln!("sorting {} pending passages", descriptors.len());
        descriptors.sort_unstable();
        let sort = start.elapsed();
        let mut cursor = 0;
        while cursor < descriptors.len() {
            let start = Instant::now();
            let count = batch_len_with_budget(
                descriptors[cursor..].iter().map(|d| d.0 as usize),
                maximum,
                budget,
            )?;
            let batch = &descriptors[cursor..cursor + count];
            let rows = batch
                .iter()
                .map(|(_, id)| {
                    let bytes = self
                        .tokens
                        .get(id.to_be_bytes())?
                        .context("missing prepared tokens")?;
                    Ok(<[U32]>::ref_from_bytes(&bytes)
                        .map_err(|_| anyhow::anyhow!("invalid token row"))?
                        .iter()
                        .map(|token| token.get())
                        .collect())
                })
                .collect::<Result<Vec<_>>>()?;
            read += start.elapsed();
            let vectors = encoder.embed_timed(&rows, budget, &mut timing)?;
            ensure!(vectors.len() == count, "unexpected embedding batch size");
            let start = Instant::now();
            self.store_embeddings(batch.iter().map(|(_, id)| *id).zip(vectors))?;
            commit += start.elapsed();
            batches += 1;
            cursor += count;
            eprintln!(
                "embedded {}/{}",
                self.progress.embedded, self.progress.passages
            );
        }
        self.finish_embedding()?;
        eprintln!(
            "batch_tokens={budget} batches={batches} passages={cursor} tokens={} sort_ms={} read_ms={} inputs_ms={} forward_ms={} pooling_ms={} commit_ms={}",
            timing.tokens,
            sort.as_millis(),
            read.as_millis(),
            timing.inputs.as_millis(),
            timing.forward.as_millis(),
            timing.pooling.as_millis(),
            commit.as_millis()
        );
        Ok(())
    }

    pub fn finish_embedding(&mut self) -> Result<()> {
        ensure!(self.stage() == Stage::Embedding, "not embedding");
        ensure!(
            self.progress.embedded == self.progress.passages && self.tokens.is_empty()?,
            "embedding is incomplete"
        );
        self.advance(
            self.batch(),
            Progress {
                stage: Stage::Complete,
                ..self.progress
            },
        )
    }

    pub fn finalize(&self, out: &Path) -> Result<()> {
        ensure!(self.stage() == Stage::Complete, "ingestion is incomplete");
        output::write(self, out)
    }
}

pub fn merge(inputs: &[PathBuf], output: &Path) -> Result<Package> {
    ensure!(!inputs.is_empty(), "merge requires at least one input");
    let grouped = inputs[0].join(hybrid::MARKER).is_file();
    ensure!(
        inputs
            .iter()
            .all(|p| p.join(hybrid::MARKER).is_file() == grouped),
        "cannot mix grouped and legacy workers"
    );
    let mut target: Option<Package> = None;
    for path in inputs {
        let mut source = Package::open(path)?;
        ensure!(
            source.stage() == Stage::Complete,
            "merge requires a complete worker: {}",
            path.display()
        );
        if grouped {
            source.verify_hybrid()?;
        }
        let dict = source.meta.get("dictionary")?;
        let target = match target {
            Some(ref mut target) => target,
            None => target.insert(Package::create_inner(
                output,
                source.profile(),
                dict.as_deref(),
            )?),
        };
        ensure!(
            target.meta.get("dictionary")? == dict,
            "incompatible Zstd dictionaries"
        );
        ensure!(
            source.profile() == target.profile(),
            "embedding profiles differ"
        );
        let document_base = target.progress.documents;
        let mut articles = source.articles.iter().peekable();
        while articles.peek().is_some() {
            let mut batch = target.batch();
            let mut progress = target.progress;
            // The database only sees committed identities, so also reject duplicates
            // within this batch before writing either the articles or their progress.
            let mut pending = HashSet::new();
            let mut stored_bytes = 0;
            for row in articles.by_ref().take(256) {
                let (key, bytes) = row.into_inner()?;
                let id = u32::from_be_bytes(key.as_ref().try_into()?);
                ensure!(
                    id == progress.documents - document_base,
                    "non-contiguous article keys"
                );
                let identity = if let Some(codec) = &mut source.hybrid {
                    target.new_identity_key(&codec.decode(&bytes)?)?
                } else {
                    target.new_identity_key(&bytes)?
                };
                ensure!(
                    pending.insert(identity.clone()),
                    "duplicate resource identity in article batch"
                );
                let key = progress.documents.to_be_bytes();
                stored_bytes += bytes.len() + identity.len();
                batch.insert(&target.identities, identity, key);
                batch.insert(&target.articles, key, bytes);
                progress.documents = progress
                    .documents
                    .checked_add(1)
                    .context("too many articles")?;
                if stored_bytes >= 16 * 1024 * 1024 {
                    break;
                }
            }
            target.advance(batch, progress)?;
        }
        let mut passages = source.passages.iter();
        loop {
            let mut batch = target.batch();
            let mut progress = target.progress;
            for row in passages.by_ref().take(256) {
                let (key, payload) = row.into_inner()?;
                let mut remapped = Vec::with_capacity(payload.len());
                ensure!(
                    !payload.is_empty()
                        && payload.len() % 16 == 0
                        && (grouped || payload.len() == 16),
                    "invalid source spans"
                );
                for span in payload.as_chunks::<16>().0 {
                    let mut passage = *PassageRef::parse(span)?;
                    ensure!(
                        passage.resource().0 < source.progress.documents,
                        "unknown source document"
                    );
                    passage.remap(DocumentId(
                        document_base
                            .checked_add(passage.resource().0)
                            .context("article ID overflow")?,
                    ));
                    remapped.extend_from_slice(passage.bytes());
                }
                let vector = source.vectors.get(&key)?.context("missing source vector")?;
                source.checked_vector(&vector)?;
                let key = progress.passages.to_be_bytes();
                batch.insert(&target.passages, key, remapped);
                batch.insert(&target.vectors, key, vector);
                progress.passages += 1;
                progress.embedded += 1;
            }
            if progress.passages == target.progress.passages {
                break;
            }
            target.advance(batch, progress)?;
        }
    }
    let mut target = target.context("missing merge inputs")?;
    target.advance(
        target.batch(),
        Progress {
            stage: Stage::Complete,
            ..target.progress
        },
    )?;
    Ok(target)
}
