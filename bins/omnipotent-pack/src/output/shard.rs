//! Offline benchmark preparation: contiguous document ranges, independent residual PQ.
use super::*;
use omnipotent_format::{
    DocumentId,
    bundle::{Bundle, Directory},
};
use std::fs;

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
        write_index(&mut out, &centers, &pq, &rows, |cb, bb| {
            d.header.regroup(64, (hi - lo) as u32, cb, bb)
        })?;
        let order = || rows.iter().flatten().map(|&(id, _)| id as usize);
        for i in order() {
            out.extend(b.vectors()[i].as_bytes());
        }
        for i in order() {
            out.extend(inverse_norm(&b.vectors()[i]).to_le_bytes());
        }
        for i in order() {
            let mut p = b.passages()[i];
            p.remap(DocumentId(p.resource().0 - lo as u32));
            out.extend(p.bytes());
        }
        let mut offset = 0u32;
        out.extend(offset.to_le_bytes());
        for id in lo..hi {
            offset = offset
                .checked_add(b.article_bytes(DocumentId(id as u32))?.len().try_into()?)
                .context("article arena overflow")?;
            out.extend(offset.to_le_bytes());
        }
        for id in lo..hi {
            out.extend(b.article_bytes(DocumentId(id as u32))?);
        }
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
