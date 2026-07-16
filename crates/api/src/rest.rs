//! REST API для StalkDB

use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    response::Json,
    routing::{get, post},
    Router,
};
use crate::websocket::websocket_handler;
use crate::websocket::{broadcast_data_change, NotificationChannel};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use stalkdb_relational::{Database, TableSchema, Column, DataType, Value, Filter};
use stalkdb_keyvalue::{KeyValueStore, KeyValue};
use stalkdb_fulltext::{FullTextIndex, Document, search::search, SearchQuery};
use stalkdb_core::transaction::{TransactionManager, IsolationLevel};
use stalkdb_core::health::{HealthManager, SystemHealth, HealthStatus};
use stalkdb_core::logging::Metrics;
use stalkdb_core::VERSION;
use crate::router::{QueryRouter, Query as RouterQuery, QueryType};
use crate::filter_util::parse_table_filter;
use crate::profiling::{Bottleneck, CriticalPath, PerformanceMetric, ProfilingStats};
use utoipa::ToSchema;

// OpenAPI schema references (used by #[utoipa::path] attributes below)
#[allow(dead_code)]
type _OpenApiProfilingTypes = (
    PerformanceMetric,
    ProfilingStats,
    Bottleneck,
    CriticalPath,
);

/// Состояние REST API сервера
#[derive(Clone)]
pub struct RestApiState {
    pub relational_db: Arc<Database>,
    pub keyvalue_store: Arc<KeyValueStore>,
    pub fulltext_indexes: Arc<RwLock<HashMap<String, Arc<FullTextIndex>>>>,
    pub transaction_manager: Arc<TransactionManager>,
    pub health_manager: Arc<HealthManager>,
    pub metrics: Arc<Metrics>,
    /// Query Router (опционально, создаётся при необходимости)
    pub query_router: Option<Arc<QueryRouter>>,
    /// Глобальный канал WebSocket-уведомлений (insert/update/delete)
    pub ws_notifications: Option<NotificationChannel>,
}

impl Default for RestApiState {
    fn default() -> Self {
        Self::new()
    }
}

impl RestApiState {
    pub fn new() -> Self {
        let health_manager = Arc::new(HealthManager::new(VERSION.to_string()));
        let metrics = Arc::new(Metrics::new());
        let state = Self {
            relational_db: Arc::new(Database::new("default".to_string())),
            keyvalue_store: Arc::new(KeyValueStore::new("default".to_string())),
            fulltext_indexes: Arc::new(RwLock::new(HashMap::new())),
            transaction_manager: Arc::new(TransactionManager::new()),
            health_manager,
            metrics,
            query_router: None,
            ws_notifications: Some(crate::websocket::create_notification_channel()),
        };
        let query_router = Arc::new(QueryRouter::new(state.clone()));
        Self {
            query_router: Some(query_router),
            ..state
        }
    }

    pub fn with_database(db: Arc<Database>) -> Self {
        let health_manager = Arc::new(HealthManager::new(VERSION.to_string()));
        let metrics = Arc::new(Metrics::new());
        let state = Self {
            relational_db: db,
            keyvalue_store: Arc::new(KeyValueStore::new("default".to_string())),
            fulltext_indexes: Arc::new(RwLock::new(HashMap::new())),
            transaction_manager: Arc::new(TransactionManager::new()),
            health_manager,
            metrics,
            query_router: None,
            ws_notifications: Some(crate::websocket::create_notification_channel()),
        };
        let query_router = Arc::new(QueryRouter::new(state.clone()));
        Self {
            query_router: Some(query_router),
            ..state
        }
    }

    pub fn with_stores(relational_db: Arc<Database>, keyvalue_store: Arc<KeyValueStore>) -> Self {
        Self::with_all_stores(
            relational_db,
            keyvalue_store,
            Arc::new(RwLock::new(HashMap::new())),
        )
    }

    pub fn with_all_stores(
        relational_db: Arc<Database>,
        keyvalue_store: Arc<KeyValueStore>,
        fulltext_indexes: Arc<RwLock<HashMap<String, Arc<FullTextIndex>>>>,
    ) -> Self {
        let health_manager = Arc::new(HealthManager::new(VERSION.to_string()));
        let metrics = Arc::new(Metrics::new());
        let state = Self {
            relational_db,
            keyvalue_store,
            fulltext_indexes,
            transaction_manager: Arc::new(TransactionManager::new()),
            health_manager,
            metrics,
            query_router: None,
            ws_notifications: Some(crate::websocket::create_notification_channel()),
        };
        let query_router = Arc::new(QueryRouter::new(state.clone()));
        Self {
            query_router: Some(query_router),
            ..state
        }
    }
}

/// Ответ API
#[derive(Debug, Serialize, ToSchema)]
pub struct ApiResponse<T> {
    /// Успешность операции
    pub success: bool,
    /// Данные ответа (если успешно)
    pub data: Option<T>,
    /// Сообщение об ошибке (если неуспешно)
    pub error: Option<String>,
}

impl<T> ApiResponse<T> {
    pub fn success(data: T) -> Self {
        Self {
            success: true,
            data: Some(data),
            error: None,
        }
    }

    pub fn error(message: String) -> Self {
        Self {
            success: false,
            data: None,
            error: Some(message),
        }
    }
}

/// Начать новую транзакцию
/// POST /api/v1/transactions
#[derive(Debug, Deserialize)]
pub(crate) struct BeginTransactionRequest {
    isolation_level: Option<String>,
}

#[derive(Debug, Serialize)]
pub(crate) struct TransactionResponse {
    transaction_id: u64,
    isolation_level: String,
    status: String,
}

pub(crate) async fn begin_transaction(
    State(state): State<RestApiState>,
    Json(request): Json<BeginTransactionRequest>,
) -> Result<Json<ApiResponse<TransactionResponse>>, StatusCode> {
    let isolation_level = match request.isolation_level.as_deref() {
        Some("read_uncommitted") => IsolationLevel::ReadUncommitted,
        Some("read_committed") => IsolationLevel::ReadCommitted,
        Some("repeatable_read") => IsolationLevel::RepeatableRead,
        Some("serializable") => IsolationLevel::Serializable,
        _ => IsolationLevel::ReadCommitted, // По умолчанию
    };

    match state.transaction_manager.begin(isolation_level) {
        Ok(transaction_id) => {
            let response = TransactionResponse {
                transaction_id,
                isolation_level: format!("{:?}", isolation_level),
                status: "active".to_string(),
            };
            Ok(Json(ApiResponse::success(response)))
        }
        Err(e) => {
            Ok(Json(ApiResponse::error(format!("Failed to begin transaction: {}", e))))
        }
    }
}

/// Зафиксировать транзакцию
/// POST /api/v1/transactions/:id/commit
pub(crate) async fn commit_transaction(
    State(state): State<RestApiState>,
    Path(id): Path<u64>,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    match state.transaction_manager.commit(id) {
        Ok(_changes) => {
            let response = serde_json::json!({
                "transaction_id": id,
                "status": "committed"
            });
            Ok(Json(ApiResponse::success(response)))
        }
        Err(e) => {
            Ok(Json(ApiResponse::error(format!("Failed to commit transaction: {}", e))))
        }
    }
}

/// Откатить транзакцию
/// POST /api/v1/transactions/:id/rollback
pub(crate) async fn rollback_transaction(
    State(state): State<RestApiState>,
    Path(id): Path<u64>,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    match state.transaction_manager.rollback(id) {
        Ok(_) => {
            let response = serde_json::json!({
                "transaction_id": id,
                "status": "rolled_back"
            });
            Ok(Json(ApiResponse::success(response)))
        }
        Err(e) => {
            Ok(Json(ApiResponse::error(format!("Failed to rollback transaction: {}", e))))
        }
    }
}

/// Prometheus metrics endpoint
pub(crate) async fn metrics_endpoint(
    State(state): State<RestApiState>,
) -> String {
    // Собираем дополнительные метрики из состояния системы
    let metrics = &state.metrics;
    
    // Метрики транзакций
    let active_transactions = state.transaction_manager.active_transactions_count();
    metrics.set_gauge("stalkdb_transactions_active", active_transactions as u64);
    
    // Метрики таблиц
    let table_count = state.relational_db.list_tables()
        .map(|t| t.len() as u64)
        .unwrap_or(0);
    metrics.set_gauge("stalkdb_tables_count", table_count);
    
    // Метрики fulltext индексов
    let indexes = state.fulltext_indexes.read().await;
    let index_count = indexes.len() as u64;
    drop(indexes);
    metrics.set_gauge("stalkdb_fulltext_indexes_count", index_count);
    
    // Экспортируем метрики в Prometheus формате
    let mut output = metrics.export_prometheus();
    
    // Добавляем системные метрики
    output.push_str("# TYPE stalkdb_info gauge\n");
    output.push_str(&format!("stalkdb_info{{version=\"{}\"}} 1\n", VERSION));
    
    output
}

/// Получить метрики профилирования
#[utoipa::path(
    get,
    path = "/api/v1/profiling/metrics",
    tag = "profiling",
    responses(
        (status = 200, description = "Список всех метрик профилирования", body = Vec<PerformanceMetric>),
    )
)]
pub(crate) async fn profiling_metrics(
    State(state): State<RestApiState>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    use crate::profiling::Profiler;
    
    let profiler = state.query_router
        .as_ref()
        .map(|r| r.get_profiler())
        .unwrap_or_else(|| Arc::new(Profiler::new(false)));
    
    let metrics = profiler.get_all_metrics().await;
    Ok(Json(serde_json::to_value(metrics).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?))
}

/// Получить узкие места
#[utoipa::path(
    get,
    path = "/api/v1/profiling/bottlenecks",
    tag = "profiling",
    params(
        ("threshold" = Option<u64>, Query, description = "Порог в миллисекундах (по умолчанию 10)"),
    ),
    responses(
        (status = 200, description = "Список узких мест", body = Vec<Bottleneck>),
    )
)]
pub(crate) async fn profiling_bottlenecks(
    State(state): State<RestApiState>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    use crate::profiling::Profiler;
    
    let profiler = state.query_router
        .as_ref()
        .map(|r| r.get_profiler())
        .unwrap_or_else(|| Arc::new(Profiler::new(false)));
    
    let threshold = params.get("threshold")
        .and_then(|v| v.parse::<u64>().ok())
        .unwrap_or(10);
    
    let bottlenecks = profiler.identify_bottlenecks(threshold).await;
    Ok(Json(serde_json::to_value(bottlenecks).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?))
}

/// Получить топ-N операций
#[utoipa::path(
    get,
    path = "/api/v1/profiling/top",
    tag = "profiling",
    params(
        ("n" = Option<usize>, Query, description = "Количество операций (по умолчанию 10)"),
    ),
    responses(
        (status = 200, description = "Топ операций", body = Vec<PerformanceMetric>),
    )
)]
pub(crate) async fn profiling_top(
    State(state): State<RestApiState>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    use crate::profiling::Profiler;
    
    let profiler = state.query_router
        .as_ref()
        .map(|r| r.get_profiler())
        .unwrap_or_else(|| Arc::new(Profiler::new(false)));
    
    let n = params.get("n")
        .and_then(|v| v.parse::<usize>().ok())
        .unwrap_or(10);
    
    let top = profiler.get_top_operations(n).await;
    Ok(Json(serde_json::to_value(top).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?))
}

/// Получить критичные пути
#[utoipa::path(
    get,
    path = "/api/v1/profiling/critical-paths",
    tag = "profiling",
    responses(
        (status = 200, description = "Критичные пути", body = Vec<CriticalPath>),
    )
)]
pub(crate) async fn profiling_critical_paths(
    State(state): State<RestApiState>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    use crate::profiling::Profiler;
    
    let profiler = state.query_router
        .as_ref()
        .map(|r| r.get_profiler())
        .unwrap_or_else(|| Arc::new(Profiler::new(false)));
    
    let paths = profiler.get_critical_paths().await;
    Ok(Json(serde_json::to_value(paths).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?))
}

/// Получить статистику профилирования
#[utoipa::path(
    get,
    path = "/api/v1/profiling/stats",
    tag = "profiling",
    responses(
        (status = 200, description = "Статистика профилирования", body = ProfilingStats),
    )
)]
pub(crate) async fn profiling_stats(
    State(state): State<RestApiState>,
) -> Result<Json<serde_json::Value>, StatusCode> {
    use crate::profiling::Profiler;
    
    let profiler = state.query_router
        .as_ref()
        .map(|r| r.get_profiler())
        .unwrap_or_else(|| Arc::new(Profiler::new(false)));
    
    let stats = profiler.get_stats().await;
    Ok(Json(serde_json::to_value(stats).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?))
}

/// Создать REST API router
pub fn create_router(state: RestApiState) -> Router {
    use utoipa::OpenApi;
    use utoipa_swagger_ui::SwaggerUi;
    use crate::openapi::ApiDoc;
    
    let openapi = ApiDoc::openapi();
    
    Router::new()
        .merge(SwaggerUi::new("/swagger-ui").url("/api-doc/openapi.json", openapi))
        .route("/health", get(health_check))
        .route("/metrics", get(metrics_endpoint))
        .route("/api/v1/tables", get(list_tables).post(create_table))
        .route("/api/v1/tables/:name", get(get_table).delete(delete_table))
        .route("/api/v1/tables/:name/rows", get(query_rows).post(insert_rows))
        .route("/api/v1/tables/:name/rows/:id", get(get_row).put(update_row).delete(delete_row))
        .route("/api/v1/query", post(execute_query))
        .route("/api/v1/kv/:key", get(get_key_value).put(set_key_value).delete(delete_key_value))
        .route("/api/v1/kv", get(list_keys))
        .route("/api/v1/kv/range", get(range_keys))
        .route("/api/v1/kv/batch", post(batch_operations))
        .route("/api/v1/ft/search", post(search_fulltext))
        .route("/api/v1/ft/index", post(index_document))
        .route("/api/v1/ft/index/:name", get(get_fulltext_index).delete(delete_fulltext_index))
        .route("/api/v1/transactions", post(begin_transaction))
        .route("/api/v1/transactions/:id/commit", post(commit_transaction))
        .route("/api/v1/transactions/:id/rollback", post(rollback_transaction))
        .route("/api/v1/profiling/metrics", get(profiling_metrics))
        .route("/api/v1/profiling/bottlenecks", get(profiling_bottlenecks))
        .route("/api/v1/profiling/top", get(profiling_top))
        .route("/api/v1/profiling/critical-paths", get(profiling_critical_paths))
        .route("/api/v1/profiling/stats", get(profiling_stats))
        .route("/ws", get(websocket_handler))
        .with_state(state)
}

/// Health check endpoint
pub(crate) async fn health_check(
    State(state): State<RestApiState>,
) -> Result<Json<SystemHealth>, StatusCode> {
    // Проверяем компоненты системы
    let health_manager = &state.health_manager;
    
    // Проверяем реляционную БД
    match state.relational_db.list_tables() {
        Ok(_) => {
            health_manager.update_component(
                "relational_db".to_string(),
                HealthStatus::Healthy,
                "Relational database is operational".to_string(),
                None,
            ).await;
        }
        Err(e) => {
            health_manager.update_component(
                "relational_db".to_string(),
                HealthStatus::Unhealthy,
                format!("Relational database error: {}", e),
                None,
            ).await;
        }
    }
    
    // Проверяем key-value store
    match state.keyvalue_store.list_tables() {
        Ok(_) => {
            health_manager.update_component(
                "keyvalue_store".to_string(),
                HealthStatus::Healthy,
                "Key-value store is operational".to_string(),
                None,
            ).await;
        }
        Err(e) => {
            health_manager.update_component(
                "keyvalue_store".to_string(),
                HealthStatus::Unhealthy,
                format!("Key-value store error: {}", e),
                None,
            ).await;
        }
    }
    
    // Проверяем fulltext индексы
    let indexes = state.fulltext_indexes.read().await;
    let index_count = indexes.len();
    drop(indexes);
    
    health_manager.update_component(
        "fulltext_indexes".to_string(),
        HealthStatus::Healthy,
        format!("Full-text indexes: {} active", index_count),
        Some({
            let mut m = HashMap::new();
            m.insert("count".to_string(), index_count.to_string());
            m
        }),
    ).await;
    
    // Получаем общий статус
    let system_health = health_manager.get_system_health().await;
    let status_code = system_health.status.http_status_code();
    
    if status_code == 200 {
        Ok(Json(system_health))
    } else {
        Err(StatusCode::from_u16(status_code).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR))
    }
}

/// Список таблиц
/// 
/// Возвращает список всех таблиц в реляционной базе данных
#[utoipa::path(
    get,
    path = "/api/v1/tables",
    tag = "relational",
    responses(
        (status = 200, description = "Список таблиц", body = ApiResponse<Vec<String>>,
            example = json!({
                "success": true,
                "data": ["users", "products", "orders"],
                "error": null
            })
        )
    )
)]
pub(crate) async fn list_tables(
    State(state): State<RestApiState>,
) -> Result<Json<ApiResponse<Vec<String>>>, StatusCode> {
    match state.relational_db.list_tables() {
        Ok(tables) => Ok(Json(ApiResponse::success(tables))),
        Err(e) => Ok(Json(ApiResponse::error(format!("Failed to list tables: {}", e)))),
    }
}

/// Создать таблицу
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({
    "name": "users",
    "columns": [
        {"name": "id", "data_type": "Int32", "nullable": false},
        {"name": "name", "data_type": "String", "nullable": false},
        {"name": "email", "data_type": "String", "nullable": true}
    ]
}))]
pub struct CreateTableRequest {
    /// Имя таблицы
    pub name: String,
    /// Список колонок
    pub columns: Vec<ColumnDefinition>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct ColumnDefinition {
    /// Имя колонки
    pub name: String,
    /// Тип данных (Int32, Int64, Float32, Float64, String, Text, Blob, DateTime, Date, Time, Boolean, Json)
    pub data_type: String,
    /// Может ли быть NULL
    pub nullable: Option<bool>,
}

impl TryFrom<ColumnDefinition> for Column {
    type Error = String;

    fn try_from(def: ColumnDefinition) -> Result<Self, Self::Error> {
        let data_type = match def.data_type.as_str() {
            "Int32" => DataType::Int32,
            "Int64" => DataType::Int64,
            "Float32" => DataType::Float32,
            "Float64" => DataType::Float64,
            "String" => DataType::String(None),
            "Text" => DataType::Text,
            "Blob" => DataType::Blob,
            "DateTime" => DataType::DateTime,
            "Date" => DataType::Date,
            "Time" => DataType::Time,
            "Boolean" => DataType::Boolean,
            "Json" => DataType::Json,
            _ => return Err(format!("Unknown data type: {}", def.data_type)),
        };

        Ok(Column::new(def.name, data_type)
            .with_nullable(def.nullable.unwrap_or(true)))
    }
}

/// Создать таблицу
/// 
/// Создает новую таблицу с указанной схемой
#[utoipa::path(
    post,
    path = "/api/v1/tables",
    tag = "relational",
    request_body = CreateTableRequest,
    responses(
        (status = 200, description = "Таблица создана", body = ApiResponse<String>,
            example = json!({
                "success": true,
                "data": "Table 'users' created",
                "error": null
            })
        ),
        (status = 400, description = "Ошибка создания таблицы", body = ApiResponse<String>)
    )
)]
pub(crate) async fn create_table(
    State(state): State<RestApiState>,
    Json(request): Json<CreateTableRequest>,
) -> Result<Json<ApiResponse<String>>, StatusCode> {
    let columns: Result<Vec<Column>, String> = request.columns
        .into_iter()
        .map(|def| def.try_into())
        .collect();

    let columns = match columns {
        Ok(cols) => cols,
        Err(e) => return Ok(Json(ApiResponse::error(e))),
    };

    let schema = TableSchema::new(request.name.clone(), columns);
    
    match state.relational_db.create_table(schema) {
        Ok(_) => Ok(Json(ApiResponse::success(format!("Table '{}' created", request.name)))),
        Err(e) => Ok(Json(ApiResponse::error(format!("Failed to create table: {}", e)))),
    }
}

/// Получить информацию о таблице
pub(crate) async fn get_table(
    State(state): State<RestApiState>,
    Path(name): Path<String>,
) -> Result<Json<ApiResponse<HashMap<String, serde_json::Value>>>, StatusCode> {
    match state.relational_db.get_table(&name) {
        Ok(table) => {
            let mut data = HashMap::new();
            data.insert("name".to_string(), serde_json::Value::String(name));
            data.insert("columns".to_string(), serde_json::Value::Number(
                table.schema.columns.len().into()
            ));
            
            let columns: Vec<serde_json::Value> = table.schema.columns.iter()
                .map(|col| {
                    let mut col_data = HashMap::new();
                    col_data.insert("name".to_string(), serde_json::Value::String(col.name.clone()));
                    col_data.insert("data_type".to_string(), serde_json::Value::String(
                        format!("{:?}", col.data_type)
                    ));
                    col_data.insert("nullable".to_string(), serde_json::Value::Bool(col.nullable));
                    serde_json::Value::Object(col_data.into_iter().collect())
                })
                .collect();
            
            data.insert("column_details".to_string(), serde_json::Value::Array(columns));
            
            Ok(Json(ApiResponse::success(data)))
        }
        Err(e) => Ok(Json(ApiResponse::error(format!("Table not found: {}", e)))),
    }
}

/// Удалить таблицу
pub(crate) async fn delete_table(
    State(state): State<RestApiState>,
    Path(name): Path<String>,
) -> Result<Json<ApiResponse<String>>, StatusCode> {
    match state.relational_db.drop_table(&name) {
        Ok(_) => Ok(Json(ApiResponse::success(format!("Table '{}' deleted", name)))),
        Err(e) => Ok(Json(ApiResponse::error(format!("Failed to delete table: {}", e)))),
    }
}

/// Запрос строк
pub(crate) async fn query_rows(
    State(state): State<RestApiState>,
    Path(name): Path<String>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<ApiResponse<Vec<serde_json::Value>>>, StatusCode> {
    match state.relational_db.get_table(&name) {
        Ok(table) => {
            let filter = params
                .get("where")
                .and_then(|where_clause| {
                    parse_table_filter(&name, where_clause, table.schema().clone())
                });

            match table.select(filter.as_ref()) {
                Ok(rows) => {
                    // Поддержка LIMIT и OFFSET через query параметры
                    let limit = params.get("limit")
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or(usize::MAX);
                    let offset = params.get("offset")
                        .and_then(|s| s.parse::<usize>().ok())
                        .unwrap_or(0);
                    
                    let rows: Vec<_> = rows.iter()
                        .skip(offset)
                        .take(limit)
                        .collect();
                    
                    let result: Vec<serde_json::Value> = rows.iter()
                        .map(|row| {
                            let mut row_data = HashMap::new();
                            row_data.insert("id".to_string(), serde_json::Value::Number(row.id.into()));
                            
                            let values: Vec<serde_json::Value> = row.values.iter()
                                .map(|v| v.to_json())
                                .collect();
                            
                            row_data.insert("values".to_string(), serde_json::Value::Array(values));
                            serde_json::Value::Object(row_data.into_iter().collect())
                        })
                        .collect();
                    
                    Ok(Json(ApiResponse::success(result)))
                }
                Err(e) => Ok(Json(ApiResponse::error(format!("Query failed: {}", e)))),
            }
        }
        Err(e) => Ok(Json(ApiResponse::error(format!("Table not found: {}", e)))),
    }
}

/// Вставить строки
/// Вставить строки (с поддержкой пакетной вставки)
pub(crate) async fn insert_rows(
    State(state): State<RestApiState>,
    Path(name): Path<String>,
    Json(data): Json<Vec<HashMap<String, serde_json::Value>>>,
) -> Result<Json<ApiResponse<Vec<u64>>>, StatusCode> {
    match state.relational_db.get_table(&name) {
        Ok(table) => {
            // Оптимизация: используем batch_insert для пакетной вставки
            // Конвертируем все данные в значения перед вставкой
            let mut values_list = Vec::with_capacity(data.len());
            
            for row_data in data {
                let values: Result<Vec<Value>, String> = table.schema.columns.iter()
                    .map(|col| {
                        let val = row_data.get(&col.name)
                            .cloned()
                            .unwrap_or(serde_json::Value::Null);
                        
                        json_to_value(val, &col.data_type)
                    })
                    .collect();
                
                match values {
                    Ok(vals) => values_list.push(vals),
                    Err(e) => return Ok(Json(ApiResponse::error(e))),
                }
            }
            
            // Используем batch_insert для оптимизированной пакетной вставки
            match table.batch_insert(values_list) {
                Ok(row_ids) => {
                    notify_relational_change(
                        &state,
                        "insert",
                        &name,
                        serde_json::json!({ "affected_rows": row_ids.len() }),
                    );
                    Ok(Json(ApiResponse::success(row_ids)))
                }
                Err(e) => Ok(Json(ApiResponse::error(format!("Batch insert failed: {}", e)))),
            }
        }
        Err(e) => Ok(Json(ApiResponse::error(format!("Table not found: {}", e)))),
    }
}

fn notify_relational_change(state: &RestApiState, event: &str, table: &str, payload: serde_json::Value) {
    if let Some(channel) = &state.ws_notifications {
        broadcast_data_change(channel, event, table, "relational", payload);
    }
}

/// Конвертировать JSON значение в Value
fn json_to_value(json: serde_json::Value, data_type: &DataType) -> Result<Value, String> {
    if json.is_null() {
        return Ok(Value::Null);
    }
    
    match data_type {
        DataType::Int32 => {
            json.as_i64()
                .and_then(|v| {
                    if v >= i32::MIN as i64 && v <= i32::MAX as i64 {
                        Some(Value::Int32(v as i32))
                    } else {
                        None
                    }
                })
                .ok_or_else(|| "Invalid Int32 value: out of range".to_string())
        }
        DataType::Int64 => {
            json.as_i64()
                .map(Value::Int64)
                .ok_or_else(|| "Invalid Int64 value".to_string())
        }
        DataType::Float32 => {
            json.as_f64()
                .map(|v| Value::Float32(v as f32))
                .ok_or_else(|| "Invalid Float32 value".to_string())
        }
        DataType::Float64 => {
            json.as_f64()
                .map(Value::Float64)
                .ok_or_else(|| "Invalid Float64 value".to_string())
        }
        DataType::String(_) | DataType::Text => {
            json.as_str()
                .map(|s| Value::String(s.to_string()))
                .ok_or_else(|| "Invalid String value".to_string())
        }
        DataType::Boolean => {
            json.as_bool()
                .map(Value::Boolean)
                .ok_or_else(|| "Invalid Boolean value".to_string())
        }
        DataType::Json => Ok(Value::Json(json)),
        _ => Err(format!("Unsupported data type for JSON conversion: {:?}", data_type)),
    }
}

/// Получить строку
pub(crate) async fn get_row(
    State(state): State<RestApiState>,
    Path((name, id)): Path<(String, String)>,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    let row_id: u64 = match id.parse() {
        Ok(id) => id,
        Err(_) => return Ok(Json(ApiResponse::error("Invalid row ID".to_string()))),
    };
    
    match state.relational_db.get_table(&name) {
        Ok(table) => {
            match table.get(row_id) {
                Ok(Some(row)) => {
                    let mut row_data = HashMap::new();
                    row_data.insert("id".to_string(), serde_json::Value::Number(row.id.into()));
                    
                    let values: Vec<serde_json::Value> = row.values.iter()
                        .map(|v| v.to_json())
                        .collect();
                    
                    row_data.insert("values".to_string(), serde_json::Value::Array(values));
                    Ok(Json(ApiResponse::success(serde_json::Value::Object(row_data.into_iter().collect()))))
                }
                Ok(None) => Ok(Json(ApiResponse::error("Row not found".to_string()))),
                Err(e) => Ok(Json(ApiResponse::error(format!("Failed to get row: {}", e)))),
            }
        }
        Err(e) => Ok(Json(ApiResponse::error(format!("Table not found: {}", e)))),
    }
}

/// Обновить строку
pub(crate) async fn update_row(
    State(state): State<RestApiState>,
    Path((name, id)): Path<(String, String)>,
    Json(data): Json<HashMap<String, serde_json::Value>>,
) -> Result<Json<ApiResponse<String>>, StatusCode> {
    let row_id: u64 = match id.parse() {
        Ok(id) => id,
        Err(_) => return Ok(Json(ApiResponse::error("Invalid row ID".to_string()))),
    };
    
    match state.relational_db.get_table(&name) {
        Ok(table) => {
            let mut update_values = HashMap::new();
            
            for (col_name, json_val) in data {
                if let Some(col) = table.schema.get_column(&col_name) {
                    match json_to_value(json_val, &col.data_type) {
                        Ok(value) => {
                            update_values.insert(col_name, value);
                        }
                        Err(e) => return Ok(Json(ApiResponse::error(e))),
                    }
                }
            }
            
            match table.update(row_id, update_values) {
                Ok(_) => {
                    notify_relational_change(
                        &state,
                        "update",
                        &name,
                        serde_json::json!({ "row_id": row_id }),
                    );
                    Ok(Json(ApiResponse::success("Row updated".to_string())))
                }
                Err(e) => Ok(Json(ApiResponse::error(format!("Failed to update row: {}", e)))),
            }
        }
        Err(e) => Ok(Json(ApiResponse::error(format!("Table not found: {}", e)))),
    }
}

/// Удалить строку
pub(crate) async fn delete_row(
    State(state): State<RestApiState>,
    Path((name, id)): Path<(String, String)>,
) -> Result<Json<ApiResponse<String>>, StatusCode> {
    let row_id: u64 = match id.parse() {
        Ok(id) => id,
        Err(_) => return Ok(Json(ApiResponse::error("Invalid row ID".to_string()))),
    };
    
    match state.relational_db.get_table(&name) {
        Ok(table) => {
            match table.delete(row_id) {
                Ok(true) => {
                    notify_relational_change(
                        &state,
                        "delete",
                        &name,
                        serde_json::json!({ "row_id": row_id }),
                    );
                    Ok(Json(ApiResponse::success("Row deleted".to_string())))
                }
                Ok(false) => Ok(Json(ApiResponse::error("Row not found".to_string()))),
                Err(e) => Ok(Json(ApiResponse::error(format!("Failed to delete row: {}", e)))),
            }
        }
        Err(e) => Ok(Json(ApiResponse::error(format!("Table not found: {}", e)))),
    }
}

/// Выполнить SQL запрос
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({
    "query": "SELECT * FROM users WHERE id > 10 LIMIT 20"
}))]
pub struct QueryRequest {
    /// SQL запрос
    pub query: String,
}

fn select_requires_query_router(select: &crate::sql::SelectStatement) -> bool {
    use crate::sql::{FromClause, SelectColumn};
    matches!(
        &select.from,
        FromClause::Subquery { .. } | FromClause::KeyValueTable { .. }
    ) || !select.joins.is_empty()
        || select.group_by.is_some()
        || select.having.is_some()
        || select.columns.iter().any(|c| {
            matches!(
                c,
                SelectColumn::AggregateFunction { .. }
                    | SelectColumn::WindowFunction { .. }
                    | SelectColumn::MatchFunction { .. }
                    | SelectColumn::ScalarSubquery { .. }
            )
        })
}

async fn route_relational_select_via_router(
    state: &RestApiState,
    query: &str,
) -> Result<serde_json::Value, String> {
    let router = state
        .query_router
        .clone()
        .unwrap_or_else(|| Arc::new(QueryRouter::new(state.clone())));
    let result = router
        .route(RouterQuery {
            query_type: QueryType::Relational,
            content: query.to_string(),
        })
        .await
        .map_err(|e| format!("Query failed: {e}"))?;
    Ok(serde_json::json!({
        "rows": result.rows,
        "columns": result.columns
    }))
}

/// Выполнить SQL запрос
///
/// Выполняет SQL запрос (SELECT, INSERT, UPDATE, DELETE, CREATE TABLE, DROP TABLE)
#[utoipa::path(
    post,
    path = "/api/v1/query",
    tag = "relational",
    request_body = QueryRequest,
    responses(
        (status = 200, description = "Запрос выполнен", body = ApiResponse<serde_json::Value>,
            example = json!({
                "success": true,
                "data": {
                    "rows": [
                        {"id": 1, "values": [1, "Alice", "alice@example.com"]},
                        {"id": 2, "values": [2, "Bob", "bob@example.com"]}
                    ],
                    "columns": ["id", "name", "email"]
                },
                "error": null
            })
        ),
        (status = 400, description = "Ошибка выполнения запроса", body = ApiResponse<serde_json::Value>)
    )
)]
pub(crate) async fn execute_query(
    State(state): State<RestApiState>,
    Json(request): Json<QueryRequest>,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    use crate::sql::{parse_sql, SqlStatement};
    
    // Парсим SQL запрос
    let statement = match parse_sql(&request.query) {
        Ok(stmt) => stmt,
        Err(e) => return Ok(Json(ApiResponse::error(format!("SQL parse error: {}", e)))),
    };
    
    // Выполняем запрос
    match statement {
        SqlStatement::Select(select) => {
            if select_requires_query_router(&select) {
                match route_relational_select_via_router(&state, &request.query).await {
                    Ok(result) => return Ok(Json(ApiResponse::success(result))),
                    Err(e) => return Ok(Json(ApiResponse::error(e))),
                }
            }
            // Получаем таблицу
            let table_name = match &select.from {
                crate::sql::FromClause::Table { name, .. } => name.clone(),
                crate::sql::FromClause::Subquery { .. } => unreachable!("handled above"),
                crate::sql::FromClause::KeyValueTable { .. } => unreachable!("handled above"),
            };
            let table = match state.relational_db.get_table(&table_name) {
                Ok(t) => t,
                Err(e) => return Ok(Json(ApiResponse::error(format!("Table not found: {}", e)))),
            };
            
            // Создаём фильтр из WHERE условия
            let filter = select.where_clause.as_ref().map(|wc| {
                Filter::new(wc.condition.clone(), table.schema.clone())
            });
            
            // Выполняем выборку
            let rows = match table.select(filter.as_ref()) {
                Ok(rows) => rows,
                Err(e) => return Ok(Json(ApiResponse::error(format!("Query failed: {}", e)))),
            };
            
            // Применяем LIMIT и OFFSET
            let offset = select.offset.unwrap_or(0).min(usize::MAX as u64) as usize;
            let limit = select.limit.map(|l| l.min(usize::MAX as u64) as usize).unwrap_or(usize::MAX);
            let rows: Vec<_> = rows.iter()
                .skip(offset)
                .take(limit)
                .collect();
            
            // Формируем результат
            let result_rows: Vec<serde_json::Value> = rows.iter()
                .map(|row| {
                    let mut row_data = HashMap::new();
                    row_data.insert("id".to_string(), serde_json::Value::Number(row.id.into()));
                    
                    let values: Vec<serde_json::Value> = row.values.iter()
                        .map(|v| v.to_json())
                        .collect();
                    
                    row_data.insert("values".to_string(), serde_json::Value::Array(values));
                    serde_json::Value::Object(row_data.into_iter().collect())
                })
                .collect();
            
            let result = serde_json::json!({
                "rows": result_rows,
                "columns": table.schema.columns.iter().map(|c| c.name.clone()).collect::<Vec<_>>()
            });
            
            Ok(Json(ApiResponse::success(result)))
        }
        SqlStatement::Insert(insert) => {
            let table = match state.relational_db.get_table(&insert.table) {
                Ok(t) => t,
                Err(e) => return Ok(Json(ApiResponse::error(format!("Table not found: {}", e)))),
            };
            
            let mut row_ids = Vec::new();
            for values in insert.values {
                match table.insert(values) {
                    Ok(id) => row_ids.push(id),
                    Err(e) => return Ok(Json(ApiResponse::error(format!("Insert failed: {}", e)))),
                }
            }
            
            Ok(Json(ApiResponse::success(serde_json::json!({
                "inserted": row_ids.len(),
                "row_ids": row_ids
            }))))
        }
        SqlStatement::Update(update) => {
            let table = match state.relational_db.get_table(&update.table) {
                Ok(t) => t,
                Err(e) => return Ok(Json(ApiResponse::error(format!("Table not found: {}", e)))),
            };
            
            // Создаём фильтр из WHERE условия
            let filter = update.where_clause.as_ref().map(|wc| {
                Filter::new(wc.condition.clone(), table.schema.clone())
            });
            
            // Получаем строки, соответствующие WHERE условию
            let rows = match table.select(filter.as_ref()) {
                Ok(rows) => rows,
                Err(e) => return Ok(Json(ApiResponse::error(format!("Query failed: {}", e)))),
            };
            
            // Подготавливаем значения для обновления
            let mut update_values = HashMap::new();
            for assignment in &update.set {
                update_values.insert(assignment.column.clone(), assignment.value.clone());
            }
            
            // Обновляем каждую строку
            let mut updated_count = 0;
            let mut errors = Vec::new();
            
            for row in rows {
                match table.update(row.id, update_values.clone()) {
                    Ok(_) => updated_count += 1,
                    Err(e) => errors.push(format!("Failed to update row {}: {}", row.id, e)),
                }
            }
            
            if !errors.is_empty() {
                Ok(Json(ApiResponse::error(format!(
                    "Updated {} rows, {} errors: {}",
                    updated_count,
                    errors.len(),
                    errors.join("; ")
                ))))
            } else {
                Ok(Json(ApiResponse::success(serde_json::json!({
                    "updated": updated_count,
                    "message": format!("Successfully updated {} row(s)", updated_count)
                }))))
            }
        }
        SqlStatement::Delete(delete) => {
            let table = match state.relational_db.get_table(&delete.table) {
                Ok(t) => t,
                Err(e) => return Ok(Json(ApiResponse::error(format!("Table not found: {}", e)))),
            };
            
            // Создаём фильтр из WHERE условия
            let filter = delete.where_clause.as_ref().map(|wc| {
                Filter::new(wc.condition.clone(), table.schema.clone())
            });
            
            // Получаем строки, соответствующие WHERE условию
            let rows = match table.select(filter.as_ref()) {
                Ok(rows) => rows,
                Err(e) => return Ok(Json(ApiResponse::error(format!("Query failed: {}", e)))),
            };
            
            // Удаляем каждую строку
            let mut deleted_count = 0;
            let mut errors = Vec::new();
            
            for row in rows {
                match table.delete(row.id) {
                    Ok(true) => deleted_count += 1,
                    Ok(false) => errors.push(format!("Row {} not found", row.id)),
                    Err(e) => errors.push(format!("Failed to delete row {}: {}", row.id, e)),
                }
            }
            
            if !errors.is_empty() {
                Ok(Json(ApiResponse::error(format!(
                    "Deleted {} rows, {} errors: {}",
                    deleted_count,
                    errors.len(),
                    errors.join("; ")
                ))))
            } else {
                Ok(Json(ApiResponse::success(serde_json::json!({
                    "deleted": deleted_count,
                    "message": format!("Successfully deleted {} row(s)", deleted_count)
                }))))
            }
        }
        SqlStatement::CreateTable(create) => {
            let columns: Vec<Column> = create.columns.iter()
                .map(|def| {
                    Column::new(def.name.clone(), def.data_type.clone())
                        .with_nullable(def.nullable.unwrap_or(true))
                })
                .collect();
            
            let schema = TableSchema::new(create.table.clone(), columns);
            
            match state.relational_db.create_table(schema) {
                Ok(_) => Ok(Json(ApiResponse::success(serde_json::json!({
                    "message": format!("Table '{}' created", create.table)
                })))),
                Err(e) => Ok(Json(ApiResponse::error(format!("Failed to create table: {}", e)))),
            }
        }
        SqlStatement::DropTable(drop) => {
            match state.relational_db.drop_table(&drop.table) {
                Ok(_) => Ok(Json(ApiResponse::success(serde_json::json!({
                    "message": format!("Table '{}' dropped", drop.table)
                })))),
                Err(e) => Ok(Json(ApiResponse::error(format!("Failed to drop table: {}", e)))),
            }
        }
        SqlStatement::KeyValue(kv_stmt) => {
            let router = QueryRouter::new(state.clone());
            let result = router.route_keyvalue_statement(kv_stmt).await
                .map_err(|_e| StatusCode::INTERNAL_SERVER_ERROR)?;
            let json_result = serde_json::json!({
                "rows": result.rows,
                "columns": result.columns
            });
            Ok(Json(ApiResponse::success(json_result)))
        }
        SqlStatement::FullText(ft_stmt) => {
            let router = QueryRouter::new(state.clone());
            let result = router.route_fulltext_statement(ft_stmt).await
                .map_err(|_e| StatusCode::INTERNAL_SERVER_ERROR)?;
            let json_result = serde_json::json!({
                "rows": result.rows,
                "columns": result.columns
            });
            Ok(Json(ApiResponse::success(json_result)))
        }
    }
}

/// Получить key-value
pub(crate) async fn get_key_value(
    State(state): State<RestApiState>,
    Path(key): Path<String>,
) -> Result<Json<ApiResponse<serde_json::Value>>, StatusCode> {
    // Используем таблицу "default" для простоты
    let table = match state.keyvalue_store.get_table("default") {
        Ok(t) => t,
        Err(_) => {
            // Создаём таблицу если её нет
            state.keyvalue_store.create_table("default".to_string())
                .map_err(|e| {
                    tracing::error!("Failed to create default table: {}", e);
                    StatusCode::INTERNAL_SERVER_ERROR
                })?;
            state.keyvalue_store.get_table("default")
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        }
    };
    
    match table.get(&key) {
        Ok(Some(value)) => Ok(Json(ApiResponse::success(value.to_json()))),
        Ok(None) => Ok(Json(ApiResponse::error("Key not found".to_string()))),
        Err(e) => Ok(Json(ApiResponse::error(format!("Failed to get key: {}", e)))),
    }
}

/// Установить key-value
pub(crate) async fn set_key_value(
    State(state): State<RestApiState>,
    Path(key): Path<String>,
    Json(value): Json<serde_json::Value>,
) -> Result<Json<ApiResponse<String>>, StatusCode> {
    // Используем таблицу "default" для простоты
    let table = match state.keyvalue_store.get_table("default") {
        Ok(t) => t,
        Err(_) => {
            // Создаём таблицу если её нет
            state.keyvalue_store.create_table("default".to_string())
                .map_err(|e| {
                    tracing::error!("Failed to create default table: {}", e);
                    StatusCode::INTERNAL_SERVER_ERROR
                })?;
            state.keyvalue_store.get_table("default")
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        }
    };
    
    let kv_value = KeyValue::from_json(value)
        .map_err(|e| {
            tracing::error!("Failed to convert JSON to KeyValue: {}", e);
            StatusCode::BAD_REQUEST
        })?;
    
    match table.set(key.clone(), kv_value) {
        Ok(_) => Ok(Json(ApiResponse::success("Value set".to_string()))),
        Err(e) => Ok(Json(ApiResponse::error(format!("Failed to set key: {}", e)))),
    }
}

/// Удалить key-value
pub(crate) async fn delete_key_value(
    State(state): State<RestApiState>,
    Path(key): Path<String>,
) -> Result<Json<ApiResponse<String>>, StatusCode> {
    // Используем таблицу "default" для простоты
    let table = match state.keyvalue_store.get_table("default") {
        Ok(t) => t,
        Err(_) => {
            return Ok(Json(ApiResponse::error("Table not found".to_string())));
        }
    };
    
    match table.delete(&key) {
        Ok(true) => Ok(Json(ApiResponse::success("Value deleted".to_string()))),
        Ok(false) => Ok(Json(ApiResponse::error("Key not found".to_string()))),
        Err(e) => Ok(Json(ApiResponse::error(format!("Failed to delete key: {}", e)))),
    }
}

/// Поиск в full-text индексе
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({
    "index_name": "documents",
    "query": "rust AND database",
    "limit": 10,
    "offset": 0
}))]
pub struct SearchRequest {
    /// Имя индекса
    pub index_name: String,
    /// Поисковый запрос (поддерживает AND, OR, NOT, скобки)
    pub query: String,
    /// Максимальное количество результатов
    pub limit: Option<usize>,
    /// Смещение для пагинации
    pub offset: Option<usize>,
}

/// Поиск в full-text индексе
/// 
/// Выполняет полнотекстовый поиск с поддержкой булевых операторов (AND, OR, NOT) и скобок
#[utoipa::path(
    post,
    path = "/api/v1/ft/search",
    tag = "fulltext",
    request_body = SearchRequest,
    responses(
        (status = 200, description = "Поиск выполнен", body = ApiResponse<Vec<HashMap<String, serde_json::Value>>>,
            example = json!({
                "success": true,
                "data": [
                    {
                        "document_id": "doc1",
                        "score": 0.95,
                        "content": "StalkDB is a multimodal database written in Rust",
                        "fields": {
                            "title": "Rust Database",
                            "content": "StalkDB is a multimodal database written in Rust"
                        }
                    }
                ],
                "error": null
            })
        ),
        (status = 400, description = "Ошибка поиска", body = ApiResponse<Vec<HashMap<String, serde_json::Value>>>)
    )
)]
pub(crate) async fn search_fulltext(
    State(state): State<RestApiState>,
    Json(request): Json<SearchRequest>,
) -> Result<Json<ApiResponse<Vec<HashMap<String, serde_json::Value>>>>, StatusCode> {
    let indexes = state.fulltext_indexes.read().await;
    
    let index = match indexes.get(&request.index_name) {
        Some(idx) => idx,
        None => {
            return Ok(Json(ApiResponse::error(format!("Index '{}' not found", request.index_name))));
        }
    };
    
    let search_query = SearchQuery {
        query: request.query.clone(),
        limit: request.limit,
        offset: request.offset,
    };
    
    let results = match search(index.as_ref(), &search_query) {
        Ok(results) => results,
        Err(e) => {
            return Ok(Json(ApiResponse::error(format!("Search failed: {}", e))));
        }
    };
    
    let mut response_data = Vec::new();
    
    for result in results {
        let mut item = HashMap::new();
        item.insert("document_id".to_string(), serde_json::Value::String(result.document_id.clone()));
        item.insert("score".to_string(), serde_json::Value::Number(
            serde_json::Number::from_f64(result.score).unwrap_or(serde_json::Number::from(0))
        ));
        
        // Получаем документ для получения контента
        if let Ok(Some(document)) = index.get_document(&result.document_id) {
            let content = document.get_text_content();
            item.insert("content".to_string(), serde_json::Value::String(content));
            
            // Добавляем поля документа
            let mut fields_obj = serde_json::Map::new();
            for (field_name, field_value) in &document.fields {
                fields_obj.insert(field_name.clone(), serde_json::Value::String(field_value.clone()));
            }
            item.insert("fields".to_string(), serde_json::Value::Object(fields_obj));
            
            // Добавляем метаданные если есть
            if !document.metadata.is_empty() {
                item.insert("metadata".to_string(), serde_json::to_value(&document.metadata).unwrap_or(serde_json::Value::Null));
            }
        }
        
        response_data.push(item);
    }
    
    Ok(Json(ApiResponse::success(response_data)))
}

/// Индексировать документ
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({
    "index_name": "documents",
    "document_id": "doc1",
    "fields": {
        "title": "Rust Database",
        "content": "StalkDB is a multimodal database written in Rust"
    },
    "metadata": {
        "author": "StalkDB Team",
        "date": "2024-01-01"
    }
}))]
pub struct IndexRequest {
    /// Имя индекса
    pub index_name: String,
    /// ID документа
    pub document_id: String,
    /// Поля документа для индексации
    pub fields: HashMap<String, String>,
    /// Метаданные документа
    pub metadata: Option<HashMap<String, serde_json::Value>>,
}

pub(crate) async fn index_document(
    State(state): State<RestApiState>,
    Json(request): Json<IndexRequest>,
) -> Result<Json<ApiResponse<String>>, StatusCode> {
    let mut indexes = state.fulltext_indexes.write().await;
    
    // Создаём индекс если его нет
    if !indexes.contains_key(&request.index_name) {
        let index = Arc::new(FullTextIndex::new(request.index_name.clone()));
        indexes.insert(request.index_name.clone(), index);
    }
    
    let index = indexes.get(&request.index_name)
        .ok_or(StatusCode::INTERNAL_SERVER_ERROR)?;
    
    // Создаём документ
    let mut document = Document::new(request.document_id.clone());
    
    for (field_name, field_value) in request.fields {
        document = document.with_field(field_name, field_value);
    }
    
    if let Some(metadata) = request.metadata {
        for (key, value) in metadata {
            document = document.with_metadata(key, value);
        }
    }
    
    match index.index_document(document) {
        Ok(_) => Ok(Json(ApiResponse::success("Document indexed".to_string()))),
        Err(e) => Ok(Json(ApiResponse::error(format!("Failed to index document: {}", e)))),
    }
}

/// Получить информацию о full-text индексе
pub(crate) async fn get_fulltext_index(
    State(state): State<RestApiState>,
    Path(name): Path<String>,
) -> Result<Json<ApiResponse<HashMap<String, serde_json::Value>>>, StatusCode> {
    let indexes = state.fulltext_indexes.read().await;
    
    match indexes.get(&name) {
        Some(index) => {
            let mut data = HashMap::new();
            data.insert("name".to_string(), serde_json::Value::String(name));
            data.insert("document_count".to_string(), serde_json::Value::Number(
                index.document_count().into()
            ));
            data.insert("language".to_string(), serde_json::Value::String(
                format!("{:?}", index.language)
            ));
            data.insert("filter_stop_words".to_string(), serde_json::Value::Bool(
                index.filter_stop_words
            ));
            data.insert("use_harray".to_string(), serde_json::Value::Bool(
                index.use_harray
            ));
            
            Ok(Json(ApiResponse::success(data)))
        }
        None => Ok(Json(ApiResponse::error(format!("Index '{}' not found", name)))),
    }
}

/// Удалить full-text индекс
pub(crate) async fn delete_fulltext_index(
    State(state): State<RestApiState>,
    Path(name): Path<String>,
) -> Result<Json<ApiResponse<String>>, StatusCode> {
    let mut indexes = state.fulltext_indexes.write().await;
    
    match indexes.remove(&name) {
        Some(_) => Ok(Json(ApiResponse::success(format!("Index '{}' deleted", name)))),
        None => Ok(Json(ApiResponse::error(format!("Index '{}' not found", name)))),
    }
}

/// Список ключей
pub(crate) async fn list_keys(
    State(state): State<RestApiState>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<ApiResponse<Vec<String>>>, StatusCode> {
    let table_name = params.get("table").cloned().unwrap_or_else(|| "default".to_string());
    
    let table = match state.keyvalue_store.get_table(&table_name) {
        Ok(t) => t,
        Err(_) => {
            return Ok(Json(ApiResponse::error(format!("Table '{}' not found", table_name))));
        }
    };
    
    match table.keys() {
        Ok(keys) => Ok(Json(ApiResponse::success(keys))),
        Err(e) => Ok(Json(ApiResponse::error(format!("Failed to list keys: {}", e)))),
    }
}

/// Пакетные операции
#[derive(Debug, Deserialize, ToSchema)]
#[schema(example = json!({
    "operations": [
        {"operation": "get", "key": "key1"},
        {"operation": "set", "key": "key2", "value": "value2"},
        {"operation": "delete", "key": "key3"}
    ]
}))]
pub struct BatchRequest {
    /// Список операций
    pub operations: Vec<BatchOperation>,
}

#[derive(Debug, Deserialize, ToSchema)]
pub struct BatchOperation {
    /// Тип операции: "get", "set", "delete"
    pub operation: String,
    /// Ключ
    pub key: String,
    /// Значение (требуется для "set")
    pub value: Option<serde_json::Value>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BatchResult {
    /// Результаты операций
    pub results: Vec<BatchOperationResult>,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct BatchOperationResult {
    /// Ключ операции
    pub key: String,
    /// Успешность операции
    pub success: bool,
    /// Значение (для "get")
    pub value: Option<serde_json::Value>,
    /// Сообщение об ошибке
    pub error: Option<String>,
}

pub(crate) async fn batch_operations(
    State(state): State<RestApiState>,
    Json(request): Json<BatchRequest>,
) -> Result<Json<ApiResponse<BatchResult>>, StatusCode> {
    let table = match state.keyvalue_store.get_table("default") {
        Ok(t) => t,
        Err(_) => {
            state.keyvalue_store.create_table("default".to_string())
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
            state.keyvalue_store.get_table("default")
                .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        }
    };
    
    let mut results = Vec::new();
    
    // Оптимизация: если все операции - DELETE, используем batch_delete
    let all_deletes = request.operations.iter().all(|op| op.operation == "delete");
    if all_deletes && request.operations.len() > 1 {
        let keys: Vec<String> = request.operations.iter().map(|op| op.key.clone()).collect();
        match table.batch_delete(keys.clone()) {
            Ok(deleted_count) => {
                // Создаём результаты для всех ключей
                // Предполагаем, что первые deleted_count ключей были удалены
                for (i, key) in keys.iter().enumerate() {
                    let was_deleted = i < deleted_count;
                    results.push(BatchOperationResult {
                        key: key.clone(),
                        success: was_deleted,
                        value: None,
                        error: if was_deleted { None } else { Some("Key not found".to_string()) },
                    });
                }
            }
            Err(e) => {
                // Если batch_delete не удался, возвращаем ошибку для всех
                for op in request.operations {
                    results.push(BatchOperationResult {
                        key: op.key,
                        success: false,
                        value: None,
                        error: Some(format!("{}", e)),
                    });
                }
            }
        }
    } else {
        // Обычная обработка операций по одной
        for op in request.operations {
            let result = match op.operation.as_str() {
            "get" => {
                match table.get(&op.key) {
                    Ok(Some(value)) => BatchOperationResult {
                        key: op.key,
                        success: true,
                        value: Some(value.to_json()),
                        error: None,
                    },
                    Ok(None) => BatchOperationResult {
                        key: op.key,
                        success: false,
                        value: None,
                        error: Some("Key not found".to_string()),
                    },
                    Err(e) => BatchOperationResult {
                        key: op.key,
                        success: false,
                        value: None,
                        error: Some(format!("{}", e)),
                    },
                }
            }
            "set" => {
                if let Some(value_json) = op.value {
                    match KeyValue::from_json(value_json) {
                        Ok(kv_value) => {
                            match table.set(op.key.clone(), kv_value) {
                                Ok(_) => BatchOperationResult {
                                    key: op.key,
                                    success: true,
                                    value: None,
                                    error: None,
                                },
                                Err(e) => BatchOperationResult {
                                    key: op.key,
                                    success: false,
                                    value: None,
                                    error: Some(format!("{}", e)),
                                },
                            }
                        }
                        Err(e) => BatchOperationResult {
                            key: op.key,
                            success: false,
                            value: None,
                            error: Some(e),
                        },
                    }
                } else {
                    BatchOperationResult {
                        key: op.key,
                        success: false,
                        value: None,
                        error: Some("Value is required for set operation".to_string()),
                    }
                }
            }
            "delete" => {
                match table.delete(&op.key) {
                    Ok(true) => BatchOperationResult {
                        key: op.key,
                        success: true,
                        value: None,
                        error: None,
                    },
                    Ok(false) => BatchOperationResult {
                        key: op.key,
                        success: false,
                        value: None,
                        error: Some("Key not found".to_string()),
                    },
                    Err(e) => BatchOperationResult {
                        key: op.key,
                        success: false,
                        value: None,
                        error: Some(format!("{}", e)),
                    },
                }
            }
            _ => BatchOperationResult {
                key: op.key,
                success: false,
                value: None,
                error: Some(format!("Unknown operation: {}", op.operation)),
            },
            };
            
            results.push(result);
        }
    }
    
    Ok(Json(ApiResponse::success(BatchResult { results })))
}

/// Диапазонные запросы ключей
pub(crate) async fn range_keys(
    State(state): State<RestApiState>,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<ApiResponse<Vec<serde_json::Value>>>, StatusCode> {
    let table_name = params.get("table").cloned().unwrap_or_else(|| "default".to_string());
    let start = params.get("start").cloned();
    let end = params.get("end").cloned();
    
    let table = match state.keyvalue_store.get_table(&table_name) {
        Ok(t) => t,
        Err(_) => {
            return Ok(Json(ApiResponse::error(format!("Table '{}' not found", table_name))));
        }
    };
    
    match table.range(start.as_deref(), end.as_deref()) {
        Ok(keys) => {
            // Получаем значения для всех ключей
            let mut result = Vec::new();
            for key in keys {
                match table.get(&key) {
                    Ok(Some(value)) => {
                        let mut item = HashMap::new();
                        item.insert("key".to_string(), serde_json::Value::String(key));
                        item.insert("value".to_string(), value.to_json());
                        result.push(serde_json::Value::Object(item.into_iter().collect()));
                    }
                    Ok(None) => {
                        // Ключ истёк или не найден, пропускаем
                    }
                    Err(_) => {
                        // Ошибка при получении, пропускаем
                    }
                }
            }
            Ok(Json(ApiResponse::success(result)))
        }
        Err(e) => Ok(Json(ApiResponse::error(format!("Failed to get range: {}", e)))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_api_response_success() {
        let response = ApiResponse::success("test");
        assert!(response.success);
        assert!(response.data.is_some());
        assert!(response.error.is_none());
    }

    #[test]
    fn test_api_response_error() {
        let response = ApiResponse::<String>::error("error message".to_string());
        assert!(!response.success);
        assert!(response.data.is_none());
        assert!(response.error.is_some());
    }

    #[test]
    fn test_select_requires_query_router() {
        use crate::sql::{parse_sql, SqlStatement};
        let kv_sql = "SELECT key, value FROM KV_TABLE('sessions')";
        let kv_select = match parse_sql(kv_sql).unwrap() {
            SqlStatement::Select(s) => s,
            _ => panic!("expected SELECT"),
        };
        assert!(select_requires_query_router(&kv_select));

        let join_sql = "SELECT u.name FROM users u JOIN orders o ON u.id = o.user_id";
        let join_select = match parse_sql(join_sql).unwrap() {
            SqlStatement::Select(s) => s,
            _ => panic!("expected SELECT"),
        };
        assert!(select_requires_query_router(&join_select));

        let simple_sql = "SELECT id FROM users WHERE id = 1";
        let simple_select = match parse_sql(simple_sql).unwrap() {
            SqlStatement::Select(s) => s,
            _ => panic!("expected SELECT"),
        };
        assert!(!select_requires_query_router(&simple_select));
    }
}

