//! Обработка ошибок для StalkDB Core

use thiserror::Error;

/// Основные ошибки StalkDB
#[derive(Error, Debug)]
pub enum StalkDBError {
    #[error("Storage error: {0}")]
    Storage(String),

    #[error("Transaction error: {0}")]
    Transaction(String),
    
    #[error("Lock error: {0}")]
    Lock(String),

    #[error("Security error: {0}")]
    Security(String),

    #[error("Configuration error: {0}")]
    Configuration(String),

    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),

    #[error("Serialization error: {0}")]
    Serialization(String),

    #[error("Invalid argument: {0}")]
    InvalidArgument(String),

    #[error("Parse error: {0}")]
    ParseError(String),

    #[error("Execution error: {0}")]
    ExecutionError(String),

    #[error("Not found: {0}")]
    NotFound(String),

    #[error("Timeout: {0}")]
    Timeout(String),

    #[error("Data corruption: {0}")]
    DataCorruption(String),
}

/// Результат операций StalkDB
pub type Result<T> = std::result::Result<T, StalkDBError>;

