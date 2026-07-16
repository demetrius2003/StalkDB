//! HTTP/TLS runners for StalkDB server.

use axum::Router;
use std::net::SocketAddr;
use std::sync::Arc;
use tokio::net::TcpListener;
use tracing::warn;

use crate::tls;

/// Запустить plain HTTP (Axum `serve`).
pub async fn serve_http(listener: TcpListener, app: Router) -> Result<(), Box<dyn std::error::Error>> {
    axum::serve(listener, app).await?;
    Ok(())
}

/// Запустить HTTPS: TLS termination в процессе сервера, затем HTTP/1.1 через Hyper.
pub async fn serve_tls(
    listener: TcpListener,
    app: Router,
    cert_file: &std::path::Path,
    key_file: &std::path::Path,
    chain_file: Option<&std::path::Path>,
) -> Result<(), Box<dyn std::error::Error>> {
    let tls_config = if let Some(chain) = chain_file {
        tls::load_tls_config_with_chain(cert_file, chain, key_file)?
    } else {
        tls::load_tls_config(cert_file, key_file)?
    };

    let tls_config = Arc::new(tls_config);
    let tls_acceptor = tokio_rustls::TlsAcceptor::from(tls_config);

    loop {
        let (stream, peer_addr) = match listener.accept().await {
            Ok(conn) => conn,
            Err(e) => {
                warn!("Failed to accept connection: {}", e);
                continue;
            }
        };

        let acceptor = tls_acceptor.clone();
        let app = app.clone();

        tokio::spawn(async move {
            match acceptor.accept(stream).await {
                Ok(tls_stream) => {
                    use hyper::server::conn::http1;
                    use hyper_util::rt::TokioIo;
                    use hyper_util::service::TowerToHyperService;

                    let io = TokioIo::new(tls_stream);
                    let hyper_service = TowerToHyperService::new(app);

                    if let Err(err) = http1::Builder::new()
                        .serve_connection(io, hyper_service)
                        .await
                    {
                        warn!("Error serving TLS connection from {}: {}", peer_addr, err);
                    }
                }
                Err(e) => {
                    warn!("TLS handshake failed for {}: {}", peer_addr, e);
                }
            }
        });
    }
}

/// Построить bind address из host/port конфигурации.
pub fn listen_addr(host: &str, port: u16) -> Result<SocketAddr, Box<dyn std::error::Error>> {
    Ok(format!("{host}:{port}").parse()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use rcgen::{CertificateParams, KeyPair, SanType};
    use rustls::{Certificate, ClientConfig, RootCertStore, ServerName};
    use std::io::BufReader;
    use std::sync::Arc;
    use stalkdb_api::rest::{create_router, RestApiState};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpStream;

    fn write_generated_tls_files(
        dir: &std::path::Path,
    ) -> (std::path::PathBuf, std::path::PathBuf, String) {
        let key_pair = KeyPair::generate().unwrap();
        let mut params = CertificateParams::new(vec!["localhost".to_string()]).unwrap();
        params
            .distinguished_name
            .push(rcgen::DnType::CommonName, "stalkdb-test");
        params
            .subject_alt_names
            .push(SanType::DnsName("localhost".try_into().unwrap()));
        let cert = params.self_signed(&key_pair).unwrap();
        let cert_pem = cert.pem();

        let cert_path = dir.join("cert.pem");
        let key_path = dir.join("key.pem");
        std::fs::write(&cert_path, &cert_pem).unwrap();
        std::fs::write(&key_path, key_pair.serialize_pem()).unwrap();
        (cert_path, key_path, cert_pem)
    }

    fn client_config_trusting(cert_pem: &str) -> ClientConfig {
        let mut root_store = RootCertStore::empty();
        let certs = rustls_pemfile::certs(&mut BufReader::new(cert_pem.as_bytes()))
            .unwrap()
            .into_iter()
            .map(Certificate)
            .collect::<Vec<_>>();
        root_store.add(&certs[0]).unwrap();
        ClientConfig::builder()
            .with_safe_defaults()
            .with_root_certificates(root_store)
            .with_no_client_auth()
    }

    #[tokio::test]
    async fn test_serve_tls_handshake_and_health() {
        let dir = std::env::temp_dir().join("stalkdb_tls_runner_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (cert_path, key_path, cert_pem) = write_generated_tls_files(&dir);

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let app = create_router(RestApiState::new());
        let cert = cert_path.clone();
        let key = key_path.clone();
        tokio::spawn(async move {
            let _ = serve_tls(listener, app, &cert, &key, None).await;
        });

        tokio::time::sleep(std::time::Duration::from_millis(50)).await;

        let connector =
            tokio_rustls::TlsConnector::from(Arc::new(client_config_trusting(&cert_pem)));
        let stream = TcpStream::connect(addr).await.expect("TCP connect");
        let server_name = ServerName::try_from("localhost").unwrap();
        let mut tls_stream = connector
            .connect(server_name, stream)
            .await
            .expect("TLS handshake");

        let request = "GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n";
        tls_stream.write_all(request.as_bytes()).await.unwrap();

        let mut response = Vec::new();
        tls_stream.read_to_end(&mut response).await.unwrap();
        let body = String::from_utf8_lossy(&response);
        assert!(body.contains("200"), "expected HTTP 200, got: {body}");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
