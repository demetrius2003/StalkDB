# StalkDB — быстрый старт

Это руководство поможет за **10–15 минут** собрать сервер, выполнить первые запросы и понять базовые сценарии.

## Требования

- **Rust** 1.70+ ([rustup.rs](https://rustup.rs))
- **Windows / Linux / macOS**
- `curl` или PowerShell `Invoke-RestMethod` для HTTP-запросов

## 1. Сборка

```bash
git clone https://github.com/your-org/StalkDB.git
cd StalkDB
```

### Linux / macOS

```bash
cargo build -p stalkdb-server
```

### Windows

При ошибке `STATUS_ACCESS_VIOLATION` ограничьте параллелизм:

```powershell
$env:CARGO_BUILD_JOBS=1
cargo build -p stalkdb-server -j 1
```

Бинарник: `target\debug\stalkdb-server.exe`

> Release-сборка на Windows может быть нестабильна (зависимости `zstd-sys`, `ring`). Для разработки используйте **debug**.

## 2. Запуск сервера

```bash
# Опционально: конфигурация
# export STALKDB_CONFIG=./config.toml   # Linux/macOS
# $env:STALKDB_CONFIG = ".\config.toml" # Windows

./target/debug/stalkdb-server
```

По умолчанию REST слушает **http://127.0.0.1:8080**.

Проверка:

```bash
curl http://127.0.0.1:8080/health
```

Swagger UI: [http://127.0.0.1:8080/swagger-ui](http://127.0.0.1:8080/swagger-ui)

## 3. Реляционная модель

### Создать таблицу

```bash
curl -X POST http://127.0.0.1:8080/api/v1/tables \
  -H "Content-Type: application/json" \
  -d '{
    "name": "users",
    "columns": [
      {"name": "id", "data_type": "INT64", "nullable": false},
      {"name": "name", "data_type": "STRING", "nullable": true},
      {"name": "email", "data_type": "STRING", "nullable": true}
    ]
  }'
```

PowerShell:

```powershell
$body = @{
  name = "users"
  columns = @(
    @{ name = "id"; data_type = "INT64"; nullable = $false },
    @{ name = "name"; data_type = "STRING"; nullable = $true },
    @{ name = "email"; data_type = "STRING"; nullable = $true }
  )
} | ConvertTo-Json -Depth 5
Invoke-RestMethod -Uri http://127.0.0.1:8080/api/v1/tables -Method Post -Body $body -ContentType "application/json"
```

### Вставить строки

```bash
curl -X POST http://127.0.0.1:8080/api/v1/tables/users/rows \
  -H "Content-Type: application/json" \
  -d '[{"id": 1, "name": "Alice", "email": "alice@example.com"}]'
```

### Прочитать данные

```bash
curl http://127.0.0.1:8080/api/v1/tables/users/rows
```

## 4. SQL-запросы

Универсальный эндпоинт:

```bash
curl -X POST http://127.0.0.1:8080/api/v1/query \
  -H "Content-Type: application/json" \
  -d '{"query": "SELECT name, email FROM users WHERE id = 1"}'
```

Примеры:

```sql
-- Агрегаты
SELECT COUNT(*) FROM users;

-- JOIN
SELECT u.name, o.amount
FROM users u
INNER JOIN orders o ON u.id = o.user_id;

-- KV в SQL
SELECT * FROM KV_TABLE('cache') WHERE key LIKE 'user:%';
```

Полный синтаксис: [docs/query_language.md](docs/query_language.md).

## 5. Key-Value

```bash
# Записать
curl -X PUT http://127.0.0.1:8080/api/v1/kv/user:1 \
  -H "Content-Type: application/json" \
  -d '{"type": "String", "value": "Alice"}'

# Прочитать
curl http://127.0.0.1:8080/api/v1/kv/user:1

# Список ключей
curl "http://127.0.0.1:8080/api/v1/kv?prefix=user:"
```

## 6. Полнотекстовый поиск

```bash
# Создать индекс и добавить документ
curl -X POST http://127.0.0.1:8080/api/v1/ft/index \
  -H "Content-Type: application/json" \
  -d '{
    "name": "articles",
    "document": {
      "id": "doc1",
      "content": "StalkDB multimodal database full text search",
      "metadata": {"title": "Intro"}
    }
  }'

# Поиск
curl -X POST http://127.0.0.1:8080/api/v1/ft/search \
  -H "Content-Type: application/json" \
  -d '{"index": "articles", "query": "multimodal", "limit": 10}'
```

В SQL:

```sql
SELECT title, MATCH(content, 'multimodal') AS score
FROM articles
WHERE MATCH(content, 'database') > 0.1;
```

## 7. WebSocket (уведомления)

Подключение: `ws://127.0.0.1:8080/ws`

При вставке/обновлении/удалении строк сервер рассылает события подписчикам. Подробнее: [docs/api_protocols.md](docs/api_protocols.md#websocket-api).

## 8. Минимальная конфигурация

Создайте `config.toml` рядом с сервером:

```toml
data_dir = "./data"
log_level = "info"

[network]
rest_host = "127.0.0.1"
rest_port = 8080

[security]
auth_enabled = false
jwt_secret = "change-me-in-production"

[storage]
wal_enabled = true
wal_path = "./data/wal"
snapshot_enabled = true
snapshot_path = "./data/snapshots"
```

Запуск:

```bash
STALKDB_CONFIG=./config.toml ./target/debug/stalkdb-server
```

Все переменные окружения: [docs/ADMIN_GUIDE.md](docs/ADMIN_GUIDE.md#переменные-окружения).

## 9. Пример на Rust

```bash
cargo run --example basic_usage -p stalkdb-server
```

Выводит шаблоны REST-запросов для всех трёх моделей.

## 10. Что дальше

| Задача | Документ |
|--------|----------|
| Развёртывание, TLS, мониторинг | [docs/ADMIN_GUIDE.md](docs/ADMIN_GUIDE.md) |
| Rust API, паттерны, учебник | [docs/PROGRAMMER_GUIDE.md](docs/PROGRAMMER_GUIDE.md) |
| Импорт данных | [docs/migration/README.md](docs/migration/README.md) |
| Полный REST/gRPC справочник | [docs/api_protocols.md](docs/api_protocols.md) |

## Важно знать

- Сервер `stalkdb-server` v1.0 хранит данные **в памяти** на время работы процесса. После перезапуска данные нужно загрузить заново или импортировать через `stalkdb-migrate` / программный snapshot API.
- gRPC настроен в конфигурации, но **отдельный gRPC-сервер** в бинарнике `stalkdb-server` пока не поднимается — используйте REST или встраивайте `stalkdb-api` в своё приложение.
- JWT-аутентификация описана в конфигурации; middleware на REST-эндпоинтах — в планах post-v1.0.
