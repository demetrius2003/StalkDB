//! Модуль аудита операций для StalkDB
//! Полноценная реализация логирования, хранения и запросов к аудит логам

use serde::{Serialize, Deserialize};
use std::collections::VecDeque;
use std::sync::{Arc, RwLock};
use chrono::{DateTime, Utc};
use uuid::Uuid;
use crate::error::{Result, StalkDBError};

/// Тип операции для аудита
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum AuditOperationType {
    /// Создание таблицы
    CreateTable,
    /// Удаление таблицы
    DropTable,
    /// Вставка данных
    Insert,
    /// Обновление данных
    Update,
    /// Удаление данных
    Delete,
    /// Выборка данных
    Select,
    /// Создание индекса
    CreateIndex,
    /// Удаление индекса
    DropIndex,
    /// Начало транзакции
    BeginTransaction,
    /// Коммит транзакции
    CommitTransaction,
    /// Откат транзакции
    RollbackTransaction,
    /// Создание пользователя
    CreateUser,
    /// Удаление пользователя
    DeleteUser,
    /// Изменение прав доступа
    ChangePermission,
    /// Аутентификация
    Authenticate,
    /// Другая операция
    Other(String),
}

/// Уровень важности аудит записи
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum AuditSeverity {
    /// Информация
    Info,
    /// Предупреждение
    Warning,
    /// Ошибка
    Error,
    /// Критическая ошибка
    Critical,
}

/// Запись аудит лога
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditLogEntry {
    /// Уникальный идентификатор записи
    pub id: Uuid,
    /// Время операции
    pub timestamp: DateTime<Utc>,
    /// Пользователь, выполнивший операцию
    pub user: Option<String>,
    /// Тип операции
    pub operation: AuditOperationType,
    /// Уровень важности
    pub severity: AuditSeverity,
    /// Модель данных (relational, keyvalue, fulltext)
    pub data_model: String,
    /// Ресурс (таблица, ключ, индекс и т.д.)
    pub resource: Option<String>,
    /// Детали операции
    pub details: Option<String>,
    /// Результат операции (успех/ошибка)
    pub success: bool,
    /// Сообщение об ошибке (если есть)
    pub error_message: Option<String>,
    /// IP адрес клиента
    pub client_ip: Option<String>,
    /// Дополнительные метаданные
    pub metadata: Option<serde_json::Value>,
}

/// Фильтр для запросов к аудит логам
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditLogFilter {
    /// Фильтр по пользователю
    pub user: Option<String>,
    /// Фильтр по типу операции
    pub operation: Option<AuditOperationType>,
    /// Фильтр по модели данных
    pub data_model: Option<String>,
    /// Фильтр по ресурсу
    pub resource: Option<String>,
    /// Фильтр по уровню важности
    pub severity: Option<AuditSeverity>,
    /// Фильтр по успешности операции
    pub success: Option<bool>,
    /// Начало временного диапазона
    pub start_time: Option<DateTime<Utc>>,
    /// Конец временного диапазона
    pub end_time: Option<DateTime<Utc>>,
    /// Максимальное количество результатов
    pub limit: Option<usize>,
    /// Смещение для пагинации
    pub offset: Option<usize>,
}

/// Менеджер аудит логов
pub struct AuditManager {
    /// Хранилище аудит логов (в памяти)
    logs: Arc<RwLock<VecDeque<AuditLogEntry>>>,
    /// Максимальное количество записей в памяти
    max_memory_entries: usize,
    /// Включен ли аудит
    enabled: bool,
    /// Минимальный уровень важности для логирования
    min_severity: AuditSeverity,
}

impl AuditManager {
    /// Создать новый менеджер аудит логов
    pub fn new(max_memory_entries: usize) -> Self {
        Self {
            logs: Arc::new(RwLock::new(VecDeque::with_capacity(max_memory_entries))),
            max_memory_entries,
            enabled: true,
            min_severity: AuditSeverity::Info,
        }
    }

    /// Создать менеджер с настройками
    pub fn with_settings(
        max_memory_entries: usize,
        enabled: bool,
        min_severity: AuditSeverity,
    ) -> Self {
        Self {
            logs: Arc::new(RwLock::new(VecDeque::with_capacity(max_memory_entries))),
            max_memory_entries,
            enabled,
            min_severity,
        }
    }

    /// Записать операцию в аудит лог
    pub fn log_operation(&self, entry: AuditLogEntry) -> Result<()> {
        if !self.enabled {
            return Ok(());
        }

        if entry.severity < self.min_severity {
            return Ok(());
        }

        let mut logs = self.logs.write()
            .map_err(|e| StalkDBError::Storage(format!("Failed to acquire write lock: {}", e)))?;

        // Если достигнут лимит, удаляем старые записи
        while logs.len() >= self.max_memory_entries {
            logs.pop_front();
        }

        logs.push_back(entry);
        Ok(())
    }

    /// Создать и записать запись аудит лога
    #[allow(clippy::too_many_arguments)]
    pub fn log(
        &self,
        user: Option<String>,
        operation: AuditOperationType,
        severity: AuditSeverity,
        data_model: String,
        resource: Option<String>,
        success: bool,
        error_message: Option<String>,
        details: Option<String>,
        client_ip: Option<String>,
        metadata: Option<serde_json::Value>,
    ) -> Result<()> {
        let entry = AuditLogEntry {
            id: Uuid::new_v4(),
            timestamp: Utc::now(),
            user,
            operation,
            severity,
            data_model,
            resource,
            details,
            success,
            error_message,
            client_ip,
            metadata,
        };

        self.log_operation(entry)
    }

    /// Получить записи аудит лога с фильтрацией
    pub fn query(&self, filter: AuditLogFilter) -> Result<Vec<AuditLogEntry>> {
        let logs = self.logs.read()
            .map_err(|e| StalkDBError::Storage(format!("Failed to acquire read lock: {}", e)))?;

        let mut results: Vec<AuditLogEntry> = logs.iter()
            .filter(|entry| {
                // Фильтр по пользователю
                if let Some(ref user) = filter.user {
                    if entry.user.as_ref() != Some(user) {
                        return false;
                    }
                }

                // Фильтр по типу операции
                if let Some(ref op) = filter.operation {
                    if !matches_operation(&entry.operation, op) {
                        return false;
                    }
                }

                // Фильтр по модели данных
                if let Some(ref model) = filter.data_model {
                    if entry.data_model != *model {
                        return false;
                    }
                }

                // Фильтр по ресурсу
                if let Some(ref resource) = filter.resource {
                    if entry.resource.as_ref() != Some(resource) {
                        return false;
                    }
                }

                // Фильтр по уровню важности
                if let Some(severity) = filter.severity {
                    if entry.severity != severity {
                        return false;
                    }
                }

                // Фильтр по успешности
                if let Some(success) = filter.success {
                    if entry.success != success {
                        return false;
                    }
                }

                // Фильтр по времени
                if let Some(start_time) = filter.start_time {
                    if entry.timestamp < start_time {
                        return false;
                    }
                }

                if let Some(end_time) = filter.end_time {
                    if entry.timestamp > end_time {
                        return false;
                    }
                }

                true
            })
            .cloned()
            .collect();

        // Сортировка по времени (новые сначала)
        results.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));

        // Применение offset и limit
        let offset = filter.offset.unwrap_or(0);
        let limit = filter.limit.unwrap_or(usize::MAX);

        let start = offset.min(results.len());
        let end = (offset + limit).min(results.len());

        Ok(results[start..end].to_vec())
    }

    /// Получить все записи аудит лога
    pub fn get_all(&self) -> Result<Vec<AuditLogEntry>> {
        let logs = self.logs.read()
            .map_err(|e| StalkDBError::Storage(format!("Failed to acquire read lock: {}", e)))?;

        Ok(logs.iter().cloned().collect())
    }

    /// Получить записи по пользователю
    pub fn get_by_user(&self, user: &str) -> Result<Vec<AuditLogEntry>> {
        self.query(AuditLogFilter {
            user: Some(user.to_string()),
            operation: None,
            data_model: None,
            resource: None,
            severity: None,
            success: None,
            start_time: None,
            end_time: None,
            limit: None,
            offset: None,
        })
    }

    /// Получить записи по типу операции
    pub fn get_by_operation(&self, operation: AuditOperationType) -> Result<Vec<AuditLogEntry>> {
        self.query(AuditLogFilter {
            user: None,
            operation: Some(operation),
            data_model: None,
            resource: None,
            severity: None,
            success: None,
            start_time: None,
            end_time: None,
            limit: None,
            offset: None,
        })
    }

    /// Получить записи за период времени
    pub fn get_by_time_range(
        &self,
        start_time: DateTime<Utc>,
        end_time: DateTime<Utc>,
    ) -> Result<Vec<AuditLogEntry>> {
        self.query(AuditLogFilter {
            user: None,
            operation: None,
            data_model: None,
            resource: None,
            severity: None,
            success: None,
            start_time: Some(start_time),
            end_time: Some(end_time),
            limit: None,
            offset: None,
        })
    }

    /// Получить статистику аудит логов
    pub fn get_stats(&self) -> Result<AuditStats> {
        let logs = self.logs.read()
            .map_err(|e| StalkDBError::Storage(format!("Failed to acquire read lock: {}", e)))?;

        let total = logs.len();
        let mut by_operation: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        let mut by_severity: std::collections::HashMap<AuditSeverity, usize> = std::collections::HashMap::new();
        let mut by_success: (usize, usize) = (0, 0); // (success, failure)
        let mut by_user: std::collections::HashMap<String, usize> = std::collections::HashMap::new();

        for entry in logs.iter() {
            // Подсчет по типу операции
            let op_name = match entry.operation {
                AuditOperationType::Other(ref s) => s.clone(),
                _ => format!("{:?}", entry.operation),
            };
            *by_operation.entry(op_name).or_insert(0) += 1;

            // Подсчет по уровню важности
            *by_severity.entry(entry.severity).or_insert(0) += 1;

            // Подсчет по успешности
            if entry.success {
                by_success.0 += 1;
            } else {
                by_success.1 += 1;
            }

            // Подсчет по пользователю
            if let Some(ref user) = entry.user {
                *by_user.entry(user.clone()).or_insert(0) += 1;
            }
        }

        Ok(AuditStats {
            total,
            by_operation,
            by_severity,
            success_count: by_success.0,
            failure_count: by_success.1,
            by_user,
        })
    }

    /// Очистить аудит логи
    pub fn clear(&self) -> Result<()> {
        let mut logs = self.logs.write()
            .map_err(|e| StalkDBError::Storage(format!("Failed to acquire write lock: {}", e)))?;
        logs.clear();
        Ok(())
    }

    /// Удалить старые записи (старше указанного времени)
    pub fn purge_old(&self, before: DateTime<Utc>) -> Result<usize> {
        let mut logs = self.logs.write()
            .map_err(|e| StalkDBError::Storage(format!("Failed to acquire write lock: {}", e)))?;

        let initial_len = logs.len();
        logs.retain(|entry| entry.timestamp >= before);
        let removed = initial_len - logs.len();

        Ok(removed)
    }

    /// Включить аудит
    pub fn enable(&mut self) {
        self.enabled = true;
    }

    /// Выключить аудит
    pub fn disable(&mut self) {
        self.enabled = false;
    }

    /// Проверить, включен ли аудит
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Установить минимальный уровень важности
    pub fn set_min_severity(&mut self, severity: AuditSeverity) {
        self.min_severity = severity;
    }

    /// Получить минимальный уровень важности
    pub fn min_severity(&self) -> AuditSeverity {
        self.min_severity
    }

    /// Получить количество записей в памяти
    pub fn entry_count(&self) -> Result<usize> {
        let logs = self.logs.read()
            .map_err(|e| StalkDBError::Storage(format!("Failed to acquire read lock: {}", e)))?;
        Ok(logs.len())
    }
}

/// Статистика аудит логов
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuditStats {
    /// Общее количество записей
    pub total: usize,
    /// Количество записей по типу операции
    pub by_operation: std::collections::HashMap<String, usize>,
    /// Количество записей по уровню важности
    pub by_severity: std::collections::HashMap<AuditSeverity, usize>,
    /// Количество успешных операций
    pub success_count: usize,
    /// Количество неуспешных операций
    pub failure_count: usize,
    /// Количество записей по пользователю
    pub by_user: std::collections::HashMap<String, usize>,
}

/// Проверка соответствия операции фильтру
fn matches_operation(entry_op: &AuditOperationType, filter_op: &AuditOperationType) -> bool {
    match (entry_op, filter_op) {
        (AuditOperationType::Other(_), AuditOperationType::Other(_)) => {
            // Для Other сравниваем строки
            if let (AuditOperationType::Other(ref e), AuditOperationType::Other(ref f)) = (entry_op, filter_op) {
                e == f
            } else {
                false
            }
        }
        _ => entry_op == filter_op,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_audit_logging() {
        let manager = AuditManager::new(1000);

        manager.log(
            Some("user1".to_string()),
            AuditOperationType::CreateTable,
            AuditSeverity::Info,
            "relational".to_string(),
            Some("users".to_string()),
            true,
            None,
            Some("Created table users".to_string()),
            None,
            None,
        ).unwrap();

        let entries = manager.get_all().unwrap();
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].user, Some("user1".to_string()));
        assert_eq!(entries[0].operation, AuditOperationType::CreateTable);
    }

    #[test]
    fn test_audit_filtering() {
        let manager = AuditManager::new(1000);

        manager.log(
            Some("user1".to_string()),
            AuditOperationType::CreateTable,
            AuditSeverity::Info,
            "relational".to_string(),
            Some("users".to_string()),
            true,
            None,
            None,
            None,
            None,
        ).unwrap();

        manager.log(
            Some("user2".to_string()),
            AuditOperationType::Insert,
            AuditSeverity::Info,
            "relational".to_string(),
            Some("users".to_string()),
            true,
            None,
            None,
            None,
            None,
        ).unwrap();

        let filter = AuditLogFilter {
            user: Some("user1".to_string()),
            operation: None,
            data_model: None,
            resource: None,
            severity: None,
            success: None,
            start_time: None,
            end_time: None,
            limit: None,
            offset: None,
        };

        let results = manager.query(filter).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].user, Some("user1".to_string()));
    }

    #[test]
    fn test_audit_stats() {
        let manager = AuditManager::new(1000);

        manager.log(
            Some("user1".to_string()),
            AuditOperationType::CreateTable,
            AuditSeverity::Info,
            "relational".to_string(),
            None,
            true,
            None,
            None,
            None,
            None,
        ).unwrap();

        manager.log(
            Some("user1".to_string()),
            AuditOperationType::Insert,
            AuditSeverity::Warning,
            "relational".to_string(),
            None,
            false,
            Some("Error".to_string()),
            None,
            None,
            None,
        ).unwrap();

        let stats = manager.get_stats().unwrap();
        assert_eq!(stats.total, 2);
        assert_eq!(stats.success_count, 1);
        assert_eq!(stats.failure_count, 1);
    }

    #[test]
    fn test_audit_purge() {
        let manager = AuditManager::new(1000);

        manager.log(
            None,
            AuditOperationType::CreateTable,
            AuditSeverity::Info,
            "relational".to_string(),
            None,
            true,
            None,
            None,
            None,
            None,
        ).unwrap();

        let before = Utc::now();
        std::thread::sleep(std::time::Duration::from_millis(10));

        manager.log(
            None,
            AuditOperationType::Insert,
            AuditSeverity::Info,
            "relational".to_string(),
            None,
            true,
            None,
            None,
            None,
            None,
        ).unwrap();

        let removed = manager.purge_old(before).unwrap();
        assert_eq!(removed, 1);

        let entries = manager.get_all().unwrap();
        assert_eq!(entries.len(), 1);
    }
}

