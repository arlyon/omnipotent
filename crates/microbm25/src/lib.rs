//! Positional BM25 on immutable segments. No allocator, executor or filesystem.
//! The caller supplies either a mapped segment or a bounded range reader.
#![no_std]
#![forbid(unsafe_code)]

mod query;
mod semantics;
pub use query::Query;

pub const MAGIC: &[u8; 8] = b"OMNILEX1";
pub const HEADER: usize = 24;
pub const ENTRY: usize = 28;
pub const MAX_TERMS: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Incompatible,
    Budget,
    Io,
}
impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "lexical: {self:?}")
    }
}
impl core::error::Error for Error {}
pub type Result<T> = core::result::Result<T, Error>;

/// Preserve punctuation within identifiers, including ESP32-S31, C# and C++.
pub fn tokens(text: &str) -> impl Iterator<Item = &str> {
    // Keep combining marks attached (for example Hindi vowel signs and Arabic
    // diacritics); numeric characters outside XID_Continue are also searchable.
    text.split(|c: char| {
        !unicode_ident::is_xid_continue(c) && !c.is_numeric() && !matches!(c, '-' | '.' | '+' | '#')
    })
    .map(|s| s.trim_matches(['-', '_', '.']))
    .filter(|s| s.chars().any(char::is_alphanumeric))
}

pub fn normalize(word: &str) -> impl Iterator<Item = char> + '_ {
    word.chars().flat_map(char::to_lowercase)
}

pub fn title_key(title: &str) -> impl Iterator<Item = char> + '_ {
    title
        .split_whitespace()
        .enumerate()
        .flat_map(|(i, w)| core::iter::once(if i == 0 { '\0' } else { ' ' }).chain(normalize(w)))
}

mod segment;
pub use segment::{Document, Hit, ReadAt, Segment, ranked, retain, search, search_in};
