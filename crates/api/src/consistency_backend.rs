//! Адаптер `ConsistencyBackend` поверх реальных движков StalkDB.

use stalkdb_core::consistency::{ConsistencyBackend, ConsistencyViolation, ViolationType};
use stalkdb_core::error::{Result, StalkDBError};
use stalkdb_fulltext::FullTextIndex;
use stalkdb_keyvalue::KeyValueStore;
use stalkdb_relational::{Database, TableSchema, Value};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};

/// Backend консистентности, читающий данные из relational / keyvalue / fulltext движков.
pub struct EngineConsistencyBackend {
    relational_db: Arc<Database>,
    keyvalue_store: Arc<KeyValueStore>,
    fulltext_indexes: Arc<RwLock<HashMap<String, Arc<FullTextIndex>>>>,
}

impl EngineConsistencyBackend {
    pub fn new(
        relational_db: Arc<Database>,
        keyvalue_store: Arc<KeyValueStore>,
        fulltext_indexes: Arc<RwLock<HashMap<String, Arc<FullTextIndex>>>>,
    ) -> Self {
        Self {
            relational_db,
            keyvalue_store,
            fulltext_indexes,
        }
    }
}

fn relational_err(e: stalkdb_relational::RelationalError) -> StalkDBError {
    StalkDBError::ExecutionError(e.to_string())
}

fn keyvalue_err(e: stalkdb_keyvalue::KeyValueError) -> StalkDBError {
    StalkDBError::ExecutionError(e.to_string())
}

fn value_to_compare_string(value: &Value) -> Option<String> {
    match value {
        Value::Null => None,
        Value::Int32(v) => Some(v.to_string()),
        Value::Int64(v) => Some(v.to_string()),
        Value::Float32(v) => Some(v.to_string()),
        Value::Float64(v) => Some(v.to_string()),
        Value::String(s) => Some(s.clone()),
        Value::Boolean(v) => Some(v.to_string()),
        Value::Blob(_) | Value::DateTime(_) | Value::Date(_) | Value::Time(_) | Value::Json(_) | Value::Array(_) => {
            Some(format!("{value:?}"))
        }
    }
}

fn primary_key_column(schema: &TableSchema) -> &str {
    if let Some(pk_cols) = &schema.primary_key {
        if let Some(first) = pk_cols.first() {
            return first.as_str();
        }
    }
    for col in &schema.columns {
        if col.primary_key {
            return &col.name;
        }
    }
    "id"
}

fn relational_link_column(relation: &str) -> &str {
    match relation {
        "id_to_key" => "id",
        other => other,
    }
}

impl ConsistencyBackend for EngineConsistencyBackend {
    fn check_uniqueness(&self, table: &str, column: &str) -> Result<Vec<ConsistencyViolation>> {
        let table_ref = self.relational_db.get_table(table).map_err(relational_err)?;
        let column_index = table_ref
            .schema
            .find_column_index(column)
            .ok_or_else(|| StalkDBError::InvalidArgument(format!("Column '{column}' not found in '{table}'")))?;

        let mut counts: HashMap<String, usize> = HashMap::new();
        for row in table_ref.get_all().map_err(relational_err)? {
            if let Some(value) = row.values.get(column_index) {
                if let Some(key) = value_to_compare_string(value) {
                    *counts.entry(key).or_default() += 1;
                }
            }
        }

        let mut violations = Vec::new();
        for (value, count) in counts {
            if count > 1 {
                let mut affected = HashMap::new();
                affected.insert("table".to_string(), table.to_string());
                affected.insert("column".to_string(), column.to_string());
                affected.insert("value".to_string(), value.clone());
                affected.insert("count".to_string(), count.to_string());
                violations.push(ConsistencyViolation {
                    violation_type: ViolationType::DuplicateKey,
                    description: format!(
                        "Duplicate value '{value}' in {table}.{column} ({count} occurrences)"
                    ),
                    affected_data: affected,
                });
            }
        }

        Ok(violations)
    }

    fn check_referential_integrity(
        &self,
        source_table: &str,
        target_table: &str,
        foreign_key: &str,
    ) -> Result<Vec<ConsistencyViolation>> {
        let source = self
            .relational_db
            .get_table(source_table)
            .map_err(relational_err)?;
        let target = self
            .relational_db
            .get_table(target_table)
            .map_err(relational_err)?;

        let fk_index = source
            .schema
            .find_column_index(foreign_key)
            .ok_or_else(|| {
                StalkDBError::InvalidArgument(format!(
                    "Column '{foreign_key}' not found in '{source_table}'"
                ))
            })?;

        let pk_column = primary_key_column(&target.schema);
        let pk_index = target
            .schema
            .find_column_index(pk_column)
            .ok_or_else(|| {
                StalkDBError::InvalidArgument(format!(
                    "Primary key column '{pk_column}' not found in '{target_table}'"
                ))
            })?;

        let mut valid_targets = HashSet::new();
        for row in target.get_all().map_err(relational_err)? {
            if let Some(value) = row.values.get(pk_index) {
                if let Some(key) = value_to_compare_string(value) {
                    valid_targets.insert(key);
                }
            }
        }

        let mut violations = Vec::new();
        for row in source.get_all().map_err(relational_err)? {
            if let Some(value) = row.values.get(fk_index) {
                if let Some(fk_value) = value_to_compare_string(value) {
                    if !valid_targets.contains(&fk_value) {
                        let mut affected = HashMap::new();
                        affected.insert("source_table".to_string(), source_table.to_string());
                        affected.insert("target_table".to_string(), target_table.to_string());
                        affected.insert("foreign_key".to_string(), foreign_key.to_string());
                        affected.insert("orphan_value".to_string(), fk_value.clone());
                        violations.push(ConsistencyViolation {
                            violation_type: ViolationType::ReferentialIntegrity,
                            description: format!(
                                "Orphan FK value '{fk_value}' in {source_table}.{foreign_key} (no match in {target_table})"
                            ),
                            affected_data: affected,
                        });
                    }
                }
            }
        }

        Ok(violations)
    }

    fn check_cross_model(
        &self,
        relational_table: &str,
        keyvalue_table: &str,
        relation: &str,
    ) -> Result<Vec<ConsistencyViolation>> {
        let rel_table = self
            .relational_db
            .get_table(relational_table)
            .map_err(relational_err)?;
        let kv_table = self
            .keyvalue_store
            .get_table(keyvalue_table)
            .map_err(keyvalue_err)?;

        let link_column = relational_link_column(relation);
        let link_index = rel_table
            .schema
            .find_column_index(link_column)
            .ok_or_else(|| {
                StalkDBError::InvalidArgument(format!(
                    "Column '{link_column}' not found in '{relational_table}'"
                ))
            })?;

        let kv_keys: HashSet<String> = kv_table
            .get_all()
            .map_err(keyvalue_err)?
            .into_iter()
            .map(|(key, _)| key)
            .collect();

        let mut violations = Vec::new();
        for row in rel_table.get_all().map_err(relational_err)? {
            if let Some(value) = row.values.get(link_index) {
                if let Some(rel_id) = value_to_compare_string(value) {
                    if !kv_keys.contains(&rel_id) {
                        let mut affected = HashMap::new();
                        affected.insert("relational_table".to_string(), relational_table.to_string());
                        affected.insert("keyvalue_table".to_string(), keyvalue_table.to_string());
                        affected.insert("relation".to_string(), relation.to_string());
                        affected.insert("relational_id".to_string(), rel_id.clone());
                        affected.insert("kv_key".to_string(), String::new());
                        violations.push(ConsistencyViolation {
                            violation_type: ViolationType::CrossModelMismatch,
                            description: format!(
                                "Cross-model mismatch: relational id '{rel_id}' missing in KV table '{keyvalue_table}' (relation {relation})"
                            ),
                            affected_data: affected,
                        });
                    }
                }
            }
        }

        Ok(violations)
    }

    fn check_fulltext_index(
        &self,
        index_name: &str,
        expected_document_count: usize,
    ) -> Result<Vec<ConsistencyViolation>> {
        let indexes = self
            .fulltext_indexes
            .read()
            .map_err(|_| StalkDBError::ExecutionError("fulltext index lock poisoned".to_string()))?;

        let index = indexes.get(index_name).ok_or_else(|| {
            StalkDBError::NotFound(format!("Full-text index '{index_name}' not found"))
        })?;

        let actual = index.document_count() as usize;
        if actual == expected_document_count {
            return Ok(Vec::new());
        }

        let mut affected = HashMap::new();
        affected.insert("index_name".to_string(), index_name.to_string());
        affected.insert("actual_count".to_string(), actual.to_string());
        affected.insert(
            "expected_count".to_string(),
            expected_document_count.to_string(),
        );

        Ok(vec![ConsistencyViolation {
            violation_type: ViolationType::MissingIndex,
            description: format!(
                "Full-text index '{index_name}' document count mismatch: {actual} vs expected {expected_document_count}"
            ),
            affected_data: affected,
        }])
    }

    fn repair_duplicate_key(&self, table: &str, column: &str, value: &str) -> Result<()> {
        let table_ref = self.relational_db.get_table(table).map_err(relational_err)?;
        let column_index = table_ref
            .schema
            .find_column_index(column)
            .ok_or_else(|| StalkDBError::InvalidArgument(format!("Column '{column}' not found in '{table}'")))?;

        let mut keep_first = false;
        let mut to_delete = Vec::new();
        for row in table_ref.get_all().map_err(relational_err)? {
            if let Some(cell) = row.values.get(column_index) {
                if value_to_compare_string(cell).as_deref() == Some(value) {
                    if keep_first {
                        to_delete.push(row.id);
                    } else {
                        keep_first = true;
                    }
                }
            }
        }

        for row_id in to_delete {
            table_ref.delete(row_id).map_err(relational_err)?;
        }
        Ok(())
    }

    fn repair_referential_integrity(
        &self,
        source_table: &str,
        foreign_key: &str,
        orphan_value: &str,
    ) -> Result<()> {
        let source = self
            .relational_db
            .get_table(source_table)
            .map_err(relational_err)?;
        let fk_index = source
            .schema
            .find_column_index(foreign_key)
            .ok_or_else(|| {
                StalkDBError::InvalidArgument(format!(
                    "Column '{foreign_key}' not found in '{source_table}'"
                ))
            })?;

        let mut to_delete = Vec::new();
        for row in source.get_all().map_err(relational_err)? {
            if let Some(cell) = row.values.get(fk_index) {
                if value_to_compare_string(cell).as_deref() == Some(orphan_value) {
                    to_delete.push(row.id);
                }
            }
        }

        for row_id in to_delete {
            source.delete(row_id).map_err(relational_err)?;
        }
        Ok(())
    }

    fn repair_cross_model_mismatch(
        &self,
        _relational_table: &str,
        keyvalue_table: &str,
        _relation: &str,
        relational_id: &str,
    ) -> Result<()> {
        let kv_table = self
            .keyvalue_store
            .get_table(keyvalue_table)
            .map_err(keyvalue_err)?;
        use stalkdb_keyvalue::KeyValue;
        kv_table
            .set(relational_id.to_string(), KeyValue::Null)
            .map_err(keyvalue_err)?;
        Ok(())
    }

    fn repair_fulltext_index(&self, index_name: &str, expected_count: usize) -> Result<()> {
        let index = {
            let indexes = self
                .fulltext_indexes
                .read()
                .map_err(|_| StalkDBError::ExecutionError("fulltext index lock poisoned".to_string()))?;
            indexes.get(index_name).cloned().ok_or_else(|| {
                StalkDBError::NotFound(format!("Full-text index '{index_name}' not found"))
            })?
        };

        index
            .rebuild_index()
            .map_err(|e| StalkDBError::ExecutionError(e.to_string()))?;

        let actual = index.document_count() as usize;
        if actual > expected_count {
            let mut ids: Vec<String> = index
                .get_all_document_ids()
                .map_err(|e| StalkDBError::ExecutionError(e.to_string()))?
                .into_iter()
                .collect();
            ids.sort();
            for id in ids.into_iter().take(actual - expected_count) {
                index
                    .remove_document(&id)
                    .map_err(|e| StalkDBError::ExecutionError(e.to_string()))?;
            }
        } else if actual < expected_count {
            return Err(StalkDBError::ExecutionError(format!(
                "Cannot repair full-text index '{index_name}': {actual} documents indexed, expected {expected_count} (no source to add missing documents)"
            )));
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalkdb_core::consistency::{
        ConsistencyCheckResult, ConsistencyCheckType, ConsistencyLevel, ConsistencyManager,
        ViolationType,
    };
    use stalkdb_fulltext::Document;
    use stalkdb_keyvalue::KeyValue;
    use stalkdb_relational::{Column, DataType, TableSchema};

    fn setup_backend() -> EngineConsistencyBackend {
        let relational_db = Arc::new(Database::new("consistency_test".to_string()));
        let keyvalue_store = Arc::new(KeyValueStore::new("consistency_test".to_string()));
        let fulltext_indexes = Arc::new(RwLock::new(HashMap::new()));
        EngineConsistencyBackend::new(relational_db, keyvalue_store, fulltext_indexes)
    }

    fn setup_users_table(db: &Database) {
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

    #[test]
    fn test_engine_uniqueness_violation() {
        let backend = setup_backend();
        setup_users_table(&backend.relational_db);
        let table = backend.relational_db.get_table("users").unwrap();
        table
            .insert(vec![
                Value::Int32(1),
                Value::String("dup@example.com".to_string()),
            ])
            .unwrap();
        table
            .insert(vec![
                Value::Int32(2),
                Value::String("dup@example.com".to_string()),
            ])
            .unwrap();

        let violations = backend.check_uniqueness("users", "email").unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].violation_type, ViolationType::DuplicateKey);
    }

    #[test]
    fn test_engine_referential_integrity_violation() {
        let backend = setup_backend();

        let dept_schema = TableSchema::new(
            "departments".to_string(),
            vec![Column::new("id".to_string(), DataType::Int32)],
        )
        .with_primary_key(vec!["id".to_string()]);
        backend.relational_db.create_table(dept_schema).unwrap();

        let emp_schema = TableSchema::new(
            "employees".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("dept_id".to_string(), DataType::Int32),
            ],
        );
        backend.relational_db.create_table(emp_schema).unwrap();

        backend
            .relational_db
            .get_table("departments")
            .unwrap()
            .insert(vec![Value::Int32(10)])
            .unwrap();
        let employees = backend.relational_db.get_table("employees").unwrap();
        employees
            .insert(vec![Value::Int32(1), Value::Int32(10)])
            .unwrap();
        employees
            .insert(vec![Value::Int32(2), Value::Int32(99)])
            .unwrap();

        let violations = backend
            .check_referential_integrity("employees", "departments", "dept_id")
            .unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(
            violations[0].violation_type,
            ViolationType::ReferentialIntegrity
        );
    }

    #[test]
    fn test_engine_cross_model_violation() {
        let backend = setup_backend();
        setup_users_table(&backend.relational_db);
        backend
            .relational_db
            .get_table("users")
            .unwrap()
            .insert(vec![
                Value::Int32(1),
                Value::String("a@example.com".to_string()),
            ])
            .unwrap();

        backend
            .keyvalue_store
            .create_table("sessions".to_string())
            .unwrap();
        backend
            .keyvalue_store
            .get_table("sessions")
            .unwrap()
            .set(
                "other_key".to_string(),
                KeyValue::String("session".to_string()),
            )
            .unwrap();

        let violations = backend
            .check_cross_model("users", "sessions", "id_to_key")
            .unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(
            violations[0].violation_type,
            ViolationType::CrossModelMismatch
        );
    }

    #[test]
    fn test_engine_fulltext_count_mismatch() {
        let backend = setup_backend();
        let index = Arc::new(FullTextIndex::new("articles".to_string()));
        index
            .index_document(
                Document::new("doc1".to_string()).with_field("body".to_string(), "hello".to_string()),
            )
            .unwrap();
        backend
            .fulltext_indexes
            .write()
            .unwrap()
            .insert("articles".to_string(), index);

        let violations = backend.check_fulltext_index("articles", 5).unwrap();
        assert_eq!(violations.len(), 1);
        assert_eq!(violations[0].violation_type, ViolationType::MissingIndex);
    }

    #[tokio::test]
    async fn test_consistency_manager_with_engine_backend() {
        let backend = Arc::new(setup_backend());
        setup_users_table(&backend.relational_db);
        let table = backend.relational_db.get_table("users").unwrap();
        table
            .insert(vec![
                Value::Int32(1),
                Value::String("x@example.com".to_string()),
            ])
            .unwrap();
        table
            .insert(vec![
                Value::Int32(2),
                Value::String("x@example.com".to_string()),
            ])
            .unwrap();

        let manager = ConsistencyManager::with_backend(ConsistencyLevel::Strong, backend);
        let result = manager
            .check_consistency(ConsistencyCheckType::Uniqueness {
                table: "users".to_string(),
                column: "email".to_string(),
            })
            .await
            .unwrap();

        assert!(matches!(
            result,
            ConsistencyCheckResult::Inconsistent { .. }
        ));
    }

    #[tokio::test]
    async fn test_engine_repair_duplicate_key() {
        let backend = Arc::new(setup_backend());
        setup_users_table(&backend.relational_db);
        let table = backend.relational_db.get_table("users").unwrap();
        table
            .insert(vec![
                Value::Int32(1),
                Value::String("dup@example.com".to_string()),
            ])
            .unwrap();
        table
            .insert(vec![
                Value::Int32(2),
                Value::String("dup@example.com".to_string()),
            ])
            .unwrap();

        let manager = ConsistencyManager::with_backend(ConsistencyLevel::Strong, backend.clone());
        let check = manager
            .check_consistency(ConsistencyCheckType::Uniqueness {
                table: "users".to_string(),
                column: "email".to_string(),
            })
            .await
            .unwrap();
        let violations = match check {
            ConsistencyCheckResult::Inconsistent { violations } => violations,
            other => panic!("expected inconsistent, got {:?}", other),
        };

        let repair = manager.repair_consistency(&violations).await.unwrap();
        assert_eq!(repair.repaired, 1);
        assert_eq!(repair.failed, 0);

        let recheck = manager
            .check_consistency(ConsistencyCheckType::Uniqueness {
                table: "users".to_string(),
                column: "email".to_string(),
            })
            .await
            .unwrap();
        assert!(matches!(recheck, ConsistencyCheckResult::Consistent));
        assert_eq!(backend.relational_db.get_table("users").unwrap().get_all().unwrap().len(), 1);
    }

    #[tokio::test]
    async fn test_engine_repair_cross_model() {
        let backend = Arc::new(setup_backend());
        setup_users_table(&backend.relational_db);
        backend
            .relational_db
            .get_table("users")
            .unwrap()
            .insert(vec![
                Value::Int32(5),
                Value::String("u@example.com".to_string()),
            ])
            .unwrap();
        backend
            .keyvalue_store
            .create_table("sessions".to_string())
            .unwrap();

        let manager = ConsistencyManager::with_backend(ConsistencyLevel::Strong, backend.clone());
        let check = manager
            .check_consistency(ConsistencyCheckType::CrossModel {
                relational_table: "users".to_string(),
                keyvalue_table: "sessions".to_string(),
                relation: "id_to_key".to_string(),
            })
            .await
            .unwrap();
        let violations = match check {
            ConsistencyCheckResult::Inconsistent { violations } => violations,
            other => panic!("expected inconsistent, got {:?}", other),
        };

        manager.repair_consistency(&violations).await.unwrap();
        let recheck = manager
            .check_consistency(ConsistencyCheckType::CrossModel {
                relational_table: "users".to_string(),
                keyvalue_table: "sessions".to_string(),
                relation: "id_to_key".to_string(),
            })
            .await
            .unwrap();
        assert!(matches!(recheck, ConsistencyCheckResult::Consistent));
    }

    #[tokio::test]
    async fn test_engine_repair_fulltext_trim_excess() {
        let backend = Arc::new(setup_backend());
        let index = Arc::new(FullTextIndex::new("articles".to_string()));
        for id in ["a1", "a2", "a3", "a4"] {
            index
                .index_document(
                    Document::new(id.to_string())
                        .with_field("body".to_string(), format!("content {id}")),
                )
                .unwrap();
        }
        backend
            .fulltext_indexes
            .write()
            .unwrap()
            .insert("articles".to_string(), index);

        let manager = ConsistencyManager::with_backend(ConsistencyLevel::Strong, backend.clone());
        let check = manager
            .check_consistency(ConsistencyCheckType::FullTextIndex {
                index_name: "articles".to_string(),
                document_count: 2,
            })
            .await
            .unwrap();
        let violations = match check {
            ConsistencyCheckResult::Inconsistent { violations } => violations,
            other => panic!("expected inconsistent, got {:?}", other),
        };

        let repair = manager.repair_consistency(&violations).await.unwrap();
        assert_eq!(repair.repaired, 1);
        assert_eq!(repair.failed, 0);

        let index = backend
            .fulltext_indexes
            .read()
            .unwrap()
            .get("articles")
            .unwrap()
            .clone();
        assert_eq!(index.document_count(), 2);

        let recheck = manager
            .check_consistency(ConsistencyCheckType::FullTextIndex {
                index_name: "articles".to_string(),
                document_count: 2,
            })
            .await
            .unwrap();
        assert!(matches!(recheck, ConsistencyCheckResult::Consistent));
    }
}
