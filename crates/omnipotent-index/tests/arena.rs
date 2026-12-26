use microbm25::{Query, ReadAt, Segment, search, search_in};
use micropq::{CacheRequirements, Cursor, Index, Work};
use omnipotent_index::{GrowingArena, lexical::Builder};
use std::cell::Cell;
use zerocopy::IntoBytes;

struct Measured<'a> {
    data: &'a [u8],
    reads: Cell<usize>,
    positions: usize,
    position_reads: Cell<usize>,
    post_reads: Cell<usize>,
    fail: Cell<bool>,
}
impl ReadAt for Measured<'_> {
    fn read(&self, offset: u64, out: &mut [u8]) -> microbm25::Result<()> {
        if self.fail.get() {
            return Err(microbm25::Error::Io);
        }
        let at = offset as usize;
        self.reads.set(self.reads.get() + 1);
        let postings = u64::from_le_bytes(self.data[32..40].try_into().unwrap()) as usize;
        if at >= postings && at < self.positions {
            self.post_reads.set(self.post_reads.get() + 1);
        }
        if at + out.len() > self.positions {
            self.position_reads.set(self.position_reads.get() + 1);
        }
        out.copy_from_slice(&self.data[at..at + out.len()]);
        Ok(())
    }
}

#[test]
fn streaming_is_independent_of_arena_size_and_only_phrases_read_positions() {
    let mut b = Builder::default();
    for i in 0..300 {
        let text = if i % 137 == 0 {
            "長崎 solar battery battery"
        } else {
            "battery"
        };
        b.add("Σ", [text]).unwrap();
    }
    let data = b.finish().unwrap();
    let reader = Measured {
        data: &data,
        reads: Cell::new(0),
        positions: u64::from_le_bytes(data[40..48].try_into().unwrap()) as usize,
        position_reads: Cell::new(0),
        post_reads: Cell::new(0),
        fail: Cell::new(false),
    };
    let disk = [Segment::paged(&reader, data.len() as u64).unwrap()];
    let memory = [Segment::open(&data).unwrap()];
    let mut arena = GrowingArena::default();
    for text in [
        "battery AND solar",
        "σ OR 長崎",
        "\"solar battery battery\"",
    ] {
        let query = Query::parse(text).unwrap();
        let expected = search::<10>(&memory, &query).unwrap();
        assert!(!expected.is_empty());
        assert_eq!(
            search_in::<10>(&memory, &query, &mut [], |_| {}).unwrap(),
            expected
        );
        assert_eq!(
            search_in::<10>(&disk, &query, &mut [0], |_| {}),
            Err(microbm25::Error::Budget)
        );
        reader.position_reads.set(0);
        let mut previous = usize::MAX;
        for window in [1, 7, 512, 4096] {
            let bytes = query.buffer_bytes(window).unwrap();
            reader.reads.set(0);
            let actual =
                search_in::<10>(&disk, &query, arena.acquire(bytes).unwrap(), |_| {}).unwrap();
            assert_eq!(actual, expected);
            assert!(reader.reads.get() < previous);
            previous = reader.reads.get();
        }
        assert_eq!(reader.position_reads.get() > 0, text.contains('"'));
        reader.fail.set(true);
        assert_eq!(search::<10>(&disk, &query), Err(microbm25::Error::Io));
        reader.fail.set(false);
    }
    for constraint in [
        "battery AND missing",
        "\"battery missing\"",
        "battery AND (absent OR missing)",
    ] {
        reader.post_reads.set(0);
        assert!(
            search::<10>(&disk, &Query::parse(constraint).unwrap())
                .unwrap()
                .is_empty()
        );
        assert_eq!(reader.post_reads.get(), 0);
    }
    assert_eq!(
        search::<10>(&disk, &Query::parse("battery NOT solar").unwrap())
            .unwrap()
            .len(),
        10
    );
    assert!(arena.acquire(usize::MAX).is_err());
}

#[test]
fn published_cache_cost_is_sufficient_and_tight() {
    for clusters in [0, 1, 8, 9, 256] {
        let header = omnipotent_format::bundle::Header::new(clusters, 0, "test", 1, 1);
        let mut bytes = header.as_bytes().to_vec();
        bytes.resize(header.directory_len(), 0);
        let plan = CacheRequirements::inspect(&bytes).unwrap();
        assert_eq!(plan.routing_bytes, 8 + clusters.div_ceil(8) as usize * 260);
        assert_eq!(
            plan.index_bytes,
            omnipotent_format::bundle::Directory::parse(&bytes)
                .unwrap()
                .index_end()
        );
        bytes.resize(plan.index_bytes as usize, 0);
        let mut work = Box::new(Work::NEW);
        for stride in [
            plan.minimum_stride() - 1,
            plan.minimum_stride(),
            plan.maximum_stride(),
        ] {
            let mut memory = vec![0; stride * 2];
            let mounted = Index::new(&mut memory, 2).and_then(|mut idx| {
                embassy_futures::block_on(idx.mount(1, &mut Cursor::new(&bytes), &mut work))
            });
            if stride < plan.minimum_stride() {
                assert_eq!(mounted, Err(micropq::Error::Budget));
            } else {
                mounted.unwrap();
            }
        }
    }
}
