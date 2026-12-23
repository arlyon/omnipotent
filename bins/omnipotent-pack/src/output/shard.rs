//! Offline benchmark preparation: contiguous document ranges, independent residual PQ.
use super::*;
use omnipotent_format::{
    DocumentId,
    bundle::{Bundle, Directory},
};
use std::{fs, path::PathBuf};

fn residuals(bytes: &[u8], mut visit: impl FnMut([f32; DIMENSIONS]) -> Result<()>) -> Result<()> {
    let b = Bundle::parse(bytes)?;
    let d = Directory::parse(bytes)?;
    let centers = bytes[d.header.directory_len()..d.books_offset()]
        .as_chunks::<DIMENSIONS>()
        .0;
    let scale = (1u32 << d.header.center_bits()) as f32;
    for (bounds, center) in d.clusters.windows(2).zip(centers) {
        let center = Vector::ref_from_bytes(center)
            .unwrap()
            .map(|x| f32::from(x) / scale);
        for v in &b.vectors()[bounds[0].get() as usize..bounds[1].get() as usize] {
            let norm = (omnipotent_format::bundle::dot(v, v) as f32).sqrt();
            ensure!(norm > 0., "zero embedding");
            visit(core::array::from_fn(|i| f32::from(v[i]) / norm - center[i]))?;
        }
    }
    Ok(())
}

struct SharedBook {
    model: [u8; 8],
    bits: u8,
    words: Vec<i8>,
}
fn shared_book(inputs: &[PathBuf], donor: Option<&Path>) -> Result<SharedBook> {
    if let Some(path) = donor {
        let bytes = fs::read(path)?;
        let model = Directory::parse(&bytes)?.header.model_tag();
        let (books, bits) = Bundle::parse(&bytes)?.codebooks();
        return Ok(SharedBook {
            model,
            bits,
            words: books.iter().flatten().flatten().copied().collect(),
        });
    }
    // Reservoir sampling keeps training data bounded to 32 MiB regardless of shard order and size.
    use rand::Rng;
    const CAP: usize = 32768;
    let mut rng = StdRng::seed_from_u64(42);
    let mut sample = Vec::with_capacity(CAP * DIMENSIONS);
    let mut seen = 0u64;
    let mut model = None;
    for path in inputs {
        let bytes = fs::read(path)?;
        let tag = Directory::parse(&bytes)?.header.model_tag();
        ensure!(*model.get_or_insert(tag) == tag, "mixed embedding models");
        residuals(&bytes, |v| {
            seen += 1;
            if seen <= CAP as u64 {
                sample.extend(v);
            } else {
                let j = rng.gen_range(0..seen);
                if j < CAP as u64 {
                    let start = j as usize * DIMENSIONS;
                    sample[start..start + DIMENSIONS].copy_from_slice(&v);
                }
            }
            Ok(())
        })?;
    }
    ensure!(
        seen >= CODEWORDS as u64,
        "need at least 256 passages for shared training"
    );
    let data = Array2::from_shape_vec((sample.len() / DIMENSIONS, DIMENSIONS), sample)?;
    let pq = Pq::train_pq_using(SUBVECTORS, 8, 10, 1, data.view(), &mut rng)?;
    let trained = pq.subquantizers();
    ensure!(
        trained.iter().all(|v| v.is_finite()),
        "non-finite shared quantizer"
    );
    let bits = scale_bits(trained.iter().copied());
    let words = trained
        .iter()
        .map(|v| (v * (1u32 << bits) as f32).round() as i8)
        .collect();
    Ok(SharedBook {
        model: model.context("missing model")?,
        bits,
        words,
    })
}

/// Replace only residual words, scale and codes. Preserve the existing list
/// assignments and row order so benchmark queries and routing remain identical.
pub fn recode(inputs: &[PathBuf], donor: Option<&Path>, output: &Path) -> Result<()> {
    ensure!(!output.exists(), "output already exists");
    let SharedBook { model, bits, words } = shared_book(inputs, donor)?;
    let quantizer = Pq::new(
        None,
        Array3::from_shape_vec(
            (SUBVECTORS, CODEWORDS, SUB_DIM),
            words
                .iter()
                .map(|&v| f32::from(v) / (1u32 << bits) as f32)
                .collect(),
        )?,
    );
    fs::create_dir(output)?;
    for path in inputs {
        let bytes = fs::read(path)?;
        let b = Bundle::parse(&bytes)?;
        let d = Directory::parse(&bytes)?;
        ensure!(
            d.header.model_tag() == model,
            "incompatible codebook model: {}",
            path.display()
        );
        let h = d.header.regroup(
            d.header.clusters() as u32,
            b.article_count() as u32,
            d.header.center_bits(),
            bits,
        );
        let mut file = tempfile::NamedTempFile::new_in(output)?;
        {
            let mut out = BufWriter::new(file.as_file_mut());
            out.write_all(h.as_bytes())?;
            out.write_all(&bytes[size_of::<Header>()..d.books_offset()])?;
            out.write_all(words.as_slice().as_bytes())?;
            residuals(&bytes, |v| {
                let code =
                    quantizer.quantize_vector::<u8, _>(ndarray::Array1::from_vec(v.to_vec()));
                out.write_all(code.as_slice().context("PQ layout")?)?;
                Ok(())
            })?;
            out.write_all(&bytes[usize::try_from(d.vectors_offset())?..])?;
            out.flush()?;
        }
        file.as_file().sync_all()?;
        file.persist_noclobber(output.join(path.file_name().context("input filename")?))
            .map_err(|e| e.error)?;
    }
    Ok(())
}

fn split(data: &Array2<f32>, rng: &mut StdRng) -> Array2<f32> {
    data.k_means(
        Axis(0),
        8,
        RandomInstanceCentroids::new(rng),
        NIterationsCondition(7),
    )
    .0
}

/// Each eight consecutive leaf centroids form a page for the portable router.
pub fn shard(input: &Path, output: &Path, count: usize) -> Result<()> {
    let bytes = fs::read(input)?;
    let b = Bundle::parse(&bytes)?;
    let d = Directory::parse(&bytes)?;
    ensure!(
        count > 0 && count <= b.article_count(),
        "invalid shard count"
    );
    ensure!(
        b.passages()
            .iter()
            .all(|p| (p.resource().0 as usize) < b.article_count()),
        "passage points outside article arena"
    );
    ensure!(
        b.vectors().iter().all(|v| v.iter().any(|&x| x != 0)),
        "zero embedding"
    );
    fs::create_dir(output)?;
    for part in 0..count {
        let lo = part * b.article_count() / count;
        let hi = (part + 1) * b.article_count() / count;
        let ids: Vec<_> = b
            .passages()
            .iter()
            .enumerate()
            .filter(|(_, p)| (lo..hi).contains(&(p.resource().0 as usize)))
            .map(|(i, _)| i)
            .collect();
        ensure!(ids.len() >= 256, "shard {part} has fewer than 256 passages");
        let vector = |i: usize| {
            let v = b.vectors()[i];
            let scale = (omnipotent_format::bundle::dot(&v, &v) as f32)
                .sqrt()
                .recip();
            v.map(|x| f32::from(x) * scale)
        };
        let samples = ids.len().min(SAMPLE as usize);
        let data = Array2::from_shape_vec(
            (samples, DIMENSIONS),
            (0..samples)
                .flat_map(|i| vector(ids[i * ids.len() / samples]))
                .collect(),
        )?;
        let mut rng = StdRng::seed_from_u64(42 + part as u64);
        let roots = split(&data, &mut rng);
        let mut groups: [Vec<usize>; 8] = Default::default();
        for (i, row) in data.outer_iter().enumerate() {
            groups[nearest(&roots, row)].push(i);
        }
        let mut leaves = Array2::zeros((64, DIMENSIONS));
        for (i, group) in groups.iter().enumerate() {
            if group.len() >= 8 {
                let page = split(&data.select(Axis(0), group), &mut rng);
                for (j, row) in page.outer_iter().enumerate() {
                    leaves.row_mut(i * 8 + j).assign(&row);
                }
            } else {
                for (j, &k) in group.iter().enumerate() {
                    leaves.row_mut(i * 8 + j).assign(&data.row(k));
                }
            }
        }
        let (centers, pq) = fit_pq(data, leaves, rng)?;
        let mut rows = vec![Vec::new(); 64];
        for i in ids {
            let v = vector(i);
            let row = ArrayView1::from(&v);
            let k = nearest(&centers, row);
            let code = pq.quantize_vector::<u8, _>(row.to_owned() - centers.row(k));
            rows[k].push((
                i as u32,
                Code::try_from(code.as_slice().context("PQ layout")?)?,
            ));
        }
        let mut out = Vec::new();
        let documents = u32::try_from(hi - lo)?;
        write_bundle(
            &mut out,
            &centers,
            &pq,
            &rows,
            |cb, bb| d.header.regroup(64, documents, cb, bb),
            Source {
                documents,
                vector: |id| Ok(b.vectors()[id as usize]),
                passage: |id| {
                    let mut p = b.passages()[id as usize];
                    p.remap(DocumentId(p.resource().0 - lo as u32));
                    Ok(Reference::Single(p))
                },
                article: |id| Ok(b.article_bytes(DocumentId(lo as u32 + id))?),
            },
        )?;
        let order = || rows.iter().flatten().map(|&(id, _)| id as usize);
        let check = Bundle::parse(&out)?;
        for p in check.passages() {
            check
                .article(p.resource())?
                .excerpt(p.node(), p.start(), p.end())?;
        }
        for (j, i) in order().enumerate() {
            ensure!(check.vectors()[j] == b.vectors()[i]);
        }
        eprintln!(
            "shard {part}: {} articles {} rows {} bytes",
            hi - lo,
            check.codes().len(),
            out.len()
        );
        fs::File::create_new(output.join(format!("{part:03}.bin")))?.write_all(&out)?;
    }
    Ok(())
}
