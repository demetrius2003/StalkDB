# Отчёт о проверке готовности к релизу StalkDB

**Дата проверки:** 2026-06-15  
**Версия в Cargo.toml:** 0.1.0  
**Целевая версия релиза:** 1.0.0  
**Чеклист:** [`RELEASE_CHECKLIST.md`](RELEASE_CHECKLIST.md)  
**План доработок:** [`TODO_HARDENING.md`](TODO_HARDENING.md)

---

## Итог

| Область | Статус |
|---------|--------|
| Компиляция debug/release | ✅ Проходит |
| Unit-тесты (lib) | ✅ **294/294** |
| Integration (основные) | ✅ fulltext_sql 6/6, e2e 9/9, cross_model |
| Clippy `-D warnings` | ❌ Не пройден (warnings в api) |
| Core persistence | ❌ Заглушки snapshot/WAL/recovery |
| Релиз v1.0 | ❌ **Не готов** |

---

## 1. Компиляция

- ✅ `cargo build --workspace`
- ✅ `cargo build --workspace --release`
- ⚠️ Warnings: unused imports в `api/rest.rs`, `api/router.rs`, dead_code в relational/fulltext

**Статус:** ✅ сборка, ⚠️ warnings

---

## 2. Тестирование

### Unit (`cargo test --workspace --lib`)

| Crate | Passed |
|-------|--------|
| stalkdb-api | 49 |
| stalkdb-core | 99 |
| stalkdb-fulltext | 66 |
| stalkdb-keyvalue | 27 |
| stalkdb-relational | 53 |
| **Итого** | **294** |

### Integration (`cargo test -p stalkdb-tests`)

| Набор | Результат |
|-------|-----------|
| `fulltext_sql_integration_test` | 6/6 |
| `e2e_test` | 9/9 |
| `cross_model_transaction_integration_test` | OK |
| stress/performance/load | ⏳ не в CI / не полный прогон |

**Статус:** ✅ unit + ключевые integration; ⏳ полный набор нагрузочных

---

## 3. Исправления hardening (2026-06-15)

- SQL парсер: `ORDER BY` / `GROUP BY` / `HAVING` после `FROM`
- Router: пустой MATCH не отфильтровывает все строки
- Aggregate: GROUP BY по индексам схемы
- gRPC `ExecuteSQL` → `QueryRouter::route()`
- CI: build release + lib + stalkdb-tests

---

## 4. Открытые блокеры релиза

1. Core: snapshot restore, WAL truncate/replay, error_recovery
2. Cross-model 2PC без вызова движков
3. WebSocket query/subscribe — заглушки
4. gRPC `query_rows` без Filter
5. `cargo clippy -D warnings` не зелёный
6. Версия 0.1.0 → 1.0.0 не обновлена
7. Git не инициализирован в workspace

---

## 5. Документация

- ✅ `README.md`, `RELEASE_CHECKLIST.md` — синхронизированы (2026-06-15)
- ✅ `TODO_HARDENING.md` — активный план
- ✅ `MVP_STATUS_ANALYSIS.md` — обновлён (этот цикл)
- ⏳ `docs/project_status_summary.md` — требует синхронизации

---

## Рекомендация

**Не выпускать v1.0.0** до закрытия P0–P1 в `TODO_HARDENING.md` (минимум: persistence stubs или явный feature-gate + clippy clean + полный integration gate).
