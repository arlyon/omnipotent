//! Opt-in recovery for a single pinned source. Preserve physical row numbers
//! and account for every exclusion; never turn a batch or storage error into a skip.
use anyhow::{Context, Result, ensure};
use omnipotent_embed::Chunker;
use omnipotent_format::RecordError;
use omnipotent_pack::Package;
use std::{collections::HashSet, fs::File, io::Write, path::Path};

pub fn prepare(
    package: &mut Package,
    chunker: &Chunker,
    source: &Path,
    offset: usize,
    log: &Path,
) -> Result<usize> {
    let mut audit = File::create_new(log)?;
    let mut seen = HashSet::new();
    let mut accepted = 0;
    let mut total = 0;
    for (i, item) in omnipotent_wikipedia::articles_from(File::open(source)?, offset)?.enumerate() {
        total += 1;
        let row = offset + i;
        let article = match item {
            Ok(article) => article,
            Err(error)
                if error.to_string().starts_with("Wikipedia page ")
                    && error.root_cause().to_string() == "Wikipedia JSON exceeds depth 224" =>
            {
                writeln!(audit, "{row}\t{error}\tdepth limit")?;
                continue;
            }
            Err(error) => return Err(error.context(format!("source row {row}"))),
        };
        let id = &article.id;
        let key = (id.source.as_str().to_owned(), id.key.as_str().to_owned());
        if seen.contains(&key) {
            writeln!(audit, "{row}\t{}\tduplicate", key.1)?;
            continue;
        }
        let groups = match chunker.hybrid128(&article, package.next_document()) {
            Ok(groups) => groups,
            Err(e) if e.to_string() == "article title/heading leaves no room for passage text" => {
                writeln!(audit, "{row}\t{}\t{e}", key.1)?;
                continue;
            }
            Err(e) => return Err(e.context(format!("chunking row {row} page {}", key.1))),
        };
        match package.add_grouped(&article, &groups) {
            Ok(()) => {
                seen.insert(key);
                accepted += 1;
            }
            Err(e)
                if matches!(
                    e.downcast_ref::<RecordError>(),
                    Some(RecordError::Size | RecordError::Limit)
                ) =>
            {
                writeln!(audit, "{row}\t{}\t{e}", key.1)?;
            }
            Err(e) => return Err(e).with_context(|| format!("writing row {row} page {}", key.1)),
        }
        if total % 4096 == 0 {
            eprintln!("recovery read={total} accepted={accepted}");
        }
    }
    audit.sync_all()?;
    ensure!(accepted > 0, "no usable articles");
    eprintln!(
        "recovery start={offset} rows={total} accepted={accepted} excluded={}",
        total - accepted
    );
    Ok(accepted)
}
