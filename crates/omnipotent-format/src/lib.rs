//! Portable, typed resource collections (`no_std + alloc`).
//!
//! OMNIBIN v1 supports both a [`resources`] directory of native payloads and
//! the original [`v3`] article-search layout.
//!
//! [`model`] contains owned construction types. [`record`] is their one stored
//! representation: a self-contained buffer with a directly borrowed node array.
//! [`package`] defines resource identities and fixed-size passage locations.
//! [`bundle`] borrows article records and the search index from one flat file.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

pub mod bundle;
pub mod geo;
pub mod model;
pub mod package;
pub mod pmtiles;
pub mod record;
pub mod v3;
mod validation;

pub use model::*;
pub use record::{Record, RecordError, resources, stations};
pub use validation::{ModelError, ModelLimits};

/// Mounted OMNIBIN directory. A resource collection needs no search model,
/// dictionary, or passage table. Existing v1 files retain their native layout.
pub enum Collection<'a> {
    ArticleSearch(v3::Layout),
    Resources(resources::Directory<'a>),
}

impl<'a> Collection<'a> {
    /// Read the first page, then extend the buffer to this length before parsing.
    pub fn prefix_bytes(page: &[u8], total: u64) -> Result<usize, RecordError> {
        if Self::has_resources(page)? {
            resources::directory_bytes(page, total)
        } else {
            v3::Header::parse(page)?;
            if total < v3::HEADER_BYTES as u64 {
                return Err(RecordError::Truncated);
            }
            Ok(total.min(v3::DIRECTORY_PREFIX_BYTES as u64) as usize)
        }
    }

    fn has_resources(prefix: &[u8]) -> Result<bool, RecordError> {
        Ok(v3::page(prefix)?[v3::RESOURCE_FIELDS]
            .iter()
            .any(|&b| b != 0))
    }

    pub fn parse(prefix: &'a [u8], total: u64) -> Result<Self, RecordError> {
        if Self::has_resources(prefix)? {
            resources::Directory::parse(prefix, total).map(Self::Resources)
        } else {
            v3::Layout::parse(prefix, total).map(Self::ArticleSearch)
        }
    }
}
