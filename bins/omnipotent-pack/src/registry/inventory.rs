//! Filesystem persistence for the common publisher/device index.
use super::*;

pub(super) fn publish_index(root: &Path, key: &Ed25519KeyPair, index: &Index) -> Result<Vec<u8>> {
    let signed = index.publish(
        |page, bytes| {
            let path = root.join(page.path());
            if !path.exists() {
                atomic(&path, bytes, false).map_err(io)?;
            }
            Ok(())
        },
        |message| {
            key.sign(message)
                .as_ref()
                .try_into()
                .expect("Ed25519 signature")
        },
    )?;
    load_pages(
        SignedIndex::verify(&signed, &decode(&index.publisher)?)?,
        root,
    )?;
    Ok(signed)
}
fn proof_path(store: &Path, sub: &sync::Subscription, generation: u64) -> Result<PathBuf> {
    Ok(store.join(format!("proof-{}-{generation}.json", hex(&sub.scope()?))))
}
fn floor_path(store: &Path, sub: &sync::Subscription) -> Result<PathBuf> {
    Ok(store.join(format!("proof-floor-{}.json", hex(&sub.scope()?))))
}
enum StoredProof {
    Current(Release),
    Historical(String, String, u64),
}
fn proof(path: &Path) -> Result<StoredProof> {
    let file = File::open(path)?;
    ensure!(
        file.metadata()?.len() <= MAX_RECORD_BYTES as u64,
        "oversize proof"
    );
    let mut raw = Vec::new();
    file.take(MAX_RECORD_BYTES as u64 + 1)
        .read_to_end(&mut raw)?;
    ensure!(raw.len() <= MAX_RECORD_BYTES, "oversize proof");
    if let Ok(r) = serde_json::from_slice::<Release>(&raw) {
        r.verify_proof(r.issuer(""))?;
        Ok(StoredProof::Current(r))
    } else {
        let (publisher, id, generation) = sync::migration::proof_floor(&raw)?;
        Ok(StoredProof::Historical(publisher, id, generation))
    }
}
/// Keep a publisher floor independent of the distributor's index sequence.
pub(super) fn retain(store: &Path, sub: &sync::Subscription, r: &Release) -> Result<()> {
    let floor = floor_path(store, sub)?;
    if floor.try_exists()? {
        match proof(&floor)? {
            StoredProof::Current(old) => {
                old.verify_proof(&sub.publisher)?;
                ensure!(
                    old.id == sub.id && old.generation <= r.generation,
                    "publisher generation rollback"
                );
                ensure!(
                    old.generation != r.generation || old == *r,
                    "publisher release conflict"
                );
            }
            StoredProof::Historical(publisher, id, generation) => {
                ensure!(
                    publisher == sub.publisher && id == sub.id && generation < r.generation,
                    "historical publisher generation rollback"
                );
            }
        }
    }
    if r.proof.is_none() {
        return Ok(());
    }
    r.verify_proof(&sub.publisher)?;
    ensure!(r.id == sub.id, "wrong collection");
    let path = proof_path(store, sub, r.generation)?;
    let bytes = serde_json::to_vec(r)?;
    if path.try_exists()? {
        ensure!(
            matches!(proof(&path)?, StoredProof::Current(old) if old == *r),
            "publisher equivocation"
        );
    } else {
        atomic(&path, &bytes, false)?;
    }
    atomic(&floor, &bytes, true)
}
fn matches_active(disk: &mut Disk, sub: &sync::Subscription, r: &Release) -> Result<bool> {
    let scope = sub.scope()?;
    Ok(
        sync::Active::recover(&scope, &disk.slots(&scope)?).is_some_and(|active| {
            active.generation == r.generation
                && active.bytes == r.bytes
                && decode::<32>(&r.sha256).is_ok_and(|digest| active.digest == digest)
        }),
    )
}

pub(super) fn mirror(store: &Path, root: &Path, key: &Path) -> Result<()> {
    let _store_guard = lock(store)?;
    let _root_guard = lock(root)?;
    let store = store.canonicalize()?;
    let root = root.canonicalize()?;
    ensure!(
        !root.starts_with(&store) && !store.starts_with(&root),
        "store and public root must be separate"
    );
    let key = signing_key(&root, key)?;
    let publisher = hex(key.public_key().as_ref());
    let mut disk = Disk(store.clone());
    let mut collections = Vec::new();
    for entry in fs::read_dir(&store)? {
        let entry = entry?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else { continue };
        if !name.starts_with("proof-")
            || name.starts_with("proof-floor-")
            || !name.ends_with(".json")
        {
            continue;
        }
        let StoredProof::Current(r) = proof(&entry.path())? else {
            continue; // Historical permission does not authenticate the new release schema.
        };
        let sub = sync::Subscription {
            publisher: r.issuer("").into(),
            id: r.id.clone(),
            pinned: None,
        };
        ensure!(
            entry.path() == proof_path(&store, &sub, r.generation)?,
            "misnamed proof"
        );
        if !r.shareable() || !matches_active(&mut disk, &sub, &r)? {
            continue;
        }
        let mut input = File::open(disk.object(&decode(&r.sha256)?))?;
        ensure!(
            input.metadata()?.len() == r.bytes,
            "active object length mismatch"
        );
        let destination = root.join(r.path()?);
        if destination.try_exists()? {
            ensure!(
                hash_copy(&mut input, std::io::sink())? == r.sha256,
                "active object digest mismatch"
            );
            let mut existing = File::open(&destination)?;
            ensure!(
                existing.metadata()?.len() == r.bytes
                    && hash_copy(&mut existing, std::io::sink())? == r.sha256,
                "corrupt public object"
            );
        } else {
            let mut temp = NamedTempFile::new_in(&root)?;
            ensure!(
                hash_copy(&mut input, &mut temp)? == r.sha256
                    && temp.as_file().metadata()?.len() == r.bytes,
                "active object digest mismatch"
            );
            ensure!(
                matches_active(&mut disk, &sub, &r)?,
                "active pointer changed"
            );
            publish(temp, &destination, false)?;
        }
        collections.push(r);
    }
    collections.sort_by(|a, b| (&a.id, a.issuer("")).cmp(&(&b.id, b.issuer(""))));
    let current = root.join("index.json");
    let sequence = if current.try_exists()? {
        let old = load_pages(
            SignedIndex::verify(&fs::read(&current)?, &decode(&publisher)?)?,
            &root,
        )?;
        if old.collections == collections {
            return Ok(());
        }
        old.sequence.checked_add(1).context("sequence overflow")?
    } else {
        1
    };
    let index = Index {
        version: sync::VERSION,
        publisher,
        sequence,
        collections,
        pages: vec![],
    };
    let signed = publish_index(&root, &key, &index)?;
    atomic(&current, &signed, true)?;
    println!("mirrored verified active releases");
    Ok(())
}
#[cfg(test)]
mod tests;
