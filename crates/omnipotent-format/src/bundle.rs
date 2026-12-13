//! OMNIBIN v2, little endian: header, cluster boundaries, centroid Q30 inverse
//! norms, zero padding to 16 bytes, centroids, residual codebooks, PQ codes,
//! vectors, vector Q30 inverse norms, passage refs, article offsets and records.
//! The reader borrows unaligned files; SIMD consumers copy into aligned buffers.
use crate::{DocumentId, Record, RecordError, package::PassageRef};
use alloc::{collections::BinaryHeap, vec, vec::Vec};
use core::{cmp::Ordering, mem::size_of};
use zerocopy::{FromBytes, Immutable, IntoBytes, KnownLayout, Unaligned, little_endian::U32};

const MAGIC: [u8; 8] = *b"OMNIBIN\x02";
pub const DIMENSIONS: usize = 256;
pub const SUBVECTORS: usize = 32;
pub const CODEWORDS: usize = 256;
pub const SUB_DIM: usize = DIMENSIONS / SUBVECTORS;
pub type Vector = [i8; DIMENSIONS];
pub type Code = [u8; SUBVECTORS];
pub type Codebook = [[i8; SUB_DIM]; CODEWORDS];
pub type Books = [Codebook; SUBVECTORS];
pub type Lut = [[i8; CODEWORDS]; SUBVECTORS];

#[repr(C)]
#[derive(Clone, Copy, FromBytes, IntoBytes, Immutable, KnownLayout, Unaligned)]
pub struct Header {
    magic: [u8; 8],
    clusters: U32,
    articles: U32,
    model: [u8; 8],
    quantizer: [u8; 4],
    center_bits: u8,
    book_bits: u8,
    reserved: [u8; 2],
}

impl Header {
    pub fn new(clusters: u32, articles: u32, model: &str, center_bits: u8, book_bits: u8) -> Self {
        // Stable FNV-1a tag of the revision-qualified model name, not an integrity check.
        let tag = model.bytes().fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
        Self {
            magic: MAGIC,
            clusters: U32::new(clusters),
            articles: U32::new(articles),
            model: tag.to_le_bytes(),
            quantizer: *b"PQ8I",
            center_bits,
            book_bits,
            reserved: [0; 2],
        }
    }
    /// Retain the model identity when regrouping an existing integer bundle.
    pub fn regroup(&self, clusters: u32, articles: u32, center_bits: u8, book_bits: u8) -> Self {
        Self {
            clusters: U32::new(clusters),
            articles: U32::new(articles),
            center_bits,
            book_bits,
            ..*self
        }
    }
    pub fn model_tag(&self) -> [u8; 8] {
        self.model
    }
    pub fn clusters(&self) -> usize {
        self.clusters.get() as usize
    }
    pub fn directory_len(&self) -> usize {
        (size_of::<Self>() + 4 + 8 * self.clusters()).next_multiple_of(16)
    }
    pub fn padding(&self) -> usize {
        self.directory_len() - (size_of::<Self>() + 4 + 8 * self.clusters())
    }
    pub fn parse(bytes: &[u8]) -> Result<Self, RecordError> {
        let (h, _) = Self::read_from_prefix(bytes).map_err(|_| RecordError::Size)?;
        if h.magic != MAGIC || h.quantizer != *b"PQ8I" {
            return Err(RecordError::Version);
        }
        if h.clusters() > 256 || h.book_bits > 14 || h.center_bits > 14 || h.reserved != [0; 2] {
            return Err(RecordError::Invalid);
        }
        Ok(h)
    }
    // Common Q14 domain so candidate scores can be compared across bundles.
    pub fn bias(&self, projection: i32) -> i64 {
        i64::from(projection) << (14 - self.center_bits)
    }
    pub fn step(&self, step: i32) -> i64 {
        i64::from(step) << (14 - self.book_bits)
    }
}

/// Quantize a finite normalized embedding on the producer/client, never on the reader.
pub fn quantize(v: &[f32; DIMENSIONS]) -> Result<Vector, RecordError> {
    let peak = v.iter().map(|x| x.abs()).fold(0f32, f32::max);
    if peak == 0. || !v.iter().all(|x| x.is_finite()) {
        return Err(RecordError::Invalid);
    }
    Ok(v.map(|x| (x / peak * 127. + 0.5f32.copysign(x)) as i8))
}

pub fn dot(a: &Vector, b: &Vector) -> i32 {
    a.iter()
        .zip(b)
        .map(|(&x, &y)| i32::from(x) * i32::from(y))
        .sum()
}

/// Q30 reciprocal length. A zero centroid has no directional preference.
pub fn inverse_norm(v: &Vector) -> u32 {
    let n = dot(v, v) as u64;
    (1u64 << 60).checked_div(n).unwrap_or(0).isqrt() as u32
}

/// Integer asymmetric distance table. Round to the nearest step, ties toward +infinity.
pub fn prepare_lut(
    query: &Vector,
    books: &Books,
    lut: &mut Lut,
    scratch: &mut [[i32; CODEWORDS]; SUBVECTORS],
) -> i32 {
    let mut peak = 0;
    for ((book, q), out) in books
        .iter()
        .zip(query.chunks_exact(SUB_DIM))
        .zip(scratch.iter_mut())
    {
        for (word, value) in book.iter().zip(out) {
            *value = word
                .iter()
                .zip(q)
                .map(|(&x, &y)| i32::from(x) * i32::from(y))
                .sum();
            peak = peak.max(value.abs());
        }
    }
    let step = ((peak + 126) / 127).max(1);
    for (out, &v) in lut.iter_mut().flatten().zip(scratch.iter().flatten()) {
        *out = (v + step / 2).div_euclid(step) as i8;
    }
    step
}

fn take<'a, T: FromBytes + KnownLayout + Immutable + Unaligned>(
    rest: &mut &'a [u8],
    count: usize,
) -> Result<&'a [T], RecordError> {
    let n = size_of::<T>().checked_mul(count).ok_or(RecordError::Size)?;
    let (bytes, tail) = rest.split_at_checked(n).ok_or(RecordError::Size)?;
    *rest = tail;
    <[T]>::ref_from_bytes(bytes).map_err(|_| RecordError::Size)
}
fn boundaries(offsets: &[U32], allow_empty: bool) -> Result<usize, RecordError> {
    if offsets[0].get() != 0
        || offsets
            .windows(2)
            .any(|w| w[0].get() > w[1].get() || (!allow_empty && w[0] == w[1]))
    {
        return Err(RecordError::Invalid);
    }
    Ok(offsets[offsets.len() - 1].get() as usize)
}

/// Small prefix sufficient for a streaming reader to locate all search sections.
pub struct Directory<'a> {
    pub header: Header,
    pub clusters: &'a [U32],
    pub center_norms: &'a [U32],
    pub rows: usize,
}
impl<'a> Directory<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, RecordError> {
        let header = Header::parse(bytes)?;
        let mut rest = &bytes[size_of::<Header>()..];
        let clusters = take::<U32>(&mut rest, header.clusters() + 1)?;
        let rows = boundaries(clusters, true)?;
        let center_norms = take(&mut rest, header.clusters())?;
        if take::<u8>(&mut rest, header.padding())?
            .iter()
            .any(|&x| x != 0)
        {
            return Err(RecordError::Invalid);
        }
        Ok(Self {
            header,
            clusters,
            center_norms,
            rows,
        })
    }
    pub fn books_offset(&self) -> usize {
        self.header.directory_len() + self.header.clusters() * DIMENSIONS
    }
    pub fn codes_offset(&self) -> usize {
        self.books_offset() + size_of::<Books>()
    }
    pub fn vectors_offset(&self) -> u64 {
        self.codes_offset() as u64 + self.rows as u64 * SUBVECTORS as u64
    }
    pub fn norms_offset(&self) -> u64 {
        self.vectors_offset() + self.rows as u64 * DIMENSIONS as u64
    }
    pub fn index_end(&self) -> u64 {
        self.norms_offset() + self.rows as u64 * 4
    }
}

pub struct Bundle<'a> {
    directory: Directory<'a>,
    centroids: &'a [Vector],
    codebooks: &'a Books,
    codes: &'a [Code],
    vectors: &'a [Vector],
    norms: &'a [U32],
    passages: &'a [PassageRef],
    article_offsets: &'a [U32],
    articles: &'a [u8],
}
impl<'a> Bundle<'a> {
    pub fn parse(mut bytes: &'a [u8]) -> Result<Self, RecordError> {
        let directory = Directory::parse(bytes)?;
        let rows = directory.rows;
        let na = directory.header.articles.get() as usize;
        bytes = &bytes[directory.header.directory_len()..];
        let centroids = take(&mut bytes, directory.header.clusters())?;
        let codebooks = &take(&mut bytes, 1)?[0];
        let codes = take(&mut bytes, rows)?;
        let vectors = take(&mut bytes, rows)?;
        let norms = take(&mut bytes, rows)?;
        let passages = take(&mut bytes, rows)?;
        let article_offsets = take::<U32>(&mut bytes, na.checked_add(1).ok_or(RecordError::Size)?)?;
        if boundaries(article_offsets, false)? != bytes.len() {
            return Err(RecordError::Size);
        }
        Ok(Self {
            directory,
            centroids,
            codebooks,
            codes,
            vectors,
            norms,
            passages,
            article_offsets,
            articles: bytes,
        })
    }
    pub fn codes(&self) -> &'a [Code] {
        self.codes
    }
    pub fn vectors(&self) -> &'a [Vector] {
        self.vectors
    }
    pub fn passages(&self) -> &'a [PassageRef] {
        self.passages
    }
    pub fn article_count(&self) -> usize {
        self.article_offsets.len() - 1
    }
    pub fn article(&self, id: DocumentId) -> Result<Record<'a>, RecordError> {
        Record::parse(self.article_bytes(id)?)
    }
    pub fn article_bytes(&self, id: DocumentId) -> Result<&'a [u8], RecordError> {
        let mut offsets = self.article_offsets.iter().skip(id.0 as usize);
        let start = offsets.next().ok_or(RecordError::Invalid)?.get() as usize;
        let end = offsets.next().ok_or(RecordError::Invalid)?.get() as usize;
        Ok(&self.articles[start..end])
    }

    /// Scores are cosine ranks: Q30 times the query length times cosine similarity.
    pub fn search(
        &self,
        query: &Vector,
        probes: usize,
        shortlist: usize,
        k: usize,
    ) -> Result<Vec<Hit>, RecordError> {
        if query.iter().all(|&x| x == 0) || k == 0 || shortlist < k || probes == 0 {
            return Err(RecordError::Invalid);
        }
        if self.codes.is_empty() {
            return Ok(Vec::new());
        }
        let d = &self.directory;
        let mut clusters = BinaryHeap::new();
        for (id, center) in self.centroids.iter().enumerate() {
            let score = i64::from(dot(query, center)) * i64::from(d.center_norms[id].get());
            keep(
                &mut clusters,
                probes,
                Hit {
                    row: id as u32,
                    score,
                },
            );
        }
        let mut lut = [[0; CODEWORDS]; SUBVECTORS];
        let mut scratch = vec![[0; CODEWORDS]; SUBVECTORS];
        let step = d.header.step(prepare_lut(
            query,
            self.codebooks,
            &mut lut,
            scratch.as_mut_slice().try_into().unwrap(),
        ));
        let mut candidates = BinaryHeap::new();
        for cluster in clusters {
            let i = cluster.row as usize;
            let bias = d.header.bias(dot(query, &self.centroids[i]));
            for row in d.clusters[i].get()..d.clusters[i + 1].get() {
                let approx: i32 = lut
                    .iter()
                    .zip(&self.codes[row as usize])
                    .map(|(table, &code)| i32::from(table[code as usize]))
                    .sum();
                keep(
                    &mut candidates,
                    shortlist,
                    Hit {
                        row,
                        score: bias + i64::from(approx) * step,
                    },
                );
            }
        }
        let mut hits = candidates.into_vec();
        for hit in &mut hits {
            let i = hit.row as usize;
            hit.score = i64::from(dot(query, &self.vectors[i])) * i64::from(self.norms[i].get());
        }
        hits.sort_unstable();
        hits.truncate(k);
        Ok(hits)
    }
}
fn keep(heap: &mut BinaryHeap<Hit>, limit: usize, hit: Hit) {
    if heap.len() < limit {
        heap.push(hit);
    } else if let Some(mut worst) = heap.peek_mut()
        && hit < *worst
    {
        *worst = hit;
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub row: u32,
    pub score: i64,
}
impl Ord for Hit {
    fn cmp(&self, other: &Self) -> Ordering {
        other.score.cmp(&self.score).then(self.row.cmp(&other.row))
    }
}
impl PartialOrd for Hit {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
