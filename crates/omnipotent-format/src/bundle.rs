//! Internal PQ8 search columns: header, cluster boundaries, centroid Q30 inverse
//! norms, zero padding to 16 bytes, centroids, residual codebooks, PQ codes,
//! vectors and vector Q30 inverse norms.
//! The reader borrows unaligned files; SIMD consumers copy into aligned buffers.
use crate::{DocumentId, Record, RecordError, package::PassageRef};
use alloc::{collections::BinaryHeap, vec, vec::Vec};
use core::{cmp::Ordering, mem::size_of};
use zerocopy::{
    FromBytes, Immutable, IntoBytes, KnownLayout, Unaligned,
    little_endian::{U32, U64},
};

micropq::define_pq8_prefix!();

const PASSAGE_BYTES: u64 = 16;
const _: () = assert!(size_of::<PassageRef>() == PASSAGE_BYTES as usize);
fn normalized_score(projection: i32, norm: u32) -> i64 {
    i64::from(projection) * i64::from(norm)
}

fn candidate_score(bias: i64, sum: i32, step: i64) -> i64 {
    bias + i64::from(sum) * step
}

fn read_book(bytes: &[u8]) -> Result<&Books, RecordError> {
    Books::ref_from_bytes(bytes).map_err(|_| RecordError::Size)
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

fn arena_size(table: &[U64]) -> Result<u64, RecordError> {
    Ok(boundaries::<_, false>(table)?.get())
}

impl Directory<'_> {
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
