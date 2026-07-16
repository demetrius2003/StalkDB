//! LRU кэш для Key-Value движка

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use tokio::sync::RwLock;
use std::time::{SystemTime, Duration};

use crate::value::KeyValue;

/// Элемент кэша
#[derive(Debug, Clone)]
struct CacheEntry {
    value: KeyValue,
    last_accessed: SystemTime,
    access_count: u64,
}

/// LRU кэш для Key-Value операций
pub struct LRUCache {
    cache: Arc<RwLock<HashMap<String, CacheEntry>>>,
    max_size: usize,
    ttl: Option<Duration>,
    hits: AtomicU64,
    misses: AtomicU64,
}

impl LRUCache {
    /// Создать новый LRU кэш
    pub fn new(max_size: usize) -> Self {
        Self {
            cache: Arc::new(RwLock::new(HashMap::new())),
            max_size,
            ttl: None,
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
        }
    }

    /// Создать новый LRU кэш с TTL
    pub fn with_ttl(max_size: usize, ttl: Duration) -> Self {
        Self {
            cache: Arc::new(RwLock::new(HashMap::new())),
            max_size,
            ttl: Some(ttl),
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
        }
    }

    /// Получить значение из кэша
    pub async fn get(&self, key: &str) -> Option<KeyValue> {
        let mut cache = self.cache.write().await;
        
        if let Some(entry) = cache.get_mut(key) {
            // Проверка TTL
            if let Some(ttl) = self.ttl {
                if entry.last_accessed.elapsed().unwrap_or(Duration::from_secs(0)) > ttl {
                    cache.remove(key);
                    self.misses.fetch_add(1, Ordering::Relaxed);
                    return None;
                }
            }

            entry.last_accessed = SystemTime::now();
            entry.access_count += 1;
            self.hits.fetch_add(1, Ordering::Relaxed);

            Some(entry.value.clone())
        } else {
            self.misses.fetch_add(1, Ordering::Relaxed);
            None
        }
    }

    /// Установить значение в кэш
    pub async fn set(&self, key: String, value: KeyValue) {
        let mut cache = self.cache.write().await;
        
        // Если кэш переполнен, удаляем наименее используемый элемент
        if cache.len() >= self.max_size && !cache.contains_key(&key) {
            self.evict_lru(&mut cache).await;
        }
        
        let entry = CacheEntry {
            value,
            last_accessed: SystemTime::now(),
            access_count: 1,
        };
        
        cache.insert(key, entry);
    }

    /// Удалить значение из кэша
    pub async fn remove(&self, key: &str) -> bool {
        let mut cache = self.cache.write().await;
        cache.remove(key).is_some()
    }

    /// Очистить кэш
    pub async fn clear(&self) {
        let mut cache = self.cache.write().await;
        cache.clear();
    }

    /// Удалить наименее используемый элемент (LRU)
    async fn evict_lru(&self, cache: &mut HashMap<String, CacheEntry>) {
        if cache.is_empty() {
            return;
        }
        
        // Находим элемент с самым старым временем доступа (LRU = Least Recently Used)
        let mut lru_key: Option<String> = None;
        let mut oldest_time: Option<SystemTime> = None;
        
        for (key, entry) in cache.iter() {
            if oldest_time.is_none() || entry.last_accessed < oldest_time.unwrap() {
                oldest_time = Some(entry.last_accessed);
                lru_key = Some(key.clone());
            }
        }
        
        if let Some(key) = lru_key {
            cache.remove(&key);
        }
    }

    /// Получить статистику кэша
    pub async fn stats(&self) -> CacheStats {
        let cache = self.cache.read().await;
        
        let mut total_accesses = 0u64;
        let mut oldest_entry: Option<SystemTime> = None;
        let mut newest_entry: Option<SystemTime> = None;
        
        for entry in cache.values() {
            total_accesses += entry.access_count;
            
            if oldest_entry.is_none() || entry.last_accessed < oldest_entry.unwrap() {
                oldest_entry = Some(entry.last_accessed);
            }
            
            if newest_entry.is_none() || entry.last_accessed > newest_entry.unwrap() {
                newest_entry = Some(entry.last_accessed);
            }
        }
        
        CacheStats {
            size: cache.len(),
            max_size: self.max_size,
            total_accesses,
            hit_rate: {
                let hits = self.hits.load(Ordering::Relaxed) as f64;
                let misses = self.misses.load(Ordering::Relaxed) as f64;
                let total = hits + misses;
                if total > 0.0 {
                    hits / total
                } else {
                    0.0
                }
            },
            oldest_entry,
            newest_entry,
        }
    }

    /// Очистить истёкшие записи (на основе TTL)
    pub async fn cleanup_expired(&self) -> usize {
        if self.ttl.is_none() {
            return 0;
        }
        
        let ttl = self.ttl.unwrap();
        let mut cache = self.cache.write().await;
        let now = SystemTime::now();
        let mut removed = 0;
        
        let keys_to_remove: Vec<String> = cache.iter()
            .filter(|(_, entry)| {
                now.duration_since(entry.last_accessed)
                    .unwrap_or(Duration::from_secs(0)) > ttl
            })
            .map(|(key, _)| key.clone())
            .collect();
        
        for key in keys_to_remove {
            cache.remove(&key);
            removed += 1;
        }
        
        removed
    }
}

/// Статистика кэша
#[derive(Debug, Clone)]
pub struct CacheStats {
    pub size: usize,
    pub max_size: usize,
    pub total_accesses: u64,
    pub hit_rate: f64,
    pub oldest_entry: Option<SystemTime>,
    pub newest_entry: Option<SystemTime>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::value::KeyValue;

    #[tokio::test]
    async fn test_lru_cache_basic() {
        let cache = LRUCache::new(3);
        
        // Добавляем элементы
        cache.set("key1".to_string(), KeyValue::String("value1".to_string())).await;
        cache.set("key2".to_string(), KeyValue::String("value2".to_string())).await;
        cache.set("key3".to_string(), KeyValue::String("value3".to_string())).await;
        
        // Получаем элементы
        assert_eq!(cache.get("key1").await, Some(KeyValue::String("value1".to_string())));
        assert_eq!(cache.get("key2").await, Some(KeyValue::String("value2".to_string())));
        assert_eq!(cache.get("key3").await, Some(KeyValue::String("value3".to_string())));
        
        // Добавляем ещё один элемент - должен вытеснить наименее используемый
        cache.set("key4".to_string(), KeyValue::String("value4".to_string())).await;
        
        // key1 должен быть удалён (был использован только один раз при добавлении)
        assert_eq!(cache.get("key1").await, None);
        assert_eq!(cache.get("key4").await, Some(KeyValue::String("value4".to_string())));
    }

    #[tokio::test]
    async fn test_lru_cache_ttl() {
        let cache = LRUCache::with_ttl(10, Duration::from_millis(100));
        
        cache.set("key1".to_string(), KeyValue::String("value1".to_string())).await;
        assert_eq!(cache.get("key1").await, Some(KeyValue::String("value1".to_string())));
        
        // Ждём истечения TTL
        tokio::time::sleep(Duration::from_millis(150)).await;
        
        // Элемент должен быть удалён
        assert_eq!(cache.get("key1").await, None);
    }

    #[tokio::test]
    async fn test_lru_cache_remove() {
        let cache = LRUCache::new(10);
        
        cache.set("key1".to_string(), KeyValue::String("value1".to_string())).await;
        assert_eq!(cache.get("key1").await, Some(KeyValue::String("value1".to_string())));
        
        cache.remove("key1").await;
        assert_eq!(cache.get("key1").await, None);
    }

    #[tokio::test]
    async fn test_lru_cache_clear() {
        let cache = LRUCache::new(10);
        
        cache.set("key1".to_string(), KeyValue::String("value1".to_string())).await;
        cache.set("key2".to_string(), KeyValue::String("value2".to_string())).await;
        
        cache.clear().await;
        
        assert_eq!(cache.get("key1").await, None);
        assert_eq!(cache.get("key2").await, None);
    }

    #[tokio::test]
    async fn test_lru_cache_stats() {
        let cache = LRUCache::new(10);
        
        cache.set("key1".to_string(), KeyValue::String("value1".to_string())).await;
        cache.set("key2".to_string(), KeyValue::String("value2".to_string())).await;
        
        let stats = cache.stats().await;
        assert_eq!(stats.size, 2);
        assert_eq!(stats.max_size, 10);
    }

    #[tokio::test]
    async fn test_lru_cache_hit_rate() {
        let cache = LRUCache::new(10);

        cache
            .set("key1".to_string(), KeyValue::String("value1".to_string()))
            .await;
        assert!(cache.get("key1").await.is_some());
        assert!(cache.get("key1").await.is_some());
        assert_eq!(cache.get("missing").await, None);

        let stats = cache.stats().await;
        assert!((stats.hit_rate - 2.0 / 3.0).abs() < f64::EPSILON);
    }

    #[tokio::test]
    async fn test_lru_cache_cleanup_expired() {
        let cache = LRUCache::with_ttl(10, Duration::from_millis(100));
        
        cache.set("key1".to_string(), KeyValue::String("value1".to_string())).await;
        cache.set("key2".to_string(), KeyValue::String("value2".to_string())).await;
        
        tokio::time::sleep(Duration::from_millis(150)).await;
        
        let removed = cache.cleanup_expired().await;
        assert_eq!(removed, 2);
        
        assert_eq!(cache.get("key1").await, None);
        assert_eq!(cache.get("key2").await, None);
    }
}

