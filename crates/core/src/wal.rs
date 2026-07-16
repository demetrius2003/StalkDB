//! WAL (Write-Ahead Logging) для StalkDB

use crate::error::{Result, StalkDBError};
use std::fs::{File, OpenOptions};
use std::io::{Read, Write, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use chrono::Utc;

/// WAL Manager - управляет Write-Ahead Log
pub struct WALManager {
    wal_file: Arc<Mutex<File>>,
    current_sequence: u64,
    max_wal_size: u64,
    sync_mode: WALSyncMode,
    wal_path: PathBuf,
}

/// Режим синхронизации WAL
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WALSyncMode {
    Async,      // Не синхронизировать сразу
    Sync,       // Синхронизировать каждую запись
    Batch {     // Синхронизировать батчами
        size: usize,
    },
}

/// WAL Entry - запись в логе
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct WALEntry {
    pub sequence: u64,
    pub timestamp: u64,
    pub operation: WALOperation,
    pub checksum: u32,
}

/// Операция в WAL
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum WALOperation {
    Write { key: Vec<u8>, value: Vec<u8> },
    Delete { key: Vec<u8> },
    Commit { transaction_id: u64 },
    Abort { transaction_id: u64 },
}

/// Конфигурация WAL
#[derive(Debug, Clone)]
pub struct WALConfig {
    pub max_wal_size: u64,
    pub sync_mode: WALSyncMode,
    pub rotate_on_size: bool,
}

impl Default for WALConfig {
    fn default() -> Self {
        Self {
            max_wal_size: 100 * 1024 * 1024, // 100 MB
            sync_mode: WALSyncMode::Sync,
            rotate_on_size: true,
        }
    }
}

impl WALManager {
    /// Создать новый WAL Manager
    pub fn new(path: impl AsRef<Path>, config: WALConfig) -> Result<Self> {
        let wal_path = path.as_ref().to_path_buf();
        
        // Создаём директорию если не существует
        if let Some(parent) = wal_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("Failed to create WAL directory: {}", e)
                )))?;
        }
        
        let file = OpenOptions::new()
            .create(true)
            .append(true)
            .read(true)
            .open(&wal_path)
            .map_err(StalkDBError::Io)?;
        
        // Определяем текущий sequence из размера файла или последней записи
        let current_sequence = Self::read_last_sequence(&wal_path)?;
        
        Ok(Self {
            wal_file: Arc::new(Mutex::new(file)),
            current_sequence,
            max_wal_size: config.max_wal_size,
            sync_mode: config.sync_mode,
            wal_path,
        })
    }

    /// Прочитать последний sequence из WAL-файла
    fn read_last_sequence(wal_path: &Path) -> Result<u64> {
        let buffer = std::fs::read(wal_path).map_err(StalkDBError::Io)?;
        Ok(Self::last_sequence_from_bytes(&buffer))
    }

    /// Последний валидный sequence в буфере WAL
    fn last_sequence_from_bytes(buffer: &[u8]) -> u64 {
        Self::entries_from_bytes(buffer)
            .into_iter()
            .map(|e| e.sequence)
            .max()
            .unwrap_or(0)
    }

    /// Сканировать валидные записи из буфера WAL (framed + legacy fallback)
    fn entries_from_bytes(buffer: &[u8]) -> Vec<WALEntry> {
        let framed = Self::entries_from_framed_buffer(buffer);
        if !framed.is_empty() || buffer.is_empty() {
            return framed;
        }
        Self::entries_from_legacy_buffer(buffer)
    }

    /// Чтение length-prefixed записей (формат после hardening 2026-06)
    fn entries_from_framed_buffer(buffer: &[u8]) -> Vec<WALEntry> {
        use bincode::Options;
        let config = bincode::DefaultOptions::new();
        let mut offset = 0;
        let mut entries = Vec::new();
        let mut last_sequence = 0;

        while offset + 4 <= buffer.len() {
            let len = u32::from_le_bytes([
                buffer[offset],
                buffer[offset + 1],
                buffer[offset + 2],
                buffer[offset + 3],
            ]) as usize;
            if len == 0 || len > 16 * 1024 * 1024 {
                break;
            }
            offset += 4;
            if offset + len > buffer.len() {
                break;
            }
            match config.deserialize::<WALEntry>(&buffer[offset..offset + len]) {
                Ok(entry) => {
                    if entry.verify_checksum() && entry.sequence > last_sequence {
                        last_sequence = entry.sequence;
                        entries.push(entry);
                    }
                }
                Err(_) => break,
            }
            offset += len;
        }

        entries
    }

    /// Legacy: сканирование подряд идущих bincode-записей без length-prefix
    fn entries_from_legacy_buffer(buffer: &[u8]) -> Vec<WALEntry> {
        use bincode::Options;
        let config = bincode::DefaultOptions::new();
        let mut offset = 0;
        let mut entries = Vec::new();
        let mut last_valid_sequence = 0;

        while offset < buffer.len() {
            match config.deserialize::<WALEntry>(&buffer[offset..]) {
                Ok(entry) => {
                    if !entry.verify_checksum() || entry.sequence <= last_valid_sequence {
                        offset += 1;
                        continue;
                    }
                    let entry_size = config
                        .serialize(&entry)
                        .map(|v| v.len())
                        .unwrap_or(1)
                        .max(1);
                    last_valid_sequence = entry.sequence;
                    entries.push(entry);
                    offset += entry_size;
                }
                Err(_) => {
                    offset += 1;
                    if offset > buffer.len() / 2 {
                        break;
                    }
                }
            }
        }

        entries
    }

    /// Сканировать валидные записи из буфера WAL (метод экземпляра)
    fn scan_entries(&self, buffer: &[u8]) -> Vec<WALEntry> {
        Self::entries_from_bytes(buffer)
    }

    /// Добавить запись в WAL
    pub fn append(&mut self, entry: WALEntry) -> Result<()> {
        // Проверяем размер файла и ротируем если нужно (до блокировки файла)
        let should_rotate = {
            let file = self.wal_file.lock()
                .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("WAL lock error: {}", e)
                )))?;
            
            let file_size = file.metadata()
                .map_err(StalkDBError::Io)?
                .len();
            
            file_size >= self.max_wal_size
        };
        
        if should_rotate {
            self.rotate()?;
        }
        
        let mut file = self.wal_file.lock()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("WAL lock error: {}", e)
            )))?;
        
        // Сериализуем запись (length-prefixed frame)
        let serialized = self.serialize_entry(&entry)?;
        let len_bytes = (serialized.len() as u32).to_le_bytes();
        file.write_all(&len_bytes).map_err(StalkDBError::Io)?;
        file.write_all(&serialized).map_err(StalkDBError::Io)?;
        
        // Синхронизация в зависимости от режима
        match self.sync_mode {
            WALSyncMode::Sync => {
                file.sync_all()
                    .map_err(StalkDBError::Io)?;
            }
            WALSyncMode::Batch { .. } => {
                // Батчовая синхронизация будет реализована позже
            }
            WALSyncMode::Async => {
                // Асинхронная - не синхронизируем
            }
        }
        
        self.current_sequence = entry.sequence;
        
        Ok(())
    }

    /// Сериализовать WAL entry
    fn serialize_entry(&self, entry: &WALEntry) -> Result<Vec<u8>> {
        use bincode::Options;
        let config = bincode::DefaultOptions::new();
        
        config.serialize(entry)
            .map_err(|e| StalkDBError::Serialization(format!("WAL serialization error: {}", e)))
    }

    /// Десериализовать WAL entry
    #[allow(dead_code)]
    fn deserialize_entry(&self, data: &[u8]) -> Result<WALEntry> {
        use bincode::Options;
        let config = bincode::DefaultOptions::new();
        
        config.deserialize(data)
            .map_err(|e| StalkDBError::Serialization(format!("WAL deserialization error: {}", e)))
    }

    /// Проверить нужно ли ротировать WAL
    #[allow(dead_code)]
    fn should_rotate(&self) -> Result<bool> {
        let file = self.wal_file.lock()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("WAL lock error: {}", e)
            )))?;
        
        let metadata = file.metadata()
            .map_err(StalkDBError::Io)?;
        
        Ok(metadata.len() >= self.max_wal_size)
    }

    /// Ротировать WAL файл
    pub fn rotate(&mut self) -> Result<()> {
        // Закрываем текущий файл
        let file = self.wal_file.lock()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("WAL lock error: {}", e)
            )))?;
        
        file.sync_all()
            .map_err(StalkDBError::Io)?;
        
        drop(file);
        
        // Создаём новый файл с timestamp
        let timestamp = Utc::now().format("%Y%m%d_%H%M%S");
        let new_path = self.wal_path.with_file_name(
            format!("wal_{}.log", timestamp)
        );
        
        std::fs::rename(&self.wal_path, &new_path)
            .map_err(StalkDBError::Io)?;
        
        // Создаём новый WAL файл
        let new_file = OpenOptions::new()
            .create(true)
            .append(true)
            .read(true)
            .open(&self.wal_path)
            .map_err(StalkDBError::Io)?;
        
        self.wal_file = Arc::new(Mutex::new(new_file));
        self.current_sequence = 0;
        
        Ok(())
    }

    /// Воспроизвести WAL (replay) - улучшенная версия с полным парсингом
    pub fn replay<F>(&mut self, mut handler: F) -> Result<usize>
    where
        F: FnMut(WALEntry) -> Result<()>,
    {
        let buffer = {
            let mut file = self.wal_file.lock().map_err(|e| {
                StalkDBError::Io(std::io::Error::other(format!("WAL lock error: {}", e),
                ))
            })?;
            file.seek(SeekFrom::Start(0)).map_err(StalkDBError::Io)?;
            let mut buffer = Vec::new();
            file.read_to_end(&mut buffer).map_err(StalkDBError::Io)?;
            buffer
        };

        if buffer.is_empty() {
            return Ok(0);
        }

        let mut offset = 0;
        let mut entry_count = 0;
        let mut last_valid_sequence = 0;

        while offset < buffer.len() {
            if offset + 4 > buffer.len() {
                break;
            }
            let len = u32::from_le_bytes([
                buffer[offset],
                buffer[offset + 1],
                buffer[offset + 2],
                buffer[offset + 3],
            ]) as usize;
            if len == 0 || len > 16 * 1024 * 1024 {
                break;
            }
            offset += 4;
            if offset + len > buffer.len() {
                break;
            }
            match self.deserialize_entry(&buffer[offset..offset + len]) {
                Ok(entry) => {
                    if !entry.verify_checksum() || entry.sequence <= last_valid_sequence {
                        offset += len;
                        continue;
                    }
                    if let Err(e) = handler(entry.clone()) {
                        tracing::error!("Error processing WAL entry {}: {}", entry.sequence, e);
                    } else {
                        last_valid_sequence = entry.sequence;
                        entry_count += 1;
                    }
                    offset += len;
                }
                Err(e) => {
                    tracing::warn!("Failed to deserialize WAL frame at offset {}: {}", offset, e);
                    break;
                }
            }
        }

        if entry_count == 0 {
            for entry in Self::entries_from_legacy_buffer(&buffer) {
                if let Err(e) = handler(entry.clone()) {
                    tracing::error!("Error processing WAL entry {}: {}", entry.sequence, e);
                } else {
                    last_valid_sequence = last_valid_sequence.max(entry.sequence);
                    entry_count += 1;
                }
            }
        }

        if last_valid_sequence > 0 {
            self.current_sequence = last_valid_sequence;
        }

        Ok(entry_count)
    }

    /// Legacy replay для WAL без length-prefix
    #[allow(dead_code)]
    fn replay_legacy<F>(&mut self, mut handler: F) -> Result<usize>
    where
        F: FnMut(WALEntry) -> Result<()>,
    {
        let buffer = std::fs::read(&self.wal_path).map_err(StalkDBError::Io)?;
        let mut entry_count = 0;
        let mut last_valid_sequence = 0;

        for entry in Self::entries_from_legacy_buffer(&buffer) {
            if entry.sequence <= last_valid_sequence {
                continue;
            }
            if let Err(e) = handler(entry.clone()) {
                tracing::error!("Error processing WAL entry {}: {}", entry.sequence, e);
            } else {
                last_valid_sequence = entry.sequence;
                entry_count += 1;
            }
        }

        if last_valid_sequence > 0 {
            self.current_sequence = last_valid_sequence;
        }

        Ok(entry_count)
    }

    /// Воспроизвести WAL в storage (Write/Delete)
    pub fn replay_to_storage(&mut self, storage: &mut dyn crate::storage::Storage) -> Result<usize> {
        self.replay(|entry| apply_wal_entry_to_storage(storage, &entry))
    }
    pub fn truncate(&mut self, sequence: u64) -> Result<()> {
        let buffer = {
            let mut file = self.wal_file.lock().map_err(|e| {
                StalkDBError::Io(std::io::Error::other(format!("WAL lock error: {}", e),
                ))
            })?;
            file.seek(SeekFrom::Start(0))
                .map_err(StalkDBError::Io)?;
            let mut buffer = Vec::new();
            file.read_to_end(&mut buffer)
                .map_err(StalkDBError::Io)?;
            buffer
        };

        let kept: Vec<WALEntry> = self
            .scan_entries(&buffer)
            .into_iter()
            .filter(|e| e.sequence > sequence)
            .collect();

        let mut new_file = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(true)
            .read(true)
            .open(&self.wal_path)
            .map_err(StalkDBError::Io)?;

        for entry in &kept {
            let serialized = self.serialize_entry(entry)?;
            let len_bytes = (serialized.len() as u32).to_le_bytes();
            new_file.write_all(&len_bytes).map_err(StalkDBError::Io)?;
            new_file
                .write_all(&serialized)
                .map_err(StalkDBError::Io)?;
        }
        new_file.sync_all().map_err(StalkDBError::Io)?;

        self.wal_file = Arc::new(Mutex::new(new_file));
        self.current_sequence = kept
            .iter()
            .map(|e| e.sequence)
            .max()
            .unwrap_or(sequence);

        Ok(())
    }

    /// Получить текущий sequence
    pub fn current_sequence(&self) -> u64 {
        self.current_sequence
    }
}

/// Применить одну WAL-запись к storage (только Write/Delete)
pub fn apply_wal_entry_to_storage(
    storage: &mut dyn crate::storage::Storage,
    entry: &WALEntry,
) -> Result<()> {
    match &entry.operation {
        WALOperation::Write { key, value } => storage.write(key, value),
        WALOperation::Delete { key } => storage.delete(key),
        WALOperation::Commit { .. } | WALOperation::Abort { .. } => Ok(()),
    }
}

impl WALEntry {
    /// Создать новую WAL entry
    pub fn new(sequence: u64, operation: WALOperation) -> Self {
        let timestamp = Utc::now().timestamp_millis() as u64;
        let checksum = Self::calculate_checksum(&operation);
        
        Self {
            sequence,
            timestamp,
            operation,
            checksum,
        }
    }

    /// Вычислить checksum для операции
    fn calculate_checksum(operation: &WALOperation) -> u32 {
        // Простая реализация checksum
        // В будущем можно использовать CRC32 или другой алгоритм
        match operation {
            WALOperation::Write { key, value } => {
                (key.len() + value.len()) as u32
            }
            WALOperation::Delete { key } => {
                key.len() as u32
            }
            WALOperation::Commit { transaction_id } => {
                *transaction_id as u32
            }
            WALOperation::Abort { transaction_id } => {
                *transaction_id as u32
            }
        }
    }

    /// Проверить checksum
    pub fn verify_checksum(&self) -> bool {
        let calculated = Self::calculate_checksum(&self.operation);
        calculated == self.checksum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_wal_entry_checksum() {
        let entry = WALEntry::new(
            1,
            WALOperation::Write {
                key: b"key1".to_vec(),
                value: b"value1".to_vec(),
            },
        );
        
        assert!(entry.verify_checksum());
    }

    #[test]
    fn test_wal_manager_create() {
        let temp_dir = std::env::temp_dir().join("stalkdb_wal_test");
        let config = WALConfig::default();
        
        let wal = WALManager::new(temp_dir.join("wal.log"), config);
        assert!(wal.is_ok());
        
        // Cleanup
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_wal_append() {
        let temp_dir = std::env::temp_dir().join("stalkdb_wal_append_test");
        let config = WALConfig::default();

        let mut wal = WALManager::new(temp_dir.join("wal.log"), config).unwrap();

        let entry = WALEntry::new(
            1,
            WALOperation::Write {
                key: b"key1".to_vec(),
                value: b"value1".to_vec(),
            },
        );

        assert!(wal.append(entry).is_ok());

        // Cleanup
        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_wal_read_last_sequence() {
        let temp_dir = std::env::temp_dir().join("stalkdb_wal_seq_test");
        let _ = std::fs::remove_dir_all(&temp_dir);
        let config = WALConfig::default();
        let path = temp_dir.join("wal.log");

        let mut wal = WALManager::new(&path, config).unwrap();
        for seq in 1..=3 {
            wal.append(WALEntry::new(
                seq,
                WALOperation::Write {
                    key: format!("k{}", seq).into_bytes(),
                    value: b"v".to_vec(),
                },
            ))
            .unwrap();
        }

        assert_eq!(wal.current_sequence(), 3);
        let reopened = WALManager::new(&path, WALConfig::default()).unwrap();
        assert_eq!(reopened.current_sequence(), 3);

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_wal_truncate() {
        let temp_dir = std::env::temp_dir().join("stalkdb_wal_truncate_test");
        let _ = std::fs::remove_dir_all(&temp_dir);
        let path = temp_dir.join("wal.log");
        let mut wal = WALManager::new(&path, WALConfig::default()).unwrap();

        for seq in 1..=5 {
            wal.append(WALEntry::new(
                seq,
                WALOperation::Commit { transaction_id: seq },
            ))
            .unwrap();
        }

        wal.truncate(3).unwrap();
        assert_eq!(wal.current_sequence(), 5);

        let entries = WALManager::entries_from_bytes(&std::fs::read(&path).unwrap());
        assert_eq!(entries.len(), 2);
        assert!(entries.iter().all(|e| e.sequence > 3));

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}

