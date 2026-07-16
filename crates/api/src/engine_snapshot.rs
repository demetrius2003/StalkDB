//! Snapshot export/import для relational + keyvalue + fulltext движков.

use stalkdb_core::engine_snapshot::{MultimodalSnapshotEnvelope, MULTIMODAL_SNAPSHOT_VERSION};
use stalkdb_core::error::{Result, StalkDBError};
use stalkdb_core::snapshot::{Snapshot, SnapshotManager};
use stalkdb_core::storage::Storage;
use stalkdb_fulltext::{Document, FullTextIndex};
use stalkdb_keyvalue::KeyValueStore;
use stalkdb_relational::Database;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

const FULLTEXT_SNAPSHOT_VERSION: u32 = 1;

#[derive(serde::Serialize, serde::Deserialize)]
struct FullTextIndexesSnapshot {
    version: u32,
    indexes: HashMap<String, Vec<Document>>,
}

/// Адаптер snapshot для in-memory движков StalkDB.
pub struct EngineSnapshotBackend {
    relational_db: Arc<Database>,
    keyvalue_store: Arc<KeyValueStore>,
    fulltext_indexes: Arc<RwLock<HashMap<String, Arc<FullTextIndex>>>>,
}

impl EngineSnapshotBackend {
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

    pub fn export_envelope(&self) -> Result<MultimodalSnapshotEnvelope> {
        let relational_bytes = self.relational_db.export_snapshot().map_err(map_relational_err)?;
        let keyvalue_bytes = self.keyvalue_store.export_snapshot().map_err(map_keyvalue_err)?;
        let fulltext_json = serde_json::to_string(&self.export_fulltext_indexes()?).map_err(|e| {
            StalkDBError::Serialization(format!("Failed to serialize fulltext snapshot: {e}"))
        })?;

        Ok(MultimodalSnapshotEnvelope {
            version: MULTIMODAL_SNAPSHOT_VERSION,
            relational_json: Some(String::from_utf8(relational_bytes).map_err(|e| {
                StalkDBError::Serialization(format!("Relational snapshot is not UTF-8: {e}"))
            })?),
            keyvalue_json: Some(String::from_utf8(keyvalue_bytes).map_err(|e| {
                StalkDBError::Serialization(format!("Keyvalue snapshot is not UTF-8: {e}"))
            })?),
            fulltext_json: Some(fulltext_json),
        })
    }

    pub fn import_envelope(&self, envelope: &MultimodalSnapshotEnvelope) -> Result<()> {
        if envelope.version != MULTIMODAL_SNAPSHOT_VERSION {
            return Err(StalkDBError::InvalidArgument(format!(
                "Unsupported multimodal snapshot version: {}",
                envelope.version
            )));
        }

        if let Some(relational) = &envelope.relational_json {
            self.relational_db
                .import_snapshot(relational.as_bytes())
                .map_err(map_relational_err)?;
        }

        if let Some(keyvalue) = &envelope.keyvalue_json {
            self.keyvalue_store
                .import_snapshot(keyvalue.as_bytes())
                .map_err(map_keyvalue_err)?;
        }

        if let Some(fulltext) = &envelope.fulltext_json {
            let snapshot: FullTextIndexesSnapshot = serde_json::from_str(fulltext).map_err(|e| {
                StalkDBError::Serialization(format!("Failed to parse fulltext snapshot: {e}"))
            })?;
            self.import_fulltext_indexes(&snapshot)?;
        }

        Ok(())
    }

    pub fn create_snapshot(
        &self,
        snap_mgr: &mut SnapshotManager,
        storage: &dyn Storage,
        wal_sequence: u64,
    ) -> Result<Snapshot> {
        let envelope = self.export_envelope()?;
        let engines_bytes = serde_json::to_vec_pretty(&envelope).map_err(|e| {
            StalkDBError::Serialization(format!("Failed to serialize engines snapshot: {e}"))
        })?;
        snap_mgr.create(storage, wal_sequence, Some(&engines_bytes))
    }

    pub fn restore_snapshot(
        &self,
        snap_mgr: &SnapshotManager,
        snapshot_id: u64,
        storage: &mut dyn Storage,
    ) -> Result<()> {
        if let Some(engines_bytes) = snap_mgr.restore(snapshot_id, storage)? {
            let envelope: MultimodalSnapshotEnvelope = serde_json::from_slice(&engines_bytes)
                .map_err(|e| {
                    StalkDBError::Serialization(format!("Failed to parse engines snapshot: {e}"))
                })?;
            self.import_envelope(&envelope)?;
        }
        Ok(())
    }

    fn export_fulltext_indexes(&self) -> Result<FullTextIndexesSnapshot> {
        let indexes = self.fulltext_indexes.read().map_err(|_| {
            StalkDBError::ExecutionError("fulltext index lock poisoned".to_string())
        })?;

        let mut exported = HashMap::new();
        for (name, index) in indexes.iter() {
            exported.insert(name.clone(), index.export_documents().map_err(map_fulltext_err)?);
        }

        Ok(FullTextIndexesSnapshot {
            version: FULLTEXT_SNAPSHOT_VERSION,
            indexes: exported,
        })
    }

    fn import_fulltext_indexes(&self, snapshot: &FullTextIndexesSnapshot) -> Result<()> {
        if snapshot.version != FULLTEXT_SNAPSHOT_VERSION {
            return Err(StalkDBError::InvalidArgument(format!(
                "Unsupported fulltext snapshot version: {}",
                snapshot.version
            )));
        }

        let mut indexes = self.fulltext_indexes.write().map_err(|_| {
            StalkDBError::ExecutionError("fulltext index lock poisoned".to_string())
        })?;
        indexes.clear();

        for (name, documents) in &snapshot.indexes {
            let index = Arc::new(FullTextIndex::new(name.clone()));
            for document in documents {
                index
                    .index_document(document.clone())
                    .map_err(map_fulltext_err)?;
            }
            indexes.insert(name.clone(), index);
        }

        Ok(())
    }
}

fn map_relational_err(e: stalkdb_relational::RelationalError) -> StalkDBError {
    StalkDBError::ExecutionError(e.to_string())
}

fn map_keyvalue_err(e: stalkdb_keyvalue::KeyValueError) -> StalkDBError {
    StalkDBError::ExecutionError(e.to_string())
}

fn map_fulltext_err(e: stalkdb_fulltext::FullTextError) -> StalkDBError {
    StalkDBError::ExecutionError(e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalkdb_keyvalue::KeyValue;
    use stalkdb_relational::{Column, DataType, TableSchema, Value};

    fn setup() -> EngineSnapshotBackend {
        EngineSnapshotBackend::new(
            Arc::new(Database::new("engine_snap".to_string())),
            Arc::new(KeyValueStore::new("engine_snap".to_string())),
            Arc::new(RwLock::new(HashMap::new())),
        )
    }

    #[test]
    fn test_engine_snapshot_envelope_roundtrip() {
        let backend = setup();

        let schema = TableSchema::new(
            "items".to_string(),
            vec![Column::new("id".to_string(), DataType::Int32)],
        );
        backend.relational_db.create_table(schema).unwrap();
        backend
            .relational_db
            .get_table("items")
            .unwrap()
            .insert(vec![Value::Int32(1)])
            .unwrap();

        backend.keyvalue_store.create_table("cfg".to_string()).unwrap();
        backend
            .keyvalue_store
            .get_table("cfg")
            .unwrap()
            .set("k".to_string(), KeyValue::String("v".to_string()))
            .unwrap();

        let index = Arc::new(FullTextIndex::new("articles".to_string()));
        index
            .index_document(
                Document::new("d1".to_string()).with_field("body".to_string(), "hello".to_string()),
            )
            .unwrap();
        backend
            .fulltext_indexes
            .write()
            .unwrap()
            .insert("articles".to_string(), index);

        let envelope = backend.export_envelope().unwrap();
        backend
            .relational_db
            .get_table("items")
            .unwrap()
            .insert(vec![Value::Int32(99)])
            .unwrap();

        backend.import_envelope(&envelope).unwrap();

        assert_eq!(
            backend.relational_db.get_table("items").unwrap().get_all().unwrap().len(),
            1
        );
        assert_eq!(
            backend
                .keyvalue_store
                .get_table("cfg")
                .unwrap()
                .get("k")
                .unwrap()
                .unwrap(),
            KeyValue::String("v".to_string())
        );
        assert_eq!(
            backend
                .fulltext_indexes
                .read()
                .unwrap()
                .get("articles")
                .unwrap()
                .document_count(),
            1
        );
    }
}
