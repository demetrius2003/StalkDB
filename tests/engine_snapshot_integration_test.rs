//! Integration: snapshot движков (relational + KV + fulltext) через EngineSnapshotBackend

use stalkdb_api::EngineSnapshotBackend;
use stalkdb_core::snapshot::{SnapshotConfig, SnapshotManager};
use stalkdb_core::storage::{MemoryStorage, Storage};
use stalkdb_fulltext::{Document, FullTextIndex};
use stalkdb_keyvalue::{KeyValue, KeyValueStore};
use stalkdb_relational::{Column, DataType, Database, TableSchema, Value};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

#[test]
fn test_engine_snapshot_restore_after_mutation() {
    let temp = std::env::temp_dir().join("stalkdb_engine_snapshot_integration");
    let _ = std::fs::remove_dir_all(&temp);

    let relational_db = Arc::new(Database::new("integration".to_string()));
    let keyvalue_store = Arc::new(KeyValueStore::new("integration".to_string()));
    let fulltext_indexes = Arc::new(RwLock::new(HashMap::new()));

    let schema = TableSchema::new(
        "users".to_string(),
        vec![
            Column::new("id".to_string(), DataType::Int32),
            Column::new("name".to_string(), DataType::String(None)),
        ],
    );
    relational_db.create_table(schema).unwrap();
    relational_db
        .get_table("users")
        .unwrap()
        .insert(vec![
            Value::Int32(1),
            Value::String("alice".to_string()),
        ])
        .unwrap();

    keyvalue_store.create_table("sessions".to_string()).unwrap();
    keyvalue_store
        .get_table("sessions")
        .unwrap()
        .set("1".to_string(), KeyValue::String("token-a".to_string()))
        .unwrap();

    let index = Arc::new(FullTextIndex::new("posts".to_string()));
    index
        .index_document(
            Document::new("p1".to_string()).with_field("body".to_string(), "database".to_string()),
        )
        .unwrap();
    fulltext_indexes
        .write()
        .unwrap()
        .insert("posts".to_string(), index);

    let backend = EngineSnapshotBackend::new(
        Arc::clone(&relational_db),
        Arc::clone(&keyvalue_store),
        Arc::clone(&fulltext_indexes),
    );

    let mut storage = MemoryStorage::new();
    storage.write(b"meta", b"baseline").unwrap();

    let mut snap_mgr = SnapshotManager::new(&temp, SnapshotConfig::default()).unwrap();
    let snapshot = backend
        .create_snapshot(&mut snap_mgr, &storage, 1)
        .expect("create snapshot");

    let tables = &snapshot.metadata.tables;
    assert!(tables.contains(&"users".to_string()));
    assert!(tables.contains(&"kv:sessions".to_string()));
    assert!(tables.contains(&"fulltext:posts".to_string()));

    relational_db.drop_table("users").unwrap();
    keyvalue_store.drop_table("sessions").unwrap();
    fulltext_indexes.write().unwrap().clear();
    storage.clear_all().unwrap();

    backend
        .restore_snapshot(&snap_mgr, snapshot.id, &mut storage)
        .expect("restore snapshot");

    assert_eq!(relational_db.get_table("users").unwrap().get_all().unwrap().len(), 1);
    assert_eq!(
        keyvalue_store
            .get_table("sessions")
            .unwrap()
            .get("1")
            .unwrap()
            .unwrap(),
        KeyValue::String("token-a".to_string())
    );
    assert_eq!(
        fulltext_indexes
            .read()
            .unwrap()
            .get("posts")
            .unwrap()
            .document_count(),
        1
    );
    assert_eq!(
        storage.read(b"meta").unwrap(),
        Some(b"baseline".to_vec())
    );

    let _ = std::fs::remove_dir_all(&temp);
}
