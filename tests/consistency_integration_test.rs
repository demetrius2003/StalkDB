//! Integration-тесты ConsistencyManager с реальными движками (EngineConsistencyBackend).

use stalkdb_api::EngineConsistencyBackend;
use stalkdb_core::consistency::{
    ConsistencyCheckResult, ConsistencyCheckType, ConsistencyLevel, ConsistencyManager,
    ViolationType,
};
use stalkdb_fulltext::{Document, FullTextIndex};
use stalkdb_keyvalue::{KeyValue, KeyValueStore};
use stalkdb_relational::{Column, DataType, Database, TableSchema, Value};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

struct TestEngines {
    relational_db: Arc<Database>,
    keyvalue_store: Arc<KeyValueStore>,
    fulltext_indexes: Arc<RwLock<HashMap<String, Arc<FullTextIndex>>>>,
}

impl TestEngines {
    fn new() -> Self {
        Self {
            relational_db: Arc::new(Database::new("consistency_integration".to_string())),
            keyvalue_store: Arc::new(KeyValueStore::new("consistency_integration".to_string())),
            fulltext_indexes: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    fn backend(&self) -> Arc<EngineConsistencyBackend> {
        Arc::new(EngineConsistencyBackend::new(
            Arc::clone(&self.relational_db),
            Arc::clone(&self.keyvalue_store),
            Arc::clone(&self.fulltext_indexes),
        ))
    }
}

fn create_users_table(db: &Database) {
    let schema = TableSchema::new(
        "users".to_string(),
        vec![
            Column::new("id".to_string(), DataType::Int32),
            Column::new("email".to_string(), DataType::String(None)),
        ],
    )
    .with_primary_key(vec!["id".to_string()]);
    db.create_table(schema).unwrap();
}

#[tokio::test]
async fn test_engine_backend_uniqueness_via_manager() {
    let engines = TestEngines::new();
    create_users_table(&engines.relational_db);
    let users = engines.relational_db.get_table("users").unwrap();
    users
        .insert(vec![
            Value::Int32(1),
            Value::String("dup@example.com".to_string()),
        ])
        .unwrap();
    users
        .insert(vec![
            Value::Int32(2),
            Value::String("dup@example.com".to_string()),
        ])
        .unwrap();

    let manager = ConsistencyManager::with_backend(ConsistencyLevel::Strong, engines.backend());
    let result = manager
        .check_consistency(ConsistencyCheckType::Uniqueness {
            table: "users".to_string(),
            column: "email".to_string(),
        })
        .await
        .unwrap();

    match result {
        ConsistencyCheckResult::Inconsistent { violations } => {
            assert_eq!(violations.len(), 1);
            assert_eq!(violations[0].violation_type, ViolationType::DuplicateKey);
        }
        other => panic!("expected inconsistent result, got {:?}", other),
    }
}

#[tokio::test]
async fn test_engine_backend_referential_integrity_via_manager() {
    let engines = TestEngines::new();

    let dept_schema = TableSchema::new(
        "departments".to_string(),
        vec![Column::new("id".to_string(), DataType::Int32)],
    )
    .with_primary_key(vec!["id".to_string()]);
    engines.relational_db.create_table(dept_schema).unwrap();

    let emp_schema = TableSchema::new(
        "employees".to_string(),
        vec![
            Column::new("id".to_string(), DataType::Int32),
            Column::new("dept_id".to_string(), DataType::Int32),
        ],
    );
    engines.relational_db.create_table(emp_schema).unwrap();

    engines
        .relational_db
        .get_table("departments")
        .unwrap()
        .insert(vec![Value::Int32(10)])
        .unwrap();
    let employees = engines.relational_db.get_table("employees").unwrap();
    employees
        .insert(vec![Value::Int32(1), Value::Int32(99)])
        .unwrap();

    let manager = ConsistencyManager::with_backend(ConsistencyLevel::Strong, engines.backend());
    let result = manager
        .check_consistency(ConsistencyCheckType::ReferentialIntegrity {
            source_table: "employees".to_string(),
            target_table: "departments".to_string(),
            foreign_key: "dept_id".to_string(),
        })
        .await
        .unwrap();

    match result {
        ConsistencyCheckResult::Inconsistent { violations } => {
            assert_eq!(violations.len(), 1);
            assert_eq!(
                violations[0].violation_type,
                ViolationType::ReferentialIntegrity
            );
        }
        other => panic!("expected inconsistent result, got {:?}", other),
    }
}

#[tokio::test]
async fn test_engine_backend_cross_model_via_manager() {
    let engines = TestEngines::new();
    create_users_table(&engines.relational_db);
    engines
        .relational_db
        .get_table("users")
        .unwrap()
        .insert(vec![
            Value::Int32(42),
            Value::String("user@example.com".to_string()),
        ])
        .unwrap();

    engines
        .keyvalue_store
        .create_table("user_sessions".to_string())
        .unwrap();

    let manager = ConsistencyManager::with_backend(ConsistencyLevel::Strong, engines.backend());
    let result = manager
        .check_consistency(ConsistencyCheckType::CrossModel {
            relational_table: "users".to_string(),
            keyvalue_table: "user_sessions".to_string(),
            relation: "id_to_key".to_string(),
        })
        .await
        .unwrap();

    match result {
        ConsistencyCheckResult::Inconsistent { violations } => {
            assert_eq!(violations.len(), 1);
            assert_eq!(
                violations[0].violation_type,
                ViolationType::CrossModelMismatch
            );
        }
        other => panic!("expected inconsistent result, got {:?}", other),
    }
}

#[tokio::test]
async fn test_engine_backend_cross_model_consistent_when_kv_key_exists() {
    let engines = TestEngines::new();
    create_users_table(&engines.relational_db);
    engines
        .relational_db
        .get_table("users")
        .unwrap()
        .insert(vec![
            Value::Int32(7),
            Value::String("ok@example.com".to_string()),
        ])
        .unwrap();

    engines
        .keyvalue_store
        .create_table("user_sessions".to_string())
        .unwrap();
    engines
        .keyvalue_store
        .get_table("user_sessions")
        .unwrap()
        .set("7".to_string(), KeyValue::String("session-data".to_string()))
        .unwrap();

    let manager = ConsistencyManager::with_backend(ConsistencyLevel::Strong, engines.backend());
    let result = manager
        .check_consistency(ConsistencyCheckType::CrossModel {
            relational_table: "users".to_string(),
            keyvalue_table: "user_sessions".to_string(),
            relation: "id_to_key".to_string(),
        })
        .await
        .unwrap();

    assert!(matches!(result, ConsistencyCheckResult::Consistent));
}

#[tokio::test]
async fn test_engine_backend_fulltext_via_manager() {
    let engines = TestEngines::new();
    let index = Arc::new(FullTextIndex::new("articles".to_string()));
    index
        .index_document(
            Document::new("a1".to_string()).with_field("body".to_string(), "rust database".to_string()),
        )
        .unwrap();
    index
        .index_document(
            Document::new("a2".to_string()).with_field("body".to_string(), "consistency check".to_string()),
        )
        .unwrap();
    engines
        .fulltext_indexes
        .write()
        .unwrap()
        .insert("articles".to_string(), index);

    let manager = ConsistencyManager::with_backend(ConsistencyLevel::Strong, engines.backend());
    let result = manager
        .check_consistency(ConsistencyCheckType::FullTextIndex {
            index_name: "articles".to_string(),
            document_count: 5,
        })
        .await
        .unwrap();

    match result {
        ConsistencyCheckResult::Inconsistent { violations } => {
            assert_eq!(violations.len(), 1);
            assert_eq!(violations[0].violation_type, ViolationType::MissingIndex);
        }
        other => panic!("expected inconsistent result, got {:?}", other),
    }
}

#[tokio::test]
async fn test_engine_backend_fulltext_repair_trim() {
    let engines = TestEngines::new();
    let index = Arc::new(FullTextIndex::new("articles".to_string()));
    for id in ["doc1", "doc2", "doc3"] {
        index
            .index_document(
                Document::new(id.to_string()).with_field("body".to_string(), "search text".to_string()),
            )
            .unwrap();
    }
    engines
        .fulltext_indexes
        .write()
        .unwrap()
        .insert("articles".to_string(), index);

    let manager = ConsistencyManager::with_backend(ConsistencyLevel::Strong, engines.backend());
    let check = manager
        .check_consistency(ConsistencyCheckType::FullTextIndex {
            index_name: "articles".to_string(),
            document_count: 1,
        })
        .await
        .unwrap();
    let violations = match check {
        ConsistencyCheckResult::Inconsistent { violations } => violations,
        other => panic!("expected inconsistent, got {:?}", other),
    };

    let repair = manager.repair_consistency(&violations).await.unwrap();
    assert_eq!(repair.repaired, 1);

    let recheck = manager
        .check_consistency(ConsistencyCheckType::FullTextIndex {
            index_name: "articles".to_string(),
            document_count: 1,
        })
        .await
        .unwrap();
    assert!(matches!(recheck, ConsistencyCheckResult::Consistent));
}
