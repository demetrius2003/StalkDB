# Итоговая сводка статуса проекта StalkDB

**Дата обновления:** 2026-06-15  
**Версия в Cargo.toml:** 1.0.0

**Активные документы:** [`TODO_HARDENING.md`](../TODO_HARDENING.md) · [`RELEASE_CHECKLIST.md`](../RELEASE_CHECKLIST.md)

---

## Краткий статус

| Критерий | Результат |
|----------|-----------|
| Сборка workspace | ✅ |
| Unit-тесты (lib) | ✅ **374/374** |
| Integration (`stalkdb-tests`) | ✅ **109/109** (+ migrate 5/5, reliability smoke 6/6) |
| Clippy all-targets | ✅ |
| `cargo audit` | ✅ CI (`security` + `release.yml`) |
| Релиз v1.0 | ✅ готов к тегу `v1.0.0` |

---

## Реализовано

- Три движка: relational, key-value, full-text (BM25)
- SQL: JOIN (incl. RIGHT/FULL OUTER, KV), subquery FROM, scalar/window/GROUP BY combos, MATCH, KV_TABLE
- REST `/api/v1/query`: KV_TABLE, JOIN, GROUP BY через `QueryRouter`
- Snapshot `metadata.tables` из engines payload
- Единый `QueryRouter` для REST / gRPC / WebSocket
- Snapshot + WAL recovery, engine snapshot, consistency repair
- gRPC: ExecuteSQL, QueryRows filter, search pagination, IndexDocument metadata
- CI: build, clippy, audit, smoke stress/performance/reliability; weekly fuzz + extended stress
- `tools/migrate`: CSV/JSON/TJ7/LStor/BH (5/5)

## Post-v1.0 (не блокирует релиз)

- Покрытие ≥80% (`COVERAGE_BASELINE.md` — после CI tarpaulin)
- Полный Trie HArray, репликация/шардирование
- Подпись бинарников (cosign)

---

**См. также:** [`CHANGELOG.md`](../CHANGELOG.md)
