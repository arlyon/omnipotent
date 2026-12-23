//! Host benchmark driver. See verification/lab.py for recording and comparison.
use embassy_futures::block_on;
use omnipotent_format::bundle::{Header, Vector};
use omnipotent_index::{Budget, Cursor, Index, Kernel, Phase, WORK_BYTES, Work};
use std::{cmp::Reverse, env, fs, time::Instant};
use zerocopy::IntoBytes;

// Independent v2 prefix reader. These are trusted benchmark inputs, not a file validator.
fn word(b: &[u8], at: usize) -> usize {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) as usize
}
fn wide(b: &[u8], at: usize) -> u64 {
    u64::from_le_bytes(b[at..at + 8].try_into().unwrap())
}
fn dot(q: &[i8], x: &[u8]) -> i64 {
    assert_eq!(q.len(), x.len());
    q.iter()
        .zip(x)
        .map(|(&a, &b)| i64::from(a) * i64::from(b as i8))
        .sum()
}
fn norm(x: &[u8]) -> u32 {
    let sq = x.iter().map(|&b| i64::from(b as i8).pow(2) as u64).sum();
    (1u64 << 60).checked_div(sq).unwrap_or(0).isqrt() as u32
}
struct File<'a> {
    raw: &'a [u8],
    centers: &'a [[u8; 256]],
    book: &'a [u8],
    codes: &'a [[u8; 32]],
    vectors: &'a [[u8; 256]],
    norms: &'a [u8],
}
impl<'a> File<'a> {
    fn parse(raw: &'a [u8]) -> Self {
        assert_eq!(&raw[..8], b"OMNIBIN\x02");
        let n = word(raw, 8);
        let rows = word(raw, 32 + 4 * n);
        let start = (36 + 8 * n).next_multiple_of(16);
        let (centers, rest) = raw[start..].split_at(n * 256);
        let (book, rest) = rest.split_at(65536);
        let (codes, rest) = rest.split_at(rows * 32);
        let (vectors, norms) = rest.split_at(rows * 256);
        assert_eq!(norms.len(), rows * 4);
        Self {
            raw,
            centers: centers.as_chunks().0,
            book,
            codes: codes.as_chunks().0,
            vectors: vectors.as_chunks().0,
            norms,
        }
    }
    fn boundary(&self, i: usize) -> usize {
        word(self.raw, 32 + i * 4)
    }
    fn full(&self, q: &Vector, i: usize) -> i64 {
        dot(q, &self.vectors[i]) * word(self.norms, 4 * i) as i64
    }
    fn lut(&self, q: &Vector) -> (Vec<i64>, i64) {
        let mut values: Vec<_> = self
            .book
            .as_chunks::<8>()
            .0
            .iter()
            .enumerate()
            .map(|(i, v)| {
                let start = (i / 256) * 8;
                dot(&q[start..start + 8], v)
            })
            .collect();
        let peak = values.iter().map(|v| v.abs()).max().unwrap();
        let step = ((peak + 126) / 127).max(1);
        for v in &mut values {
            *v = (*v + step / 2).div_euclid(step);
        }
        (values, step << (14 - self.raw[29]))
    }
}

type Key = (Reverse<i64>, usize, usize);
struct Answer {
    hits: Vec<Key>,
    scanned: usize,
    recall_hits: usize,
    denominator: usize,
}

// Full sorts, no pruning, buffering, shared LUTs or production scoring calls.
// Exhaustive truth is a separate pass over *all* stored full vectors.
fn oracle(files: &[File<'_>], q: &Vector, budget: Budget) -> Answer {
    let mut roots = Vec::new();
    let mut truth = Vec::new();
    for (s, f) in files.iter().enumerate() {
        for (i, group) in f.centers.chunks(8).enumerate() {
            let sum: [i64; 256] =
                std::array::from_fn(|j| group.iter().map(|c| i64::from(c[j] as i8)).sum());
            let peak = sum.iter().map(|x| x.abs()).max().unwrap().max(1);
            let v = sum.map(|x| (x * 127 / peak) as i8 as u8);
            roots.push((Reverse(dot(q, &v) * i64::from(norm(&v))), s, i));
        }
        truth.extend((0..f.vectors.len()).map(|i| (Reverse(f.full(q, i)), s, i)));
    }
    truth.sort_unstable();
    truth.truncate(10);
    roots.sort_unstable();
    let mut leaves = Vec::new();
    for (_, s, root) in roots.into_iter().take(budget.roots) {
        let f = &files[s];
        for i in root * 8..((root + 1) * 8).min(f.centers.len()) {
            if f.boundary(i) == f.boundary(i + 1) {
                continue;
            }
            let n = word(f.raw, 36 + 4 * (f.centers.len() + i));
            leaves.push((Reverse(dot(q, &f.centers[i]) * n as i64), s, i));
        }
    }
    leaves.sort_unstable();
    let mut pq = Vec::new();
    let tables: Vec<_> = files.iter().map(|f| f.lut(q)).collect();
    let cap = (budget.scan_bytes / 32) as usize;
    for (_, s, i) in leaves.into_iter().take(budget.lists) {
        let f = &files[s];
        let (table, step) = &tables[s];
        let bias = dot(q, &f.centers[i]) << (14 - f.raw[28]);
        for row in (f.boundary(i)..f.boundary(i + 1)).take(cap - pq.len()) {
            let sum: i64 = f.codes[row]
                .iter()
                .enumerate()
                .map(|(j, &x)| table[j * 256 + usize::from(x)])
                .sum();
            pq.push((Reverse(bias + sum * step), s, row));
        }
    }
    let scanned = pq.len();
    pq.sort_unstable();
    let mut hits: Vec<_> = pq
        .into_iter()
        .take(budget.shortlist)
        .map(|(_, s, i)| (Reverse(files[s].full(q, i)), s, i))
        .collect();
    hits.sort_unstable();
    hits.truncate(10);
    let recall_hits = hits.iter().filter(|k| truth.contains(k)).count();
    Answer {
        hits,
        scanned,
        recall_hits,
        denominator: truth.len(),
    }
}

struct Input {
    files: Vec<Vec<u8>>,
    queries: Vec<Vector>,
    budget: Budget,
    ram: usize,
    fixture: Option<Vec<u8>>,
}
const CASE: usize = 416;
const DATA: usize = 84 + 32 * CASE;
fn fixture(path: &str) -> Input {
    let b = fs::read(path).unwrap();
    assert_eq!(&b[..8], b"OMNITEN\x02");
    let mut rest = &b[DATA..];
    let files = (0..10)
        .map(|s| {
            let (file, tail) = rest.split_at(word(&b, 40 + s * 4));
            rest = tail;
            file.to_vec()
        })
        .collect();
    assert!(rest.is_empty());
    let queries = b[84..DATA]
        .as_chunks::<CASE>()
        .0
        .iter()
        .map(|c| std::array::from_fn(|i| c[i] as i8))
        .collect();
    let budget = Budget {
        roots: word(&b, 12),
        lists: word(&b, 16),
        shortlist: word(&b, 80),
        block_bytes: word(&b, 20) as u32,
        scan_bytes: wide(&b, 24),
    };
    Input {
        files,
        queries,
        budget,
        ram: word(&b, 8),
        fixture: Some(b),
    }
}

fn synthetic(
    rows: usize,
    slots: usize,
    shape: &str,
    shortlist: usize,
    scan: u64,
    queries: usize,
) -> Input {
    assert!((1..=32).contains(&slots) && rows >= slots && queries > 0);
    let mut seed = 0x749ac132u32;
    let mut byte = || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as u8
    };
    let files = (0..slots)
        .map(|s| {
            let n = rows / slots + usize::from(s < rows % slots);
            let h = Header::new(17, 0, "lab-v1", 7, 8 + (s % 3) as u8);
            let mut b = h.as_bytes().to_vec();
            for i in 0..=17 {
                let end = match shape {
                    "skew" if i < 17 => n * i / 128,
                    "sparse" if i < 17 => n * (i / 8) / 3,
                    _ => n * i / 17,
                };
                b.extend(u32::try_from(end).unwrap().to_le_bytes());
            }
            let mut centers = vec![[0u8; 256]; 17];
            for center in &mut centers {
                if shape != "ties" {
                    center.fill_with(&mut byte);
                }
                b.extend(norm(center).to_le_bytes());
            }
            b.resize(h.directory_len(), 0);
            b.extend(centers.as_bytes());
            for i in 0..65536 {
                b.push(match shape {
                    "ties" => 0,
                    "shared" => (i * 37 + i / 16) as u8,
                    _ => byte(),
                });
            }
            b.extend((0..n * 32).map(|_| byte()));
            let mut norms = Vec::with_capacity(n * 4);
            for _ in 0..n {
                let v: [u8; 256] =
                    std::array::from_fn(|_| if shape == "ties" { 1 } else { byte() });
                b.extend(v);
                norms.extend(norm(&v).to_le_bytes());
            }
            b.extend(norms);
            b
        })
        .collect();
    let queries = (0..queries)
        .map(|j| {
            std::array::from_fn(|i| match j {
                0 => -128,
                1 => 127,
                2 => i as i8,
                _ => byte() as i8,
            })
        })
        .collect();
    Input {
        files,
        queries,
        budget: Budget {
            roots: slots * 2,
            lists: slots * 8,
            shortlist,
            block_bytes: 512,
            scan_bytes: scan,
        },
        ram: WORK_BYTES + slots * 8192,
        fixture: None,
    }
}

// Build board expectations from the independent oracle, never measured hits.
fn export(input: &Input, answers: &[Answer], digest: u64, path: &str) {
    use std::io::Write;
    assert_eq!(input.files.len(), 10);
    assert_eq!(answers.len(), 32);
    let mut out = b"OMNITEN\x02".to_vec();
    let b = input.budget;
    for n in [input.ram, b.roots, b.lists, b.block_bytes as usize] {
        out.extend(u32::try_from(n).unwrap().to_le_bytes());
    }
    out.extend(b.scan_bytes.to_le_bytes());
    out.extend(digest.to_le_bytes());
    for file in &input.files {
        out.extend(u32::try_from(file.len()).unwrap().to_le_bytes());
    }
    out.extend((b.shortlist as u32).to_le_bytes());
    for (q, a) in input.queries.iter().zip(answers) {
        out.extend(q.as_bytes());
        assert_eq!(a.hits.len(), 10);
        for &(Reverse(score), slot, row) in &a.hits {
            out.extend((slot as u32).to_le_bytes());
            out.extend((row as u32).to_le_bytes());
            out.extend(score.to_le_bytes());
        }
    }
    for file in &input.files {
        out.extend(file);
    }
    assert!(out.len() <= 15 * 1024 * 1024);
    fs::File::create_new(path).unwrap().write_all(&out).unwrap();
}

const FLASH_BUDGET: Budget = Budget {
    roots: 2,
    lists: 8,
    shortlist: 128,
    scan_bytes: 131072,
    block_bytes: 512,
};

// A complete v2 bundle lives separately in the 31 MiB data partition.
// Reuse the catalog workload's query vectors, never its multi-slot answers.
fn flash_fixture(path: &str, workload: &str, output: &str) {
    use omnipotent_format::{
        DocumentId,
        bundle::{Bundle, Directory},
    };
    use std::io::Write;
    let raw = fs::read(path).unwrap();
    let bundle = Bundle::parse(&raw).unwrap();
    let d = Directory::parse(&raw).unwrap();
    let articles = bundle.article_count();
    assert!((16 * 1024 * 1024..=31 * 1024 * 1024).contains(&raw.len()));
    assert!(articles > 0 && 40 + CASE * 32 + 4 * articles <= 65536);
    let hash = |s: &[u8]| {
        s.iter().fold(0x811c9dc5u32, |h, &b| {
            (h ^ u32::from(b)).wrapping_mul(16777619)
        })
    };
    let file = File::parse(&raw[..d.index_end() as usize]);
    let budget = FLASH_BUDGET;
    let mut out = b"OMNIFLS\x01".to_vec();
    let edge = 15 * 1024 * 1024;
    for field in [
        raw.len(),
        hash(&raw) as usize,
        articles,
        hash(&raw[edge - 32..edge + 32]) as usize,
        budget.roots,
        budget.lists,
        budget.shortlist,
        budget.scan_bytes as usize,
    ] {
        out.extend(u32::try_from(field).unwrap().to_le_bytes());
    }
    let mut recall = 0;
    let mut scanned = 0;
    let mut work = Work::NEW;
    let mut ram = vec![0; 32768];
    let mut idx = Index::new(&mut ram, 1).unwrap();
    let mut io = [Cursor::new(&raw)];
    block_on(idx.mount(0, &mut io[0], &mut work)).unwrap();
    for q in fixture(workload).queries {
        let a = oracle(std::slice::from_ref(&file), &q, budget);
        let result = block_on(idx.search(
            &mut io,
            &mut work,
            &mut omnipotent_index::Scalar,
            &q,
            budget,
        ))
        .unwrap();
        assert_eq!(result.hits.len(), 10);
        assert_eq!(a.hits.len(), 10);
        assert_eq!(result.stats.pq_bytes, a.scanned as u64 * 32);
        out.extend(q.as_bytes());
        for (hit, &(Reverse(score), slot, row)) in result.hits.iter().zip(&a.hits) {
            assert_eq!(
                (hit.score, hit.bundle as usize, hit.row as usize),
                (score, slot, row)
            );
            out.extend((slot as u32).to_le_bytes());
            out.extend((row as u32).to_le_bytes());
            out.extend(score.to_le_bytes());
        }
        recall += a.recall_hits;
        scanned += a.scanned;
    }
    for i in 0..articles {
        let id = DocumentId(i as u32);
        bundle.article(id).unwrap().title().unwrap();
        out.extend(hash(bundle.article_bytes(id).unwrap()).to_le_bytes());
    }
    println!(
        "bundle={} rows={} articles={articles} scanned={scanned} recall={recall}/320 query_bytes={}",
        raw.len(),
        d.rows,
        out.len()
    );
    fs::File::create_new(output)
        .unwrap()
        .write_all(&out)
        .unwrap();
}

struct Timer {
    last: Instant,
    phase: usize,
    ns: [u128; 4],
}
impl Kernel for Timer {
    fn begin(&mut self, phase: Phase) {
        let now = Instant::now();
        self.ns[self.phase] += (now - self.last).as_nanos();
        self.phase = phase as usize;
        self.last = now;
    }
}
fn main() {
    let args: Vec<_> = env::args().skip(1).collect();
    let mut input = match args
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["flash", bundle, workload, out] => return flash_fixture(bundle, workload, out),
        ["fixture", path] => fixture(path),
        ["bundle", path, workload, kib] => {
            use omnipotent_format::bundle::{Bundle, Directory};
            let mut bytes = fs::read(path).unwrap();
            Bundle::parse(&bytes).unwrap();
            let end = Directory::parse(&bytes).unwrap().index_end();
            bytes.truncate(usize::try_from(end).unwrap());
            Input {
                files: vec![bytes],
                queries: fixture(workload).queries,
                budget: FLASH_BUDGET,
                ram: kib.parse::<usize>().unwrap().checked_mul(1024).unwrap(),
                fixture: None,
            }
        }
        ["export", _] => synthetic(24000, 10, "shared", 128, 8 * 1024 * 1024, 32),
        ["synthetic", rows, slots, shape, k, scan, queries] => synthetic(
            rows.parse().unwrap(),
            slots.parse().unwrap(),
            shape,
            k.parse().unwrap(),
            scan.parse().unwrap(),
            queries.parse().unwrap(),
        ),
        _ => panic!("use verification/lab.py"),
    };
    let files: Vec<_> = input.files.iter().map(|f| File::parse(f)).collect();
    let expected: Vec<_> = input
        .queries
        .iter()
        .map(|q| oracle(&files, q, input.budget))
        .collect();
    if let Some(f) = &input.fixture {
        for (a, case) in expected.iter().zip(f[84..DATA].as_chunks::<CASE>().0) {
            assert_eq!(a.hits.len(), 10);
            for (key, h) in a.hits.iter().zip(case[256..].as_chunks::<16>().0) {
                assert_eq!(
                    *key,
                    (Reverse(wide(h, 8) as i64), word(h, 0), word(h, 4)),
                    "fixture disagrees with oracle"
                );
            }
        }
    }
    let rows: usize = files.iter().map(|f| f.codes.len()).sum();
    let rounds: usize = env::var("LAB_ROUNDS").unwrap().parse().unwrap();
    let mode = env::var("LAB_MODE").unwrap();
    match mode.as_str() {
        "resident" => {
            input.ram = WORK_BYTES
                + input.files.len() * (input.files.iter().map(Vec::len).max().unwrap() + 16384)
        }
        "buffered" | "mapped" => input.ram = WORK_BYTES + input.files.len() * 4096,
        "fixture" => assert!(input.fixture.is_some()),
        "bundle" => assert!(args[0] == "bundle" && input.ram > WORK_BYTES),
        "export" => input.ram = 2 * 1024 * 1024,
        _ => panic!("bad mode"),
    }
    let mut io: Vec<_> = input.files.iter().map(|b| Cursor::new(b)).collect();
    let mut arena = vec![0; input.ram - WORK_BYTES];
    let mut work = Work::NEW;
    let start = Instant::now();
    let mut idx = Index::new(&mut arena, io.len()).unwrap();
    for (i, file) in io.iter_mut().enumerate() {
        block_on(idx.mount(i, file, &mut work)).unwrap();
    }
    let mount = start.elapsed().as_nanos();
    if mode == "export" {
        export(&input, &expected, idx.digest(), &args[1]);
        return;
    }
    if mode == "fixture" {
        assert_eq!(idx.digest(), wide(input.fixture.as_ref().unwrap(), 32));
    }
    let mut cursors: Vec<_> = input.files.iter().map(|b| Cursor::new(b)).collect();
    let mut buffered: Vec<_> = io.iter_mut().collect();
    println!(
        "rows,ram,mount_ns,round,query,elapsed_ns,route_ns,books_ns,scan_ns,rerank_ns,pq_bytes,backing_bytes,seeks,books,recall_hits,truth"
    );
    let warmup = Instant::now();
    let mut round = 0;
    while round <= rounds {
        for (i, (q, a)) in input.queries.iter().zip(&expected).enumerate() {
            let mut timer = Timer {
                last: Instant::now(),
                phase: 0,
                ns: [0; 4],
            };
            let start = timer.last;
            let result = if matches!(mode.as_str(), "buffered" | "bundle") {
                block_on(idx.search(&mut buffered, &mut work, &mut timer, q, input.budget))
            } else {
                // Cursor itself opts into mapping; &mut Cursor is the buffered backend.
                block_on(idx.search(&mut cursors, &mut work, &mut timer, q, input.budget))
            }
            .unwrap();
            timer.begin(Phase::Route);
            let elapsed = (timer.last - start).as_nanos();
            let got: Vec<_> = result
                .hits
                .iter()
                .map(|h| (Reverse(h.score), usize::from(h.bundle), h.row as usize))
                .collect();
            assert_eq!(got, a.hits, "query {i}");
            let st = result.stats;
            assert_eq!(st.pq_bytes, a.scanned as u64 * 32);
            if round > 0 {
                let [route, books, scan, rerank] = timer.ns;
                println!(
                    "{rows},{},{mount},{round},{i},{elapsed},{route},{books},{scan},{rerank},{},{},{},{},{},{}",
                    input.ram,
                    st.pq_bytes,
                    st.block_bytes,
                    st.seeks,
                    st.books,
                    a.recall_hits,
                    a.denominator
                );
            }
        }
        if round > 0 || warmup.elapsed().as_millis() >= 250 {
            round += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tie_breaks_and_scan_remainder_are_independent_of_full_truth() {
        let input = synthetic(340, 2, "ties", 10, 3 * 32 + 31, 1);
        let files: Vec<_> = input.files.iter().map(|f| File::parse(f)).collect();
        let a = oracle(&files, &[1; 256], input.budget);
        assert_eq!((a.scanned, a.recall_hits, a.denominator), (3, 3, 10));
        let score = 256 * (1_i64 << 26);
        assert_eq!(
            a.hits,
            (0..3)
                .map(|row| (Reverse(score), 0, row))
                .collect::<Vec<_>>()
        );
    }

    #[test]
    fn exhaustive_truth_can_win_outside_the_budget() {
        let mut input = synthetic(170, 1, "ties", 10, 320, 1);
        // Ten excluded rows have a higher stored norm and outrank every scanned row.
        let file = &mut input.files[0];
        let end = file.len();
        file[end - 40..].fill(255);
        let a = oracle(&[File::parse(file)], &[1; 256], input.budget);
        assert_eq!((a.scanned, a.recall_hits, a.denominator), (10, 0, 10));
    }
}
