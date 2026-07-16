//! Integration тесты для SQL с полнотекстовым поиском

use stalkdb_api::rest::RestApiState;
use stalkdb_api::router::QueryRouter;
use stalkdb_api::router::Query;
use stalkdb_api::router::QueryType;
use stalkdb_relational::Database;
use stalkdb_keyvalue::KeyValueStore;
use stalkdb_fulltext::{FullTextIndex, Document, SearchQuery};
use stalkdb_fulltext::search::search;
use std::sync::Arc;
use tokio::sync::RwLock;
use std::collections::HashMap;

/// Создать тестовое состояние с полнотекстовым индексом
async fn create_test_state() -> RestApiState {
    let relational_db = Arc::new(Database::new("test".to_string()));
    let keyvalue_store = Arc::new(KeyValueStore::new("test".to_string()));
    let fulltext_indexes = Arc::new(RwLock::new(HashMap::new()));
    
    // Создаём таблицу для тестов
    let schema = stalkdb_relational::TableSchema {
        name: "articles".to_string(),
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
                name: "title".to_string(),
                data_type: stalkdb_relational::DataType::String(None),
                nullable: true,
                default: None,
                primary_key: false,
                unique: false,
            },
            stalkdb_relational::Column {
                name: "content".to_string(),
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
    
    // Создаём полнотекстовый индекс
    let index = Arc::new(FullTextIndex::new("articles_content".to_string()));
    
    // Индексируем несколько документов
    let mut doc1 = Document::new("1".to_string());
    doc1.fields.insert("content".to_string(), "Rust programming language is fast and safe".to_string());
    index.index_document(doc1).unwrap();
    
    let mut doc2 = Document::new("2".to_string());
    doc2.fields.insert("content".to_string(), "Python is easy to learn".to_string());
    index.index_document(doc2).unwrap();
    
    let mut doc3 = Document::new("3".to_string());
    doc3.fields.insert("content".to_string(), "Rust and Python are both popular languages".to_string());
    index.index_document(doc3).unwrap();
    
    {
        let mut indexes = fulltext_indexes.write().await;
        indexes.insert("articles_content".to_string(), index.clone());
    }

    let rust_hits = search(index.as_ref(), &SearchQuery::new("Rust".to_string())).expect("search");
    assert!(
        !rust_hits.is_empty(),
        "full-text index should match 'Rust', got {rust_hits:?}"
    );
    
    // Добавляем строки в таблицу
    let table = relational_db.get_table("articles").unwrap();
    table.insert(vec![
        stalkdb_relational::Value::Int32(1),
        stalkdb_relational::Value::String("Article 1".to_string()),
        stalkdb_relational::Value::String("Rust programming language is fast and safe".to_string()),
    ]).unwrap();
    
    table.insert(vec![
        stalkdb_relational::Value::Int32(2),
        stalkdb_relational::Value::String("Article 2".to_string()),
        stalkdb_relational::Value::String("Python is easy to learn".to_string()),
    ]).unwrap();
    
    table.insert(vec![
        stalkdb_relational::Value::Int32(3),
        stalkdb_relational::Value::String("Article 3".to_string()),
        stalkdb_relational::Value::String("Rust and Python are both popular languages".to_string()),
    ]).unwrap();
    
    RestApiState::with_all_stores(relational_db, keyvalue_store, fulltext_indexes)
}

#[tokio::test]
async fn test_sql_match_in_select() {
    let state = create_test_state().await;
    let router = QueryRouter::new(state);
    
    // Тест SELECT с MATCH функцией
    let query = Query {
        query_type: QueryType::Relational,
        content: "SELECT id, title, MATCH(content, 'Rust') AS relevance FROM articles".to_string(),
    };
    
    let result = router.route(query).await;
    assert!(result.is_ok());
    
    let query_result = result.unwrap();
    assert!(!query_result.rows.is_empty());
    assert!(query_result.columns.contains(&"relevance".to_string()));
    
    // Проверяем, что релевантность присутствует
    for row in &query_result.rows {
        // Должно быть минимум 3 колонки (id, title, relevance), но может быть больше если SELECT * или другие колонки
        assert!(row.len() >= 3, "Expected at least 3 columns, got {}", row.len());
        // Релевантность должна быть числом (последняя колонка или по индексу)
        if let Some(relevance_col) = query_result.columns.iter().position(|c| c == "relevance") {
            assert!(matches!(row[relevance_col], serde_json::Value::Number(_)));
        }
    }
}

#[tokio::test]
async fn test_sql_match_with_order_by() {
    let state = create_test_state().await;
    let router = QueryRouter::new(state);
    
    // Тест SELECT с MATCH и ORDER BY по релевантности
    let query = Query {
        query_type: QueryType::Relational,
        content: "SELECT id, title, MATCH(content, 'Rust') AS relevance FROM articles ORDER BY relevance DESC".to_string(),
    };
    
    let result = router.route(query).await;
    assert!(result.is_ok());
    
    let query_result = result.unwrap();
    assert!(!query_result.rows.is_empty());
    
    // Проверяем, что результаты отсортированы по убыванию релевантности
    let mut prev_score = f64::MAX;
    for row in &query_result.rows {
        if let serde_json::Value::Number(n) = &row[2] {
            let score = n.as_f64().unwrap_or(0.0);
            assert!(score <= prev_score, "Results should be sorted by relevance DESC");
            prev_score = score;
        }
    }
}

#[tokio::test]
async fn test_sql_match_in_where() {
    let state = create_test_state().await;
    let router = QueryRouter::new(state);
    
    // Тест SELECT с MATCH в WHERE
    let query = Query {
        query_type: QueryType::Relational,
        content: "SELECT id, title FROM articles WHERE MATCH(content, 'Rust') > 0".to_string(),
    };
    
    let result = router.route(query).await;
    assert!(result.is_ok(), "WHERE MATCH > 0 should execute: {:?}", result.err());
    let query_result = result.unwrap();
    assert_eq!(query_result.rows.len(), 2, "Rust appears in articles 1 and 3");
    for row in &query_result.rows {
        let id = row[0].as_i64().unwrap();
        assert!(id == 1 || id == 3, "unexpected article id {id}");
    }
}

#[tokio::test]
async fn test_sql_match_multiple_columns() {
    let state = create_test_state().await;
    let router = QueryRouter::new(state);
    
    // Тест SELECT с несколькими MATCH функциями
    let query = Query {
        query_type: QueryType::Relational,
        content: "SELECT id, MATCH(content, 'Rust') AS rust_relevance, MATCH(content, 'Python') AS python_relevance FROM articles".to_string(),
    };
    
    let result = router.route(query).await;
    assert!(result.is_ok());
    
    let query_result = result.unwrap();
    assert!(!query_result.rows.is_empty());
    assert!(query_result.columns.contains(&"rust_relevance".to_string()));
    assert!(query_result.columns.contains(&"python_relevance".to_string()));

    let rust_col = query_result.columns.iter().position(|c| c == "rust_relevance").unwrap();
    let python_col = query_result.columns.iter().position(|c| c == "python_relevance").unwrap();
    for row in &query_result.rows {
        let id = row[0].as_i64().unwrap();
        let rust_score = row[rust_col].as_f64().unwrap_or(0.0);
        let python_score = row[python_col].as_f64().unwrap_or(0.0);
        if id == 2 {
            assert_eq!(rust_score, 0.0, "article 2 has no Rust");
            assert!(python_score > 0.0, "article 2 mentions Python");
        }
        if id == 1 || id == 3 {
            assert!(rust_score > 0.0, "article {id} should match Rust");
        }
    }
}

#[tokio::test]
async fn test_sql_match_with_alias() {
    let state = create_test_state().await;
    let router = QueryRouter::new(state);
    
    // Тест SELECT с MATCH и алиасом
    let query = Query {
        query_type: QueryType::Relational,
        content: "SELECT id, MATCH(content, 'programming') AS score FROM articles ORDER BY score DESC".to_string(),
    };
    
    let result = router.route(query).await;
    assert!(result.is_ok());
    
    let query_result = result.unwrap();
    assert!(!query_result.rows.is_empty());
    assert!(query_result.columns.contains(&"score".to_string()));
}

#[tokio::test]
async fn test_sql_match_no_results() {
    let state = create_test_state().await;
    let router = QueryRouter::new(state);
    
    // Тест SELECT с MATCH для запроса, который не найдёт результатов
    let query = Query {
        query_type: QueryType::Relational,
        content: "SELECT id, MATCH(content, 'nonexistent') AS relevance FROM articles".to_string(),
    };
    
    let result = router.route(query).await;
    assert!(result.is_ok());
    
    let query_result = result.unwrap();
    // Должны быть строки, но с нулевой релевантностью
    assert!(!query_result.rows.is_empty());
    
    for row in &query_result.rows {
        if let serde_json::Value::Number(n) = &row[1] {
            let score = n.as_f64().unwrap_or(0.0);
            assert_eq!(score, 0.0, "Relevance should be 0 for non-matching documents");
        }
    }
}

