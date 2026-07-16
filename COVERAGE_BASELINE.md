# Code coverage baseline (StalkDB)

**Дата:** 2026-06-15  
**Инструмент:** `cargo-tarpaulin` (CI, Ubuntu)  
**Локально (Windows):** `cargo-tarpaulin` требует rustc ≥1.91 (на агенте 1.90 — ставить через CI); `STATUS_ACCESS_VIOLATION` возможен при полном workspace — baseline снимается в CI.

## Как получить отчёт

```bash
cargo install cargo-tarpaulin --locked
cargo tarpaulin --workspace --timeout 120 --out Html --output-dir coverage/
```

CI job `coverage` в `.github/workflows/ci.yml` (non-blocking) генерирует XML и stdout; артефакт `coverage-summary` — заполнить таблицу ниже после первого прогона.

### Заполнение из CI

1. Открыть последний зелёный workflow run на `main`.
2. Скачать артефакт `coverage-summary`.
3. Из stdout найти строки вида `XX.XX% coverage` по crate и перенести в таблицу.

## Цель v1.0

| Crate | Target |
|-------|--------|
| `stalkdb-core` | ≥ 80% |
| `stalkdb-relational` | ≥ 80% |
| `stalkdb-api` | ≥ 80% |

## Baseline (заполнить после первого зелёного CI coverage)

| Crate | Lines % | Branches % | Дата |
|-------|---------|------------|------|
| stalkdb-core | _TBD_ | _TBD_ | |
| stalkdb-relational | _TBD_ | _TBD_ | |
| stalkdb-api | _TBD_ | _TBD_ | |
| workspace total | _TBD_ | _TBD_ | |

**Статус 2026-06-15:** unit **374/374**, integration **109/109** — coverage baseline ждёт CI artifact (не блокирует тег v1.0).

## Исключения из «зелёного» покрытия

Не считать достаточным покрытием тесты, которые только проверяют заглушки:

- consistency pass-through до реализации repair
- encryption no-op пути (исправлено — ring AES/ChaCha)

## Связанные задачи

- `TODO_HARDENING.md` § P3.5
- `RELEASE_CHECKLIST.md` — coverage non-blocking до baseline
