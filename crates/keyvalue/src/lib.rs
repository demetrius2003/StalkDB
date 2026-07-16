//! Key-Value движок для StalkDB (LStor-RS)

pub mod store;
pub mod value;
pub mod table;
pub mod index;
pub mod btree;
pub mod error;
pub mod cache;
pub mod snapshot;

#[cfg(test)]
mod proptest_tests;

/// Re-export основных типов
pub use store::KeyValueStore;
pub use value::KeyValue;
pub use table::KeyValueTable;
pub use index::{HashIndex, ValueHashIndex};
pub use btree::{BTreeIndex, ValueBTreeIndex};
pub use error::{KeyValueError, Result as KeyValueResult};
pub use cache::{LRUCache, CacheStats};

