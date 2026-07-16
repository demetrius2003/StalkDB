//! TLS поддержка для StalkDB сервера

use rustls::{Certificate, PrivateKey, ServerConfig};
use rustls_pemfile::pkcs8_private_keys;
use std::fs::File;
use std::io::{BufReader, Error as IoError};
use std::path::Path;

/// Ошибки TLS
#[derive(Debug, thiserror::Error)]
pub enum TlsError {
    #[error("IO error: {0}")]
    Io(#[from] IoError),
    #[error("Failed to load certificate: {0}")]
    CertificateLoad(String),
    #[error("Failed to load private key: {0}")]
    KeyLoad(String),
    #[error("No certificates found")]
    NoCertificates,
    #[error("No private keys found")]
    NoPrivateKeys,
    #[error("Failed to create TLS config: {0}")]
    ConfigCreation(String),
}

fn load_cert_chain(reader: &mut BufReader<File>) -> Result<Vec<Certificate>, TlsError> {
    let der_certs = rustls_pemfile::certs(reader)
        .map_err(|e| TlsError::CertificateLoad(format!("Failed to parse certificates: {}", e)))?;
    Ok(der_certs.into_iter().map(Certificate).collect())
}

fn load_private_key(reader: &mut BufReader<File>) -> Result<PrivateKey, TlsError> {
    let mut keys = pkcs8_private_keys(reader)
        .map_err(|e| TlsError::KeyLoad(format!("Failed to parse private keys: {}", e)))?
        .into_iter()
        .map(PrivateKey)
        .collect::<Vec<_>>();

    if keys.is_empty() {
        return Err(TlsError::NoPrivateKeys);
    }

    Ok(keys.remove(0))
}

/// Загрузить TLS конфигурацию из файлов
pub fn load_tls_config(
    cert_file: impl AsRef<Path>,
    key_file: impl AsRef<Path>,
) -> Result<ServerConfig, TlsError> {
    let cert_file = File::open(cert_file.as_ref())
        .map_err(|e| TlsError::CertificateLoad(format!("Failed to open cert file: {}", e)))?;
    let mut cert_reader = BufReader::new(cert_file);

    let cert_chain = load_cert_chain(&mut cert_reader)?;
    if cert_chain.is_empty() {
        return Err(TlsError::NoCertificates);
    }

    let key_file = File::open(key_file.as_ref())
        .map_err(|e| TlsError::KeyLoad(format!("Failed to open key file: {}", e)))?;
    let mut key_reader = BufReader::new(key_file);
    let key = load_private_key(&mut key_reader)?;

    ServerConfig::builder()
        .with_safe_defaults()
        .with_no_client_auth()
        .with_single_cert(cert_chain, key)
        .map_err(|e| TlsError::ConfigCreation(format!("Failed to create TLS config: {}", e)))
}

/// Загрузить TLS конфигурацию с цепочкой сертификатов
pub fn load_tls_config_with_chain(
    cert_file: impl AsRef<Path>,
    chain_file: impl AsRef<Path>,
    key_file: impl AsRef<Path>,
) -> Result<ServerConfig, TlsError> {
    let cert_file = File::open(cert_file.as_ref())
        .map_err(|e| TlsError::CertificateLoad(format!("Failed to open cert file: {}", e)))?;
    let mut cert_reader = BufReader::new(cert_file);

    let mut cert_chain = load_cert_chain(&mut cert_reader)?;
    if cert_chain.is_empty() {
        return Err(TlsError::NoCertificates);
    }

    let chain_file = File::open(chain_file.as_ref())
        .map_err(|e| TlsError::CertificateLoad(format!("Failed to open chain file: {}", e)))?;
    let mut chain_reader = BufReader::new(chain_file);
    cert_chain.extend(load_cert_chain(&mut chain_reader)?);

    let key_file = File::open(key_file.as_ref())
        .map_err(|e| TlsError::KeyLoad(format!("Failed to open key file: {}", e)))?;
    let mut key_reader = BufReader::new(key_file);
    let key = load_private_key(&mut key_reader)?;

    ServerConfig::builder()
        .with_safe_defaults()
        .with_no_client_auth()
        .with_single_cert(cert_chain, key)
        .map_err(|e| TlsError::ConfigCreation(format!("Failed to create TLS config: {}", e)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcgen::{CertificateParams, KeyPair, SanType};

    fn write_generated_tls_files(
        dir: &std::path::Path,
    ) -> (std::path::PathBuf, std::path::PathBuf) {
        let key_pair = KeyPair::generate().unwrap();
        let mut params = CertificateParams::new(vec!["localhost".to_string()]).unwrap();
        params
            .distinguished_name
            .push(rcgen::DnType::CommonName, "stalkdb-test");
        params
            .subject_alt_names
            .push(SanType::DnsName("localhost".try_into().unwrap()));
        let cert = params.self_signed(&key_pair).unwrap();

        let cert_path = dir.join("cert.pem");
        let key_path = dir.join("key.pem");
        std::fs::write(&cert_path, cert.pem()).unwrap();
        std::fs::write(&key_path, key_pair.serialize_pem()).unwrap();
        (cert_path, key_path)
    }

    #[test]
    fn test_load_tls_config_generated_pem() {
        let dir = std::env::temp_dir().join("stalkdb_tls_load_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let (cert_path, key_path) = write_generated_tls_files(&dir);
        load_tls_config(&cert_path, &key_path).expect("valid generated PEM");

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_load_tls_config_rejects_missing_key() {
        let dir = std::env::temp_dir().join("stalkdb_tls_missing_key");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (cert_path, _) = write_generated_tls_files(&dir);
        let missing_key = dir.join("missing.key");

        assert!(load_tls_config(&cert_path, &missing_key).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
