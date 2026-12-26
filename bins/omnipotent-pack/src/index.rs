use anyhow::{Context, Result, ensure};
use embedded_io_async::{ErrorKind, ErrorType, Read, Seek, SeekFrom};
use omnipotent_format::bundle::{Directory, Vector, dot, inverse_norm, quantize};
use omnipotent_index::{Budget, Index, Scalar, WORK_BYTES, Work};
use std::{
    fs::File,
    io::{Read as StdRead, Seek as StdSeek, Write},
    path::PathBuf,
    time::Instant,
};
use zerocopy::{FromBytes, IntoBytes};

#[derive(clap::Args)]
pub struct Options {
    /// Ordered source slots; do not reorder when verifying an existing cache.
    #[arg(long,required=true,num_args=1..)]
    input: Vec<PathBuf>,
    #[arg(long, default_value_t = 2048)]
    ram_kib: usize,
    #[arg(long)]
    output: Option<PathBuf>,
    #[arg(long)]
    verify: Option<PathBuf>,
    #[arg(long)]
    bench: bool,
    /// Export 32 queries, host results and ten searchable prefixes for the S31.
    #[arg(long, requires = "bench")]
    fixture: Option<PathBuf>,
    #[arg(long, default_value_t = 32)]
    roots: usize,
    #[arg(long, default_value_t = 64)]
    lists: usize,
    /// Number of PQ candidates to rerank using the stored INT8 vectors (10..256).
    #[arg(long, default_value_t = 100)]
    shortlist: usize,
    #[arg(long, default_value_t = 8388608)]
    scan_bytes: u64,
    #[arg(long, default_value_t = 512)]
    block_bytes: u32,
    #[arg(long, default_value_t = 20)]
    mbps: u32,
    #[arg(long, default_value_t = 500)]
    seek_us: u32,
}
// The OMNIBIN v1 envelope occupies one 4 KiB page. Search offsets and cache keys
// remain relative to the OMNIPQ8 search prefix.
pub(crate) struct Source(File, omnipotent_index::ReadCost, u64);
impl Source {
    pub(crate) fn plain(file: File) -> Self {
        Self(
            file,
            omnipotent_index::ReadCost {
                mbps: 1,
                seek_us: 0,
            },
            0,
        )
    }
    fn open(path: &PathBuf, cost: omnipotent_index::ReadCost) -> Result<Self> {
        use omnipotent_format::v1;
        let mut file = File::open(path)?;
        let mut head = [0; v1::HEADER_BYTES + 2112];
        file.read_exact(&mut head[..8])?;
        let base = if head.starts_with(&v1::MAGIC) {
            file.read_exact(&mut head[8..])?;
            v1::Layout::parse(&head, file.metadata()?.len())?
                .search()
                .start
        } else {
            0
        };
        file.seek(std::io::SeekFrom::Start(base))?;
        Ok(Self(file, cost, base))
    }
}
impl omnipotent_index::Storage for Source {
    fn cost(&self) -> Option<omnipotent_index::ReadCost> {
        Some(self.1)
    }
}
impl ErrorType for Source {
    type Error = ErrorKind;
}
impl Read for Source {
    async fn read(&mut self, b: &mut [u8]) -> Result<usize, ErrorKind> {
        self.0.read(b).map_err(|_| ErrorKind::Other)
    }
}
impl Seek for Source {
    async fn seek(&mut self, p: SeekFrom) -> Result<u64, ErrorKind> {
        let p = match p {
            SeekFrom::Start(x) => {
                std::io::SeekFrom::Start(x.checked_add(self.2).ok_or(ErrorKind::InvalidInput)?)
            }
            SeekFrom::End(x) => std::io::SeekFrom::End(x),
            SeekFrom::Current(x) => std::io::SeekFrom::Current(x),
        };
        self.0
            .seek(p)
            .map_err(|_| ErrorKind::Other)?
            .checked_sub(self.2)
            .ok_or(ErrorKind::InvalidInput)
    }
}

pub async fn run(o: Options) -> Result<()> {
    ensure!(
        o.mbps > 0 && o.input.len() <= 32 && (o.output.is_some() || o.verify.is_some() || o.bench),
        "supply --output, --verify or --bench, 1..32 sources and positive bandwidth"
    );
    let ram = o.ram_kib.checked_mul(1024).context("RAM overflow")?;
    let bytes = ram
        .checked_sub(WORK_BYTES)
        .context("RAM below workspace minimum")?;
    let mut memory = Vec::new();
    memory.try_reserve_exact(bytes)?;
    memory.resize(bytes, 0);
    let mut work = Work::NEW;
    let mut sources = o
        .input
        .iter()
        .map(|p| {
            Source::open(
                p,
                omnipotent_index::ReadCost {
                    mbps: o.mbps,
                    seek_us: o.seek_us,
                },
            )
        })
        .collect::<Result<Vec<_>>>()?;
    let mut idx = Index::new(&mut memory, sources.len())?;
    let start = Instant::now();
    for (slot, io) in sources.iter_mut().enumerate() {
        idx.mount(slot, io, &mut work)
            .await
            .with_context(|| format!("mount {}", o.input[slot].display()))?;
    }
    let us = start.elapsed().as_micros();
    let digest = idx.digest();
    println!(
        "slots={} RAM={} mount_us={us} digest={digest:016x}",
        sources.len(),
        ram
    );
    if let Some(p) = &o.verify {
        let mut f = File::open(p)?;
        let mut buf = [0u8; 8192];
        let mut ok = true;
        idx.encode(|bytes| {
            for chunk in bytes.chunks(buf.len()) {
                ok &= f.read_exact(&mut buf[..chunk.len()]).is_ok() && &buf[..chunk.len()] == chunk;
            }
        });
        ensure!(
            ok && f.read(&mut buf)? == 0,
            "cache differs from rebuilt index"
        );
        println!("cache verified");
    }
    if let Some(p) = &o.output {
        let mut f = File::create_new(p)?;
        let mut result = Ok(());
        idx.encode(|b| {
            if result.is_ok() {
                result = f.write_all(b)
            }
        });
        result?;
        f.sync_all()?;
    }
    if !o.bench {
        return Ok(());
    }
    let budget = Budget {
        roots: o.roots,
        lists: o.lists,
        shortlist: o.shortlist,
        scan_bytes: o.scan_bytes,
        block_bytes: o.block_bytes,
    };
    let mut prefixes = Vec::new();
    let mut vectors = Vec::new();
    let mut leaf_count = 0;
    // Only the reference benchmark materializes the source indexes. This is
    // outside the engine RAM budget, as is the emulated storage on the S31.
    for (slot, src) in sources.iter_mut().enumerate() {
        let mut head = [0u8; 2112];
        src.0.seek(std::io::SeekFrom::Start(src.2))?;
        src.0.read_exact(&mut head)?;
        let d = Directory::parse(&head)?;
        leaf_count += d.header.clusters();
        let size = usize::try_from(d.index_end())?;
        ensure!(
            size <= 64 * 1024 * 1024,
            "benchmark fixture exceeds 64 MiB per source"
        );
        let mut data = vec![0u8; size];
        src.0.seek(std::io::SeekFrom::Start(src.2))?;
        src.0.read_exact(&mut data)?;
        for (row, v) in data[d.vectors_offset() as usize..d.norms_offset() as usize]
            .as_chunks::<256>()
            .0
            .iter()
            .enumerate()
        {
            let v = Vector::read_from_bytes(v).unwrap();
            vectors.push((slot as u16, row as u32, v, inverse_norm(&v)));
        }
        prefixes.push(data);
    }
    ensure!(
        vectors.len() >= 100 && leaf_count <= 1024,
        "benchmark requires >=100 rows, <=1024 lists"
    );
    let mut cases = Vec::new();
    let mut timings = Vec::new();
    let mut sim = Vec::new();
    let mut totals = [0u64; 7];
    let mut truth = Vec::with_capacity(vectors.len());
    for i in 0..32 {
        let j = i * vectors.len() / 32;
        let k = (j + vectors.len() / 3) % vectors.len();
        let q = quantize(&core::array::from_fn(|p| {
            f32::from(vectors[j].2[p]) + f32::from(vectors[k].2[p])
        }))?;
        let t = Instant::now();
        let got = idx
            .search(&mut sources, &mut work, &mut Scalar, &q, budget)
            .await?;
        timings.push(t.elapsed().as_micros());
        let stats = got.stats;
        sim.push(stats.storage_us(o.mbps, o.seek_us).unwrap());
        let flat = idx
            .search(
                &mut sources,
                &mut work,
                &mut Scalar,
                &q,
                Budget {
                    roots: usize::MAX,
                    lists: leaf_count,
                    scan_bytes: u64::MAX,
                    ..budget
                },
            )
            .await?;
        truth.clear();
        truth.extend(
            vectors
                .iter()
                .map(|(s, r, v, n)| (-i64::from(dot(&q, v)) * i64::from(*n), *s, *r)),
        );
        truth.select_nth_unstable(10);
        let recall = |r: &omnipotent_index::Results| {
            r.hits
                .iter()
                .filter(|h| truth[..10].contains(&(-h.score, h.bundle, h.row)))
                .count() as u64
        };
        for (dst, x) in totals.iter_mut().zip([
            stats.pq_bytes,
            stats.block_bytes,
            stats.seeks.into(),
            stats.books.into(),
            recall(&got),
            recall(&flat),
            stats.lists.into(),
        ]) {
            *dst += x;
        }
        cases.extend(q.as_bytes());
        if o.fixture.is_some() {
            ensure!(got.hits.len() == 10, "insufficient hits for board fixture");
        }
        for h in got.hits {
            cases.extend(u32::from(h.bundle).to_le_bytes());
            cases.extend(h.row.to_le_bytes());
            cases.extend(h.score.to_le_bytes());
        }
    }
    timings.sort_unstable();
    sim.sort_unstable();
    println!(
        "32 queries linux_us p50={} p95={} simulated_io_us p50={} p95={} ({}MB/s {}us/seek {}B blocks)",
        timings[15], timings[30], sim[15], sim[30], o.mbps, o.seek_us, o.block_bytes
    );
    println!(
        "mean pq_bytes={} device_bytes={} seeks={} books={:.2} lists={} recall@10={:.2}% flat={:.2}%",
        totals[0] / 32,
        totals[1] / 32,
        totals[2] / 32,
        totals[3] as f64 / 32.,
        totals[6] / 32,
        totals[4] as f64 / 3.2,
        totals[5] as f64 / 3.2
    );
    if let Some(p) = o.fixture {
        ensure!(
            prefixes.len() == 10 && ram <= u32::MAX as usize && budget.roots <= 1024,
            "board expects ten inputs and <=1024 coarse probes"
        );
        // Match the ROM's 24-bit addressing and the benchmark's 2 MiB reserve.
        let length = 84 + cases.len() + prefixes.iter().map(Vec::len).sum::<usize>();
        ensure!(
            length <= 15 * 1024 * 1024 && ram <= 30 * 1024 * 1024 - length,
            "fixture and RAM must fit the S31 benchmark's flash and PSRAM windows"
        );
        let mut f = File::create_new(p)?;
        f.write_all(b"OMNITEN\x02")?;
        for x in [ram as u32, o.roots as u32, o.lists as u32, o.block_bytes] {
            f.write_all(&x.to_le_bytes())?;
        }
        f.write_all(&budget.scan_bytes.to_le_bytes())?;
        f.write_all(&digest.to_le_bytes())?;
        for data in &prefixes {
            f.write_all(&(data.len() as u32).to_le_bytes())?;
        }
        f.write_all(&(budget.shortlist as u32).to_le_bytes())?;
        f.write_all(&cases)?;
        for data in prefixes {
            f.write_all(&data)?;
        }
        f.sync_all()?;
    }
    Ok(())
}
