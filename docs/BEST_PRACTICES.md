# Best Practices для разработки StalkDB

## Содержание

1. [Общие принципы](#общие-принципы)
2. [Архитектура](#архитектура)
3. [Работа с ошибками](#работа-с-ошибками)
4. [Асинхронное программирование](#асинхронное-программирование)
5. [Тестирование](#тестирование)
6. [Производительность](#производительность)
7. [Безопасность](#безопасность)
8. [Документация](#документация)

---

## Общие принципы

### 1. Идиомы Rust

#### Использование типов
- **Всегда используйте строгие типы**: избегайте `String` там, где можно использовать конкретный тип (например, `TableName`, `ColumnName`)
- **Используйте newtype pattern** для предотвращения ошибок смешивания типов:
```rust
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct TableName(String);

impl TableName {
    pub fn new(name: String) -> Result<Self, ValidationError> {
        // Валидация имени таблицы
        if name.is_empty() {
            return Err(ValidationError::EmptyName);
        }
        Ok(TableName(name))
    }
}
```

#### Управление памятью
- **Используйте `Arc<T>` для разделяемого состояния** между потоками
- **Используйте `RwLock<T>` для данных с множественным чтением** (большинство случаев)
- **Используйте `Mutex<T>` только для данных с множественной записью** и когда `RwLock` не подходит

#### Обработка ошибок
- **Всегда используйте `Result<T, E>`** для операций, которые могут завершиться ошибкой
- **Не используйте `unwrap()` или `expect()` в production коде** - только в тестах или при инициализации
- **Используйте `?` оператор** для распространения ошибок:
```rust
fn process_data(data: &[u8]) -> Result<ProcessedData, ProcessError> {
    let parsed = parse_data(data)?;  // Автоматически вернёт ошибку, если parse_data вернёт Err
    let validated = validate_data(&parsed)?;
    Ok(ProcessedData::new(validated))
}
```

### 2. Структура кода

#### Модульность
- **Один файл = одна ответственность**: каждый модуль должен иметь четкую, единственную ответственность
- **Используйте приватные модули**: экспортируйте только то, что нужно пользователям
- **Группируйте связанную функциональность**: помещайте связанные типы и функции в один модуль

#### Именование
- **Типы**: PascalCase (`TableSchema`, `QueryResult`)
- **Функции и переменные**: snake_case (`get_table`, `row_count`)
- **Константы**: UPPER_SNAKE_CASE (`MAX_CONNECTIONS`, `DEFAULT_TIMEOUT`)
- **Модули**: snake_case (`query_router`, `lock_manager`)

---

## Архитектура

### 1. Слои абстракции

StalkDB использует многослойную архитектуру:

```
API Layer (REST, gRPC, WebSocket)
    ↓
Query Router
    ↓
Storage Engines (Relational, KeyValue, FullText)
    ↓
Core Layer (Transactions, Locking, Storage)
```

**Принципы:**
- **Верхние слои зависят от нижних**, но не наоборот
- **Каждый слой предоставляет четкий интерфейс**
- **Детали реализации скрыты внутри слоя**

### 2. Использование паттернов

#### Repository Pattern
Используйте Repository для абстракции доступа к данным:

```rust
pub trait TableRepository {
    async fn find_by_id(&self, id: RowId) -> Result<Option<Row>>;
    async fn find_all(&self) -> Result<Vec<Row>>;
    async fn save(&self, row: Row) -> Result<RowId>;
}
```

#### Strategy Pattern
Используйте для различных стратегий выполнения (например, стратегии кэширования):

```rust
pub enum CacheStrategy {
    LRU,
    LFU,
}
```

#### Builder Pattern
Используйте для сложных объектов конфигурации:

```rust
let config = DatabaseConfig::builder()
    .with_max_connections(100)
    .with_timeout(Duration::from_secs(30))
    .build();
```

---

## Работа с ошибками

### 1. Иерархия ошибок

Используйте структурированную иерархию ошибок:

```rust
use thiserror::Error;

#[derive(Error, Debug)]
pub enum DatabaseError {
    #[error("Table not found: {0}")]
    TableNotFound(String),
    
    #[error("Invalid query: {0}")]
    InvalidQuery(String),
    
    #[error("Transaction error: {0}")]
    TransactionError(#[from] TransactionError),
}
```

### 2. Контекст ошибок

Всегда добавляйте контекст к ошибкам:

```rust
fn process_query(query: &str) -> Result<QueryResult> {
    let parsed = parse_sql(query)
        .map_err(|e| DatabaseError::InvalidQuery(format!("Failed to parse query '{}': {}", query, e)))?;
    // ...
}
```

### 3. Обработка критичных ошибок

Для критичных ошибок (например, потеря данных) логируйте и отправляйте метрики:

```rust
match save_to_disk(data) {
    Ok(_) => {}
    Err(e) => {
        tracing::error!("CRITICAL: Failed to save data: {}", e);
        metrics.increment_counter("critical_errors");
        return Err(e);
    }
}
```

---

## Асинхронное программирование

### 1. Использование async/await

- **Используйте `async fn`** для всех операций ввода-вывода
- **Избегайте блокирующих операций** в async функциях
- **Используйте `tokio::spawn`** для параллельных задач

### 2. Обработка конкурентности

#### Блокировки
- **Минимизируйте время удержания блокировок**: держите блокировку только во время критичной операции
- **Используйте read-write locks** когда возможно:

```rust
// Плохо
let data = mutex.lock().await;
process(&data);  // Блокировка удерживается слишком долго

// Хорошо
let data = {
    let guard = mutex.lock().await;
    guard.clone()  // Клонируем данные и освобождаем блокировку
};
process(&data);  // Обрабатываем без блокировки
```

#### Каналы
- **Используйте каналы для передачи данных** между задачами
- **Используйте `mpsc` для однонаправленной связи**, `oneshot` для результата

### 3. Обработка таймаутов

Всегда добавляйте таймауты для сетевых операций:

```rust
use tokio::time::{timeout, Duration};

let result = timeout(Duration::from_secs(5), async_operation()).await?;
```

---

## Тестирование

### 1. Unit тесты

- **Тестируйте каждый публичный метод**
- **Используйте модуль `#[cfg(test)]`** в каждом файле
- **Тестируйте граничные случаи** (пустые коллекции, максимальные значения, NULL)

```rust
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_insert_get() {
        let table = Table::new(schema);
        let row_id = table.insert(values).unwrap();
        let retrieved = table.get(row_id).unwrap();
        assert_eq!(retrieved, expected);
    }
}
```

### 2. Integration тесты

- **Тестируйте взаимодействие компонентов**
- **Используйте тестовые данные**
- **Очищайте состояние после каждого теста**

### 3. Property-based тесты

Используйте `proptest` для тестирования инвариантов:

```rust
proptest! {
    #[test]
    fn prop_insert_get_idempotent(id in any::<i64>(), name in ".+") {
        let table = Table::new(schema);
        let row_id = table.insert(vec![Value::Int64(id), Value::String(name.clone())]).unwrap();
        let retrieved = table.get(row_id).unwrap();
        prop_assert_eq!(retrieved.values[1], Value::String(name));
    }
}
```

### 4. Бенчмарки

Используйте `criterion` для бенчмарков производительности:

```rust
fn bench_insert(c: &mut Criterion) {
    c.bench_function("insert", |b| {
        b.iter(|| {
            table.insert(test_values);
        });
    });
}
```

---

## Производительность

### 1. Избегайте ненужных аллокаций

- **Используйте `Cow<str>`** для условного владения
- **Переиспользуйте буферы** где возможно
- **Используйте `Vec::with_capacity`** когда знаете размер

```rust
// Плохо
let mut vec = Vec::new();
for i in 0..1000 {
    vec.push(i);
}

// Хорошо
let mut vec = Vec::with_capacity(1000);
for i in 0..1000 {
    vec.push(i);
}
```

### 2. Профилирование

- **Регулярно профилируйте код** с помощью `perf` или `flamegraph`
- **Используйте встроенный `Profiler`** для измерения времени выполнения
- **Оптимизируйте горячие пути** на основе данных профилирования

### 3. Индексация

- **Всегда создавайте индексы** для часто используемых колонок
- **Используйте составные индексы** для запросов с несколькими условиями
- **Обновляйте статистику индексов** регулярно

### 4. Кэширование

- **Кэшируйте результаты запросов** с использованием `QueryCache`
- **Используйте подходящую стратегию кэширования** (LRU для временных данных, LFU для часто используемых)
- **Устанавливайте разумный TTL** для кэшированных данных

---

## Безопасность

### 1. Валидация входных данных

Всегда валидируйте входные данные:

```rust
fn create_table(name: String, columns: Vec<Column>) -> Result<Table> {
    // Валидация имени таблицы
    if name.is_empty() {
        return Err(ValidationError::EmptyName);
    }
    if !is_valid_identifier(&name) {
        return Err(ValidationError::InvalidIdentifier(name));
    }
    
    // Валидация колонок
    if columns.is_empty() {
        return Err(ValidationError::NoColumns);
    }
    
    // ...
}
```

### 2. SQL Injection

- **Всегда используйте параметризованные запросы**
- **Никогда не конкатенируйте пользовательский ввод** в SQL запросы напрямую
- **Используйте парсер SQL** для безопасной обработки запросов

### 3. Управление секретами

- **Никогда не храните секреты в коде**
- **Используйте переменные окружения** для конфигурации
- **Используйте безопасное хранение паролей** (bcrypt)

---

## Документация

### 1. Комментарии в коде

- **Используйте документационные комментарии** (`///`) для публичных API
- **Объясняйте "почему", а не "что"**: код должен быть самодокументирующимся
- **Добавляйте примеры использования** в документацию:

```rust
/// Выполняет SQL запрос и возвращает результат.
///
/// # Примеры
///
/// ```rust
/// let result = router.route(Query {
///     query_type: QueryType::Relational,
///     content: "SELECT * FROM users".to_string(),
/// }).await?;
/// ```
pub async fn route(&self, query: Query) -> Result<QueryResult> {
    // ...
}
```

### 2. README файлы

- **Каждый модуль должен иметь README** если он достаточно сложный
- **Включайте примеры использования** в README
- **Объясняйте архитектурные решения**

### 3. API документация

- **Генерируйте документацию** с помощью `cargo doc`
- **Используйте OpenAPI** для REST API
- **Поддерживайте документацию в актуальном состоянии**

---

## Code Review

### Чек-лист для ревьюеров

- [ ] Код следует принципам Rust идиомам
- [ ] Все ошибки обрабатываются правильно
- [ ] Нет использования `unwrap()` в production коде
- [ ] Добавлены тесты для новой функциональности
- [ ] Документация обновлена
- [ ] Нет утечек памяти или race conditions
- [ ] Производительность учитывается
- [ ] Безопасность проверена

### Чек-лист для авторов

- [ ] Код компилируется без предупреждений
- [ ] Все тесты проходят
- [ ] Код отформатирован (`cargo fmt`)
- [ ] Линтер не находит проблем (`cargo clippy`)
- [ ] Документация обновлена
- [ ] Добавлены примеры использования

---

## Полезные ресурсы

- [Rust Book](https://doc.rust-lang.org/book/)
- [Rust API Guidelines](https://rust-lang.github.io/api-guidelines/)
- [Tokio Tutorial](https://tokio.rs/tokio/tutorial)
- [The Rust Performance Book](https://nnethercote.github.io/perf-book/)

---

**Последнее обновление**: 2024
**Версия**: 1.0

