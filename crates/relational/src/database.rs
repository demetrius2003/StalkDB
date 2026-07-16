//! База данных для реляционного движка

use crate::table::{Table, TableSchema};
use crate::error::{Result, RelationalError};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

/// База данных
pub struct Database {
    pub name: String,
    pub tables: Arc<RwLock<HashMap<String, Arc<Table>>>>,
}

impl Database {
    pub fn new(name: String) -> Self {
        Self {
            name,
            tables: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Создать таблицу
    pub fn create_table(&self, schema: TableSchema) -> Result<()> {
        let mut tables = self.tables.write()
            .map_err(|_| RelationalError::Query("Failed to acquire write lock".to_string()))?;
        
        if tables.contains_key(&schema.name) {
            return Err(RelationalError::TableExists(schema.name));
        }
        
        let table = Arc::new(Table::new(schema.clone()));
        tables.insert(schema.name, table);
        
        Ok(())
    }

    /// Удалить таблицу
    pub fn drop_table(&self, name: &str) -> Result<()> {
        let mut tables = self.tables.write()
            .map_err(|_| RelationalError::Query("Failed to acquire write lock".to_string()))?;
        
        tables.remove(name)
            .ok_or_else(|| RelationalError::TableNotFound(name.to_string()))?;
        
        Ok(())
    }

    /// Получить таблицу
    pub fn get_table(&self, name: &str) -> Result<Arc<Table>> {
        let tables = self.tables.read()
            .map_err(|_| RelationalError::Query("Failed to acquire read lock".to_string()))?;
        
        tables.get(name)
            .cloned()
            .ok_or_else(|| RelationalError::TableNotFound(name.to_string()))
    }

    /// Получить список таблиц
    pub fn list_tables(&self) -> Result<Vec<String>> {
        let tables = self.tables.read()
            .map_err(|_| RelationalError::Query("Failed to acquire read lock".to_string()))?;
        
        Ok(tables.keys().cloned().collect())
    }

    /// Проверить существует ли таблица
    pub fn table_exists(&self, name: &str) -> bool {
        let tables = self.tables.read()
            .unwrap_or_else(|_| panic!("Table lock poisoned"));
        tables.contains_key(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::column::{Column, DataType};

    #[test]
    fn test_database_create_table() {
        let db = Database::new("test_db".to_string());
        
        let schema = TableSchema::new(
            "users".to_string(),
            vec![Column::new("id".to_string(), DataType::Int32)],
        );
        
        db.create_table(schema).unwrap();
        assert!(db.table_exists("users"));
    }

    #[test]
    fn test_database_drop_table() {
        let db = Database::new("test_db".to_string());
        
        let schema = TableSchema::new(
            "users".to_string(),
            vec![Column::new("id".to_string(), DataType::Int32)],
        );
        
        db.create_table(schema).unwrap();
        db.drop_table("users").unwrap();
        assert!(!db.table_exists("users"));
    }
}

// Column и DataType уже импортированы выше

