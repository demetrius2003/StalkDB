# Руководство администратора StalkDB

Документ описывает установку, конфигурацию, эксплуатацию и сопровождение **StalkDB v1.0** в production-подобных и dev-средах.

## Содержание

1. [Обзор системы](#1-обзор-системы)
2. [Требования и установка](#2-требования-и-установка)
3. [Запуск и остановка](#3-запуск-и-остановка)
4. [Конфигурация](#4-конфигурация)
5. [Переменные окружения](#5-переменные-окружения)
6. [Сеть и TLS](#6-сеть-и-tls)
7. [Безопасность](#7-безопасность)
8. [Хранение данных и резервное копирование](#8-хранение-данных-и-резервное-копирование)
9. [Миграция данных](#9-миграция-данных)
10. [Мониторинг и диагностика](#10-мониторинг-и-диагностика)
11. [Транзакции и изоляция](#11-транзакции-и-изоляция)
12. [Эксплуатация на Windows](#12-эксплуатация-на-windows)
13. [Устранение неполадок](#13-устранение-неполадок)
14. [Чеклист перед production](#14-чеклист-перед-production)

---

## 1. Обзор системы

### Компоненты

| Компонент | Бинарник / crate | Назначение |
|-----------|------------------|------------|
| HTTP-сервер | `stalkdb-server` | REST API, WebSocket, Swagger UI |
| Миграции | `stalkdb-migrate` | Импорт из TJ7, LStor, BH, CSV, JSON |
| Библиотеки | `stalkdb-*` crates | Встраивание в приложения |

### Модели данных

- **Реляционная** — таблицы, индексы, JOIN, агрегаты
- **Key-Value** — строковые ключи, batch-операции, range scan
- **Full-Text** — индексы документов, BM25-ранжирование

### Важное ограничение v1.0

Бинарник `stalkdb-server` при старте создаёт **in-memory** экземпляры `Database` и `KeyValueStore`. Конфигурация `data_dir`, WAL и snapshot описывает инфраструктуру **core**, но автоматическая загрузка с диска при старте сервера **не выполняется**.

Для персистентности используйте:

- инструмент **`stalkdb-migrate`** для импорта;
- программный **`EngineSnapshotBackend`** (экспорт/импорт envelope);
- собственное приложение на базе crates с явным snapshot.

---

## 2. Требования и установка

### Минимальные требования

| Параметр | Рекомендация |
|----------|--------------|
| CPU | 2+ ядра |
| RAM | 2 GB+ (зависит от объёма данных в памяти) |
| Диск | 1 GB+ для сборки; отдельный том для `data_dir` |
| ОС | Linux (предпочтительно), Windows 10+, macOS |
| Rust | stable ≥ 1.70 |

### Сборка из исходников

```bash
cd StalkDB
cargo build -p stalkdb-server --release -j 1   # Linux
cargo build -p stalkdb-migrate --release -j 1
```

Бинарники:

- `target/release/stalkdb-server`
- `target/release/stalkdb-migrate`

### Windows

```powershell
$env:CARGO_BUILD_JOBS=1
cargo build -p stalkdb-server -j 1
```

Release на Windows может падать на нативных зависимостях — для пилотов используйте **debug**-сборку.

---

## 3. Запуск и остановка

### Интерактивный запуск

```bash
export STALKDB_CONFIG=/etc/stalkdb/config.toml
./stalkdb-server
```

Логи (по умолчанию `RUST_LOG` не задан — используется `tracing` с уровнем из конфига):

```bash
RUST_LOG=stalkdb_server=info,stalkdb_api=debug ./stalkdb-server
```

### systemd (Linux)

`/etc/systemd/system/stalkdb.service`:

```ini
[Unit]
Description=StalkDB multimodal database server
After=network.target

[Service]
Type=simple
User=stalkdb
Group=stalkdb
WorkingDirectory=/opt/stalkdb
Environment=STALKDB_CONFIG=/etc/stalkdb/config.toml
Environment=RUST_LOG=info
ExecStart=/opt/stalkdb/bin/stalkdb-server
Restart=on-failure
RestartSec=5
LimitNOFILE=65536

[Install]
WantedBy=multi-user.target
```

```bash
sudo systemctl daemon-reload
sudo systemctl enable stalkdb
sudo systemctl start stalkdb
sudo systemctl status stalkdb
```

### Остановка

- **Graceful:** `SIGTERM` — завершение Tokio runtime (данные в памяти теряются без предварительного экспорта).
- **Жёсткая:** `SIGKILL` — только при зависании.

Перед остановкой в критичных сценариях экспортируйте данные (см. [§8](#8-хранение-данных-и-резервное-копирование)).

---

## 4. Конфигурация

Конфигурация загружается функцией `load_with_env()`:

1. Файл из `STALKDB_CONFIG` (если задан)
2. Иначе поиск: `./config.toml`, `./stalkdb.toml`, `/etc/stalkdb/config.toml`
3. Переменные окружения `STALKDB_*` переопределяют значения файла
4. При ошибке — **defaults** из `DatabaseConfig::default()`

Поддерживаемые форматы файла: **TOML**, **YAML**, **JSON**.

### Пример production-конфига (TOML)

```toml
data_dir = "/var/lib/stalkdb"
max_wal_size = 104857600          # 100 MB
checkpoint_interval = 300
max_connections = 500
enable_logging = true
log_level = "info"

[storage]
wal_enabled = true
wal_path = "/var/lib/stalkdb/wal"
snapshot_enabled = true
snapshot_path = "/var/lib/stalkdb/snapshots"
max_snapshots = 10

[transactions]
default_isolation = "read_committed"
max_transactions = 2000
mvcc_enabled = true

[security]
auth_enabled = true
jwt_secret = "REPLACE_WITH_LONG_RANDOM_SECRET"
jwt_expiration_seconds = 3600
encryption_enabled = false

[network]
rest_enabled = true
rest_host = "0.0.0.0"
rest_port = 8080
grpc_enabled = true
grpc_host = "127.0.0.1"
grpc_port = 9090

[network.tls]
enabled = true
cert_file = "/etc/stalkdb/tls/server.crt"
key_file = "/etc/stalkdb/tls/server.key"
# chain_file = "/etc/stalkdb/tls/chain.pem"
```

### Значения по умолчанию

| Параметр | Default |
|----------|---------|
| `data_dir` | `./data` |
| `rest_host` | `127.0.0.1` |
| `rest_port` | `8080` |
| `grpc_port` | `9090` |
| `default_isolation` | `read_committed` |
| `auth_enabled` | `true` |
| `jwt_expiration_seconds` | `3600` |
| TLS | выключен |

### Валидация

При загрузке вызывается `validate_config`:

- допустимые уровни изоляции: `read_uncommitted`, `read_committed`, `repeatable_read`, `serializable`
- при `tls.enabled = true` — обязательны существующие `cert_file` и `key_file`
- `jwt_secret` не должен оставаться дефолтным, если `auth_enabled = true` (предупреждение в логах)

---

## 5. Переменные окружения

Все переменные имеют префикс **`STALKDB_`**.

### Общие

| Переменная | Описание |
|------------|----------|
| `STALKDB_CONFIG` | Путь к файлу конфигурации |
| `STALKDB_DATA_DIR` | Каталог данных |
| `STALKDB_MAX_WAL_SIZE` | Макс. размер WAL (байты) |
| `STALKDB_CHECKPOINT_INTERVAL` | Интервал checkpoint (сек) |
| `STALKDB_MAX_CONNECTIONS` | Лимит соединений |
| `STALKDB_LOG_LEVEL` | `trace`, `debug`, `info`, `warn`, `error` |
| `STALKDB_ENABLE_LOGGING` | `true` / `false` |

### Storage

| Переменная | Описание |
|------------|----------|
| `STALKDB_WAL_ENABLED` | WAL вкл/выкл |
| `STALKDB_WAL_PATH` | Путь к WAL |
| `STALKDB_SNAPSHOT_ENABLED` | Snapshot вкл/выкл |
| `STALKDB_SNAPSHOT_PATH` | Каталог snapshot |
| `STALKDB_MAX_SNAPSHOTS` | Хранить N последних snapshot |

### Транзакции

| Переменная | Описание |
|------------|----------|
| `STALKDB_DEFAULT_ISOLATION` | Уровень изоляции по умолчанию |
| `STALKDB_MAX_TRANSACTIONS` | Макс. одновременных транзакций |
| `STALKDB_MVCC_ENABLED` | MVCC вкл/выкл |

### Безопасность

| Переменная | Описание |
|------------|----------|
| `STALKDB_AUTH_ENABLED` | Аутентификация |
| `STALKDB_JWT_SECRET` | Секрет HS256 |
| `STALKDB_JWT_EXPIRATION` | TTL токена (сек) |
| `STALKDB_ENCRYPTION_ENABLED` | Шифрование at-rest |
| `STALKDB_ENCRYPTION_KEY` | Ключ шифрования |

### Сеть

| Переменная | Описание |
|------------|----------|
| `STALKDB_REST_ENABLED` | REST API |
| `STALKDB_REST_HOST` | Bind address |
| `STALKDB_REST_PORT` | Порт REST |
| `STALKDB_GRPC_ENABLED` | gRPC (конфиг) |
| `STALKDB_GRPC_HOST` | Bind gRPC |
| `STALKDB_GRPC_PORT` | Порт gRPC |

### TLS

| Переменная | Описание |
|------------|----------|
| `STALKDB_TLS_ENABLED` | `true` / `false` |
| `STALKDB_TLS_CERT_FILE` | PEM сертификат |
| `STALKDB_TLS_KEY_FILE` | PEM приватный ключ |
| `STALKDB_TLS_CHAIN_FILE` | Цепочка (опционально) |

---

## 6. Сеть и TLS

### REST API

- Базовый URL: `http://<host>:<port>/api/v1`
- Health: `GET /health`
- Metrics: `GET /metrics`
- Swagger: `GET /swagger-ui`
- WebSocket: `GET /ws` (upgrade)

### Привязка к интерфейсу

| Сценарий | `rest_host` |
|----------|-------------|
| Только localhost | `127.0.0.1` |
| Внутренняя сеть | `0.0.0.0` или IP интерфейса |
| За reverse proxy | `127.0.0.1` + nginx/traefik TLS termination |

### TLS (встроенный HTTPS)

1. Получите сертификат (Let's Encrypt, внутренний CA).
2. Включите в конфиге или через env (см. выше).
3. Сервер логирует: `listening on ... (HTTPS/TLS)`.

Проверка:

```bash
curl -k https://127.0.0.1:8080/health
```

### gRPC

Параметры `grpc_*` присутствуют в конфигурации и в crate `stalkdb-api::grpc`, но **standalone `stalkdb-server` не поднимает gRPC-порт** в v1.0. Для gRPC встраивайте `create_grpc_server` в своё приложение или используйте REST.

### Reverse proxy (nginx)

```nginx
upstream stalkdb {
    server 127.0.0.1:8080;
}

server {
    listen 443 ssl;
    server_name db.example.com;

    ssl_certificate     /etc/ssl/certs/db.crt;
    ssl_certificate_key /etc/ssl/private/db.key;

    location / {
        proxy_pass http://stalkdb;
        proxy_http_version 1.1;
        proxy_set_header Host $host;
        proxy_set_header X-Real-IP $remote_addr;
    }

    location /ws {
        proxy_pass http://stalkdb;
        proxy_http_version 1.1;
        proxy_set_header Upgrade $http_upgrade;
        proxy_set_header Connection "upgrade";
    }
}
```

---

## 7. Безопасность

### JWT и пользователи (core)

Модуль `stalkdb_core::security` реализует:

- регистрацию пользователей с **bcrypt**-хешем пароля;
- выпуск и проверку **JWT (HS256)**;
- сессии с `jti` для отзыва.

Конфигурация: секция `[security]` / `STALKDB_JWT_*`.

### RBAC

`stalkdb_core::rbac` — роли и разрешения на уровне библиотеки.

### REST middleware (v1.0)

**Важно:** в v1.0 REST-роутер **не применяет** JWT-middleware ко всем эндпоинтам. Для изолированных сред отключите `auth_enabled` или ограничьте доступ firewall/reverse proxy.

План post-v1.0: единый auth layer на `/api/v1/*`.

### Рекомендации

1. Смените `jwt_secret` на криптостойкий ключ (≥ 32 байта случайных данных).
2. Не экспонируйте `0.0.0.0` без TLS и сетевой изоляции.
3. Ограничьте `/metrics` и `/api/v1/profiling/*` внутренней сетью.
4. Регулярно запускайте `cargo audit` (есть в CI).

---

## 8. Хранение данных и резервное копирование

### Модель персистентности v1.0

| Механизм | Где | Статус в server |
|----------|-----|-----------------|
| In-memory engines | `stalkdb-server` | ✅ активно |
| WAL | `stalkdb-core` | конфигурируется, не подключён к server startup |
| Snapshot (core) | `SnapshotManager` | конфигурируется |
| Engine snapshot | `EngineSnapshotBackend` | API в crate, не REST |

### Резервное копирование

**Вариант A — экспорт через migrate (JSON/файлы)**

Используйте исходные форматы миграции или промежуточный JSON (см. [§9](#9-миграция-данных)).

**Вариант B — программный snapshot**

Из Rust-приложения:

```rust
use stalkdb_api::engine_snapshot::EngineSnapshotBackend;
// backend.export_envelope() -> сохранить JSON на диск
// backend.import_envelope(&envelope) -> восстановить
```

**Вариант C — регулярный дамп через REST**

Скрипт опрашивает `/api/v1/tables`, выгружает строки и KV-ключи. Подходит для небольших объёмов.

### Восстановление после сбоя

1. Развернуть новый экземпляр `stalkdb-server`.
2. Импортировать данные через `stalkdb-migrate` или `import_envelope`.
3. Проверить `/health` и выборочные запросы.

---

## 9. Миграция данных

Инструмент: **`stalkdb-migrate`**

```bash
stalkdb-migrate --help
```

### Команды

| Команда | Источник |
|---------|----------|
| `from-tj7` | TJ7 database |
| `from-lstor` | LStor store |
| `from-bh` | BH index |
| `from-csv` | CSV → таблица |
| `from-json` | JSON → таблица |

Пример CSV:

```bash
stalkdb-migrate from-csv \
  --file ./users.csv \
  --table users \
  --database default
```

Подробные сценарии: [docs/migration/README.md](migration/README.md).

---

## 10. Мониторинг и диагностика

### Health check

```bash
curl http://127.0.0.1:8080/health
```

Ответ включает статус компонентов (relational, keyvalue, fulltext).

### Prometheus metrics

```bash
curl http://127.0.0.1:8080/metrics
```

Интегрируйте в Prometheus/Grafana на стороне scrape-конфига.

### Profiling API

| Endpoint | Назначение |
|----------|------------|
| `GET /api/v1/profiling/metrics` | Метрики запросов |
| `GET /api/v1/profiling/bottlenecks` | Узкие места |
| `GET /api/v1/profiling/top` | Топ операций |
| `GET /api/v1/profiling/critical-paths` | Критические пути |
| `GET /api/v1/profiling/stats` | Сводная статистика |

### Логирование

- Уровень: `log_level` / `STALKDB_LOG_LEVEL`
- Дополнительно: `RUST_LOG=stalkdb_api=debug,stalkdb_core=info`

### Нагрузочное тестирование

В репозитории есть Criterion-бенчмарки и `#[ignore]` stress-тесты (weekly CI). Для своих сценариев используйте `wrk`, `k6` или `hey` против `/api/v1/query`.

---

## 11. Транзакции и изоляция

REST API:

```bash
# Начать
curl -X POST http://127.0.0.1:8080/api/v1/transactions

# Зафиксировать
curl -X POST http://127.0.0.1:8080/api/v1/transactions/{id}/commit

# Откатить
curl -X POST http://127.0.0.1:8080/api/v1/transactions/{id}/rollback
```

Уровень изоляции по умолчанию задаётся `default_isolation`. MVCC включается флагом `mvcc_enabled`.

Лимит одновременных транзакций: `max_transactions`.

---

## 12. Эксплуатация на Windows

### Сборка

```powershell
$env:CARGO_BUILD_JOBS=1
cargo build -p stalkdb-server -j 1
```

### Тесты

```powershell
cargo test --workspace --lib
cargo test -p stalkdb-tests -- --test-threads=1
```

### Запуск как служба

Используйте NSSM или `sc create` с путём к `stalkdb-server.exe` и `STALKDB_CONFIG`.

### Известные проблемы

- Параллельная сборка: `STATUS_ACCESS_VIOLATION` — ограничьте `-j 1`.
- Release build может быть нестабилен — предпочитайте debug для dev.
- Пути в конфиге: используйте `C:\\stalkdb\\data` или прямые слэши.

---

## 13. Устранение неполадок

| Симптом | Возможная причина | Действие |
|---------|-------------------|----------|
| `Address already in use` | Порт занят | Смените `rest_port` или освободите порт |
| `REST API is disabled` | `rest_enabled = false` | Включите REST в конфиге |
| TLS validation error | Неверные пути PEM | Проверьте `cert_file`, `key_file` |
| Пустые данные после рестарта | In-memory server | Импорт / snapshot |
| `400` на SQL | Синтаксис | См. [query_language.md](query_language.md) |
| Медленные JOIN | Большие таблицы в памяти | Профилирование `/api/v1/profiling/*` |
| Тесты падают на Windows | Параллелизм | `--test-threads=1` |

### Диагностический минимум

```bash
curl -v http://127.0.0.1:8080/health
curl -v http://127.0.0.1:8080/api/v1/tables
RUST_LOG=debug ./stalkdb-server 2>&1 | tee stalkdb.log
```

---

## 14. Чеклист перед production

- [ ] Уникальный `jwt_secret`, `auth_enabled` согласован с политикой доступа
- [ ] TLS или reverse proxy с HTTPS
- [ ] `rest_host` не шире необходимого
- [ ] Firewall: только доверенные подсети
- [ ] Процедура backup/restore проверена на staging
- [ ] Мониторинг `/health` и `/metrics`
- [ ] Лимиты `max_connections`, `max_transactions`
- [ ] План обновления версии (см. [CHANGELOG.md](../CHANGELOG.md))
- [ ] Документированы зависимости от in-memory модели v1.0

---

**См. также:** [QUICKSTART.md](../QUICKSTART.md) · [PROGRAMMER_GUIDE.md](PROGRAMMER_GUIDE.md) · [api_protocols.md](api_protocols.md)

**Версия документа:** 1.0.0 · **Дата:** 2026-06-15
