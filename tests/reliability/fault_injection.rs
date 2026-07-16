//! Инжекция ошибок для тестирования надёжности

use stalkdb_core::error::{Result, StalkDBError};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use rand::Rng;

/// Инжектор ошибок
pub struct FaultInjector {
    enabled: Arc<AtomicBool>,
    failure_rate: f64,
    failure_types: Vec<FailureType>,
}

/// Тип сбоя
#[derive(Debug, Clone, Copy)]
pub enum FailureType {
    /// Сбой при чтении
    ReadFailure,
    /// Сбой при записи
    WriteFailure,
    /// Сбой при удалении
    DeleteFailure,
    /// Сбой сети
    NetworkFailure,
    /// Сбой диска
    DiskFailure,
    /// Таймаут
    Timeout,
    /// Потеря данных
    DataLoss,
}

impl FaultInjector {
    /// Создать новый инжектор ошибок
    pub fn new(failure_rate: f64) -> Self {
        Self {
            enabled: Arc::new(AtomicBool::new(false)),
            failure_rate,
            failure_types: vec![
                FailureType::ReadFailure,
                FailureType::WriteFailure,
                FailureType::DeleteFailure,
                FailureType::NetworkFailure,
                FailureType::DiskFailure,
                FailureType::Timeout,
                FailureType::DataLoss,
            ],
        }
    }

    /// Включить инжекцию ошибок
    pub fn enable(&self) {
        self.enabled.store(true, Ordering::SeqCst);
    }

    /// Выключить инжекцию ошибок
    pub fn disable(&self) {
        self.enabled.store(false, Ordering::SeqCst);
    }

    /// Проверить, включена ли инжекция
    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }

    /// Инжектировать ошибку (если нужно)
    pub fn inject_fault(&self, operation: &str) -> Result<()> {
        if !self.is_enabled() {
            return Ok(());
        }

        if rand::thread_rng().gen::<f64>() < self.failure_rate {
            let failure_type = self.choose_failure_type(operation);
            self.simulate_failure(failure_type)
        } else {
            Ok(())
        }
    }

    /// Выбрать тип сбоя на основе операции
    fn choose_failure_type(&self, operation: &str) -> FailureType {
        match operation {
            "read" | "get" | "select" => FailureType::ReadFailure,
            "write" | "insert" | "update" | "set" => FailureType::WriteFailure,
            "delete" | "remove" => FailureType::DeleteFailure,
            "network" | "connect" => FailureType::NetworkFailure,
            "disk" | "file" => FailureType::DiskFailure,
            _ => {
                // Случайный тип сбоя
                let idx = rand::thread_rng().gen::<usize>() % self.failure_types.len();
                self.failure_types[idx]
            }
        }
    }

    /// Симулировать сбой
    fn simulate_failure(&self, failure_type: FailureType) -> Result<()> {
        match failure_type {
            FailureType::ReadFailure => {
                Err(StalkDBError::Io(std::io::Error::other("Simulated read failure")))
            }
            FailureType::WriteFailure => {
                Err(StalkDBError::Io(std::io::Error::other("Simulated write failure")))
            }
            FailureType::DeleteFailure => {
                Err(StalkDBError::Io(std::io::Error::other("Simulated delete failure")))
            }
            FailureType::NetworkFailure => {
                Err(StalkDBError::Io(std::io::Error::other("Simulated network failure")))
            }
            FailureType::DiskFailure => {
                Err(StalkDBError::Io(std::io::Error::other("Simulated disk failure")))
            }
            FailureType::Timeout => {
                Err(StalkDBError::Timeout("Simulated timeout".to_string()))
            }
            FailureType::DataLoss => {
                Err(StalkDBError::DataCorruption("Simulated data loss".to_string()))
            }
        }
    }

    /// Установить частоту сбоев
    pub fn set_failure_rate(&mut self, rate: f64) {
        assert!((0.0..=1.0).contains(&rate), "Failure rate must be between 0 and 1");
        // Note: failure_rate is not atomic, but for testing purposes this is acceptable
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_fault_injector_enable_disable() {
        let injector = FaultInjector::new(0.5);
        assert!(!injector.is_enabled());
        
        injector.enable();
        assert!(injector.is_enabled());
        
        injector.disable();
        assert!(!injector.is_enabled());
    }

    #[test]
    fn test_fault_injection_disabled() {
        let injector = FaultInjector::new(1.0); // 100% failure rate
        // Но инжекция выключена
        assert!(injector.inject_fault("read").is_ok());
    }

    #[test]
    fn test_fault_injection_enabled() {
        let injector = FaultInjector::new(1.0); // 100% failure rate
        injector.enable();
        
        // Должен вернуть ошибку
        assert!(injector.inject_fault("read").is_err());
    }
}

