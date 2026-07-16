//! Реляционный движок для StalkDB (TJ7-RS)

pub mod database;
pub mod table;
pub mod row;

#[cfg(test)]
mod proptest_tests;
pub mod column;
pub mod query;
pub mod filter;
pub mod error;
pub mod join;
pub mod aggregate;
pub mod sort;
pub mod set_ops;
pub mod index;
pub mod optimizer;
pub mod subquery;
pub mod window;
pub mod snapshot;

/// Re-export основных типов
pub use database::Database;
pub use table::{Table, TableSchema};
pub use row::{Row, Value, RowId};
pub use column::{Column, DataType};
pub use query::{Query, QueryResult, QueryType, Condition};
pub use filter::Filter;
pub use error::{RelationalError, Result as RelationalResult};

