//! Report the source and rights actually embedded in each grouped article.
use anyhow::{Context, Result};
use omnipotent_format::{DocumentId, Record};
use omnipotent_pack::grouped::Reader;
use std::io::{BufWriter, Write};

fn main() -> Result<()> {
    let input = std::env::args_os()
        .nth(1)
        .context("expected an OMNIBIN path")?;
    let mut reader = Reader::open(std::fs::File::open(input)?)?;
    let mut output = BufWriter::new(std::io::stdout().lock());
    for id in 0..reader.layout.articles() {
        let bytes = reader.article(DocumentId(id))?;
        let article = Record::parse(&bytes)?.to_owned()?;
        serde_json::to_writer(
            &mut output,
            &serde_json::json!({
                "id": article.id, "title": article.title, "provenance": article.provenance,
            }),
        )?;
        writeln!(output)?;
    }
    output.flush()?;
    Ok(())
}
