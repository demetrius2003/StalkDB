# Руководство программиста StalkDB

**Учебник по разработке с мультимодальной СУБД StalkDB v1.0**

Документ рассчитан на разработчиков, которые хотят:

- встроить StalkDB в Rust-приложение;
- вызывать базу через REST/gRPC/WebSocket;
- писать мультимодальные SQL-запросы;
- понимать внутреннюю архитектуру для отладки и расширения.

## Содержание

**Часть I — Основы**

1. [Введение](#глава-1-введение)
2. [Структура проекта](#глава-2-структура-проекта)
3. [Первое приложение на Rust](#глава-3-первое-приложение-на-rust)

**Часть II — Модели данных**

4. [Реляционный движок](#глава-4-реляционный-движок)
5. [Key-Value движок](#глава-5-key-value-движок)
6. [Полнотекстовый поиск](#глава-6-полнотекстовый-поиск)

**Часть III — Запросы**

7. [SQL и парсер](#глава-7-sql-и-парсер)
8. [QueryRouter](#глава-8-queryrouter)
9. [Мультимодальные запросы](#глава-9-мультимодальные-запросы)

**Часть IV — Интеграция**

10. [REST API](#глава-10-rest-api)
11. [WebSocket](#глава-11-websocket)
12. [gRPC](#глава-12-grpc)
13. [Транзакции и согласованность](#глава-13-транзакции-и-согласованность)

**Часть V — Практика**

14. [Паттерны и рецепты](#глава-14-паттерны-и-рецепты)
15. [Тестирование](#глава-15-тестирование)
16. [Производительность](#глава-16-производительность)

**Приложения**

- [A. Карта crates](#приложение-a-карта-crates)
- [B. Типы данных](#приложение-b-типы-данных)
- [C. Полезные ссылки](#приложение-c-полезные-ссылки)

---

## Глава 1. Введение

### 1.1. Что такое StalkDB

StalkDB — мультимодальная СУБД на Rust, объединяющая:

| Модель | Crate | Типичные задачи |
|--------|-------|-----------------|
| Реляционная | `stalkdb-relational` | CRUD, отчёты, JOIN |
| Key-Value | `stalkdb-keyvalue` | Кэш, сессии, счётчики |
| Full-Text | `stalkdb-fulltext` | Поиск по тексту, BM25 |

Все три модели доступны через единый **SQL-подобный язык** и **QueryRouter**.

### 1.2. Когда использовать StalkDB

**Подходит:**

- прототипы и сервисы с умеренным объёмом данных в памяти;
- приложения, где нужны SQL + KV + FTS без трёх отдельных БД;
- встраивание СУБД в Rust-сервис (без внешнего процесса).

**Ограничения v1.0:**

- `stalkdb-server` — in-memory при перезапуске;
- gRPC в standalone-сервере не поднимается автоматически;
- JWT на REST — конфиг есть, middleware — post-v1.0.

### 1.3. Путь обучения

```
QUICKSTART → Rust API (главы 3–6) → SQL/QueryRouter (7–9) → REST/WS (10–11) → Практика (14–16)
```

---

## Глава 2. Структура проекта

### 2.1. Workspace

```
StalkDB/
├── crates/
│   ├── core/          # WAL, транзакции, security, config, snapshot
│   ├── relational/    # Таблицы, JOIN, агрегаты, окна
│   ├── keyvalue/      # KV-таблицы, TTL, range scan
│   ├── fulltext/      # HArray, BM25, boolean queries
│   ├── api/           # REST, gRPC, WS, SQL, QueryRouter
│   └── server/        # Бинарник stalkdb-server
├── tests/             # Интеграционные тесты (stalkdb-tests)
├── tools/migrate/     # stalkdb-migrate
└── examples/          # basic_usage
```

### 2.2. Зависимости в Cargo.toml

Минимальный набор для реляционной модели:

```toml
[dependencies]
stalkdb-relational = { path = "../StalkDB/crates/relational" }
stalkdb-core = { path = "../StalkDB/crates/core" }
```

Для полного API-слоя:

```toml
stalkdb-api = { path = "../StalkDB/crates/api" }
tokio = { version = "1", features = ["full"] }
```

### 2.3. Поток выполнения запроса

```mermaid
flowchart LR
    Client[Клиент] --> API[REST / gRPC / WS]
    API --> Router[QueryRouter]
    Router --> Parser[SQL Parser]
    Parser --> Rel[Relational]
    Parser --> KV[Key-Value]
    Parser --> FT[Full-Text]
    Rel --> Result[QueryResult]
    KV --> Result
    FT --> Result
```

---

## Глава 3. Первое приложение на Rust

### 3.1. Создание базы и таблицы

```rust
use stalkdb_relational::{
    column::{Column, DataType},
    database::Database,
    row::Value,
    table::TableSchema,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db = Database::new("app".to_string());

    let schema = TableSchema::new(
        "users".to_string(),
        vec![
            Column::new("id".to_string(), DataType::Int64)
                .with_nullable(false)
                .with_primary_key(true),
            Column::new("name".to_string(), DataType::String(Some(100))),
            Column::new("email".to_string(), DataType::String(Some(255))),
        ],
    );

    db.create_table(schema)?;
    let table = db.get_table("users")?;

    table.insert(vec![
        Value::Int64(1),
        Value::String("Alice".to_string()),
        Value::String("alice@example.com".to_string()),
    ])?;

    println!("Tables: {:?}", db.list_tables()?);
    Ok(())
}
```

### 3.2. Чтение через SQL (QueryRouter)

```rust
use stalkdb_api::rest::RestApiState;
use stalkdb_api::router::{Query, QueryRouter};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let state = RestApiState::new();
    // ... создать таблицу и вставить данные через state.relational_db ...

    let router = QueryRouter::new(state);
    let result = router
        .route(Query {
            query_type: stalkdb_api::router::QueryType::Relational,
            content: "SELECT id, name FROM users WHERE id = 1".to_string(),
        })
        .await?;

    for row in &result.rows {
        println!("{:?}", row);
    }
    Ok(())
}
```

### 3.3. Запуск встроенного HTTP-сервера

Паттерн из `stalkdb-server`:

```rust
use stalkdb_api::rest::{create_router, RestApiState};
use stalkdb_keyvalue::KeyValueStore;
use stalkdb_relational::Database;
use std::sync::Arc;
use tokio::net::TcpListener;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let relational = Arc::new(Database::new("default".to_string()));
    let kv = Arc::new(KeyValueStore::new("default".to_string()));
    kv.start_cleanup_task();

    let state = RestApiState::with_stores(relational, kv);
    let app = create_router(state);

    let listener = TcpListener::bind("127.0.0.1:3000").await?;
    axum::serve(listener, app).await?;
    Ok(())
}
```

---

## Глава 4. Реляционный движок

### 4.1. Схема таблицы

`TableSchema` содержит имя и список `Column`. Каждый столбец:

- `data_type: DataType`
- `nullable`, `primary_key`, `unique`
- опциональный `default`

### 4.2. Вставка и обновление

```rust
let table = db.get_table("users")?;
let row_id = table.insert(vec![
    Value::Int64(2),
    Value::String("Bob".to_string()),
    Value::Null,
])?;
```

Операции `update`, `delete` — через методы `Table` (см. `crates/relational/src/table.rs`).

### 4.3. Фильтрация и JOIN

Низкоуровневый API:

- `Filter` — условия WHERE;
- `join.rs` — hash join между таблицами;
- `aggregate.rs` — GROUP BY, HAVING;
- `window.rs` — `ROW_NUMBER`, `RANK`, `SUM() OVER (...)`.

На практике удобнее выражать это через SQL и QueryRouter.

### 4.4. Snapshot

```rust
let bytes = db.export_snapshot()?;
db.import_snapshot(&bytes)?;
```

Используется в `EngineSnapshotBackend` для мультимодального дампа.

---

## Глава 5. Key-Value движок

### 5.1. Таблицы KV

KV организован в **именованные таблицы** (аналог namespaces):

```rust
use stalkdb_keyvalue::{KeyValue, KeyValueStore};

let store = KeyValueStore::new("default".to_string());
store.create_table("cache".to_string())?;

let table = store.get_table("cache")?;
table.set(
    KeyValue::string("user:1"),
    KeyValue::string("Alice"),
    None, // TTL
)?;
let value = table.get(&KeyValue::string("user:1"))?;
```

### 5.2. TTL и очистка

`KeyValueStore::start_cleanup_task()` запускает фоновую очистку истёкших ключей (как в `stalkdb-server`).

### 5.3. SQL-доступ: KV_TABLE

```sql
SELECT key, value FROM KV_TABLE('cache') WHERE key LIKE 'user:%';

SET 'session:abc' = '{"user_id":1}' IN KV_TABLE('sessions');
GET 'session:abc' FROM KV_TABLE('sessions');
```

---

## Глава 6. Полнотекстовый поиск

### 6.1. Индекс и документ

```rust
use stalkdb_fulltext::{Document, FullTextIndex};

let index = FullTextIndex::new("articles".to_string());
let doc = Document::new("doc1".to_string(), "StalkDB multimodal database".to_string());
index.index_document(&doc)?;

let results = stalkdb_fulltext::search::search(
    &index,
    &stalkdb_fulltext::SearchQuery::new("multimodal".to_string()),
    10,
)?;
```

### 6.2. BM25

Ранжирование реализовано в `crates/fulltext/src/search.rs` (Okapi BM25).

### 6.3. MATCH в SQL

```sql
SELECT title, MATCH(body, 'rust database') AS relevance
FROM articles
WHERE MATCH(body, 'rust') > 0.2
ORDER BY relevance DESC
LIMIT 20;
```

`MATCH` в WHERE фильтрует по порогу релевантности; в SELECT возвращает score для строки.

---

## Глава 7. SQL и парсер

### 7.1. Поддерживаемые операторы

| Категория | Возможности |
|-----------|-------------|
| DDL | `CREATE TABLE`, `DROP TABLE` |
| DML | `INSERT`, `UPDATE`, `DELETE` |
| SELECT | `WHERE`, `ORDER BY`, `LIMIT`, `OFFSET`, `DISTINCT` |
| JOIN | `INNER`, `LEFT`, `RIGHT`, `FULL OUTER`; subquery в FROM |
| Агрегаты | `COUNT`, `SUM`, `AVG`, `MIN`, `MAX`, `GROUP BY`, `HAVING` |
| Окна | `OVER (PARTITION BY ... ORDER BY ...)` |
| Subquery | Scalar, `IN`, `EXISTS`, `ANY`/`ALL` |
| KV | `KV_TABLE('name')`, `SET`/`GET`/`SCAN` |
| FTS | `MATCH(column, 'query')` |

Полный справочник: [query_language.md](query_language.md).

### 7.2. Парсер

Модуль `stalkdb_api::sql` (nom). Пример:

```rust
use stalkdb_api::sql::parse_sql;

let stmt = parse_sql("SELECT * FROM users WHERE id = 1")?;
```

### 7.3. Рендеринг обратно в SQL

`sql_render::render_select_statement` — для отладки и query builder.

---

## Глава 8. QueryRouter

### 8.1. Назначение

`QueryRouter` — **единая точка** выполнения:

- определяет тип запроса (`Relational`, `KeyValue`, `FullText`, `Combined`);
- парсит SQL;
- маршрутизует в движки через `RestApiState`;
- кэширует планы (`QueryCache`);
- профилирует (`Profiler`).

### 8.2. Создание и вызов

```rust
let router = QueryRouter::new(state)
    .with_cache_size(1000)
    .with_cache_ttl(300);

let result = router.route(Query {
    query_type: QueryType::Relational,
    content: "SELECT COUNT(*) FROM users".to_string(),
}).await?;
```

### 8.3. Типичный результат

```rust
pub struct QueryResult {
    pub rows: Vec<Vec<Value>>,  // serde_json::Value в API-слое
    pub columns: Vec<String>,
}
```

### 8.4. Оконные функции после GROUP BY

Router применяет `defer_window` / `apply_deferred_window_pipeline`: сначала агрегация, затем окна — как в стандарте SQL.

---

## Глава 9. Мультимодальные запросы

### 9.1. JOIN реляции с KV

```sql
SELECT u.name, kv.value AS cached_email
FROM users u
INNER JOIN KV_TABLE('user_cache') kv
  ON CAST(kv.key AS INT64) = u.id;
```

### 9.2. Subquery в FROM + JOIN

```sql
SELECT sq.dept, o.amount
FROM (
    SELECT id, dept FROM employees WHERE active = true
) sq
INNER JOIN orders o ON sq.id = o.employee_id;
```

### 9.3. Scalar subquery с корреляцией

```sql
SELECT
    u.name,
    (SELECT COUNT(*) FROM orders o WHERE o.user_id = u.id) AS order_count
FROM users u;
```

### 9.4. GROUP BY + окна + scalar

Комбинации покрыты интеграционными тестами в `tests/query_router_integration_test.rs` — используйте их как живую документацию.

---

## Глава 10. REST API

### 10.1. Базовый URL

```
http://127.0.0.1:8080/api/v1
```

### 10.2. Основные эндпоинты

| Метод | Путь | Действие |
|-------|------|----------|
| GET | `/health` | Health check |
| GET | `/metrics` | Метрики |
| GET/POST | `/api/v1/tables` | Список / создать таблицу |
| GET/POST | `/api/v1/tables/:name/rows` | Читать / вставить |
| POST | `/api/v1/query` | Выполнить SQL |
| PUT/GET/DELETE | `/api/v1/kv/:key` | KV операции |
| POST | `/api/v1/ft/search` | Полнотекстовый поиск |

Полный список: [api_protocols.md](api_protocols.md), Swagger: `/swagger-ui`.

### 10.3. Формат ответа

```json
{
  "success": true,
  "data": { ... },
  "error": null
}
```

### 10.4. Пример на Python

```python
import requests

BASE = "http://127.0.0.1:8080/api/v1"

requests.post(f"{BASE}/tables", json={
    "name": "items",
    "columns": [{"name": "id", "data_type": "INT64", "nullable": False}]
})

requests.post(f"{BASE}/tables/items/rows", json=[{"id": 1}])

r = requests.post(f"{BASE}/query", json={"query": "SELECT * FROM items"})
print(r.json())
```

---

## Глава 11. WebSocket

### 11.1. Подключение

```
ws://127.0.0.1:8080/ws
```

### 11.2. События изменений данных

При `insert` / `update` / `delete` через REST вызывается `broadcast_data_change` — подписчики получают JSON-события с типом операции и именем таблицы.

### 11.3. Когда использовать

- live-дашборды;
- инвалидация кэша на клиенте;
- collaborative UI.

---

## Глава 12. gRPC

### 12.1. Crate

`stalkdb_api::grpc` — сервисы для relational, keyvalue, fulltext (Tonic + prost).

### 12.2. Запуск сервера

```rust
use stalkdb_api::grpc::create_grpc_server;

// create_grpc_server(state, addr).await?
```

Standalone `stalkdb-server` в v1.0 поднимает только REST; gRPC интегрируйте в своё приложение.

### 12.3. Когда предпочесть gRPC

- низкая латентность и бинарный протокол;
- строгие контракты (protobuf);
- внутренняя сеть между микросервисами.

---

## Глава 13. Транзакции и согласованность

### 13.1. REST-транзакции

```bash
TX=$(curl -s -X POST http://127.0.0.1:8080/api/v1/transactions | jq -r '.data.id')
# ... операции с заголовком X-Transaction-Id (если поддерживается клиентом) ...
curl -X POST "http://127.0.0.1:8080/api/v1/transactions/$TX/commit"
```

### 13.2. MVCC и изоляция

`stalkdb-core` реализует MVCC (`mvcc.rs`), уровни изоляции (`isolation.rs`), менеджер блокировок (`lock_manager.rs`).

Конфигурация: `default_isolation`, `mvcc_enabled`.

### 13.3. ConsistencyBackend

`InMemoryConsistencyBackend` проверяет:

- ссылочную целостность;
- согласованность между моделями;
- дрейф full-text индекса.

Полезно при snapshot export/import и диагностике.

---

## Глава 14. Паттерны и рецепты

### 14.1. Кэш профилей пользователей (SQL + KV)

1. Основные данные в таблице `users`.
2. Сериализованный профиль в `KV_TABLE('profiles')` с ключом `user:{id}`.
3. JOIN при чтении или отдельный SQL на KV для hot path.

### 14.2. Каталог с поиском

1. Таблица `products` (цена, категория).
2. Full-text индекс `products_fts` на описании.
3. SQL: `WHERE MATCH(description, $q) > 0.1 AND category = 'books'`.

### 14.3. ETL через migrate

```bash
stalkdb-migrate from-csv -f data.csv -t staging -d default
```

Затем SQL: `INSERT INTO prod SELECT ... FROM staging`.

### 14.4. Сохранение состояния между рестартами

```rust
use stalkdb_api::engine_snapshot::EngineSnapshotBackend;

let backend = EngineSnapshotBackend::new(relational, kv, ft_indexes);
let envelope = backend.export_envelope()?;
let json = serde_json::to_string_pretty(&envelope)?;
std::fs::write("backup.json", json)?;

// После рестарта:
let envelope: stalkdb_core::engine_snapshot::MultimodalSnapshotEnvelope =
    serde_json::from_str(&std::fs::read_to_string("backup.json")?)?;
backend.import_envelope(&envelope)?;
```

---

## Глава 15. Тестирование

### 15.1. Unit-тесты в crate

```bash
cargo test -p stalkdb-relational
cargo test -p stalkdb-api --lib
```

### 15.2. Интеграционные тесты

```bash
cargo test -p stalkdb-tests -- --test-threads=1   # Windows
cargo test -p stalkdb-tests                        # Linux
```

### 15.3. Шаблон теста QueryRouter

См. `tests/query_router_integration_test.rs`:

```rust
fn create_test_router() -> QueryRouter {
    QueryRouter::new(RestApiState::new())
}

#[tokio::test]
async fn my_query_test() {
    let state = RestApiState::new();
    // setup schema + data
    let router = QueryRouter::new(state);
    let result = router.route(Query {
        query_type: QueryType::Relational,
        content: "SELECT 1".to_string(),
    }).await.unwrap();
    assert_eq!(result.columns.len(), 1);
}
```

### 15.4. Property-based тесты

`proptest` в `crates/*/src/proptest_tests.rs` — для парсера SQL и full-text запросов.

---

## Глава 16. Производительность

### 16.1. Query cache

Настройте размер и TTL:

```rust
QueryRouter::new(state).with_cache_size(5000).with_cache_ttl(600)
```

### 16.2. Profiling API

`GET /api/v1/profiling/bottlenecks` — найти медленные участки.

### 16.3. Параллельный executor

`ParallelExecutor` в router — для независимых подзадач (см. `parallel.rs`).

### 16.4. Рекомендации

- Индексируйте колонки в JOIN и WHERE.
- Ограничивайте `LIMIT` на больших выборках.
- Для KV используйте префиксы ключей и `range` вместо полного scan.
- На Windows собирайте с `-j 1` для стабильности CI/локальной разработки.

---

## Приложение A. Карта crates

| Crate | Ответственность |
|-------|-----------------|
| `stalkdb-core` | Config, WAL, snapshot, security, RBAC, MVCC |
| `stalkdb-relational` | Tables, rows, join, aggregate, window |
| `stalkdb-keyvalue` | KV tables, TTL, btree index |
| `stalkdb-fulltext` | HArray trie, BM25, boolean/phrase query |
| `stalkdb-api` | REST, gRPC, WS, SQL parser, QueryRouter |
| `stalkdb-server` | HTTP server binary |

---

## Приложение B. Типы данных

### Реляционные (SQL / REST)

`INT32`, `INT64`, `FLOAT32`, `FLOAT64`, `STRING`, `BOOLEAN`, `TIMESTAMP`, `BLOB`, `JSON`

### KV Value (JSON API)

```json
{"type": "String", "value": "text"}
{"type": "Int64", "value": 42}
```

---

## Приложение C. Полезные ссылки

| Документ | Назначение |
|----------|------------|
| [QUICKSTART.md](../QUICKSTART.md) | Быстрый старт |
| [ADMIN_GUIDE.md](ADMIN_GUIDE.md) | Администрирование |
| [query_language.md](query_language.md) | Синтаксис SQL |
| [api_protocols.md](api_protocols.md) | REST/gRPC/WS |
| [architecture.md](architecture.md) | Архитектура |
| [migration/README.md](migration/README.md) | Миграции |
| [examples/basic_usage.rs](../examples/basic_usage.rs) | Пример REST-сценариев |

---

**Версия:** 1.0.0 · **Дата:** 2026-06-15

*Обратная связь: issues в репозитории с тегом `documentation`.*
