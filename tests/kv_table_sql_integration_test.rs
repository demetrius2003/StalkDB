//! Integration тесты для SQL с KV_TABLE синтаксисом

use stalkdb_api::rest::RestApiState;
use stalkdb_api::router::QueryRouter;
use stalkdb_api::router::Query;
use stalkdb_api::router::QueryType;
use stalkdb_relational::Database;
use stalkdb_keyvalue::{KeyValueStore, KeyValue};
use std::sync::Arc;

/// Создать тестовое состояние с key-value данными
async fn create_test_state() -> RestApiState {
    let relational_db = Arc::new(Database::new("test".to_string()));
    let keyvalue_store = Arc::new(KeyValueStore::new("test".to_string()));
    
    // Создаём key-value таблицу и добавляем данные
    keyvalue_store.create_table("test_kv".to_string()).unwrap();
    let kv_table = keyvalue_store.get_table("test_kv").unwrap();
    
    // Добавляем несколько ключей
    kv_table.set("key1".to_string(), KeyValue::String("value1".to_string())).unwrap();
    kv_table.set("key2".to_string(), KeyValue::Int(42)).unwrap();
    kv_table.set("key3".to_string(), KeyValue::Float(3.15)).unwrap();
    kv_table.set("key4".to_string(), KeyValue::String("another value".to_string())).unwrap();
    
    RestApiState::with_stores(relational_db, keyvalue_store)
}

#[tokio::test]
async fn test_kv_table_select_all() {
    let state = create_test_state().await;
    let router = QueryRouter::new(state);
    
    // Тест SELECT * FROM KV_TABLE
    let query = Query {
        query_type: QueryType::Relational,
        content: "SELECT * FROM KV_TABLE('test_kv')".to_string(),
    };
    
    let result = router.route(query).await;
    assert!(result.is_ok());
    
    let query_result = result.unwrap();
    assert!(!query_result.rows.is_empty());
    assert!(query_result.columns.contains(&"key".to_string()));
    assert!(query_result.columns.contains(&"value".to_string()));
    
    // Проверяем, что есть данные
    assert!(query_result.rows.len() >= 4);
}

#[tokio::test]
async fn test_kv_table_select_key_value() {
    let state = create_test_state().await;
    let router = QueryRouter::new(state);
    
    // Тест SELECT key, value FROM KV_TABLE
    let query = Query {
        query_type: QueryType::Relational,
        content: "SELECT key, value FROM KV_TABLE('test_kv')".to_string(),
    };
    
    let result = router.route(query).await;
    assert!(result.is_ok());
    
    let query_result = result.unwrap();
    assert!(!query_result.rows.is_empty());
    assert_eq!(query_result.columns.len(), 2);
    assert!(query_result.columns.contains(&"key".to_string()));
    assert!(query_result.columns.contains(&"value".to_string()));
    
    // Проверяем, что ключи присутствуют
    let keys: Vec<String> = query_result.rows.iter()
        .filter_map(|row| {
            if let Some(key_pos) = query_result.columns.iter().position(|c| c == "key") {
                if let serde_json::Value::String(key) = &row[key_pos] {
                    Some(key.clone())
                } else {
                    None
                }
            } else {
                None
            }
        })
        .collect();
    
    assert!(keys.contains(&"key1".to_string()));
    assert!(keys.contains(&"key2".to_string()));
}

#[tokio::test]
async fn test_kv_table_order_by_key() {
    let state = create_test_state().await;
    let router = QueryRouter::new(state);
    
    // Тест SELECT * FROM KV_TABLE ORDER BY key
    let query = Query {
        query_type: QueryType::Relational,
        content: "SELECT key, value FROM KV_TABLE('test_kv') ORDER BY key ASC".to_string(),
    };
    
    let result = router.route(query).await;
    assert!(result.is_ok());
    
    let query_result = result.unwrap();
    assert!(!query_result.rows.is_empty());
    
    // Проверяем, что результаты отсортированы по ключу
    let key_pos = query_result.columns.iter().position(|c| c == "key").unwrap();
    let mut prev_key = String::new();
    for row in &query_result.rows {
        if let serde_json::Value::String(key) = &row[key_pos] {
            assert!(key >= &prev_key, "Results should be sorted by key ASC");
            prev_key = key.clone();
        }
    }
}

#[tokio::test]
async fn test_kv_table_order_by_key_desc() {
    let state = create_test_state().await;
    let router = QueryRouter::new(state);
    
    // Тест SELECT * FROM KV_TABLE ORDER BY key DESC
    let query = Query {
        query_type: QueryType::Relational,
        content: "SELECT key, value FROM KV_TABLE('test_kv') ORDER BY key DESC".to_string(),
    };
    
    let result = router.route(query).await;
    assert!(result.is_ok());
    
    let query_result = result.unwrap();
    assert!(!query_result.rows.is_empty());
    
    // Проверяем, что результаты отсортированы по убыванию ключа
    let key_pos = query_result.columns.iter().position(|c| c == "key").unwrap();
    let mut prev_key = String::from("zzz"); // Начальное значение больше любого ключа
    for row in &query_result.rows {
        if let serde_json::Value::String(key) = &row[key_pos] {
            assert!(key <= &prev_key, "Results should be sorted by key DESC");
            prev_key = key.clone();
        }
    }
}

#[tokio::test]
async fn test_kv_table_distinct() {
    let state = create_test_state().await;
    
    // Добавляем дубликат значения
    let kv_table = state.keyvalue_store.get_table("test_kv").unwrap();
    kv_table.set("key5".to_string(), KeyValue::String("value1".to_string())).unwrap();
    
    let router = QueryRouter::new(state);
    
    // Тест SELECT DISTINCT value FROM KV_TABLE
    let query = Query {
        query_type: QueryType::Relational,
        content: "SELECT DISTINCT value FROM KV_TABLE('test_kv')".to_string(),
    };
    
    let result = router.route(query).await;
    assert!(result.is_ok());
    
    let query_result = result.unwrap();
    assert!(!query_result.rows.is_empty());
    
    // Проверяем, что DISTINCT работает (все строки уникальны)
    use std::collections::HashSet;
    let mut seen = HashSet::new();
    for row in &query_result.rows {
        let key: Vec<String> = row.iter().map(|v| format!("{:?}", v)).collect();
        assert!(seen.insert(key), "DISTINCT should remove duplicates");
    }
}

#[tokio::test]
async fn test_kv_table_select_key_only() {
    let state = create_test_state().await;
    let router = QueryRouter::new(state);
    
    // Тест SELECT key FROM KV_TABLE
    let query = Query {
        query_type: QueryType::Relational,
        content: "SELECT key FROM KV_TABLE('test_kv')".to_string(),
    };
    
    let result = router.route(query).await;
    assert!(result.is_ok());
    
    let query_result = result.unwrap();
    assert!(!query_result.rows.is_empty());
    assert_eq!(query_result.columns.len(), 1);
    assert_eq!(query_result.columns[0], "key");
    
    // Проверяем, что все значения - строки (ключи)
    for row in &query_result.rows {
        assert_eq!(row.len(), 1);
        assert!(matches!(row[0], serde_json::Value::String(_)));
    }
}

#[tokio::test]
async fn test_kv_table_nonexistent_table() {
    let state = create_test_state().await;
    let router = QueryRouter::new(state);
    
    // Тест SELECT из несуществующей таблицы
    let query = Query {
        query_type: QueryType::Relational,
        content: "SELECT * FROM KV_TABLE('nonexistent')".to_string(),
    };
    
    let result = router.route(query).await;
    // Должна быть ошибка, что таблица не найдена
    assert!(result.is_err());
}

#[tokio::test]
async fn test_kv_table_where_equals() {
    let state = create_test_state().await;
    let router = QueryRouter::new(state);
    
    // Тест SELECT * FROM KV_TABLE WHERE key = 'key1'
    let query = Query {
        query_type: QueryType::Relational,
        content: "SELECT * FROM KV_TABLE('test_kv') WHERE key = 'key1'".to_string(),
    };
    
    let result = router.route(query).await;
    assert!(result.is_ok());
    
    let query_result = result.unwrap();
    assert_eq!(query_result.rows.len(), 1);
    
    let key_pos = query_result.columns.iter().position(|c| c == "key").unwrap();
    if let serde_json::Value::String(key) = &query_result.rows[0][key_pos] {
        assert_eq!(key, "key1");
    }
}

#[tokio::test]
async fn test_kv_table_where_greater_than() {
    let state = create_test_state().await;
    let router = QueryRouter::new(state);
    
    // Тест SELECT * FROM KV_TABLE WHERE key > 'key2'
    let query = Query {
        query_type: QueryType::Relational,
        content: "SELECT * FROM KV_TABLE('test_kv') WHERE key > 'key2'".to_string(),
    };
    
    let result = router.route(query).await;
    assert!(result.is_ok());
    
    let query_result = result.unwrap();
    assert!(!query_result.rows.is_empty());
    
    // Проверяем, что все ключи больше 'key2'
    let key_pos = query_result.columns.iter().position(|c| c == "key").unwrap();
    for row in &query_result.rows {
        if let serde_json::Value::String(key) = &row[key_pos] {
            assert!(key.as_str() > "key2", "Key should be greater than 'key2'");
        }
    }
}

#[tokio::test]
async fn test_kv_table_where_like() {
    let state = create_test_state().await;
    let router = QueryRouter::new(state);
    
    // Тест SELECT * FROM KV_TABLE WHERE key LIKE 'key%'
    let query = Query {
        query_type: QueryType::Relational,
        content: "SELECT * FROM KV_TABLE('test_kv') WHERE key LIKE 'key%'".to_string(),
    };
    
    let result = router.route(query).await;
    assert!(result.is_ok());
    
    let query_result = result.unwrap();
    assert!(!query_result.rows.is_empty());
    
    // Проверяем, что все ключи начинаются с 'key'
    let key_pos = query_result.columns.iter().position(|c| c == "key").unwrap();
    for row in &query_result.rows {
        if let serde_json::Value::String(key) = &row[key_pos] {
            assert!(key.starts_with("key"), "Key should start with 'key'");
        }
    }
}

#[tokio::test]
async fn test_kv_table_where_and() {
    let state = create_test_state().await;
    let router = QueryRouter::new(state);
    
    // Тест SELECT * FROM KV_TABLE WHERE key >= 'key2' AND key <= 'key3'
    let query = Query {
        query_type: QueryType::Relational,
        content: "SELECT * FROM KV_TABLE('test_kv') WHERE key >= 'key2' AND key <= 'key3'".to_string(),
    };
    
    let result = router.route(query).await;
    assert!(result.is_ok());
    
    let query_result = result.unwrap();
    assert!(!query_result.rows.is_empty());
    
    // Проверяем, что все ключи в диапазоне
    let key_pos = query_result.columns.iter().position(|c| c == "key").unwrap();
    for row in &query_result.rows {
        if let serde_json::Value::String(key) = &row[key_pos] {
            assert!(key.as_str() >= "key2" && key.as_str() <= "key3", "Key should be between 'key2' and 'key3'");
        }
    }
}

#[tokio::test]
async fn test_relational_join_kv_table_with_aliases() {
    let relational_db = Arc::new(Database::new("test".to_string()));
    let keyvalue_store = Arc::new(KeyValueStore::new("test".to_string()));

    let schema = stalkdb_relational::TableSchema {
        name: "users".to_string(),
        columns: vec![
            stalkdb_relational::Column {
                name: "id".to_string(),
                data_type: stalkdb_relational::DataType::Int32,
                nullable: false,
                default: None,
                primary_key: true,
                unique: false,
            },
            stalkdb_relational::Column {
                name: "name".to_string(),
                data_type: stalkdb_relational::DataType::String(None),
                nullable: true,
                default: None,
                primary_key: false,
                unique: false,
            },
        ],
        primary_key: Some(vec!["id".to_string()]),
    };
    relational_db.create_table(schema).unwrap();

    let table = relational_db.get_table("users").unwrap();
    table
        .insert(vec![
            stalkdb_relational::Value::Int32(1),
            stalkdb_relational::Value::String("Alice".to_string()),
        ])
        .unwrap();
    table
        .insert(vec![
            stalkdb_relational::Value::Int32(2),
            stalkdb_relational::Value::String("Bob".to_string()),
        ])
        .unwrap();

    keyvalue_store.create_table("user_prefs".to_string()).unwrap();
    let kv_table = keyvalue_store.get_table("user_prefs").unwrap();
    kv_table
        .set("1".to_string(), KeyValue::String("theme=dark".to_string()))
        .unwrap();
    kv_table
        .set("2".to_string(), KeyValue::String("theme=light".to_string()))
        .unwrap();

    let state = RestApiState::with_stores(relational_db, keyvalue_store);
    let router = QueryRouter::new(state);

    let query = Query {
        query_type: QueryType::Relational,
        content: "SELECT u.name, kv.value FROM users u JOIN KV_TABLE('user_prefs') kv ON u.id = kv.key".to_string(),
    };

    let result = router.route(query).await;
    assert!(result.is_ok(), "JOIN failed: {:?}", result.err());

    let query_result = result.unwrap();
    assert_eq!(query_result.columns, vec!["u.name".to_string(), "kv.value".to_string()]);
    assert_eq!(query_result.rows.len(), 2);

    let name_pos = query_result.columns.iter().position(|c| c == "u.name").unwrap();
    let names: Vec<String> = query_result
        .rows
        .iter()
        .filter_map(|row| {
            if let serde_json::Value::String(name) = &row[name_pos] {
                Some(name.clone())
            } else {
                None
            }
        })
        .collect();
    assert!(names.contains(&"Alice".to_string()));
    assert!(names.contains(&"Bob".to_string()));
}

#[tokio::test]
async fn test_kv_table_null_value_conversion() {
    let state = create_test_state().await;
    let kv_table = state.keyvalue_store.get_table("test_kv").unwrap();
    kv_table
        .set("null_key".to_string(), KeyValue::Null)
        .unwrap();

    let router = QueryRouter::new(state);
    let query = Query {
        query_type: QueryType::Relational,
        content: "SELECT key, value FROM KV_TABLE('test_kv') WHERE key = 'null_key'".to_string(),
    };

    let result = router.route(query).await;
    assert!(result.is_ok(), "KV_TABLE NULL query failed: {:?}", result.err());

    let query_result = result.unwrap();
    assert_eq!(query_result.rows.len(), 1);

    let value_pos = query_result
        .columns
        .iter()
        .position(|c| c == "value")
        .unwrap();
    assert!(
        query_result.rows[0][value_pos].is_null(),
        "expected JSON null for KeyValue::Null, got {:?}",
        query_result.rows[0][value_pos]
    );
}

#[tokio::test]
async fn test_subquery_from_join_kv_table() {
    let relational_db = Arc::new(Database::new("test".to_string()));
    relational_db
        .create_table(stalkdb_relational::TableSchema::new(
            "users".to_string(),
            vec![
                stalkdb_relational::Column::new("id".to_string(), stalkdb_relational::DataType::Int32),
                stalkdb_relational::Column::new(
                    "name".to_string(),
                    stalkdb_relational::DataType::String(None),
                ),
            ],
        ))
        .unwrap();
    let table = relational_db.get_table("users").unwrap();
    for (id, name) in [(1, "Alice"), (2, "Bob")] {
        table
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::String(name.to_string()),
            ])
            .unwrap();
    }

    let keyvalue_store = Arc::new(KeyValueStore::new("test".to_string()));
    keyvalue_store.create_table("user_prefs".to_string()).unwrap();
    let kv_table = keyvalue_store.get_table("user_prefs").unwrap();
    kv_table
        .set("1".to_string(), KeyValue::String("theme=dark".to_string()))
        .unwrap();
    kv_table
        .set("2".to_string(), KeyValue::String("theme=light".to_string()))
        .unwrap();

    let router = QueryRouter::new(RestApiState::with_stores(relational_db, keyvalue_store));
    let result = router
        .route(Query {
            query_type: QueryType::Relational,
            content: "SELECT sq.name, kv.value FROM (SELECT id, name FROM users) sq JOIN KV_TABLE('user_prefs') kv ON sq.id = kv.key"
                .to_string(),
        })
        .await
        .expect("subquery FROM JOIN KV_TABLE should execute");

    assert_eq!(result.rows.len(), 2);
    let names: Vec<String> = result
        .rows
        .iter()
        .filter_map(|r| r.first().and_then(|v| v.as_str().map(String::from)))
        .collect();
    assert!(names.contains(&"Alice".to_string()));
    assert!(names.contains(&"Bob".to_string()));
}

