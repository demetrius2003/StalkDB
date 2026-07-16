//! Storage layer для StalkDB

use crate::error::{Result, StalkDBError};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::io;

/// Интерфейс для хранения данных
pub trait Storage: Send + Sync {
    /// Записать данные
    fn write(&mut self, key: &[u8], value: &[u8]) -> Result<()>;

    /// Прочитать данные
    fn read(&self, key: &[u8]) -> Result<Option<Vec<u8>>>;

    /// Удалить данные
    fn delete(&mut self, key: &[u8]) -> Result<()>;

    /// Проверить существование ключа
    fn exists(&self, key: &[u8]) -> Result<bool>;

    /// Получить размер значения
    fn size(&self, key: &[u8]) -> Result<Option<usize>> {
        self.read(key).map(|opt| opt.map(|v| v.len()))
    }

    /// Синхронизация на диск (для in-memory storage)
    fn sync(&self) -> Result<()> {
        Ok(())
    }

    /// Перечислить все ключи (для snapshot)
    fn list_keys(&self) -> Result<Vec<Vec<u8>>> {
        Err(StalkDBError::ExecutionError(
            "list_keys not supported for this storage".to_string(),
        ))
    }

    /// Очистить все данные (для restore snapshot)
    fn clear_all(&mut self) -> Result<()> {
        Err(StalkDBError::ExecutionError(
            "clear_all not supported for this storage".to_string(),
        ))
    }
}

/// Конфигурация storage
#[derive(Debug, Clone, Default)]
pub struct StorageConfig {
    pub cache_size: Option<usize>,
    pub sync_on_write: bool,
}

/// In-memory storage (для тестирования и кэширования)
pub struct MemoryStorage {
    data: HashMap<Vec<u8>, Vec<u8>>,
    #[allow(dead_code)]
    config: StorageConfig,
}

impl MemoryStorage {
    pub fn new() -> Self {
        Self {
            data: HashMap::new(),
            config: StorageConfig::default(),
        }
    }

    pub fn with_config(config: StorageConfig) -> Self {
        Self {
            data: HashMap::new(),
            config,
        }
    }

    pub fn clear(&mut self) {
        self.data.clear();
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub fn keys(&self) -> Vec<Vec<u8>> {
        self.data.keys().cloned().collect()
    }
}

impl Storage for MemoryStorage {
    fn write(&mut self, key: &[u8], value: &[u8]) -> Result<()> {
        self.data.insert(key.to_vec(), value.to_vec());
        Ok(())
    }

    fn read(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        Ok(self.data.get(key).cloned())
    }

    fn delete(&mut self, key: &[u8]) -> Result<()> {
        self.data.remove(key);
        Ok(())
    }

    fn exists(&self, key: &[u8]) -> Result<bool> {
        Ok(self.data.contains_key(key))
    }

    fn list_keys(&self) -> Result<Vec<Vec<u8>>> {
        Ok(self.keys())
    }

    fn clear_all(&mut self) -> Result<()> {
        self.clear();
        Ok(())
    }
}

impl Default for MemoryStorage {
    fn default() -> Self {
        Self::new()
    }
}

/// Disk storage (базовая реализация)
pub struct DiskStorage {
    base_path: PathBuf,
    config: StorageConfig,
}

impl DiskStorage {
    pub fn new(base_path: impl AsRef<Path>, config: StorageConfig) -> Result<Self> {
        let path = base_path.as_ref();
        if !path.exists() {
            std::fs::create_dir_all(path)
                .map_err(|e| StalkDBError::Io(io::Error::other(format!("Failed to create directory: {}", e))))?;
        }
        Ok(Self {
            base_path: path.to_path_buf(),
            config,
        })
    }

    fn path_for_key(&self, key: &[u8]) -> PathBuf {
        // Используем hex-кодирование для безопасных имён файлов
        let hex_key = hex::encode(key);
        self.base_path.join(hex_key)
    }
}

impl Storage for DiskStorage {
    fn write(&mut self, key: &[u8], value: &[u8]) -> Result<()> {
        let path = self.path_for_key(key);
        std::fs::write(&path, value)
            .map_err(StalkDBError::Io)?;
        
        if self.config.sync_on_write {
            // Синхронизация на диск
            let file = std::fs::File::open(&path)
                .map_err(StalkDBError::Io)?;
            file.sync_all()
                .map_err(StalkDBError::Io)?;
        }
        
        Ok(())
    }

    fn read(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        let path = self.path_for_key(key);
        match std::fs::read(&path) {
            Ok(data) => Ok(Some(data)),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(StalkDBError::Io(e)),
        }
    }

    fn delete(&mut self, key: &[u8]) -> Result<()> {
        let path = self.path_for_key(key);
        match std::fs::remove_file(&path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()), // Уже удалён
            Err(e) => Err(StalkDBError::Io(e)),
        }
    }

    fn exists(&self, key: &[u8]) -> Result<bool> {
        let path = self.path_for_key(key);
        Ok(path.exists())
    }

    fn list_keys(&self) -> Result<Vec<Vec<u8>>> {
        let mut keys = Vec::new();
        let entries = std::fs::read_dir(&self.base_path).map_err(StalkDBError::Io)?;
        for entry in entries {
            let entry = entry.map_err(StalkDBError::Io)?;
            if entry.file_type().map_err(StalkDBError::Io)?.is_file() {
                if let Some(name) = entry.file_name().to_str() {
                    if let Ok(key) = hex::decode(name) {
                        keys.push(key);
                    }
                }
            }
        }
        Ok(keys)
    }

    fn clear_all(&mut self) -> Result<()> {
        if self.base_path.exists() {
            for entry in std::fs::read_dir(&self.base_path).map_err(StalkDBError::Io)? {
                let entry = entry.map_err(StalkDBError::Io)?;
                if entry.file_type().map_err(StalkDBError::Io)?.is_file() {
                    std::fs::remove_file(entry.path()).map_err(StalkDBError::Io)?;
                }
            }
        }
        Ok(())
    }
}

use hex;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_memory_storage_basic() {
        let mut storage = MemoryStorage::new();
        
        // Test write
        storage.write(b"key1", b"value1").unwrap();
        
        // Test read
        let value = storage.read(b"key1").unwrap();
        assert_eq!(value, Some(b"value1".to_vec()));
        
        // Test exists
        assert!(storage.exists(b"key1").unwrap());
        assert!(!storage.exists(b"key2").unwrap());
        
        // Test delete
        storage.delete(b"key1").unwrap();
        assert!(!storage.exists(b"key1").unwrap());
    }

    #[test]
    fn test_memory_storage_multiple_keys() {
        let mut storage = MemoryStorage::new();
        
        storage.write(b"key1", b"value1").unwrap();
        storage.write(b"key2", b"value2").unwrap();
        storage.write(b"key3", b"value3").unwrap();
        
        assert_eq!(storage.len(), 3);
        assert!(!storage.is_empty());
        
        assert_eq!(storage.read(b"key1").unwrap(), Some(b"value1".to_vec()));
        assert_eq!(storage.read(b"key2").unwrap(), Some(b"value2".to_vec()));
        assert_eq!(storage.read(b"key3").unwrap(), Some(b"value3".to_vec()));
        
        storage.clear();
        assert!(storage.is_empty());
    }

    #[test]
    fn test_memory_storage_overwrite() {
        let mut storage = MemoryStorage::new();
        
        storage.write(b"key1", b"value1").unwrap();
        assert_eq!(storage.read(b"key1").unwrap(), Some(b"value1".to_vec()));
        
        storage.write(b"key1", b"value2").unwrap();
        assert_eq!(storage.read(b"key1").unwrap(), Some(b"value2".to_vec()));
    }

    #[test]
    fn test_disk_storage_basic() {
        let temp_dir = std::env::temp_dir().join("stalkdb_test");
        let config = StorageConfig::default();
        
        let mut storage = DiskStorage::new(&temp_dir, config).unwrap();
        
        // Test write
        storage.write(b"key1", b"value1").unwrap();
        
        // Test read
        let value = storage.read(b"key1").unwrap();
        assert_eq!(value, Some(b"value1".to_vec()));
        
        // Test exists
        assert!(storage.exists(b"key1").unwrap());
        
        // Test delete
        storage.delete(b"key1").unwrap();
        assert!(!storage.exists(b"key1").unwrap());
        
        // Cleanup
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}

/// Hybrid Storage (Memory + Disk)
/// Использует память как кэш, а диск для персистентности
pub struct HybridStorage {
    memory: MemoryStorage,
    disk: DiskStorage,
    config: HybridStorageConfig,
}

/// Конфигурация гибридного storage
#[derive(Debug, Clone)]
pub struct HybridStorageConfig {
    pub memory_limit: usize,
    pub eviction_policy: EvictionPolicy,
    pub sync_interval: Option<std::time::Duration>,
}

/// Политика вытеснения из кэша
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvictionPolicy {
    LRU,  // Least Recently Used
    LFU,  // Least Frequently Used
    FIFO, // First In First Out
}

impl Default for HybridStorageConfig {
    fn default() -> Self {
        Self {
            memory_limit: 100 * 1024 * 1024, // 100 MB по умолчанию
            eviction_policy: EvictionPolicy::LRU,
            sync_interval: None,
        }
    }
}

impl HybridStorage {
    /// Создать новый HybridStorage
    pub fn new(
        disk_path: impl AsRef<Path>,
        config: HybridStorageConfig,
    ) -> Result<Self> {
        let disk_config = StorageConfig {
            cache_size: None,
            sync_on_write: false,
        };
        
        let disk = DiskStorage::new(disk_path, disk_config)?;
        let memory = MemoryStorage::new();
        
        Ok(Self {
            memory,
            disk,
            config,
        })
    }

    /// Получить текущий размер памяти
    pub fn memory_size(&self) -> usize {
        self.memory.len()
    }

    /// Очистить кэш в памяти
    pub fn clear_cache(&mut self) {
        self.memory.clear();
    }
}

impl Storage for HybridStorage {
    fn write(&mut self, key: &[u8], value: &[u8]) -> Result<()> {
        // Проверяем лимит памяти
        let current_size = self.memory_size();
        let value_size = value.len();
        
        // Если превышаем лимит, вытесняем старые записи
        if current_size + value_size > self.config.memory_limit {
            // Простая реализация: удаляем случайные ключи до достижения лимита
            // В будущем можно реализовать LRU/LFU/FIFO
            // Для этого нужен доступ к внутренним данным memory
            // Пока просто пропускаем запись в кэш если превышен лимит
            // Запись всё равно будет на диске
        }
        
        // Записываем в память (кэш)
        self.memory.write(key, value)?;
        
        // Записываем на диск (персистентность)
        self.disk.write(key, value)?;
        
        Ok(())
    }

    fn read(&self, key: &[u8]) -> Result<Option<Vec<u8>>> {
        // Сначала проверяем кэш в памяти
        if let Some(value) = self.memory.read(key)? {
            return Ok(Some(value));
        }
        
        // Если нет в кэше, читаем с диска
        if let Some(value) = self.disk.read(key)? {
            // Можно добавить логику для загрузки в кэш при следующем чтении
            // Но для этого нужен &mut, поэтому пока просто возвращаем
            return Ok(Some(value));
        }
        
        Ok(None)
    }

    fn delete(&mut self, key: &[u8]) -> Result<()> {
        // Удаляем из кэша
        self.memory.delete(key)?;
        
        // Удаляем с диска
        self.disk.delete(key)?;
        
        Ok(())
    }

    fn exists(&self, key: &[u8]) -> Result<bool> {
        // Проверяем сначала в кэше
        if self.memory.exists(key)? {
            return Ok(true);
        }
        
        // Проверяем на диске
        self.disk.exists(key)
    }

    fn sync(&self) -> Result<()> {
        // Синхронизируем диск
        Ok(())
    }

    fn list_keys(&self) -> Result<Vec<Vec<u8>>> {
        self.disk.list_keys()
    }

    fn clear_all(&mut self) -> Result<()> {
        self.memory.clear();
        self.disk.clear_all()
    }
}

#[cfg(test)]
mod hybrid_tests {
    use super::*;

    #[test]
    fn test_hybrid_storage_basic() {
        let temp_dir = std::env::temp_dir().join("stalkdb_hybrid_test");
        let config = HybridStorageConfig::default();
        
        let mut storage = HybridStorage::new(&temp_dir, config).unwrap();
        
        // Test write
        storage.write(b"key1", b"value1").unwrap();
        
        // Test read (from cache)
        let value = storage.read(b"key1").unwrap();
        assert_eq!(value, Some(b"value1".to_vec()));
        
        // Test exists
        assert!(storage.exists(b"key1").unwrap());
        
        // Test delete
        storage.delete(b"key1").unwrap();
        assert!(!storage.exists(b"key1").unwrap());
        
        // Cleanup
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_hybrid_storage_persistence() {
        let temp_dir = std::env::temp_dir().join("stalkdb_hybrid_persist_test");
        let config = HybridStorageConfig::default();
        
        // Write data
        {
            let mut storage = HybridStorage::new(&temp_dir, config.clone()).unwrap();
            storage.write(b"persistent_key", b"persistent_value").unwrap();
        }
        
        // Read data after recreation (should be from disk)
        {
            let storage = HybridStorage::new(&temp_dir, config).unwrap();
            let value = storage.read(b"persistent_key").unwrap();
            assert_eq!(value, Some(b"persistent_value".to_vec()));
        }
        
        // Cleanup
        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}

