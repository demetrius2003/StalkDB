//! gRPC API для StalkDB

use tonic;
use stalkdb_relational::Database;
use stalkdb_keyvalue::KeyValueStore;
use stalkdb_fulltext::FullTextIndex;
use stalkdb_core::transaction::TransactionManager;
use std::sync::Arc;
use std::collections::HashMap;
use tokio::sync::RwLock;

pub mod services;

/// Состояние gRPC сервера
#[derive(Clone)]
pub struct GrpcState {
    pub relational_db: Arc<Database>,
    pub keyvalue_store: Arc<KeyValueStore>,
    pub fulltext_indexes: Arc<RwLock<HashMap<String, Arc<FullTextIndex>>>>,
    pub transaction_manager: Arc<TransactionManager>,
}

impl GrpcState {
    pub fn new(
        relational_db: Arc<Database>,
        keyvalue_store: Arc<KeyValueStore>,
    ) -> Self {
        Self {
            relational_db,
            keyvalue_store,
            fulltext_indexes: Arc::new(RwLock::new(HashMap::new())),
            transaction_manager: Arc::new(TransactionManager::new()),
        }
    }

    /// Собрать `RestApiState` с теми же хранилищами (для `QueryRouter`).
    pub fn rest_state(&self) -> crate::rest::RestApiState {
        crate::rest::RestApiState::with_all_stores(
            self.relational_db.clone(),
            self.keyvalue_store.clone(),
            self.fulltext_indexes.clone(),
        )
    }
}

/// Создать и запустить gRPC сервер
pub async fn create_grpc_server(
    state: GrpcState,
    addr: std::net::SocketAddr,
) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    use services::{RelationalServiceImpl, KeyValueServiceImpl, FullTextServiceImpl, TransactionServiceImpl};
    use crate::generated::stalkdb::{
        relational_service_server::RelationalServiceServer,
        key_value_service_server::KeyValueServiceServer,
        full_text_service_server::FullTextServiceServer,
        transaction_service_server::TransactionServiceServer,
    };
    
    let relational_service = RelationalServiceServer::new(RelationalServiceImpl::new(state.clone()));
    let kv_service = KeyValueServiceServer::new(KeyValueServiceImpl::new(state.clone()));
    let ft_service = FullTextServiceServer::new(FullTextServiceImpl::new(state.clone()));
    let tx_service = TransactionServiceServer::new(TransactionServiceImpl::new(state));
    
    use tokio_stream::wrappers::TcpListenerStream;
    use tokio::net::TcpListener;
    
    let listener = TcpListener::bind(addr).await?;
    let incoming = TcpListenerStream::new(listener);
    
    // Настройка gRPC сервера с поддержкой compression
    // Compression включается автоматически через tonic, если клиент поддерживает
    tonic::transport::Server::builder()
        .add_service(relational_service)
        .add_service(kv_service)
        .add_service(ft_service)
        .add_service(tx_service)
        .serve_with_incoming(incoming)
        .await?;
    
    Ok(())
}
