//! Индексы для Key-Value движка

use crate::value::KeyValue;
use crate::error::{Result, KeyValueError};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, RwLock};

/// Hash индекс для быстрого поиска
pub struct HashIndex {
    index: Arc<RwLock<HashMap<u64, Vec<String>>>>, // hash -> keys
    key_to_hash: Arc<RwLock<HashMap<String, u64>>>, // key -> hash
}

impl HashIndex {
    pub fn new() -> Self {
        Self {
            index: Arc::new(RwLock::new(HashMap::new())),
            key_to_hash: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Вычислить hash для ключа
    fn hash_key(key: &str) -> u64 {
        use std::collections::hash_map::DefaultHasher;
        let mut hasher = DefaultHasher::new();
        key.hash(&mut hasher);
        hasher.finish()
    }

    /// Добавить ключ в индекс
    pub fn insert(&self, key: String) -> Result<()> {
        let hash = Self::hash_key(&key);
        
        let mut index = self.index.write()
            .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
        let mut key_to_hash = self.key_to_hash.write()
            .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
        
        index.entry(hash).or_insert_with(Vec::new).push(key.clone());
        key_to_hash.insert(key, hash);
        
        Ok(())
    }

    /// Удалить ключ из индекса
    pub fn remove(&self, key: &str) -> Result<bool> {
        let mut key_to_hash = self.key_to_hash.write()
            .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
        
        if let Some(hash) = key_to_hash.remove(key) {
            let mut index = self.index.write()
                .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
            
            if let Some(keys) = index.get_mut(&hash) {
                keys.retain(|k| k != key);
                if keys.is_empty() {
                    index.remove(&hash);
                }
            }
            
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Проверить существование ключа
    pub fn contains(&self, key: &str) -> Result<bool> {
        let key_to_hash = self.key_to_hash.read()
            .map_err(|_| KeyValueError::Storage("Failed to acquire read lock".to_string()))?;
        
        Ok(key_to_hash.contains_key(key))
    }

    /// Получить все ключи
    pub fn keys(&self) -> Result<Vec<String>> {
        let key_to_hash = self.key_to_hash.read()
            .map_err(|_| KeyValueError::Storage("Failed to acquire read lock".to_string()))?;
        
        Ok(key_to_hash.keys().cloned().collect())
    }

    /// Количество записей в индексе
    pub fn len(&self) -> Result<usize> {
        let key_to_hash = self.key_to_hash.read()
            .map_err(|_| KeyValueError::Storage("Failed to acquire read lock".to_string()))?;
        
        Ok(key_to_hash.len())
    }

    pub fn is_empty(&self) -> Result<bool> {
        Ok(self.len()? == 0)
    }

    /// Очистить индекс
    pub fn clear(&self) -> Result<()> {
        let mut index = self.index.write()
            .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
        let mut key_to_hash = self.key_to_hash.write()
            .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
        
        index.clear();
        key_to_hash.clear();
        
        Ok(())
    }
}

impl Default for HashIndex {
    fn default() -> Self {
        Self::new()
    }
}

/// Индекс по значению (для поиска по значениям)
pub struct ValueHashIndex {
    value_index: Arc<RwLock<HashMap<u64, Vec<String>>>>, // value_hash -> keys
    key_to_value_hash: Arc<RwLock<HashMap<String, u64>>>, // key -> value_hash
}

impl ValueHashIndex {
    pub fn new() -> Self {
        Self {
            value_index: Arc::new(RwLock::new(HashMap::new())),
            key_to_value_hash: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Вычислить hash для значения
    fn hash_value(value: &KeyValue) -> u64 {
        use std::collections::hash_map::DefaultHasher;
        let mut hasher = DefaultHasher::new();
        
        match value {
            KeyValue::Int(v) => v.hash(&mut hasher),
            KeyValue::Int64(v) => v.hash(&mut hasher),
            KeyValue::Float(v) => {
                // Для float используем битовое представление
                v.to_bits().hash(&mut hasher)
            }
            KeyValue::String(v) => v.hash(&mut hasher),
            KeyValue::Blob(v) => v.hash(&mut hasher),
            KeyValue::List(v) => {
                for item in v {
                    Self::hash_value(item).hash(&mut hasher);
                }
            }
            KeyValue::Map(v) => {
                let mut entries: Vec<_> = v.iter().collect();
                entries.sort_by_key(|(k, _)| *k);
                for (k, val) in entries {
                    k.hash(&mut hasher);
                    Self::hash_value(val).hash(&mut hasher);
                }
            }
            KeyValue::Null => 0u64.hash(&mut hasher),
        }
        
        hasher.finish()
    }

    /// Добавить ключ-значение в индекс
    pub fn insert(&self, key: String, value: &KeyValue) -> Result<()> {
        let value_hash = Self::hash_value(value);
        
        let mut value_index = self.value_index.write()
            .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
        let mut key_to_value_hash = self.key_to_value_hash.write()
            .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
        
        // Удаляем старое значение если есть
        if let Some(old_hash) = key_to_value_hash.get(&key) {
            if let Some(keys) = value_index.get_mut(old_hash) {
                keys.retain(|k| k != &key);
                if keys.is_empty() {
                    value_index.remove(old_hash);
                }
            }
        }
        
        value_index.entry(value_hash).or_insert_with(Vec::new).push(key.clone());
        key_to_value_hash.insert(key, value_hash);
        
        Ok(())
    }

    /// Удалить ключ из индекса
    pub fn remove(&self, key: &str) -> Result<bool> {
        let mut key_to_value_hash = self.key_to_value_hash.write()
            .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
        
        if let Some(value_hash) = key_to_value_hash.remove(key) {
            let mut value_index = self.value_index.write()
                .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
            
            if let Some(keys) = value_index.get_mut(&value_hash) {
                keys.retain(|k| k != key);
                if keys.is_empty() {
                    value_index.remove(&value_hash);
                }
            }
            
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Найти ключи по значению
    pub fn find_by_value(&self, value: &KeyValue) -> Result<Vec<String>> {
        let value_hash = Self::hash_value(value);
        let value_index = self.value_index.read()
            .map_err(|_| KeyValueError::Storage("Failed to acquire read lock".to_string()))?;
        
        Ok(value_index.get(&value_hash).cloned().unwrap_or_default())
    }

    /// Количество записей в индексе
    pub fn len(&self) -> Result<usize> {
        let key_to_value_hash = self.key_to_value_hash.read()
            .map_err(|_| KeyValueError::Storage("Failed to acquire read lock".to_string()))?;
        
        Ok(key_to_value_hash.len())
    }

    pub fn is_empty(&self) -> Result<bool> {
        Ok(self.len()? == 0)
    }
}

impl Default for ValueHashIndex {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hash_index_insert() {
        let index = HashIndex::new();
        index.insert("key1".to_string()).unwrap();
        assert!(index.contains("key1").unwrap());
    }

    #[test]
    fn test_hash_index_remove() {
        let index = HashIndex::new();
        index.insert("key1".to_string()).unwrap();
        assert!(index.remove("key1").unwrap());
        assert!(!index.contains("key1").unwrap());
    }

    #[test]
    fn test_value_hash_index() {
        let index = ValueHashIndex::new();
        let value = KeyValue::String("test".to_string());
        index.insert("key1".to_string(), &value).unwrap();
        
        let found = index.find_by_value(&value).unwrap();
        assert!(found.contains(&"key1".to_string()));
    }
}

