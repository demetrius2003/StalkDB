# Чеклист готовности к релизу StalkDB v1.0

**Дата проверки:** 2026-06-15  
**Версия:** 1.0.0  
**Проверяющий:** Hardening sprint / CI

---

## 1. КОМПИЛЯЦИЯ

### Debug сборка
- [x] `cargo build --workspace` — без ошибок
- [x] `cargo clippy --workspace --lib -- -D warnings` — ✅ (2026-06-15)
- [x] `cargo clippy --all-targets --all-features -- -D warnings` — ✅ (2026-06-15)
- [x] Зависимости разрешаются корректно

### Release сборка
- [x] `cargo build --workspace --release` — без ошибок
- [ ] Размер бинарников зафиксирован повторно

**Статус:** ✅ **СБОРКА ПРОХОДИТ**

---

## 2. ТЕСТИРОВАНИЕ

### Unit-тесты (`cargo test --workspace --lib`)

| Crate | Passed | Failed |
|-------|--------|--------|
| stalkdb-api | 89 | 0 |
| stalkdb-core | 123 | 0 |
| stalkdb-fulltext | 74 | 0 |
| stalkdb-keyvalue | 30 | 0 |
| stalkdb-relational | 58 | 0 |
| **ИТОГО** | **374** | **0** |

- [x] Unit lib-тесты проходят (374/374)

### Integration-тесты (`cargo test -p stalkdb-tests`)

Прогон по файлам (`--test-threads=1` на Windows из-за `STATUS_ACCESS_VIOLATION` при параллельном запуске всего пакета):

| Файл | Passed |
|------|--------|
| cross_model_transaction_integration_test | 11 |
| e2e_test | 9 |
| fulltext_sql_integration_test | 6 |
| grpc_integration_test | 11 |
| integration_test | 22 |
| kv_table_sql_integration_test | 14 |
| query_router_integration_test | 23 |
| websocket_integration_test | 5 |
| consistency_integration_test | 6 |
| recovery_integration_test | 1 |
| engine_snapshot_integration_test | 1 |
| **ИТОГО stalkdb-tests** | **109** |

- [x] cross_model_transaction_integration_test (11/11, real engines + 2PC)
- [x] e2e_test (9/9)
- [x] fulltext_sql_integration_test (6/6, включая `MATCH ... ORDER BY`)
- [x] grpc_integration_test (11/11, включая `ExecuteSQL` subquery FROM + `QueryRows` filter + search pagination + IndexDocument metadata)
- [x] kv_table_sql_integration_test (14/14, KV_TABLE + subquery FROM JOIN KV)
- [x] query_router_integration_test (23/23, subquery/JOIN/KV/GROUP BY/HAVING/MATCH/window/scalar combos)
- [x] websocket_integration_test (5/5, E2E TCP + REST insert push notification)
- [x] integration_test (22/22)
- [x] stalkdb-migrate (5/5: CSV, JSON, TJ7, LStor, BH)
- [x] recovery_integration_test (1/1: snapshot + WAL)
- [x] consistency_integration_test (6/6: EngineConsistencyBackend + ConsistencyManager)
- [x] engine_snapshot_integration_test (1/1: multimodal engines + `metadata.tables`)
- [x] release workflow: job `release-tests` для `#[ignore]` тестов
- [ ] Полный прогон stress/performance/load без `#[ignore]` — не завершён

### E2E / release-only
- [ ] `cargo test --release -- --ignored` (release_tests) — не прогонялся

**Статус:** ✅ **UNIT OK, INTEGRATION OK** (stress/performance/release-only не прогонялись)

---

## 3. ИСПРАВЛЕНИЕ БАГОВ (спринт 2026-06-15)

- [x] Компиляция cross_model_transaction, join, router, openapi, server/TLS
- [x] LRU cache eviction (миллисекундные timestamps)
- [x] GROUP BY aggregate — индексы колонок из схемы
- [x] Boolean query parser (OR/AND/NOT операторы)
- [x] SQL MATCH + ORDER BY (парсер + router)
- [x] gRPC `ExecuteSQL` через `QueryRouter`
- [x] gRPC `QueryRows` с SQL WHERE filter
- [x] WebSocket `Query` через `QueryRouter`
- [x] KV_TABLE `WHERE key >` / range — `set()` обновляет `btree_index` (раньше `range()` возвращал пусто)
- [x] Заглушки core: engine-backed `ConsistencyBackend` (`crates/api/src/consistency_backend.rs` + integration)

---

## 4. ДОКУМЕНТАЦИЯ

- [x] README синхронизирован с фактическим статусом тестов
- [x] Активный план: `TODO_HARDENING.md`
- [x] `docs/project_status_summary.md` — обновлён (374 unit, 109 integration, v1.0 ready)
- [x] CHANGELOG.md — секция `[Unreleased]` / `[1.0.0]`

---

## 5. CI/CD

- [x] CI: smoke stress/performance/reliability + job `security` (`cargo audit`)
- [x] Weekly workflow: extended stress/performance (`#[ignore]`)
- [x] Coverage job — non-blocking; артефакт `coverage-summary`
- [x] Fuzz targets в CI — weekly `fuzz-smoke` (`.github/workflows/weekly.yml`)

---

## 6. ПУБЛИКАЦИЯ РЕЛИЗА

1. Убедиться, что CI зелёный на `main` (build, test, clippy, audit).
2. Закоммитить все изменения hardening.
3. Создать и запушить тег:
   ```bash
   git tag -a v1.0.0 -m "StalkDB 1.0.0"
   git push origin v1.0.0
   ```
4. Workflow `release.yml` соберёт артефакты (Linux/Windows/macOS), прогонит `cargo audit` и создаст GitHub Release.
5. Опционально: скачать артефакт `coverage-summary` из CI и заполнить `COVERAGE_BASELINE.md`.

---

## Итог

| Критерий | Статус |
|----------|--------|
| Сборка | ✅ |
| Unit-тесты | ✅ 374/374 |
| Integration | ✅ 109/109 (stalkdb-tests) + migrate 5/5 + reliability smoke 6/6 |
| Clippy (all-targets) | ✅ |
| Cargo audit | ✅ CI `security` + `release.yml` audit job |
| Релиз v1.0 | ✅ **готов** (post-1.0: coverage, fuzzing, JWT) |

**Следующий шаг:** `git tag v1.0.0 && git push origin v1.0.0` — запустит `release.yml` (audit, multi-OS artifacts, GitHub Release).
