//! Обработка ошибок для реляционного движка

use thiserror::Error;

#[derive(Error, Debug)]
pub enum RelationalError {
    #[error("Table not found: {0}")]
    TableNotFound(String),
    
    #[error("Table already exists: {0}")]
    TableExists(String),
    
    #[error("Column not found: {0}")]
    ColumnNotFound(String),
    
    #[error("Invalid data type: {0}")]
    InvalidDataType(String),
    
    #[error("Constraint violation: {0}")]
    ConstraintViolation(String),
    
    #[error("Query error: {0}")]
    Query(String),
    
    #[error("Invalid operation: {0}")]
    InvalidOperation(String),
    
    #[error("Invalid query: {0}")]
    InvalidQuery(String),
}

pub type Result<T> = std::result::Result<T, RelationalError>;

