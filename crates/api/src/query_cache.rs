//! Кэширование результатов запросов для StalkDB
//! Реализация LRU и LFU стратегий кэширования

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::collections::hash_map::DefaultHasher;
use std::sync::Arc;
use tokio::sync::RwLock;
use std::time::{SystemTime, UNIX_EPOCH};
use serde::{Serialize, Deserialize};

use crate::router::QueryResult;

/// Стратегия кэширования
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CacheStrategy {
    /// Least Recently Used - удаляет наименее недавно использованные записи
    LRU,
    /// Least Frequently Used - удаляет наименее часто используемые записи
    LFU,
}

/// Запись в кэше
#[derive(Debug, Clone)]
struct CacheEntry {
    /// Результат запроса
    result: QueryResult,
    /// Время создания записи
    created_at: u64,
    /// Время последнего доступа
    last_accessed: u64,
    /// Количество обращений
    access_count: u64,
    /// TTL в секундах (0 = без ограничений)
    ttl: u64,
}

impl CacheEntry {
    /// Проверить, истёк ли TTL
    fn is_expired(&self, now: u64) -> bool {
        if self.ttl == 0 {
            return false;
        }
        now - self.created_at > self.ttl
    }

    /// Обновить время последнего доступа
    fn touch(&mut self, now: u64) {
        self.last_accessed = now;
        self.access_count += 1;
    }
}

/// Кэш результатов запросов
pub struct QueryCache {
    /// Хранилище кэша (query_hash -> CacheEntry)
    cache: Arc<RwLock<HashMap<u64, CacheEntry>>>,
    /// Максимальный размер кэша
    max_size: usize,
    /// Стратегия кэширования
    strategy: CacheStrategy,
    /// TTL по умолчанию (в секундах, 0 = без ограничений)
    default_ttl: u64,
    /// Включено ли кэширование
    enabled: bool,
}

impl QueryCache {
    /// Создать новый кэш
    pub fn new(max_size: usize, strategy: CacheStrategy) -> Self {
        Self {
            cache: Arc::new(RwLock::new(HashMap::new())),
            max_size,
            strategy,
            default_ttl: 3600, // 1 час по умолчанию
            enabled: true,
        }
    }

    /// Создать кэш с TTL
    pub fn with_ttl(max_size: usize, strategy: CacheStrategy, ttl: u64) -> Self {
        Self {
            cache: Arc::new(RwLock::new(HashMap::new())),
            max_size,
            strategy,
            default_ttl: ttl,
            enabled: true,
        }
    }

    /// Получить результат из кэша
    pub async fn get(&self, query: &str) -> Option<QueryResult> {
        if !self.enabled {
            return None;
        }

        let query_hash = self.hash_query(query);
        let now = Self::current_timestamp();

        let mut cache = self.cache.write().await;
        
        if let Some(entry) = cache.get_mut(&query_hash) {
            // Проверяем TTL
            if entry.is_expired(now) {
                cache.remove(&query_hash);
                return None;
            }

            // Обновляем статистику доступа
            entry.touch(now);
            return Some(entry.result.clone());
        }

        None
    }

    /// Сохранить результат в кэш
    pub async fn put(&self, query: &str, result: QueryResult) {
        self.put_with_ttl(query, result, self.default_ttl).await;
    }

    /// Сохранить результат в кэш с TTL
    pub async fn put_with_ttl(&self, query: &str, result: QueryResult, ttl: u64) {
        if !self.enabled {
            return;
        }

        let query_hash = self.hash_query(query);
        let now = Self::current_timestamp();

        let mut cache = self.cache.write().await;

        // Если кэш полон и новая запись не заменяет существующую, нужно освободить место
        if cache.len() >= self.max_size && !cache.contains_key(&query_hash) {
            // Удаляем самую старую запись (для LRU) или наименее используемую (для LFU)
            match self.strategy {
                CacheStrategy::LRU => {
                    // Для LRU используем комбинацию last_accessed и created_at
                    // Если last_accessed одинаковые, используем created_at
                    let mut entries: Vec<(u64, u64, u64)> = cache.iter()
                        .map(|(hash, entry)| (*hash, entry.last_accessed, entry.created_at))
                        .collect();
                    entries.sort_by(|a, b| {
                        // Сначала по last_accessed, затем по created_at
                        a.1.cmp(&b.1).then_with(|| a.2.cmp(&b.2))
                    });
                    
                    // Удаляем наименее недавно использованную запись (с наименьшим last_accessed)
                    if let Some((hash, _, _)) = entries.first() {
                        cache.remove(hash);
                    }
                }
                CacheStrategy::LFU => {
                    let mut entries: Vec<(u64, u64)> = cache.iter()
                        .map(|(hash, entry)| (*hash, entry.access_count))
                        .collect();
                    entries.sort_by_key(|(_, count)| *count);
                    
                    // Удаляем наименее часто используемую запись
                    if let Some((hash, _)) = entries.first() {
                        cache.remove(hash);
                    }
                }
            }
        }

        // Сохраняем новую запись (или обновляем существующую)
        cache.insert(query_hash, CacheEntry {
            result,
            created_at: now,
            last_accessed: now,
            access_count: 1,
            ttl,
        });
        
        // После вставки проверяем, что размер не превышает max_size
        // Если превышает, удаляем ещё одну запись (самую старую для LRU)
        while cache.len() > self.max_size {
            match self.strategy {
                CacheStrategy::LRU => {
                    // Для LRU используем комбинацию last_accessed и created_at
                    let mut entries: Vec<(u64, u64, u64)> = cache.iter()
                        .filter(|(h, _)| **h != query_hash) // Исключаем только что добавленную
                        .map(|(hash, entry)| (*hash, entry.last_accessed, entry.created_at))
                        .collect();
                    entries.sort_by(|a, b| {
                        // Сначала по last_accessed, затем по created_at
                        a.1.cmp(&b.1).then_with(|| a.2.cmp(&b.2))
                    });
                    
                    // Удаляем наименее недавно использованную запись
                    if let Some((hash, _, _)) = entries.first() {
                        cache.remove(hash);
                    } else {
                        break; // Не нашли запись для удаления
                    }
                }
                CacheStrategy::LFU => {
                    let mut entries: Vec<(u64, u64)> = cache.iter()
                        .filter(|(h, _)| **h != query_hash) // Исключаем только что добавленную
                        .map(|(hash, entry)| (*hash, entry.access_count))
                        .collect();
                    entries.sort_by_key(|(_, count)| *count);
                    
                    // Удаляем наименее часто используемую запись
                    if let Some((hash, _)) = entries.first() {
                        cache.remove(hash);
                    } else {
                        break; // Не нашли запись для удаления
                    }
                }
            }
        }
    }

    /// Удалить запись из кэша
    pub async fn remove(&self, query: &str) {
        let query_hash = self.hash_query(query);
        let mut cache = self.cache.write().await;
        cache.remove(&query_hash);
    }

    /// Очистить весь кэш
    pub async fn clear(&self) {
        let mut cache = self.cache.write().await;
        cache.clear();
    }

    /// Очистить истёкшие записи
    pub async fn cleanup_expired(&self) {
        let now = Self::current_timestamp();
        let mut cache = self.cache.write().await;
        cache.retain(|_, entry| !entry.is_expired(now));
    }

    /// Удалить записи согласно стратегии кэширования
    #[allow(dead_code)]
    async fn evict_entries(&self, cache: &mut HashMap<u64, CacheEntry>, now: u64) {
        // Сначала удаляем истёкшие записи
        cache.retain(|_, entry| !entry.is_expired(now));

        // Если всё ещё слишком много, удаляем согласно стратегии
        if cache.len() >= self.max_size {
            let target_size = self.max_size * 9 / 10; // Оставляем 90%
            let to_remove = cache.len() - target_size;

            match self.strategy {
                CacheStrategy::LRU => {
                    // Удаляем наименее недавно использованные
                    let mut entries: Vec<(u64, u64)> = cache.iter()
                        .map(|(hash, entry)| (*hash, entry.last_accessed))
                        .collect();
                    entries.sort_by_key(|(_, timestamp)| *timestamp);
                    
                    for (hash, _) in entries.iter().take(to_remove) {
                        cache.remove(hash);
                    }
                }
                CacheStrategy::LFU => {
                    // Удаляем наименее часто используемые
                    let mut entries: Vec<(u64, u64)> = cache.iter()
                        .map(|(hash, entry)| (*hash, entry.access_count))
                        .collect();
                    entries.sort_by_key(|(_, count)| *count);
                    
                    for (hash, _) in entries.iter().take(to_remove) {
                        cache.remove(hash);
                    }
                }
            }
        }
    }

    /// Вычислить хэш запроса
    fn hash_query(&self, query: &str) -> u64 {
        let mut hasher = DefaultHasher::new();
        query.hash(&mut hasher);
        hasher.finish()
    }

    /// Получить текущий timestamp (миллисекунды с эпохи)
    fn current_timestamp() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64
    }

    /// Получить статистику кэша
    pub async fn get_stats(&self) -> CacheStats {
        let cache = self.cache.read().await;
        let now = Self::current_timestamp();
        
        let mut total_entries = 0;
        let mut valid_entries = 0;
        let mut expired_entries = 0;
        let mut total_access_count = 0;

        for entry in cache.values() {
            total_entries += 1;
            if entry.is_expired(now) {
                expired_entries += 1;
            } else {
                valid_entries += 1;
            }
            total_access_count += entry.access_count;
        }

        CacheStats {
            total_entries,
            valid_entries,
            expired_entries,
            max_size: self.max_size,
            strategy: self.strategy,
            default_ttl: self.default_ttl,
            enabled: self.enabled,
            total_access_count,
        }
    }

    /// Включить кэширование
    pub fn enable(&mut self) {
        self.enabled = true;
    }

    /// Выключить кэширование
    pub fn disable(&mut self) {
        self.enabled = false;
    }

    /// Проверить, включено ли кэширование
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Установить максимальный размер кэша
    pub fn set_max_size(&mut self, max_size: usize) {
        self.max_size = max_size;
    }

    /// Установить стратегию кэширования
    pub fn set_strategy(&mut self, strategy: CacheStrategy) {
        self.strategy = strategy;
    }

    /// Установить TTL по умолчанию
    pub fn set_default_ttl(&mut self, ttl: u64) {
        self.default_ttl = ttl;
    }
}

/// Статистика кэша
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheStats {
    /// Общее количество записей
    pub total_entries: usize,
    /// Количество валидных записей
    pub valid_entries: usize,
    /// Количество истёкших записей
    pub expired_entries: usize,
    /// Максимальный размер кэша
    pub max_size: usize,
    /// Стратегия кэширования
    pub strategy: CacheStrategy,
    /// TTL по умолчанию
    pub default_ttl: u64,
    /// Включено ли кэширование
    pub enabled: bool,
    /// Общее количество обращений
    pub total_access_count: u64,
}

impl Default for QueryCache {
    fn default() -> Self {
        Self::new(1000, CacheStrategy::LRU)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;
    use std::time::Duration;

    fn create_test_result() -> QueryResult {
        QueryResult {
            rows: vec![vec![Value::String("test".to_string())]],
            columns: vec!["test".to_string()],
        }
    }

    #[tokio::test]
    async fn test_cache_creation() {
        let cache = QueryCache::new(100, CacheStrategy::LRU);
        assert!(cache.is_enabled());
        assert_eq!(cache.max_size, 100);
    }

    #[tokio::test]
    async fn test_cache_put_get() {
        let cache = QueryCache::new(100, CacheStrategy::LRU);
        let result = create_test_result();
        
        cache.put("SELECT * FROM test", result.clone()).await;
        
        let cached = cache.get("SELECT * FROM test").await;
        assert!(cached.is_some());
        assert_eq!(cached.unwrap().rows, result.rows);
    }

    #[tokio::test]
    async fn test_cache_miss() {
        let cache = QueryCache::new(100, CacheStrategy::LRU);
        
        let cached = cache.get("SELECT * FROM nonexistent").await;
        assert!(cached.is_none());
    }

    #[tokio::test]
    async fn test_cache_expiration() {
        let cache = QueryCache::with_ttl(100, CacheStrategy::LRU, 1); // 1 секунда TTL
        let result = create_test_result();
        
        cache.put("SELECT * FROM test", result).await;
        
        // Проверяем сразу
        assert!(cache.get("SELECT * FROM test").await.is_some());
        
        // Ждём истечения TTL
        tokio::time::sleep(Duration::from_secs(2)).await;
        
        // Очищаем истёкшие записи
        cache.cleanup_expired().await;
        
        // Проверяем, что запись удалена
        assert!(cache.get("SELECT * FROM test").await.is_none());
    }

    #[tokio::test]
    async fn test_cache_clear() {
        let cache = QueryCache::new(100, CacheStrategy::LRU);
        let result = create_test_result();
        
        cache.put("SELECT * FROM test1", result.clone()).await;
        cache.put("SELECT * FROM test2", result).await;
        
        cache.clear().await;
        
        assert!(cache.get("SELECT * FROM test1").await.is_none());
        assert!(cache.get("SELECT * FROM test2").await.is_none());
    }

    #[tokio::test]
    async fn test_cache_lru_eviction() {
        let cache = QueryCache::new(2, CacheStrategy::LRU);
        let result = create_test_result();
        
        cache.put("query1", result.clone()).await;
        // Небольшая задержка для гарантии разных timestamps
        tokio::time::sleep(tokio::time::Duration::from_millis(10)).await;
        cache.put("query2", result.clone()).await;
        // Небольшая задержка для гарантии разных timestamps
        tokio::time::sleep(tokio::time::Duration::from_millis(10)).await;
        cache.put("query3", result).await; // Должен вытеснить query1
        
        // query1 должен быть удалён (самая старая)
        assert!(cache.get("query1").await.is_none(), "query1 should be evicted");
        // query2 и query3 должны остаться
        assert!(cache.get("query2").await.is_some(), "query2 should remain");
        assert!(cache.get("query3").await.is_some(), "query3 should remain");
    }

    #[tokio::test]
    async fn test_cache_disable() {
        let mut cache = QueryCache::new(100, CacheStrategy::LRU);
        let result = create_test_result();
        
        cache.put("SELECT * FROM test", result.clone()).await;
        cache.disable();
        
        // Кэш должен быть пустым после отключения
        assert!(cache.get("SELECT * FROM test").await.is_none());
        
        // Новые записи не должны сохраняться
        cache.put("SELECT * FROM test2", result).await;
        assert!(cache.get("SELECT * FROM test2").await.is_none());
    }

    #[tokio::test]
    async fn test_cache_stats() {
        let cache = QueryCache::new(100, CacheStrategy::LRU);
        let result = create_test_result();
        
        cache.put("query1", result.clone()).await;
        cache.put("query2", result).await;
        
        let stats = cache.get_stats().await;
        assert_eq!(stats.total_entries, 2);
        assert_eq!(stats.valid_entries, 2);
        assert_eq!(stats.max_size, 100);
    }
}

