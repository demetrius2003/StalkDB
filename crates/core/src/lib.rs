//! StalkDB Core - Общее ядро мультимодальной СУБД
//!
//! Этот модуль содержит общие компоненты для всех движков хранения:
//! - Storage layer (WAL, Checkpoints, Snapshots)
//! - Transaction manager (ACID, MVCC)
//! - Security (authentication, authorization, encryption)
//! - Configuration
//! - Logging & Monitoring
//! - Utilities

pub mod error;
pub mod error_recovery;
pub mod data_integrity;
pub mod bug_tracking;
pub mod version;

pub use error::{StalkDBError, Result as CoreResult};
pub use error_recovery::{ErrorRecoveryManager, ErrorRecord, ErrorType, ErrorStats};
pub use data_integrity::{DataIntegrityManager, ChecksumAlgorithm, IntegrityCheckResult};
pub use bug_tracking::{BugTracker, Bug, BugSeverity, BugPriority, BugStatus, BugCategory, CreateBugRequest, BugUpdate, BugFilter, BugStatistics, BugFixPlanner, BugFixPlan, Sprint};
pub use version::{Version, VersionManager, VersionParseError, ReleaseInfo};
pub mod config;
pub mod storage;
pub mod wal;
pub mod snapshot;
pub mod engine_snapshot;
pub mod transaction;
pub mod mvcc;
pub mod lock_manager;
pub mod security;
pub mod rbac;
pub mod encryption;
pub mod logging;
pub mod health;
pub mod utils;
pub mod cross_model_transaction;
pub mod consistency;
pub mod isolation;
pub mod serialization;
pub mod audit;

#[cfg(test)]
mod proptest_tests;

/// Версия библиотеки
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
#[allow(clippy::const_is_empty)]
mod tests {
    use super::*;

    #[test]
    fn test_version() {
        assert!(!VERSION.is_empty(), "version must be set");
    }
}

