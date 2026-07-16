# Документация протоколов API StalkDB

## Обзор

StalkDB предоставляет три основных протокола для взаимодействия с базой данных:
- **REST API** - HTTP/JSON протокол для веб-приложений
- **gRPC API** - бинарный протокол на основе Protocol Buffers для высокопроизводительных приложений
- **WebSocket API** - протокол для real-time уведомлений и подписок

---

## 📋 СОДЕРЖАНИЕ

1. [REST API](#rest-api)
2. [gRPC API](#grpc-api)
3. [WebSocket API](#websocket-api)
4. [Аутентификация](#аутентификация)
5. [Обработка ошибок](#обработка-ошибок)
6. [Примеры использования](#примеры-использования)

---

## REST API

### Базовый URL

```
http://localhost:8080/api/v1
```

### Формат запросов и ответов

Все запросы и ответы используют JSON формат. Стандартный формат ответа:

```json
{
  "success": true,
  "data": { ... },
  "error": null
}
```

Формат ошибки:

```json
{
  "success": false,
  "data": null,
  "error": "Error message"
}
```

### HTTP коды состояния

- `200 OK` - успешный запрос
- `201 Created` - ресурс создан
- `400 Bad Request` - неверный запрос
- `404 Not Found` - ресурс не найден
- `500 Internal Server Error` - внутренняя ошибка сервера

### Реляционные операции

#### Создание таблицы

**POST** `/api/v1/tables`

**Request Body:**
```json
{
  "name": "users",
  "columns": [
    {
      "name": "id",
      "data_type": "INT64",
      "nullable": false
    },
    {
      "name": "name",
      "data_type": "STRING",
      "nullable": false
    },
    {
      "name": "email",
      "data_type": "STRING",
      "nullable": true
    }
  ]
}
```

**Response:**
```json
{
  "success": true,
  "data": {
    "message": "Table 'users' created successfully"
  }
}
```

#### Список таблиц

**GET** `/api/v1/tables`

**Response:**
```json
{
  "success": true,
  "data": {
    "tables": ["users", "products", "orders"]
  }
}
```

#### Информация о таблице

**GET** `/api/v1/tables/{name}`

**Response:**
```json
{
  "success": true,
  "data": {
    "name": "users",
    "columns": 3,
    "column_details": [
      {
        "name": "id",
        "data_type": "INT64",
        "nullable": false
      },
      {
        "name": "name",
        "data_type": "STRING",
        "nullable": false
      },
      {
        "name": "email",
        "data_type": "STRING",
        "nullable": true
      }
    ]
  }
}
```

#### Удаление таблицы

**DELETE** `/api/v1/tables/{name}`

**Response:**
```json
{
  "success": true,
  "data": "Table 'users' deleted"
}
```

#### Вставка строк

**POST** `/api/v1/tables/{name}/rows`

**Request Body:**
```json
{
  "rows": [
    {
      "values": [1, "John Doe", "john@example.com"]
    },
    {
      "values": [2, "Jane Smith", "jane@example.com"]
    }
  ]
}
```

**Response:**
```json
{
  "success": true,
  "data": {
    "inserted": 2,
    "row_ids": [1, 2]
  }
}
```

#### Запрос строк

**GET** `/api/v1/tables/{name}/rows?limit=10&offset=0`

**Query Parameters:**
- `limit` (optional) - максимальное количество строк
- `offset` (optional) - смещение для пагинации
- `filter` (optional) - фильтр (SQL WHERE условие)

**Response:**
```json
{
  "success": true,
  "data": [
    {
      "id": 1,
      "values": [1, "John Doe", "john@example.com"]
    },
    {
      "id": 2,
      "values": [2, "Jane Smith", "jane@example.com"]
    }
  ]
}
```

#### Получение строки по ID

**GET** `/api/v1/tables/{name}/rows/{id}`

**Response:**
```json
{
  "success": true,
  "data": {
    "id": 1,
    "values": [1, "John Doe", "john@example.com"]
  }
}
```

#### Обновление строки

**PUT** `/api/v1/tables/{name}/rows/{id}`

**Request Body:**
```json
{
  "values": [1, "John Updated", "john.new@example.com"]
}
```

**Response:**
```json
{
  "success": true,
  "data": {
    "message": "Row updated successfully"
  }
}
```

#### Удаление строки

**DELETE** `/api/v1/tables/{name}/rows/{id}`

**Response:**
```json
{
  "success": true,
  "data": "Row deleted successfully"
}
```

#### Выполнение SQL запроса

**POST** `/api/v1/query`

**Request Body:**
```json
{
  "query": "SELECT * FROM users WHERE age > 25"
}
```

**Response:**
```json
{
  "success": true,
  "data": {
    "rows": [
      {
        "id": 1,
        "values": [1, "John Doe", 30]
      }
    ],
    "columns": ["id", "name", "age"]
  }
}
```

### Key-Value операции

#### Установка значения

**PUT** `/api/v1/kv/{key}`

**Request Body:**
```json
{
  "value": "some value",
  "table": "cache",
  "ttl": 3600
}
```

**Response:**
```json
{
  "success": true,
  "data": {
    "message": "Value set successfully"
  }
}
```

#### Получение значения

**GET** `/api/v1/kv/{key}?table=cache`

**Response:**
```json
{
  "success": true,
  "data": {
    "key": "user:123",
    "value": "some value"
  }
}
```

#### Удаление значения

**DELETE** `/api/v1/kv/{key}?table=cache`

**Response:**
```json
{
  "success": true,
  "data": "Key deleted successfully"
}
```

#### Список ключей

**GET** `/api/v1/kv?table=cache&prefix=user:`

**Query Parameters:**
- `table` (optional) - имя таблицы
- `prefix` (optional) - префикс для фильтрации ключей

**Response:**
```json
{
  "success": true,
  "data": {
    "keys": ["user:1", "user:2", "user:3"]
  }
}
```

#### Диапазон ключей

**GET** `/api/v1/kv/range?table=cache&start=user:1&end=user:100`

**Query Parameters:**
- `table` (optional) - имя таблицы
- `start` (optional) - начальный ключ
- `end` (optional) - конечный ключ
- `limit` (optional) - максимальное количество результатов

**Response:**
```json
{
  "success": true,
  "data": [
    {
      "key": "user:1",
      "value": "value1"
    },
    {
      "key": "user:2",
      "value": "value2"
    }
  ]
}
```

#### Пакетные операции

**POST** `/api/v1/kv/batch`

**Request Body:**
```json
{
  "table": "cache",
  "operations": [
    {
      "operation": "set",
      "key": "key1",
      "value": "value1"
    },
    {
      "operation": "get",
      "key": "key2"
    },
    {
      "operation": "delete",
      "key": "key3"
    }
  ]
}
```

**Response:**
```json
{
  "success": true,
  "data": {
    "results": [
      {
        "success": true,
        "key": "key1",
        "value": null
      },
      {
        "success": true,
        "key": "key2",
        "value": "value2"
      },
      {
        "success": true,
        "key": "key3",
        "value": null
      }
    ]
  }
}
```

### Full-Text Search операции

#### Индексация документа

**POST** `/api/v1/ft/index`

**Request Body:**
```json
{
  "index_name": "articles",
  "document_id": "doc1",
  "fields": {
    "title": "Database Performance",
    "content": "This article discusses database performance optimization techniques."
  },
  "metadata": {
    "author": "John Doe",
    "date": "2024-01-01"
  }
}
```

**Response:**
```json
{
  "success": true,
  "data": {
    "message": "Document indexed successfully"
  }
}
```

#### Поиск

**POST** `/api/v1/ft/search`

**Request Body:**
```json
{
  "index_name": "articles",
  "query": "database performance",
  "limit": 10,
  "offset": 0
}
```

**Response:**
```json
{
  "success": true,
  "data": {
    "results": [
      {
        "document_id": "doc1",
        "score": 0.95,
        "highlights": [
          "This article discusses <em>database</em> <em>performance</em> optimization"
        ]
      }
    ],
    "total": 1
  }
}
```

### Транзакции

#### Начало транзакции

**POST** `/api/v1/transactions`

**Request Body:**
```json
{
  "isolation_level": "read_committed"
}
```

**Isolation Levels:**
- `read_uncommitted`
- `read_committed` (по умолчанию)
- `repeatable_read`
- `serializable`

**Response:**
```json
{
  "success": true,
  "data": {
    "transaction_id": 123,
    "isolation_level": "read_committed",
    "status": "active"
  }
}
```

#### Коммит транзакции

**POST** `/api/v1/transactions/{id}/commit`

**Response:**
```json
{
  "success": true,
  "data": {
    "message": "Transaction committed successfully"
  }
}
```

#### Откат транзакции

**POST** `/api/v1/transactions/{id}/rollback`

**Response:**
```json
{
  "success": true,
  "data": {
    "message": "Transaction rolled back successfully"
  }
}
```

### Системные endpoints

#### Health Check

**GET** `/health`

**Response:**
```json
{
  "status": "healthy",
  "version": "1.0.0",
  "uptime": 3600
}
```

#### Метрики

**GET** `/metrics`

**Response:**
```json
{
  "requests_total": 1000,
  "requests_per_second": 10.5,
  "average_latency_ms": 25.3
}
```

---

## gRPC API

### Базовый URL

```
http://localhost:50051
```

### Сервисы

StalkDB предоставляет четыре основных gRPC сервиса:

1. **RelationalService** - операции с реляционными данными
2. **KeyValueService** - операции с key-value данными
3. **FullTextService** - операции полнотекстового поиска
4. **TransactionService** - управление транзакциями

### RelationalService

#### CreateTable

Создание таблицы.

**Request:**
```protobuf
message CreateTableRequest {
    string name = 1;
    repeated ColumnDefinition columns = 2;
}

message ColumnDefinition {
    string name = 1;
    string data_type = 2;
    bool nullable = 3;
}
```

**Response:**
```protobuf
message CreateTableResponse {
    bool success = 1;
    string message = 2;
}
```

#### ListTables

Получение списка таблиц.

**Request:**
```protobuf
message ListTablesRequest {}
```

**Response:**
```protobuf
message ListTablesResponse {
    repeated string tables = 1;
}
```

#### GetTable

Получение информации о таблице.

**Request:**
```protobuf
message GetTableRequest {
    string name = 1;
}
```

**Response:**
```protobuf
message GetTableResponse {
    string name = 1;
    repeated ColumnDefinition columns = 2;
    int64 row_count = 3;
}
```

#### DropTable

Удаление таблицы.

**Request:**
```protobuf
message DropTableRequest {
    string name = 1;
}
```

**Response:**
```protobuf
message DropTableResponse {
    bool success = 1;
    string message = 2;
}
```

#### InsertRow

Вставка строки.

**Request:**
```protobuf
message InsertRowRequest {
    string table_name = 1;
    repeated Value values = 2;
}
```

**Response:**
```protobuf
message InsertRowResponse {
    bool success = 1;
    int64 row_id = 2;
    string message = 3;
}
```

#### GetRow

Получение строки по ID.

**Request:**
```protobuf
message GetRowRequest {
    string table_name = 1;
    int64 row_id = 2;
}
```

**Response:**
```protobuf
message GetRowResponse {
    bool success = 1;
    repeated Value values = 2;
}
```

#### UpdateRow

Обновление строки.

**Request:**
```protobuf
message UpdateRowRequest {
    string table_name = 1;
    int64 row_id = 2;
    repeated Value values = 3;
}
```

**Response:**
```protobuf
message UpdateRowResponse {
    bool success = 1;
    string message = 2;
}
```

#### DeleteRow

Удаление строки.

**Request:**
```protobuf
message DeleteRowRequest {
    string table_name = 1;
    int64 row_id = 2;
}
```

**Response:**
```protobuf
message DeleteRowResponse {
    bool success = 1;
    string message = 2;
}
```

#### QueryRows (Streaming)

Запрос строк с потоковой передачей результатов.

**Request:**
```protobuf
message QueryRowsRequest {
    string table_name = 1;
    string filter = 2;
    int32 limit = 3;
    int32 offset = 4;
}
```

**Response (Stream):**
```protobuf
message QueryRowsResponse {
    repeated Value values = 1;
}
```

#### ExecuteSQL (Streaming)

Выполнение SQL запроса с потоковой передачей результатов.

**Request:**
```protobuf
message SQLRequest {
    string query = 1;
}
```

**Response (Stream):**
```protobuf
message SQLResponse {
    repeated RowData rows = 1;
    bool has_more = 2;
}

message RowData {
    repeated Value values = 1;
}
```

### KeyValueService

#### Set

Установка значения.

**Request:**
```protobuf
message SetRequest {
    string key = 1;
    Value value = 2;
    string table = 3;
    int64 ttl = 4; // TTL в секундах, 0 = без истечения
}
```

**Response:**
```protobuf
message SetResponse {
    bool success = 1;
    string message = 2;
}
```

#### Get

Получение значения.

**Request:**
```protobuf
message GetRequest {
    string key = 1;
    string table = 2;
}
```

**Response:**
```protobuf
message GetResponse {
    bool success = 1;
    Value value = 2;
}
```

#### Delete

Удаление значения.

**Request:**
```protobuf
message DeleteRequest {
    string key = 1;
    string table = 2;
}
```

**Response:**
```protobuf
message DeleteResponse {
    bool success = 1;
    string message = 2;
}
```

#### Batch

Пакетные операции.

**Request:**
```protobuf
message BatchRequest {
    repeated BatchOperation operations = 1;
    string table = 2;
}

message BatchOperation {
    string operation = 1; // "set", "get", "delete"
    string key = 2;
    Value value = 3;
}
```

**Response:**
```protobuf
message BatchResponse {
    repeated BatchResult results = 1;
}

message BatchResult {
    bool success = 1;
    string key = 2;
    Value value = 3;
    string error = 4;
}
```

#### Range (Streaming)

Диапазон ключей с потоковой передачей.

**Request:**
```protobuf
message RangeRequest {
    string table = 1;
    string start = 2;
    string end = 3;
    int32 limit = 4;
}
```

**Response (Stream):**
```protobuf
message RangeResponse {
    string key = 1;
    Value value = 2;
}
```

### FullTextService

#### IndexDocument

Индексация документа.

**Request:**
```protobuf
message IndexDocumentRequest {
    string index_name = 1;
    string document_id = 2;
    map<string, string> fields = 3;
    map<string, string> metadata = 4;
}
```

**Response:**
```protobuf
message IndexDocumentResponse {
    bool success = 1;
    string message = 2;
}
```

#### Search (Streaming)

Поиск с потоковой передачей результатов.

**Request:**
```protobuf
message SearchRequest {
    string index_name = 1;
    string query = 2;
    int32 limit = 3;
    int32 offset = 4;
}
```

**Response (Stream):**
```protobuf
message SearchResponse {
    repeated SearchResult results = 1;
    bool has_more = 2;
}

message SearchResult {
    string document_id = 1;
    double score = 2;
    repeated string highlights = 3;
}
```

#### DeleteDocument

Удаление документа из индекса.

**Request:**
```protobuf
message DeleteDocumentRequest {
    string index_name = 1;
    string document_id = 2;
}
```

**Response:**
```protobuf
message DeleteDocumentResponse {
    bool success = 1;
    string message = 2;
}
```

### TransactionService

#### BeginTransaction

Начало транзакции.

**Request:**
```protobuf
message BeginTransactionRequest {
    IsolationLevel isolation_level = 1;
}

enum IsolationLevel {
    READ_UNCOMMITTED = 0;
    READ_COMMITTED = 1;
    REPEATABLE_READ = 2;
    SERIALIZABLE = 3;
}
```

**Response:**
```protobuf
message BeginTransactionResponse {
    bool success = 1;
    uint64 transaction_id = 2;
    string status = 3;
}
```

#### CommitTransaction

Коммит транзакции.

**Request:**
```protobuf
message CommitTransactionRequest {
    uint64 transaction_id = 1;
}
```

**Response:**
```protobuf
message CommitTransactionResponse {
    bool success = 1;
    string message = 2;
}
```

#### RollbackTransaction

Откат транзакции.

**Request:**
```protobuf
message RollbackTransactionRequest {
    uint64 transaction_id = 1;
}
```

**Response:**
```protobuf
message RollbackTransactionResponse {
    bool success = 1;
    string message = 2;
}
```

#### GetTransactionStatus

Получение статуса транзакции.

**Request:**
```protobuf
message GetTransactionStatusRequest {
    uint64 transaction_id = 1;
}
```

**Response:**
```protobuf
message GetTransactionStatusResponse {
    bool success = 1;
    string status = 2; // "active", "committed", "rolled_back"
    IsolationLevel isolation_level = 3;
}
```

### Типы данных Value

```protobuf
message Value {
    oneof value {
        int32 int32_value = 1;
        int64 int64_value = 2;
        float float32_value = 3;
        double float64_value = 4;
        string string_value = 5;
        bool bool_value = 6;
        bytes blob_value = 7;
        NullValue null_value = 8;
    }
}

enum NullValue {
    NULL_VALUE = 0;
}
```

---

## WebSocket API

### Подключение

**URL:** `ws://localhost:8080/ws`

### Формат сообщений

Все сообщения передаются в формате JSON.

### Типы сообщений

#### Subscribe

Подписка на изменения таблицы.

**Request:**
```json
{
  "type": "subscribe",
  "table": "users",
  "model": "relational"
}
```

**Response:**
```json
{
  "type": "notification",
  "event": "subscribed",
  "table": "users",
  "data": {
    "status": "ok"
  }
}
```

**Параметры:**
- `table` - имя таблицы для подписки
- `model` - тип модели: `"relational"`, `"keyvalue"`, `"fulltext"`

#### Unsubscribe

Отписка от изменений.

**Request:**
```json
{
  "type": "unsubscribe",
  "table": "users"
}
```

#### Query

Выполнение запроса через WebSocket.

**Request:**
```json
{
  "type": "query",
  "query": "SELECT * FROM users WHERE age > 25"
}
```

**Response:**
```json
{
  "type": "query_response",
  "data": {
    "rows": [
      {
        "id": 1,
        "values": [1, "John Doe", 30]
      }
    ]
  }
}
```

#### Notification

Уведомление об изменении данных (отправляется сервером).

**Message:**
```json
{
  "type": "notification",
  "event": "insert",
  "table": "users",
  "data": {
    "id": 1,
    "values": [1, "John Doe", "john@example.com"]
  }
}
```

**Типы событий:**
- `insert` - вставка новой строки
- `update` - обновление строки
- `delete` - удаление строки
- `subscribed` - подтверждение подписки

#### Error

Сообщение об ошибке.

**Message:**
```json
{
  "type": "error",
  "message": "Table not found"
}
```

### Пример использования

```javascript
// Подключение
const ws = new WebSocket('ws://localhost:8080/ws');

// Подписка на изменения
ws.send(JSON.stringify({
  type: 'subscribe',
  table: 'users',
  model: 'relational'
}));

// Обработка уведомлений
ws.onmessage = (event) => {
  const message = JSON.parse(event.data);
  
  if (message.type === 'notification') {
    console.log('Change detected:', message.event, message.data);
  } else if (message.type === 'error') {
    console.error('Error:', message.message);
  }
};

// Выполнение запроса
ws.send(JSON.stringify({
  type: 'query',
  query: 'SELECT * FROM users'
}));

// Отписка
ws.send(JSON.stringify({
  type: 'unsubscribe',
  table: 'users'
}));
```

---

## АУТЕНТИФИКАЦИЯ

### REST API

Аутентификация через JWT токены в заголовке `Authorization`:

```
Authorization: Bearer <token>
```

### gRPC API

Аутентификация через metadata:

```rust
let mut request = Request::new(req);
request.metadata_mut().insert(
    "authorization",
    format!("Bearer {}", token).parse().unwrap()
);
```

### WebSocket API

Аутентификация через query параметры при подключении:

```
ws://localhost:8080/ws?token=<jwt_token>
```

Или через заголовки при upgrade запросе.

---

## ОБРАБОТКА ОШИБОК

### REST API

Ошибки возвращаются в стандартном формате:

```json
{
  "success": false,
  "data": null,
  "error": "Error message"
}
```

### gRPC API

Ошибки возвращаются через gRPC Status:

```rust
Status::invalid_argument("Invalid request")
Status::not_found("Resource not found")
Status::internal("Internal server error")
```

### WebSocket API

Ошибки отправляются как сообщения типа `error`:

```json
{
  "type": "error",
  "message": "Error description"
}
```

### Коды ошибок

- `INVALID_ARGUMENT` - неверные параметры запроса
- `NOT_FOUND` - ресурс не найден
- `ALREADY_EXISTS` - ресурс уже существует
- `PERMISSION_DENIED` - недостаточно прав
- `UNAUTHENTICATED` - требуется аутентификация
- `INTERNAL` - внутренняя ошибка сервера

---

## ПРИМЕРЫ ИСПОЛЬЗОВАНИЯ

### REST API - Создание и использование таблицы

```bash
# Создание таблицы
curl -X POST http://localhost:8080/api/v1/tables \
  -H "Content-Type: application/json" \
  -d '{
    "name": "users",
    "columns": [
      {"name": "id", "data_type": "INT64", "nullable": false},
      {"name": "name", "data_type": "STRING", "nullable": false},
      {"name": "email", "data_type": "STRING", "nullable": true}
    ]
  }'

# Вставка данных
curl -X POST http://localhost:8080/api/v1/tables/users/rows \
  -H "Content-Type: application/json" \
  -d '{
    "rows": [
      {"values": [1, "John Doe", "john@example.com"]}
    ]
  }'

# Запрос данных
curl http://localhost:8080/api/v1/tables/users/rows

# SQL запрос
curl -X POST http://localhost:8080/api/v1/query \
  -H "Content-Type: application/json" \
  -d '{
    "query": "SELECT * FROM users WHERE name LIKE \"John%\""
  }'
```

### gRPC - Использование RelationalService

```rust
use tonic::Request;
use stalkdb::relational_service_client::RelationalServiceClient;
use stalkdb::{CreateTableRequest, ColumnDefinition};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut client = RelationalServiceClient::connect("http://localhost:50051").await?;
    
    // Создание таблицы
    let request = Request::new(CreateTableRequest {
        name: "users".to_string(),
        columns: vec![
            ColumnDefinition {
                name: "id".to_string(),
                data_type: "INT64".to_string(),
                nullable: false,
            },
            ColumnDefinition {
                name: "name".to_string(),
                data_type: "STRING".to_string(),
                nullable: false,
            },
        ],
    });
    
    let response = client.create_table(request).await?;
    println!("Response: {:?}", response);
    
    Ok(())
}
```

### WebSocket - Real-time подписки

```javascript
const ws = new WebSocket('ws://localhost:8080/ws');

// Подписка на изменения
ws.onopen = () => {
  ws.send(JSON.stringify({
    type: 'subscribe',
    table: 'users',
    model: 'relational'
  }));
};

// Обработка уведомлений
ws.onmessage = (event) => {
  const msg = JSON.parse(event.data);
  
  switch (msg.type) {
    case 'notification':
      if (msg.event === 'insert') {
        console.log('New user inserted:', msg.data);
      } else if (msg.event === 'update') {
        console.log('User updated:', msg.data);
      } else if (msg.event === 'delete') {
        console.log('User deleted:', msg.data);
      }
      break;
    case 'error':
      console.error('Error:', msg.message);
      break;
  }
};
```

---

## ВЕРСИОНИРОВАНИЕ

### REST API

Версия указывается в пути: `/api/v1/...`

При изменении API создаётся новая версия: `/api/v2/...`

### gRPC API

Версионирование через package name в proto файлах:

```protobuf
package stalkdb.v1;
```

### WebSocket API

Версионирование через query параметр:

```
ws://localhost:8080/ws?v=1
```

---

## ОГРАНИЧЕНИЯ

### Текущие ограничения версии 1.0:

1. **Размер запроса** - максимальный размер запроса: 10MB
2. **Таймауты** - таймаут запроса: 30 секунд
3. **Потоковые запросы** - максимальное количество одновременных потоков: 100
4. **WebSocket соединения** - максимальное количество одновременных соединений: 1000

---

## ЛУЧШИЕ ПРАКТИКИ

### REST API

1. **Используйте правильные HTTP методы:**
   - GET для чтения
   - POST для создания
   - PUT для обновления
   - DELETE для удаления

2. **Используйте пагинацию:**
   ```
   GET /api/v1/tables/users/rows?limit=100&offset=0
   ```

3. **Используйте фильтрацию:**
   ```
   GET /api/v1/tables/users/rows?filter=age>25
   ```

### gRPC API

1. **Используйте streaming для больших результатов:**
   - QueryRows для больших выборок
   - ExecuteSQL для больших результатов
   - Range для больших диапазонов

2. **Используйте batch операции:**
   - Batch для множественных операций
   - Уменьшает количество round-trips

### WebSocket API

1. **Обрабатывайте ошибки:**
   ```javascript
   ws.onerror = (error) => {
     console.error('WebSocket error:', error);
   };
   ```

2. **Переподключение:**
   ```javascript
   function connect() {
     const ws = new WebSocket('ws://localhost:8080/ws');
     ws.onclose = () => {
       setTimeout(connect, 1000); // Переподключение через 1 секунду
     };
   }
   ```

3. **Heartbeat:**
   ```javascript
   setInterval(() => {
     if (ws.readyState === WebSocket.OPEN) {
       ws.send(JSON.stringify({ type: 'ping' }));
     }
   }, 30000);
   ```

---

## ДОПОЛНИТЕЛЬНЫЕ РЕСУРСЫ

- [API Documentation](./api_documentation.md) - общая документация API
- [Query Language](./query_language.md) - документация языка запросов
- [User Guide](./user_guide.md) - руководство пользователя
- [Architecture](./architecture.md) - архитектура системы

---

**Версия документа:** 1.0  
**Последнее обновление:** [Дата]

