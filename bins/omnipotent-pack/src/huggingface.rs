//! Immutable Hugging Face snapshots carried as native OMNIBIN resources.
use anyhow::{Context, Result, ensure};
use omnipotent_format::{
    LocalId, Manifest, Provenance, ResourceId, ResourceKey, Revision, RevisionId, SourceId,
    package::{ObjectRef, Resource, ResourceKind},
    resources,
};
use serde::Deserialize;
use std::{
    collections::BTreeSet,
    io::{Read, Write},
    path::PathBuf,
};

#[derive(clap::Args)]
pub struct Options {
    /// Public Hugging Face model repository (owner/name or name).
    #[arg(long)]
    repo: String,
    /// Branch, tag or commit; resolved to an immutable commit before downloading.
    #[arg(long, default_value = "main")]
    revision: String,
    /// OMNIBIN collection ID (lowercase letters, digits and hyphens).
    #[arg(long)]
    id: String,
    #[arg(long, required_unless_present = "dry_run")]
    output: Option<PathBuf>,
    /// Include a full-path glob; repeatable. * matches any sequence including /; ? one character.
    /// README, LICENSE/LICENCE, COPYING and NOTICE files are retained unless explicitly excluded.
    #[arg(long)]
    include: Vec<String>,
    /// Exclude a full-path glob; repeatable, overrides includes and retained card/license files.
    #[arg(long)]
    exclude: Vec<String>,
    /// Resolve and print the selected paths and sizes without downloading payloads or writing output.
    #[arg(long)]
    dry_run: bool,
}

#[derive(Deserialize)]
struct Repository {
    #[serde(flatten)]
    snapshot: Snapshot,
    #[serde(rename = "cardData", default)]
    card: serde_json::Value,
    pipeline_tag: Option<String>,
}
#[derive(Deserialize)]
struct Snapshot {
    sha: String,
    siblings: Vec<Entry>,
}
#[derive(Deserialize)]
struct Entry {
    rfilename: String,
    size: u64,
    lfs: Option<Lfs>,
}
#[derive(Deserialize)]
struct Lfs {
    sha256: String,
    size: u64,
}

pub fn run(options: Options) -> Result<()> {
    run_at(options, "https://huggingface.co")
}

fn run_at(options: Options, origin: &str) -> Result<()> {
    ensure!(
        omnipotent_format::valid_collection_id(&options.id),
        "invalid collection ID"
    );
    ensure!(valid_repo(&options.repo), "invalid model repository");
    ensure!(!options.revision.is_empty(), "empty revision");
    if let Some(output) = &options.output {
        ensure!(
            !output.exists(),
            "output already exists: {}",
            output.display()
        );
    }
    let url = format!(
        "{origin}/api/models/{}/revision/{}?blobs=true",
        options.repo,
        encode(&options.revision)
    );
    let Repository {
        snapshot,
        card,
        pipeline_tag,
    } = ureq::get(&url).call()?.body_mut().read_json()?;
    validate_snapshot(&snapshot)?;
    let files = select(&snapshot.siblings, &options.include, &options.exclude)?;
    let total = files.iter().try_fold(0u64, |n, f| {
        n.checked_add(f.size).context("snapshot size overflow")
    })?;
    println!(
        "{}@{}: {} files, {total} bytes",
        options.repo,
        snapshot.sha,
        files.len()
    );
    for entry in &files {
        println!("{}\t{}", entry.size, entry.rfilename);
    }
    if options.dry_run {
        return Ok(());
    }
    let output = options
        .output
        .context("--output is required unless --dry-run")?;
    // Preserve the repository's declaration verbatim, not a guessed SPDX
    // mapping. Retained LICENSE files remain available as offline resources.
    let declared = &card["license"];
    let licenses = declared
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(core::slice::from_ref(declared))
        .iter()
        .filter_map(|v| v.as_str())
        .filter(|s| !s.trim().is_empty())
        .map(|id| omnipotent_format::License {
            identifier: id.into(),
            name: card["license_name"].as_str().map(String::from),
            url: card["license_link"].as_str().map(String::from),
            attribution: None,
        })
        .collect();
    let provenance = Provenance {
        licenses,
        origin_uri: Some(format!(
            "https://huggingface.co/{}/tree/{}",
            options.repo, snapshot.sha
        )),
        revision: Some(Revision {
            id: RevisionId::new(&snapshot.sha)?,
            modified: None,
        }),
        ..Provenance::default()
    };
    let native = files
        .iter()
        .map(|entry| {
            Ok(Resource {
                id: ResourceId {
                    source: SourceId::new("huggingface")?,
                    key: ResourceKey::new(&entry.rfilename)?,
                },
                kind: ResourceKind::Data,
                title: entry.rfilename.clone(),
                media_type: "application/octet-stream".into(),
                provenance: Provenance {
                    origin_uri: Some(format!(
                        "https://huggingface.co/{}/resolve/{}/{}",
                        options.repo,
                        snapshot.sha,
                        encode_path(&entry.rfilename)
                    )),
                    ..provenance.clone()
                },
                payload: ObjectRef {
                    object: LocalId::new(&entry.rfilename)?,
                    length: entry.size,
                },
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let mut prefix = resources::encode_directory(&native)?;
    Manifest {
        id: options.id,
        title: options.repo.clone(),
        description: Some(format!("Model snapshot · {} files", files.len())),
        kind: "model".into(),
        creator: options
            .repo
            .split_once('/')
            .map(|(owner, _)| owner.to_owned()),
        provenance,
        tags: core::iter::once("huggingface".into())
            .chain(pipeline_tag)
            .collect(),
        subjects: Default::default(),
        geography: Default::default(),
        search: None,
    }
    .write(&mut prefix)?;
    let parent = output
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(std::path::Path::new("."));
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    temporary.write_all(&prefix)?;
    for entry in files {
        let url = format!(
            "{origin}/{}/resolve/{}/{}",
            options.repo,
            snapshot.sha,
            encode_path(&entry.rfilename)
        );
        let mut response = ureq::get(&url)
            .call()
            .with_context(|| format!("download {}", entry.rfilename))?;
        if let Some(length) = response.headers().get("content-length") {
            ensure!(
                length.to_str()?.parse::<u64>()? == entry.size,
                "response size differs for {}",
                entry.rfilename
            );
        }
        copy_verified(response.body_mut().as_reader(), &mut temporary, entry)
            .with_context(|| format!("invalid payload {}", entry.rfilename))?;
    }
    temporary.as_file().sync_all()?;
    temporary.persist_noclobber(&output)?;
    Ok(())
}

fn valid_repo(repo: &str) -> bool {
    let parts: Vec<_> = repo.split('/').collect();
    (1..=2).contains(&parts.len())
        && parts.iter().all(|p| {
            !p.is_empty()
                && *p != "."
                && *p != ".."
                && p.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        })
}

fn safe_path(path: &str) -> bool {
    !path.is_empty()
        && !path
            .chars()
            .any(|c| c.is_control() || matches!(c, '\\' | ':'))
        && path
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

fn is_digest(value: &str, length: usize) -> bool {
    value.len() == length
        && value
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

fn validate_snapshot(snapshot: &Snapshot) -> Result<()> {
    ensure!(
        is_digest(&snapshot.sha, 40),
        "missing or invalid immutable snapshot commit"
    );
    ensure!(!snapshot.siblings.is_empty(), "empty snapshot");
    let mut paths = BTreeSet::new();
    for entry in &snapshot.siblings {
        ensure!(
            safe_path(&entry.rfilename),
            "unsafe upstream path: {:?}",
            entry.rfilename
        );
        ensure!(paths.insert(&entry.rfilename), "duplicate upstream path");
        if let Some(lfs) = &entry.lfs {
            ensure!(
                lfs.size == entry.size && is_digest(&lfs.sha256, 64),
                "invalid LFS metadata for {}",
                entry.rfilename
            );
        }
    }
    // A directory cannot also be a file when the original paths are extracted.
    for path in &paths {
        for (i, _) in path.match_indices('/') {
            ensure!(
                !paths.contains(&path[..i].to_owned()),
                "file/directory path collision"
            );
        }
    }
    Ok(())
}

fn select<'a>(
    entries: &'a [Entry],
    include: &[String],
    exclude: &[String],
) -> Result<Vec<&'a Entry>> {
    let requested =
        |path: &str| include.is_empty() || include.iter().any(|p| matches_pattern(p, path));
    let excluded = |path: &str| exclude.iter().any(|p| matches_pattern(p, path));
    ensure!(
        entries
            .iter()
            .any(|e| requested(&e.rfilename) && !excluded(&e.rfilename)),
        "filters selected no requested files"
    );
    let mut selected: Vec<_> = entries
        .iter()
        .filter(|e| !excluded(&e.rfilename) && (requested(&e.rfilename) || retained(&e.rfilename)))
        .collect();
    selected.sort_by(|a, b| a.rfilename.cmp(&b.rfilename));
    Ok(selected)
}

fn retained(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path).to_ascii_uppercase();
    ["README", "LICENSE", "LICENCE", "COPYING", "NOTICE"]
        .iter()
        .any(|stem| {
            name == *stem
                || name.starts_with(&format!("{stem}."))
                || name.starts_with(&format!("{stem}-"))
        })
}

/// Full-string wildcard matching, without filesystem expansion or platform semantics.
fn matches_pattern(pattern: &str, path: &str) -> bool {
    let pattern: Vec<_> = pattern.chars().collect();
    let path: Vec<_> = path.chars().collect();
    let (mut p, mut s, mut star, mut retry) = (0, 0, None, 0);
    while s < path.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == path[s]) {
            p += 1;
            s += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some(p);
            p += 1;
            retry = s;
        } else if let Some(last) = star {
            retry += 1;
            s = retry;
            p = last + 1;
        } else {
            return false;
        }
    }
    while p < pattern.len() && pattern[p] == '*' {
        p += 1;
    }
    p == pattern.len()
}

fn encode(value: &str) -> String {
    value
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
                (b as char).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect()
}
fn encode_path(path: &str) -> String {
    path.split('/').map(encode).collect::<Vec<_>>().join("/")
}

fn copy_verified(mut reader: impl Read, mut writer: impl Write, entry: &Entry) -> Result<()> {
    let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
    let mut remaining = entry.size;
    let mut buffer = [0; 128 * 1024];
    let mut start = Vec::new();
    loop {
        let n = reader.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        ensure!(n as u64 <= remaining, "payload exceeds declared size");
        remaining -= n as u64;
        if start.len() < 256 {
            start.extend_from_slice(&buffer[..n.min(256 - start.len())]);
        }
        hash.update(&buffer[..n]);
        writer.write_all(&buffer[..n])?;
    }
    ensure!(
        remaining == 0,
        "incomplete payload: {remaining} bytes missing"
    );
    ensure!(
        !start.starts_with(b"version https://git-lfs.github.com/spec/v1"),
        "unresolved Git LFS pointer"
    );
    if let Some(lfs) = &entry.lfs {
        let digest: String = hash
            .finish()
            .as_ref()
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        ensure!(digest == lfs.sha256, "upstream SHA256 mismatch");
    }
    Ok(())
}

#[cfg(test)]
#[path = "huggingface_tests.rs"]
mod tests;
