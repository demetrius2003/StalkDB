//! OpenAPI документация для StalkDB REST API

use utoipa::{OpenApi, ToSchema};
use serde::Serialize;
use std::collections::HashMap;

// Импортируем типы и path-структуры из rest.rs (только для эндпоинтов с #[utoipa::path])
use crate::rest::{
    ApiResponse, BatchOperation, BatchOperationResult, BatchRequest, BatchResult,
    ColumnDefinition, CreateTableRequest, IndexRequest, QueryRequest, SearchRequest,
};

/// OpenAPI спецификация для StalkDB API
#[derive(OpenApi)]
#[openapi(
    paths(
        crate::rest::list_tables,
        crate::rest::create_table,
        crate::rest::execute_query,
        crate::rest::search_fulltext,
        crate::rest::profiling_metrics,
        crate::rest::profiling_bottlenecks,
        crate::rest::profiling_top,
        crate::rest::profiling_critical_paths,
        crate::rest::profiling_stats,
    ),
    components(schemas(
        ApiResponse<String>,
        ApiResponse<Vec<String>>,
        ApiResponse<serde_json::Value>,
        CreateTableRequest,
        ColumnDefinition,
        QueryRequest,
        SearchRequest,
        IndexRequest,
        BatchRequest,
        BatchOperation,
        BatchResult,
        BatchOperationResult,
        SystemHealth,
        HealthStatus,
        ComponentHealth,
        Metrics,
    )),
    tags(
        (name = "health", description = "Health check and monitoring endpoints"),
        (name = "relational", description = "Relational database operations"),
        (name = "keyvalue", description = "Key-value store operations"),
        (name = "fulltext", description = "Full-text search operations"),
        (name = "transactions", description = "Transaction management"),
        (name = "profiling", description = "Query profiling and performance metrics"),
    ),
    info(
        title = "StalkDB API",
        description = "Мультимодальная СУБД API - объединение реляционной, key-value и полнотекстового поиска

## Возможности

- **Реляционная модель**: CRUD операции, SQL запросы, JOIN, агрегация
- **Key-Value хранилище**: Быстрый доступ по ключам, диапазонные запросы, пакетные операции
- **Полнотекстовый поиск**: Индексация документов, булевы запросы, ранжирование результатов
- **Транзакции**: Поддержка ACID транзакций с различными уровнями изоляции

## Примеры использования

### Создание таблицы
```json
POST /api/v1/tables
{
  \"name\": \"users\",
  \"columns\": [
    {\"name\": \"id\", \"data_type\": \"Int32\", \"nullable\": false},
    {\"name\": \"name\", \"data_type\": \"String\", \"nullable\": false}
  ]
}
```

### Выполнение SQL запроса
```json
POST /api/v1/query
{
  \"query\": \"SELECT * FROM users WHERE id > 10 LIMIT 20\"
}
```

### Полнотекстовый поиск
```json
POST /api/v1/ft/search
{
  \"index_name\": \"documents\",
  \"query\": \"rust AND database\",
  \"limit\": 10
}
```
",
        version = "1.0.0",
        contact(
            name = "StalkDB Team",
            url = "https://github.com/your-org/StalkDB"
        ),
        license(
            name = "MIT"
        )
    ),
    servers(
        (url = "http://localhost:8080", description = "Local development server"),
        (url = "https://api.stalkdb.example.com", description = "Production server")
    )
)]
pub struct ApiDoc;

// Схемы для health check
#[derive(Serialize, ToSchema)]
pub struct SystemHealth {
    pub status: HealthStatus,
    pub version: String,
    pub components: HashMap<String, ComponentHealth>,
}

#[derive(Serialize, ToSchema)]
pub enum HealthStatus {
    Healthy,
    Unhealthy,
    Degraded,
}

#[derive(Serialize, ToSchema)]
pub struct ComponentHealth {
    pub status: HealthStatus,
    pub message: String,
    pub last_check: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct Metrics {
    pub uptime_seconds: u64,
    pub requests_total: u64,
    pub errors_total: u64,
}
