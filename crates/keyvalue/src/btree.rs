//! B-tree индексы для диапазонных запросов

use crate::value::KeyValue;
use crate::error::{Result, KeyValueError};
use std::collections::{BTreeMap, HashMap};
use std::sync::{Arc, RwLock};

/// B-tree индекс для диапазонных запросов
pub struct BTreeIndex {
    index: Arc<RwLock<BTreeMap<String, Vec<String>>>>, // sorted key -> list of keys with same value
}

impl BTreeIndex {
    pub fn new() -> Self {
        Self {
            index: Arc::new(RwLock::new(BTreeMap::new())),
        }
    }

    /// Добавить ключ в индекс
    pub fn insert(&self, key: String) -> Result<()> {
        let mut index = self.index.write()
            .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
        
        // Используем ключ как значение для сортировки
        index.entry(key.clone()).or_insert_with(Vec::new).push(key);
        
        Ok(())
    }

    /// Удалить ключ из индекса
    pub fn remove(&self, key: &str) -> Result<bool> {
        let mut index = self.index.write()
            .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
        
        if let Some(keys) = index.get_mut(key) {
            keys.retain(|k| k != key);
            if keys.is_empty() {
                index.remove(key);
            }
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Получить все ключи в диапазоне
    pub fn range(&self, start: Option<&str>, end: Option<&str>) -> Result<Vec<String>> {
        let index = self.index.read()
            .map_err(|_| KeyValueError::Storage("Failed to acquire read lock".to_string()))?;
        
        let mut result = Vec::new();
        
        // Используем iter() с фильтрацией вместо range() для избежания проблем с типами
        for (key, keys) in index.iter() {
            let matches_start = start.map(|s| key.as_str() >= s).unwrap_or(true);
            let matches_end = end.map(|e| key.as_str() <= e).unwrap_or(true);
            
            if matches_start && matches_end {
                result.extend(keys.clone());
            }
        }
        
        Ok(result)
    }

    /// Получить ключи больше или равные заданному
    pub fn range_from(&self, start: &str) -> Result<Vec<String>> {
        self.range(Some(start), None)
    }

    /// Получить ключи меньше или равные заданному
    pub fn range_to(&self, end: &str) -> Result<Vec<String>> {
        self.range(None, Some(end))
    }

    /// Получить все ключи
    pub fn keys(&self) -> Result<Vec<String>> {
        self.range(None, None)
    }

    /// Количество записей в индексе
    pub fn len(&self) -> Result<usize> {
        let index = self.index.read()
            .map_err(|_| KeyValueError::Storage("Failed to acquire read lock".to_string()))?;
        
        Ok(index.values().map(|v| v.len()).sum())
    }

    pub fn is_empty(&self) -> Result<bool> {
        Ok(self.len()? == 0)
    }

    /// Очистить индекс
    pub fn clear(&self) -> Result<()> {
        let mut index = self.index.write()
            .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
        
        index.clear();
        
        Ok(())
    }
}

impl Default for BTreeIndex {
    fn default() -> Self {
        Self::new()
    }
}

/// B-tree индекс по значениям (для сортировки по значениям)
pub struct ValueBTreeIndex {
    index: Arc<RwLock<BTreeMap<String, Vec<String>>>>, // value_key -> list of keys
    key_to_value: Arc<RwLock<HashMap<String, String>>>, // key -> value_key
}

impl ValueBTreeIndex {
    pub fn new() -> Self {
        Self {
            index: Arc::new(RwLock::new(BTreeMap::new())),
            key_to_value: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Конвертировать значение в строку для сортировки
    fn value_to_key(value: &KeyValue) -> String {
        match value {
            KeyValue::Int(v) => format!("i:{}", v),
            KeyValue::Int64(v) => format!("l:{}", v),
            KeyValue::Float(v) => format!("f:{}", v),
            KeyValue::String(v) => format!("s:{}", v),
            KeyValue::Blob(v) => format!("b:{}", v.iter().map(|b| format!("{:02x}", b)).collect::<String>()),
            KeyValue::List(_) => format!("list:{}", value.type_name()),
            KeyValue::Map(_) => format!("map:{}", value.type_name()),
            KeyValue::Null => "null".to_string(),
        }
    }

    /// Добавить ключ-значение в индекс
    pub fn insert(&self, key: String, value: &KeyValue) -> Result<()> {
        let value_key = Self::value_to_key(value);
        
        let mut index = self.index.write()
            .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
        let mut key_to_value = self.key_to_value.write()
            .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
        
        // Удаляем старое значение если есть
        if let Some(old_value_key) = key_to_value.get(&key) {
            if let Some(keys) = index.get_mut(old_value_key) {
                keys.retain(|k| k != &key);
                if keys.is_empty() {
                    index.remove(old_value_key);
                }
            }
        }
        
        index.entry(value_key.clone()).or_insert_with(Vec::new).push(key.clone());
        key_to_value.insert(key, value_key);
        
        Ok(())
    }

    /// Удалить ключ из индекса
    pub fn remove(&self, key: &str) -> Result<bool> {
        let mut key_to_value = self.key_to_value.write()
            .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
        
        if let Some(value_key) = key_to_value.remove(key) {
            let mut index = self.index.write()
                .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
            
            if let Some(keys) = index.get_mut(&value_key) {
                keys.retain(|k| k != key);
                if keys.is_empty() {
                    index.remove(&value_key);
                }
            }
            
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Получить ключи в диапазоне значений
    pub fn range_by_value(&self, start: Option<&KeyValue>, end: Option<&KeyValue>) -> Result<Vec<String>> {
        let index = self.index.read()
            .map_err(|_| KeyValueError::Storage("Failed to acquire read lock".to_string()))?;
        
        let start_key = start.map(Self::value_to_key);
        let end_key = end.map(Self::value_to_key);
        
        let mut result = Vec::new();
        
        // Используем iter() с фильтрацией вместо range() для избежания проблем с типами
        for (key, keys) in index.iter() {
            let matches_start = start_key.as_ref().map(|s| key.as_str() >= s.as_str()).unwrap_or(true);
            let matches_end = end_key.as_ref().map(|e| key.as_str() <= e.as_str()).unwrap_or(true);
            
            if matches_start && matches_end {
                result.extend(keys.clone());
            }
        }
        
        Ok(result)
    }

    /// Количество записей в индексе
    pub fn len(&self) -> Result<usize> {
        let key_to_value = self.key_to_value.read()
            .map_err(|_| KeyValueError::Storage("Failed to acquire read lock".to_string()))?;
        
        Ok(key_to_value.len())
    }

    pub fn is_empty(&self) -> Result<bool> {
        Ok(self.len()? == 0)
    }
}

impl Default for ValueBTreeIndex {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_btree_index_range() {
        let index = BTreeIndex::new();
        index.insert("key1".to_string()).unwrap();
        index.insert("key2".to_string()).unwrap();
        index.insert("key3".to_string()).unwrap();
        
        let keys = index.range(Some("key1"), Some("key2")).unwrap();
        assert!(keys.contains(&"key1".to_string()));
        assert!(keys.contains(&"key2".to_string()));
    }

    #[test]
    fn test_btree_index_range_from() {
        let index = BTreeIndex::new();
        index.insert("key1".to_string()).unwrap();
        index.insert("key2".to_string()).unwrap();
        
        let keys = index.range_from("key1").unwrap();
        assert_eq!(keys.len(), 2);
    }

    #[test]
    fn test_value_btree_index() {
        let index = ValueBTreeIndex::new();
        let value1 = KeyValue::Int(10);
        let value2 = KeyValue::Int(20);
        
        index.insert("key1".to_string(), &value1).unwrap();
        index.insert("key2".to_string(), &value2).unwrap();
        
        let keys = index.range_by_value(Some(&KeyValue::Int(10)), Some(&KeyValue::Int(20))).unwrap();
        assert!(keys.contains(&"key1".to_string()));
        assert!(keys.contains(&"key2".to_string()));
    }
}

