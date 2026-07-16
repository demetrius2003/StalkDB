//! Integration тесты для кросс-модельных транзакций

use stalkdb_core::cross_model_transaction::{CrossModelTransactionManager, CrossModelOperation, DataModel};

/// Создать тестовый менеджер транзакций
fn create_test_manager() -> CrossModelTransactionManager {
    CrossModelTransactionManager::new()
}

#[tokio::test]
async fn test_cross_model_transaction_begin() {
    let manager = create_test_manager();
    
    // Начинаем транзакцию
    let tx_id = manager.begin().await.unwrap();
    
    // Проверяем, что транзакция создана
    assert!(tx_id != uuid::Uuid::nil());
}

#[tokio::test]
async fn test_cross_model_transaction_add_operations() {
    let manager = create_test_manager();
    
    // Начинаем транзакцию
    let tx_id = manager.begin().await.unwrap();
    
    // Добавляем реляционную операцию
    let relational_op = CrossModelOperation::Relational {
        model: DataModel::Relational,
        operation: "INSERT".to_string(),
        params: vec!["users".to_string(), "1".to_string(), "John".to_string()],
        old_value: None,
        result: None,
    };
    
    let result = manager.add_operation(tx_id, relational_op).await;
    assert!(result.is_ok());
    
    // Добавляем key-value операцию
    let kv_op = CrossModelOperation::KeyValue {
        model: DataModel::KeyValue,
        operation: "SET".to_string(),
        key: "user_1".to_string(),
        value: Some("John Doe".to_string()),
        old_value: None,
        result: None,
    };
    
    let result = manager.add_operation(tx_id, kv_op).await;
    assert!(result.is_ok());
    
    // Добавляем full-text операцию
    let ft_op = CrossModelOperation::FullText {
        model: DataModel::FullText,
        operation: "INDEX".to_string(),
        index_name: "users_index".to_string(),
        params: vec!["doc1".to_string(), "title=John".to_string()],
        old_value: None,
        result: None,
    };
    
    let result = manager.add_operation(tx_id, ft_op).await;
    assert!(result.is_ok());
}

#[tokio::test]
async fn test_cross_model_transaction_commit() {
    let manager = create_test_manager();
    
    // Начинаем транзакцию
    let tx_id = manager.begin().await.unwrap();
    
    // Добавляем операцию
    let op = CrossModelOperation::Relational {
        model: DataModel::Relational,
        operation: "INSERT".to_string(),
        params: vec!["test_table".to_string()],
        old_value: None,
        result: None,
    };
    
    manager.add_operation(tx_id, op).await.unwrap();
    
    // Коммитим транзакцию
    let result = manager.commit(tx_id).await;
    assert!(result.is_ok());
}

#[tokio::test]
async fn test_cross_model_transaction_rollback() {
    let manager = create_test_manager();
    
    // Начинаем транзакцию
    let tx_id = manager.begin().await.unwrap();
    
    // Добавляем операцию
    let op = CrossModelOperation::KeyValue {
        model: DataModel::KeyValue,
        operation: "SET".to_string(),
        key: "test_key".to_string(),
        value: Some("test_value".to_string()),
        old_value: None,
        result: None,
    };
    
    manager.add_operation(tx_id, op).await.unwrap();
    
    // Откатываем транзакцию
    let result = manager.rollback(tx_id).await;
    assert!(result.is_ok());
}

#[tokio::test]
async fn test_cross_model_transaction_not_found() {
    let manager = create_test_manager();
    
    // Пытаемся добавить операцию к несуществующей транзакции
    let fake_tx_id = uuid::Uuid::new_v4();
    let op = CrossModelOperation::Relational {
        model: DataModel::Relational,
        operation: "SELECT".to_string(),
        params: vec![],
        old_value: None,
        result: None,
    };
    
    let result = manager.add_operation(fake_tx_id, op).await;
    assert!(result.is_err());
}

#[tokio::test]
async fn test_cross_model_transaction_multiple_operations() {
    let manager = create_test_manager();
    
    // Начинаем транзакцию
    let tx_id = manager.begin().await.unwrap();
    
    // Добавляем несколько операций разных типов
    let ops = vec![
        CrossModelOperation::Relational {
            model: DataModel::Relational,
            operation: "CREATE TABLE".to_string(),
            params: vec!["products".to_string(), "id INT".to_string()],
            old_value: None,
            result: None,
        },
        CrossModelOperation::KeyValue {
            model: DataModel::KeyValue,
            operation: "SET".to_string(),
            key: "product_1".to_string(),
            value: Some("Product 1".to_string()),
            old_value: None,
            result: None,
        },
        CrossModelOperation::FullText {
            model: DataModel::FullText,
            operation: "INDEX".to_string(),
            index_name: "products_index".to_string(),
            params: vec!["doc1".to_string(), "name=Product 1".to_string()],
            old_value: None,
            result: None,
        },
    ];
    
    for op in ops {
        let result = manager.add_operation(tx_id, op).await;
        assert!(result.is_ok());
    }
    
    // Коммитим транзакцию
    let result = manager.commit(tx_id).await;
    assert!(result.is_ok());
}

#[tokio::test]
async fn test_cross_model_transaction_inactive_after_commit() {
    let manager = create_test_manager();
    
    // Начинаем транзакцию
    let tx_id = manager.begin().await.unwrap();
    
    // Коммитим транзакцию
    manager.commit(tx_id).await.unwrap();
    
    // Пытаемся добавить операцию к уже закоммиченной транзакции
    let op = CrossModelOperation::Relational {
        model: DataModel::Relational,
        operation: "INSERT".to_string(),
        params: vec![],
        old_value: None,
        result: None,
    };
    
    let result = manager.add_operation(tx_id, op).await;
    assert!(result.is_err());
}

#[tokio::test]
async fn test_cross_model_transaction_inactive_after_rollback() {
    let manager = create_test_manager();
    
    // Начинаем транзакцию
    let tx_id = manager.begin().await.unwrap();
    
    // Откатываем транзакцию
    manager.rollback(tx_id).await.unwrap();
    
    // Пытаемся добавить операцию к уже откатанной транзакции
    let op = CrossModelOperation::KeyValue {
        model: DataModel::KeyValue,
        operation: "SET".to_string(),
        key: "key".to_string(),
        value: Some("value".to_string()),
        old_value: None,
        result: None,
    };
    
    let result = manager.add_operation(tx_id, op).await;
    assert!(result.is_err());
}

#[tokio::test]
async fn test_cross_model_transaction_cleanup() {
    let manager = create_test_manager();
    
    // Создаём несколько транзакций
    let tx1 = manager.begin().await.unwrap();
    let tx2 = manager.begin().await.unwrap();
    let tx3 = manager.begin().await.unwrap();
    
    // Коммитим некоторые
    manager.commit(tx1).await.unwrap();
    manager.rollback(tx2).await.unwrap();
    // tx3 остаётся активной
    
    // Очищаем завершённые транзакции (cleanup с максимальным возрастом)
    manager.cleanup(3600).await.unwrap();
    
    // Проверяем, что активная транзакция всё ещё существует
    let op = CrossModelOperation::Relational {
        model: DataModel::Relational,
        operation: "SELECT".to_string(),
        params: vec![],
        old_value: None,
        result: None,
    };
    
    // tx3 должна быть активной
    let result = manager.add_operation(tx3, op).await;
    assert!(result.is_ok());
    
    // tx1 и tx2 должны быть удалены
    let op1 = CrossModelOperation::Relational {
        model: DataModel::Relational,
        operation: "SELECT".to_string(),
        params: vec![],
        old_value: None,
        result: None,
    };
    let result = manager.add_operation(tx1, op1).await;
    assert!(result.is_err());
    
    let op2 = CrossModelOperation::Relational {
        model: DataModel::Relational,
        operation: "SELECT".to_string(),
        params: vec![],
        old_value: None,
        result: None,
    };
    let result = manager.add_operation(tx2, op2).await;
    assert!(result.is_err());
}

mod engine_backends {
    use stalkdb_core::cross_model_transaction::{
        CrossModelFullTextBackend, CrossModelKeyValueBackend, CrossModelRelationalBackend,
    };
    use stalkdb_core::error::{Result, StalkDBError};
    use stalkdb_fulltext::document::Document;
    use stalkdb_fulltext::index::FullTextIndex;
    use stalkdb_keyvalue::store::KeyValueStore;
    use stalkdb_keyvalue::value::KeyValue;
    use stalkdb_relational::column::{Column, DataType};
    use stalkdb_relational::database::Database;
    use stalkdb_relational::row::Value;
    use stalkdb_relational::table::TableSchema;
    use std::sync::Arc;

    pub struct RelationalBackend {
        pub db: Arc<Database>,
    }

    impl CrossModelRelationalBackend for RelationalBackend {
        fn execute(&self, operation: &str, params: &[String]) -> Result<Option<String>> {
            match operation {
                "INSERT" => {
                    let table_name = params
                        .first()
                        .ok_or_else(|| StalkDBError::InvalidArgument("INSERT requires table".into()))?;
                    let table = self
                        .db
                        .get_table(table_name)
                        .map_err(|e| StalkDBError::ExecutionError(e.to_string()))?;
                    let values: Vec<Value> = table
                        .schema
                        .columns
                        .iter()
                        .zip(params.iter().skip(1))
                        .map(|(col, raw)| parse_relational_value(raw, &col.data_type))
                        .collect();
                    let row_id = table
                        .insert(values)
                        .map_err(|e| StalkDBError::ExecutionError(e.to_string()))?;
                    Ok(Some(row_id.to_string()))
                }
                _ => Ok(None),
            }
        }

        fn rollback(&self, operation: &str, params: &[String], undo_token: Option<&str>) -> Result<()> {
            if operation != "INSERT" {
                return Ok(());
            }
            let table_name = params
                .first()
                .ok_or_else(|| StalkDBError::InvalidArgument("INSERT requires table".into()))?;
            let row_id: u64 = undo_token
                .ok_or_else(|| StalkDBError::InvalidArgument("missing row id for rollback".into()))?
                .parse()
                .map_err(|_| StalkDBError::InvalidArgument("invalid row id".into()))?;
            let table = self
                .db
                .get_table(table_name)
                .map_err(|e| StalkDBError::ExecutionError(e.to_string()))?;
            table
                .delete(row_id)
                .map_err(|e| StalkDBError::ExecutionError(e.to_string()))?;
            Ok(())
        }
    }

    pub struct KeyValueBackend {
        pub store: Arc<KeyValueStore>,
        pub table_name: String,
    }

    impl CrossModelKeyValueBackend for KeyValueBackend {
        fn execute(&self, operation: &str, key: &str, value: Option<&str>) -> Result<Option<String>> {
            let table = self
                .store
                .get_table(&self.table_name)
                .map_err(|e| StalkDBError::ExecutionError(e.to_string()))?;
            match operation {
                "SET" => {
                    let previous = table
                        .get(key)
                        .map_err(|e| StalkDBError::ExecutionError(e.to_string()))?
                        .map(|v| serde_json::to_string(&v).unwrap_or_default());
                    let val = value.unwrap_or_default();
                    table
                        .set(key.to_string(), KeyValue::String(val.to_string()))
                        .map_err(|e| StalkDBError::ExecutionError(e.to_string()))?;
                    Ok(previous)
                }
                "DELETE" => {
                    let previous = table
                        .get(key)
                        .map_err(|e| StalkDBError::ExecutionError(e.to_string()))?
                        .map(|v| serde_json::to_string(&v).unwrap_or_default());
                    table
                        .delete(key)
                        .map_err(|e| StalkDBError::ExecutionError(e.to_string()))?;
                    Ok(previous)
                }
                _ => Ok(None),
            }
        }

        fn rollback(&self, operation: &str, key: &str, old_value: Option<&str>) -> Result<()> {
            let table = self
                .store
                .get_table(&self.table_name)
                .map_err(|e| StalkDBError::ExecutionError(e.to_string()))?;
            match operation {
                "SET" => {
                    if let Some(old) = old_value {
                        let kv: KeyValue = serde_json::from_str(old)
                            .map_err(|e| StalkDBError::Serialization(e.to_string()))?;
                        table
                            .set(key.to_string(), kv)
                            .map_err(|e| StalkDBError::ExecutionError(e.to_string()))?;
                    } else {
                        table
                            .delete(key)
                            .map_err(|e| StalkDBError::ExecutionError(e.to_string()))?;
                    }
                }
                "DELETE" => {
                    if let Some(old) = old_value {
                        let kv: KeyValue = serde_json::from_str(old)
                            .map_err(|e| StalkDBError::Serialization(e.to_string()))?;
                        table
                            .set(key.to_string(), kv)
                            .map_err(|e| StalkDBError::ExecutionError(e.to_string()))?;
                    }
                }
                _ => {}
            }
            Ok(())
        }
    }

    pub struct FullTextBackend {
        pub index: Arc<FullTextIndex>,
    }

    impl CrossModelFullTextBackend for FullTextBackend {
        fn execute(&self, operation: &str, _index_name: &str, params: &[String]) -> Result<Option<String>> {
            if operation != "INDEX" {
                return Ok(None);
            }
            let doc_id = params
                .first()
                .ok_or_else(|| StalkDBError::InvalidArgument("INDEX requires document id".into()))?;
            let previous = self
                .index
                .get_document(doc_id)
                .map_err(|e| StalkDBError::ExecutionError(e.to_string()))?
                .map(|doc| serde_json::to_string(&doc).unwrap_or_default());
            let mut doc = Document::new(doc_id.clone());
            for field in params.iter().skip(1) {
                if let Some((name, value)) = field.split_once('=') {
                    doc = doc.with_field(name.to_string(), value.to_string());
                }
            }
            self.index
                .index_document(doc)
                .map_err(|e| StalkDBError::ExecutionError(e.to_string()))?;
            Ok(previous)
        }

        fn rollback(
            &self,
            operation: &str,
            _index_name: &str,
            params: &[String],
            old_value: Option<&str>,
        ) -> Result<()> {
            if operation != "INDEX" {
                return Ok(());
            }
            let doc_id = params
                .first()
                .ok_or_else(|| StalkDBError::InvalidArgument("INDEX requires document id".into()))?;
            if let Some(old) = old_value {
                let doc: Document = serde_json::from_str(old)
                    .map_err(|e| StalkDBError::Serialization(e.to_string()))?;
                self.index
                    .index_document(doc)
                    .map_err(|e| StalkDBError::ExecutionError(e.to_string()))?;
            } else {
                self.index
                    .remove_document(doc_id)
                    .map_err(|e| StalkDBError::ExecutionError(e.to_string()))?;
            }
            Ok(())
        }
    }

    fn parse_relational_value(raw: &str, data_type: &DataType) -> Value {
        match data_type {
            DataType::Int32 => Value::Int32(raw.parse().unwrap_or(0)),
            DataType::Int64 => Value::Int64(raw.parse().unwrap_or(0)),
            DataType::Boolean => Value::Boolean(raw == "true" || raw == "1"),
            _ => Value::String(raw.to_string()),
        }
    }

    pub fn setup_relational_db() -> Arc<Database> {
        let db = Arc::new(Database::new("cross_model_test".to_string()));
        let schema = TableSchema::new(
            "users".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("name".to_string(), DataType::String(None)),
            ],
        );
        db.create_table(schema).unwrap();
        db
    }

    pub fn setup_kv_store() -> Arc<KeyValueStore> {
        let store = Arc::new(KeyValueStore::new("cross_model_kv".to_string()));
        store.create_table("default".to_string()).unwrap();
        store
    }

    pub fn setup_fulltext_index() -> Arc<FullTextIndex> {
        Arc::new(FullTextIndex::new("users_index".to_string()))
    }
}

#[tokio::test]
async fn test_cross_model_commit_with_real_engines() {
    use engine_backends::{
        setup_fulltext_index, setup_kv_store, setup_relational_db, FullTextBackend, KeyValueBackend,
        RelationalBackend,
    };
    use stalkdb_core::cross_model_transaction::{
        CrossModelEngines, CrossModelOperation, CrossModelTransactionManager, DataModel,
    };
    use stalkdb_core::transaction::TransactionManager;
    use std::sync::Arc;

    let db = setup_relational_db();
    let kv = setup_kv_store();
    let ft = setup_fulltext_index();

    let manager = CrossModelTransactionManager::with_engines(CrossModelEngines {
        relational_backend: Some(Arc::new(RelationalBackend { db: db.clone() })),
        keyvalue_backend: Some(Arc::new(KeyValueBackend {
            store: kv.clone(),
            table_name: "default".to_string(),
        })),
        fulltext_backend: Some(Arc::new(FullTextBackend { index: ft.clone() })),
        relational_tm: Some(Arc::new(TransactionManager::new())),
        keyvalue_tm: Some(Arc::new(TransactionManager::new())),
        fulltext_tm: Some(Arc::new(TransactionManager::new())),
        ..CrossModelEngines::default()
    });

    let tx_id = manager.begin().await.unwrap();

    manager
        .add_operation(
            tx_id,
            CrossModelOperation::Relational {
                model: DataModel::Relational,
                operation: "INSERT".to_string(),
                params: vec![
                    "users".to_string(),
                    "1".to_string(),
                    "Alice".to_string(),
                ],
                old_value: None,
                result: None,
            },
        )
        .await
        .unwrap();

    manager
        .add_operation(
            tx_id,
            CrossModelOperation::KeyValue {
                model: DataModel::KeyValue,
                operation: "SET".to_string(),
                key: "user_1".to_string(),
                value: Some("Alice".to_string()),
                old_value: None,
                result: None,
            },
        )
        .await
        .unwrap();

    manager
        .add_operation(
            tx_id,
            CrossModelOperation::FullText {
                model: DataModel::FullText,
                operation: "INDEX".to_string(),
                index_name: "users_index".to_string(),
                params: vec!["doc1".to_string(), "title=Alice".to_string()],
                old_value: None,
                result: None,
            },
        )
        .await
        .unwrap();

    manager.commit(tx_id).await.unwrap();

    let table = db.get_table("users").unwrap();
    assert_eq!(table.select(None).unwrap().len(), 1);

    let kv_table = kv.get_table("default").unwrap();
    assert_eq!(
        kv_table.get("user_1").unwrap().and_then(|v| match v {
            stalkdb_keyvalue::value::KeyValue::String(s) => Some(s),
            _ => None,
        }),
        Some("Alice".to_string())
    );

    assert!(ft.get_document("doc1").unwrap().is_some());
}

#[tokio::test]
async fn test_cross_model_commit_failure_rolls_back() {
    use engine_backends::{setup_kv_store, setup_relational_db, KeyValueBackend, RelationalBackend};
    use stalkdb_core::cross_model_transaction::{
        CrossModelEngines, CrossModelOperation, CrossModelTransactionManager, DataModel,
    };
    use std::sync::Arc;

    let db = setup_relational_db();
    let kv = setup_kv_store();

    let manager = CrossModelTransactionManager::with_engines(CrossModelEngines {
        relational_backend: Some(Arc::new(RelationalBackend { db: db.clone() })),
        keyvalue_backend: Some(Arc::new(KeyValueBackend {
            store: kv.clone(),
            table_name: "default".to_string(),
        })),
        ..CrossModelEngines::default()
    });

    let tx_id = manager.begin().await.unwrap();

    manager
        .add_operation(
            tx_id,
            CrossModelOperation::Relational {
                model: DataModel::Relational,
                operation: "INSERT".to_string(),
                params: vec!["users".to_string(), "1".to_string(), "Bob".to_string()],
                old_value: None,
                result: None,
            },
        )
        .await
        .unwrap();

    manager
        .add_operation(
            tx_id,
            CrossModelOperation::KeyValue {
                model: DataModel::KeyValue,
                operation: "SET".to_string(),
                key: "user_1".to_string(),
                value: Some("Bob".to_string()),
                old_value: None,
                result: None,
            },
        )
        .await
        .unwrap();

    // Намеренно невалидный INSERT — недостаточно значений
    manager
        .add_operation(
            tx_id,
            CrossModelOperation::Relational {
                model: DataModel::Relational,
                operation: "INSERT".to_string(),
                params: vec!["users".to_string(), "2".to_string()],
                old_value: None,
                result: None,
            },
        )
        .await
        .unwrap();

    assert!(manager.commit(tx_id).await.is_err());

    let table = db.get_table("users").unwrap();
    assert_eq!(table.select(None).unwrap().len(), 0);

    let kv_table = kv.get_table("default").unwrap();
    assert!(kv_table.get("user_1").unwrap().is_none());
}

