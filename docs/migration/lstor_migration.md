# Руководство по миграции с LStor на StalkDB

## Обзор

Это руководство поможет вам мигрировать данные и приложения с LStor на StalkDB.

## Преимущества миграции

- **Единая система**: Реляционная, key-value и full-text модели в одной СУБД
- **SQL поддержка**: Запросы к key-value данным через SQL
- **Улучшенная производительность**: Оптимизированный движок на Rust
- **Расширенные возможности**: Транзакции, индексы, полнотекстовый поиск

## Подготовка к миграции

### 1. Анализ существующего хранилища

```bash
# Получить список всех ключей
lstor_list_keys --store mystore > keys.txt

# Анализ размеров данных
lstor_analyze --store mystore --output analysis.json
```

### 2. Проверка структуры данных

- Определите структуру ваших key-value пар
- Определите необходимые индексы
- Определите TTL (если используется)

## Процесс миграции

### Шаг 1: Установка StalkDB

```bash
# Скачать последний релиз
wget https://github.com/your-org/StalkDB/releases/latest/stalkdb-linux-x86_64.tar.gz
tar -xzf stalkdb-linux-x86_64.tar.gz
```

### Шаг 2: Создание key-value хранилища

```rust
use stalkdb_keyvalue::KeyValueStore;

// Создать новое хранилище
let store = KeyValueStore::new("migrated_store")?;
let table = store.create_table("data")?;
```

### Шаг 3: Экспорт данных из LStor

```bash
# Экспорт всех ключей и значений
lstor_export --store mystore --output data.json
```

### Шаг 4: Импорт данных в StalkDB

```rust
use stalkdb_keyvalue::KeyValueStore;
use serde_json::Value;

let store = KeyValueStore::new("migrated_store")?;
let table = store.create_table("data")?;

// Загрузить данные
let data: Value = serde_json::from_str(&fs::read_to_string("data.json")?)?;

// Импортировать
for (key, value) in data.as_object().unwrap() {
    table.set(key.clone(), convert_value(value))?;
}
```

### Шаг 5: Создание индексов

```rust
// Создать индексы для быстрого поиска
store.create_index("data", "category", IndexType::Hash)?;
store.create_index("data", "timestamp", IndexType::BTree)?;
```

## Миграция приложений

### Изменения в API

#### LStor (старый код)
```python
import lstor

store = lstor.open("mystore")
store.set("key1", "value1")
value = store.get("key1")
store.delete("key1")
```

#### StalkDB (новый код)
```rust
use stalkdb_keyvalue::KeyValueStore;

let store = KeyValueStore::new("mystore")?;
let table = store.create_table("data")?;

table.set("key1", value1)?;
let value = table.get("key1")?;
table.delete("key1")?;
```

### Использование SQL для key-value данных

StalkDB позволяет использовать SQL для запросов к key-value данным:

```sql
-- Выбрать все записи с определённым значением
SELECT * FROM kv_data WHERE category = 'electronics';

-- Агрегация
SELECT category, COUNT(*) FROM kv_data GROUP BY category;
```

## Миграция TTL

Если в LStor использовался TTL:

```rust
// В StalkDB TTL поддерживается
table.set_with_ttl("key", value, Duration::from_secs(3600))?;
```

## Проверка после миграции

### 1. Проверка данных

```rust
// Проверить количество записей
let count = table.count()?;
assert_eq!(count, expected_count);

// Проверить конкретные ключи
for key in test_keys {
    assert!(table.get(&key).is_ok());
}
```

### 2. Производительность

```bash
# Запустить бенчмарки key-value операций
cargo bench --package stalkdb-keyvalue
```

## Оптимизация после миграции

### 1. Настройка кэширования

```rust
use stalkdb_keyvalue::cache::CacheConfig;

let config = CacheConfig {
    max_size: 1024 * 1024 * 100, // 100 MB
    strategy: CacheStrategy::LRU,
};
```

### 2. Пакетные операции

```rust
// Использовать пакетные операции для лучшей производительности
let mut batch = table.batch();
for (key, value) in data {
    batch.set(key, value)?;
}
batch.commit()?;
```

## Часто задаваемые вопросы

### Q: Как мигрировать большие объёмы данных?

A: Используйте пакетные операции и мигрируйте данные порциями.

### Q: Сохраняется ли порядок ключей?

A: StalkDB не гарантирует порядок ключей, но можно использовать B-tree индексы для сортировки.

### Q: Можно ли использовать SQL для key-value данных?

A: Да, StalkDB позволяет использовать SQL для запросов к key-value данным через специальные таблицы.

## Инструменты миграции

### Автоматический инструмент

```bash
# Миграция из LStor
stalkdb-migrate --from lstor --store mystore --output migrated_store
```

## Поддержка

Если у вас возникли проблемы:

1. Проверьте документацию
2. Откройте issue на GitHub
3. Обратитесь в сообщество

## Дополнительные ресурсы

- [API Documentation](../api_documentation.md)
- [User Guide](../user_guide.md)
- [Key-Value API](../api_documentation.md#key-value-api)

