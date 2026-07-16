# TODO: Приведение StalkDB в порядок

**Дата:** 2026-06-15  
**Область:** только `StalkDB/`  
**Цель:** исправить ошибки, устранить архитектурные неточности, дописать недоделанное, усилить тестирование и подготовить проект к стабильному релизу v1.0.

**Источник правды после синхронизации:** этот файл + `RELEASE_CHECKLIST.md` (для релиза).

---

## Текущее состояние (факт, не по отчётам)

| Критерий | Статус |
|----------|--------|
| Компиляция `cargo build --workspace` | ✅ **Проходит** (2026-06-15) |
| Unit-тесты `cargo test --workspace --lib` | ✅ **367/367** |
| Integration `fulltext_sql` MATCH+ORDER BY | ✅ **6/6** (2026-06-15) |
| Версия в `Cargo.toml` | `1.0.0` |
| Git-репозиторий в корне workspace | ✅ Инициализирован (коммит — вручную) |
| `TODO` в Rust-коде | **29** маркеров в **9** файлах |
| Fuzzing в CI | ✅ Weekly workflow `fuzz-smoke` (nightly, 60s/target) |
| Покрытие в CI | ⚠️ `continue-on-error: true` |

**Вывод:** MVP по функциональности близок, но проект **не в «релизном» состоянии** до устранения блокеров ниже.

---

## Приоритеты

| Уровень | Смысл | Срок |
|---------|-------|------|
| **P0** | Блокирует сборку/CI/релиз | 1–3 дня |
| **P1** | Ошибки и архитектурные дыры, влияющие на корректность | 1–2 недели |
| **P2** | Недоделанные фичи, заявленные в API/доках | 2–4 недели |
| **P3** | Тестирование и качество | параллельно P1–P2 |
| **P4** | Релизная гигиена и документация | 3–5 дней после P0–P1 |
| **P5** | Post-MVP (масштабирование, глубокие оптимизации) | после v1.0 |

---

## P0 — Блокеры (сделать первым)

### P0.1. Починить компиляцию `stalkdb-core`

- [x] **`crates/core/src/cross_model_transaction.rs`** — явно типизировать `prepare_errors`, `commit_errors`, `rollback_errors` как `Vec<String>`.
- [x] Обновить тесты `CrossModelOperation::*` (поля `old_value`, `result`) в integration/e2e/isolation тестах.
- [x] Починить компиляцию `join.rs`, `router.rs`, `openapi.rs`, `stalkdb-server` (TLS/rustls 0.21).
- [x] Исправить unit-тесты: `lock_manager`, `subquery`, `proptest_tests` (relational/keyvalue).
- [x] Зафиксировать baseline: `cargo test --workspace --lib` → **294 passed** (см. `RELEASE_CHECKLIST.md`).

**Критерий готовности:** чистая сборка debug + release на Windows/Linux/macOS.

### P0.2. Синхронизировать документацию с реальностью

- [x] Обновить `README.md`, `RELEASE_CHECKLIST.md` — актуальные цифры тестов и статус релиза.
- [x] Обновить `MVP_STATUS_ANALYSIS.md`, `RELEASE_VERIFICATION_REPORT.md`, `docs/project_status_summary.md`.
- [x] Активный план: **`TODO_HARDENING.md`** + `RELEASE_CHECKLIST.md`.
- [x] Hash join: реализован в `relational/join.rs` (README обновлён).

### P0.3. CI как gate, а не декорация

- [x] Убрать `continue-on-error: true` у coverage job **или** вынести coverage в отдельный необязательный workflow → coverage помечен `(non-blocking)`.
- [x] Добавить в CI job `cargo test --workspace --lib` и `cargo test -p stalkdb-tests`.
- [x] Добавить `cargo build --release` в test job.
- [x] Зафиксировать минимальный порог: **сборка + все тесты без `#[ignore]` = зелёный PR** (smoke stress/perf/reliability в CI)

---

## P1 — Ошибки и архитектурные неточности

### P1.1. Core: надёжность и персистентность (критично для СУБД)

Модули заявлены как готовые, но содержат заглушки — это **архитектурный разрыв** между документацией и реализацией.

| Файл | Проблема | Что сделать |
|------|----------|-------------|
| `crates/core/src/snapshot.rs` | `create_snapshot_data` пишет `SNAPSHOT_DATA`, не состояние storage | ✅ JSON snapshot key/value (hex) через `Storage::list_keys` / `read` |
| `crates/core/src/snapshot.rs` | `restore_snapshot_data` не восстанавливает данные | ✅ `clear_all` + restore entries; ✅ `engines.json` для multimodal; ✅ `metadata.tables` из engines payload |
| `crates/core/src/engine_snapshot.rs` | — | ✅ `MultimodalSnapshotEnvelope` + `ENGINES_SNAPSHOT_FILE` |
| `crates/core/src/wal.rs` | `truncate()` — пустая заглушка | ✅ Перезапись файла, записи с sequence > N |
| `crates/core/src/wal.rs` | `read_last_sequence` всегда `0` | ✅ Чтение из length-prefixed WAL (+ legacy fallback) |
| `crates/core/src/error_recovery.rs` | recovery возвращает `Ok(true)` без реального восстановления | ✅ `recover_storage()` — snapshot + `wal.replay_to_storage()` |
| `crates/core/src/mvcc.rs` | `abort()` не удаляет версии транзакции | ✅ `purge_transaction_versions` по `created_by == tx_id` |
| `crates/core/src/encryption.rs` | encrypt/decrypt = pass-through | ✅ AES-256-GCM и ChaCha20-Poly1305 через `ring` (nonce \|\| ciphertext+tag) |
| `crates/core/src/consistency.rs` | все проверки и repair — заглушки | ✅ `ConsistencyBackend` + `InMemoryConsistencyBackend`; engine adapter в `stalkdb-api/consistency_backend.rs` |

**Архитектурная рекомендация:** trait `StorageSnapshot` / `RecoverableStorage` в `core::storage` — частично реализовано через `MultimodalSnapshotEnvelope` + `EngineSnapshotBackend`.

### P1.2. Core: безопасность

- [x] **`crates/core/src/security.rs`** — JWT HS256 через `jsonwebtoken` (claims `sub/exp/iat/jti`); сессии для logout/revocation.
- [x] **TLS** — `stalkdb-server`: bind на `network.rest_host`/`rest_port`; TLS из `network.tls` + env (`STALKDB_TLS_*`); `runner::serve_tls` / `tls::load_tls_config`; валидация путей cert/key в `validate_config`; unit + handshake тесты.

### P1.3. Core: кросс-модельные транзакции (2PC)

- [x] **`crates/core/src/cross_model_transaction.rs`** — trait-бэкенды + `CrossModelEngines`; commit/rollback вызывают движки
- [x] Подключить `relational_tm`, `keyvalue_tm`, `fulltext_tm` — begin/commit/rollback на фазах 2PC
- [x] Связать с `ConsistencyManager` — проверка required rules при `ConsistencyLevel::Strong`
- [x] Интеграционные тесты с реальными движками (commit + rollback при ошибке commit)

### P1.4. Relational: корректность агрегации и оптимизатора

- [x] **`crates/relational/src/aggregate.rs`** — `compute_aggregate` использует индексы из `TableSchema`; добавлен тест GROUP BY.
- [x] **`crates/relational/src/optimizer.rs`** — `extract_index_condition` сверяет `column` с `column_index` через схему.
- [x] **`crates/relational/src/filter.rs`** — полный SQL LIKE (`%`, `_`, escape `\`).
- [x] **`crates/relational/src/filter.rs`** — `Equals` с Int32 колонкой и Int64 литералом из SQL-парсера.

### P1.5. API: паритет REST / gRPC / WebSocket

| Компонент | Проблема | Действие |
|-----------|----------|----------|
| `crates/api/src/grpc/services.rs` | `execute_sql` → `Status::unimplemented` | ✅ Маршрутизация через `QueryRouter` |
| `crates/api/src/grpc/services.rs` | `query_rows` без Filter | ✅ `parse_table_filter` + `table.select` |
| `crates/api/src/grpc/services.rs` | `String` data type case-sensitive | ✅ `to_uppercase()` для STRING(n) |
| `crates/api/src/grpc/services.rs` | search без пагинации (`has_more: false`) | ✅ offset/limit + `has_more` в одном stream-ответе |
| `crates/api/src/websocket.rs` | Subscribe/Unsubscribe/Query — заглушки | ✅ Query через `QueryRouter`; subscribe/unsubscribe; push insert/update через `broadcast_data_change` |
| `crates/api/src/query_builder.rs` | упрощённый AST для оконных функций, MATCH, subquery alias | ✅ `WindowFunction`/`Match` AST; alias subquery/JOIN из парсера; валидация колонок subquery FROM + KV JOIN (`sq.col`, `kv.key`) |
| `crates/api/src/router.rs` | Subquery в FROM не выполнялся | ✅ `sql_render` + рекурсивный `route_relational`; JOIN с subquery FROM (INNER/LEFT + KV); integration test |
| `crates/api/src/sql_render.rs` | JOIN/GROUP BY/HAVING не рендерились | ✅ Полный рендер JOIN (вкл. KV_TABLE), GROUP BY, HAVING, агрегаты |
| `crates/api/src/rest.rs` | Subquery в REST отклонялись | ✅ Делегирование в `QueryRouter` (subquery, KV_TABLE, JOIN, GROUP BY, агрегаты) |
| `crates/api/src/sql.rs` | ORDER BY/GROUP BY/HAVING не парсились после FROM | ✅ Исправлено: не съедать пробел перед ключевыми словами |
| `crates/api/src/sql.rs` | HAVING `COUNT(*) > N` и `GROUP BY sq.col` не парсились | ✅ `having_condition` + `qualified_identifier` в GROUP BY |
| `crates/api/src/router.rs` | Пустой результат MATCH фильтровал все строки | ✅ Исправлено: фильтр только при непустом doc_ids |

**Архитектурная рекомендация:** единая точка выполнения запросов — `QueryRouter::route()`; REST/gRPC/WS — адаптеры. ✅ SQL через router в REST, gRPC `ExecuteSQL`, WebSocket query.

### P1.6. Key-Value

- [x] **`crates/keyvalue/src/cache.rs`** — `hit_rate` через счётчики hit/miss (`AtomicU64`).

### P1.7. Инструмент миграции

- [x] **`tools/migrate/src/main.rs`** — TJ7/LStor/BH через JSON export (`tj7_export.json`, `lstor_export.json`, `bh_export.json`); бинарные форматы legacy — только справочник.
- [x] Реализованы **CSV** и **JSON** → relational `Database`.
- [x] Тесты: CSV, JSON, TJ7, LStor, BH (**5/5**).

---

## P2 — Недоделанная функциональность (продолжить реализацию)

### P2.1. SQL и Query Layer

- [x] Correlated subqueries — парсер WHERE (`EXISTS`, `IN (SELECT…)`, `col = col`); корреляция через `correlation.rs` + `outer_table_schema` в router.
- [x] Валидация AST в `query_builder.rs` — `validate_column_exists` с контекстом FROM/JOIN/алиасов; Window/MATCH/partition/order columns.
- [x] Оконные функции: `relational::window` подключён к `QueryRouter` (ROW_NUMBER/RANK/DENSE_RANK + агрегаты OVER); PARTITION BY / ORDER BY; **после GROUP BY/агрегатов** (`defer_window`).
- [x] Scalar subquery в SELECT с GROUP BY-only (без агрегатов/окон).
- [x] Scalar + GROUP BY + aggregates; window + scalar; window + GROUP BY + scalar (`correlation_row` для коррелированных подзапросов).
- [x] Scalar subquery в SELECT: `(SELECT …) [AS alias]`; per-row выполнение + кэш некоррелированных; корреляция через `correlation.rs`.
- [x] WHERE `ANY`/`ALL` subqueries: `score > ANY (SELECT …)` с полем `compare_op` в `Condition::Subquery`.
- [x] GROUP BY + aggregates на subquery FROM (без JOIN); `COUNT(*)` в парсере агрегатов.
- [x] HAVING на subquery FROM (`COUNT(*) > N` и др. агрегаты); `GROUP BY` с qualified-именами (`sq.dept`).
- [x] GROUP BY + JOIN + HAVING на subquery FROM (router + integration test).
- [x] GROUP BY без агрегатов на subquery FROM (`SELECT dept … GROUP BY dept`); с JOIN (`sq JOIN d … GROUP BY sq.dept`).
- [x] MATCH в SELECT: `SelectColumnAst::Match`, per-query score cache, PK-based document key; WHERE `MATCH(col,'q') [> N]` через `Condition::FullTextMatch`.

### P2.2. Full-Text

- [x] BM25 ранжирование (Okapi BM25, k1=1.2, b=0.75; заменяет TF-IDF в `search.rs`).
- [ ] Полная Trie-структура HArray (отложено, но базовая версия должна быть стабильна).
- [x] Metadata документов в gRPC `IndexDocument` (`map<string,string>` → `Document::metadata`, JSON-parse для значений).

### P2.3. Транзакции и изоляция

- [x] `crates/core/src/lock_manager.rs` — множественные Shared на ключ, upgrade S→X, `acquire` + `detect_deadlock`, `resolve_deadlock`/`force_release` (11 unit-тестов).
- [x] MVCC: purge версий при `abort()` (P1.1).
- [ ] MVCC: агрессивная очистка старых версий (post-MVP).

### P2.4. Масштабирование (явно post-v1.0)

Не блокирует v1.0, но зафиксировать в roadmap:

- [ ] Репликация, шардирование, кластеризация — **не в scope v1.0**.
- [ ] Инкрементальные snapshot, сжатие snapshot.
- [ ] Кэширование индексов, оптимизация подзапросов, flamegraph-интеграция.

---

## P3 — Тестирование (максимальный приоритет)

### P3.1. Немедленные действия

- [x] После P0.1: прогнать полный suite и записать актуальные цифры в `RELEASE_CHECKLIST.md` (2026-06-15: **374** unit, **109** integration в stalkdb-tests; migrate 5/5; на Windows полный `cargo test -p stalkdb-tests` падает с ACCESS_VIOLATION — гонять по `--test` с `--test-threads=1`).
- [x] Добавить CI badge / секцию в README с реальным статусом сборки (badge — placeholder URL до публикации репо).
- [x] `cargo clippy --workspace --lib -- -D warnings` — проходит (2026-06-15: все lib crate'ы)

### P3.2. Пробелы в покрытии (что тестируется слабо или формально)

| Область | Сейчас | Нужно |
|---------|--------|-------|
| WebSocket | ✅ query + E2E TCP; REST insert/update/delete → `broadcast_data_change` | — |
| gRPC SQL | ✅ `execute_sql` + subquery FROM (`grpc_integration_test`) | — |
| Snapshot/WAL recovery | Unit + integration `recovery_integration_test` | ✅ snapshot + WAL replay после clear |
| Encryption | ✅ round-trip AES/ChaCha + tamper test | — |
| ConsistencyManager | ✅ In-memory + engine-backed; repair duplicate FK/cross-model/fulltext на движках | — |
| Cross-model 2PC | ✅ Тесты с реальными движками | — |
| Aggregate GROUP BY | Unit + multi-column schema test | — |
| `tools/migrate` | ✅ 5/5 (CSV/JSON/TJ7/LStor/BH) | — |

### P3.3. Расширить property-based и fuzzing

- [x] **proptest** — `crates/core/src/proptest_tests.rs` (WAL bincode round-trip, Serializer binary/zstd).
- [x] **proptest** — `crates/fulltext/src/proptest_tests.rs` (boolean query parser; нашёл и исправлен UTF-8 panic на `NOT `).
- [x] **proptest** — `crates/api/src/proptest_tests.rs` (SQL parse → build_ast идемпотентность).
- [x] **cargo fuzz** в weekly workflow (nightly, 60s/target): `fuzz_sql_parser`, `fuzz_serialization`, `fuzz_fulltext_search`, `fuzz_cross_model_transaction`.
- [x] Добавить fuzz target для `cross_model_transaction` prepare/commit валидации (`CrossModelTransactionManager::validate_operation`).

### P3.4. Нагрузочные и надёжностные тесты

- [x] Smoke-тесты в CI-пакете: `stress_test` (insert 1s/2 users), `performance_benchmark` (50 inserts), `reliability_tests` (snapshot recovery).
- [x] `tests/stress/`, `tests/performance/` — smoke в CI; extended `#[ignore]` в weekly workflow (`.github/workflows/weekly.yml`).
- [ ] `tests/reliability/` (chaos, fault_injection) — extended сценарии в weekly (smoke уже в CI).
- [x] `tests/release_tests.rs` — job `release-tests` в `release.yml` (`cargo test --release -- --ignored` после сборки бинарника в `release/`).

### P3.5. Покрытие кода

- [x] Зафиксировать процесс baseline: `COVERAGE_BASELINE.md` + CI job `coverage` (tarpaulin, non-blocking).
- [ ] Запустить `cargo tarpaulin --workspace` в CI и записать цифры в `COVERAGE_BASELINE.md` (локально Windows: rustc 1.90 vs tarpaulin 0.35 → CI only).
- [ ] Цель v1.0: **≥ 80%** по `core`, `relational`, `api` (критичные crate'ы).
- [ ] Не считать покрытыми: тесты, которые проверяют заглушки (consistency, encryption pass-through) — сначала исправить код, потом тест.

### P3.6. Регрессионные тесты на найденные баги

Уже исправленные баги (из `TODO_МУЛЬТИМОДАЛЬНАЯ_СУБД.md` §6.3.3) — убедиться, что тесты остались и проходят:

Уже исправленные баги — тесты присутствуют в suite:

- [x] UPDATE/DELETE с WHERE (`integration_test`)
- [x] SELECT с WHERE/LIMIT/OFFSET (`integration_test`)
- [x] KV_TABLE WHERE/range (`kv_table_sql_integration_test`)
- [x] Full-text boolean / SQL MATCH (`fulltext_sql_integration_test`)
- [x] JOIN с алиасами и KV_TABLE (`kv_table_sql_integration_test::test_relational_join_kv_table_with_aliases`)
- [x] NULL в KeyValue конвертации — `kv_table_sql_integration_test::test_kv_table_null_value_conversion`
- [x] LRU eviction в QueryCache — unit в `query_cache.rs::test_cache_lru_eviction`

---

## P4 — Релизная гигиена (после P0–P1)

- [x] Обновить версию `0.1.0` → `1.0.0` во всех `Cargo.toml` workspace.
- [x] Инициализировать git, настроить `.gitignore` (`Cargo.lock` в репозитории, `target/` исключён).
- [x] Создать `CHANGELOG.md` с реальным списком изменений (секция `[1.0.0]`).
- [x] `cargo audit` — CI job `security` (`.github/workflows/ci.yml`) + `release.yml` audit job.
- [x] Проверить `examples/basic_usage.rs` — `[[example]]` в `stalkdb-server/Cargo.toml`; `cargo run --example basic_usage -p stalkdb-server`.
- [ ] Подпись релизов, GitHub Release — workflow `release.yml` (audit + artifacts + `softprops/action-gh-release`); тег `v1.0.0` вручную.

---

## P5 — Post-MVP (не блокирует v1.0)

См. также `docs/OPTIMIZATION_ROADMAP.md`.

- [ ] Репликация / шардирование / кластеризация
- [ ] Полная Trie HArray
- [ ] Инкрементальные snapshot
- [ ] Сравнительные бенчмарки с TJ7/LStor/BH
- [ ] Тесты на 1B ключей
- [ ] B-tree итераторы для KV
- [ ] Автоматический deploy (CD)

---

## Карта `TODO` в исходниках (43 маркера)

### `crates/core` (20)

| Файл | Кол-во | Суть |
|------|--------|------|
| `consistency.rs` | 0 | ✅ `ConsistencyBackend`: uniqueness, FK, cross-model, fulltext + repair |
| `encryption.rs` | 0 | ✅ ring AES-256-GCM / ChaCha20-Poly1305 |
| `error_recovery.rs` | 0 | ✅ `recover_storage` |
| `snapshot.rs` | 0 | ✅ JSON save/restore для `Storage`; ✅ `metadata.tables` из relational/kv/fulltext engines |
| `wal.rs` | 0 | ✅ truncate + replay_to_storage |
| `mvcc.rs` | 0 | ✅ purge при abort |

### `crates/api` (13)

| Файл | Кол-во | Суть |
|------|--------|------|
| `query_builder.rs` | 0 | AST окон/MATCH/subquery alias ✅; валидация колонок по схеме + subquery FROM/KV JOIN ✅ |
| `grpc/services.rs` | 3 | filter, pagination, search highlights |
| `websocket.rs` | 3 | Subscribe, unsubscribe, query |
| `router.rs` | 0 | subquery FROM ✅; JOIN + subquery FROM (INNER/LEFT/RIGHT/FULL + KV) ✅; scalar SELECT ✅; ANY/ALL ✅; GROUP BY/HAVING subquery FROM ✅; MATCH SELECT/WHERE ✅; GROUP BY-only subquery FROM (+JOIN) ✅; ORDER BY string/bool/null compare ✅; window после GROUP BY/agg ✅; scalar + GROUP BY/agg/window combos ✅ |

### `crates/relational` (4)

| Файл | Кол-во | Суть |
|------|--------|------|
| `aggregate.rs` | 3 | Индексы колонок из схемы |
| `optimizer.rs` | 0 | ✅ column vs column_index |

### Прочее (6)

| Файл | Кол-во | Суть |
|------|--------|------|
| `tools/migrate/main.rs` | 0 | ✅ CSV/JSON/TJ7/LStor/BH JSON export |
| `keyvalue/cache.rs` | 1 | hit_rate |

---

## Рекомендуемый порядок работ (спринты)

### Спринт 1 (3–5 дней): «Снова зелёный»

1. P0.1 — починить компиляцию  
2. P0.3 — CI gate  
3. P3.1 — baseline тестов  
4. P0.2 — синхронизация docs  

### Спринт 2 (1–2 недели): «Корректность ядра»

1. P1.4 — aggregate/optimizer  
2. P1.1 — snapshot/WAL/recovery (минимальный рабочий путь) ✅  
3. P1.3 — cross-model transactions с движками ✅  
4. P3.2 — тесты на persistence и aggregate  

### Спринт 3 (1–2 недели): «Паритет API»

1. P1.5 — gRPC search pagination + WS push ✅ (частично: query_builder/router мёртвый код — открыто)  
2. P1.6 — cache metrics ✅  
3. P3.2 — E2E gRPC/WS тесты  

### Спринт 4 (1 неделя): «Релиз»

1. P4 — версия, changelog, audit  
2. P3.4 — release/stress smoke в CI  
3. Финальный прогон `RELEASE_CHECKLIST.md`  

---

## Definition of Done (v1.0)

Проект считается «в порядке» для релиза v1.0, когда:

- [ ] `cargo build --workspace --release` — без ошибок
- [ ] `cargo test --workspace` — без падений (кроме явно помеченных `#[ignore]` release-only)
- [x] `cargo clippy --all-targets --all-features -- -D warnings` — без предупреждений (2026-06-15)
- [x] Документация синхронизирована с фактическим статусом (`README`, `RELEASE_CHECKLIST`, `project_status_summary`, `CHANGELOG`)
- [x] REST / gRPC / WS выполняют SQL через один `QueryRouter`
- [x] Snapshot + WAL recovery восстанавливают данные в integration-тесте (`recovery_integration_test`)
- [x] Aggregate GROUP BY корректен на multi-column таблицах (`test_aggregate_group_by_multi_column`, `test_group_by_multi_column_on_table`)
- [ ] Покрытие ≥ 80% на core/relational/api
- [x] CHANGELOG + версия 1.0.0; `cargo audit` — CI `security` + `release.yml` audit job

---

## Связанные документы

| Документ | Роль |
|----------|------|
| `TODO_HARDENING.md` | **Активный план работ** (этот файл) |
| `RELEASE_CHECKLIST.md` | Чеклист релиза |
| `docs/OPTIMIZATION_ROADMAP.md` | Post-MVP оптимизации |
| `docs/BEST_PRACTICES.md` | Стандарты разработки |
| `../TODO_NEW.md` | Архив задач v2.0 (не дублировать без сверки) |

---

**Последнее обновление:** 2026-06-15  
**Следующий пересмотр:** после закрытия P0 (компиляция + CI)
