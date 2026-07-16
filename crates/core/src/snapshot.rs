//! Snapshot и Checkpoint механизм для StalkDB

use crate::engine_snapshot::MultimodalSnapshotEnvelope;
use crate::error::{Result, StalkDBError};
use crate::engine_snapshot::ENGINES_SNAPSHOT_FILE;
use crate::storage::Storage;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Snapshot Manager - управляет снимками состояния
pub struct SnapshotManager {
    base_path: PathBuf,
    snapshots: Arc<RwLock<Vec<Snapshot>>>,
    config: SnapshotConfig,
}

/// Конфигурация Snapshot Manager
#[derive(Debug, Clone)]
pub struct SnapshotConfig {
    pub max_snapshots: usize,
    pub compression: CompressionType,
    pub incremental: bool,
}

impl Default for SnapshotConfig {
    fn default() -> Self {
        Self {
            max_snapshots: 10,
            compression: CompressionType::Zstd { level: 3 },
            incremental: false,
        }
    }
}

/// Тип сжатия
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CompressionType {
    None,
    Gzip,
    Zstd { level: i32 },
    Lz4,
}

/// Snapshot - снимок состояния базы данных
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Snapshot {
    pub id: u64,
    pub timestamp: DateTime<Utc>,
    pub sequence: u64,  // Последний WAL sequence
    pub data_path: PathBuf,
    pub metadata: SnapshotMetadata,
}

/// Метаданные snapshot
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotMetadata {
    pub tables: Vec<String>,
    pub size: u64,
    pub checksum: u64,
    pub compression: Option<CompressionType>,
}

/// Формат файла snapshot (JSON)
#[derive(Debug, Serialize, Deserialize)]
struct SnapshotDataFile {
    version: u32,
    entries: Vec<SnapshotKeyValue>,
}

#[derive(Debug, Serialize, Deserialize)]
struct SnapshotKeyValue {
    key: String,
    value: String,
}

const SNAPSHOT_FORMAT_VERSION: u32 = 1;

impl SnapshotManager {
    /// Создать новый Snapshot Manager
    pub fn new(path: impl AsRef<Path>, config: SnapshotConfig) -> Result<Self> {
        let base_path = path.as_ref().to_path_buf();
        
        // Создаём директорию если не существует
        std::fs::create_dir_all(&base_path)
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("Failed to create snapshot directory: {}", e)
            )))?;
        
        // Загружаем существующие snapshots
        let snapshots = Self::load_snapshots(&base_path)?;
        
        Ok(Self {
            base_path,
            snapshots: Arc::new(RwLock::new(snapshots)),
            config,
        })
    }

    /// Загрузить существующие snapshots
    fn load_snapshots(base_path: &Path) -> Result<Vec<Snapshot>> {
        let mut snapshots = Vec::new();
        
        // Читаем метаданные snapshots
        let metadata_file = base_path.join("snapshots.json");
        if metadata_file.exists() {
            let content = std::fs::read_to_string(&metadata_file)
                .map_err(StalkDBError::Io)?;
            snapshots = serde_json::from_str(&content)
                .map_err(|e| StalkDBError::Serialization(format!("Failed to parse snapshots: {}", e)))?;
        }
        
        Ok(snapshots)
    }

    /// Сохранить список snapshots
    fn save_snapshots(&self) -> Result<()> {
        let snapshots = self.snapshots.read()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("Snapshot lock error: {}", e)
            )))?;
        
        let metadata_file = self.base_path.join("snapshots.json");
        let content = serde_json::to_string_pretty(&*snapshots)
            .map_err(|e| StalkDBError::Serialization(format!("Failed to serialize snapshots: {}", e)))?;
        
        std::fs::write(&metadata_file, content)
            .map_err(StalkDBError::Io)?;
        
        Ok(())
    }

    /// Создать snapshot
    pub fn create(
        &mut self,
        storage: &dyn Storage,
        wal_sequence: u64,
        engines_data: Option<&[u8]>,
    ) -> Result<Snapshot> {
        // Генерируем ID для snapshot
        let snapshot_id = self.next_snapshot_id()?;
        
        // Создаём директорию для snapshot
        let snapshot_dir = self.base_path.join(format!("snapshot_{}", snapshot_id));
        std::fs::create_dir_all(&snapshot_dir)
            .map_err(StalkDBError::Io)?;
        
        // Создаём snapshot данных
        let data_path = snapshot_dir.join("data");
        self.create_snapshot_data(storage, &data_path)?;
        
        if let Some(engines) = engines_data {
            let engines_path = snapshot_dir.join(ENGINES_SNAPSHOT_FILE);
            std::fs::write(&engines_path, engines).map_err(StalkDBError::Io)?;
        }
        
        // Вычисляем метаданные
        let metadata = self.calculate_metadata(&data_path, engines_data)?;
        
        // Создаём snapshot объект
        let snapshot = Snapshot {
            id: snapshot_id,
            timestamp: Utc::now(),
            sequence: wal_sequence,
            data_path,
            metadata,
        };
        
        // Добавляем в список
        {
            let mut snapshots = self.snapshots.write()
                .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("Snapshot lock error: {}", e)
                )))?;
            
            snapshots.push(snapshot.clone());
            
            // Удаляем старые snapshots если превышен лимит
            if snapshots.len() > self.config.max_snapshots {
                let to_remove = snapshots.remove(0);
                self.delete_snapshot_files(&to_remove)?;
            }
        }
        
        // Сохраняем метаданные
        self.save_snapshots()?;
        
        Ok(snapshot)
    }

    /// Создать snapshot данных
    fn create_snapshot_data(&self, storage: &dyn Storage, path: &Path) -> Result<()> {
        let keys = storage.list_keys()?;
        let mut entries = Vec::with_capacity(keys.len());

        for key in keys {
            let value = storage
                .read(&key)?
                .ok_or_else(|| StalkDBError::DataCorruption("missing key during snapshot".into()))?;
            entries.push(SnapshotKeyValue {
                key: hex::encode(&key),
                value: hex::encode(&value),
            });
        }

        let snapshot_data = SnapshotDataFile {
            version: SNAPSHOT_FORMAT_VERSION,
            entries,
        };

        let json = serde_json::to_vec_pretty(&snapshot_data)
            .map_err(|e| StalkDBError::Serialization(format!("Failed to serialize snapshot: {}", e)))?;

        let mut file = OpenOptions::new()
            .create(true)
            .write(true)
            .truncate(true)
            .open(path)
            .map_err(StalkDBError::Io)?;

        file.write_all(&json).map_err(StalkDBError::Io)?;
        Ok(())
    }

    /// Вычислить метаданные snapshot
    fn calculate_metadata(
        &self,
        data_path: &Path,
        engines_data: Option<&[u8]>,
    ) -> Result<SnapshotMetadata> {
        let metadata = std::fs::metadata(data_path).map_err(StalkDBError::Io)?;

        let size = metadata.len();

        // Вычисляем простой checksum
        let checksum = self.calculate_checksum(data_path)?;

        Ok(SnapshotMetadata {
            tables: Self::collect_tables_from_engines(engines_data),
            size,
            checksum,
            compression: Some(self.config.compression),
        })
    }

    /// Собрать имена таблиц/индексов из `engines.json` payload.
    fn collect_tables_from_engines(engines_data: Option<&[u8]>) -> Vec<String> {
        let Some(data) = engines_data else {
            return Vec::new();
        };
        let Ok(envelope) = serde_json::from_slice::<MultimodalSnapshotEnvelope>(data) else {
            return Vec::new();
        };

        let mut tables = Vec::new();

        if let Some(relational) = &envelope.relational_json {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(relational) {
                if let Some(items) = value.get("tables").and_then(|t| t.as_array()) {
                    for item in items {
                        if let Some(name) = item
                            .get("schema")
                            .and_then(|s| s.get("name"))
                            .and_then(|n| n.as_str())
                        {
                            tables.push(name.to_string());
                        }
                    }
                }
            }
        }

        if let Some(keyvalue) = &envelope.keyvalue_json {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(keyvalue) {
                if let Some(map) = value.get("tables").and_then(|t| t.as_object()) {
                    for name in map.keys() {
                        tables.push(format!("kv:{name}"));
                    }
                }
            }
        }

        if let Some(fulltext) = &envelope.fulltext_json {
            if let Ok(value) = serde_json::from_str::<serde_json::Value>(fulltext) {
                if let Some(map) = value.get("indexes").and_then(|i| i.as_object()) {
                    for name in map.keys() {
                        tables.push(format!("fulltext:{name}"));
                    }
                }
            }
        }

        tables.sort();
        tables.dedup();
        tables
    }

    /// Вычислить checksum файла
    fn calculate_checksum(&self, path: &Path) -> Result<u64> {
        let content = std::fs::read(path)
            .map_err(StalkDBError::Io)?;
        
        // Простой checksum (в будущем можно использовать CRC32 или SHA256)
        let checksum = content.iter().map(|&b| b as u64).sum();
        Ok(checksum)
    }

    /// Получить следующий ID для snapshot
    fn next_snapshot_id(&self) -> Result<u64> {
        let snapshots = self.snapshots.read()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("Snapshot lock error: {}", e)
            )))?;
        
        let max_id = snapshots.iter()
            .map(|s| s.id)
            .max()
            .unwrap_or(0);
        
        Ok(max_id + 1)
    }

    /// Восстановить из snapshot. Возвращает payload движков (`engines.json`), если есть.
    pub fn restore(&self, snapshot_id: u64, storage: &mut dyn Storage) -> Result<Option<Vec<u8>>> {
        let snapshot = {
            let snapshots = self.snapshots.read()
                .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("Snapshot lock error: {}", e)
                )))?;
            
            snapshots.iter()
                .find(|s| s.id == snapshot_id)
                .ok_or_else(|| StalkDBError::InvalidArgument(
                    format!("Snapshot {} not found", snapshot_id)
                ))?
                .clone()
        };
        
        // Проверяем checksum
        let current_checksum = self.calculate_checksum(&snapshot.data_path)?;
        if current_checksum != snapshot.metadata.checksum {
            return Err(StalkDBError::InvalidArgument(
                "Snapshot checksum mismatch".to_string()
            ));
        }
        
        // Восстанавливаем данные
        self.restore_snapshot_data(&snapshot.data_path, storage)?;
        
        let engines_path = snapshot
            .data_path
            .parent()
            .ok_or_else(|| StalkDBError::InvalidArgument("Invalid snapshot path".to_string()))?
            .join(ENGINES_SNAPSHOT_FILE);

        if engines_path.exists() {
            let data = std::fs::read(&engines_path).map_err(StalkDBError::Io)?;
            Ok(Some(data))
        } else {
            Ok(None)
        }
    }

    /// Восстановить данные из snapshot
    fn restore_snapshot_data(&self, data_path: &Path, storage: &mut dyn Storage) -> Result<()> {
        if !data_path.exists() {
            return Err(StalkDBError::InvalidArgument(
                "Snapshot data file not found".to_string(),
            ));
        }

        let data = std::fs::read(data_path).map_err(StalkDBError::Io)?;

        if data.is_empty() {
            return Err(StalkDBError::InvalidArgument(
                "Snapshot data file is empty".to_string(),
            ));
        }

        let snapshot_data: SnapshotDataFile = serde_json::from_slice(&data).map_err(|e| {
            StalkDBError::Serialization(format!("Failed to deserialize snapshot: {}", e))
        })?;

        if snapshot_data.version != SNAPSHOT_FORMAT_VERSION {
            return Err(StalkDBError::InvalidArgument(format!(
                "Unsupported snapshot format version: {}",
                snapshot_data.version
            )));
        }

        storage.clear_all()?;

        for entry in snapshot_data.entries {
            let key = hex::decode(&entry.key).map_err(|e| {
                StalkDBError::Serialization(format!("Invalid snapshot key hex: {}", e))
            })?;
            let value = hex::decode(&entry.value).map_err(|e| {
                StalkDBError::Serialization(format!("Invalid snapshot value hex: {}", e))
            })?;
            storage.write(&key, &value)?;
        }

        Ok(())
    }

    /// Получить список snapshots
    pub fn list(&self) -> Vec<Snapshot> {
        let snapshots = self.snapshots.read()
            .unwrap_or_else(|_| panic!("Snapshot lock poisoned"));
        snapshots.clone()
    }

    /// Удалить snapshot
    pub fn delete(&mut self, snapshot_id: u64) -> Result<()> {
        let snapshot = {
            let mut snapshots = self.snapshots.write()
                .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("Snapshot lock error: {}", e)
                )))?;
            
            let index = snapshots.iter()
                .position(|s| s.id == snapshot_id)
                .ok_or_else(|| StalkDBError::InvalidArgument(
                    format!("Snapshot {} not found", snapshot_id)
                ))?;
            
            snapshots.remove(index)
        };
        
        // Удаляем файлы snapshot
        self.delete_snapshot_files(&snapshot)?;
        
        // Сохраняем обновлённый список
        self.save_snapshots()?;
        
        Ok(())
    }

    /// Удалить файлы snapshot
    fn delete_snapshot_files(&self, snapshot: &Snapshot) -> Result<()> {
        let snapshot_dir = snapshot.data_path.parent()
            .ok_or_else(|| StalkDBError::InvalidArgument(
                "Invalid snapshot path".to_string()
            ))?;
        
        std::fs::remove_dir_all(snapshot_dir)
            .map_err(StalkDBError::Io)?;
        
        Ok(())
    }

    /// Получить последний snapshot
    pub fn latest(&self) -> Option<Snapshot> {
        let snapshots = self.snapshots.read()
            .unwrap_or_else(|_| panic!("Snapshot lock poisoned"));
        
        snapshots.iter()
            .max_by_key(|s| s.timestamp)
            .cloned()
    }
}

/// Checkpoint Manager - управляет checkpoint'ами
pub struct CheckpointManager {
    snapshot_manager: SnapshotManager,
    checkpoint_interval: std::time::Duration,
    last_checkpoint: Arc<RwLock<Option<DateTime<Utc>>>>,
}

impl CheckpointManager {
    /// Создать новый Checkpoint Manager
    pub fn new(
        snapshot_path: impl AsRef<Path>,
        snapshot_config: SnapshotConfig,
        checkpoint_interval: std::time::Duration,
    ) -> Result<Self> {
        let snapshot_manager = SnapshotManager::new(snapshot_path, snapshot_config)?;
        
        Ok(Self {
            snapshot_manager,
            checkpoint_interval,
            last_checkpoint: Arc::new(RwLock::new(None)),
        })
    }

    /// Создать checkpoint
    pub fn create_checkpoint(
        &mut self,
        storage: &dyn Storage,
        wal_sequence: u64,
    ) -> Result<Snapshot> {
        let snapshot = self.snapshot_manager.create(storage, wal_sequence, None)?;
        
        // Обновляем время последнего checkpoint
        {
            let mut last = self.last_checkpoint.write()
                .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("Checkpoint lock error: {}", e)
                )))?;
            *last = Some(snapshot.timestamp);
        }
        
        Ok(snapshot)
    }

    /// Проверить нужно ли создать checkpoint
    pub fn should_checkpoint(&self) -> bool {
        let last = self.last_checkpoint.read()
            .unwrap_or_else(|_| panic!("Checkpoint lock poisoned"));
        
        match *last {
            None => true, // Никогда не создавали checkpoint
            Some(last_time) => {
                let elapsed = Utc::now().signed_duration_since(last_time);
                elapsed.num_seconds() >= self.checkpoint_interval.as_secs() as i64
            }
        }
    }

    /// Получить snapshot manager
    pub fn snapshot_manager(&self) -> &SnapshotManager {
        &self.snapshot_manager
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::storage::MemoryStorage;

    #[test]
    fn test_snapshot_manager_create() {
        let temp_dir = std::env::temp_dir().join("stalkdb_snapshot_test");
        let config = SnapshotConfig::default();
        
        let mut manager = SnapshotManager::new(&temp_dir, config).unwrap();
        let storage = MemoryStorage::new();
        
        let snapshot = manager.create(&storage, 100, None).unwrap();
        assert_eq!(snapshot.sequence, 100);
        assert!(snapshot.data_path.exists());
        
        // Cleanup
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_snapshot_list() {
        let temp_dir = std::env::temp_dir().join("stalkdb_snapshot_list_test");
        let config = SnapshotConfig::default();
        
        let mut manager = SnapshotManager::new(&temp_dir, config).unwrap();
        let storage = MemoryStorage::new();
        
        manager.create(&storage, 100, None).unwrap();
        manager.create(&storage, 200, None).unwrap();
        
        let snapshots = manager.list();
        assert_eq!(snapshots.len(), 2);
        
        // Cleanup
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_checkpoint_manager() {
        let temp_dir = std::env::temp_dir().join("stalkdb_checkpoint_test");
        let config = SnapshotConfig::default();
        let interval = std::time::Duration::from_secs(60);
        
        let mut manager = CheckpointManager::new(&temp_dir, config, interval).unwrap();
        let storage = MemoryStorage::new();
        
        // Первый checkpoint должен быть создан
        assert!(manager.should_checkpoint());
        
        let snapshot = manager.create_checkpoint(&storage, 100).unwrap();
        assert_eq!(snapshot.sequence, 100);
        
        // Следующий checkpoint не должен быть создан сразу
        assert!(!manager.should_checkpoint());
        
        // Cleanup
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_snapshot_roundtrip() {
        let temp_dir = std::env::temp_dir().join("stalkdb_snapshot_roundtrip_test");
        let _ = std::fs::remove_dir_all(&temp_dir);

        let config = SnapshotConfig::default();
        let mut manager = SnapshotManager::new(&temp_dir, config).unwrap();
        let mut storage = MemoryStorage::new();

        storage.write(b"k1", b"v1").unwrap();
        storage.write(b"k2", b"v2").unwrap();

        let snapshot = manager.create(&storage, 50, None).unwrap();

        storage.write(b"k1", b"changed").unwrap();
        storage.delete(b"k2").unwrap();

        manager.restore(snapshot.id, &mut storage).unwrap();

        assert_eq!(storage.read(b"k1").unwrap(), Some(b"v1".to_vec()));
        assert_eq!(storage.read(b"k2").unwrap(), Some(b"v2".to_vec()));

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}

