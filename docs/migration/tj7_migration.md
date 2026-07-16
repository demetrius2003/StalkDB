# Руководство по миграции с TJ7 на StalkDB

## Обзор

Это руководство поможет вам мигрировать данные и приложения с TJ7 на StalkDB.

## Преимущества миграции

- **Производительность**: StalkDB написан на Rust и обеспечивает лучшую производительность
- **Мультимодальность**: Поддержка реляционной, key-value и full-text моделей в одной системе
- **Современный API**: REST, gRPC, WebSocket и SQL интерфейсы
- **Надёжность**: Улучшенная обработка ошибок и восстановление после сбоев

## Подготовка к миграции

### 1. Анализ существующей базы данных

```bash
# Экспорт схемы из TJ7
tj7_export_schema --database mydb --output schema.json

# Анализ данных
tj7_analyze --database mydb --output analysis.json
```

### 2. Проверка совместимости

- Проверьте типы данных
- Проверьте индексы
- Проверьте ограничения
- Проверьте триггеры (если есть)

## Процесс миграции

### Шаг 1: Установка StalkDB

```bash
# Скачать последний релиз
wget https://github.com/your-org/StalkDB/releases/latest/stalkdb-linux-x86_64.tar.gz
tar -xzf stalkdb-linux-x86_64.tar.gz

# Или использовать Cargo
cargo install --path StalkDB
```

### Шаг 2: Создание новой базы данных

```rust
use stalkdb_relational::Database;

// Создать новую базу данных
let db = Database::new("migrated_db")?;
```

### Шаг 3: Экспорт данных из TJ7

```bash
# Экспорт данных в CSV
tj7_export --database mydb --table users --format csv --output users.csv
tj7_export --database mydb --table products --format csv --output products.csv
```

### Шаг 4: Импорт данных в StalkDB

```rust
use stalkdb_relational::Database;
use std::fs::File;
use csv::Reader;

let db = Database::new("migrated_db")?;

// Создать таблицы
db.create_table("users", schema)?;

// Импортировать данные
let mut rdr = Reader::from_path("users.csv")?;
for result in rdr.records() {
    let record = result?;
    // Преобразовать и вставить данные
    db.insert("users", convert_record(record))?;
}
```

### Шаг 5: Проверка данных

```rust
// Проверить количество записей
let count = db.select("users", None)?.len();
assert_eq!(count, expected_count);

// Проверить целостность данных
verify_data_integrity(&db)?;
```

## Миграция схемы

### Типы данных

| TJ7 | StalkDB |
|-----|---------|
| INTEGER | DataType::Int64 |
| TEXT | DataType::String(Some(n)) |
| REAL | DataType::Float64 |
| BLOB | DataType::Bytes |

### Индексы

```rust
// Создать индексы в StalkDB
db.create_index("users", "email", IndexType::Hash)?;
db.create_index("products", "price", IndexType::BTree)?;
```

## Миграция приложений

### Изменения в API

#### TJ7 (старый код)
```python
import tj7

db = tj7.connect("mydb")
cursor = db.cursor()
cursor.execute("SELECT * FROM users WHERE id = ?", (user_id,))
result = cursor.fetchone()
```

#### StalkDB (новый код)
```rust
use stalkdb_relational::Database;

let db = Database::new("mydb")?;
let users = db.select("users", Some(filter))?;
```

### REST API

StalkDB предоставляет REST API, который может быть более удобным:

```bash
# Получить пользователя
curl http://localhost:8080/api/v1/databases/mydb/tables/users/rows?id=123
```

## Проверка после миграции

### 1. Функциональное тестирование

- Проверить все CRUD операции
- Проверить запросы
- Проверить индексы
- Проверить транзакции

### 2. Производительность

```bash
# Запустить бенчмарки
cargo bench --package stalkdb-relational
```

### 3. Целостность данных

```rust
use stalkdb_core::data_integrity::DataIntegrityManager;

let integrity = DataIntegrityManager::new(ChecksumAlgorithm::SHA256)?;
let result = integrity.check_wal_integrity()?;
assert!(result.is_valid);
```

## Откат миграции

Если миграция не удалась, можно откатиться:

1. Сохранить резервную копию TJ7 перед миграцией
2. Восстановить из резервной копии
3. Исправить проблемы
4. Повторить миграцию

## Часто задаваемые вопросы

### Q: Можно ли мигрировать постепенно?

A: Да, можно мигрировать таблицы по одной, используя транзакции для обеспечения консистентности.

### Q: Что делать с данными в реальном времени?

A: Используйте репликацию или синхронизацию для поддержания данных в актуальном состоянии во время миграции.

### Q: Поддерживаются ли все функции TJ7?

A: StalkDB поддерживает основные функции TJ7, но некоторые специфичные функции могут требовать адаптации.

## Инструменты миграции

### Автоматический инструмент миграции

```bash
# Использовать инструмент миграции
stalkdb-migrate --from tj7 --database mydb --output migrated_db
```

## Поддержка

Если у вас возникли проблемы при миграции:

1. Проверьте документацию
2. Откройте issue на GitHub
3. Обратитесь в сообщество

## Дополнительные ресурсы

- [API Documentation](../api_documentation.md)
- [User Guide](../user_guide.md)
- [Architecture](../architecture.md)

