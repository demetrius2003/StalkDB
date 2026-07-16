# Fuzzing для StalkDB

Этот каталог содержит fuzzing targets для критичных компонентов StalkDB.

## Установка cargo-fuzz

```bash
cargo install cargo-fuzz
```

## Доступные fuzzing targets

### 1. fuzz_sql_parser
Fuzzing для SQL парсера - проверяет, что парсер корректно обрабатывает любые входные данные без паники.

```bash
cargo fuzz run fuzz_sql_parser
```

### 2. fuzz_serialization
Fuzzing для сериализации - проверяет сериализацию/десериализацию различных данных.

```bash
cargo fuzz run fuzz_serialization
```

### 3. fuzz_fulltext_search
Fuzzing для полнотекстового поиска - проверяет парсер булевых запросов.

```bash
cargo fuzz run fuzz_fulltext_search
```

### 4. fuzz_cross_model_transaction
Fuzzing валидации операций cross-model 2PC (`CrossModelTransactionManager::validate_operation`).

```bash
cargo fuzz run fuzz_cross_model_transaction
```

## CI

Weekly workflow `.github/workflows/weekly.yml` (job `fuzz-smoke`) запускает все четыре target по 60 секунд на `nightly` Rust.

## Запуск fuzzing

Для запуска всех targets:

```bash
cargo fuzz run
```

Для запуска конкретного target:

```bash
cargo fuzz run fuzz_sql_parser
```

## Корпуса данных

Корпуса данных хранятся в каталогах:
- `corpus/fuzz_sql_parser/` - примеры SQL запросов
- `corpus/fuzz_serialization/` - примеры данных для сериализации
- `corpus/fuzz_fulltext_search/` - примеры поисковых запросов
- `corpus/fuzz_cross_model_transaction/` - примеры cross-model операций

## Настройка

Можно настроить параметры fuzzing через переменные окружения или файл `fuzz/fuzz.toml`.

