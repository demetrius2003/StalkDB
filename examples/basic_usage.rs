//! Базовый пример использования StalkDB через REST API
//!
//! Этот пример демонстрирует:
//! - Создание таблиц
//! - Вставку данных
//! - Выборку данных
//! - Key-Value операции
//! - Полнотекстовый поиск

/// Пример работы с реляционной моделью
pub fn example_relational() {
    println!("=== Пример: Реляционная модель ===\n");
    
    // 1. Создание таблицы через REST API
    println!("1. Создание таблицы 'users':");
    println!("   POST /api/v1/tables");
    println!("   {{");
    println!("     \"name\": \"users\",");
    println!("     \"columns\": [");
    println!("       {{\"name\": \"id\", \"data_type\": \"Int32\", \"nullable\": false}},");
    println!("       {{\"name\": \"name\", \"data_type\": \"String\", \"nullable\": true}},");
    println!("       {{\"name\": \"email\", \"data_type\": \"String\", \"nullable\": true}}");
    println!("     ]");
    println!("   }}\n");
    
    // 2. Вставка данных
    println!("2. Вставка данных:");
    println!("   POST /api/v1/tables/users/rows");
    println!("   [{{");
    println!("     \"id\": 1,");
    println!("     \"name\": \"John Doe\",");
    println!("     \"email\": \"john@example.com\"");
    println!("   }}]\n");
    
    // 3. Выборка данных
    println!("3. Выборка данных:");
    println!("   GET /api/v1/tables/users/rows\n");
    
    // 4. SQL запросы
    println!("4. SQL запросы:");
    println!("   POST /api/v1/query");
    println!("   {{");
    println!("     \"query\": \"SELECT * FROM users WHERE id > 0\"");
    println!("   }}\n");
}

/// Пример работы с Key-Value моделью
pub fn example_keyvalue() {
    println!("=== Пример: Key-Value модель ===\n");
    
    // 1. Установка значения
    println!("1. Установка значения:");
    println!("   PUT /api/v1/kv/user:1");
    println!("   {{");
    println!("     \"type\": \"String\",");
    println!("     \"value\": \"John Doe\"");
    println!("   }}\n");
    
    // 2. Получение значения
    println!("2. Получение значения:");
    println!("   GET /api/v1/kv/user:1\n");
    
    // 3. Удаление значения
    println!("3. Удаление значения:");
    println!("   DELETE /api/v1/kv/user:1\n");
    
    // 4. Пакетные операции
    println!("4. Пакетные операции:");
    println!("   POST /api/v1/kv/batch");
    println!("   {{");
    println!("     \"operations\": [");
    println!("       {{\"type\": \"set\", \"key\": \"key1\", \"value\": {{...}}}},");
    println!("       {{\"type\": \"get\", \"key\": \"key2\"}}");
    println!("     ]");
    println!("   }}\n");
}

/// Пример работы с полнотекстовым поиском
pub fn example_fulltext() {
    println!("=== Пример: Полнотекстовый поиск ===\n");
    
    // 1. Индексирование документа
    println!("1. Индексирование документа:");
    println!("   POST /api/v1/ft/index");
    println!("   {{");
    println!("     \"index_name\": \"articles\",");
    println!("     \"document_id\": \"doc1\",");
    println!("     \"fields\": {{");
    println!("       \"title\": \"Introduction to StalkDB\",");
    println!("       \"content\": \"StalkDB is a multimodal database...\"");
    println!("     }}");
    println!("   }}\n");
    
    // 2. Поиск
    println!("2. Поиск:");
    println!("   POST /api/v1/ft/search");
    println!("   {{");
    println!("     \"index_name\": \"articles\",");
    println!("     \"query\": \"StalkDB database\",");
    println!("     \"limit\": 10");
    println!("   }}\n");
    
    // 3. Получение информации об индексе
    println!("3. Получение информации об индексе:");
    println!("   GET /api/v1/ft/index/articles\n");
    
    // 4. Удаление индекса
    println!("4. Удаление индекса:");
    println!("   DELETE /api/v1/ft/index/articles\n");
}

/// Пример комбинированных запросов
pub fn example_combined() {
    println!("=== Пример: Комбинированные запросы ===\n");
    
    // 1. SQL с полнотекстовым поиском
    println!("1. SQL с полнотекстовым поиском:");
    println!("   POST /api/v1/query");
    println!("   {{");
    println!("     \"query\": \"SELECT * FROM articles WHERE MATCH(content, 'database')\"");
    println!("   }}\n");
    
    // 2. SQL с Key-Value таблицами
    println!("2. SQL с Key-Value таблицами:");
    println!("   POST /api/v1/query");
    println!("   {{");
    println!("     \"query\": \"SELECT * FROM KV_TABLE('users') WHERE key LIKE 'user:%'\"");
    println!("   }}\n");
}

/// Пример транзакций
pub fn example_transactions() {
    println!("=== Пример: Транзакции ===\n");
    
    // 1. Начало транзакции
    println!("1. Начало транзакции:");
    println!("   POST /api/v1/transactions");
    println!("   {{");
    println!("     \"isolation_level\": \"REPEATABLE_READ\"");
    println!("   }}\n");
    
    // 2. Операции в транзакции
    println!("2. Операции в транзакции (используя transaction_id из ответа)\n");
    
    // 3. Коммит транзакции
    println!("3. Коммит транзакции:");
    println!("   POST /api/v1/transactions/{{transaction_id}}/commit\n");
    
    // 4. Откат транзакции
    println!("4. Откат транзакции:");
    println!("   POST /api/v1/transactions/{{transaction_id}}/rollback\n");
}

fn main() {
    println!("StalkDB - Примеры использования\n");
    println!("{}", "=".repeat(50));
    println!();
    
    example_relational();
    example_keyvalue();
    example_fulltext();
    example_combined();
    example_transactions();
    
    println!("{}", "=".repeat(50));
    println!("\nДля запуска сервера:");
    println!("  cargo run --bin stalkdb-server");
    println!("\nДля печати примеров REST API:");
    println!("  cargo run --example basic_usage -p stalkdb-server");
    println!("\nДля тестирования API используйте curl или любой HTTP клиент.");
    println!("Пример:");
    println!("  curl -X POST http://localhost:8080/api/v1/tables \\");
    println!("    -H 'Content-Type: application/json' \\");
    println!("    -d '{{\"name\": \"users\", \"columns\": [...]}}'");
}

