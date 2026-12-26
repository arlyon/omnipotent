use embassy_futures::block_on;
use omnipotent_format::bundle::{Bundle, Header, inverse_norm};
use omnipotent_index::{Budget, Codes, Cursor, Error, Index, Scalar, Work};
use zerocopy::IntoBytes;

// Nine leaves exercise a partial last page. Varying codebooks and binary
// scales make ranking sensitive to using the wrong bundle's lookup table.
fn sample(model: &str, axis: usize) -> Vec<u8> {
    let header = Header::new(9, 0, model, 7, 8 + axis as u8);
    let mut bytes = header.as_bytes().to_vec();
    for i in 0..=9u32 {
        bytes.extend((i * 16).to_le_bytes());
    }
    let mut centers = [[0i8; 256]; 9];
    for (i, v) in centers.iter_mut().enumerate() {
        v[(i + axis) % 9] = 89;
        bytes.extend(inverse_norm(v).to_le_bytes());
    }
    bytes.resize(header.directory_len(), 0);
    bytes.extend(centers.as_bytes());
    let start = bytes.len();
    bytes.resize(start + 65536, 0);
    for i in 0..144 {
        bytes[start + i * 8 + axis] = (i % 100) as u8;
        bytes.extend([i as u8; 32]);
    }
    let mut norms = Vec::new();
    for i in 0..144 {
        let mut v = [0i8; 256];
        v[axis] = 100;
        v[2] = (i % 101) as i8;
        bytes.extend(v.as_bytes());
        norms.extend(inverse_norm(&v).to_le_bytes());
    }
    bytes.extend(norms);
    bytes.resize(bytes.len() + 144 * 16 + 8, 0);
    bytes
}
const ALL: Budget = Budget {
    roots: 4,
    lists: 18,
    shortlist: 100,
    scan_bytes: u64::MAX,
    block_bytes: 512,
};

#[test]
fn cancellation_at_every_checkpoint_discards_partial_results_and_reuses_work() {
    use std::cell::Cell;
    let data = sample("cancel", 0);
    let mut q = [0; 256];
    q[0] = 127;
    let mut work = Work::NEW;
    let mut arena = [0; 2048];
    let mut idx = Index::new(&mut arena, 1).unwrap();
    let mut source = Cursor::new(&data);
    block_on(idx.mount(0, &mut source, &mut work)).unwrap();
    let budget = Budget {
        shortlist: 10,
        ..ALL
    };
    let reference = block_on(idx.search(
        &mut [Cursor::new(&data)],
        &mut work,
        &mut Scalar,
        &q,
        budget,
    ))
    .unwrap();
    let checks = Cell::new(0);
    let mut replay = |stop| {
        checks.set(0);
        block_on(idx.search_cancellable(
            &mut [&mut source],
            &mut work,
            &mut Scalar,
            &q,
            budget,
            || {
                checks.set(checks.get() + 1);
                checks.get() >= stop
            },
        ))
    };
    assert_eq!(replay(usize::MAX).unwrap().hits, reference.hits);
    let count = checks.get();
    assert!(count >= 32 * 3 + 2 * budget.shortlist);
    for stop in 1..=count {
        assert!(
            matches!(replay(stop), Err(Error::Cancelled)),
            "checkpoint {stop}"
        );
        assert_eq!(replay(usize::MAX).unwrap().hits, reference.hits);
    }
}

#[test]
fn mapped_cancellation_bounds_work_and_joins_the_scan() {
    use omnipotent_format::bundle::{Code, Lut};
    use omnipotent_index::{Batch, Candidates, Kernel};
    use std::cell::Cell;
    struct Probe<'a> {
        bytes: &'a Cell<usize>,
        joined: bool,
    }
    impl Kernel for Probe<'_> {
        fn scan(
            &mut self,
            top: &mut Candidates,
            batch: Batch,
            lut: &Lut,
            _: &[[i32; 256]; 32],
            page: Codes<'_>,
        ) {
            let codes: &[Code] = page.rows();
            self.bytes.set(self.bytes.get() + size_of_val(codes));
            top.score(batch, lut, codes);
        }
        fn finish_scan(&mut self, _: &mut Candidates) {
            assert!(!self.joined);
            self.joined = true;
        }
    }
    let header = Header::new(1, 0, "large", 7, 8);
    let mut data = header.as_bytes().to_vec();
    let q = [1i8; 256];
    data.extend([0, 4096, inverse_norm(&q)].map(u32::to_le_bytes).as_bytes());
    data.resize(header.directory_len(), 0);
    data.extend(q.as_bytes());
    data.resize(data.len() + 65536 + 4096 * 292, 0);
    let mut work = Work::NEW;
    let mut arena = [0; 2048];
    let mut idx = Index::new(&mut arena, 1).unwrap();
    let mut io = [Cursor::new(&data)];
    block_on(idx.mount(0, &mut io[0], &mut work)).unwrap();
    let bytes = Cell::new(0);
    let mut probe = Probe {
        bytes: &bytes,
        joined: false,
    };
    let result = block_on(
        idx.search_cancellable(&mut io, &mut work, &mut probe, &q, ALL, || bytes.get() > 0),
    );
    assert!(matches!(result, Err(Error::Cancelled)));
    assert!(probe.joined);
    assert!((1..=65536).contains(&bytes.get()));
}

#[test]
fn ram_budget_does_not_change_results() {
    block_on(async {
        let a = sample("common", 0);
        let b = sample("common", 1);
        let mut q = [0i8; 256];
        q[0] = 120;
        q[1] = 74;
        let mut work = Work::NEW;
        let mut io = [Cursor::new(&a), Cursor::new(&b)];
        let mut expected = None;
        for size in [2048, 50000, 160000, 250000] {
            let mut arena = vec![0; size];
            let mut index = Index::new(&mut arena, 2).unwrap();
            index.mount(0, &mut io[0], &mut work).await.unwrap();
            let one = index
                .search(&mut io, &mut work, &mut Scalar, &q, ALL)
                .await
                .unwrap();
            let reference = Bundle::parse(&a).unwrap().search(&q, 9, 100, 10).unwrap();
            assert_eq!(one.hits.len(), 10);
            for (left, right) in one.hits.iter().zip(reference) {
                assert_eq!((left.row, left.score), (right.row, right.score));
            }
            index.mount(1, &mut io[1], &mut work).await.unwrap();
            let digest = index.digest();
            let result = index
                .search(&mut io, &mut work, &mut Scalar, &q, ALL)
                .await
                .unwrap();
            assert_eq!(result.stats.pq_bytes, 288 * 32);
            assert_eq!(result.stats.pq_buffered_bytes, 0);
            assert_eq!(result.stats.pq_regions, 18);
            assert_eq!(result.stats.books, 2);
            assert_eq!(result.stats.misses == 0, size == 250000);
            if let Some(ref hits) = expected {
                assert_eq!(&result.hits, hits)
            } else {
                expected = Some(result.hits);
            }
            let limited = index
                .search(
                    &mut io,
                    &mut work,
                    &mut Scalar,
                    &q,
                    Budget {
                        scan_bytes: 63,
                        ..ALL
                    },
                )
                .await
                .unwrap();
            assert_eq!((limited.stats.pq_bytes, limited.hits.len()), (32, 1));
            index.remove(1).unwrap();
            assert_ne!(index.digest(), digest);
            assert_eq!(
                index
                    .search(&mut io, &mut work, &mut Scalar, &q, ALL)
                    .await
                    .unwrap()
                    .hits,
                one.hits
            );
            index.mount(1, &mut io[1], &mut work).await.unwrap();
            assert_eq!(index.digest(), digest);
        }
    });
}

#[test]
fn full_root_buffer_keeps_the_last_slot_and_resets_between_queries() {
    // All 1,024 root records exist, but only the last has a positive score.
    let header = Header::new(256, 0, "full", 0, 0);
    let mut empty = header.as_bytes().to_vec();
    empty.resize(header.directory_len() + 256 * 256 + 65536 + 8, 0);
    let mut last = empty.clone();
    last[32 + 256 * 4] = 1; // only cluster 255 contains a row
    let mut q = [0i8; 256];
    q[0] = 127;
    let norm = inverse_norm(&q).to_le_bytes();
    let norm_at = 32 + 257 * 4 + 255 * 4;
    last[norm_at..norm_at + 4].copy_from_slice(&norm);
    last[header.directory_len() + 255 * 256] = 127;
    last.truncate(last.len() - 8);
    last.extend([0; 32]);
    last.extend(q.as_bytes());
    last.extend(norm);
    last.extend([0; 16 + 8]);

    block_on(async {
        let mut arena = vec![0; 32 * (8 + 32 * 260 + header.directory_len()).next_multiple_of(16)];
        let mut index = Index::new(&mut arena, 32).unwrap();
        let mut work = Work::NEW;
        let mut io: [_; 32] =
            core::array::from_fn(|i| Cursor::new(if i == 31 { &last } else { &empty }));
        for (i, file) in io.iter_mut().enumerate() {
            index.mount(i, file, &mut work).await.unwrap();
        }
        let budget = Budget { roots: 1, ..ALL };
        let result = index
            .search(&mut io, &mut work, &mut Scalar, &q, budget)
            .await
            .unwrap();
        assert_eq!(result.hits.len(), 1);
        assert_eq!((result.hits[0].bundle, result.hits[0].row), (31, 0));
        index.remove(31).unwrap();
        let result = index
            .search(&mut io, &mut work, &mut Scalar, &q, budget)
            .await
            .unwrap();
        assert!(result.hits.is_empty());
    });
}

#[test]
fn partial_routing_matches_global_sort_across_cache_boundaries() {
    use omnipotent_format::bundle::{Code, Directory, Lut, Vector};
    use omnipotent_index::{Batch, Candidates, Kernel};
    use std::cmp::Reverse;

    struct Trace(Vec<(u8, u8)>);
    impl Kernel for Trace {
        fn scan(
            &mut self,
            top: &mut Candidates,
            batch: Batch,
            lut: &Lut,
            _: &[[i32; 256]; 32],
            page: Codes<'_>,
        ) {
            let codes: &[Code] = page.rows();
            self.0.extend(codes.iter().map(|code| (code[31], code[0])));
            top.score(batch, lut, codes);
        }
    }
    fn score(q: &Vector, v: &Vector) -> i64 {
        let dot: i64 = q
            .iter()
            .zip(v)
            .map(|(&a, &b)| i64::from(a) * i64::from(b))
            .sum();
        let norm: u64 = v.iter().map(|&x| i64::from(x).pow(2) as u64).sum();
        dot * (1u64 << 60).checked_div(norm).unwrap_or(0).isqrt() as i64
    }

    // Two occupied slots separated by a hole. Empty cluster 2 still contributes
    // to its root. The last group has one center, and one root cancels to zero.
    let mut files = [sample("common", 0), sample("common", 0)];
    let mut centers = [[[0i8; 256]; 9]; 2];
    let bounds = [0u32, 16, 32, 32, 64, 80, 96, 112, 128, 144];
    let mut book_end = 0;
    for (k, file) in files.iter_mut().enumerate() {
        let h = Header::new(9, 0, "common", 7, 8 + k as u8);
        file[..32].copy_from_slice(h.as_bytes());
        file[32..72].copy_from_slice(bounds.map(u32::to_le_bytes).as_bytes());
        for (j, v) in centers[k].iter_mut().enumerate() {
            v[0] = if j % 2 == 0 { 100 } else { -100 };
            v[1] = if k == 0 { j as i8 * 13 - 43 } else { 0 };
            v[2] = if j == 8 { -81 } else { 0 };
            file[72 + 4 * j..76 + 4 * j].copy_from_slice(&inverse_norm(v).to_le_bytes());
        }
        file[h.directory_len()..][..9 * 256].copy_from_slice(centers[k].as_bytes());
        book_end = Directory::parse(file).unwrap().codes_offset();
        for row in 0..144 {
            file[book_end + row * 32 + 31] = (2 * k) as u8;
        }
    }
    let resident = 8 + 2 * 260 + book_end;
    let mut work = Work::NEW;
    block_on(async {
        for query in [[110, 53, -89], [-73, -128, 12], [0, 0, 127]] {
            let mut q = [0; 256];
            q[..3].copy_from_slice(&query);
            let mut roots = Vec::new();
            for (k, bundle) in centers.iter().enumerate() {
                for (r, group) in bundle.chunks(8).enumerate() {
                    let sum: [i64; 256] =
                        core::array::from_fn(|i| group.iter().map(|c| i64::from(c[i])).sum());
                    let peak = sum.iter().map(|v| v.abs()).max().unwrap().max(1);
                    roots.push((
                        Reverse(score(&q, &sum.map(|v| (127 * v / peak) as i8))),
                        k,
                        r,
                    ));
                }
            }
            roots.sort();
            for (nr, nl, rows) in [(1, 2, 19), (2, 3, 37), (3, 5, 63), (4, 16, 288)] {
                let mut leaves = Vec::new();
                for &(_, k, r) in &roots[..nr] {
                    for j in 8 * r..(8 * r + 8).min(9) {
                        if bounds[j] != bounds[j + 1] {
                            leaves.push((Reverse(score(&q, &centers[k][j])), k, j));
                        }
                    }
                }
                leaves.sort();
                let mut expected: Vec<_> = leaves
                    .into_iter()
                    .take(nl)
                    .flat_map(|(_, k, j)| {
                        (bounds[j]..bounds[j + 1]).map(move |row| ((2 * k) as u8, row as u8))
                    })
                    .take(rows)
                    .collect();
                expected.sort();
                // Only subvector zero contributes in this fixture. Derive its
                // signed LUT directly, independently of the production kernel.
                let peak = i64::from(q[0]).abs() * 99;
                let step = ((peak + 126) / 127).max(1);
                let mut shortlist: Vec<_> = expected
                    .iter()
                    .map(|&(slot, row)| {
                        let k = usize::from(slot / 2);
                        let j = bounds.partition_point(|&end| end <= u32::from(row)) - 1;
                        let projection: i64 = q
                            .iter()
                            .zip(centers[k][j])
                            .map(|(&a, b)| i64::from(a) * i64::from(b))
                            .sum();
                        let raw = i64::from(q[0]) * i64::from(row % 100);
                        let rounded = (raw + step / 2).div_euclid(step);
                        let pq = (projection << 7) + ((rounded * step) << (6 - k));
                        (Reverse(pq), u16::from(slot), u32::from(row))
                    })
                    .collect();
                shortlist.sort();
                shortlist.truncate(10);
                for (value, _, row) in &mut shortlist {
                    let mut vector = [0; 256];
                    vector[0] = 100;
                    vector[2] = (*row % 101) as i8;
                    *value = Reverse(score(&q, &vector));
                }
                shortlist.sort();
                for stride in [640, resident - 16, resident, 125000] {
                    let mut arena = vec![0; 3 * stride];
                    let mut idx = Index::new(&mut arena, 3).unwrap();
                    let mut io = [
                        Cursor::new(&files[0]),
                        Cursor::new(&[]),
                        Cursor::new(&files[1]),
                    ];
                    for slot in [2, 0] {
                        idx.mount(slot, &mut io[slot], &mut work).await.unwrap();
                    }
                    let mut trace = Trace(Vec::new());
                    let budget = Budget {
                        roots: nr,
                        lists: nl,
                        scan_bytes: rows as u64 * 32 + 31,
                        shortlist: 10,
                        ..ALL
                    };
                    let result = idx
                        .search(&mut io, &mut work, &mut trace, &q, budget)
                        .await
                        .unwrap();
                    assert_eq!(
                        trace.0, expected,
                        "query={query:?} stride={stride} roots={nr}"
                    );
                    assert_eq!(
                        result
                            .hits
                            .iter()
                            .map(|h| (Reverse(h.score), h.bundle, h.row))
                            .collect::<Vec<_>>(),
                        shortlist,
                        "query={query:?} stride={stride} roots={nr}"
                    );
                    if nr == 4 {
                        assert_eq!(result.stats.books, if stride < resident { 2 } else { 1 });
                    }
                }
            }
        }
    });
}

#[test]
fn merging_alternate_pages_preserves_ties_across_slots_and_queries() {
    use omnipotent_format::bundle::{Code, Lut};
    use omnipotent_index::{Batch, Candidates, Kernel};
    struct Split {
        local: Candidates,
        page: usize,
    }
    impl Kernel for Split {
        fn start_scan(&mut self, limit: usize) {
            self.local.reset(limit);
            self.page = 0;
        }
        fn scan(
            &mut self,
            top: &mut Candidates,
            batch: Batch,
            lut: &Lut,
            _: &[[i32; 256]; 32],
            page: Codes<'_>,
        ) {
            let codes: &[Code] = page.rows();
            let dst = if self.page.is_multiple_of(2) {
                &mut self.local
            } else {
                top
            };
            dst.score(batch, lut, codes);
            self.page += 1;
        }
        fn finish_scan(&mut self, top: &mut Candidates) {
            top.merge(&self.local);
        }
    }
    block_on(async {
        let a = sample("common", 0);
        let b = sample("common", 1);
        let mut arena = vec![0; 250000];
        let mut work = Work::NEW;
        let mut split = Split {
            local: Candidates::NEW,
            page: 0,
        };
        for second in [&a, &b] {
            let mut io = [Cursor::new(&a), Cursor::new(second)];
            let mut index = Index::new(&mut arena, 2).unwrap();
            for (i, s) in io.iter_mut().enumerate() {
                index.mount(i, s, &mut work).await.unwrap();
            }
            for (shortlist, scan_bytes) in
                [(10, 320), (128, 32 * 273), (256, u64::MAX), (10, u64::MAX)]
            {
                let budget = Budget {
                    shortlist,
                    scan_bytes,
                    ..ALL
                };
                for x in [127, -127] {
                    let q = [x; 256];
                    let oracle = index
                        .search(&mut io, &mut work, &mut Scalar, &q, budget)
                        .await
                        .unwrap();
                    let dual = index
                        .search(&mut io, &mut work, &mut split, &q, budget)
                        .await
                        .unwrap();
                    assert_eq!(dual.hits, oracle.hits);
                    assert_eq!(dual.stats.pq_bytes, oracle.stats.pq_bytes);
                }
            }
        }
    });
}

#[test]
fn tiled_book_matches_every_wire_byte_and_survives_representative_removal() {
    use omnipotent_format::bundle::{Directory, Lut, Vector};
    use omnipotent_index::{Kernel, Tiles};

    struct Check<'a>(&'a [u8]);
    impl Kernel for Check<'_> {
        fn prepare(
            &mut self,
            q: &Vector,
            tiles: &mut Tiles,
            lut: &mut Lut,
            scratch: &mut [[i32; 256]; 32],
        ) -> i32 {
            for (offset, &byte) in self.0.iter().enumerate() {
                let word = offset / 8;
                assert_eq!(
                    tiles[word / 256][word % 256 / 16][offset % 8][word % 16] as u8,
                    byte
                );
            }
            let scale = Scalar.prepare(q, tiles, lut, scratch);
            assert_eq!(tiles.as_bytes(), self.0);
            scale
        }
    }
    let mut file = sample("tiles", 0);
    let d = Directory::parse(&file).unwrap();
    let range = d.books_offset()..d.codes_offset();
    for (i, byte) in file[range.clone()].iter_mut().enumerate() {
        *byte = (i * 73 + i / 128 + i / 2048) as u8;
    }
    let mut work = Work::NEW;
    block_on(async {
        for stride in [640, 70000] {
            let mut mem = vec![0; 32 * stride];
            let mut index = Index::new(&mut mem, 32).unwrap();
            let mut io = core::array::from_fn::<_, 32, _>(|_| Cursor::new(&file));
            for slot in [31, 0, 12] {
                index.mount(slot, &mut io[slot], &mut work).await.unwrap();
            }
            index.remove(0).unwrap();
            let before = index.digest();
            let result = index
                .search(
                    &mut io,
                    &mut work,
                    &mut Check(&file[range.clone()]),
                    &[1; 256],
                    ALL,
                )
                .await
                .unwrap();
            assert_eq!(result.stats.books, if stride == 640 { 2 } else { 1 });
            assert_eq!(index.digest(), before);
        }
    });
}

#[test]
fn shared_lookup_matches_uncached_and_survives_slot_replacement() {
    block_on(async {
        let a = sample("common", 0);
        let mut b = a.clone();
        // Same bytes, different binary scale: only the raw LUT can be reused.
        b[..32].copy_from_slice(Header::new(9, 0, "common", 7, 9).as_bytes());
        let different = sample("common", 1);
        let mut work = Work::NEW;
        let mut q = [0; 256];
        q[0] = 127;
        let mut oracle = None;
        for size in [2048, 250000] {
            let mut arena = vec![0; size];
            let mut idx = Index::new(&mut arena, 2).unwrap();
            let mut io = [Cursor::new(&a), Cursor::new(&b)];
            for (i, src) in io.iter_mut().enumerate() {
                idx.mount(i, src, &mut work).await.unwrap();
            }
            let budget = Budget {
                shortlist: 128,
                ..ALL
            };
            let r = idx
                .search(&mut io, &mut work, &mut Scalar, &q, budget)
                .await
                .unwrap();
            assert_eq!(r.stats.books, if size == 2048 { 2 } else { 1 });
            if let Some(ref hits) = oracle {
                assert_eq!(&r.hits, hits);
            } else {
                oracle = Some(r.hits);
            }
            io[0] = Cursor::new(&different);
            idx.mount(0, &mut io[0], &mut work).await.unwrap();
            assert_eq!(
                idx.search(&mut io, &mut work, &mut Scalar, &q, budget)
                    .await
                    .unwrap()
                    .stats
                    .books,
                2
            );
            for shortlist in [9, 257] {
                assert!(
                    idx.search(
                        &mut io,
                        &mut work,
                        &mut Scalar,
                        &q,
                        Budget { shortlist, ..ALL }
                    )
                    .await
                    .is_err()
                );
            }
        }
    });
}

#[test]
fn coalescing_skips_gaps_and_recycles_owned_pages_even_after_io_errors() {
    use embedded_io_async::{ErrorKind, ErrorType, Read, Seek, SeekFrom};
    use omnipotent_index::{PAGE, PageLease, ReadCost, Storage};
    use std::sync::Mutex;
    static POOL: Mutex<Option<&'static mut [u8; PAGE]>> = Mutex::new(None);
    fn recycle(p: &'static mut [u8; PAGE]) {
        assert!(POOL.lock().unwrap().replace(p).is_none());
    }
    struct Device<'a>(Cursor<'a>, u32, bool);
    impl ErrorType for Device<'_> {
        type Error = ErrorKind;
    }
    impl Read for Device<'_> {
        async fn read(&mut self, b: &mut [u8]) -> Result<usize, ErrorKind> {
            if self.2 && POOL.lock().unwrap().is_none() {
                std::future::pending::<()>().await;
            }
            self.0.read(b).await
        }
    }
    impl Seek for Device<'_> {
        async fn seek(&mut self, p: SeekFrom) -> Result<u64, ErrorKind> {
            self.0.seek(p).await
        }
    }
    impl Storage for Device<'_> {
        fn cost(&self) -> Option<ReadCost> {
            Some(ReadCost {
                mbps: 20,
                seek_us: self.1,
            })
        }
        fn try_page(&self) -> Option<PageLease> {
            Some(PageLease::new(
                POOL.lock().unwrap().take().unwrap(),
                recycle,
            ))
        }
    }
    block_on(async {
        let data = Box::leak(sample("common", 0).into_boxed_slice());
        let mut mapped = [Cursor::shared(data)];
        let mut device = [Device(Cursor::new(data), 500, false)];
        let mut arena = [0; 2048];
        let mut index = Index::new(&mut arena, 1).unwrap();
        let mut work = Work::NEW;
        index.mount(0, &mut mapped[0], &mut work).await.unwrap();
        recycle(Box::leak(Box::new([0; PAGE])));
        let mut q = [0; 256];
        q[0] = 110;
        q[7] = 120;
        // Cancel after acquire, before dispatch. A page must be returned even
        // if the next operation is another search on exactly the same device.
        let cancelled = std::cell::Cell::new(false);
        let result = index
            .search_cancellable(&mut device, &mut work, &mut Scalar, &q, ALL, || {
                cancelled.set(cancelled.get() || POOL.lock().unwrap().is_none());
                cancelled.get()
            })
            .await;
        assert!(matches!(result, Err(Error::Cancelled)));
        assert!(POOL.lock().unwrap().is_some());

        // Dropping a suspended future also joins any started scan.
        struct Join(bool);
        impl omnipotent_index::Kernel for Join {
            fn finish_scan(&mut self, _: &mut omnipotent_index::Candidates) {
                assert!(!self.0);
                self.0 = true;
            }
        }
        device[0].2 = true;
        let mut join = Join(false);
        let mut future = Box::pin(index.search(&mut device, &mut work, &mut join, &q, ALL));
        let mut cx = std::task::Context::from_waker(std::task::Waker::noop());
        assert!(future.as_mut().poll(&mut cx).is_pending());
        assert!(POOL.lock().unwrap().is_none());
        drop(future);
        assert!(join.0);
        assert!(POOL.lock().unwrap().is_some());
        device[0].2 = false;

        // The S31 needs the expanded LUT on every page, including the last
        // slice of a coalesced read. Ownership must never bypass preparation.
        #[derive(Default)]
        struct Prepared {
            borrowed: usize,
            shared: usize,
            owned: usize,
        }
        impl omnipotent_index::Kernel for Prepared {
            fn prepare(
                &mut self,
                q: &omnipotent_format::bundle::Vector,
                books: &mut omnipotent_index::Tiles,
                lut: &mut omnipotent_format::bundle::Lut,
                scratch: &mut [[i32; 256]; 32],
            ) -> i32 {
                let step = Scalar.prepare(q, books, lut, scratch);
                for (row, src) in scratch.iter_mut().zip(lut) {
                    *row = src.map(i32::from);
                }
                step
            }
            fn scan(
                &mut self,
                top: &mut omnipotent_index::Candidates,
                batch: omnipotent_index::Batch,
                lut: &omnipotent_format::bundle::Lut,
                scratch: &[[i32; 256]; 32],
                page: Codes<'_>,
            ) {
                for (row, src) in scratch.iter().zip(lut) {
                    assert_eq!(*row, src.map(i32::from));
                }
                let count = page.rows().len();
                match &page {
                    Codes::Shared(_) => self.shared += count,
                    Codes::Owned(..) => self.owned += count,
                    Codes::Borrowed(_) => self.borrowed += count,
                }
                top.score(batch, lut, page.rows());
            }
        }
        let mut prepared = Prepared::default();
        let expected = index
            .search(&mut mapped, &mut work, &mut Scalar, &q, ALL)
            .await
            .unwrap();
        let shared = index
            .search(&mut mapped, &mut work, &mut prepared, &q, ALL)
            .await
            .unwrap();
        assert_eq!(expected.hits, shared.hits);
        assert_eq!(prepared.shared as u64 * 32, shared.stats.pq_bytes);
        let leased = index
            .search(&mut device, &mut work, &mut prepared, &q, ALL)
            .await
            .unwrap();
        assert_eq!(expected.hits, leased.hits);
        assert!(prepared.owned > 0 && prepared.borrowed > 0);
        assert_eq!(
            (prepared.owned + prepared.borrowed) as u64 * 32,
            leased.stats.pq_bytes
        );
        for (lists, scan_bytes) in [(2, 1024), (9, 1337), (9, u64::MAX)] {
            let budget = Budget {
                lists,
                scan_bytes,
                ..ALL
            };
            let expected = index
                .search(&mut mapped, &mut work, &mut Scalar, &q, budget)
                .await
                .unwrap();
            let plain = index
                .search(&mut [&mut mapped[0]], &mut work, &mut Scalar, &q, budget)
                .await
                .unwrap();
            assert_eq!(plain.stats.pq_buffered_bytes, expected.stats.pq_bytes);
            assert_eq!(plain.hits, expected.hits);
            for seek in [0, 500] {
                device[0].1 = seek;
                let got = index
                    .search(&mut device, &mut work, &mut Scalar, &q, budget)
                    .await
                    .unwrap();
                assert_eq!(got.stats.pq_bytes, expected.stats.pq_bytes);
                assert_eq!(
                    got.stats.pq_regions,
                    // The partial third list is next to list 0, still far from list 7.
                    if scan_bytes != u64::MAX && seek == 0 {
                        2
                    } else {
                        1
                    },
                    "lists={lists} cap={scan_bytes} seek={seek}"
                );
                assert_eq!(got.stats.pq_buffered_bytes % 512, 0);
                assert_eq!(got.hits, expected.hits);
                assert!(POOL.lock().unwrap().is_some());
            }
        }
        let mut scratch = [0; 32];
        assert!(matches!(
            device[0].acquire(u64::MAX, &mut scratch).await,
            Err(Error::Invalid)
        ));
        assert!(matches!(
            device[0].acquire(data.len() as u64 - 1, &mut scratch).await,
            Err(Error::Io)
        ));
        assert!(POOL.lock().unwrap().is_some());
    });
}

#[test]
fn paged_scan_matches_selected_rows_and_full_vector_rerank() {
    use embedded_io_async::{ErrorKind, ErrorType, Read, Seek, SeekFrom};
    use omnipotent_format::bundle::{Code, Lut};
    use omnipotent_index::{Batch, Candidates, Kernel, ReadCost, Storage};

    struct Disk<'a>(Cursor<'a>);
    impl ErrorType for Disk<'_> {
        type Error = ErrorKind;
    }
    impl Read for Disk<'_> {
        async fn read(&mut self, dst: &mut [u8]) -> Result<usize, ErrorKind> {
            self.0.read(dst).await
        }
    }
    impl Seek for Disk<'_> {
        async fn seek(&mut self, pos: SeekFrom) -> Result<u64, ErrorKind> {
            self.0.seek(pos).await
        }
    }
    impl Storage for Disk<'_> {
        fn cost(&self) -> Option<ReadCost> {
            Some(ReadCost {
                mbps: 55,
                seek_us: 500,
            })
        }
    }
    struct Trace(Vec<u32>);
    impl Kernel for Trace {
        fn scan(
            &mut self,
            top: &mut Candidates,
            batch: Batch,
            lut: &Lut,
            _: &[[i32; 256]; 32],
            page: Codes<'_>,
        ) {
            let codes: &[Code] = page.rows();
            for code in codes {
                self.0
                    .push(u32::from_le_bytes(code[..4].try_into().unwrap()));
            }
            top.score(batch, lut, codes);
        }
    }

    // Query prefers the last list, then the first. The three rows between
    // them are never selected, even if sector padding reads them all.
    let header = Header::new(3, 0, "paged", 7, 8);
    let mut data = header.as_bytes().to_vec();
    data.extend([0u32, 230, 233, 434].map(u32::to_le_bytes).as_bytes());
    let mut centers = [[0i8; 256]; 3];
    centers[0][0] = 1;
    centers[2][1] = 1;
    data.extend(
        centers
            .each_ref()
            .map(inverse_norm)
            .map(u32::to_le_bytes)
            .as_bytes(),
    );
    data.resize(header.directory_len(), 0);
    data.extend(centers.as_bytes());
    data.resize(data.len() + 65536, 0);
    for id in 0..434u32 {
        let mut code = [0; 32];
        code[..4].copy_from_slice(&id.to_le_bytes());
        data.extend(code);
    }
    let mut norms = Vec::new();
    let mut scores = Vec::new();
    for id in 0..434 {
        let mut v = [0i8; 256];
        v[0] = (id % 101) as i8 - 50;
        v[1] = (id % 17) as i8 - 8;
        v[2] = 1;
        let norm = inverse_norm(&v);
        scores.push((100 * i64::from(v[0]) + 120 * i64::from(v[1])) * i64::from(norm));
        data.extend(v.as_bytes());
        norms.extend(norm.to_le_bytes());
    }
    data.extend(norms);
    let mut q = [0; 256];
    q[..2].copy_from_slice(&[100, 120]);
    block_on(async {
        let mut work = Work::NEW;
        for ram in [2048, 75000, 220000] {
            let mut arena = vec![0; ram];
            let mut idx = Index::new(&mut arena, 1).unwrap();
            let mut disk = [Disk(Cursor::new(&data))];
            idx.mount(0, &mut disk[0], &mut work).await.unwrap();
            for (block_bytes, scan_bytes) in [
                (1, 32),
                (512, 6431),
                (4096, 8191),
                (512, 8192),
                (1, 8224),
                (4096, u64::MAX),
                (8192, u64::MAX),
            ] {
                let budget = Budget {
                    lists: 2,
                    shortlist: 256,
                    block_bytes,
                    scan_bytes,
                    ..ALL
                };
                // All codewords are zero: within each list PQ scores tie by row ID.
                let mut selected: Vec<u32> = (233..434)
                    .chain(0..230)
                    .take((scan_bytes / 32).min(431) as usize)
                    .collect();
                let mut best: Vec<_> = selected
                    .iter()
                    .take(256)
                    .map(|&id| (id, scores[id as usize]))
                    .collect();
                best.sort_by_key(|&(id, score)| (std::cmp::Reverse(score), id));
                best.truncate(10);
                selected.sort_unstable();
                let mut trace = Trace(Vec::new());
                let buffered = idx
                    .search(&mut disk, &mut work, &mut trace, &q, budget)
                    .await
                    .unwrap();
                assert_eq!(trace.0, selected);
                assert_eq!(buffered.stats.pq_bytes, selected.len() as u64 * 32);
                assert_eq!(
                    buffered
                        .hits
                        .iter()
                        .map(|h| (h.row, h.score))
                        .collect::<Vec<_>>(),
                    best
                );
                trace.0.clear();
                let mapped = idx
                    .search(&mut [Cursor::new(&data)], &mut work, &mut trace, &q, budget)
                    .await
                    .unwrap();
                assert_eq!(trace.0, selected);
                assert_eq!(mapped.hits, buffered.hits);
            }
        }
    });
}

#[test]
fn rejects_mixed_models_truncation_and_impossible_budgets() {
    block_on(async {
        let a = sample("common", 0);
        let b = sample("other", 1);
        let mut work = Work::NEW;
        let mut arena = [0; 4096];
        let mut idx = Index::new(&mut arena, 2).unwrap();
        idx.mount(0, &mut Cursor::new(&a), &mut work).await.unwrap();
        assert_eq!(
            idx.mount(1, &mut Cursor::new(&b), &mut work).await,
            Err(Error::Incompatible)
        );
        assert_eq!(
            idx.mount(1, &mut Cursor::new(&a[..1000]), &mut work).await,
            Err(Error::Invalid)
        );
        assert_eq!(
            idx.mount(1, &mut Cursor::new(&a[..20]), &mut work).await,
            Err(Error::Io)
        );
        let mut src = [Cursor::new(&a), Cursor::new(&b)];
        assert!(
            idx.search(
                &mut src,
                &mut work,
                &mut Scalar,
                &[1; 256],
                Budget { lists: 0, ..ALL }
            )
            .await
            .is_err()
        );
        assert!(
            idx.search(&mut src, &mut work, &mut Scalar, &[0; 256], ALL)
                .await
                .is_err()
        );
        let mut tiny = [0; 64];
        let mut small = Index::new(&mut tiny, 1).unwrap();
        assert_eq!(
            small.mount(0, &mut src[0], &mut work).await,
            Err(Error::Budget)
        );
    });
}
