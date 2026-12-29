//! Content-addressed catalogue pages. The signed root commits to the exact
//! ordered ranges, lengths and hashes. Servers need only static file hosting.
use crate::{Error, Index, MAX_INDEX, Release, Result, Verified, decode, hex, sha256};
use alloc::{format, string::String, vec::Vec};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Page {
    pub first: String,
    pub last: String,
    pub digest: String,
    pub bytes: usize,
}
impl Page {
    pub fn path(&self) -> String {
        format!("pages/{}.json", self.digest)
    }
    pub fn contains(&self, id: &str) -> bool {
        self.first.as_str() <= id && id <= self.last.as_str()
    }
    fn validate(&self) -> Result<()> {
        if !crate::valid_id(&self.first)
            || !crate::valid_id(&self.last)
            || self.first > self.last
            || self.bytes == 0
            || self.bytes > omnipotent_format::package::MAX_RECORD_BYTES
        {
            return Err(Error::Invalid);
        }
        decode::<32>(&self.digest)?;
        Ok(())
    }
    fn parse(&self, distributor: &str, bytes: &[u8]) -> Result<Vec<Release>> {
        self.validate()?;
        if bytes.len() != self.bytes || hex(&sha256(bytes)) != self.digest {
            return Err(Error::Integrity);
        }
        let rows: Vec<Release> = serde_json::from_slice(bytes).map_err(|_| Error::Invalid)?;
        if rows.first().map(|r| &r.id) != Some(&self.first)
            || rows.last().map(|r| &r.id) != Some(&self.last)
            || rows.windows(2).any(|w| {
                (&w[0].id, w[0].issuer(distributor)) >= (&w[1].id, w[1].issuer(distributor))
            })
        {
            return Err(Error::Invalid);
        }
        for row in &rows {
            row.authenticate(distributor)?;
            if row.format != "omnibin" {
                return Err(Error::Unsupported);
            }
        }
        Ok(rows)
    }
}
impl Index {
    pub(crate) fn validate_pages(&self) -> Result<()> {
        if !self.pages.is_empty() && !self.collections.is_empty() {
            return Err(Error::Invalid);
        }
        for p in &self.pages {
            p.validate()?;
        }
        if self.pages.windows(2).any(|w| w[0].last >= w[1].first) {
            return Err(Error::Conflict);
        }
        Ok(())
    }
    /// Keep a small catalogue inline. Use exact encoded sizes including the
    /// fixed-width Ed25519 signature rather than a collection count heuristic.
    pub fn paginate(&self, mut write: impl FnMut(&Page, &[u8]) -> Result<()>) -> Result<Index> {
        self.message()?;
        if !self.pages.is_empty() {
            return Err(Error::Invalid);
        }
        let mut root = self.clone();
        let fits = |i: &Index| -> Result<bool> {
            let envelope = crate::SignedIndex {
                index: i.clone(),
                signature: "0".repeat(128),
            };
            Ok(serde_json::to_vec(&envelope)
                .map_err(|_| Error::Invalid)?
                .len()
                <= MAX_INDEX)
        };
        if fits(&root)? {
            return Ok(root);
        }
        root.collections.clear();
        // The root has to fit the discovery buffer. Page bodies, unlike the
        // root, use the ordinary streaming object path. Grow their target only
        // when the range directory would overflow. Plan before invoking write:
        // a failed fit must not publish orphan pages or consume flash space.
        let rows = &self.collections;
        let mut groups = Vec::new();
        let mut start = 0;
        while start < rows.len() {
            let mut end = start + 1;
            while end < rows.len() && rows[end].id == rows[start].id {
                end += 1;
            }
            let bytes = serde_json::to_vec(&rows[start..end])
                .map_err(|_| Error::Invalid)?
                .len();
            if bytes > omnipotent_format::package::MAX_RECORD_BYTES {
                return Err(Error::TooLarge);
            }
            groups.push((end, bytes));
            start = end;
        }
        let mut target = MAX_INDEX;
        let mut ends = Vec::new();
        loop {
            ends.clear();
            root.pages.clear();
            let mut start = 0;
            let mut next = groups.iter().copied().peekable();
            while let Some((mut end, mut bytes)) = next.next() {
                // Adjacent arrays share one comma in place of their ][.
                while let Some(&(after, size)) = next.peek() {
                    if bytes + size - 1 > target {
                        break;
                    }
                    bytes += size - 1;
                    end = after;
                    next.next();
                }
                root.pages.push(Page {
                    first: rows[start].id.clone(),
                    last: rows[end - 1].id.clone(),
                    digest: "0".repeat(64),
                    bytes,
                });
                ends.push(end);
                start = end;
            }
            if fits(&root)? {
                break;
            }
            let limit = omnipotent_format::package::MAX_RECORD_BYTES;
            if target == limit {
                return Err(Error::TooLarge);
            }
            target = (target * 2).min(limit);
        }
        root.validate_pages()?;
        let mut start = 0;
        for (page, end) in root.pages.iter_mut().zip(ends) {
            let data = serde_json::to_vec(&rows[start..end]).map_err(|_| Error::Invalid)?;
            page.digest = hex(&sha256(&data));
            page.parse(&self.publisher, &data)?;
            write(page, &data)?;
            start = end;
        }
        Ok(root)
    }
}
impl Verified {
    /// Materialise only the requested range on flash devices. The root is
    /// retained separately in Watch so page switches never alter rollback state.
    pub fn page(&self, position: usize, bytes: &[u8]) -> Result<Self> {
        let page = self.pages.get(position).ok_or(Error::NotFound)?;
        let mut next = self.clone();
        next.0.collections = page.parse(&self.publisher, bytes)?;
        next.0.pages.clear();
        Ok(next)
    }
    /// Filesystem-backed clients can assemble a snapshot from immutable cached
    /// pages. A missing/corrupt range fails the entire snapshot, not just a row.
    pub fn hydrate(mut self, mut read: impl FnMut(&Page) -> Result<Vec<u8>>) -> Result<Self> {
        for page in core::mem::take(&mut self.0.pages) {
            let rows = page.parse(&self.0.publisher, &read(&page)?)?;
            self.0.collections.extend(rows);
        }
        Ok(self)
    }
}
