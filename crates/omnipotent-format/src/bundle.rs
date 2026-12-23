//! OMNIBIN v2, little endian: header, cluster boundaries, centroid Q30 inverse
//! norms, zero padding to 16 bytes, centroids, residual codebooks, PQ codes,
//! vectors, vector Q30 inverse norms, passage refs, u64 article offsets and records.
//! The reader borrows unaligned files; SIMD consumers copy into aligned buffers.
use crate::{DocumentId, Record, RecordError, package::PassageRef};
use alloc::{collections::BinaryHeap, vec, vec::Vec};
use core::{cmp::Ordering, mem::size_of};
use zerocopy::{
    FromBytes, Immutable, IntoBytes, KnownLayout, Unaligned,
    little_endian::{U32, U64},
};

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

// Wire widths used by the streaming reader, checked against the borrowed layout.
const HEADER_BYTES: usize = 32;
const BOOK_BYTES: usize = 65536;
const PASSAGE_BYTES: u64 = 16;
const _: () = assert!(size_of::<Header>() == HEADER_BYTES);
const _: () = assert!(size_of::<Books>() == BOOK_BYTES);
const _: () = assert!(size_of::<PassageRef>() == PASSAGE_BYTES as usize);

#[repr(C)]
#[derive(Clone, Copy, FromBytes, IntoBytes, Immutable, KnownLayout, Unaligned)]
pub struct Header {
    magic: [u8; 8],
    clusters: [u8; 4],
    articles: [u8; 4],
    model: [u8; 8],
    quantizer: [u8; 4],
    center_bits: u8,
    book_bits: u8,
    article_offset_bytes: u8,
    reserved: u8,
}

impl Header {
    pub fn new(clusters: u32, articles: u32, model: &str, center_bits: u8, book_bits: u8) -> Self {
        // Stable FNV-1a tag of the revision-qualified model name, not an integrity check.
        let tag = model.bytes().fold(0xcbf29ce484222325u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
        Self::from_tag(
            clusters,
            articles,
            tag.to_le_bytes(),
            center_bits,
            book_bits,
        )
    }
    fn from_tag(
        clusters: u32,
        articles: u32,
        model: [u8; 8],
        center_bits: u8,
        book_bits: u8,
    ) -> Self {
        Self {
            magic: MAGIC,
            clusters: clusters.to_le_bytes(),
            articles: articles.to_le_bytes(),
            model,
            quantizer: *b"PQ8I",
            center_bits,
            book_bits,
            article_offset_bytes: 8,
            reserved: 0,
        }
    }
    /// Retain the model identity when regrouping an existing integer bundle.
    pub fn regroup(&self, clusters: u32, articles: u32, center_bits: u8, book_bits: u8) -> Self {
        Self {
            clusters: clusters.to_le_bytes(),
            articles: articles.to_le_bytes(),
            center_bits,
            book_bits,
            ..*self
        }
    }
    pub fn center_bits(&self) -> u8 {
        self.center_bits
    }
    pub fn model_tag(&self) -> [u8; 8] {
        self.model
    }
    pub fn clusters(&self) -> usize {
        u32::from_le_bytes(self.clusters) as usize
    }
    pub fn article_count(&self) -> u32 {
        u32::from_le_bytes(self.articles)
    }
    pub fn directory_len(&self) -> usize {
        HEADER_BYTES + 4 + 8 * self.clusters() + self.padding()
    }
    pub fn padding(&self) -> usize {
        // The sentinel takes four bytes; each cluster adds two u32s.
        12 - 8 * (self.clusters() % 2)
    }
    pub fn parse(bytes: &[u8]) -> Result<Self, RecordError> {
        read_header(bytes)?.validate()
    }
    fn validate(self) -> Result<Self, RecordError> {
        if self.magic != MAGIC || self.quantizer != *b"PQ8I" || self.article_offset_bytes != 8 {
            return Err(RecordError::Version);
        }
        if self.clusters() > 256
            || self.book_bits > 14
            || self.center_bits > 14
            || self.reserved != 0
        {
            return Err(RecordError::Invalid);
        }
        Ok(self)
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
    dot_array(a, b)
}

fn dot_array<const N: usize>(a: &[i8; N], b: &[i8; N]) -> i32 {
    // Keep the loop explicit so Aeneas can translate the entire accumulation.
    let mut sum = 0;
    let mut i = 0;
    while i < N {
        sum += i32::from(a[i]) * i32::from(b[i]);
        i += 1;
    }
    sum
}

/// Q30 reciprocal length. A zero centroid has no directional preference.
pub fn inverse_norm(v: &Vector) -> u32 {
    let n = dot(v, v) as u64;
    (1u64 << 60).checked_div(n).unwrap_or(0).isqrt() as u32
}

fn lut_step(peak: i32) -> i32 {
    ((peak + 126) / 127).max(1)
}

fn normalized_score(projection: i32, norm: u32) -> i64 {
    i64::from(projection) * i64::from(norm)
}

fn candidate_score(bias: i64, sum: i32, step: i64) -> i64 {
    bias + i64::from(sum) * step
}

// Borrow the block: copying it inhibits packed multiply-add on x86-64.
fn query_block(query: &Vector, row: usize) -> &[i8; SUB_DIM] {
    let start = row * SUB_DIM;
    query[start..start + SUB_DIM].try_into().unwrap()
}

fn lut_entry(v: i32, step: i32) -> i8 {
    // The same divisor serves all 8192 entries. Shift the numerator by
    // 127 steps so even negative ties can use a nonnegative product.
    // For n <= 264000 and step <= 1033, n / 2^32 < 1 / step, so rounding
    // the reciprocal up cannot move the quotient across an integer.
    let reciprocal = 4_294_967_295i64 / i64::from(step) + 1;
    let n = v + step / 2 + 127 * step;
    (((i64::from(n) * reciprocal) >> 32) - 127) as i8
}

// Keep the scalar arithmetic and traversal identical in both variants. The
// extracted infallible loop has no callback or cancellation assumption.
macro_rules! fill_lut {
    ($query:ident, $books:ident, $lut:ident, $scratch:ident, $check:block) => {{
        let mut peak = 0;
        let mut row = 0;
        while row < SUBVECTORS {
            $check
            let q = query_block($query, row);
            let mut col = 0;
            while col < CODEWORDS {
                let value = dot_array(&$books[row][col], q);
                $scratch[row][col] = value;
                peak = peak.max(value.abs());
                col += 1;
            }
            row += 1;
        }
        let step = lut_step(peak);
        row = 0;
        while row < SUBVECTORS {
            $check
            let mut col = 0;
            while col < CODEWORDS {
                $lut[row][col] = lut_entry($scratch[row][col], step);
                col += 1;
            }
            row += 1;
        }
        step
    }};
}

/// Integer asymmetric distance table. Round to the nearest step, ties toward +infinity.
pub fn prepare_lut(
    query: &Vector,
    books: &Books,
    lut: &mut Lut,
    scratch: &mut [[i32; CODEWORDS]; SUBVECTORS],
) -> i32 {
    fill_lut!(query, books, lut, scratch, {})
}

/// Check once per subquantizer in each pass. On cancellation the caller must
/// discard both partial tables, not use them to score any rows.
pub fn prepare_lut_cancellable(
    query: &Vector,
    books: &Books,
    lut: &mut Lut,
    scratch: &mut [[i32; CODEWORDS]; SUBVECTORS],
    cancelled: impl Fn() -> bool,
) -> Option<i32> {
    Some(fill_lut!(query, books, lut, scratch, {
        if cancelled() {
            return None;
        }
    }))
}

// Keep byte bounds independent of the borrowed wire type.
fn section(input: &[u8], width: usize, count: usize) -> Result<(&[u8], &[u8]), RecordError> {
    let Some(n) = width.checked_mul(count) else {
        return Err(RecordError::Size);
    };
    if n > input.len() {
        return Err(RecordError::Size);
    }
    Ok(input.split_at(n))
}

// Keep the zerocopy boundary monomorphic. The section order and validation
// in the callers can then be extracted without zerocopy's recursive traits.
fn read_header(bytes: &[u8]) -> Result<Header, RecordError> {
    let (h, _) = Header::read_from_prefix(bytes).map_err(|_| RecordError::Size)?;
    Ok(h)
}

fn read_book(bytes: &[u8]) -> Result<&Books, RecordError> {
    Books::ref_from_bytes(bytes).map_err(|_| RecordError::Size)
}

fn read_words(bytes: &[u8]) -> Result<&[U32], RecordError> {
    view(bytes)
}

fn read_offsets(bytes: &[u8]) -> Result<&[U64], RecordError> {
    view(bytes)
}

fn read_vectors(bytes: &[u8]) -> Result<&[Vector], RecordError> {
    view(bytes)
}

fn read_codes(bytes: &[u8]) -> Result<&[Code], RecordError> {
    view(bytes)
}

fn read_passages(bytes: &[u8]) -> Result<&[PassageRef], RecordError> {
    view(bytes)
}

fn view<T: FromBytes + KnownLayout + Immutable + Unaligned>(
    bytes: &[u8],
) -> Result<&[T], RecordError> {
    <[T]>::ref_from_bytes(bytes).map_err(|_| RecordError::Size)
}

fn boundaries<T: Copy + Ord + Default, const ALLOW_EMPTY: bool>(
    offsets: &[T],
) -> Result<T, RecordError> {
    if offsets.is_empty() || offsets[0] != T::default() {
        return Err(RecordError::Invalid);
    }
    let mut valid = true;
    let mut i = 1;
    while i < offsets.len() {
        let prev = offsets[i - 1];
        let next = offsets[i];
        if ALLOW_EMPTY {
            // Vectorize the bounded cluster table; fail fast on large article tables.
            valid &= prev <= next;
        } else if prev >= next {
            return Err(RecordError::Invalid);
        }
        i += 1;
    }
    if !valid {
        return Err(RecordError::Invalid);
    }
    Ok(offsets[offsets.len() - 1])
}

fn row_count(table: &[U32]) -> Result<u32, RecordError> {
    Ok(boundaries::<_, true>(table)?.get())
}

fn arena_size(table: &[U64]) -> Result<u64, RecordError> {
    Ok(boundaries::<_, false>(table)?.get())
}

fn zero_padding(bytes: &[u8]) -> bool {
    bytes.iter().all(|&byte| byte == 0)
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
        let rest = &bytes[HEADER_BYTES..];
        let (table, rest) = section(rest, 4, header.clusters() + 1)?;
        let clusters = read_words(table)?;
        let rows = row_count(clusters)? as usize;
        let (norms, rest) = section(rest, 4, header.clusters())?;
        let center_norms = read_words(norms)?;
        let (padding, _) = section(rest, 1, header.padding())?;
        if !zero_padding(padding) {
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
        self.books_offset() + BOOK_BYTES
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
    /// Seek here and read two adjacent little-endian u64s, even on 32-bit hosts.
    pub fn article_pair_offset(&self, id: DocumentId) -> Result<u64, RecordError> {
        if id.0 >= self.header.article_count() {
            return Err(RecordError::Invalid);
        }
        Ok(self.index_end() + self.rows as u64 * PASSAGE_BYTES + u64::from(id.0) * 8)
    }
    /// Translate a stored boundary pair to a checked absolute file range.
    pub fn article_range(
        &self,
        id: DocumentId,
        pair: [u8; 16],
        file_len: u64,
    ) -> Result<core::ops::Range<u64>, RecordError> {
        let [start, end] = <[U64; 2]>::read_from_bytes(&pair).map_err(|_| RecordError::Size)?;
        self.checked_range(id, start.get(), end.get(), file_len)
    }
    fn checked_range(
        &self,
        id: DocumentId,
        start: u64,
        end: u64,
        file_len: u64,
    ) -> Result<core::ops::Range<u64>, RecordError> {
        let pair = self.article_pair_offset(id)?;
        let count = self.header.article_count();
        let arena = pair + (u64::from(count - id.0) + 1) * 8;
        if start >= end || (id.0 == 0 && start != 0) {
            return Err(RecordError::Invalid);
        }
        let stop = arena.checked_add(end).ok_or(RecordError::Size)?;
        if stop > file_len || (id.0 + 1 == count && stop != file_len) {
            return Err(RecordError::Size);
        }
        Ok(arena + start..stop)
    }
}

fn article_slice(bytes: &[u8], start: u64, end: u64) -> Result<&[u8], RecordError> {
    // Bound both offsets against the actual slice before narrowing on 32-bit targets.
    if start >= end || end > bytes.len() as u64 {
        return Err(RecordError::Size);
    }
    Ok(&bytes[start as usize..end as usize])
}

// The v2 body is columnar. Keep its entire byte traversal independent of
// zerocopy so bounds and field order can be checked on the production path.
struct Payload<'a> {
    centroids: &'a [u8],
    books: &'a [u8],
    codes: &'a [u8],
    vectors: &'a [u8],
    norms: &'a [u8],
    passages: &'a [u8],
    offsets: &'a [u8],
    articles: &'a [u8],
}

fn payload(
    bytes: &[u8],
    clusters: usize,
    rows: usize,
    offsets: usize,
) -> Result<Payload<'_>, RecordError> {
    let (centroids, rest) = section(bytes, DIMENSIONS, clusters)?;
    let (books, rest) = section(rest, BOOK_BYTES, 1)?;
    let (codes, rest) = section(rest, SUBVECTORS, rows)?;
    let (vectors, rest) = section(rest, DIMENSIONS, rows)?;
    let (norms, rest) = section(rest, 4, rows)?;
    let (passages, rest) = section(rest, PASSAGE_BYTES as usize, rows)?;
    let (offsets, articles) = section(rest, 8, offsets)?;
    Ok(Payload {
        centroids,
        books,
        codes,
        vectors,
        norms,
        passages,
        offsets,
        articles,
    })
}

pub struct Bundle<'a> {
    directory: Directory<'a>,
    centroids: &'a [Vector],
    codebooks: &'a Books,
    codes: &'a [Code],
    vectors: &'a [Vector],
    norms: &'a [U32],
    passages: &'a [PassageRef],
    article_offsets: &'a [U64],
    articles: &'a [u8],
}
impl<'a> Bundle<'a> {
    pub fn parse(bytes: &'a [u8]) -> Result<Self, RecordError> {
        let directory = Directory::parse(bytes)?;
        let na = directory.header.article_count() as usize;
        let body = payload(
            &bytes[directory.header.directory_len()..],
            directory.header.clusters(),
            directory.rows,
            na.checked_add(1).ok_or(RecordError::Size)?,
        )?;
        let article_offsets = read_offsets(body.offsets)?;
        if arena_size(article_offsets)? != body.articles.len() as u64 {
            return Err(RecordError::Size);
        }
        Ok(Self {
            directory,
            centroids: read_vectors(body.centroids)?,
            codebooks: read_book(body.books)?,
            codes: read_codes(body.codes)?,
            vectors: read_vectors(body.vectors)?,
            norms: read_words(body.norms)?,
            passages: read_passages(body.passages)?,
            article_offsets,
            articles: body.articles,
        })
    }
    /// Stored residual words and the binary scale exponent: value = byte / 2^bits.
    pub fn codebooks(&self) -> (&'a Books, u8) {
        (self.codebooks, self.directory.header.book_bits)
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
        let start = offsets.next().ok_or(RecordError::Invalid)?.get();
        let end = offsets.next().ok_or(RecordError::Invalid)?.get();
        article_slice(self.articles, start, end)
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
            let score = normalized_score(dot(query, center), d.center_norms[id].get());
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
                        score: candidate_score(bias, approx, step),
                    },
                );
            }
        }
        let mut hits = candidates.into_vec();
        for hit in &mut hits {
            let i = hit.row as usize;
            hit.score = normalized_score(dot(query, &self.vectors[i]), self.norms[i].get());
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

#[cfg(test)]
mod tests {
    use super::{lut_entry, lut_step};

    #[test]
    fn reciprocal_matches_euclidean_rounding_at_every_transition() {
        for step in 1..=lut_step(131072) {
            let limit = (127 * step).min(131072);
            for q in -127..=127 {
                let threshold = q * step - step / 2;
                for v in [threshold - 1, threshold, threshold + 1] {
                    let v = v.clamp(-limit, limit);
                    assert_eq!(
                        i32::from(lut_entry(v, step)),
                        (v + step / 2).div_euclid(step),
                        "v={v}, step={step}"
                    );
                }
            }
        }
    }
}
