//! Offline smoke test for small, finalized v2 snapshots. Loads each snapshot in RAM.
use anyhow::{Context, Result, ensure};
use omnipotent_embed::{Chunker, Encoder, MODEL, MODEL_REVISION, QUERY_TEMPLATE};
use omnipotent_format::bundle::{Bundle, DIMENSIONS, Header, quantize};
use std::{env, fs, path::PathBuf};

fn main() -> Result<()> {
    let mut args = env::args().skip(1);
    let directory = PathBuf::from(args.next().context("expected model directory")?);
    let query = args.next().context("expected query")?;
    let paths: Vec<_> = args.collect();
    ensure!(!paths.is_empty(), "expected at least one snapshot");
    let tokenizer = Chunker::load(&directory.join("tokenizer.json"))?;
    let tokens = tokenizer.tokens(&QUERY_TEMPLATE.replace("{query}", &query))?;
    let result = Encoder::load(&directory, "cpu")?.embed(&[tokens])?;
    let query = quantize(result[0][..DIMENSIONS].try_into()?)?;
    let tag = Header::new(1, 1, &format!("{MODEL}@{MODEL_REVISION}"), 0, 0).model_tag();
    for path in paths {
        ensure!(
            fs::metadata(&path)?.len() <= 256 << 20,
            "snapshot exceeds 256 MiB"
        );
        let bytes = fs::read(&path)?;
        let header = Header::parse(&bytes)?;
        ensure!(header.model_tag() == tag, "model mismatch");
        let bundle = Bundle::parse(&bytes)?;
        let hits = bundle.search(&query, header.clusters(), 100, 1)?;
        let hit = hits.first().context("empty snapshot")?;
        let doc = bundle.passages()[hit.row as usize].resource();
        let record = bundle.article(doc)?;
        let (site, key) = record.resource_id()?;
        println!("{path}: {site}/{key} {}", record.title()?);
    }
    Ok(())
}
