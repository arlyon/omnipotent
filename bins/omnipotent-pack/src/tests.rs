use super::*;
use omnipotent_format::{
    Provenance, ResourceId, ResourceKey, SourceId, Text, bundle::Bundle, package::SearchEntry,
};

#[cfg(target_os = "linux")]
#[test]
fn sparse_article_arena_crosses_four_gib() -> Result<()> {
    use omnipotent_format::bundle::{Directory, Header};
    use std::io::{Read, Seek, SeekFrom, Write};
    let h = Header::new(0, 3, "offsets", 0, 0);
    let mut prefix = h.as_bytes().to_vec();
    prefix.resize(h.directory_len(), 0);
    let d = Directory::parse(&prefix)?;
    let mut file = tempfile::tempfile()?;
    file.write_all(&prefix)?;
    file.seek(SeekFrom::Start(d.article_pair_offset(DocumentId(0))?))?;
    let edge = 1u64 << 32;
    for x in [0, edge - 2, edge + 2, edge + 6] {
        file.write_all(&x.to_le_bytes())?;
    }
    let arena = file.stream_position()?;
    file.seek(SeekFrom::Start(arena + edge - 2))?;
    file.write_all(b"abcdefgh")?;
    let len = file.metadata()?.len();
    for (id, want) in [(DocumentId(1), b"abcd"), (DocumentId(2), b"efgh")] {
        file.seek(SeekFrom::Start(d.article_pair_offset(id)?))?;
        let mut pair = [0; 16];
        file.read_exact(&mut pair)?;
        let range = d.article_range(id, pair, len)?;
        assert_eq!(range.end - range.start, 4);
        file.seek(SeekFrom::Start(range.start))?;
        let mut actual = [0; 4];
        file.read_exact(&mut actual)?;
        assert_eq!(&actual, want);
        assert!(d.article_range(id, pair, range.end - 1).is_err());
        pair[8..].copy_from_slice(&u64::MAX.to_le_bytes());
        assert!(d.article_range(id, pair, len).is_err());
    }
    assert!(d.article_pair_offset(DocumentId(3)).is_err());
    Ok(())
}

fn profile() -> EmbeddingProfile {
    EmbeddingProfile {
        model: "fixture".into(),
        files: Default::default(),
        dimensions: DIMENSIONS,
        document_template: String::new(),
        query_template: String::new(),
    }
}

fn worker(path: &Path, key: &str, axis: usize) -> Result<()> {
    worker_width(path, key, axis, DIMENSIONS)
}

fn sample_article(key: &str) -> Result<Article> {
    Ok(Article {
        id: ResourceId {
            source: SourceId::new("fixture")?,
            key: ResourceKey::new(key)?,
        },
        title: key.into(),
        description: None,
        abstract_text: Some(Text::plain("Sample text")),
        provenance: Provenance {
            origin_uri: None,
            language: None,
            revision: None,
            licenses: vec![],
            extra: Default::default(),
        },
        parts: vec![],
        tables: vec![],
        references: vec![],
        assets: vec![],
        links: vec![],
        extra: Default::default(),
    })
}

fn worker_width(path: &Path, key: &str, axis: usize, dimensions: usize) -> Result<()> {
    let mut package = Package::create(
        path,
        &EmbeddingProfile {
            dimensions,
            ..profile()
        },
    )?;
    let article = sample_article(key)?;
    let entry = SearchEntry {
        resource: DocumentId(0),
        location: SearchLocation::Article {
            node: None,
            start: 0,
            end: 11,
        },
        heading: String::new(),
        text: "Sample text".into(),
    };
    package.add_article(
        &article,
        &[
            PreparedPassage {
                entry: entry.clone(),
                tokens: vec![1, 2],
            },
            PreparedPassage {
                entry,
                tokens: vec![1, 3],
            },
        ],
    )?;
    package.finish_preparation()?;
    assert!(package.finish_embedding().is_err());
    let mut vector = [0.; DIMENSIONS];
    vector[axis] = 2.;
    vector[DIMENSIONS - 1] = 3.; // This component must not survive finalisation.
    package.store_embeddings([(0, vector)])?;
    drop(package);
    let mut package = Package::open(path)?;
    assert_eq!(package.stage(), Stage::Embedding);
    assert!(!package.tokens.contains_key(0u64.to_be_bytes())?);
    assert!(package.vectors.contains_key(0u64.to_be_bytes())?);
    assert!(package.tokens.contains_key(1u64.to_be_bytes())?);
    assert_eq!(package.profile().dimensions, dimensions);
    package.store_embeddings([(1, vector)])?;
    for id in 0u64..2 {
        let stored = package.vectors.get(id.to_be_bytes())?.unwrap();
        assert_eq!(&stored[..], vector.map(F32::new)[..dimensions].as_bytes());
    }
    package.finish_embedding()
}

#[test]
fn compressed_groups_resume_and_reject_corruption() -> Result<()> {
    use omnipotent_embed::chunkers::{GroupedArticle, PassageGroup};
    let samples: Vec<_> = (0..256)
        .map(|i| {
            format!(
                "Test article {i} with a label and some related content {}",
                i * 7
            )
        })
        .collect();
    let dict = zstd::dict::from_samples(&samples, 1024)?;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("hybrid");
    let profile = EmbeddingProfile {
        dimensions: 256,
        ..profile()
    };
    assert!(Package::create_hybrid(&path, &profile, b"not a dictionary").is_err());
    let mut w = Package::create_hybrid(&path, &profile, &dict)?;
    let article = sample_article("hybrid")?;
    let mut grouped = GroupedArticle {
        spans: vec![
            PassageRef::new(DocumentId(0), None, 0, 2)?,
            PassageRef::new(DocumentId(0), None, 2, 6)?,
            PassageRef::new(DocumentId(0), None, 7, 11)?,
        ],
        groups: vec![
            PassageGroup {
                spans: 0..2,
                tokens: vec![2, 3],
            },
            PassageGroup {
                spans: 1..3,
                tokens: vec![4],
            },
        ],
    };
    assert!(w.add_grouped(&article, &grouped).is_err());
    grouped.groups[1].spans = 2..3;
    w.add_grouped(&article, &grouped)?;
    w.finish_preparation()?;
    w.verify_hybrid()?;
    let mut frame = w.articles.get(0u32.to_be_bytes())?.unwrap().to_vec();
    let codec = w.hybrid.as_mut().unwrap();
    assert_eq!(
        codec.decode(&frame)?,
        omnipotent_format::record::encode(&article)?
    );
    frame.push(0);
    assert!(codec.decode(&frame).is_err());
    frame.pop();
    *frame.last_mut().unwrap() ^= 1;
    assert!(codec.decode(&frame).is_err());
    w.store_embeddings([(1, [2.; DIMENSIONS])])?;
    drop(w);
    let mut w = Package::open(&path)?;
    w.verify_hybrid()?;
    assert!(w.store_embeddings([(1, [3.; DIMENSIONS])]).is_err());
    assert!(w.finish_embedding().is_err());
    w.store_embeddings([(0, [1.; DIMENSIONS])])?;
    w.finish_embedding()?;
    w.verify_hybrid()?;
    assert_eq!(w.vectors.get(1u64.to_be_bytes())?.unwrap().len(), 1024);
    let output = dir.path().join("bundle");
    w.finalize(&output)?;
    let bytes = fs::read(&output)?;
    assert!(Bundle::parse(&bytes).is_err());
    let mut reader = grouped::Reader::open(std::io::Cursor::new(&bytes))?;
    assert_eq!(reader.layout.rows(), 2);
    assert_eq!(reader.layout.header().spans, 3);
    assert_eq!(
        reader.frame(DocumentId(0))?,
        w.articles.get(0u32.to_be_bytes())?.unwrap().as_ref()
    );
    assert_eq!(
        reader.article(DocumentId(0))?,
        omnipotent_format::record::encode(&article)?
    );
    let mut found = vec![];
    for row in 0..2 {
        reader.spans(row, |p| {
            found.push((p.start(), p.end()));
            Ok(())
        })?;
    }
    assert_eq!(found, [(0, 2), (2, 6), (7, 11)]);
    assert!(reader.group(2).is_err());
    let mut broken = bytes.clone();
    *broken.last_mut().unwrap() ^= 1;
    let mut bad = grouped::Reader::open(std::io::Cursor::new(&broken))?;
    assert_eq!(bad.group(0)?.count, 2);
    bad.spans(0, |_| Ok(()))?;
    assert!(bad.article(DocumentId(0)).is_err());
    let mut broken = bytes.clone();
    let group_offset = reader.layout.group_offset(0)? as usize;
    broken[group_offset + 4..group_offset + 8].fill(255);
    assert!(
        grouped::Reader::open(std::io::Cursor::new(broken))?
            .group(0)
            .is_err()
    );
    let mut broken = bytes.clone();
    let pair = reader.layout.pair_offset(DocumentId(0))? as usize;
    broken[pair + 8..pair + 16].fill(255);
    // Mount now validates the final frame boundary, before any article is read.
    assert!(grouped::Reader::open(std::io::Cursor::new(broken)).is_err());
    assert!(grouped::Reader::open(std::io::Cursor::new(&bytes[..512])).is_err());
    let other = dir.path().join("other");
    let mut second = Package::create_hybrid(&other, &profile, &dict)?;
    second.add_grouped(&sample_article("other")?, &grouped)?;
    second.finish_preparation()?;
    second.store_embeddings([(0, [1.; DIMENSIONS]), (1, [2.; DIMENSIONS])])?;
    second.finish_embedding()?;
    let other_frame = second.articles.get(0u32.to_be_bytes())?.unwrap();
    drop(second);
    let legacy = dir.path().join("old");
    worker_width(&legacy, "old", 1, 256)?;
    assert!(merge(&[legacy, other.clone()], &dir.path().join("mixed")).is_err());
    w.articles.insert(0u32.to_be_bytes(), frame)?;
    assert!(w.verify_hybrid().is_err());
    w.articles
        .insert(0u32.to_be_bytes(), reader.frame(DocumentId(0))?)?;
    drop(w);
    let direct1 = dir.path().join("direct1.bin");
    let direct4 = dir.path().join("direct4.bin");
    let overlapping = [path.clone(), other.clone(), path.clone()];
    finalize_grouped_workers(&overlapping, &direct1, 1)?;
    finalize_grouped_workers(&overlapping, &direct4, 4)?;
    assert_eq!(fs::read(&direct1)?, fs::read(&direct4)?);
    let mut direct = grouped::Reader::open(fs::File::open(&direct4)?)?;
    assert_eq!(direct.layout.articles(), 2);
    assert_eq!(direct.layout.rows(), 4);
    assert_eq!(direct.layout.header().spans, 6);
    assert_eq!(direct.frame(DocumentId(1))?, other_frame.as_ref());
    let mut direct_ids = vec![];
    for row in 0..4 {
        direct.spans(row, |p| {
            direct_ids.push(p.resource().0);
            Ok(())
        })?;
    }
    assert_eq!(direct_ids, [0, 0, 0, 1, 1, 1]);
    let merged = merge(&[path.clone(), other], &dir.path().join("merged"))?;
    merged.verify_hybrid()?;
    let merged_file = dir.path().join("merged.bin");
    merged.finalize(&merged_file)?;
    let mut result = grouped::Reader::open(fs::File::open(merged_file)?)?;
    assert_eq!(result.frame(DocumentId(1))?, other_frame.as_ref());
    let mut ids = vec![];
    for row in 0..4 {
        result.spans(row, |p| {
            ids.push(p.resource().0);
            Ok(())
        })?;
    }
    assert_eq!(ids, [0, 0, 0, 1, 1, 1]);
    let w = Package::open(&path)?;
    w.meta.insert("dictionary", b"corrupt")?;
    drop(w);
    assert!(Package::open(&path).is_err());
    Ok(())
}

#[test]
fn merge_remaps_and_exports_searchable_bundle_without_model() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let a = dir.path().join("a.worker");
    let b = dir.path().join("b.worker");
    worker(&a, "a", 0)?;
    worker(&b, "b", 1)?;
    let merged = merge(&[a, b], &dir.path().join("merged.worker"))?;
    assert_eq!(merged.stage(), Stage::Complete);
    let path = dir.path().join("library.bin");
    merged.finalize(&path)?;
    assert!(merged.finalize(&path).is_err());
    let bytes = fs::read(&path)?;
    let bundle = Bundle::parse(&bytes)?;
    assert_eq!(bundle.article_count(), 2);
    assert_eq!(bundle.vectors().len(), 4);
    assert_eq!(bundle.codes().len(), 4);
    let mut query = [0i8; 256];
    query[1] = 127;
    let hits = bundle.search(&query, 1, 4, 1)?;
    assert_eq!(bundle.vectors()[hits[0].row as usize], query);
    assert_eq!(hits[0].score, 127 * 127 * ((1i64 << 30) / 127));
    let loc = &bundle.passages()[hits[0].row as usize];
    assert_eq!(loc.resource(), DocumentId(1));
    let record = bundle.article(loc.resource())?;
    assert_eq!(record.title()?, "b");
    assert_eq!(
        record.excerpt(loc.node(), loc.start(), loc.end())?,
        "Sample text"
    );
    Ok(())
}

#[test]
fn merge_batches_articles_and_rejects_uncommitted_duplicate_identities() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let input = dir.path().join("source");
    let mut worker = Package::create(&input, &profile())?;
    for i in 0..257 {
        worker.add_article(&sample_article(&format!("article-{i}"))?, &[])?;
    }
    worker.finish_preparation()?;
    worker.finish_embedding()?;
    drop(worker);

    let merged = merge(&[input.clone()], &dir.path().join("merged"))?;
    assert_eq!(merged.progress.documents, 257);
    for i in [0u32, 255, 256] {
        let record = merged.articles.get(i.to_be_bytes())?.unwrap();
        assert_eq!(Record::parse(&record)?.title()?, format!("article-{i}"));
    }

    let worker = Package::open(&input)?;
    let first = worker.articles.get(0u32.to_be_bytes())?.unwrap();
    worker.articles.insert(1u32.to_be_bytes(), first)?;
    drop(worker);
    let broken = dir.path().join("broken");
    let error = merge(&[input], &broken).err().unwrap();
    assert!(error.to_string().contains("duplicate resource identity"));
    let partial = Package::open(&broken)?;
    assert_eq!(partial.progress.documents, 0);
    assert!(partial.articles.iter().next().is_none());
    Ok(())
}

#[test]
fn late_writer_error_does_not_publish_partial_bundle() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let source = dir.path().join("worker");
    worker(&source, "broken", 0)?;
    let package = Package::open(&source)?;
    package.articles.insert(0u32.to_be_bytes(), &[][..])?;
    let path = dir.path().join("broken.bin");
    let error = package.finalize(&path).unwrap_err();
    assert_eq!(error.root_cause().to_string(), "empty article");
    assert!(!path.exists());
    Ok(())
}

#[test]
fn pq_stream_matches_independent_column_fixture() -> Result<()> {
    // One cluster; normalized rows (1,0,0) and (0,3/5,4/5). The small-sample
    // packer repeats the two residuals alternately in its first subquantizer.
    let dir = tempfile::tempdir()?;
    let source = dir.path().join("worker");
    worker(&source, "paired", 0)?;
    let package = Package::open(&source)?;
    let mut second = [0f32; DIMENSIONS];
    second[1..3].copy_from_slice(&[3., 4.]);
    let key = 1u64.to_be_bytes();
    package
        .vectors
        .insert(key, second.map(F32::new).as_bytes())?;
    package
        .passages
        .insert(key, PassageRef::new(DocumentId(0), None, 7, 11)?.bytes())?;
    let article = package.articles.get(0u32.to_be_bytes())?.unwrap();
    let path = dir.path().join("paired.bin");
    package.finalize(&path)?;
    let bytes = fs::read(path)?;

    // No production layout, score or offset helpers in the reference encoder.
    let mut expected = b"OMNIPQ8\0".to_vec();
    expected.extend([1u32, 1].map(u32::to_le_bytes).concat());
    expected.extend([114, 127, 109, 222, 100, 37, 58, 165]); // model tag for "fixture"
    expected.extend(b"PQ8I\x07\x07\x08\0");
    expected.extend([0u32, 2, 11_900_384, 0].map(u32::to_le_bytes).concat());
    expected.extend([64, 38, 51]);
    expected.resize(48 + 256, 0);
    for _ in 0..128 {
        expected.extend([64, 218, 205, 0, 0, 0, 0, 0]);
        expected.extend([192, 38, 51, 0, 0, 0, 0, 0]);
    }
    expected.resize(48 + 256 + 65536, 0);
    expected.extend([0; 32]);
    expected.extend([1]);
    expected.extend([0; 31]);
    expected.extend([127]);
    expected.extend([0; 255]);
    expected.extend([0, 95, 127]);
    expected.extend([0; 253]);
    expected.extend([8_454_660u32, 6_770_119].map(u32::to_le_bytes).concat());
    expected.extend([0u32, 0, 0, 11, 0, 0, 7, 11].map(u32::to_le_bytes).concat());
    expected.extend([0u64, article.len() as u64].map(u64::to_le_bytes).concat());
    expected.extend_from_slice(&article);
    assert_eq!(bytes.len(), expected.len());
    for (i, (&got, want)) in bytes.iter().zip(expected).enumerate() {
        assert_eq!(got, want, "wire byte {i}");
    }
    let bundle = Bundle::parse(&bytes)?;
    for (i, (code, vector, start)) in [(0, [127, 0, 0], 0), (1, [0, 95, 127], 7)]
        .into_iter()
        .enumerate()
    {
        assert_eq!(bundle.codes()[i][0], code);
        assert_eq!(bundle.vectors()[i][..3], vector);
        assert_eq!(bundle.passages()[i].start(), start);
    }
    assert_eq!(bundle.article_bytes(DocumentId(0))?, &article[..]);
    Ok(())
}

#[test]
fn donor_recode_preserves_rows_and_rejects_overwrite_or_mixed_models() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("input.bin");
    let source = dir.path().join("worker");
    worker(&source, "a", 0)?;
    Package::open(&source)?.finalize(&path)?;
    let out = dir.path().join("recoded");
    let inputs = std::slice::from_ref(&path);
    recode(inputs, Some(&path), &out)?;
    let before = fs::read(&path)?;
    let after = fs::read(out.join("input.bin"))?;
    let a = Bundle::parse(&before)?;
    let b = Bundle::parse(&after)?;
    assert_eq!(a.vectors(), b.vectors());
    assert_eq!(a.passages().as_bytes(), b.passages().as_bytes());
    assert_eq!(a.codebooks(), b.codebooks());
    assert_eq!(
        a.article_bytes(DocumentId(0))?,
        b.article_bytes(DocumentId(0))?
    );
    assert!(recode(inputs, Some(&path), &out).is_err());
    let mut other = before;
    other[16] ^= 1; // Different model tag.
    let donor = dir.path().join("other.bin");
    fs::write(&donor, other)?;
    assert!(recode(inputs, Some(&donor), &dir.path().join("mixed")).is_err());
    assert!(recode(inputs, None, &dir.path().join("too-small")).is_err());
    Ok(())
}

#[test]
fn worker_width_survives_resume_and_merge_without_changing_output() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let mut bundles = vec![];
    for width in [DIMENSIONS, 256, 511] {
        let a = root.join(format!("a-{width}"));
        let b = root.join(format!("b-{width}"));
        worker_width(&a, "a", 0, width)?;
        worker_width(&b, "b", 1, width)?;
        let merged = merge(&[a, b], &root.join(format!("merged-{width}")))?;
        assert_eq!(merged.profile().dimensions, width);
        let out = root.join(format!("{width}.bin"));
        merged.finalize(&out)?;
        bundles.push(fs::read(out)?);
    }
    assert!(bundles.windows(2).all(|pair| pair[0] == pair[1]));
    assert!(
        merge(
            &[root.join("a-256"), root.join("b-511")],
            &root.join("mixed")
        )
        .is_err()
    );
    Ok(())
}

#[test]
fn refuses_invalid_width_and_malformed_vectors() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("worker");
    for dimensions in [0, 255, DIMENSIONS + 1] {
        assert!(
            Package::create(
                &path,
                &EmbeddingProfile {
                    dimensions,
                    ..profile()
                }
            )
            .is_err()
        );
        assert!(!path.exists());
    }
    worker_width(&path, "a", 0, 256)?;
    assert!(!path.join(WORKER_MARKER).exists());
    let package = Package::open(&path)?;
    package
        .vectors
        .insert(0u64.to_be_bytes(), vec![0; DIMENSIONS * 4])?;
    assert!(
        package
            .finalize(&dir.path().join("invalid.bin"))
            .unwrap_err()
            .to_string()
            .contains("width")
    );
    Ok(())
}

#[test]
fn refuses_overwrite_overlap_and_incomplete_ingestion() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("a.worker");
    worker(&path, "same", 0)?;
    assert!(Package::create(&path, &profile()).is_err());
    assert!(merge(&[path.clone(), path], &dir.path().join("overlap.worker")).is_err());
    let empty = Package::create(&dir.path().join("empty.worker"), &profile())?;
    assert!(empty.finalize(&dir.path().join("incomplete.bin")).is_err());
    Ok(())
}
