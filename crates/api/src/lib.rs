//! API слой для StalkDB

pub mod rest;
pub mod grpc;
pub mod websocket;
pub mod router;
pub mod sql;
pub mod sql_render;
pub mod correlation;
pub mod query_builder;
pub mod query_optimizer;
pub mod profiling;
pub mod query_cache;
pub mod parallel;
pub mod openapi;
pub mod filter_util;
pub mod consistency_backend;
pub mod engine_snapshot;

#[cfg(test)]
mod proptest_tests;

// Сгенерированные proto файлы
pub mod generated {
    pub mod stalkdb {
        include!("generated/stalkdb.rs");
    }
}

/// Re-export основных типов
pub use router::QueryRouter;
pub use rest::{RestApiState, create_router, ApiResponse};
pub use sql::{parse_sql, SqlStatement};
pub use query_cache::{QueryCache, CacheStrategy, CacheStats};
pub use parallel::{ParallelExecutor, ParallelConfig, ParallelStats};
pub use consistency_backend::EngineConsistencyBackend;
pub use engine_snapshot::EngineSnapshotBackend;


