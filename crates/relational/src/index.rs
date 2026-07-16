//! Индексы для реляционного движка

use crate::row::{Row, RowId, Value};
use crate::error::{Result, RelationalError};
use std::collections::{HashMap, BTreeMap};

/// Тип индекса
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexType {
    Hash,
    BTree,
}

/// Индекс для таблицы
pub trait TableIndex: Send + Sync {
    /// Получить ID строк по значению
    fn get_row_ids(&self, value: &Value) -> Vec<RowId>;
    
    /// Получить ID строк в диапазоне
    fn get_row_ids_range(&self, min: &Value, max: &Value) -> Vec<RowId>;
    
    /// Добавить запись в индекс
    fn insert(&mut self, value: Value, row_id: RowId) -> Result<()>;
    
    /// Удалить запись из индекса
    fn remove(&mut self, value: &Value, row_id: RowId) -> Result<()>;
    
    /// Обновить запись в индексе
    fn update(&mut self, old_value: &Value, new_value: Value, row_id: RowId) -> Result<()>;
    
    /// Получить тип индекса
    fn index_type(&self) -> IndexType;
}

/// Hash индекс
pub struct HashIndex {
    column_index: usize,
    index: HashMap<Value, Vec<RowId>>,
}

impl HashIndex {
    pub fn new(column_index: usize) -> Self {
        Self {
            column_index,
            index: HashMap::new(),
        }
    }

    pub fn column_index(&self) -> usize {
        self.column_index
    }
}

impl TableIndex for HashIndex {
    fn get_row_ids(&self, value: &Value) -> Vec<RowId> {
        self.index.get(value).cloned().unwrap_or_default()
    }

    fn get_row_ids_range(&self, _min: &Value, _max: &Value) -> Vec<RowId> {
        // Hash индекс не поддерживает диапазонные запросы
        vec![]
    }

    fn insert(&mut self, value: Value, row_id: RowId) -> Result<()> {
        self.index.entry(value).or_default().push(row_id);
        Ok(())
    }

    fn remove(&mut self, value: &Value, row_id: RowId) -> Result<()> {
        if let Some(row_ids) = self.index.get_mut(value) {
            row_ids.retain(|&id| id != row_id);
            if row_ids.is_empty() {
                self.index.remove(value);
            }
        }
        Ok(())
    }

    fn update(&mut self, old_value: &Value, new_value: Value, row_id: RowId) -> Result<()> {
        self.remove(old_value, row_id)?;
        self.insert(new_value, row_id)?;
        Ok(())
    }

    fn index_type(&self) -> IndexType {
        IndexType::Hash
    }
}

/// B-tree индекс
pub struct BTreeIndex {
    column_index: usize,
    index: BTreeMap<Value, Vec<RowId>>,
}

impl BTreeIndex {
    pub fn new(column_index: usize) -> Self {
        Self {
            column_index,
            index: BTreeMap::new(),
        }
    }

    pub fn column_index(&self) -> usize {
        self.column_index
    }
}

impl TableIndex for BTreeIndex {
    fn get_row_ids(&self, value: &Value) -> Vec<RowId> {
        self.index.get(value).cloned().unwrap_or_default()
    }

    fn get_row_ids_range(&self, min: &Value, max: &Value) -> Vec<RowId> {
        let mut result = Vec::new();
        
        for (_value, row_ids) in self.index.range(min..=max) {
            result.extend(row_ids);
        }
        
        result
    }

    fn insert(&mut self, value: Value, row_id: RowId) -> Result<()> {
        // Проверяем, что значение можно сравнивать
        if !is_comparable(&value) {
            return Err(RelationalError::InvalidOperation(
                format!("Cannot create B-tree index on non-comparable type: {}", value.type_name())
            ));
        }
        
        self.index.entry(value).or_default().push(row_id);
        Ok(())
    }

    fn remove(&mut self, value: &Value, row_id: RowId) -> Result<()> {
        if let Some(row_ids) = self.index.get_mut(value) {
            row_ids.retain(|&id| id != row_id);
            if row_ids.is_empty() {
                self.index.remove(value);
            }
        }
        Ok(())
    }

    fn update(&mut self, old_value: &Value, new_value: Value, row_id: RowId) -> Result<()> {
        self.remove(old_value, row_id)?;
        self.insert(new_value, row_id)?;
        Ok(())
    }

    fn index_type(&self) -> IndexType {
        IndexType::BTree
    }
}

/// Проверить, можно ли сравнивать значение
fn is_comparable(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Int32(_) | Value::Int64(_) | Value::Float32(_) | Value::Float64(_) => true,
        Value::String(_) | Value::Boolean(_) => true,
        Value::Date(_) | Value::Time(_) | Value::DateTime(_) => true,
        Value::Blob(_) | Value::Json(_) | Value::Array(_) => false,
    }
}

/// Составной индекс (по нескольким колонкам)
pub struct CompositeIndex {
    column_indices: Vec<usize>,
    index: HashMap<Vec<Value>, Vec<RowId>>,
}

impl CompositeIndex {
    pub fn new(column_indices: Vec<usize>) -> Self {
        Self {
            column_indices,
            index: HashMap::new(),
        }
    }

    pub fn column_indices(&self) -> &[usize] {
        &self.column_indices
    }

    /// Получить ID строк по составному ключу
    pub fn get_row_ids(&self, values: &[Value]) -> Vec<RowId> {
        if values.len() != self.column_indices.len() {
            return vec![];
        }
        
        let key: Vec<Value> = values.to_vec();
        self.index.get(&key).cloned().unwrap_or_default()
    }

    /// Добавить запись в индекс
    pub fn insert(&mut self, row: &Row, row_id: RowId) -> Result<()> {
        let key: Vec<Value> = self.column_indices.iter()
            .map(|&idx| row.values.get(idx).cloned().unwrap_or(Value::Null))
            .collect();
        
        self.index.entry(key).or_default().push(row_id);
        Ok(())
    }

    /// Удалить запись из индекса
    pub fn remove(&mut self, row: &Row, row_id: RowId) -> Result<()> {
        let key: Vec<Value> = self.column_indices.iter()
            .map(|&idx| row.values.get(idx).cloned().unwrap_or(Value::Null))
            .collect();
        
        if let Some(row_ids) = self.index.get_mut(&key) {
            row_ids.retain(|&id| id != row_id);
            if row_ids.is_empty() {
                self.index.remove(&key);
            }
        }
        Ok(())
    }
}

/// Менеджер индексов для таблицы
pub struct IndexManager {
    pub(crate) hash_indexes: HashMap<String, HashIndex>,
    pub(crate) btree_indexes: HashMap<String, BTreeIndex>,
    pub(crate) composite_indexes: HashMap<String, CompositeIndex>,
}

impl IndexManager {
    pub fn new() -> Self {
        Self {
            hash_indexes: HashMap::new(),
            btree_indexes: HashMap::new(),
            composite_indexes: HashMap::new(),
        }
    }

    /// Создать Hash индекс
    pub fn create_hash_index(&mut self, name: String, column_index: usize) -> Result<()> {
        if self.hash_indexes.contains_key(&name) || self.btree_indexes.contains_key(&name) {
            return Err(RelationalError::InvalidOperation(
                format!("Index '{}' already exists", name)
            ));
        }
        
        self.hash_indexes.insert(name, HashIndex::new(column_index));
        Ok(())
    }

    /// Создать B-tree индекс
    pub fn create_btree_index(&mut self, name: String, column_index: usize) -> Result<()> {
        if self.hash_indexes.contains_key(&name) || self.btree_indexes.contains_key(&name) {
            return Err(RelationalError::InvalidOperation(
                format!("Index '{}' already exists", name)
            ));
        }
        
        self.btree_indexes.insert(name, BTreeIndex::new(column_index));
        Ok(())
    }

    /// Создать составной индекс
    pub fn create_composite_index(&mut self, name: String, column_indices: Vec<usize>) -> Result<()> {
        if self.composite_indexes.contains_key(&name) {
            return Err(RelationalError::InvalidOperation(
                format!("Index '{}' already exists", name)
            ));
        }
        
        self.composite_indexes.insert(name, CompositeIndex::new(column_indices));
        Ok(())
    }

    /// Удалить индекс
    pub fn drop_index(&mut self, name: &str) -> Result<bool> {
        let hash_removed = self.hash_indexes.remove(name).is_some();
        let btree_removed = self.btree_indexes.remove(name).is_some();
        let composite_removed = self.composite_indexes.remove(name).is_some();
        
        Ok(hash_removed || btree_removed || composite_removed)
    }

    /// Получить Hash индекс
    pub fn get_hash_index(&self, name: &str) -> Option<&HashIndex> {
        self.hash_indexes.get(name)
    }

    /// Получить B-tree индекс
    pub fn get_btree_index(&self, name: &str) -> Option<&BTreeIndex> {
        self.btree_indexes.get(name)
    }

    /// Получить составной индекс
    pub fn get_composite_index(&self, name: &str) -> Option<&CompositeIndex> {
        self.composite_indexes.get(name)
    }

    /// Обновить все индексы при вставке строки
    pub fn on_insert(&mut self, row: &Row, row_id: RowId) -> Result<()> {
        // Обновляем Hash индексы
        for index in self.hash_indexes.values_mut() {
            if let Some(value) = row.values.get(index.column_index()) {
                index.insert(value.clone(), row_id)?;
            }
        }

        // Обновляем B-tree индексы
        for index in self.btree_indexes.values_mut() {
            if let Some(value) = row.values.get(index.column_index()) {
                index.insert(value.clone(), row_id)?;
            }
        }

        // Обновляем составные индексы
        for index in self.composite_indexes.values_mut() {
            index.insert(row, row_id)?;
        }

        Ok(())
    }

    /// Обновить все индексы при удалении строки
    pub fn on_delete(&mut self, row: &Row, row_id: RowId) -> Result<()> {
        // Обновляем Hash индексы
        for index in self.hash_indexes.values_mut() {
            if let Some(value) = row.values.get(index.column_index()) {
                index.remove(value, row_id)?;
            }
        }

        // Обновляем B-tree индексы
        for index in self.btree_indexes.values_mut() {
            if let Some(value) = row.values.get(index.column_index()) {
                index.remove(value, row_id)?;
            }
        }

        // Обновляем составные индексы
        for index in self.composite_indexes.values_mut() {
            index.remove(row, row_id)?;
        }

        Ok(())
    }

    /// Обновить все индексы при обновлении строки
    pub fn on_update(&mut self, old_row: &Row, new_row: &Row, row_id: RowId) -> Result<()> {
        // Обновляем Hash индексы
        for index in self.hash_indexes.values_mut() {
            let col_idx = index.column_index();
            if let (Some(old_value), Some(new_value)) = 
                (old_row.values.get(col_idx), new_row.values.get(col_idx)) {
                index.update(old_value, new_value.clone(), row_id)?;
            }
        }

        // Обновляем B-tree индексы
        for index in self.btree_indexes.values_mut() {
            let col_idx = index.column_index();
            if let (Some(old_value), Some(new_value)) = 
                (old_row.values.get(col_idx), new_row.values.get(col_idx)) {
                index.update(old_value, new_value.clone(), row_id)?;
            }
        }

        // Обновляем составные индексы
        for index in self.composite_indexes.values_mut() {
            index.remove(old_row, row_id)?;
            index.insert(new_row, row_id)?;
        }

        Ok(())
    }
}

impl Default for IndexManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::row::Value;

    #[test]
    fn test_hash_index() {
        let mut index = HashIndex::new(0);
        
        index.insert(Value::Int32(1), 1).unwrap();
        index.insert(Value::Int32(2), 2).unwrap();
        index.insert(Value::Int32(1), 3).unwrap(); // Дубликат значения
        
        let row_ids = index.get_row_ids(&Value::Int32(1));
        assert_eq!(row_ids.len(), 2);
        assert!(row_ids.contains(&1));
        assert!(row_ids.contains(&3));
    }

    #[test]
    fn test_btree_index() {
        let mut index = BTreeIndex::new(0);
        
        index.insert(Value::Int32(3), 3).unwrap();
        index.insert(Value::Int32(1), 1).unwrap();
        index.insert(Value::Int32(2), 2).unwrap();
        
        let row_ids = index.get_row_ids(&Value::Int32(2));
        assert_eq!(row_ids, vec![2]);
        
        let range_ids = index.get_row_ids_range(&Value::Int32(1), &Value::Int32(2));
        assert_eq!(range_ids.len(), 2);
    }

    #[test]
    fn test_composite_index() {
        let mut index = CompositeIndex::new(vec![0, 1]);
        let row = Row::new(1, vec![
            Value::Int32(1),
            Value::String("Alice".to_string()),
        ]);
        
        index.insert(&row, 1).unwrap();
        
        let row_ids = index.get_row_ids(&row.values);
        assert_eq!(row_ids, vec![1]);
    }

    #[test]
    fn test_index_manager() {
        let mut manager = IndexManager::new();
        
        manager.create_hash_index("idx_hash".to_string(), 0).unwrap();
        manager.create_btree_index("idx_btree".to_string(), 0).unwrap();
        
        let row = Row::new(1, vec![Value::Int32(1)]);
        manager.on_insert(&row, 1).unwrap();
        
        let hash_index = manager.get_hash_index("idx_hash").unwrap();
        let row_ids = hash_index.get_row_ids(&Value::Int32(1));
        assert_eq!(row_ids, vec![1]);
    }
}

