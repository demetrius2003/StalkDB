# Руководство по миграции с BH (Black Hole) на StalkDB

## Обзор

Это руководство поможет вам мигрировать полнотекстовый поиск с BH на StalkDB.

## Преимущества миграции

- **Интеграция**: Полнотекстовый поиск интегрирован с реляционной и key-value моделями
- **SQL поддержка**: Запросы к full-text данным через SQL
- **HArray оптимизация**: Портированный и оптимизированный HArray для производительности
- **Расширенные возможности**: Фразовый поиск, ранжирование, подсветка

## Подготовка к миграции

### 1. Анализ существующего индекса

```bash
# Экспорт индекса BH
bh_export_index --index myindex --output index_data.json

# Анализ документов
bh_analyze --index myindex --output analysis.json
```

### 2. Проверка функций поиска

- Определите используемые функции поиска
- Определите настройки стемминга
- Определите настройки ранжирования

## Процесс миграции

### Шаг 1: Установка StalkDB

```bash
# Скачать последний релиз
wget https://github.com/your-org/StalkDB/releases/latest/stalkdb-linux-x86_64.tar.gz
tar -xzf stalkdb-linux-x86_64.tar.gz
```

### Шаг 2: Создание full-text индекса

```rust
use stalkdb_fulltext::FullTextSearch;

// Создать новый индекс
let fts = FullTextSearch::new("migrated_index")?;
```

### Шаг 3: Экспорт данных из BH

```bash
# Экспорт всех документов
bh_export_documents --index myindex --output documents.json
```

### Шаг 4: Импорт данных в StalkDB

```rust
use stalkdb_fulltext::FullTextSearch;
use serde_json::Value;

let fts = FullTextSearch::new("migrated_index")?;

// Загрузить документы
let documents: Value = serde_json::from_str(&fs::read_to_string("documents.json")?)?;

// Индексировать
for (doc_id, content) in documents.as_object().unwrap() {
    fts.index_document(doc_id, content.as_str().unwrap())?;
}
```

### Шаг 5: Проверка индекса

```rust
// Проверить количество документов
let count = fts.document_count()?;
assert_eq!(count, expected_count);

// Тестовый поиск
let results = fts.search("test query", 10)?;
assert!(!results.is_empty());
```

## Миграция приложений

### Изменения в API

#### BH (старый код)
```python
import bh

index = bh.open_index("myindex")
index.add_document("doc1", "content here")
results = index.search("query")
```

#### StalkDB (новый код)
```rust
use stalkdb_fulltext::FullTextSearch;

let fts = FullTextSearch::new("myindex")?;
fts.index_document("doc1", "content here")?;
let results = fts.search("query", 10)?;
```

### Использование SQL для full-text поиска

StalkDB позволяет использовать SQL для полнотекстового поиска:

```sql
-- Поиск в реляционных таблицах с full-text
SELECT * FROM articles 
WHERE MATCH(content) AGAINST('search query');

-- Комбинированный поиск
SELECT a.*, fts.score 
FROM articles a
JOIN fulltext_search fts ON a.id = fts.doc_id
WHERE MATCH(fts.content) AGAINST('query');
```

## Миграция настроек

### Стеминг и нормализация

```rust
use stalkdb_fulltext::normalize::Normalizer;

let normalizer = Normalizer::new(NormalizeOptions {
    stemming: true,
    case_folding: true,
    remove_stop_words: true,
})?;
```

### Ранжирование

```rust
use stalkdb_fulltext::search::RankingAlgorithm;

// Настроить алгоритм ранжирования
let ranking = RankingAlgorithm::BM25 {
    k1: 1.2,
    b: 0.75,
};
```

## Проверка после миграции

### 1. Функциональное тестирование

```rust
// Проверить базовый поиск
let results = fts.search("test", 10)?;
assert!(!results.is_empty());

// Проверить фразовый поиск
let results = fts.search_phrase("\"exact phrase\"", 10)?;

// Проверить ранжирование
for result in results {
    assert!(result.score > 0.0);
}
```

### 2. Производительность

```bash
# Запустить бенчмарки full-text поиска
cargo bench --package stalkdb-fulltext
```

### 3. Точность поиска

```rust
// Сравнить результаты поиска
let bh_results = bh_search("query");
let stalkdb_results = fts.search("query", 10)?;

// Проверить, что результаты похожи
compare_results(bh_results, stalkdb_results)?;
```

## Оптимизация после миграции

### 1. Настройка HArray

```rust
use stalkdb_fulltext::harray::HArrayConfig;

let config = HArrayConfig {
    block_size: 1024,
    compression: CompressionType::LZ4,
};
```

### 2. Инкрементальная индексация

```rust
// Индексировать только новые документы
for new_doc in new_documents {
    fts.index_document(new_doc.id, new_doc.content)?;
}
```

## Часто задаваемые вопросы

### Q: Сохраняется ли качество поиска?

A: Да, StalkDB использует оптимизированный HArray и обеспечивает такое же или лучшее качество поиска.

### Q: Можно ли использовать существующие запросы?

A: Большинство запросов можно адаптировать, но некоторые специфичные функции BH могут требовать изменений.

### Q: Как мигрировать большие индексы?

A: Используйте пакетную индексацию и мигрируйте порциями.

## Инструменты миграции

### Автоматический инструмент

```bash
# Миграция из BH
stalkdb-migrate --from bh --index myindex --output migrated_index
```

## Поддержка

Если у вас возникли проблемы:

1. Проверьте документацию
2. Откройте issue на GitHub
3. Обратитесь в сообщество

## Дополнительные ресурсы

- [API Documentation](../api_documentation.md)
- [User Guide](../user_guide.md)
- [Full-Text Search API](../api_documentation.md#full-text-search-api)

