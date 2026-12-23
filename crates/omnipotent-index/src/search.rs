use super::*;
use omnipotent_format::bundle::Code;

fn keep<const N: usize>(heap: &mut BinaryHeap<Rank, Max, N>, limit: usize, item: Rank) {
    if heap.len() < limit {
        heap.push(item).unwrap();
    } else if item < *heap.peek().unwrap() {
        *heap.peek_mut().unwrap() = item;
    }
}

/// Ranges are emitted in ascending (bundle, row) order.
#[derive(Clone, Copy)]
pub struct Batch {
    slot: u16,
    first: u32,
    bias: i64,
    step: i64,
}

impl Batch {
    /// A scan of one contiguous list with a common unscaled lookup table.
    pub fn unscaled(first: u32) -> Self {
        Self {
            slot: 0,
            first,
            bias: 0,
            step: 1,
        }
    }
}

fn negative_score(bias: i64, step: i64, sum: i32) -> i64 {
    -(bias + step * i64::from(sum))
}

fn cutoff_delta(negative: i64, bias: i64, shift: u32) -> i64 {
    (-negative - bias) >> shift
}

#[inline(always)]
fn lookup_sum(lut: &Lut, code: &Code) -> i32 {
    let mut sum = 0i32;
    let mut i = 0;
    // Interleave the two halves so independent table loads can overlap.
    while i < 16 {
        sum += i32::from(lut[i][code[i] as usize]);
        sum += i32::from(lut[i + 16][code[i + 16] as usize]);
        i += 1;
    }
    sum
}

/// A specialized PQ lookup must return the exact signed sum of the 32
/// entries `lut[i][code[i]]`. Ranking and cutoff handling stay in Rust.
pub trait Lookup {
    fn sum(&self, lut: &Lut, code: &Code) -> i32;
}

impl Lookup for Scalar {
    #[inline(always)]
    fn sum(&self, lut: &Lut, code: &Code) -> i32 {
        lookup_sum(lut, code)
    }
}

fn cutoff_parts(step: i64) -> (u32, i32) {
    let shift = step.trailing_zeros();
    (shift, (step >> shift) as i32)
}

fn threshold(worst: Option<i64>, bias: i64, shift: u32, divisor: i32) -> i32 {
    let Some(negative) = worst else {
        return i32::MIN;
    };
    let delta = cutoff_delta(negative, bias, shift);
    // Divisor <= 1033, so both clamp endpoints remain beyond any 32-byte sum.
    (delta.clamp(i32::MIN as i64, i32::MAX as i64) as i32).div_euclid(divisor)
}

#[inline(always)]
fn candidate(batch: Batch, i: usize, sum: i32, worst: i32) -> Option<Rank> {
    if sum > worst {
        Some(Rank {
            negative: negative_score(batch.bias, batch.step, sum),
            slot: batch.slot,
            id: batch.first + i as u32,
            projection: 0,
        })
    } else {
        None
    }
}

pub struct Candidates {
    heap: BinaryHeap<Rank, Max, MAX_SHORTLIST>,
    limit: usize,
    updates: u32,
}
impl Candidates {
    pub const NEW: Self = Self {
        heap: BinaryHeap::new(),
        // Zero initialization keeps the large static workspace in BSS.
        limit: 0,
        updates: 0,
    };
    pub fn reset(&mut self, limit: usize) {
        assert!((10..=MAX_SHORTLIST).contains(&limit));
        self.heap.clear();
        self.limit = limit;
        self.updates = 0;
    }
    pub fn updates(&self) -> u32 {
        self.updates
    }
    pub fn same_ranks(&self, other: &Self) -> bool {
        self.heap.len() == other.heap.len()
            && self.heap.iter().all(|r| other.heap.iter().any(|x| x == r))
    }
    /// A row excluded from a worker's local top K cannot be in the global top K.
    pub fn merge(&mut self, other: &Self) {
        assert_eq!(self.limit, other.limit);
        self.updates = self.updates.saturating_add(other.updates);
        for &item in other.heap.iter() {
            keep(&mut self.heap, self.limit, item);
        }
    }
    /// Score pages in ascending (slot, row) order between reset and merge.
    pub fn score(&mut self, batch: Batch, lut: &Lut, codes: &[Code]) {
        assert!(self.limit != 0);
        scan_bounded(self, batch, lut, codes);
    }

    /// Same ordering and reset requirements as `score`, with a prepared lookup.
    #[inline(always)]
    pub fn score_with(&mut self, batch: Batch, lut: &Lut, codes: &[Code], lookup: &impl Lookup) {
        assert!(self.limit != 0);
        scan_with(self, batch, lut, codes, lookup);
    }
}

// The scan needs only the full heap's worst score and an unconditional
// insertion of a candidate already known to qualify.
trait Frontier {
    fn worst(&self) -> Option<i64>;
    fn accept(&mut self, rank: Rank);
}

// Keep the capacity decision in the extracted code. Only the underlying
// max-heap primitives and the diagnostic counter live in the adapter.
trait MaxQueue {
    fn len(&self) -> usize;
    fn capacity(&self) -> usize;
    fn maximum(&self) -> Rank;
    fn push_rank(&mut self, rank: Rank);
    fn replace_max(&mut self, rank: Rank);
}

impl MaxQueue for Candidates {
    fn len(&self) -> usize {
        self.heap.len()
    }
    fn capacity(&self) -> usize {
        self.limit
    }
    fn maximum(&self) -> Rank {
        *self.heap.peek().unwrap()
    }
    fn push_rank(&mut self, rank: Rank) {
        self.heap.push(rank).unwrap();
        self.updates = self.updates.saturating_add(1);
    }
    fn replace_max(&mut self, rank: Rank) {
        *self.heap.peek_mut().unwrap() = rank;
        self.updates = self.updates.saturating_add(1);
    }
}

impl<T: MaxQueue> Frontier for T {
    #[inline(always)]
    fn worst(&self) -> Option<i64> {
        if self.len() < self.capacity() {
            None
        } else {
            Some(self.maximum().negative)
        }
    }

    #[inline(always)]
    fn accept(&mut self, rank: Rank) {
        if self.len() < self.capacity() {
            self.push_rank(rank);
        } else {
            self.replace_max(rank);
        }
    }
}

#[inline(always)]
fn scan_bounded(top: &mut impl MaxQueue, batch: Batch, lut: &Lut, codes: &[Code]) {
    scan_page(top, batch, lut, codes);
}

#[inline(always)]
fn scan_page(top: &mut impl Frontier, batch: Batch, lut: &Lut, codes: &[Code]) {
    scan_with(top, batch, lut, codes, &Scalar);
}

#[inline(always)]
fn scan_with(
    top: &mut impl Frontier,
    batch: Batch,
    lut: &Lut,
    mut codes: &[Code],
    lookup: &impl Lookup,
) {
    // Floor division is exact for negative deltas. Equal scores keep the
    // earlier slot/row. Only a heap update changes this batch's cutoff.
    let (shift, divisor) = cutoff_parts(batch.step);
    let mut worst = threshold(top.worst(), batch.bias, shift, divisor);
    let mut i = 0;
    while !codes.is_empty() {
        if let Some(rank) = candidate(batch, i, lookup.sum(lut, &codes[0]), worst) {
            top.accept(rank);
            worst = threshold(top.worst(), batch.bias, shift, divisor);
        }
        i += 1;
        codes = &codes[1..];
    }
}

fn routing_rank(slot: u16, id: u32, dot: i32, norm: u32, leaf: bool) -> Rank {
    Rank {
        negative: -(i64::from(dot) * i64::from(norm)),
        slot,
        id,
        projection: if leaf { dot } else { 0 },
    }
}

// Separate access to mounted records and the fixed-capacity workspace from
// enumeration and selection. A missing slot has zero records, not a new ID.
trait RootSource {
    fn count(&self, slot: usize) -> usize;
    fn project(&self, slot: usize, id: usize) -> (i32, u32);
}

struct RootViews<'a, K, C> {
    cancelled: &'a C,
    views: &'a [Option<Mounted<'a>>],
    kernel: &'a K,
    query: &'a Vector,
}

impl<K, C> RootViews<'_, K, C> {
    fn records(&self, slot: usize) -> &[[u8; ROOT]] {
        self.views[slot]
            .as_ref()
            .map_or(&[], |m| m.roots.as_chunks::<ROOT>().0)
    }
}

impl<K: Kernel, C: Fn() -> bool> RootSource for RootViews<'_, K, C> {
    fn count(&self, slot: usize) -> usize {
        // Stop projecting at the next slot. The caller checks the latched
        // cancellation before using any of the partial routing results.
        if (self.cancelled)() {
            0
        } else {
            self.records(slot).len()
        }
    }

    fn project(&self, slot: usize, id: usize) -> (i32, u32) {
        let r = &self.records(slot)[id];
        (self.kernel.dot(self.query, vector(&r[4..])), word(r))
    }
}

trait RootBuffer {
    fn reset(&mut self);
    fn append(&mut self, rank: Rank);
    fn sort_by_rank(&mut self);
    fn shorten(&mut self, limit: usize);
    fn sort_by_location(&mut self);
}

impl RootBuffer for Vec<Rank, MAX_ROOTS> {
    fn reset(&mut self) {
        self.clear();
    }

    fn append(&mut self, rank: Rank) {
        self.push(rank).expect("at most 32 roots per slot");
    }

    fn sort_by_rank(&mut self) {
        self.sort_unstable();
    }

    fn shorten(&mut self, limit: usize) {
        self.truncate(limit);
    }

    fn sort_by_location(&mut self) {
        self.sort_unstable_by_key(|r| (r.slot, r.id));
    }
}

fn select_roots(source: &impl RootSource, slots: usize, limit: usize, roots: &mut impl RootBuffer) {
    roots.reset();
    let mut slot = 0;
    while slot < slots {
        let n = source.count(slot);
        let mut id = 0;
        while id < n {
            let (proj, norm) = source.project(slot, id);
            roots.append(routing_rank(slot as u16, id as u32, proj, norm, false));
            id += 1;
        }
        slot += 1;
    }
    roots.sort_by_rank();
    roots.shorten(limit);
    roots.sort_by_location();
}

// Snapshot the row identity before chunk advances the cursor. A window
// can be transferred to a worker only after its last selected range.
fn dispatch_chunk(
    span: &mut Span,
    base: u64,
    start: u64,
    len: usize,
    step: i64,
    next_fits: bool,
    send: &mut impl FnMut(Batch, core::ops::Range<usize>, bool),
) -> (u32, bool) {
    let batch = Batch {
        slot: span.slot,
        first: span.first,
        bias: span.bias,
        step,
    };
    let (rows, bytes) = storage::chunk(span, base, start, len);
    let more = span.first == span.end && next_fits;
    send(batch, bytes, more);
    (rows, more)
}

fn leaf_span(rank: Rank, first: u32, end: u32, bias: i64) -> Span {
    Span {
        slot: rank.slot,
        leaf: rank.id as u16,
        first,
        end,
        bias,
    }
}

// Always join delegated pages before relinquishing the workspace, even on
// I/O failure, cancellation or dropping a suspended search future.
struct Scan<'a, K: Kernel> {
    kernel: &'a mut K,
    heap: &'a mut Candidates,
}
impl<K: Kernel> Drop for Scan<'_, K> {
    fn drop(&mut self) {
        self.kernel.finish_scan(self.heap);
    }
}

impl Index<'_> {
    /// Sources have stable slot numbers; absent slots are skipped. `scan_bytes`
    /// caps PQ payload, not routing traffic, block rounding or vector reranking.
    pub async fn search(
        &self,
        io: &mut [impl Storage],
        work: &mut Work,
        kernel: &mut impl Kernel,
        q: &Vector,
        budget: Budget,
    ) -> Result<Results, Error> {
        self.search_cancellable(io, work, kernel, q, budget, || false)
            .await
    }

    /// Cooperative search. `cancelled` must stay true once set, e.g.
    /// `|| token.is_cancelled()`. An outstanding storage operation must
    /// complete or implement its own checkpoints. Never returns partial hits.
    pub async fn search_cancellable<K: Kernel>(
        &self,
        io: &mut [impl Storage],
        work: &mut Work,
        kernel: &mut K,
        q: &Vector,
        budget: Budget,
        cancelled: impl Fn() -> bool,
    ) -> Result<Results, Error> {
        let check = || {
            if cancelled() {
                Err(Error::Cancelled)
            } else {
                Ok(())
            }
        };
        check()?;
        if io.len() != self.slots
            || budget.roots == 0
            || !(1..=MAX_LISTS).contains(&budget.lists)
            || !(10..=MAX_SHORTLIST).contains(&budget.shortlist)
            || budget.scan_bytes < 32
            || !budget.block_bytes.is_power_of_two()
            || q.iter().all(|&x| x == 0)
        {
            return Err(Error::Invalid);
        }
        let block = u64::from(budget.block_bytes);
        let mut stats = Stats::default();
        let Work {
            books,
            lut,
            scratch,
            page,
            roots,
            leaves,
            spans,
            heap,
        } = work;
        leaves.clear();
        spans.clear();
        heap.reset(budget.shortlist);
        kernel.begin(Phase::Route);
        // Decode and validate each directory once, not once per candidate read.
        let mut views: [Option<Mounted<'_>>; MAX_SOURCES] = core::array::from_fn(|_| None);
        for (slot, view) in views[..self.slots].iter_mut().enumerate() {
            check()?;
            *view = self.mounted(slot)?;
        }
        select_roots(
            &RootViews {
                cancelled: &cancelled,
                views: &views,
                kernel,
                query: q,
            },
            self.slots,
            budget.roots,
            roots,
        );
        check()?;
        for r in roots.iter() {
            check()?;
            let slot = r.slot as usize;
            let m = views[slot].as_ref().ok_or(Error::Invalid)?;
            let (first, n) = root_group(m.dir.header.clusters(), r.id as usize);
            let at = m.dir.header.directory_len() + first * 256;
            let fetched = m
                .fetch(
                    &mut io[slot],
                    slot,
                    at as u64,
                    &mut page[..n * 256],
                    &mut stats,
                    block,
                )
                .await;
            check()?;
            fetched?;
            for j in 0..n {
                let i = first + j;
                if m.dir.clusters[i] == m.dir.clusters[i + 1] {
                    continue;
                }
                let proj = kernel.dot(q, vector(&page[j * 256..]));
                keep(
                    leaves,
                    budget.lists,
                    routing_rank(r.slot, i as u32, proj, m.dir.center_norms[i].get(), true),
                );
            }
        }
        // Pop worst first. Budget is consumed in relevance order before sorting
        // the selected ranges into physical read order. Never truncate a row.
        while let Some(r) = leaves.pop() {
            if leaves.len() % 32 == 0 {
                check()?;
            }
            let m = views[r.slot as usize].as_ref().ok_or(Error::Invalid)?;
            let leaf = r.id as usize;
            spans
                .push(leaf_span(
                    r,
                    m.dir.clusters[leaf].get(),
                    m.dir.clusters[leaf + 1].get(),
                    m.dir.header.bias(r.projection),
                ))
                .map_err(|_| Error::Budget)?;
        }
        spans.reverse();
        let mut remaining = budget.scan_bytes / 32;
        let mut used = 0;
        for s in spans.iter_mut() {
            if remaining == 0 {
                break;
            }
            remaining = storage::trim(s, remaining);
            used += 1;
        }
        spans.truncate(used);
        spans.sort_unstable_by_key(|s| (s.slot, s.leaf));
        stats.lists = used as u32;
        check()?;
        kernel.start_scan(budget.shortlist);
        let scan = Scan { kernel, heap };
        // Count whole windows, not rows: even a coalesced window is at most
        // PAGE bytes, so short lists and padding can only shorten the interval.
        let interval = K::SCAN_CHECK_PAGES.clamp(1, 64 * 1024 / PAGE);
        let mut windows = 0;
        let mut active = 0u32;
        let mut scale = 0;
        let mut pending = spans.as_mut_slice();
        while !pending.is_empty() {
            let slot = pending[0].slot as usize;
            let m = views[slot].as_ref().ok_or(Error::Invalid)?;
            let d = &m.dir;
            if active & (1u32 << slot) == 0 {
                check()?;
                scan.kernel.begin(Phase::Book);
                let fetched = m
                    .fetch(
                        &mut io[slot],
                        slot,
                        d.books_offset() as u64,
                        books.as_mut_bytes(),
                        &mut stats,
                        block,
                    )
                    .await;
                check()?;
                fetched?;
                if d.codes_offset() > m.prefix.len() {
                    for row in &mut *books {
                        check()?;
                        transpose(row.as_mut_bytes(), false);
                    }
                }
                scale = scan
                    .kernel
                    .prepare_cancellable(q, books, lut, scratch, &cancelled)
                    .ok_or(Error::Cancelled)?;
                stats.books += 1;
                active = self.same_book[slot];
                scan.kernel.begin(Phase::Scan);
                windows = 0;
            }
            if windows == 0 {
                check()?;
                windows = interval;
            }
            windows -= 1;
            // Only the unscaled LUT is shared. Each shard retains its binary scale.
            let step = d.header.step(scale);
            let base = d.codes_offset() as u64;
            let first = pending[0];
            let direct = storage::direct(&first, base);
            let src = &mut io[slot];
            let mapped = Storage::mapping(src).is_some();
            let cached = direct.end <= m.prefix.len() as u64;
            let range = match Storage::cost(src) {
                Some(cost) if !mapped && !cached && block <= PAGE as u64 / 2 => {
                    storage::plan(pending, base, d.index_end(), block, cost)
                }
                _ => direct,
            };
            let n = (range.end - range.start) as usize;
            m.account(slot, range.start, n, &mut stats, block)?;
            stats.pq_regions += 1;
            let region = if mapped {
                let a = usize::try_from(range.start).map_err(|_| Error::Invalid)?;
                let b = usize::try_from(range.end).map_err(|_| Error::Invalid)?;
                match Storage::mapping(src) {
                    Some(Region::Shared(data)) => Region::Shared(data.get(a..b).ok_or(Error::Io)?),
                    Some(Region::Borrowed(data)) => {
                        Region::Borrowed(data.get(a..b).ok_or(Error::Io)?)
                    }
                    _ => return Err(Error::Invalid),
                }
            } else if cached {
                Region::Borrowed(&m.prefix[range.start as usize..range.end as usize])
            } else {
                stats.pq_buffered_bytes += n as u64;
                check()?;
                let acquired = Storage::acquire(src, range.start, &mut page[..n]).await;
                check()?;
                acquired?
            };
            if region.as_ref().len() != n {
                return Err(Error::Io);
            }
            // Score only selected rows, even when one read covers several lists.
            let mut window = Some(region);
            loop {
                let next_fits = pending.get(1).is_some_and(|next| {
                    next.slot == first.slot && storage::address(base, next.first) + 32 <= range.end
                });
                let (rows, more) = dispatch_chunk(
                    &mut pending[0],
                    base,
                    range.start,
                    n,
                    step,
                    next_fits,
                    &mut |batch, bytes, more| {
                        let kernel = &mut *scan.kernel;
                        let heap = &mut *scan.heap;
                        if more {
                            let data = window.as_ref().unwrap().as_ref();
                            kernel.scan_prepared(
                                heap,
                                batch,
                                lut,
                                scratch,
                                data[bytes].as_chunks::<32>().0,
                            );
                            return;
                        }
                        match window.take().unwrap() {
                            Region::Shared(b) => {
                                kernel.scan_shared(heap, batch, lut, b[bytes].as_chunks::<32>().0)
                            }
                            Region::Owned(p, _) => kernel.scan_owned(heap, batch, lut, p, bytes),
                            Region::Borrowed(b) => kernel.scan_prepared(
                                heap,
                                batch,
                                lut,
                                scratch,
                                b[bytes].as_chunks::<32>().0,
                            ),
                        }
                    },
                );
                stats.pq_bytes += u64::from(rows) * 32;
                if pending[0].first == pending[0].end {
                    pending = &mut pending[1..];
                }
                if !more {
                    break;
                }
            }
        }
        drop(scan);
        check()?;
        kernel.begin(Phase::Rerank);
        // Separate passes avoid bouncing between the vector and norm arenas.
        let mut shortlist = core::mem::take(&mut heap.heap).into_vec();
        shortlist.sort_unstable_by_key(|h| (h.slot, h.id));
        for norms in [false, true] {
            for hit in &mut shortlist {
                let slot = hit.slot as usize;
                let m = views[slot].as_ref().ok_or(Error::Invalid)?;
                let row = u64::from(hit.id);
                let (addr, len) = if norms {
                    (m.dir.norms_offset() + row * 4, 4)
                } else {
                    (m.dir.vectors_offset() + row * 256, 256)
                };
                check()?;
                let fetched = m
                    .fetch(
                        &mut io[slot],
                        slot,
                        addr,
                        &mut page[..len],
                        &mut stats,
                        block,
                    )
                    .await;
                check()?;
                fetched?;
                if norms {
                    hit.negative *= i64::from(word(page));
                } else {
                    hit.negative = -i64::from(kernel.dot(q, vector(page)));
                }
            }
        }
        shortlist.sort_unstable();
        let mut hits = Vec::new();
        for h in shortlist.iter().take(10) {
            hits.push(Hit {
                bundle: h.slot,
                row: h.id,
                score: -h.negative,
            })
            .unwrap();
        }
        check()?;
        Ok(Results { hits, stats })
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::vec::Vec;

    fn check(top: &Candidates, reference: &[(i128, u16, u32)]) {
        let mut actual: Vec<_> = top.heap.iter().collect();
        actual.sort_unstable();
        let keys: Vec<_> = actual
            .iter()
            .map(|r| (i128::from(r.negative), r.slot, r.id))
            .collect();
        assert_eq!(keys, &reference[..reference.len().min(top.limit)]);
    }

    #[test]
    fn dispatch_uses_the_pre_advance_row_and_transfers_only_the_final_slice() {
        let mut span = Span {
            slot: 7,
            leaf: 2,
            first: 10,
            end: 15,
            bias: -4,
        };
        let mut jobs = Vec::new();
        let mut send = |b: Batch, bytes, more| {
            jobs.push((b.slot, b.first, b.bias, b.step, bytes, more));
        };
        // A short first read leaves two rows pending. In the second window
        // the next list fits too, with a two-row gap that must not be scored.
        assert_eq!(
            dispatch_chunk(&mut span, 64, 352, 143, 3, false, &mut send),
            (3, false)
        );
        assert_eq!(
            dispatch_chunk(&mut span, 64, 480, 160, 3, true, &mut send),
            (2, true)
        );
        span.first = 17;
        span.end = 18;
        span.bias = 5;
        assert_eq!(
            dispatch_chunk(&mut span, 64, 480, 160, 3, false, &mut send),
            (1, false)
        );
        assert_eq!(
            jobs,
            [
                (7, 10, -4, 3, 32..128, false),
                (7, 13, -4, 3, 0..64, true),
                (7, 17, 5, 3, 128..160, false),
            ]
        );
    }

    #[test]
    fn page_refreshes_cutoff_at_capacity_and_after_replacement() {
        let mut top = Candidates::NEW;
        top.reset(10);
        let mut lut = [[i8::MIN; 256]; 32];
        for table in &mut lut {
            table[255] = i8::MAX;
        }
        assert_eq!(lookup_sum(&lut, &[0; 32]), -4096);
        assert_eq!(lookup_sum(&lut, &[255; 32]), 4064);
        let mut codes = [[255; 32]; 13];
        codes[0] = [0; 32];
        codes[10] = [0; 32]; // Ties the worst as soon as the heap fills.
        codes[12] = [1; 32]; // Loses after row 11 replaces row 0.
        codes[12][..31].fill(255);
        let first = u32::MAX - 12;
        top.score(Batch::unscaled(first), &lut, &[]);
        assert_eq!(top.updates(), 0);
        top.score(Batch::unscaled(first), &lut, &codes);
        assert_eq!(top.updates(), 11);
        let rows: Vec<_> = (1..=9).chain([11]).map(|i| (-4064, 0, first + i)).collect();
        check(&top, &rows);
        top.reset(10);
        top.score(Batch::unscaled(u32::MAX), &lut, &codes[..1]);
        check(&top, &[(4096, 0, u32::MAX)]);
    }

    #[test]
    fn scan_and_worker_merges_match_full_sort() {
        struct Counted(core::cell::Cell<usize>);
        impl Lookup for Counted {
            fn sum(&self, lut: &Lut, code: &Code) -> i32 {
                self.0.set(self.0.get() + 1);
                lut.iter()
                    .zip(code)
                    .map(|(row, &c)| i32::from(row[c as usize]))
                    .sum()
            }
        }
        let mut top = Candidates::NEW;
        let mut specialized = Candidates::NEW;
        let mut workers = [const { Candidates::NEW }; 3];
        let lut: Lut = core::array::from_fn(|i| {
            core::array::from_fn(|j| (((i * 17 + j * 37) % 255) as i16 - 127) as i8)
        });
        let mut expected = Vec::new();
        for limit in [10, 37, MAX_SHORTLIST, 10] {
            expected.clear();
            specialized.reset(limit);
            let lookup = Counted(core::cell::Cell::new(0));
            specialized.score_with(Batch::unscaled(0), &lut, &[], &lookup);
            for dst in core::iter::once(&mut top).chain(&mut workers) {
                dst.reset(limit);
                assert_eq!(dst.limit, limit);
                assert_eq!(dst.updates(), 0);
                check(dst, &expected);
            }
            for page in 0..24 {
                // Early ties cross the capacity boundary. Opposite large biases
                // exercise both clamp endpoints, then mixed scales compete.
                let (bias, step) = match page {
                    0 | 1 => (0, 1),
                    2 => (-(1 << 36), 1033),
                    3 => (1 << 36, 1033),
                    _ => (-17, [3, 12, 1033 << 14][page % 3]),
                };
                let batch = Batch {
                    slot: (page / 6) as u16,
                    first: (page % 6 * 41) as u32,
                    bias,
                    step,
                };
                let codes: [Code; 41] = if page < 2 {
                    [[0; 32]; 41]
                } else {
                    core::array::from_fn(|i| {
                        core::array::from_fn(|j| (i * 31 + j * 7 + page) as u8)
                    })
                };
                for (i, code) in codes.iter().enumerate() {
                    let sum: i128 = code
                        .iter()
                        .enumerate()
                        .map(|(j, &c)| i128::from(lut[j][usize::from(c)]))
                        .sum();
                    let score = i128::from(bias) + i128::from(step) * sum;
                    expected.push((-score, batch.slot, batch.first + i as u32));
                }
                expected.sort_unstable();
                top.score(batch, &lut, &codes);
                workers[page % 3].score(batch, &lut, &codes);
                check(&top, &expected);
                specialized.score_with(batch, &lut, &codes, &lookup);
                assert_eq!(lookup.0.get(), expected.len());
                assert_eq!(specialized.updates(), top.updates());
                check(&specialized, &expected);

                // Earlier equal-score ranks can arrive last during merging.
                let mut merged = Candidates::NEW;
                merged.reset(limit);
                for worker in workers.iter().rev() {
                    merged.merge(worker);
                }
                check(&merged, &expected);
            }
        }
    }
}
