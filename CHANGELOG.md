# Changelog

All notable changes to StalkDB are documented in this file.

## [Unreleased] — toward 1.0.0

### Added

- `ConsistencyBackend` trait: referential integrity, cross-model, and full-text index checks via `InMemoryConsistencyBackend`
- Engine-level snapshot: `EngineSnapshotBackend` (`stalkdb-api`) + export/import в relational/keyvalue/fulltext
- Integration test: `KV_TABLE` NULL value → JSON `null`
- CI: smoke stress/performance/reliability tests; `security` job with `cargo audit`
- Weekly GitHub Actions workflow for extended `#[ignore]` stress/performance tests
- Consistency repair for duplicate keys, orphan FKs, cross-model mismatches, and full-text count drift (re-index + trim excess documents on engine backend)
- Integration test: relational `JOIN KV_TABLE` with table aliases
- Integration test: subquery in FROM with INNER JOIN to relational table (`query_router_integration_test`)
- Scalar subquery in SELECT: parser `(SELECT …) AS alias`, per-row execution with correlation cache
- WHERE `ANY`/`ALL` subqueries with `compare_op` on `Condition::Subquery`
- GROUP BY + `COUNT(*)` aggregates on subquery in FROM
- `Condition::FullTextMatch` for WHERE `MATCH(column, 'query') [> threshold]`
- MATCH in SELECT: per-query relevance cache; document key via table PK
- Full-text search: normalize/stem query terms before index lookup (case mismatch fix)
- GROUP BY without aggregates on subquery FROM (`run_select_group_by_only`)
- Integration test: `test_group_by_only_subquery_from_with_join`
- SQL parser: qualified names in `ORDER BY` (`sq.dept`)
- Example target `basic_usage` in `stalkdb-server` (`cargo run --example basic_usage -p stalkdb-server`)
- gRPC `IndexDocument`: metadata map wired to `Document::with_metadata`
- Full-text search: Okapi BM25 ranking (`bm25_idf` / `bm25_term_score` in `search.rs`)
- Integration test: `test_group_by_multi_column_on_table`
- Relational: `test_aggregate_group_by_multi_column` unit test
- `LockManager`: multiple shared locks per key, proactive deadlock detection on `acquire`
- Integration tests: HAVING on subquery FROM; GROUP BY + JOIN + HAVING on subquery FROM
- Parser: `COUNT(*)` in aggregate functions
- REST API: `insert_rows` / `update_row` / `delete_row` emit WebSocket `broadcast_data_change` notifications
- `tools/migrate`: TJ7, LStor, and BH JSON export import paths (5/5 migrate tests)
- `recovery_integration_test`: snapshot + WAL replay
- CI job `release-tests` for `#[ignore]` release-only tests
- Integration tests: window + scalar; window + GROUP BY + scalar; scalar + GROUP BY + aggregates
- Integration tests: RIGHT/FULL OUTER JOIN on subquery FROM; KV JOIN on subquery FROM
- REST `/api/v1/query`: routes KV_TABLE, JOIN, GROUP BY, aggregates through `QueryRouter`
- `sql_render`: JOIN (incl. KV_TABLE), GROUP BY, HAVING
- `query_builder`: column validation for subquery FROM and KV JOIN aliases
- Snapshot `metadata.tables` populated from relational/kv/fulltext engines JSON
- SQL parser: `ORDER BY SUM(col)` inside window `OVER (...)`

### Fixed

- Full-text proptest: exclude boolean keywords (`or`/`and`/`not`) and distinct OR operands (flaky `prop_or_query_structure`)
- Router: no remaining `"not supported yet"` gaps for SQL SELECT execution paths

- JWT authentication: HS256 tokens via `jsonwebtoken` with session store for revocation
- TLS: server reads `network.tls` and `STALKDB_TLS_*` env; `validate_config` requires cert/key paths when enabled; HTTPS via `runner::serve_tls`
- SQL LIKE: full `%` / `_` wildcard matching with `\` escape in `relational::filter`
- Query optimizer: index conditions only apply when filter column matches indexed column
- Query builder: `WindowFunction`/`Match` AST variants; subquery/JOIN aliases from parser; simple expression validation
- SQL parser: fix `OVER (PARTITION BY ... ORDER BY ...)` when both clauses are present
- WHERE subqueries: `EXISTS` / `NOT EXISTS` / `IN (SELECT …)`; correlated `col = outer.col` via `correlation.rs` + `QueryRouter`
- Router: JOIN after subquery in FROM (`query_result_to_relational` + `apply_relational_joins_inplace`); qualified column names for disambiguation
- SQL parser: HAVING with aggregate comparisons; GROUP BY with qualified column names
- `Condition::Subquery` and `Condition::ColumnEquals` in relational layer
- Fuzz target `fuzz_cross_model_transaction` for prepare-phase operation validation
- Full-text boolean parser: safe UTF-8 handling for `NOT ` prefix (no panic on multibyte input)
- ORDER BY: lexical sort for string columns (`compare_order_values`); nulls last; `OrderDirection: Copy`
- Router: GROUP BY without aggregates on subquery FROM with JOIN

### Fixed (earlier in 1.0.0 sprint)

- `KeyValueTable::set()` now updates `btree_index` (range queries after updates)
- SQL parser: ORDER BY / GROUP BY / HAVING after FROM
- Router: empty MATCH filter no longer drops all rows
- gRPC: `ExecuteSQL` and `QueryRows` routed through `QueryRouter`; search pagination (`has_more`)
- WebSocket: query routing and data-change notifications
- MVCC: purge versions on transaction abort
- WAL: `truncate`, `read_last_sequence`, replay to storage
- Snapshot: JSON save/restore for core `Storage`
- Encryption: AES-256-GCM and ChaCha20-Poly1305 via `ring`
- Aggregate GROUP BY: column indices from `TableSchema`
- LRU cache: hit/miss counters and eviction

### Changed

- `cargo clippy --all-targets --all-features -- -D warnings` passes across workspace
- Unit tests: **374/374** (`cargo test --workspace --lib`)
- Integration tests: **109/109** in `stalkdb-tests` (+ migrate 5/5, reliability smoke 6/6)
- API benches updated for current `QueryCache` and gRPC proto types

### Known gaps (post-1.0)

- Coverage ≥80% on core/relational/api — baseline via CI tarpaulin (`COVERAGE_BASELINE.md`)
- Full stress/performance suite — `#[ignore]`; weekly workflow + release workflow
- Binary signing for GitHub Release artifacts

## [1.0.0] — 2026-06-15

First stable release after hardening sprint.

**Highlights:** multimodal DB (relational + KV + full-text/BM25), unified `QueryRouter`, snapshot/WAL recovery, consistency repair, migration tools (TJ7/LStor/BH), REST/gRPC/WebSocket parity.

**Test baseline:** 367 unit + 100 integration tests (+ migrate 5/5). CI: build, clippy, `cargo audit`, smoke stress/performance/reliability, weekly fuzz.

## [0.1.0] — 2025

Initial MVP: relational, key-value, and full-text engines with REST, gRPC, and WebSocket APIs.
