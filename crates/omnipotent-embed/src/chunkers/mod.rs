pub mod article;
mod hybrid;
mod packing;
#[cfg(test)]
mod packing_tests;

pub use hybrid::{GroupedArticle, PassageGroup};
