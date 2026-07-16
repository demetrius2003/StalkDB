//! Обработка ошибок для Full-Text движка

use thiserror::Error;

#[derive(Error, Debug)]
pub enum FullTextError {
    #[error("Index not found: {0}")]
    IndexNotFound(String),
    
    #[error("Index already exists: {0}")]
    IndexExists(String),
    
    #[error("Document not found: {0}")]
    DocumentNotFound(String),
    
    #[error("Query error: {0}")]
    Query(String),
    
    #[error("Invalid query: {0}")]
    InvalidQuery(String),
    
    #[error("Storage error: {0}")]
    Storage(String),
    
    #[error("Parsing error: {0}")]
    Parsing(String),
}

pub type Result<T> = std::result::Result<T, FullTextError>;

