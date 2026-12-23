//! Hardware acceptance check: compare differently packed passages to the CPU model.
use anyhow::{Context, Result, ensure};
use omnipotent_embed::{Chunker, Encoder, MAX_INPUT_TOKENS};
use std::path::PathBuf;

fn main() -> Result<()> {
    let path = PathBuf::from(
        std::env::args_os()
            .nth(1)
            .context("expected model directory")?,
    );
    let tokenizer = Chunker::load(&path.join("tokenizer.json"))?;
    let mut long = tokenizer.tokens(&" water storage and electricity".repeat(150))?;
    long.truncate(MAX_INPUT_TOKENS);
    let short = tokenizer.tokens("title: First Aid | text: Recognising emergencies")?;
    let rows = [
        short.clone(),
        tokenizer.tokens("task: search result | query: rainwater harvesting")?,
        long,
        short,
    ];
    let reference = Encoder::load(&path, "cpu")?.embed(&rows)?;
    let gpu = Encoder::load(&path, "vulkan")?;
    let actual = gpu.embed(&rows)?;
    let single = gpu.embed(&rows[..1])?;
    for (i, (a, b)) in reference
        .iter()
        .zip(&actual)
        .chain(reference.iter().zip(&single))
        .enumerate()
    {
        for width in [256, 768] {
            let dot = |x: &[f32], y: &[f32]| {
                x.iter()
                    .zip(y)
                    .take(width)
                    .map(|(a, b)| f64::from(*a) * f64::from(*b))
                    .sum::<f64>()
            };
            let cosine = dot(a, b) / (dot(a, a) * dot(b, b)).sqrt();
            println!("case={i} dimensions={width} cosine={cosine:.9}");
            ensure!(cosine >= 0.9999, "Vulkan parity failure");
        }
    }
    Ok(())
}
