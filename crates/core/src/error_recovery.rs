//! Обработка ошибок и восстановление для StalkDB

use crate::error::{Result, StalkDBError};
use crate::wal::WALManager;
use crate::snapshot::SnapshotManager;
use crate::storage::Storage;
use tracing::{error, warn, info};
use std::sync::{Arc, Mutex};
use std::collections::VecDeque;
use std::time::{SystemTime, UNIX_EPOCH};

/// Менеджер обработки ошибок и восстановления
pub struct ErrorRecoveryManager {
    error_history: Arc<Mutex<VecDeque<ErrorRecord>>>,
    max_history_size: usize,
    wal_manager: Option<Arc<Mutex<WALManager>>>,
    snapshot_manager: Option<Arc<SnapshotManager>>,
    auto_recovery_enabled: bool,
}

/// Запись об ошибке
#[derive(Debug, Clone)]
pub struct ErrorRecord {
    pub timestamp: u64,
    pub error_type: ErrorType,
    pub error_message: String,
    pub context: Option<String>,
    pub recovered: bool,
}

/// Тип ошибки
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ErrorType {
    Storage,
    Transaction,
    Lock,
    Security,
    Configuration,
    Io,
    Serialization,
    InvalidArgument,
    ParseError,
    ExecutionError,
    NotFound,
    DataIntegrity,
    Unknown,
}

impl ErrorRecoveryManager {
    /// Создать новый менеджер восстановления ошибок
    pub fn new(
        max_history_size: usize,
        wal_manager: Option<Arc<Mutex<WALManager>>>,
        snapshot_manager: Option<Arc<SnapshotManager>>,
    ) -> Self {
        Self {
            error_history: Arc::new(Mutex::new(VecDeque::with_capacity(max_history_size))),
            max_history_size,
            wal_manager,
            snapshot_manager,
            auto_recovery_enabled: true,
        }
    }

    /// Обработать ошибку с логированием
    pub fn handle_error(&self, error: &StalkDBError, context: Option<&str>) -> Result<()> {
        let error_type = self.classify_error(error);
        let error_message = error.to_string();
        let context_str = context.map(|s| s.to_string());
        
        // Логируем ошибку
        self.log_error(&error_type, &error_message, context);
        
        // Пытаемся восстановиться автоматически
        let recovered = if self.auto_recovery_enabled {
            self.attempt_recovery(&error_type, &error_message)
                .unwrap_or_default()
        } else {
            false
        };
        
        // Сохраняем в историю
        self.record_error(error_type, error_message.clone(), context_str.clone(), recovered);
        
        if recovered {
            info!("Error recovered automatically: {}", error_message);
            return Ok(());
        }
        
        // Если автоматическое восстановление не удалось, возвращаем ошибку
        Err(StalkDBError::ExecutionError(format!(
            "Error: {} (context: {})",
            error_message,
            context_str.unwrap_or_else(|| "none".to_string())
        )))
    }

    /// Классифицировать ошибку
    fn classify_error(&self, error: &StalkDBError) -> ErrorType {
        match error {
            StalkDBError::Timeout(_) | StalkDBError::DataCorruption(_) => {
                ErrorType::DataIntegrity
            }
            StalkDBError::Storage(_) => ErrorType::Storage,
            StalkDBError::Transaction(_) => ErrorType::Transaction,
            StalkDBError::Lock(_) => ErrorType::Lock,
            StalkDBError::Security(_) => ErrorType::Security,
            StalkDBError::Configuration(_) => ErrorType::Configuration,
            StalkDBError::Io(_) => ErrorType::Io,
            StalkDBError::Serialization(_) => ErrorType::Serialization,
            StalkDBError::InvalidArgument(_) => ErrorType::InvalidArgument,
            StalkDBError::ParseError(_) => ErrorType::ParseError,
            StalkDBError::ExecutionError(_) => ErrorType::ExecutionError,
            StalkDBError::NotFound(_) => ErrorType::NotFound,
        }
    }

    /// Логировать ошибку
    fn log_error(&self, error_type: &ErrorType, message: &str, context: Option<&str>) {
        let context_str = context.map(|s| format!(" (context: {})", s)).unwrap_or_default();
        
        match error_type {
            ErrorType::Storage | ErrorType::Io => {
                error!("Storage error: {}{}", message, context_str);
            }
            ErrorType::Transaction => {
                error!("Transaction error: {}{}", message, context_str);
            }
            ErrorType::Lock => {
                warn!("Lock error: {}{}", message, context_str);
            }
            ErrorType::Security => {
                error!("Security error: {}{}", message, context_str);
            }
            ErrorType::Configuration => {
                error!("Configuration error: {}{}", message, context_str);
            }
            ErrorType::Serialization => {
                warn!("Serialization error: {}{}", message, context_str);
            }
            ErrorType::InvalidArgument | ErrorType::ParseError => {
                warn!("Invalid argument/parse error: {}{}", message, context_str);
            }
            ErrorType::ExecutionError => {
                error!("Execution error: {}{}", message, context_str);
            }
            ErrorType::NotFound => {
                warn!("Not found: {}{}", message, context_str);
            }
            ErrorType::DataIntegrity => {
                error!("Data integrity error: {}{}", message, context_str);
            }
            ErrorType::Unknown => {
                error!("Unknown error: {}{}", message, context_str);
            }
        }
    }

    /// Записать ошибку в историю
    fn record_error(&self, error_type: ErrorType, error_message: String, context: Option<String>, recovered: bool) {
        let mut history = self.error_history.lock().unwrap();
        
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();
        
        let record = ErrorRecord {
            timestamp,
            error_type,
            error_message,
            context,
            recovered,
        };
        
        history.push_back(record);
        
        // Ограничиваем размер истории
        while history.len() > self.max_history_size {
            history.pop_front();
        }
    }

    /// Пытаться восстановиться после ошибки
    fn attempt_recovery(&self, error_type: &ErrorType, _message: &str) -> Result<bool> {
        match error_type {
            ErrorType::Storage | ErrorType::Io => {
                // Для ошибок хранилища пытаемся восстановиться из WAL или snapshot
                self.recover_from_storage_error()
            }
            ErrorType::Transaction => {
                // Для ошибок транзакций пытаемся откатить транзакцию
                self.recover_from_transaction_error()
            }
            ErrorType::Lock => {
                // Для ошибок блокировок просто ждём
                Ok(false) // Не восстанавливаем автоматически
            }
            ErrorType::Serialization => {
                // Для ошибок сериализации пытаемся использовать альтернативный формат
                Ok(false) // Пока не восстанавливаем
            }
            ErrorType::DataIntegrity => {
                // Для ошибок целостности данных пытаемся восстановиться из snapshot
                self.recover_from_storage_error()
            }
            _ => Ok(false), // Для остальных типов ошибок не восстанавливаем автоматически
        }
    }

    /// Восстановиться после ошибки хранилища
    fn recover_from_storage_error(&self) -> Result<bool> {
        // Без доступа к storage автоматическое восстановление невозможно
        if self.snapshot_manager.is_some() || self.wal_manager.is_some() {
            info!("Storage recovery requires recover_storage(storage); skipping auto-recovery");
        }
        Ok(false)
    }

    /// Восстановить storage из последнего snapshot и replay WAL
    pub fn recover_storage(&self, storage: &mut dyn Storage) -> Result<bool> {
        let mut recovered = false;

        if let Some(snapshot_manager) = &self.snapshot_manager {
            if let Some(latest) = snapshot_manager
                .list()
                .into_iter()
                .max_by_key(|s| s.timestamp)
            {
                info!("Recovering storage from snapshot {}", latest.id);
                snapshot_manager.restore(latest.id, storage)?;
                recovered = true;
            }
        }

        if let Some(wal_manager) = &self.wal_manager {
            let mut wal = wal_manager.lock().map_err(|e| {
                StalkDBError::Io(std::io::Error::other(format!("WAL lock error: {}", e),
                ))
            })?;
            let replayed = wal.replay_to_storage(storage)?;
            if replayed > 0 {
                info!("Replayed {} WAL entries into storage", replayed);
                recovered = true;
            }
        }

        Ok(recovered)
    }

    /// Восстановиться после ошибки транзакции
    fn recover_from_transaction_error(&self) -> Result<bool> {
        // Для ошибок транзакций просто возвращаем false
        // Откат транзакции должен быть обработан на уровне транзакций
        Ok(false)
    }


    /// Получить историю ошибок
    pub fn get_error_history(&self, limit: Option<usize>) -> Vec<ErrorRecord> {
        let history = self.error_history.lock().unwrap();
        let limit = limit.unwrap_or(history.len());
        history.iter()
            .rev()
            .take(limit)
            .cloned()
            .collect()
    }

    /// Получить статистику ошибок
    pub fn get_error_stats(&self) -> ErrorStats {
        let history = self.error_history.lock().unwrap();
        let mut stats = ErrorStats::default();
        
        for record in history.iter() {
            stats.total_errors += 1;
            if record.recovered {
                stats.recovered_errors += 1;
            }
            
            match record.error_type {
                ErrorType::Storage => stats.storage_errors += 1,
                ErrorType::Transaction => stats.transaction_errors += 1,
                ErrorType::Lock => stats.lock_errors += 1,
                ErrorType::Io => stats.io_errors += 1,
                ErrorType::Security => stats.security_errors += 1,
                ErrorType::DataIntegrity => stats.other_errors += 1,
                _ => stats.other_errors += 1,
            }
        }
        
        stats
    }

    /// Очистить историю ошибок
    pub fn clear_history(&self) {
        let mut history = self.error_history.lock().unwrap();
        history.clear();
    }

    /// Включить/выключить автоматическое восстановление
    pub fn set_auto_recovery(&mut self, enabled: bool) {
        self.auto_recovery_enabled = enabled;
    }
}

/// Статистика ошибок
#[derive(Debug, Default, Clone)]
pub struct ErrorStats {
    pub total_errors: usize,
    pub recovered_errors: usize,
    pub storage_errors: usize,
    pub transaction_errors: usize,
    pub lock_errors: usize,
    pub io_errors: usize,
    pub security_errors: usize,
    pub other_errors: usize,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::SnapshotConfig;
    use crate::storage::MemoryStorage;
    use crate::wal::{WALConfig, WALEntry, WALOperation};
    use std::sync::Arc;

    #[test]
    fn test_error_recovery_manager() {
        let manager = ErrorRecoveryManager::new(100, None, None);
        
        let error = StalkDBError::Storage("Test error".to_string());
        let result = manager.handle_error(&error, Some("test context"));
        
        // Ошибка должна быть обработана (записана в историю)
        assert!(result.is_err());
        
        let history = manager.get_error_history(Some(1));
        assert_eq!(history.len(), 1);
        assert_eq!(history[0].error_type, ErrorType::Storage);
    }

    #[test]
    fn test_error_classification() {
        let manager = ErrorRecoveryManager::new(100, None, None);
        
        let error = StalkDBError::Transaction("Test".to_string());
        let error_type = manager.classify_error(&error);
        assert_eq!(error_type, ErrorType::Transaction);
    }

    #[test]
    fn test_error_stats() {
        let manager = ErrorRecoveryManager::new(100, None, None);
        
        let error1 = StalkDBError::Storage("Error 1".to_string());
        let error2 = StalkDBError::Transaction("Error 2".to_string());
        
        let _ = manager.handle_error(&error1, None);
        let _ = manager.handle_error(&error2, None);
        
        let stats = manager.get_error_stats();
        assert_eq!(stats.total_errors, 2);
        assert_eq!(stats.storage_errors, 1);
        assert_eq!(stats.transaction_errors, 1);
    }

    #[test]
    fn test_recover_storage_from_snapshot() {
        let temp_dir = std::env::temp_dir().join("stalkdb_recovery_snapshot_test");
        let _ = std::fs::remove_dir_all(&temp_dir);

        let mut snap_mgr =
            SnapshotManager::new(&temp_dir, SnapshotConfig::default()).unwrap();
        let mut storage = MemoryStorage::new();
        storage.write(b"recover_key", b"recover_value").unwrap();
        snap_mgr.create(&storage, 10, None).unwrap();
        storage.clear_all().unwrap();

        let recovery = ErrorRecoveryManager::new(100, None, Some(Arc::new(snap_mgr)));
        assert!(recovery.recover_storage(&mut storage).unwrap());
        assert_eq!(
            storage.read(b"recover_key").unwrap(),
            Some(b"recover_value".to_vec())
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }

    #[test]
    fn test_recover_storage_from_wal() {
        let temp_dir = std::env::temp_dir().join("stalkdb_recovery_wal_test");
        let _ = std::fs::remove_dir_all(&temp_dir);
        std::fs::create_dir_all(&temp_dir).unwrap();

        let wal_path = temp_dir.join("test.wal");
        let mut wal = WALManager::new(&wal_path, WALConfig::default()).unwrap();
        wal.append(WALEntry::new(
            1,
            WALOperation::Write {
                key: b"wal_key".to_vec(),
                value: b"wal_value".to_vec(),
            },
        ))
        .unwrap();

        let mut storage = MemoryStorage::new();
        let recovery = ErrorRecoveryManager::new(100, Some(Arc::new(Mutex::new(wal))), None);
        assert!(recovery.recover_storage(&mut storage).unwrap());
        assert_eq!(
            storage.read(b"wal_key").unwrap(),
            Some(b"wal_value".to_vec())
        );

        let _ = std::fs::remove_dir_all(&temp_dir);
    }
}

