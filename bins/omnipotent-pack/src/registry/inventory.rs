//! CLI-only inventory transport and durable portable publisher proofs.
use super::*;
use sync::inventory::{
    Inventory, ReleaseStatement, SignedInventory, SignedRelease, VerifiedInventory, VerifiedRelease,
};

#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Config {
    #[serde(default)]
    pub indexes: Vec<Origin>,
    #[serde(default)]
    pub nodes: Vec<Node>,
    pub subscriptions: Vec<sync::Subscription>,
}
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Node {
    pub url: String,
    pub distributor: String,
}

fn write_inventory(
    root: &Path,
    key: &Ed25519KeyPair,
    statements: Vec<SignedRelease>,
) -> Result<()> {
    let pin: &Hash = key.public_key().as_ref().try_into()?;
    let path = root.join("inventory.json");
    let old = if path.try_exists()? {
        Some(SignedInventory::verify(&fs::read(&path)?, pin)?)
    } else {
        None
    };
    if old.as_ref().is_some_and(|old| old.statements == statements) {
        return Ok(());
    }
    let inventory = Inventory {
        version: sync::VERSION,
        distributor: hex(pin),
        sequence: old.map_or(Ok(1), |old| {
            old.sequence
                .checked_add(1)
                .context("inventory sequence overflow")
        })?,
        statements,
    };
    let signature = hex(key.sign(&inventory.message()?).as_ref());
    let signed = SignedInventory {
        inventory,
        signature,
    }
    .to_bytes()?;
    SignedInventory::verify(&signed, pin)?;
    atomic(&path, &signed, true)
}

pub(super) fn stage_inventory(root: &Path, key: &Ed25519KeyPair, index: &Index) -> Result<()> {
    let mut statements = Vec::new();
    for release in &index.collections {
        let statement = ReleaseStatement {
            version: sync::VERSION,
            publisher: index.publisher.clone(),
            release: release.clone(),
        };
        let signature = hex(key.sign(&statement.message()?).as_ref());
        statements.push(SignedRelease {
            statement,
            signature,
        });
    }
    write_inventory(root, key, statements)
}

pub(super) fn poll_nodes(
    nodes: &[Node],
    agent: &ureq::Agent,
    store: &Path,
) -> Vec<Option<VerifiedInventory>> {
    nodes
        .iter()
        .map(|node| match poll_node(node, agent, store) {
            Ok(inventory) => Some(inventory),
            Err(error) => {
                eprintln!("node unavailable: {error}");
                None
            }
        })
        .collect()
}

fn poll_node(node: &Node, agent: &ureq::Agent, store: &Path) -> Result<VerifiedInventory> {
    let url = format!("{}/inventory.json", node.url);
    let uri: ureq::http::Uri = url.parse()?;
    ensure!(
        uri.authority().is_some()
            && !url.contains(['@', '?', '#', '\\'])
            && (uri.scheme_str() == Some("https")
                || (uri.scheme_str() == Some("http")
                    && matches!(uri.host(), Some("127.0.0.1" | "localhost" | "[::1]")))),
        "expected HTTPS or localhost"
    );
    let pin = decode(&node.distributor)?;
    // One durable rollback floor per distributor, independent of its URL.
    let path = store.join(format!("inventory-{}.json", hex(&pin)));
    let old = if path.try_exists()? {
        Some(SignedInventory::verify(&fs::read(&path)?, &pin)?)
    } else {
        None
    };
    let res = agent
        .get(&url)
        .header("Accept-Encoding", "identity")
        .call()?;
    ensure!(res.status() == 200, "unexpected inventory status");
    let mut bytes = Vec::new();
    res.into_body()
        .into_reader()
        .take(MAX_INDEX as u64 + 1)
        .read_to_end(&mut bytes)?;
    let next = SignedInventory::verify(&bytes, &pin)?;
    if let Some(old) = old {
        old.check_successor(&next)?;
        if old == next {
            return Ok(next);
        }
    }
    atomic(&path, &bytes, true)?;
    Ok(next)
}

fn proof_path(store: &Path, sub: &sync::Subscription, generation: u64) -> Result<PathBuf> {
    Ok(store.join(format!("proof-{}-{generation}.json", hex(&sub.scope()?))))
}
fn floor_path(store: &Path, sub: &sync::Subscription) -> Result<PathBuf> {
    Ok(store.join(format!("proof-floor-{}.json", hex(&sub.scope()?))))
}
fn verified(proof: &SignedRelease, sub: &sync::Subscription) -> Result<VerifiedRelease> {
    let v = SignedRelease::verify(&proof.to_bytes()?, &decode(&sub.publisher)?)?;
    ensure!(v.release.id == sub.id, "proof identity mismatch");
    Ok(v)
}

pub(super) fn select(
    sub: &sync::Subscription,
    indexes: &[sync::Verified],
    inventories: &[Option<VerifiedInventory>],
) -> Result<Option<(usize, SignedRelease, VerifiedRelease)>> {
    sub.scope()?;
    let mut candidates: Vec<&Release> = Vec::new();
    for index in indexes
        .iter()
        .filter(|index| index.publisher == sub.publisher)
    {
        candidates.extend(index.collections.iter());
    }
    for inventory in inventories.iter().flatten() {
        candidates.extend(
            inventory
                .statements
                .iter()
                .filter(|proof| proof.statement.publisher == sub.publisher)
                .map(|proof| &proof.statement.release),
        );
    }
    let mut seen: Vec<&Release> = Vec::new();
    for release in candidates
        .into_iter()
        .filter(|r| r.id == sub.id && sub.pinned.is_none_or(|g| g == r.generation))
    {
        ensure!(
            !seen
                .iter()
                .any(|old| old.generation == release.generation && **old != *release),
            "conflicting publisher releases"
        );
        seen.push(release);
    }
    let mut best: Option<(usize, SignedRelease, VerifiedRelease)> = None;
    for (i, inventory) in inventories.iter().enumerate() {
        let Some(inventory) = inventory else { continue };
        for (position, proof) in inventory.statements.iter().enumerate() {
            let s = &proof.statement;
            if s.publisher != sub.publisher || s.release.id != sub.id {
                continue;
            }
            let v = inventory.verify_release(position, &decode(&sub.publisher)?)?;
            if sub.pinned.is_some_and(|g| g != v.release.generation) {
                continue;
            }
            if let Some((_, _, old)) = &best
                && old.release.generation >= v.release.generation
            {
                continue;
            }
            best = Some((i, proof.clone(), v));
        }
    }
    Ok(best)
}

pub(super) fn check_floor(store: &Path, sub: &sync::Subscription, r: &Release) -> Result<()> {
    let path = floor_path(store, sub)?;
    if path.try_exists()? {
        let old: SignedRelease = serde_json::from_slice(&fs::read(path)?)?;
        let old = verified(&old, sub)?;
        ensure!(
            old.release.generation <= r.generation,
            "publisher generation rollback"
        );
        ensure!(
            old.release.generation != r.generation || old.release == *r,
            "publisher release conflict"
        );
    }
    Ok(())
}

pub(super) fn retain(store: &Path, sub: &sync::Subscription, proof: &SignedRelease) -> Result<()> {
    let next = verified(proof, sub)?;
    let floor = floor_path(store, sub)?;
    let mut advance = true;
    if floor.try_exists()? {
        let old: SignedRelease = serde_json::from_slice(&fs::read(&floor)?)?;
        let prior = verified(&old, sub)?;
        prior.check_successor(&next)?;
        advance = prior != next;
    }
    let path = proof_path(store, sub, next.release.generation)?;
    let bytes = proof.to_bytes()?;
    if path.try_exists()? {
        let old: SignedRelease = serde_json::from_slice(&fs::read(&path)?)?;
        let old = verified(&old, sub)?;
        old.check_successor(&next)?;
    } else {
        atomic(&path, &bytes, false)?;
    }
    if advance {
        atomic(&floor, &bytes, true)?;
    }
    Ok(())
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
    let mut disk = Disk(store.clone());
    let mut statements = Vec::new();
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
        let bytes = fs::read(entry.path())?;
        ensure!(bytes.len() <= MAX_INDEX, "oversize cached proof");
        let proof: SignedRelease = serde_json::from_slice(&bytes)?;
        let s = &proof.statement;
        let sub = sync::Subscription {
            publisher: s.publisher.clone(),
            id: s.release.id.clone(),
            pinned: None,
        };
        let v = verified(&proof, &sub)?;
        ensure!(
            entry.path() == proof_path(&store, &sub, v.release.generation)?,
            "misnamed proof"
        );
        if !matches_active(&mut disk, &sub, &v.release)? {
            continue;
        }
        ensure!(
            v.publisher != hex(key.public_key().as_ref()),
            "mirror key must be separate from publisher key"
        );
        let r = &v.release;
        let source = disk.object(&decode(&r.sha256)?);
        let mut input = File::open(&source)?;
        ensure!(
            input.metadata()?.len() == r.bytes,
            "active object length mismatch"
        );
        // Authenticate local bytes before writing anything into the public tree.
        // Rehash the subsequent copy as well, rather than trusting a second read.
        ensure!(
            hash_copy(&mut input, std::io::sink())? == r.sha256,
            "active object digest mismatch"
        );
        let destination = root.join(r.path()?);
        if destination.try_exists()? {
            let mut existing = File::open(&destination)?;
            ensure!(
                existing.metadata()?.len() == r.bytes
                    && hash_copy(&mut existing, std::io::sink())? == r.sha256,
                "corrupt public object"
            );
        } else {
            input.rewind()?;
            let mut temp = NamedTempFile::new_in(&root)?;
            ensure!(
                hash_copy(&mut input, &mut temp)? == r.sha256
                    && temp.as_file().metadata()?.len() == r.bytes,
                "active object changed during export"
            );
            publish(temp, &destination, false)?;
        }
        ensure!(
            matches_active(&mut disk, &sub, r)?,
            "active pointer changed"
        );
        statements.push(proof);
    }
    statements.sort_by(|a, b| {
        let a = &a.statement;
        let b = &b.statement;
        (&a.publisher, &a.release.id, a.release.generation).cmp(&(
            &b.publisher,
            &b.release.id,
            b.release.generation,
        ))
    });
    write_inventory(&root, &key, statements)?;
    println!("mirrored verified active inventory");
    Ok(())
}

#[cfg(test)]
mod tests;
