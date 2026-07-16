//! Ошибки для stalkdb-server

use thiserror::Error;

#[derive(Debug, Error)]
#[allow(dead_code)]
pub enum ServerError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("TLS error: {0}")]
    Tls(#[from] crate::tls::TlsError),
    #[error("Configuration error: {0}")]
    Config(String),
}

#[allow(dead_code)]
pub type Result<T> = std::result::Result<T, ServerError>;

