//! Snapshot export/import для Key-Value движка

use crate::error::{KeyValueError, Result};
use crate::store::KeyValueStore;
use crate::value::KeyValue;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

const KEYVALUE_SNAPSHOT_VERSION: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
struct KeyValueStoreSnapshot {
    version: u32,
    name: String,
    tables: HashMap<String, Vec<KeyValuePairSnapshot>>,
}

#[derive(Debug, Serialize, Deserialize)]
struct KeyValuePairSnapshot {
    key: String,
    value: KeyValue,
}

impl KeyValueStore {
    pub fn export_snapshot(&self) -> Result<Vec<u8>> {
        let tables_guard = self.tables.read().map_err(|_| {
            KeyValueError::Storage("Failed to acquire read lock".to_string())
        })?;

        let mut tables = HashMap::new();
        for (name, table) in tables_guard.iter() {
            let entries = table
                .get_all()?
                .into_iter()
                .map(|(key, value)| KeyValuePairSnapshot { key, value })
                .collect();
            tables.insert(name.clone(), entries);
        }

        let snapshot = KeyValueStoreSnapshot {
            version: KEYVALUE_SNAPSHOT_VERSION,
            name: self.name.clone(),
            tables,
        };

        serde_json::to_vec_pretty(&snapshot).map_err(|e| {
            KeyValueError::Storage(format!("Failed to serialize keyvalue snapshot: {e}"))
        })
    }

    pub fn import_snapshot(&self, data: &[u8]) -> Result<()> {
        let snapshot: KeyValueStoreSnapshot = serde_json::from_slice(data).map_err(|e| {
            KeyValueError::Storage(format!("Failed to deserialize keyvalue snapshot: {e}"))
        })?;

        if snapshot.version != KEYVALUE_SNAPSHOT_VERSION {
            return Err(KeyValueError::Storage(format!(
                "Unsupported keyvalue snapshot version: {}",
                snapshot.version
            )));
        }

        for name in self.list_tables()? {
            self.drop_table(&name)?;
        }

        for (table_name, entries) in snapshot.tables {
            self.create_table(table_name.clone())?;
            let table = self.get_table(&table_name)?;
            for entry in entries {
                table.set(entry.key, entry.value)?;
            }
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_keyvalue_snapshot_roundtrip() {
        let store = KeyValueStore::new("kv_snap".to_string());
        store.create_table("prefs".to_string()).unwrap();
        store
            .get_table("prefs")
            .unwrap()
            .set("theme".to_string(), KeyValue::String("dark".to_string()))
            .unwrap();

        let exported = store.export_snapshot().unwrap();
        store
            .get_table("prefs")
            .unwrap()
            .set("theme".to_string(), KeyValue::String("light".to_string()))
            .unwrap();

        store.import_snapshot(&exported).unwrap();
        let value = store
            .get_table("prefs")
            .unwrap()
            .get("theme")
            .unwrap()
            .unwrap();
        assert_eq!(value, KeyValue::String("dark".to_string()));
    }
}
