mod direct;
mod shard;
mod stream;
use super::Package;
use anyhow::{Context, Result, ensure};
pub use direct::finalize_grouped_workers;
use ndarray::{Array2, Array3, ArrayView1, Axis};
use omnipotent_format::{
    bundle::{
        CODEWORDS, Code, DIMENSIONS, Header, SUB_DIM, SUBVECTORS, Vector, inverse_norm, quantize,
    },
    package::PassageRef,
    v3,
};
use rand::{SeedableRng, rngs::StdRng, seq::index};
use reductive::{
    kmeans::{KMeans, KMeansWithCentroids, NIterationsCondition, RandomInstanceCentroids},
    pq::{Pq, QuantizeVector, TrainPq},
};
pub use shard::{recode, shard};
use std::{
    io::{BufWriter, Write},
    path::Path,
    thread,
};
use zerocopy::{FromBytes, IntoBytes};

const SAMPLE: u64 = 8192;

fn reduce(worker: &Package, bytes: &[u8]) -> Result<[f32; DIMENSIONS]> {
    let raw = worker.checked_vector(bytes)?;
    normalize(core::array::from_fn(|i| raw[i].get()))
}

fn normalize(values: [f32; DIMENSIONS]) -> Result<[f32; DIMENSIONS]> {
    let norm = values.iter().map(|v| v * v).sum::<f32>().sqrt();
    ensure!(norm.is_finite() && norm > 0., "invalid 256d embedding norm");
    Ok(values.map(|v| v / norm))
}

fn nearest(centers: &Array2<f32>, row: ArrayView1<'_, f32>) -> usize {
    centers
        .outer_iter()
        .enumerate()
        .max_by(|(_, a), (_, b)| {
            let score = |c: &ArrayView1<'_, f32>| {
                let norm = c.dot(c).sqrt();
                if norm > 0. { row.dot(c) / norm } else { 0. }
            };
            score(a).total_cmp(&score(b))
        })
        .map_or(0, |(cluster, _)| cluster)
}

fn train(worker: &Package, clusters: usize) -> Result<(Array2<f32>, Pq<f32>)> {
    let n = worker.progress.passages;
    let samples = n.min(SAMPLE);
    let mut data = Vec::with_capacity(samples as usize * DIMENSIONS);
    for i in 0..samples {
        let id = i * n / samples;
        let vector = worker
            .vectors
            .get(id.to_be_bytes())?
            .context("missing training vector")?;
        data.extend(reduce(worker, &vector)?);
    }
    train_samples(data, clusters)
}

fn train_samples(data: Vec<f32>, clusters: usize) -> Result<(Array2<f32>, Pq<f32>)> {
    let residuals = Array2::from_shape_vec((data.len() / DIMENSIONS, DIMENSIONS), data)?;
    let mut rng = StdRng::seed_from_u64(42);
    let centers = if clusters == 0 {
        Array2::zeros((0, DIMENSIONS))
    } else if clusters == 1 {
        residuals
            .mean_axis(Axis(0))
            .context("empty training set")?
            .insert_axis(Axis(0))
    } else {
        train_centers(residuals.view(), clusters, &mut rng)
    };
    fit_pq(residuals, centers, rng)
}

#[cfg(test)]
#[test]
fn training_repeats_coarse_centers_and_subquantizers() -> Result<()> {
    let samples = (0..300)
        .flat_map(|row| {
            (0..DIMENSIONS).map(move |i| ((row * 31 + i * 7 + row * i) % 1021) as f32 * 0.001)
        })
        .collect::<Vec<_>>();
    let (a, pq_a) = train_samples(samples.clone(), 4)?;
    let (b, pq_b) = train_samples(samples, 4)?;
    assert_eq!(a, b);
    assert_eq!(pq_a.subquantizers(), pq_b.subquantizers());
    Ok(())
}

fn train_centers(data: ndarray::ArrayView2<'_, f32>, k: usize, rng: &mut StdRng) -> Array2<f32> {
    // The upstream initializer iterates a randomly seeded HashSet, even with a fixed RNG.
    // Sort the sampled indices so centroid labels and tie-breaking are reproducible.
    let mut selected = index::sample(rng, data.nrows(), k).into_vec();
    selected.sort_unstable();
    let mut centers = data.select(Axis(0), &selected);
    data.kmeans_with_centroids(Axis(0), centers.view_mut(), NIterationsCondition(10));
    centers
}

fn fit_pq(
    mut residuals: Array2<f32>,
    centers: Array2<f32>,
    mut rng: StdRng,
) -> Result<(Array2<f32>, Pq<f32>)> {
    let samples = residuals.nrows() as u64;
    for mut row in residuals.outer_iter_mut() {
        let cluster = nearest(&centers, row.view());
        row -= &centers.row(cluster);
    }
    let pq = if samples < CODEWORDS as u64 {
        // With fewer than 256 points, each residual subvector can have an exact codeword.
        Pq::new(
            None,
            Array3::from_shape_fn((SUBVECTORS, CODEWORDS, SUB_DIM), |(m, c, d)| {
                if samples == 0 {
                    0.
                } else {
                    residuals[[c % samples as usize, m * SUB_DIM + d]]
                }
            }),
        )
    } else {
        let seeds = (0..SUBVECTORS)
            .map(|_| StdRng::from_rng(&mut rng))
            .collect::<std::result::Result<Vec<_>, _>>()?;
        let threads = thread::available_parallelism()
            .map_or(1, std::num::NonZeroUsize::get)
            .min(12);
        let block = SUBVECTORS.div_ceil(threads);
        let books = thread::scope(|scope| {
            let handles: Vec<_> = seeds
                .chunks(block)
                .enumerate()
                .map(|(batch, seeds)| {
                    let data = residuals.view();
                    scope.spawn(move || {
                        seeds
                            .iter()
                            .cloned()
                            .enumerate()
                            .flat_map(|(i, mut rng)| {
                                let start = (batch * block + i) * SUB_DIM;
                                let points = data.slice(ndarray::s![.., start..start + SUB_DIM]);
                                train_centers(points, CODEWORDS, &mut rng).into_iter()
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            let mut books = Vec::with_capacity(SUBVECTORS * CODEWORDS * SUB_DIM);
            for handle in handles {
                books.extend(
                    handle
                        .join()
                        .map_err(|_| anyhow::anyhow!("PQ training worker panicked"))?,
                );
            }
            Ok::<_, anyhow::Error>(books)
        })?;
        Pq::new(
            None,
            Array3::from_shape_vec((SUBVECTORS, CODEWORDS, SUB_DIM), books)?,
        )
    };
    ensure!(
        centers
            .iter()
            .chain(pq.subquantizers().iter())
            .all(|v| v.is_finite()),
        "non-finite index training result"
    );
    Ok((centers, pq))
}

// Independent binary scales preserve relative magnitudes across all centroids
// and across all residual words. Rerank vectors instead get per-row scales.
fn scale_bits(values: impl Iterator<Item = f32>) -> u8 {
    let peak = values.map(f32::abs).fold(0., f32::max);
    (0..=14)
        .rev()
        .find(|&b| peak * (1u32 << b) as f32 <= 127.)
        .unwrap_or(0)
}

// Random-access sources let both finalization and sharding use exactly the
// same wire traversal, without retaining every full vector or article in RAM.
enum Reference {
    Single(PassageRef),
    Group(v3::Group),
}

struct Source<V, P, A> {
    documents: u32,
    vector: V,
    passage: P,
    article: A,
}

fn fixed(x: f32, bits: u8) -> i8 {
    (x * (1u32 << bits) as f32).round() as i8
}

struct BundleOutput<'a, W, V, P, A> {
    out: &'a mut W,
    header: Header,
    packed: &'a [Vector],
    pq: &'a Pq<f32>,
    book_bits: u8,
    rows: &'a [Vec<(u32, Code)>],
    source: Source<V, P, A>,
}

impl<W, V, P, A, B> stream::Output<(u32, Code), anyhow::Error> for BundleOutput<'_, W, V, P, A>
where
    W: Write,
    V: Fn(u32) -> Result<Vector>,
    P: FnMut(u32) -> Result<Reference>,
    A: Fn(u32) -> Result<B>,
    B: AsRef<[u8]>,
{
    fn bytes(&mut self, bytes: &[u8]) -> Result<()> {
        Ok(self.out.write_all(bytes)?)
    }

    fn header(&mut self) -> Result<()> {
        Ok(self.out.write_all(self.header.as_bytes())?)
    }

    fn cluster_len(&self, i: usize) -> Result<u32> {
        Ok(u32::try_from(self.rows[i].len())?)
    }

    fn center_norm(&self, i: usize) -> u32 {
        inverse_norm(&self.packed[i])
    }

    fn padding(&mut self) -> Result<()> {
        self.bytes(&[0; 16][..self.header.padding()])
    }

    fn centers(&mut self) -> Result<()> {
        self.bytes(self.packed.as_bytes())
    }

    fn books(&mut self) -> Result<()> {
        for &f in self.pq.subquantizers() {
            self.out
                .write_all(&fixed(f, self.book_bits).to_le_bytes())?;
        }
        Ok(())
    }

    fn code(&mut self, (_, code): &(u32, Code)) -> Result<()> {
        self.bytes(code)
    }

    fn vector(&mut self, &(id, _): &(u32, Code)) -> Result<u32> {
        let vector = (self.source.vector)(id)?;
        self.bytes(vector.as_bytes())?;
        Ok(inverse_norm(&vector))
    }

    fn norms(&mut self, norms: &[[u8; 4]]) -> Result<()> {
        self.bytes(norms.as_bytes())
    }

    fn passage(&mut self, &(id, _): &(u32, Code)) -> Result<()> {
        match (self.source.passage)(id)? {
            Reference::Single(reference) => {
                ensure!(
                    reference.resource().0 < self.source.documents,
                    "unknown passage document"
                );
                self.bytes(reference.bytes())
            }
            Reference::Group(group) => self.bytes(&group.encode()),
        }
    }

    fn article_len(&self, i: usize) -> Result<u64> {
        let article = (self.source.article)(u32::try_from(i)?)?;
        ensure!(!article.as_ref().is_empty(), "empty article");
        Ok(u64::try_from(article.as_ref().len())?)
    }

    fn article(&mut self, i: usize) -> Result<()> {
        self.bytes((self.source.article)(u32::try_from(i)?)?.as_ref())
    }

    fn overflow(&self, article: bool) -> anyhow::Error {
        if article {
            anyhow::anyhow!("article arena overflow")
        } else {
            anyhow::anyhow!("too many passages")
        }
    }
}

fn write_bundle<A: AsRef<[u8]>>(
    out: &mut impl Write,
    centers: &Array2<f32>,
    pq: &Pq<f32>,
    rows: &[Vec<(u32, Code)>],
    make_header: impl FnOnce(u8, u8) -> Header,
    source: Source<
        impl Fn(u32) -> Result<Vector>,
        impl FnMut(u32) -> Result<Reference>,
        impl Fn(u32) -> Result<A>,
    >,
) -> Result<()> {
    ensure!(centers.nrows() == rows.len(), "cluster count mismatch");
    let center_bits = scale_bits(centers.iter().copied());
    let book_bits = scale_bits(pq.subquantizers().iter().copied());
    let header = make_header(center_bits, book_bits);
    let packed: Vec<Vector> = centers
        .outer_iter()
        .map(|row| core::array::from_fn(|i| fixed(row[i], center_bits)))
        .collect();
    let docs = source.documents;
    let output = BundleOutput {
        out,
        header,
        packed: &packed,
        pq,
        book_bits,
        rows,
        source,
    };
    stream::serialize(rows, docs, output, rows.iter().map(Vec::len).sum())?;
    Ok(())
}

pub(super) fn write(worker: &Package, output: &Path) -> Result<()> {
    ensure!(
        !output.exists(),
        "output already exists: {}",
        output.display()
    );
    let grouped = if worker.hybrid.is_some() {
        let spans = worker.checked_spans()?;
        let dict = worker
            .meta
            .get("dictionary")?
            .context("missing dictionary")?;
        let header = v3::Header {
            spans,
            dictionary_bytes: u32::try_from(dict.len())?,
            dictionary_sha256: ring::digest::digest(&ring::digest::SHA256, &dict)
                .as_ref()
                .try_into()?,
        };
        Some((header, dict))
    } else {
        None
    };
    let n = u32::try_from(worker.progress.passages)?;
    let docs = worker.progress.documents;
    let clusters = if n == 0 {
        0
    } else {
        ((f64::from(n).sqrt() as usize) / 8).clamp(1, 256)
    };
    let (centers, pq) = train(worker, clusters)?;
    let mut rows = vec![Vec::<(u32, Code)>::new(); clusters];
    for id in 0..n {
        let vector = worker
            .vectors
            .get(u64::from(id).to_be_bytes())?
            .context("missing vector")?;
        let values = reduce(worker, &vector)?;
        let row = ArrayView1::from(&values);
        let cluster = nearest(&centers, row);
        let code = pq.quantize_vector::<u8, _>(row.to_owned() - centers.row(cluster));
        let code: Code = code
            .as_slice()
            .and_then(|s| s.try_into().ok())
            .context("invalid trained PQ code")?;
        rows[cluster].push((id, code));
    }

    let dir = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    {
        let mut out = BufWriter::new(file.as_file_mut());
        if let Some((header, _)) = &grouped {
            out.write_all(&header.encode())?;
        }
        let mut first = 0u32;
        write_bundle(
            &mut out,
            &centers,
            &pq,
            &rows,
            |cb, bb| Header::new(clusters as u32, docs, &worker.profile().model, cb, bb),
            Source {
                documents: docs,
                vector: |id| {
                    let vector = worker
                        .vectors
                        .get(u64::from(id).to_be_bytes())?
                        .context("missing vector")?;
                    Ok(quantize(&reduce(worker, &vector)?)?)
                },
                passage: |id| {
                    let reference = worker
                        .passages
                        .get(u64::from(id).to_be_bytes())?
                        .context("missing passage")?;
                    if grouped.is_some() {
                        let document = PassageRef::parse(
                            reference.first_chunk::<16>().context("empty group")?,
                        )?
                        .resource();
                        let count = u32::try_from(reference.len() / 16)?;
                        let group = v3::Group {
                            document,
                            first,
                            count,
                        };
                        first = first.checked_add(count).context("span offset overflow")?;
                        Ok(Reference::Group(group))
                    } else {
                        Ok(Reference::Single(*PassageRef::parse(&reference)?))
                    }
                },
                article: |id: u32| {
                    worker
                        .articles
                        .get(id.to_be_bytes())?
                        .context("missing article")
                },
            },
        )?;
        if let Some((header, dict)) = grouped {
            ensure!(first == header.spans, "span count changed during export");
            // Repeat cluster-major order rather than buffering the global span table.
            for &(id, _) in rows.iter().flatten() {
                let spans = worker
                    .passages
                    .get(u64::from(id).to_be_bytes())?
                    .context("missing group")?;
                for span in spans.as_chunks::<16>().0 {
                    out.write_all(&span[4..])?;
                }
            }
            out.write_all(&dict)?;
        }
        out.flush()?;
    }
    file.as_file().sync_all()?;
    file.persist_noclobber(output).map_err(|e| e.error)?;
    Ok(())
}
