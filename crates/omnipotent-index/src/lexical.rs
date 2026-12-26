//! Record conversion and document-level fusion belong to the application.
extern crate alloc;
use alloc::{string::String, vec::Vec};
pub use microbm25::{Document, Error, Hit, Query, Segment, search};
use microbm25::{ENTRY, HEADER, MAGIC, Result, normalize, ranked, retain, title_key, tokens};

mod builder;
mod fusion;
pub use builder::Builder;
pub use fusion::hybrid;
