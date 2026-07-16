# Анализ MVP статуса проекта StalkDB

**Дата анализа:** 2026-06-15  
**Версия в Cargo.toml:** 0.1.0 (целевой релиз: 1.0.0)  
**Активный план работ:** [`TODO_HARDENING.md`](TODO_HARDENING.md) + [`RELEASE_CHECKLIST.md`](RELEASE_CHECKLIST.md)

> Этот документ — **аналитическая справка**, не отчёт о готовности к релизу. Источник правды по блокерам — `TODO_HARDENING.md`.

---

## Вердикт

**MVP по функциональности — да:** три модели данных, SQL, REST/gRPC, комбинированные запросы работают на уровне демо и интеграционных тестов.

**Релиз v1.0 — нет:** в core остаются заглушки persistence/recovery, часть API (WebSocket, часть gRPC) не на паритете с `QueryRouter`.

---

## Что реализовано и проверено (2026-06-15)

### Сборка и тесты

| Критерий | Статус |
|----------|--------|
| `cargo build --workspace` | ✅ |
| Unit `cargo test --workspace --lib` | ✅ **294/294** |
| Integration `fulltext_sql_integration_test` | ✅ **6/6** |
| Integration `e2e_test` | ✅ 9/9 |
| Integration `cross_model_transaction` | ✅ |

### Реляционная модель

- CRUD, WHERE, JOIN (включая hash join), GROUP BY, ORDER BY, агрегация, подзапросы, оконные функции — **в коде и unit-тестах**
- GROUP BY по индексам схемы — исправлено (2026-06-15)

### Key-Value и Full-Text

- Базовые операции, TTL, индексация, булевы запросы, ранжирование — **реализованы**
- SQL `MATCH(...) ORDER BY alias` — исправлено в парсере и роутере (2026-06-15)

### API

| Протокол | Статус |
|----------|--------|
| REST `/api/v1/query` | ✅ SQL + KV + FT через парсер / `QueryRouter` |
| gRPC CRUD (relational/kv/ft) | ✅ |
| gRPC `ExecuteSQL` | ✅ через `QueryRouter` (2026-06-15) |
| WebSocket | ⚠️ Subscribe/Query — заглушки |

---

## Известные архитектурные пробелы (не MVP, но блокеры v1.0)

1. **Core persistence:** `snapshot.rs`, `wal.rs` (`truncate`, `read_last_sequence`), `error_recovery.rs` — заглушки
2. **2PC:** `cross_model_transaction` commit/rollback не вызывают движки
3. **Безопасность:** `generate_token` не JWT; encryption — pass-through
4. **gRPC:** `query_rows` без `Filter`; search без пагинации
5. **Миграции:** `tools/migrate` — заглушки

Подробная матрица — в `TODO_HARDENING.md` (P1–P2).

---

## Сравнение: минимальный MVP vs факт

| Минимальный MVP | Факт |
|-----------------|------|
| CRUD + WHERE | ✅ + JOIN, агрегация, оконные функции |
| KV set/get | ✅ + TTL, batch, индексы |
| FT индекс + поиск | ✅ + булевы запросы, стеминг |
| REST API | ✅ |
| SQL (базовый) | ✅ расширенный парсер, MATCH, KV_TABLE |

**Вывод:** по объёму функций проект **значительно шире MVP**, но **инженерная зрелость** (durability, recovery, паритет API) ещё не на уровне production v1.0.

---

## Рекомендации

1. Закрыть P0–P1 из `TODO_HARDENING.md` перед объявлением 1.0.0
2. Не ссылаться на устаревшие цифры «270/270 тестов» — актуально **294 lib** + integration
3. Пометить `TODO_NEW.md` / `TODO_МУЛЬТИМОДАЛЬНАЯ_СУБД.md` как архив истории
