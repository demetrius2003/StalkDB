//! Таблицы для Key-Value движка

use crate::value::{KeyValue, KeyValueEntry};
use crate::error::{Result, KeyValueError};
use crate::index::HashIndex;
use crate::btree::BTreeIndex;
use crate::cache::LRUCache;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use chrono::Utc;

/// Таблица Key-Value хранилища
pub struct KeyValueTable {
    pub name: String,
    pub data: Arc<RwLock<HashMap<String, KeyValueEntry>>>,
    pub key_index: Arc<HashIndex>,
    pub btree_index: Arc<BTreeIndex>,
    pub cache: Option<Arc<LRUCache>>,
}

impl KeyValueTable {
    pub fn new(name: String) -> Self {
        Self {
            name,
            data: Arc::new(RwLock::new(HashMap::new())),
            key_index: Arc::new(HashIndex::new()),
            btree_index: Arc::new(BTreeIndex::new()),
            cache: None,
        }
    }

    /// Создать таблицу с кэшем
    pub fn with_cache(name: String, cache_size: usize) -> Self {
        Self {
            name,
            data: Arc::new(RwLock::new(HashMap::new())),
            key_index: Arc::new(HashIndex::new()),
            btree_index: Arc::new(BTreeIndex::new()),
            cache: Some(Arc::new(LRUCache::new(cache_size))),
        }
    }

    /// Получить значение по ключу
    pub fn get(&self, key: &str) -> Result<Option<KeyValue>> {
        // Проверяем кэш
        if let Some(cache) = &self.cache {
            if let Some(cached_value) = tokio::runtime::Handle::try_current()
                .ok()
                .and_then(|handle| {
                    handle.block_on(async { cache.get(key).await })
                }) {
                return Ok(Some(cached_value));
            }
        }
        
        let data = self.data.read()
            .map_err(|_| KeyValueError::Storage("Failed to acquire read lock".to_string()))?;
        
        if let Some(entry) = data.get(key) {
            // Проверяем TTL
            if entry.is_expired() {
                return Err(KeyValueError::TTLExpired(key.to_string()));
            }
            let value = entry.value.clone();
            
            // Сохраняем в кэш
            if let Some(cache) = &self.cache {
                if let Ok(handle) = tokio::runtime::Handle::try_current() {
                    let cache = cache.clone();
                    let key = key.to_string();
                    let value_clone = value.clone();
                    handle.spawn(async move {
                        cache.set(key, value_clone).await;
                    });
                }
            }
            
            Ok(Some(value))
        } else {
            Ok(None)
        }
    }

    /// Установить значение
    pub fn set(&self, key: String, value: KeyValue) -> Result<()> {
        let mut data = self.data.write()
            .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
        
        let is_new = !data.contains_key(&key);
        let entry = KeyValueEntry::new(key.clone(), value.clone());
        data.insert(key.clone(), entry);
        
        // Обновляем индексы
        if is_new {
            self.key_index.insert(key.clone())?;
            self.btree_index.insert(key.clone())?;
        }
        
        // Обновляем кэш
        if let Some(cache) = &self.cache {
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                let cache = cache.clone();
                let key_clone = key.clone();
                handle.spawn(async move {
                    cache.set(key_clone, value).await;
                });
            }
        }
        
        Ok(())
    }

    /// Установить значение с TTL
    pub fn set_with_ttl(&self, key: String, value: KeyValue, ttl_seconds: u64) -> Result<()> {
        let mut data = self.data.write()
            .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
        
        let is_new = !data.contains_key(&key);
        let ttl = Utc::now() + chrono::Duration::seconds(ttl_seconds as i64);
        let entry = KeyValueEntry::new(key.clone(), value).with_ttl(ttl);
        data.insert(key.clone(), entry);
        
        // Обновляем индексы
        if is_new {
            self.key_index.insert(key.clone())?;
            self.btree_index.insert(key)?;
        }
        
        Ok(())
    }

    /// Удалить значение
    pub fn delete(&self, key: &str) -> Result<bool> {
        let mut data = self.data.write()
            .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
        
        let removed = data.remove(key).is_some();
        
        // Обновляем индексы
        if removed {
            self.key_index.remove(key)?;
            self.btree_index.remove(key)?;
        }
        
        // Удаляем из кэша
        if let Some(cache) = &self.cache {
            if let Ok(handle) = tokio::runtime::Handle::try_current() {
                let cache = cache.clone();
                let key = key.to_string();
                handle.spawn(async move {
                    cache.remove(&key).await;
                });
            }
        }
        
        Ok(removed)
    }

    /// Проверить существование ключа
    pub fn exists(&self, key: &str) -> Result<bool> {
        let data = self.data.read()
            .map_err(|_| KeyValueError::Storage("Failed to acquire read lock".to_string()))?;
        
        if let Some(entry) = data.get(key) {
            if entry.is_expired() {
                return Ok(false);
            }
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Получить все ключи
    pub fn keys(&self) -> Result<Vec<String>> {
        // Используем индекс для быстрого получения ключей
        let index_keys = self.key_index.keys()?;
        let data = self.data.read()
            .map_err(|_| KeyValueError::Storage("Failed to acquire read lock".to_string()))?;
        
        // Фильтруем истёкшие ключи
        let keys: Vec<String> = index_keys.into_iter()
            .filter(|key| {
                data.get(key)
                    .map(|entry| !entry.is_expired())
                    .unwrap_or(false)
            })
            .collect();
        
        Ok(keys)
    }

    /// Получить все пары ключ-значение
    pub fn get_all(&self) -> Result<Vec<(String, KeyValue)>> {
        let data = self.data.read()
            .map_err(|_| KeyValueError::Storage("Failed to acquire read lock".to_string()))?;
        
        let items: Vec<(String, KeyValue)> = data.iter()
            .filter(|(_, entry)| !entry.is_expired())
            .map(|(key, entry)| (key.clone(), entry.value.clone()))
            .collect();
        
        Ok(items)
    }

    /// Количество записей
    pub fn len(&self) -> Result<usize> {
        let data = self.data.read()
            .map_err(|_| KeyValueError::Storage("Failed to acquire read lock".to_string()))?;
        
        Ok(data.iter().filter(|(_, entry)| !entry.is_expired()).count())
    }

    pub fn is_empty(&self) -> Result<bool> {
        Ok(self.len()? == 0)
    }

    /// Очистить истёкшие записи
    pub fn cleanup_expired(&self) -> Result<usize> {
        let mut data = self.data.write()
            .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
        
        let initial_len = data.len();
        data.retain(|_, entry| !entry.is_expired());
        let removed = initial_len - data.len();
        
        Ok(removed)
    }

    /// Пакетная вставка
    pub fn batch_set(&self, items: Vec<(String, KeyValue)>) -> Result<()> {
        let mut data = self.data.write()
            .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
        
        let mut new_keys = Vec::new();
        
        for (key, value) in items {
            let is_new = !data.contains_key(&key);
            let entry = KeyValueEntry::new(key.clone(), value);
            data.insert(key.clone(), entry);
            
            if is_new {
                new_keys.push(key);
            }
        }
        
        // Обновляем индексы для новых ключей
        for key in new_keys {
            self.key_index.insert(key.clone())?;
            self.btree_index.insert(key)?;
        }
        
        Ok(())
    }

    /// Получить ключи в диапазоне
    pub fn range(&self, start: Option<&str>, end: Option<&str>) -> Result<Vec<String>> {
        let index_keys = self.btree_index.range(start, end)?;
        let data = self.data.read()
            .map_err(|_| KeyValueError::Storage("Failed to acquire read lock".to_string()))?;
        
        // Фильтруем истёкшие ключи
        let keys: Vec<String> = index_keys.into_iter()
            .filter(|key| {
                data.get(key)
                    .map(|entry| !entry.is_expired())
                    .unwrap_or(false)
            })
            .collect();
        
        Ok(keys)
    }

    /// Получить ключи больше или равные заданному
    pub fn range_from(&self, start: &str) -> Result<Vec<String>> {
        self.range(Some(start), None)
    }

    /// Получить ключи меньше или равные заданному
    pub fn range_to(&self, end: &str) -> Result<Vec<String>> {
        self.range(None, Some(end))
    }

    /// Пакетное получение
    pub fn batch_get(&self, keys: Vec<String>) -> Result<HashMap<String, Option<KeyValue>>> {
        let data = self.data.read()
            .map_err(|_| KeyValueError::Storage("Failed to acquire read lock".to_string()))?;
        
        let mut result = HashMap::new();
        for key in keys {
            if let Some(entry) = data.get(&key) {
                if entry.is_expired() {
                    result.insert(key, None);
                } else {
                    result.insert(key.clone(), Some(entry.value.clone()));
                }
            } else {
                result.insert(key, None);
            }
        }
        
        Ok(result)
    }

    /// Пакетное удаление
    pub fn batch_delete(&self, keys: Vec<String>) -> Result<usize> {
        let mut data = self.data.write()
            .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
        
        let mut deleted_count = 0;
        let mut keys_to_remove = Vec::new();
        
        // Собираем ключи для удаления
        for key in keys {
            if data.contains_key(&key) {
                keys_to_remove.push(key);
            }
        }
        
        // Удаляем ключи из данных
        for key in &keys_to_remove {
            data.remove(key);
            deleted_count += 1;
        }
        
        // Обновляем индексы
        for key in keys_to_remove {
            let _ = self.key_index.remove(&key);
            let _ = self.btree_index.remove(&key);
            
            // Удаляем из кэша
            if let Some(cache) = &self.cache {
                if let Ok(handle) = tokio::runtime::Handle::try_current() {
                    let cache = cache.clone();
                    let key_clone = key.clone();
                    handle.spawn(async move {
                        cache.remove(&key_clone).await;
                    });
                }
            }
        }
        
        Ok(deleted_count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_table_set_get() {
        let table = KeyValueTable::new("test".to_string());
        table.set("key1".to_string(), KeyValue::String("value1".to_string())).unwrap();
        
        let value = table.get("key1").unwrap().unwrap();
        assert_eq!(value, KeyValue::String("value1".to_string()));
    }

    #[test]
    fn test_table_delete() {
        let table = KeyValueTable::new("test".to_string());
        table.set("key1".to_string(), KeyValue::String("value1".to_string())).unwrap();
        
        assert!(table.delete("key1").unwrap());
        assert!(table.get("key1").unwrap().is_none());
    }

    #[test]
    fn test_table_ttl() {
        let table = KeyValueTable::new("test".to_string());
        table.set_with_ttl("key1".to_string(), KeyValue::String("value1".to_string()), 1).unwrap();
        
        assert!(table.get("key1").unwrap().is_some());
        std::thread::sleep(std::time::Duration::from_secs(2));
        assert!(table.get("key1").is_err() || table.get("key1").unwrap().is_none());
    }

    #[test]
    fn test_table_range_after_set() {
        let table = KeyValueTable::new("test".to_string());
        for key in ["key1", "key2", "key3", "key4"] {
            table
                .set(key.to_string(), KeyValue::String(key.to_string()))
                .unwrap();
        }

        let keys = table.range(Some("key2"), None).unwrap();
        assert_eq!(keys, vec!["key2", "key3", "key4"]);

        let keys = table
            .range(Some("key2"), Some("key3"))
            .unwrap()
            .into_iter()
            .filter(|k| k.as_str() > "key2")
            .collect::<Vec<_>>();
        assert_eq!(keys, vec!["key3"]);
    }

    #[test]
    fn test_batch_delete() {
        let table = KeyValueTable::new("test".to_string());
        
        // Добавляем несколько ключей
        table.set("key1".to_string(), KeyValue::String("value1".to_string())).unwrap();
        table.set("key2".to_string(), KeyValue::String("value2".to_string())).unwrap();
        table.set("key3".to_string(), KeyValue::String("value3".to_string())).unwrap();
        
        // Проверяем, что ключи существуют
        assert!(table.get("key1").unwrap().is_some());
        assert!(table.get("key2").unwrap().is_some());
        assert!(table.get("key3").unwrap().is_some());
        
        // Удаляем несколько ключей
        let deleted = table.batch_delete(vec!["key1".to_string(), "key2".to_string(), "key4".to_string()]).unwrap();
        assert_eq!(deleted, 2); // key1 и key2 удалены, key4 не существовал
        
        // Проверяем, что ключи удалены
        assert!(table.get("key1").unwrap().is_none());
        assert!(table.get("key2").unwrap().is_none());
        assert!(table.get("key3").unwrap().is_some()); // key3 должен остаться
    }
}

