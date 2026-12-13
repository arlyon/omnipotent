use embassy_futures::block_on;
use omnipotent_format::bundle::{Bundle, Header, inverse_norm};
use omnipotent_index::{Budget, Cursor, Error, Index, Scalar, Work};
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
    bytes.resize(bytes.len() + 144 * 16 + 4, 0);
    bytes
}
const ALL: Budget = Budget {
    roots: 4,
    lists: 18,
    scan_bytes: u64::MAX,
    block_bytes: 512,
};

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
