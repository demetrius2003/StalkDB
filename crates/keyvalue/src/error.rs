//! Обработка ошибок для Key-Value движка

use thiserror::Error;

#[derive(Error, Debug)]
pub enum KeyValueError {
    #[error("Key not found: {0}")]
    KeyNotFound(String),
    
    #[error("Table not found: {0}")]
    TableNotFound(String),
    
    #[error("Table already exists: {0}")]
    TableExists(String),
    
    #[error("Invalid value type: {0}")]
    InvalidValueType(String),
    
    #[error("TTL expired for key: {0}")]
    TTLExpired(String),
    
    #[error("Storage error: {0}")]
    Storage(String),
}

pub type Result<T> = std::result::Result<T, KeyValueError>;

