//! Read-only support for already signed catalogues and cached rollback floors.
//! New publishers sign all collections directly in index.json.
use crate::{Error, Index, Release, Result, Verified, decode, hex, sha256};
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
}
impl Verified {
    pub fn page(&self, position: usize, bytes: &[u8]) -> Result<Self> {
        let page = self.pages.get(position).ok_or(Error::NotFound)?;
        let mut next = self.clone();
        next.0.collections = page.parse(&self.publisher, bytes)?;
        next.0.pages.clear();
        Ok(next)
    }
    pub fn hydrate(mut self, mut read: impl FnMut(&Page) -> Result<Vec<u8>>) -> Result<Self> {
        for page in core::mem::take(&mut self.0.pages) {
            let rows = page.parse(&self.publisher, &read(&page)?)?;
            self.0.collections.extend(rows);
        }
        Ok(self)
    }
}
