//! Главный сервер StalkDB

mod error;
mod runner;
mod tls;

use stalkdb_api::rest::{RestApiState, create_router};
use stalkdb_core::config::{load_with_env, DatabaseConfig, TlsConfig};
use stalkdb_keyvalue::KeyValueStore;
use stalkdb_relational::Database;
use std::sync::Arc;
use tokio::net::TcpListener;
use tracing::{info, warn};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    tracing_subscriber::fmt::init();

    let config = match load_with_env() {
        Ok(config) => config,
        Err(err) => {
            warn!("Failed to load config ({}), using defaults", err);
            DatabaseConfig::default()
        }
    };

    info!("Starting StalkDB server...");

    let relational_db = Arc::new(Database::new("default".to_string()));
    let keyvalue_store = Arc::new(KeyValueStore::new("default".to_string()));
    keyvalue_store.start_cleanup_task();

    let state = RestApiState::with_stores(relational_db, keyvalue_store);
    let app = create_router(state);

    if !config.network.rest_enabled {
        return Err("REST API is disabled in configuration (network.rest_enabled = false)".into());
    }

    let addr = runner::listen_addr(&config.network.rest_host, config.network.rest_port)?;
    let listener = TcpListener::bind(addr).await?;

    if tls_enabled(&config.network.tls) {
        let tls = config.network.tls.as_ref().expect("tls checked above");
        let cert_file = tls.cert_file.as_ref().expect("validated when TLS enabled");
        let key_file = tls.key_file.as_ref().expect("validated when TLS enabled");
        let chain_file = tls.chain_file.as_deref();

        info!("StalkDB server listening on {} (HTTPS/TLS)", addr);
        runner::serve_tls(listener, app, cert_file, key_file, chain_file).await?;
    } else {
        info!("StalkDB server listening on {} (HTTP)", addr);
        runner::serve_http(listener, app).await?;
    }

    Ok(())
}

fn tls_enabled(tls: &Option<TlsConfig>) -> bool {
    tls.as_ref().is_some_and(|t| t.enabled)
}
