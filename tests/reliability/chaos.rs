//! Chaos Engineering тесты для StalkDB

use stalkdb_core::error::Result;
use stalkdb_relational::{Database, TableSchema};
use std::sync::Arc;
use std::time::Duration;
use tokio::time::sleep;
use rand::Rng;

/// Chaos тест
pub struct ChaosTest {
    database: Arc<Database>,
    failure_rate: f64,
    max_failures: usize,
}

impl ChaosTest {
    /// Создать новый chaos тест
    pub fn new(database: Arc<Database>, failure_rate: f64, max_failures: usize) -> Self {
        Self {
            database,
            failure_rate,
            max_failures,
        }
    }

    /// Запустить chaos тест
    pub async fn run(&self, duration: Duration) -> Result<ChaosTestResult> {
        let start = std::time::Instant::now();
        let mut failures = 0;
        let mut operations = 0;
        let mut errors = Vec::new();

        while start.elapsed() < duration && failures < self.max_failures {
            operations += 1;

            // Симулируем случайные сбои
            if rand::thread_rng().gen::<f64>() < self.failure_rate {
                failures += 1;
                
                // Выполняем операцию, которая может привести к сбою
                match self.simulate_failure().await {
                    Ok(_) => {
                        // Операция успешна, но мы считаем это как потенциальный сбой
                    }
                    Err(e) => {
                        errors.push(e.to_string());
                    }
                }
            } else {
                // Нормальная операция
                if let Err(e) = self.normal_operation().await {
                    errors.push(e.to_string());
                    failures += 1;
                }
            }

            // Небольшая задержка между операциями
            sleep(Duration::from_millis(10)).await;
        }

        Ok(ChaosTestResult {
            duration: start.elapsed(),
            operations,
            failures,
            errors,
            success_rate: if operations > 0 {
                1.0 - (failures as f64 / operations as f64)
            } else {
                0.0
            },
        })
    }

    /// Симулировать сбой
    async fn simulate_failure(&self) -> Result<()> {
        // Различные типы сбоев
        let failure_type = rand::thread_rng().gen::<u8>() % 4;
        
        match failure_type {
            0 => {
                // Сбой при записи
                let schema = TableSchema::new("chaos_test".to_string(), vec![]);
                self.database.create_table(schema).map_err(|e| stalkdb_core::error::StalkDBError::ExecutionError(format!("{}", e)))?;
                Ok(())
            }
            1 => {
                // Сбой при чтении
                let _ = self.database.get_table("chaos_test");
                Ok(())
            }
            2 => {
                // Сбой при удалении
                let _ = self.database.drop_table("chaos_test");
                Ok(())
            }
            _ => {
                // Нормальная операция
                Ok(())
            }
        }
    }

    /// Нормальная операция
    async fn normal_operation(&self) -> Result<()> {
        // Выполняем обычные операции
        let table_name = format!("test_table_{}", rand::thread_rng().gen::<u32>());
        
        // Создаём таблицу
        let schema = TableSchema::new(table_name.clone(), vec![]);
        self.database.create_table(schema).map_err(|e| stalkdb_core::error::StalkDBError::ExecutionError(format!("{}", e)))?;
        
        // Пытаемся получить таблицу
        let _ = self.database.get_table(&table_name);
        
        Ok(())
    }
}

/// Результат chaos теста
#[derive(Debug, Clone)]
pub struct ChaosTestResult {
    pub duration: Duration,
    pub operations: usize,
    pub failures: usize,
    pub errors: Vec<String>,
    pub success_rate: f64,
}

impl ChaosTestResult {
    /// Вывести результаты
    pub fn print(&self) {
        println!("=== Chaos Test Results ===");
        println!("Duration: {:?}", self.duration);
        println!("Operations: {}", self.operations);
        println!("Failures: {}", self.failures);
        println!("Success Rate: {:.2}%", self.success_rate * 100.0);
        
        if !self.errors.is_empty() {
            println!("\nErrors (first 10):");
            for (i, error) in self.errors.iter().take(10).enumerate() {
                println!("  {}. {}", i + 1, error);
            }
            if self.errors.len() > 10 {
                println!("  ... and {} more errors", self.errors.len() - 10);
            }
        }
        println!();
    }

    /// Проверить, прошёл ли тест
    pub fn is_successful(&self, min_success_rate: f64) -> bool {
        self.success_rate >= min_success_rate
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_chaos_test() {
        let db = Arc::new(Database::new("chaos_test_db".to_string()));
        let test = ChaosTest::new(db, 0.1, 10);
        
        let result = test.run(Duration::from_secs(1)).await.unwrap();
        
        assert!(result.operations > 0);
        assert!(result.success_rate >= 0.0 && result.success_rate <= 1.0);
    }
}

