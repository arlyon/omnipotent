//! One read-only selection policy for HTTP, MCP and local catalogue clients.
use crate::{
    Error, Release, Result,
    catalog::{Available, LibraryState},
    discovery::Member,
};
use alloc::{
    collections::{BTreeMap, BTreeSet},
    string::String,
    vec::Vec,
};
use serde::{Deserialize, Serialize};

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
pub struct Filter {
    pub page: usize,
    pub query: String,
    pub source: String,
    pub publisher: String,
    pub language: String,
    pub kind: String,
    pub capability: String,
    pub tag: String,
    pub subject: String,
    pub geography: String,
    pub fits: bool,
}

#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize)]
pub struct Leaf {
    pub publisher: String,
    pub id: String,
    pub generation: u64,
    pub sha256: String,
    pub bytes: u64,
    pub required: u64,
    pub installed: bool,
    pub blocked: bool,
}
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[derive(Serialize, Default)]
pub struct Plan {
    pub leaves: Vec<Leaf>,
    pub missing: Vec<Member>,
    pub download: u64,
    pub required: u64,
    pub fits: bool,
}

/// Resolve only the requested subgraph on a paged device. Retain matching
/// offers between passes, never all the unrelated releases on the appliance.
#[cfg(feature = "library")]
pub fn for_members(
    backend: &mut impl crate::library::Backend,
    roots: &[Member],
) -> Result<LibraryState> {
    let mut state = backend.catalog_page(0)?;
    if state.pages == 1 {
        return Ok(state);
    }
    let mut wanted: BTreeSet<_> = roots.iter().cloned().collect();
    let mut initial = Some(core::mem::take(&mut state.available));
    let mut attempted = BTreeSet::new();
    loop {
        let mut next = BTreeSet::new();
        for page in 0..state.pages {
            if !wanted.iter().any(|m| backend.page_may_contain(page, &m.id)) {
                continue;
            }
            let offers = if page == 0
                && let Some(first) = initial.take()
            {
                first
            } else {
                backend.catalog_page(page)?.available
            };
            for a in offers {
                if wanted.contains(&Member {
                    publisher: a.publisher.clone(),
                    id: a.release.id.clone(),
                }) {
                    state.available.push(a);
                }
            }
        }
        // Follow membership even for an already installed child. It may have a
        // newer release on another page, so missing-only traversal is incorrect.
        let offers = state.offers()?;
        for key in &wanted {
            if let Some(summary) = offers.get(key).and_then(|o| o.release.summary.as_ref()) {
                next.extend(
                    summary
                        .members
                        .iter()
                        .filter(|m| !attempted.contains(*m) && !wanted.contains(*m))
                        .cloned(),
                );
            }
        }
        attempted.append(&mut wanted);
        if next.is_empty() {
            return Ok(state);
        }
        wanted = next;
    }
}

impl LibraryState {
    fn offers(&self) -> Result<BTreeMap<Member, &Available>> {
        let mut out = BTreeMap::<Member, &Available>::new();
        for a in &self.available {
            let key = Member {
                publisher: a.publisher.clone(),
                id: a.release.id.clone(),
            };
            if let Some(old) = out.get(&key) {
                if old.release.generation == a.release.generation && old.release != a.release {
                    return Err(Error::Conflict);
                }
                if old.release.generation >= a.release.generation {
                    continue;
                }
            }
            out.insert(key, a);
        }
        Ok(out)
    }
    pub fn search_catalog(&self, f: &Filter) -> Result<Vec<&Available>> {
        let q = f.query.trim().to_lowercase();
        let contains = |s: &str| s.to_lowercase().contains(&q);
        Ok(self
            .offers()?
            .into_values()
            .filter(|a| {
                let r = &a.release;
                let summary = r.summary.as_ref();
                (f.publisher.is_empty() || f.publisher == a.publisher)
                    && (f.source.is_empty()
                        || self.available.iter().any(|other| {
                            other.publisher == a.publisher
                                && other.source == f.source
                                && other.release == *r
                        }))
                    // Only the backend can resolve cross-page pack sizes.
                    && (!f.fits || summary.is_some_and(|s|s.kind=="pack") ||
                        (a.compatible && !a.blocked && a.required<=self.largest.unwrap_or(self.free).min(self.free.saturating_sub(self.queue.reserved))))
                    && (f.language.is_empty()
                        || summary.and_then(|s| s.provenance.language.as_ref())
                            == Some(&f.language))
                    && (f.kind.is_empty()
                        || summary
                            .is_some_and(|s| s.kind == f.kind || s.contents.contains(&f.kind)))
                    && (f.tag.is_empty() || summary.is_some_and(|s| s.tags.contains(&f.tag)))
                    && (f.subject.is_empty() || summary.is_some_and(|s| s.subjects.contains(&f.subject)))
                    && (f.geography.is_empty() || summary.is_some_and(|s| s.geography.contains(&f.geography)))
                    && (f.capability.is_empty()
                        || summary.is_some_and(|s| s.capabilities.contains(&f.capability)))
                    && (contains(&r.id)
                        || summary.is_some_and(|s| {
                            contains(&s.title)
                                || s.tags.iter().chain(&s.subjects).chain(&s.geography).any(|t| contains(t))
                                || s.description.as_deref().is_some_and(contains)
                                || s.creator.as_deref().is_some_and(contains)
                        }))
            })
            .collect())
    }
    pub fn find_release(&self, m: &Member) -> Result<&Release> {
        m.validate()?;
        self.offers()?
            .get(m)
            .map(|a| &a.release)
            .or_else(|| {
                self.installed
                    .iter()
                    .find(|i| i.publisher == m.publisher && i.release.id == m.id)
                    .map(|i| &i.release)
            })
            .ok_or(Error::NotFound)
    }
    pub fn plan(&self, roots: Vec<Member>) -> Result<Plan> {
        if roots.is_empty() {
            return Err(Error::Invalid);
        }
        let offers = self.offers()?;
        let installed: BTreeMap<_, _> = self
            .installed
            .iter()
            .map(|i| {
                (
                    Member {
                        publisher: i.publisher.clone(),
                        id: i.release.id.clone(),
                    },
                    &i.release,
                )
            })
            .collect();
        // Distinguish an edge back into the active path from a previously
        // completed subtree. The explicit stack also handles deep catalogues.
        let mut stack: Vec<_> = roots.into_iter().rev().map(|m| (m, false)).collect();
        let mut path = BTreeSet::new();
        let mut done = BTreeSet::new();
        let mut p = Plan::default();
        while let Some((m, exit)) = stack.pop() {
            if exit {
                path.remove(&m);
                done.insert(m);
                continue;
            }
            if done.contains(&m) {
                continue;
            }
            m.validate()?;
            if !path.insert(m.clone()) {
                return Err(Error::Conflict);
            }
            stack.push((m.clone(), true));
            let offer = offers.get(&m).copied();
            let old = installed.get(&m).copied();
            let r = match (old, offer.map(|a| &a.release)) {
                (Some(x), Some(y)) if x.generation == y.generation && x.sha256 != y.sha256 => {
                    return Err(Error::Conflict);
                }
                (Some(x), Some(y)) if x.generation > y.generation => x,
                (_, Some(y)) => y,
                (Some(x), None) => x,
                (None, None) => {
                    p.missing.push(m);
                    continue;
                }
            };
            if let Some(s) = &r.summary
                && s.kind == "pack"
            {
                stack.extend(s.members.iter().rev().cloned().map(|m| (m, false)));
                continue;
            }
            let ready = old.is_some_and(|x| x.sha256 == r.sha256 && x.generation == r.generation);
            let queued = self.queue.items.iter().find(|i| i.target.id == r.id);
            let (bytes, required, blocked) = if ready {
                (0, 0, false)
            } else {
                let a = offer.ok_or(Error::NotFound)?;
                if let Some(i) = queued {
                    (0, 0, i.target.check(&a.publisher, r).is_err())
                } else {
                    (
                        r.bytes
                            .checked_sub(a.staged.unwrap_or(0))
                            .ok_or(Error::Integrity)?,
                        a.required,
                        !a.compatible
                            || a.blocked
                            || a.required > self.largest.unwrap_or(self.free),
                    )
                }
            };
            p.download = p.download.checked_add(bytes).ok_or(Error::TooLarge)?;
            p.required = p.required.checked_add(required).ok_or(Error::TooLarge)?;
            p.leaves.push(Leaf {
                publisher: m.publisher,
                id: m.id,
                generation: r.generation,
                sha256: r.sha256.clone(),
                bytes,
                required,
                installed: ready,
                blocked,
            });
        }
        p.fits = p.required <= self.free.saturating_sub(self.queue.reserved)
            && p.missing.is_empty()
            && p.leaves.iter().all(|l| !l.blocked);
        Ok(p)
    }
}
