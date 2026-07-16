# Документация языка запросов StalkDB

## Обзор

StalkDB поддерживает расширенный SQL-подобный язык запросов, который позволяет работать с тремя моделями данных:
- **Реляционная модель** - традиционные SQL запросы
- **Key-Value модель** - доступ через специальный синтаксис
- **Полнотекстовый поиск** - интеграция в SQL запросы

---

## 📋 СОДЕРЖАНИЕ

1. [Реляционные запросы](#реляционные-запросы)
2. [Key-Value запросы](#key-value-запросы)
3. [Полнотекстовый поиск](#полнотекстовый-поиск)
4. [Комбинированные запросы](#комбинированные-запросы)
5. [Типы данных](#типы-данных)
6. [Функции](#функции)
7. [Примеры](#примеры)

---

## РЕЛЯЦИОННЫЕ ЗАПРОСЫ

### CREATE TABLE

Создание таблицы с указанием колонок и их типов.

**Синтаксис:**
```sql
CREATE TABLE table_name (
    column1 TYPE [constraints],
    column2 TYPE [constraints],
    ...
);
```

**Примеры:**
```sql
-- Простая таблица
CREATE TABLE users (
    id INT64,
    name STRING(100),
    email STRING(255),
    age INT32
);

-- Таблица с различными типами данных
CREATE TABLE products (
    id INT64,
    name STRING(200),
    price FLOAT64,
    description STRING(1000),
    created_at TIMESTAMP,
    active BOOLEAN
);
```

**Поддерживаемые типы данных:**
- `INT32`, `INT64` - целые числа
- `FLOAT32`, `FLOAT64` - числа с плавающей точкой
- `STRING(n)` - строки с максимальной длиной
- `BOOLEAN` - логические значения
- `TIMESTAMP` - временные метки
- `BLOB` - бинарные данные
- `JSON` - JSON объекты

### DROP TABLE

Удаление таблицы.

**Синтаксис:**
```sql
DROP TABLE table_name;
```

**Пример:**
```sql
DROP TABLE old_table;
```

### INSERT

Вставка строк в таблицу.

**Синтаксис:**
```sql
INSERT INTO table_name (column1, column2, ...) VALUES (value1, value2, ...);
INSERT INTO table_name VALUES (value1, value2, ...);
```

**Примеры:**
```sql
-- Вставка с указанием колонок
INSERT INTO users (id, name, email, age) VALUES (1, 'John Doe', 'john@example.com', 30);

-- Вставка без указания колонок (все колонки по порядку)
INSERT INTO users VALUES (2, 'Jane Smith', 'jane@example.com', 25);

-- Вставка нескольких строк
INSERT INTO users (id, name, email, age) VALUES 
    (3, 'Bob Johnson', 'bob@example.com', 35),
    (4, 'Alice Brown', 'alice@example.com', 28);
```

### SELECT

Выборка данных из таблицы.

**Синтаксис:**
```sql
SELECT [DISTINCT] column1, column2, ...
FROM table_name
[WHERE condition]
[GROUP BY column1, column2, ...]
[HAVING condition]
[ORDER BY column1 [ASC|DESC], column2 [ASC|DESC], ...]
[LIMIT n]
[OFFSET m];
```

**Примеры:**
```sql
-- Простой SELECT
SELECT * FROM users;

-- SELECT с условием
SELECT name, email FROM users WHERE age > 25;

-- SELECT с сортировкой
SELECT * FROM users ORDER BY age DESC;

-- SELECT с группировкой
SELECT age, COUNT(*) FROM users GROUP BY age;

-- SELECT с HAVING
SELECT age, COUNT(*) FROM users GROUP BY age HAVING COUNT(*) > 1;

-- SELECT с DISTINCT
SELECT DISTINCT age FROM users;

-- SELECT с LIMIT и OFFSET
SELECT * FROM users ORDER BY id LIMIT 10 OFFSET 20;
```

**WHERE условия:**
- `=` - равно
- `<>` или `!=` - не равно
- `<`, `>`, `<=`, `>=` - сравнения
- `LIKE` - поиск по шаблону
- `IN` - проверка вхождения в список
- `AND`, `OR`, `NOT` - логические операторы

**Примеры WHERE:**
```sql
-- Простые условия
SELECT * FROM users WHERE age = 30;
SELECT * FROM users WHERE age > 25 AND age < 40;
SELECT * FROM users WHERE name LIKE 'John%';

-- IN условие
SELECT * FROM users WHERE age IN (25, 30, 35);

-- Комбинированные условия
SELECT * FROM users WHERE (age > 25 OR age < 20) AND email IS NOT NULL;
```

### UPDATE

Обновление данных в таблице.

**Синтаксис:**
```sql
UPDATE table_name
SET column1 = value1, column2 = value2, ...
[WHERE condition];
```

**Примеры:**
```sql
-- Обновление всех строк
UPDATE users SET age = age + 1;

-- Обновление с условием
UPDATE users SET email = 'new@example.com' WHERE id = 1;

-- Обновление нескольких колонок
UPDATE users SET name = 'John Updated', age = 31 WHERE id = 1;
```

### DELETE

Удаление строк из таблицы.

**Синтаксис:**
```sql
DELETE FROM table_name [WHERE condition];
```

**Примеры:**
```sql
-- Удаление всех строк (осторожно!)
DELETE FROM users;

-- Удаление с условием
DELETE FROM users WHERE age < 18;

-- Удаление по ID
DELETE FROM users WHERE id = 1;
```

### JOIN

Объединение таблиц.

**Синтаксис:**
```sql
SELECT ...
FROM table1
[INNER|LEFT|RIGHT|FULL OUTER] JOIN table2 ON condition
[WHERE ...];
```

**Типы JOIN:**
- `INNER JOIN` - только совпадающие строки
- `LEFT JOIN` - все строки из левой таблицы
- `RIGHT JOIN` - все строки из правой таблицы
- `FULL OUTER JOIN` - все строки из обеих таблиц

**Примеры:**
```sql
-- INNER JOIN
SELECT u.name, o.order_id, o.total
FROM users u
INNER JOIN orders o ON u.id = o.user_id;

-- LEFT JOIN
SELECT u.name, o.order_id
FROM users u
LEFT JOIN orders o ON u.id = o.user_id;

-- Множественные JOIN
SELECT u.name, o.order_id, p.product_name
FROM users u
INNER JOIN orders o ON u.id = o.user_id
INNER JOIN order_items oi ON o.order_id = oi.order_id
INNER JOIN products p ON oi.product_id = p.id;
```

### Подзапросы

Подзапросы в WHERE, FROM и SELECT.

**Примеры:**
```sql
-- Подзапрос в WHERE
SELECT * FROM users 
WHERE age > (SELECT AVG(age) FROM users);

-- Подзапрос с EXISTS
SELECT * FROM users u
WHERE EXISTS (SELECT 1 FROM orders o WHERE o.user_id = u.id);

-- Подзапрос с IN
SELECT * FROM users
WHERE id IN (SELECT user_id FROM orders);

-- Подзапрос в FROM (derived table)
SELECT u.name, o.order_count
FROM users u
INNER JOIN (
    SELECT user_id, COUNT(*) as order_count
    FROM orders
    GROUP BY user_id
) o ON u.id = o.user_id;

-- Скалярный подзапрос в SELECT
SELECT 
    name,
    (SELECT COUNT(*) FROM orders WHERE user_id = users.id) as order_count
FROM users;
```

### Агрегатные функции

**Поддерживаемые функции:**
- `COUNT(*)` - количество строк
- `COUNT(column)` - количество не-NULL значений
- `COUNT(DISTINCT column)` - количество уникальных значений
- `SUM(column)` - сумма
- `AVG(column)` - среднее значение
- `MIN(column)` - минимальное значение
- `MAX(column)` - максимальное значение

**Примеры:**
```sql
-- Простые агрегаты
SELECT COUNT(*) FROM users;
SELECT AVG(age) FROM users;
SELECT SUM(price) FROM products;

-- GROUP BY с агрегатами
SELECT age, COUNT(*) as count
FROM users
GROUP BY age;

-- HAVING с агрегатами
SELECT age, COUNT(*) as count
FROM users
GROUP BY age
HAVING COUNT(*) > 1;
```

### Оконные функции

**Поддерживаемые функции:**
- `ROW_NUMBER()` - номер строки
- `RANK()` - ранг с пропусками
- `DENSE_RANK()` - ранг без пропусков
- `SUM()`, `AVG()`, `COUNT()`, `MIN()`, `MAX()` - агрегатные функции в окнах

**Синтаксис:**
```sql
SELECT 
    column1,
    window_function() OVER (PARTITION BY column2 ORDER BY column3)
FROM table_name;
```

**Примеры:**
```sql
-- ROW_NUMBER
SELECT 
    name,
    age,
    ROW_NUMBER() OVER (ORDER BY age DESC) as rank
FROM users;

-- RANK
SELECT 
    name,
    score,
    RANK() OVER (ORDER BY score DESC) as rank
FROM scores;

-- Окна с PARTITION BY
SELECT 
    department,
    name,
    salary,
    RANK() OVER (PARTITION BY department ORDER BY salary DESC) as dept_rank
FROM employees;

-- Агрегатные функции в окнах
SELECT 
    name,
    month,
    sales,
    SUM(sales) OVER (PARTITION BY name ORDER BY month) as running_total
FROM sales_data;
```

### UNION, INTERSECT, EXCEPT

Операции над множествами.

**Синтаксис:**
```sql
SELECT ... FROM table1
UNION [ALL]
SELECT ... FROM table2;

SELECT ... FROM table1
INTERSECT
SELECT ... FROM table2;

SELECT ... FROM table1
EXCEPT
SELECT ... FROM table2;
```

**Примеры:**
```sql
-- UNION
SELECT name FROM users WHERE age > 30
UNION
SELECT name FROM customers WHERE age > 30;

-- INTERSECT
SELECT id FROM users
INTERSECT
SELECT user_id FROM orders;

-- EXCEPT
SELECT id FROM users
EXCEPT
SELECT user_id FROM orders;
```

---

## KEY-VALUE ЗАПРОСЫ

### KV_TABLE синтаксис

Доступ к key-value данным через SQL.

**Синтаксис:**
```sql
SELECT * FROM KV_TABLE('table_name') [WHERE conditions];
```

**Примеры:**
```sql
-- Простой доступ
SELECT * FROM KV_TABLE('cache');

-- С условиями
SELECT * FROM KV_TABLE('cache') WHERE key = 'user:123';

-- JOIN с реляционными таблицами
SELECT u.name, kv.value
FROM users u
INNER JOIN KV_TABLE('user_cache') kv ON u.id = CAST(kv.key AS INT64)
WHERE kv.value IS NOT NULL;

-- WHERE с LIKE для ключей
SELECT * FROM KV_TABLE('cache') WHERE key LIKE 'user:%';
```

### Key-Value операции (через расширенный SQL)

**SET:**
```sql
SET key = value IN KV_TABLE('table_name');
```

**GET:**
```sql
GET key FROM KV_TABLE('table_name');
```

**DELETE:**
```sql
DELETE FROM KV_TABLE('table_name') WHERE key = 'some_key';
```

**SCAN:**
```sql
SCAN KV_TABLE('table_name') [WHERE conditions];
```

**Примеры:**
```sql
-- Установка значения
SET 'user:123' = '{"name": "John"}' IN KV_TABLE('cache');

-- Получение значения
GET 'user:123' FROM KV_TABLE('cache');

-- Удаление
DELETE FROM KV_TABLE('cache') WHERE key = 'user:123';

-- Сканирование
SCAN KV_TABLE('cache') WHERE key LIKE 'user:%';
```

---

## ПОЛНОТЕКСТОВЫЙ ПОИСК

### MATCH оператор

Поиск в текстовых полях.

**Синтаксис:**
```sql
SELECT ... FROM table_name
WHERE MATCH(column, 'search query');
```

**Примеры:**
```sql
-- Простой поиск
SELECT * FROM articles WHERE MATCH(content, 'database');

-- Поиск с несколькими словами
SELECT * FROM articles WHERE MATCH(content, 'database performance');

-- Поиск с ранжированием
SELECT 
    title,
    content,
    MATCH(content, 'database') as score
FROM articles
WHERE MATCH(content, 'database')
ORDER BY score DESC;

-- Комбинированный поиск
SELECT * FROM articles
WHERE MATCH(content, 'database') AND published = true
ORDER BY MATCH(content, 'database') DESC;
```

### Фразовый поиск

Поиск точных фраз.

**Синтаксис:**
```sql
WHERE MATCH(column, '"exact phrase"');
```

**Пример:**
```sql
SELECT * FROM articles WHERE MATCH(content, '"database management"');
```

### Proximity поиск

Поиск слов в определённой близости.

**Синтаксис:**
```sql
WHERE MATCH(column, 'word1 word2~5');
```

**Пример:**
```sql
SELECT * FROM articles WHERE MATCH(content, 'database performance~3');
```

---

## КОМБИНИРОВАННЫЕ ЗАПРОСЫ

### SQL с полнотекстовым поиском

**Примеры:**
```sql
-- Поиск с JOIN
SELECT a.title, a.content, u.name
FROM articles a
INNER JOIN users u ON a.author_id = u.id
WHERE MATCH(a.content, 'database')
ORDER BY MATCH(a.content, 'database') DESC;

-- Поиск с агрегацией
SELECT 
    u.name,
    COUNT(*) as article_count,
    AVG(MATCH(a.content, 'database')) as avg_score
FROM users u
INNER JOIN articles a ON u.id = a.author_id
WHERE MATCH(a.content, 'database')
GROUP BY u.name
ORDER BY avg_score DESC;
```

### SQL с Key-Value данными

**Примеры:**
```sql
-- JOIN с key-value
SELECT 
    u.name,
    u.email,
    kv.value as cached_data
FROM users u
LEFT JOIN KV_TABLE('user_cache') kv ON u.id = CAST(kv.key AS INT64);

-- Агрегация с key-value
SELECT 
    COUNT(*) as total_users,
    COUNT(kv.value) as cached_count
FROM users u
LEFT JOIN KV_TABLE('user_cache') kv ON u.id = CAST(kv.key AS INT64);
```

### Комбинированный поиск

**Пример:**
```sql
SELECT 
    a.title,
    a.content,
    u.name,
    kv.value as metadata
FROM articles a
INNER JOIN users u ON a.author_id = u.id
LEFT JOIN KV_TABLE('article_metadata') kv ON a.id = CAST(kv.key AS INT64)
WHERE MATCH(a.content, 'database')
  AND u.age > 25
ORDER BY MATCH(a.content, 'database') DESC;
```

---

## ТИПЫ ДАННЫХ

### Числовые типы

- `INT32` - 32-битное целое число (-2,147,483,648 до 2,147,483,647)
- `INT64` - 64-битное целое число
- `FLOAT32` - 32-битное число с плавающей точкой
- `FLOAT64` - 64-битное число с плавающей точкой

**Примеры:**
```sql
CREATE TABLE numbers (
    id INT64,
    small_num INT32,
    large_num INT64,
    price FLOAT64
);
```

### Строковые типы

- `STRING(n)` - строка с максимальной длиной n символов

**Примеры:**
```sql
CREATE TABLE text_data (
    id INT64,
    name STRING(100),
    description STRING(1000),
    email STRING(255)
);
```

### Другие типы

- `BOOLEAN` - логическое значение (true/false)
- `TIMESTAMP` - временная метка
- `BLOB` - бинарные данные
- `JSON` - JSON объекты

**Примеры:**
```sql
CREATE TABLE mixed (
    id INT64,
    active BOOLEAN,
    created_at TIMESTAMP,
    data BLOB,
    metadata JSON
);
```

---

## ФУНКЦИИ

### Строковые функции

- `LENGTH(string)` - длина строки
- `UPPER(string)` - преобразование в верхний регистр
- `LOWER(string)` - преобразование в нижний регистр
- `SUBSTRING(string, start, length)` - подстрока
- `TRIM(string)` - удаление пробелов
- `CONCAT(string1, string2, ...)` - конкатенация строк

**Примеры:**
```sql
SELECT 
    name,
    LENGTH(name) as name_length,
    UPPER(name) as name_upper,
    SUBSTRING(email, 1, 5) as email_prefix
FROM users;
```

### Математические функции

- `ABS(number)` - абсолютное значение
- `ROUND(number, decimals)` - округление
- `FLOOR(number)` - округление вниз
- `CEIL(number)` - округление вверх
- `POW(base, exponent)` - возведение в степень
- `SQRT(number)` - квадратный корень

**Примеры:**
```sql
SELECT 
    price,
    ROUND(price, 2) as rounded_price,
    FLOOR(price) as floor_price,
    CEIL(price) as ceil_price
FROM products;
```

### Функции даты и времени

- `NOW()` - текущая дата и время
- `YEAR(timestamp)` - год
- `MONTH(timestamp)` - месяц
- `DAY(timestamp)` - день
- `HOUR(timestamp)` - час
- `MINUTE(timestamp)` - минута
- `SECOND(timestamp)` - секунда

**Примеры:**
```sql
SELECT 
    created_at,
    YEAR(created_at) as year,
    MONTH(created_at) as month,
    DAY(created_at) as day
FROM orders;
```

---

## ПРИМЕРЫ

### Пример 1: Простая база данных пользователей

```sql
-- Создание таблицы
CREATE TABLE users (
    id INT64,
    name STRING(100),
    email STRING(255),
    age INT32,
    created_at TIMESTAMP
);

-- Вставка данных
INSERT INTO users (id, name, email, age, created_at) VALUES
    (1, 'John Doe', 'john@example.com', 30, NOW()),
    (2, 'Jane Smith', 'jane@example.com', 25, NOW()),
    (3, 'Bob Johnson', 'bob@example.com', 35, NOW());

-- Запросы
SELECT * FROM users;
SELECT name, email FROM users WHERE age > 25;
SELECT age, COUNT(*) FROM users GROUP BY age;
```

### Пример 2: E-commerce база данных

```sql
-- Таблицы
CREATE TABLE products (
    id INT64,
    name STRING(200),
    price FLOAT64,
    description STRING(1000),
    category_id INT64
);

CREATE TABLE orders (
    id INT64,
    user_id INT64,
    total FLOAT64,
    created_at TIMESTAMP
);

CREATE TABLE order_items (
    order_id INT64,
    product_id INT64,
    quantity INT32,
    price FLOAT64
);

-- Запрос с JOIN
SELECT 
    o.id as order_id,
    u.name as user_name,
    p.name as product_name,
    oi.quantity,
    oi.price
FROM orders o
INNER JOIN users u ON o.user_id = u.id
INNER JOIN order_items oi ON o.id = oi.order_id
INNER JOIN products p ON oi.product_id = p.id
WHERE o.created_at > '2024-01-01'
ORDER BY o.created_at DESC;
```

### Пример 3: Поиск с полнотекстовым индексом

```sql
-- Таблица статей
CREATE TABLE articles (
    id INT64,
    title STRING(200),
    content STRING(10000),
    author_id INT64,
    published BOOLEAN
);

-- Поиск
SELECT 
    title,
    content,
    MATCH(content, 'database performance') as relevance
FROM articles
WHERE MATCH(content, 'database performance')
  AND published = true
ORDER BY relevance DESC
LIMIT 10;
```

### Пример 4: Комбинированный запрос

```sql
-- Поиск статей с информацией об авторах и кэшированными данными
SELECT 
    a.title,
    a.content,
    u.name as author_name,
    u.email as author_email,
    kv.value as cached_metadata,
    MATCH(a.content, 'database') as search_score
FROM articles a
INNER JOIN users u ON a.author_id = u.id
LEFT JOIN KV_TABLE('article_cache') kv ON a.id = CAST(kv.key AS INT64)
WHERE MATCH(a.content, 'database')
  AND a.published = true
  AND u.age > 25
ORDER BY search_score DESC, a.id
LIMIT 20;
```

---

## ОГРАНИЧЕНИЯ

### Текущие ограничения версии 1.0:

1. **Correlated subqueries** - не поддерживаются (отложено до версии 2.0)
2. **NOT оператор в full-text поиске** - не поддерживается (отложено до версии 2.0)
3. **Скобки в full-text запросах** - не поддерживаются (отложено до версии 2.0)
4. **BM25 ранжирование** - используется TF-IDF (BM25 отложено до версии 2.0)
5. **Hash Join** - используется nested loop join (hash join отложено до версии 2.0)
6. **Оптимизация оконных функций** - базовая реализация (оптимизация отложена до версии 2.0)

### Планируется в версии 2.0:

- Correlated subqueries
- NOT оператор в full-text поиске
- Скобки в full-text запросах
- BM25 ранжирование
- Hash Join оптимизация
- Оптимизация оконных функций
- Расширенные функции даты и времени
- Пользовательские функции

---

## ЛУЧШИЕ ПРАКТИКИ

### Производительность

1. **Используйте индексы:**
   ```sql
   -- Создание индекса
   CREATE INDEX idx_email ON users(email);
   ```

2. **Ограничивайте результаты:**
   ```sql
   SELECT * FROM users LIMIT 100;
   ```

3. **Используйте WHERE для фильтрации:**
   ```sql
   SELECT * FROM users WHERE age > 25;  -- Хорошо
   SELECT * FROM users;  -- Плохо (если таблица большая)
   ```

4. **Избегайте SELECT *:**
   ```sql
   SELECT name, email FROM users;  -- Хорошо
   SELECT * FROM users;  -- Плохо (если нужны не все колонки)
   ```

### Безопасность

1. **Используйте параметризованные запросы** (через API)
2. **Валидируйте входные данные**
3. **Ограничивайте права доступа** (через RBAC)

### Читаемость

1. **Используйте алиасы:**
   ```sql
   SELECT u.name, o.total
   FROM users u
   INNER JOIN orders o ON u.id = o.user_id;
   ```

2. **Форматируйте запросы:**
   ```sql
   SELECT 
       u.name,
       u.email,
       COUNT(o.id) as order_count
   FROM users u
   LEFT JOIN orders o ON u.id = o.user_id
   WHERE u.age > 25
   GROUP BY u.id, u.name, u.email
   ORDER BY order_count DESC;
   ```

---

## ДОПОЛНИТЕЛЬНЫЕ РЕСУРСЫ

- [API Documentation](./api_documentation.md) - документация API
- [User Guide](./user_guide.md) - руководство пользователя
- [Architecture](./architecture.md) - архитектура системы

---

**Версия документа:** 1.0  
**Последнее обновление:** [Дата]

