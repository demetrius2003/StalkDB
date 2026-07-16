# StalkDB — мультимодальная СУБД на Rust

**StalkDB** объединяет три модели данных в одной системе:

- **Реляционная** (TJ7-RS) — таблицы, JOIN, агрегаты, оконные функции
- **Key-Value** (LStor-RS) — высокопроизводительное KV-хранилище
- **Полнотекстовый поиск** (BH-RS) — индексация и ранжирование (BM25)

Единая точка выполнения SQL — **QueryRouter** (REST, gRPC, WebSocket, встраивание в Rust).

## Статус

**Версия:** 1.0.0

| Проверка | Результат |
|----------|-----------|
| Сборка debug (`cargo build --workspace -j 1`) | ✅ |
| Unit-тесты (`cargo test --workspace --lib`) | ✅ **374** passed |
| Integration (`stalkdb-tests`) | ✅ **109** passed |
| Migrate tool | ✅ 5/5 |
| Reliability smoke | ✅ 6/6 |
| Clippy (`-D warnings`) | ✅ |

| Crate | Unit-тесты |
|-------|------------|
| stalkdb-api | 89 |
| stalkdb-core | 123 |
| stalkdb-fulltext | 74 |
| stalkdb-keyvalue | 30 |
| stalkdb-relational | 58 |

**Post-v1.0:** покрытие ≥80% (CI tarpaulin), репликация, полный release-build на Windows — см. [`TODO_HARDENING.md`](TODO_HARDENING.md).

## Быстрый старт

```bash
cd StalkDB
cargo build -p stalkdb-server -j 1
./target/debug/stalkdb-server    # Windows: target\debug\stalkdb-server.exe
curl http://127.0.0.1:8080/health
```

Пошаговое руководство: **[QUICKSTART.md](QUICKSTART.md)**.

На Windows при `STATUS_ACCESS_VIOLATION` при параллельной сборке:

```powershell
$env:CARGO_BUILD_JOBS=1
cargo build --workspace -j 1
```

Интеграционные тесты на Windows:

```powershell
cargo test -p stalkdb-tests -- --test-threads=1
```

## Архитектура

```
┌─────────────────────────────────────────┐
│      REST API / gRPC / WebSocket        │
└──────────────┬──────────────────────────┘
               │
┌──────────────▼──────────────────────────┐
│      Query Router & SQL Parser          │
└──────────────┬──────────────────────────┘
               │
        ┌──────┼──────┐
        │      │      │
┌───────▼──┐ ┌─▼────┐ ┌───────▼──────────┐
│Relational│ │KeyVal│ │  Full-Text       │
│  Engine  │ │Engine│ │  Search Engine   │
└───────┬──┘ └─┬────┘ └───────┬──────────┘
        │      │              │
        └──────┼──────────────┘
               │
┌──────────────▼──────────────────────────┐
│   Core (WAL, Transactions, Security)    │
└─────────────────────────────────────────┘
```

## Документация

### Начало работы

| Документ | Описание |
|----------|----------|
| [**QUICKSTART.md**](QUICKSTART.md) | Запуск за 10 минут: сборка, REST, SQL, KV |
| [Руководство пользователя](docs/user_guide.md) | Обзор возможностей и сценариев |

### Администрирование и разработка

| Документ | Описание |
|----------|----------|
| [**Руководство администратора**](docs/ADMIN_GUIDE.md) | Установка, конфигурация, TLS, мониторинг, миграции |
| [**Руководство программиста**](docs/PROGRAMMER_GUIDE.md) | Учебник: Rust API, SQL, REST/gRPC/WS, паттерны |

### Справочники

| Документ | Описание |
|----------|----------|
| [Язык запросов](docs/query_language.md) | SQL, KV_TABLE, MATCH, JOIN, оконные функции |
| [Протоколы API](docs/api_protocols.md) | REST, gRPC, WebSocket |
| [API (OpenAPI)](docs/api_documentation.md) | Полный справочник эндпоинтов |
| [Миграции](docs/migration/README.md) | Импорт из TJ7, LStor, BH, CSV, JSON |
| [Архитектура](docs/architecture.md) | Компоненты и потоки данных |

### Планирование и релиз

| Документ | Описание |
|----------|----------|
| [TODO_HARDENING.md](TODO_HARDENING.md) | Активный план hardening |
| [RELEASE_CHECKLIST.md](RELEASE_CHECKLIST.md) | Чеклист релиза v1.0 |
| [CHANGELOG.md](CHANGELOG.md) | История изменений |
| [Статус проекта](docs/project_status_summary.md) | Сводка по готовности |

## Особенности v1.0

- Мультимодальные SQL-запросы: JOIN с `KV_TABLE`, scalar/window subqueries, GROUP BY + HAVING
- Полнотекстовый поиск в SQL: `MATCH(column, 'query')` в WHERE и SELECT
- REST (`/api/v1/*`), Swagger UI (`/swagger-ui`), WebSocket (`/ws`)
- ACID-транзакции, MVCC, уровни изоляции (core)
- JWT/bcrypt/RBAC в core (конфигурация; REST-middleware — post-v1.0)
- TLS для REST (`network.tls`, `STALKDB_TLS_*`)
- Инструмент `stalkdb-migrate` (TJ7, LStor, BH, CSV, JSON)

## Технологии

Rust · Tokio · Axum · Tonic · Serde · nom (SQL) · Criterion · proptest

## Сборка и тесты

```bash
# Сборка
cargo build --workspace -j 1

# Unit-тесты
cargo test --workspace --lib

# Интеграционные
cargo test -p stalkdb-tests -- --test-threads=1

# Пример
cargo run --example basic_usage -p stalkdb-server
```

## Лицензия

GPL-3.0 — см. [LICENSE](LICENSE).

## Контрибьюция

[CONTRIBUTING.md](CONTRIBUTING.md) · [CODE_REVIEW.md](CODE_REVIEW.md)

---

**Последнее обновление документации:** 2026-06-15
