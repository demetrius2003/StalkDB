//! Full-Text Search движок для StalkDB (BH-RS)

pub mod index;
pub mod search;
pub mod document;
pub mod error;
pub mod normalize;
pub mod phrase;
pub mod highlight;
pub mod harray;
pub mod boolean_query;

#[cfg(test)]
mod proptest_tests;

/// Re-export основных типов
pub use index::FullTextIndex;
pub use search::{SearchResult, SearchQuery};
pub use document::Document;
pub use error::{FullTextError, Result as FullTextResult};

