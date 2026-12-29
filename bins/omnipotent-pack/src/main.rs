mod geography;
mod huggingface;
mod index;
mod recovery;
mod tides;
use anyhow::{Context, Result, ensure};
use clap::{Parser, Subcommand};
use omnipotent_embed::{
    Chunker, DOCUMENT_TEMPLATE, Encoder, MODEL, MODEL_REVISION, QUERY_TEMPLATE,
};
use omnipotent_format::package::{EmbeddingProfile, ResourceKind};
use omnipotent_pack::registry;
use omnipotent_pack::{Package, merge};
use serde::Deserialize;
use std::{
    collections::BTreeMap,
    fs::{self, File},
    path::{Path, PathBuf},
    time::Instant,
};

const DATASET_REVISION: &str = "417c267bb457fa645c22eb3b5c77764963194c70";

#[derive(Parser)]
#[command(
    version,
    about = "Prepare, embed, merge and finalise offline knowledge packages"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}
#[derive(Subcommand)]
enum Command {
    /// Build a portable reference OMNIBIN from a JSON {manifest, members} document.
    Pack {
        #[arg(long)]
        input: std::path::PathBuf,
        #[arg(long)]
        output: std::path::PathBuf,
    },
    /// Package an immutable Hugging Face model snapshot as native OMNIBIN resources.
    Huggingface(huggingface::Options),
    /// Stage signed release indexes or check subscriptions against static origins.
    Registry(registry::Options),
    /// Build and query geographic indexes or inspect map coverage.
    Geo(geography::Options),
    /// Build an OMNIBIN station table from the TICON-4 CSV (DOI 10.17882/109129).
    Tides {
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        output: PathBuf,
    },
    /// Ingest a local text snapshot produced by mediawiki.py.
    Mediawiki {
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        output: PathBuf,
        #[arg(long)]
        prepare_only: bool,
        #[command(flatten)]
        model: ModelArgs,
    },
    /// Ingest Wikipedia from its structured export.
    Wikipedia {
        #[arg(long)]
        input: Vec<PathBuf>,
        #[arg(long)]
        shards: Option<String>,
        #[arg(long, default_value = "en")]
        language: String,
        #[arg(long, default_value = DATASET_REVISION)]
        dataset_revision: String,
        #[arg(long)]
        output: PathBuf,
        #[arg(long)]
        limit: Option<usize>,
        /// Audit duplicates and out-of-format pages instead of aborting the shard.
        #[arg(long, requires_all = ["hybrid_dictionary", "prepare_only"], conflicts_with = "limit")]
        recovery_log: Option<PathBuf>,
        /// First physical source row not covered by completed split workers.
        #[arg(long, requires = "recovery_log")]
        start_row: Option<usize>,
        /// Store only the first N FP32 dimensions in the worker (256–768; default: 768).
        #[arg(long, value_name = "N", value_parser = clap::value_parser!(u16).range(256..=768))]
        truncate: Option<u16>,
        /// Build a grouped Hybrid 128 worker for OMNIBIN v1 using a trained Zstd dictionary.
        #[arg(long)]
        hybrid_dictionary: Option<PathBuf>,
        /// Stop after durable CPU preparation; resume with `embed`.
        #[arg(long)]
        prepare_only: bool,
        #[command(flatten)]
        model: ModelArgs,
    },
    /// Resume embedding a prepared worker; already committed vectors are retained.
    Embed {
        #[arg(long)]
        output: PathBuf,
        #[command(flatten)]
        model: ModelArgs,
    },
    /// Validate compressed articles, span locators and embedding rows offline.
    VerifyWorker {
        #[arg(long)]
        input: PathBuf,
    },
    /// Take two or more fjall databases and merge them for finalization
    Merge {
        #[arg(long, required = true)]
        input: Vec<PathBuf>,
        #[arg(long)]
        output: PathBuf,
    },
    /// Build, verify or benchmark a combined routing cache from ordered OMNIBIN v1 or OMNIPQ8 inputs.
    Index(index::Options),
    /// Regroup a standalone OMNIPQ8 bundle into independent two-level benchmark shards.
    Shard {
        #[arg(long)]
        input: PathBuf,
        #[arg(long)]
        output: PathBuf,
        #[arg(long, default_value_t = 10)]
        count: usize,
    },
    /// Re-encode existing shards with one shared residual codebook, keeping routing fixed.
    Recode {
        #[arg(long, required = true, num_args = 1..)]
        input: Vec<PathBuf>,
        /// Reuse a compatible bundle's codebook instead of training from the inputs.
        #[arg(long)]
        codebook: Option<PathBuf>,
        #[arg(long)]
        output: PathBuf,
    },
    /// Export a complete worker, or stream multiple grouped workers directly into one bundle.
    Finalize {
        #[arg(long, required = true)]
        input: Vec<PathBuf>,
        #[arg(long)]
        output: PathBuf,
    },
}
#[derive(clap::Args)]
struct ModelArgs {
    /// Directory containing original config.json, tokenizer.json and model.safetensors.
    #[arg(long)]
    model_dir: Option<PathBuf>,
    #[arg(long)]
    cache: Option<PathBuf>,
    #[cfg_attr(feature = "vulkan", arg(long, default_value = "auto", value_parser = ["auto", "cpu", "cuda", "vulkan"]))]
    #[cfg_attr(not(feature = "vulkan"), arg(long, default_value = "auto", value_parser = ["auto", "cpu", "cuda"]))]
    device: String,
    #[arg(long, default_value_t = 128, value_parser = clap::value_parser!(u16).range(1..=128))]
    batch_size: u16,
    /// Padded tokens per inference batch (384–32768). Larger values use more memory.
    #[arg(long, default_value_t = omnipotent_embed::BATCH_TOKENS as u32, value_parser = clap::value_parser!(u32).range(omnipotent_embed::MAX_INPUT_TOKENS as i64..=omnipotent_embed::MAX_BATCH_TOKENS as i64))]
    batch_tokens: u32,
}
fn asset_hashes(directory: &Path) -> Result<BTreeMap<String, String>> {
    use std::io::Read;
    let mut hashes = BTreeMap::new();
    let mut buffer = vec![0; 128 * 1024];
    for name in ["config.json", "tokenizer.json", "model.safetensors"] {
        let mut file = File::open(directory.join(name))?;
        let mut ctx = ring::digest::Context::new(&ring::digest::SHA256);
        loop {
            let n = file.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            ctx.update(&buffer[..n]);
        }
        let hash = ctx
            .finish()
            .as_ref()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        hashes.insert(name.to_owned(), hash);
    }
    Ok(hashes)
}

impl ModelArgs {
    fn cache(&self) -> PathBuf {
        self.cache
            .clone()
            .or_else(|| std::env::var_os("OMNIPOTENT_CACHE").map(PathBuf::from))
            .unwrap_or_else(|| PathBuf::from(".cache/omnipotent-pack"))
    }
    fn directory(&self) -> Result<PathBuf> {
        if let Some(path) = &self.model_dir {
            return Ok(path.clone());
        }
        let directory = self
            .cache()
            .join(format!("embeddinggemma-2-{MODEL_REVISION}"));
        for name in ["config.json", "tokenizer.json", "model.safetensors"] {
            fetch(
                &format!("https://huggingface.co/{MODEL}/resolve/{MODEL_REVISION}/{name}"),
                &directory.join(name),
            )?;
        }
        Ok(directory)
    }
    fn embed(&self, package: &mut Package, directory: &Path) -> Result<()> {
        ensure!(
            package.profile().model == format!("{MODEL}@{MODEL_REVISION}"),
            "package was prepared for a different embedding model"
        );
        if !package.profile().files.is_empty() {
            ensure!(
                package.profile().files == asset_hashes(directory)?,
                "model assets changed since preparation"
            );
        }
        let start = Instant::now();
        let encoder = Encoder::load(directory, &self.device)?;
        eprintln!("model loading: {:.3}s", start.elapsed().as_secs_f64());
        let start = Instant::now();
        package.embed_with_budget(
            &encoder,
            self.batch_size as usize,
            self.batch_tokens as usize,
        )?;
        eprintln!("inference + commits: {:.3}s", start.elapsed().as_secs_f64());
        Ok(())
    }
}
#[test]
fn truncate_accepts_only_finalizable_widths() {
    let parse = |width: &str| {
        Cli::try_parse_from([
            "pack",
            "wikipedia",
            "--output",
            "worker",
            "--truncate",
            width,
        ])
    };
    for width in [256, 511, 768] {
        assert!(matches!(parse(&width.to_string()).unwrap().command,
            Command::Wikipedia { truncate: Some(n), .. } if n == width));
    }
    for width in ["0", "255", "769", "invalid"] {
        assert!(parse(width).is_err());
    }
}

#[test]
fn token_budget_applies_to_creation_and_resume() {
    for command in ["wikipedia", "embed"] {
        let parse = |n: &str| {
            Cli::try_parse_from(["pack", command, "--output", "out", "--batch-tokens", n])
        };
        for n in ["384", "8192", "32768"] {
            assert!(parse(n).is_ok());
        }
        for n in ["383", "32769"] {
            assert!(parse(n).is_err());
        }
    }
}

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Huggingface(options) => huggingface::run(options)?,
        Command::Index(options) => embassy_futures::block_on(index::run(options))?,
        Command::Geo(options) => geography::run(options)?,
        Command::Tides { input, output } => tides::pack(&input, &output)?,
        Command::Pack { input, output } => {
            let pack: omnipotent_sync::discovery::Pack =
                serde_json::from_reader(std::fs::File::open(input)?)?;
            let bytes = omnipotent_sync::discovery::encode_pack(&pack.manifest, &pack.members)?;
            std::io::Write::write_all(&mut std::fs::File::create_new(output)?, &bytes)?;
        }
        Command::Registry(options) => registry::run(options)?,
        Command::Mediawiki {
            input,
            output,
            prepare_only,
            model,
        } => {
            use std::io::{BufRead, BufReader};
            ensure!(!output.exists(), "output exists");
            let directory = model.directory()?;
            let chunker = Chunker::load(&directory.join("tokenizer.json"))?;
            let lines = BufReader::new(File::open(input)?).lines();
            let profile = EmbeddingProfile {
                model: format!("{MODEL}@{MODEL_REVISION}"),
                files: BTreeMap::new(),
                dimensions: omnipotent_embed::DIMENSIONS,
                document_template: DOCUMENT_TEMPLATE.into(),
                query_template: QUERY_TEMPLATE.into(),
            };
            let mut package = Package::create(&output, &profile)?;
            let mut source = None;
            for (i, line) in lines.enumerate() {
                let article: omnipotent_format::Article = serde_json::from_str(&line?)
                    .with_context(|| format!("invalid article at line {}", i + 1))?;
                let site = article.id.source.as_str();
                ensure!(
                    matches!(site, "wikibooks:en" | "appropedia")
                        && source.get_or_insert_with(|| site.to_owned()) == site,
                    "expected a single supported MediaWiki source"
                );
                ensure!(
                    article.provenance.revision.is_some()
                        && article.provenance.origin_uri.is_some()
                        && !article.provenance.licenses.is_empty(),
                    "missing source provenance"
                );
                let passages =
                    chunker.chunk(ResourceKind::Article, &article, package.next_document())?;
                package.add_article(&article, &passages)?;
            }
            ensure!(source.is_some(), "empty MediaWiki snapshot");
            package.finish_preparation()?;
            package.report_preparation();
            if !prepare_only {
                model.embed(&mut package, &directory)?;
            }
        }
        Command::Wikipedia {
            mut input,
            shards,
            language,
            dataset_revision,
            output,
            limit,
            recovery_log,
            start_row,
            truncate,
            hybrid_dictionary,
            prepare_only,
            model,
        } => {
            ensure!(
                !output.exists(),
                "output already exists: {}",
                output.display()
            );
            ensure!(limit != Some(0), "limit must be positive");
            ensure!(
                shards.is_none() || input.is_empty(),
                "choose --input or --shards, not both"
            );
            if let Some(range) = shards {
                input = wikipedia_shards(&range, &language, &dataset_revision, &model.cache())?;
            }
            ensure!(
                !input.is_empty(),
                "provide local --input Parquet shards or --shards START..END"
            );
            let directory = model.directory()?;
            let chunker = Chunker::load(&directory.join("tokenizer.json"))?;
            let profile = EmbeddingProfile {
                model: format!("{MODEL}@{MODEL_REVISION}"),
                files: if hybrid_dictionary.is_some() {
                    asset_hashes(&directory)?
                } else {
                    BTreeMap::new()
                },
                dimensions: truncate.map_or(omnipotent_embed::DIMENSIONS, usize::from),
                document_template: DOCUMENT_TEMPLATE.into(),
                query_template: QUERY_TEMPLATE.into(),
            };
            let mut package = if let Some(path) = &hybrid_dictionary {
                ensure!(
                    fs::metadata(path)?.len() <= 1024 * 1024,
                    "dictionary exceeds 1 MiB"
                );
                Package::create_hybrid(&output, &profile, &fs::read(path)?)?
            } else {
                Package::create(&output, &profile)?
            };
            let start = Instant::now();
            let mut articles = 0;
            if let Some(log) = recovery_log {
                ensure!(input.len() == 1, "recovery requires one source");
                articles = recovery::prepare(
                    &mut package,
                    &chunker,
                    &input[0],
                    start_row.unwrap_or(0),
                    &log,
                )?;
            } else {
                'shards: for path in input {
                    for article in omnipotent_wikipedia::articles(File::open(&path)?)? {
                        let article =
                            article.with_context(|| format!("source {}", path.display()))?;
                        if hybrid_dictionary.is_some() {
                            let groups = chunker.hybrid128(&article, package.next_document())?;
                            package.add_grouped(&article, &groups)?;
                        } else {
                            let passages = chunker.chunk(
                                ResourceKind::Article,
                                &article,
                                package.next_document(),
                            )?;
                            package.add_article(&article, &passages)?;
                        }
                        articles += 1;
                        if limit.is_some_and(|n| articles >= n) {
                            break 'shards;
                        }
                    }
                }
            }
            package.finish_preparation()?;
            eprintln!(
                "prepared {articles} articles in {:.3}s",
                start.elapsed().as_secs_f64()
            );
            package.report_preparation();
            if !prepare_only {
                model.embed(&mut package, &directory)?;
            }
        }
        Command::VerifyWorker { input } => Package::open(&input)?.verify_hybrid()?,
        Command::Embed { output, model } => {
            let mut package = Package::open(&output)?;
            let directory = model.directory()?;
            model.embed(&mut package, &directory)?;
        }
        Command::Merge { input, output } => {
            merge(&input, &output)?;
        }
        Command::Shard {
            input,
            output,
            count,
        } => omnipotent_pack::shard(&input, &output, count)?,
        Command::Recode {
            input,
            codebook,
            output,
        } => omnipotent_pack::recode(&input, codebook.as_deref(), &output)?,
        Command::Finalize { input, output } => match input.as_slice() {
            [one] => Package::open(one)?.finalize(&output)?,
            _ => omnipotent_pack::finalize_grouped_workers(
                &input,
                &output,
                std::thread::available_parallelism()
                    .map_or(1, std::num::NonZeroUsize::get)
                    .min(12),
            )?,
        },
    }
    Ok(())
}
fn fetch(url: &str, path: &Path) -> Result<()> {
    if path.is_file() {
        return Ok(());
    }
    fs::create_dir_all(path.parent().context("cache directory")?)?;
    let partial = path.with_extension(format!("{}.partial", std::process::id()));
    eprintln!("downloading {}", path.display());
    let mut response = ureq::get(url).call()?;
    let mut file = File::create(&partial)?;
    std::io::copy(&mut response.body_mut().as_reader(), &mut file)?;
    file.sync_all()?;
    drop(file);
    fs::rename(&partial, path)?;
    Ok(())
}
fn wikipedia_shards(
    range: &str,
    language: &str,
    revision: &str,
    cache: &Path,
) -> Result<Vec<PathBuf>> {
    ensure!(
        ["en", "fr"].contains(&language),
        "dataset supports en or fr"
    );
    let (start, end) = range
        .split_once("..")
        .context("shards must be START..END, end-exclusive")?;
    let start: usize = start.parse()?;
    let end: usize = end.parse()?;
    #[derive(Deserialize)]
    struct Entry {
        path: String,
    }
    let url = format!(
        "https://huggingface.co/api/datasets/wikimedia/structured-wikipedia/tree/{revision}/{language}wiki/data?limit=1000"
    );
    let mut files: Vec<Entry> = ureq::get(&url).call()?.body_mut().read_json()?;
    files.retain(|f| f.path.ends_with(".parquet"));
    files.sort_by(|a, b| a.path.cmp(&b.path));
    ensure!(
        start < end && end <= files.len(),
        "invalid shard range; available shards: {}",
        files.len()
    );
    files[start..end].iter().map(|entry| {
        let name = entry.path.rsplit('/').next().context("source shard filename")?;
        let path = cache.join(format!("wikipedia-{language}-{revision}")).join(name);
        fetch(&format!("https://huggingface.co/datasets/wikimedia/structured-wikipedia/resolve/{revision}/{}", entry.path), &path)?;
        Ok(path)
    }).collect()
}
