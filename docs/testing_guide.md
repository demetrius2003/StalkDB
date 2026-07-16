# Руководство по тестированию StalkDB

## Быстрый старт

### 1. Запуск всех unit тестов

```bash
cd StalkDB
cargo test --lib
```

### 2. Запуск всех тестов (unit + integration)

```bash
cargo test --test '*'
```

### 3. Запуск конкретного теста

```bash
cargo test --lib test_name
```

### 4. Запуск тестов с подробным выводом

```bash
cargo test --lib -- --nocapture
```

### 5. Запуск тестов для конкретного crate

```bash
cargo test -p stalkdb-api --lib
cargo test -p stalkdb-core --lib
cargo test -p stalkdb-relational --lib
cargo test -p stalkdb-keyvalue --lib
cargo test -p stalkdb-fulltext --lib
```

## Текущий статус тестов

### ✅ Успешно проходят:
- **stalkdb-keyvalue**: 22/22 тестов ✅
- **stalkdb-fulltext**: 39/39 тестов ✅
- Большинство тестов в других crate'ах

### ⚠️ Требуют исправления:

#### stalkdb-api (4 failed из 42):
1. `test_cache_lru_eviction` - проблема с LRU eviction в кэше
2. `test_optimize_select_with_join` - проблема с оптимизацией JOIN
3. `test_parse_insert` - проблема с парсингом INSERT
4. `test_parse_select_with_keyvalue_join` - проблема с парсингом JOIN с key-value

#### stalkdb-core (2 failed из 94):
1. `test_load_from_toml` - проблема с загрузкой TOML конфигурации
2. `test_config_manager_reload` - проблема с перезагрузкой конфигурации

#### stalkdb-relational (7 failed из 42):
- Требуется детальный анализ

## Команды для отладки

### Просмотр деталей ошибки конкретного теста:
```bash
cargo test --lib test_name -- --nocapture
```

### Запуск тестов с фильтрацией:
```bash
cargo test --lib -- --test-threads=1
```

### Запуск тестов с выводом в файл (Windows):
```cmd
cmd /c "cd StalkDB && cargo test --lib 2>&1 > ..\test_output.txt"
```

## Следующие шаги

1. Исправить падающие тесты
2. Запустить integration тесты
3. Запустить E2E тесты
4. Проверить покрытие кода тестами

## Полезные ссылки

- [Rust Testing Guide](https://doc.rust-lang.org/book/ch11-00-testing.html)
- [Cargo Test Documentation](https://doc.rust-lang.org/cargo/commands/cargo-test.html)

