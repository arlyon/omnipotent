//! Ordered, bounded OMNIBIN v3 export from immutable worker inputs.
use super::{Package, SAMPLE, fixed, normalize, reduce, scale_bits, train_samples};
use crate::Stage;
use anyhow::{Context, Result, ensure};
use ndarray::{Array2, ArrayView1, ArrayViewMut1, linalg::general_mat_vec_mul};
use omnipotent_format::{bundle, v3};
use reductive::pq::Pq;
use std::{
    collections::HashSet,
    fs::File,
    io::{self, BufWriter, Read, Seek, SeekFrom, Write},
    ops::Range,
    path::{Path, PathBuf},
    thread,
    time::{Duration, Instant},
};
use zerocopy::IntoBytes;

const DROPPED: u32 = u32::MAX;
const CHUNK_ROWS: usize = 32_768;
const CHUNK_BYTES: usize = 48 * 1024 * 1024;
const COLUMNS: usize = 5; // PQ code, vector, norm, group, spans

struct Input {
    ids: Vec<u32>,
    rows: u64,
}

struct Pending {
    doc: u32,
    vector: Vec<u8>,
    spans: Vec<u8>,
}

struct Encoded {
    cluster: usize,
    code: bundle::Code,
    vector: bundle::Vector,
}

struct Codebook {
    centers: Array2<f32>,
    norms: Vec<f32>,
    pq: Pq<f32>,
    codeword_norms: Vec<[f32; bundle::CODEWORDS]>,
}

impl Codebook {
    fn encode(&self, row: &Pending) -> Result<Encoded> {
        use bundle::DIMENSIONS;
        let raw = row
            .vector
            .first_chunk::<{ DIMENSIONS * 4 }>()
            .context("short vector")?;
        let parts = raw.as_chunks::<4>().0;
        let values = normalize(std::array::from_fn(|i| f32::from_le_bytes(parts[i])))?;
        let view = ArrayView1::from(&values);
        let cluster = self
            .centers
            .outer_iter()
            .zip(&self.norms)
            .enumerate()
            .map(|(i, (center, &norm))| {
                (
                    i,
                    if norm > 0. {
                        view.dot(&center) / norm
                    } else {
                        0.
                    },
                )
            })
            .max_by(|a, b| a.1.total_cmp(&b.1))
            .context("missing centers")?
            .0;
        let center = self.centers.row(cluster);
        let residual: [f32; DIMENSIONS] = std::array::from_fn(|i| values[i] - center[i]);
        let mut code = [0; bundle::SUBVECTORS];
        let mut products = [0.; bundle::CODEWORDS];
        for (((index, sub), words), norms) in code
            .iter_mut()
            .zip(residual.chunks_exact(bundle::SUB_DIM))
            .zip(self.pq.subquantizers().outer_iter())
            .zip(&self.codeword_norms)
        {
            let vector = ArrayView1::from(sub);
            let norm = vector.dot(&vector);
            general_mat_vec_mul(
                1.,
                &words,
                &vector,
                0.,
                &mut ArrayViewMut1::from(&mut products[..]),
            );
            let mut best = f32::INFINITY;
            for (i, (&product, &word_norm)) in products.iter().zip(norms).enumerate() {
                let distance = norm + word_norm - (product + product);
                if distance < best {
                    *index = i as u8;
                    best = distance;
                }
            }
        }
        Ok(Encoded {
            cluster,
            code,
            vector: bundle::quantize(&values)?,
        })
    }
}

#[cfg(test)]
#[test]
fn cached_pq_matches_the_reference_on_one_codebook() -> Result<()> {
    use bundle::{CODEWORDS, DIMENSIONS, SUB_DIM, SUBVECTORS};
    use reductive::pq::QuantizeVector;
    let pq = Pq::new(
        None,
        ndarray::Array3::from_shape_fn((SUBVECTORS, CODEWORDS, SUB_DIM), |(i, j, k)| {
            ((i * 31 + j * 59 + k * 19 + j * k) % 1021) as f32 * 0.0001
        }),
    );
    let codeword_norms = pq
        .subquantizers()
        .outer_iter()
        .map(|words| {
            std::array::from_fn(|i| {
                let word = words.row(i);
                word.dot(&word)
            })
        })
        .collect();
    let book = Codebook {
        centers: Array2::zeros((1, DIMENSIONS)),
        norms: vec![0.],
        pq,
        codeword_norms,
    };
    for row in 0..64 {
        let values = std::array::from_fn(|i| ((row * 47 + i * 71 + row * i) % 1021) as f32);
        let vector = values.iter().flat_map(|v| v.to_le_bytes()).collect();
        let expected = book
            .pq
            .quantize_vector::<u8, _>(ArrayView1::from(&normalize(values)?));
        let actual = book.encode(&Pending {
            doc: 0,
            vector,
            spans: vec![],
        })?;
        assert_eq!(actual.code.as_slice(), expected.as_slice().unwrap());
    }
    Ok(())
}

struct Column {
    file: BufWriter<File>,
    end: u64,
    ranges: Vec<Vec<Range<u64>>>,
}

impl Column {
    fn new(dir: &Path, clusters: usize) -> Result<Self> {
        Ok(Self {
            file: BufWriter::with_capacity(1024 * 1024, tempfile::tempfile_in(dir)?),
            end: 0,
            ranges: vec![Vec::new(); clusters],
        })
    }

    fn append(&mut self, cluster: usize, bytes: &[u8]) -> Result<()> {
        if !bytes.is_empty() {
            self.file.write_all(bytes)?;
            let end = self
                .end
                .checked_add(bytes.len() as u64)
                .context("column size overflow")?;
            self.ranges[cluster].push(self.end..end);
            self.end = end;
        }
        Ok(())
    }

    fn write_ordered(&mut self, out: &mut impl Write, span_counts: Option<&[u32]>) -> Result<()> {
        self.file.flush()?;
        let file = self.file.get_mut();
        let mut span_base = 0u32;
        let mut groups = [0; v3::ENTRY_BYTES * 1024];
        for (cluster, ranges) in self.ranges.iter().enumerate() {
            for range in ranges {
                file.seek(SeekFrom::Start(range.start))?;
                let mut left = range.end - range.start;
                if span_counts.is_some() {
                    while left > 0 {
                        let n = left.min(groups.len() as u64) as usize;
                        file.read_exact(&mut groups[..n])?;
                        for group in groups[..n].as_chunks_mut::<{ v3::ENTRY_BYTES }>().0 {
                            let local = u32::from_le_bytes(group[4..8].try_into()?);
                            group[4..8].copy_from_slice(
                                &span_base
                                    .checked_add(local)
                                    .context("span offset overflow")?
                                    .to_le_bytes(),
                            );
                        }
                        out.write_all(&groups[..n])?;
                        left -= n as u64;
                    }
                } else {
                    ensure!(
                        io::copy(&mut Read::by_ref(file).take(left), out)? == left,
                        "short scratch column"
                    );
                }
            }
            if let Some(counts) = span_counts {
                span_base = span_base
                    .checked_add(counts[cluster])
                    .context("span offset overflow")?;
            }
        }
        Ok(())
    }
}

struct Scratch {
    columns: Vec<Column>,
    spans: Vec<u32>,
    rows: Vec<u32>,
    pq_time: Duration,
    spill_time: Duration,
}

impl Scratch {
    fn flush(&mut self, batch: &mut Vec<Pending>, book: &Codebook, threads: usize) -> Result<()> {
        if batch.is_empty() {
            return Ok(());
        }
        let start = Instant::now();
        let block = batch.len().div_ceil(threads);
        let encoded = thread::scope(|scope| {
            let handles: Vec<_> = batch
                .chunks(block)
                .map(|rows| {
                    scope.spawn(move || {
                        rows.iter()
                            .map(|row| book.encode(row))
                            .collect::<Result<Vec<_>>>()
                    })
                })
                .collect();
            let mut encoded = Vec::with_capacity(batch.len());
            for handle in handles {
                encoded.extend(
                    handle
                        .join()
                        .map_err(|_| anyhow::anyhow!("PQ worker panicked"))??,
                );
            }
            Ok::<_, anyhow::Error>(encoded)
        })?;
        self.pq_time += start.elapsed();
        let start = Instant::now();
        let mut blocks: Vec<[Vec<u8>; COLUMNS]> = (0..self.rows.len())
            .map(|_| std::array::from_fn(|_| Vec::new()))
            .collect();
        for (row, encoded) in batch.drain(..).zip(encoded) {
            let i = encoded.cluster;
            let [codes, vectors, norms, groups, spans] = &mut blocks[i];
            let count = u32::try_from(row.spans.len() / 16)?;
            codes.extend(encoded.code);
            vectors.extend_from_slice(encoded.vector.as_bytes());
            norms.extend(bundle::inverse_norm(&encoded.vector).to_le_bytes());
            groups.extend(
                v3::Group {
                    document: omnipotent_format::DocumentId(row.doc),
                    first: self.spans[i],
                    count,
                }
                .encode(),
            );
            for span in row.spans.as_chunks::<16>().0 {
                spans.extend_from_slice(&span[4..]);
            }
            self.rows[i] = self.rows[i].checked_add(1).context("row count overflow")?;
            self.spans[i] = self.spans[i]
                .checked_add(count)
                .context("span count overflow")?;
        }
        for (i, block) in blocks.iter().enumerate() {
            for (column, bytes) in self.columns.iter_mut().zip(block) {
                column.append(i, bytes)?;
            }
        }
        self.spill_time += start.elapsed();
        Ok(())
    }
}

/// Produce one grouped bundle without creating an intermediate merged database.
/// Source order selects the retained copy of duplicate article identities.
/// Thread count only affects scheduling, never the emitted order.
pub fn finalize_grouped_workers(inputs: &[PathBuf], output: &Path, threads: usize) -> Result<()> {
    ensure!(
        !inputs.is_empty() && threads > 0 && threads <= 64,
        "missing inputs or invalid thread count"
    );
    ensure!(
        !output.exists(),
        "output already exists: {}",
        output.display()
    );
    let dir = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let start = Instant::now();
    let anchor = Package::open(&inputs[0])?;
    let profile = anchor.profile().clone();
    let dictionary = anchor
        .meta
        .get("dictionary")?
        .context("missing grouped dictionary")?;
    drop(anchor);
    let mut identities = HashSet::new();
    let mut plan = Vec::new();
    let mut docs = 0u32;
    let mut duplicates = 0u64;
    let mut input_rows = 0u64;
    for path in inputs {
        let worker = Package::open(path)?;
        ensure!(
            worker.stage() == Stage::Complete && worker.hybrid.is_some(),
            "expected a complete grouped worker: {}",
            path.display()
        );
        ensure!(
            worker.profile() == &profile
                && worker.meta.get("dictionary")?.as_ref() == Some(&dictionary),
            "incompatible grouped worker: {}",
            path.display()
        );
        let mut keep = vec![None; worker.progress.documents as usize];
        for entry in worker.identities.iter() {
            let (key, value) = entry.into_inner()?;
            let id = u32::from_be_bytes(value.as_ref().try_into()?) as usize;
            let slot = keep.get_mut(id).context("invalid identity document")?;
            ensure!(
                slot.is_none(),
                "multiple identities for one source document"
            );
            *slot = Some(identities.insert(key.to_vec()));
        }
        let ids = keep
            .into_iter()
            .map(|keep| {
                if keep.context("missing source identity")? {
                    let id = docs;
                    docs = docs.checked_add(1).context("document count overflow")?;
                    Ok(id)
                } else {
                    duplicates += 1;
                    Ok(DROPPED)
                }
            })
            .collect::<Result<_>>()?;
        input_rows = input_rows
            .checked_add(worker.progress.passages)
            .context("row count overflow")?;
        plan.push(Input {
            ids,
            rows: worker.progress.passages,
        });
    }
    drop(identities);
    ensure!(
        input_rows > 0 && input_rows <= u64::from(u32::MAX),
        "invalid input row count"
    );
    eprintln!(
        "direct plan: workers={} articles={docs} duplicates={duplicates} input_rows={input_rows} ms={}",
        inputs.len(),
        start.elapsed().as_millis()
    );

    // Fixed, even sample across source row IDs; the coder never needs all vectors in RAM.
    let start = Instant::now();
    let n = input_rows.min(SAMPLE);
    let mut sample = Vec::with_capacity(n as usize * bundle::DIMENSIONS);
    let mut row_base = 0;
    let mut selected = 0;
    for (path, input) in inputs.iter().zip(&plan) {
        let worker = Package::open(path)?;
        while selected < n {
            let row = selected * input_rows / n;
            if row >= row_base + input.rows {
                break;
            }
            let vector = worker
                .vectors
                .get((row - row_base).to_be_bytes())?
                .context("missing training vector")?;
            sample.extend(reduce(&worker, &vector)?);
            selected += 1;
        }
        row_base += input.rows;
    }
    let clusters = ((input_rows as f64).sqrt() as usize / 8).clamp(1, 256);
    let (centers, pq) = train_samples(sample, clusters)?;
    let norms = centers
        .outer_iter()
        .map(|center| center.dot(&center).sqrt())
        .collect();
    // Codewords are fixed across rows, so their squared norms can be reused.
    let codeword_norms = pq
        .subquantizers()
        .outer_iter()
        .map(|words| {
            std::array::from_fn(|i| {
                let word = words.row(i);
                word.dot(&word)
            })
        })
        .collect();
    let book = Codebook {
        centers,
        norms,
        pq,
        codeword_norms,
    };
    eprintln!(
        "direct train: samples={n} clusters={clusters} ms={}",
        start.elapsed().as_millis()
    );

    let start = Instant::now();
    let mut scratch = Scratch {
        columns: (0..COLUMNS)
            .map(|_| Column::new(dir, clusters))
            .collect::<Result<_>>()?,
        rows: vec![0; clusters],
        spans: vec![0; clusters],
        pq_time: Duration::ZERO,
        spill_time: Duration::ZERO,
    };
    let mut arena = BufWriter::with_capacity(1024 * 1024, tempfile::tempfile_in(dir)?);
    let mut offsets = Vec::with_capacity(docs as usize + 1);
    offsets.push(0u64);
    let mut batch = Vec::with_capacity(CHUNK_ROWS);
    let mut batch_bytes = 0;
    for (path, input) in inputs.iter().zip(&plan) {
        let worker = Package::open(path)?;
        worker.visit_grouped(
            |doc, frame| {
                if input.ids[doc as usize] != DROPPED {
                    let end = offsets
                        .last()
                        .unwrap()
                        .checked_add(frame.len() as u64)
                        .context("article offset overflow")?;
                    arena.write_all(frame)?;
                    offsets.push(end);
                }
                Ok(())
            },
            |doc, spans, vector| {
                let doc = input.ids[doc as usize];
                if doc != DROPPED {
                    let bytes = spans.len() + vector.len();
                    if batch.len() >= CHUNK_ROWS || batch_bytes + bytes > CHUNK_BYTES {
                        scratch.flush(&mut batch, &book, threads)?;
                        batch_bytes = 0;
                    }
                    ensure!(bytes <= CHUNK_BYTES, "group exceeds the encoding buffer");
                    batch.push(Pending {
                        doc,
                        vector: vector.to_vec(),
                        spans: spans.to_vec(),
                    });
                    batch_bytes += bytes;
                }
                Ok(())
            },
        )?;
    }
    scratch.flush(&mut batch, &book, threads)?;
    arena.flush()?;
    ensure!(
        offsets.len() == docs as usize + 1,
        "article count disagrees with plan"
    );
    let scan = start
        .elapsed()
        .saturating_sub(scratch.pq_time + scratch.spill_time);
    eprintln!(
        "direct stream: scan_ms={} pq_ms={} spill_ms={}",
        scan.as_millis(),
        scratch.pq_time.as_millis(),
        scratch.spill_time.as_millis()
    );

    let start = Instant::now();
    let center_bits = scale_bits(book.centers.iter().copied());
    let book_bits = scale_bits(book.pq.subquantizers().iter().copied());
    let bundle_header = bundle::Header::new(
        clusters as u32,
        docs,
        &profile.model,
        center_bits,
        book_bits,
    );
    let rows = scratch
        .rows
        .iter()
        .try_fold(0u32, |n, r| n.checked_add(*r))
        .context("row count overflow")?;
    let spans = scratch
        .spans
        .iter()
        .try_fold(0u32, |n, r| n.checked_add(*r))
        .context("span count overflow")?;
    ensure!(rows > 0, "empty grouped search index");
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    {
        let mut out = BufWriter::with_capacity(1024 * 1024, file.as_file_mut());
        out.write_all(
            &v3::Header {
                spans,
                dictionary_bytes: dictionary.len().try_into()?,
                dictionary_sha256: omnipotent_sync::sha256(&dictionary),
            }
            .encode(),
        )?;
        out.write_all(bundle_header.as_bytes())?;
        let mut end = 0u32;
        out.write_all(&end.to_le_bytes())?;
        for &count in &scratch.rows {
            end += count;
            out.write_all(&end.to_le_bytes())?;
        }
        let centers: Vec<bundle::Vector> = book
            .centers
            .outer_iter()
            .map(|row| std::array::from_fn(|i| fixed(row[i], center_bits)))
            .collect();
        for center in &centers {
            out.write_all(&bundle::inverse_norm(center).to_le_bytes())?;
        }
        out.write_all(&[0; 16][..bundle_header.padding()])?;
        out.write_all(centers.as_bytes())?;
        for &f in book.pq.subquantizers() {
            out.write_all(&fixed(f, book_bits).to_le_bytes())?;
        }
        for i in 0..4 {
            scratch.columns[i].write_ordered(&mut out, (i == 3).then_some(&scratch.spans[..]))?;
        }
        for end in offsets {
            out.write_all(&end.to_le_bytes())?;
        }
        arena.get_mut().rewind()?;
        io::copy(arena.get_mut(), &mut out)?;
        scratch.columns[4].write_ordered(&mut out, None)?;
        out.write_all(&dictionary)?;
        out.flush()?;
    }
    file.as_file().sync_all()?;
    file.persist_noclobber(output)
        .map_err(|error| error.error)?;
    eprintln!(
        "direct write: articles={docs} rows={rows} spans={spans} ms={}",
        start.elapsed().as_millis()
    );
    Ok(())
}
