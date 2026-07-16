//! Snapshot export/import для реляционного движка

use crate::database::Database;
use crate::error::{RelationalError, Result};
use crate::row::Row;
use crate::table::TableSchema;
use serde::{Deserialize, Serialize};

const RELATIONAL_SNAPSHOT_VERSION: u32 = 1;

#[derive(Debug, Serialize, Deserialize)]
struct RelationalDatabaseSnapshot {
    version: u32,
    name: String,
    tables: Vec<TableSnapshot>,
}

#[derive(Debug, Serialize, Deserialize)]
struct TableSnapshot {
    schema: TableSchema,
    rows: Vec<Row>,
    next_row_id: u64,
}

impl Database {
    /// Экспортировать in-memory состояние БД в JSON.
    pub fn export_snapshot(&self) -> Result<Vec<u8>> {
        let tables_guard = self.tables.read().map_err(|_| {
            RelationalError::Query("Failed to acquire read lock".to_string())
        })?;

        let mut tables = Vec::with_capacity(tables_guard.len());
        for table in tables_guard.values() {
            let (rows, next_row_id) = table.snapshot_state()?;
            tables.push(TableSnapshot {
                schema: table.schema.clone(),
                rows,
                next_row_id,
            });
        }

        let snapshot = RelationalDatabaseSnapshot {
            version: RELATIONAL_SNAPSHOT_VERSION,
            name: self.name.clone(),
            tables,
        };

        serde_json::to_vec_pretty(&snapshot).map_err(|e| {
            RelationalError::Query(format!("Failed to serialize relational snapshot: {e}"))
        })
    }

    /// Импортировать состояние из JSON (заменяет все таблицы).
    pub fn import_snapshot(&self, data: &[u8]) -> Result<()> {
        let snapshot: RelationalDatabaseSnapshot = serde_json::from_slice(data).map_err(|e| {
            RelationalError::Query(format!("Failed to deserialize relational snapshot: {e}"))
        })?;

        if snapshot.version != RELATIONAL_SNAPSHOT_VERSION {
            return Err(RelationalError::Query(format!(
                "Unsupported relational snapshot version: {}",
                snapshot.version
            )));
        }

        for name in self.list_tables()? {
            self.drop_table(&name)?;
        }

        for table_snap in snapshot.tables {
            self.create_table(table_snap.schema.clone())?;
            let table = self.get_table(&table_snap.schema.name)?;
            table.load_snapshot_state(table_snap.rows, table_snap.next_row_id)?;
        }

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::column::{Column, DataType};
    use crate::row::Value;

    #[test]
    fn test_relational_snapshot_roundtrip() {
        let db = Database::new("snap_db".to_string());
        let schema = TableSchema::new(
            "users".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("name".to_string(), DataType::String(None)),
            ],
        )
        .with_primary_key(vec!["id".to_string()]);
        db.create_table(schema).unwrap();

        let table = db.get_table("users").unwrap();
        table
            .insert(vec![Value::Int32(1), Value::String("alice".to_string())])
            .unwrap();
        table
            .insert(vec![Value::Int32(2), Value::String("bob".to_string())])
            .unwrap();

        let exported = db.export_snapshot().unwrap();
        table
            .insert(vec![Value::Int32(3), Value::String("extra".to_string())])
            .unwrap();

        db.import_snapshot(&exported).unwrap();
        let restored = db.get_table("users").unwrap().get_all().unwrap();
        assert_eq!(restored.len(), 2);
    }
}
