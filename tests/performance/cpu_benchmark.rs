//! Бенчмарки использования CPU для StalkDB

use std::time::{Duration, Instant};
use stalkdb_relational::{Database, TableSchema, Column, DataType, Value};

/// Результаты CPU бенчмарка
#[derive(Debug, Clone)]
pub struct CpuBenchmarkResult {
    pub name: String,
    pub operations: u64,
    pub duration: Duration,
    pub cpu_time: Duration,
    pub cpu_usage_percent: f64,
}

impl CpuBenchmarkResult {
    /// Вывести результаты
    pub fn print(&self) {
        println!("=== {} ===", self.name);
        println!("Operations: {}", self.operations);
        println!("Duration: {:?}", self.duration);
        println!("CPU Time: {:?}", self.cpu_time);
        println!("CPU Usage: {:.2}%", self.cpu_usage_percent);
        println!();
    }
}

/// Бенчмарк использования CPU
pub struct CpuBenchmark;

impl CpuBenchmark {
    /// Тест CPU при интенсивных вычислениях
    pub async fn test_cpu_intensive(count: usize) -> CpuBenchmarkResult {
        let db = Database::new("benchmark".to_string());
        let schema = TableSchema::new(
            "test_table".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int64),
                Column::new("value".to_string(), DataType::Int32),
            ],
        );
        db.create_table(schema).unwrap();

        let table = db.get_table("test_table").unwrap();
        let start = Instant::now();
        let cpu_start = std::time::SystemTime::now();

        // Интенсивные операции с вычислениями
        for i in 0..count {
            // Вычисляем сложное значение
            let computed_value = (i * i + i * 2 + 1) as i32;
            
            let values = vec![
                Value::Int64(i as i64),
                Value::Int32(computed_value),
            ];
            table.insert(values).unwrap();
        }

        let duration = start.elapsed();
        let cpu_end = std::time::SystemTime::now();
        let cpu_time = cpu_end.duration_since(cpu_start).unwrap_or(Duration::ZERO);
        let cpu_usage_percent = if duration.as_secs() > 0 {
            (cpu_time.as_secs_f64() / duration.as_secs_f64()) * 100.0
        } else {
            0.0
        };

        CpuBenchmarkResult {
            name: format!("CPU Intensive Test ({} ops)", count),
            operations: count as u64,
            duration,
            cpu_time,
            cpu_usage_percent,
        }
    }

    /// Тест CPU при сортировке данных
    pub async fn test_cpu_sorting(count: usize) -> CpuBenchmarkResult {
        let db = Database::new("benchmark".to_string());
        let schema = TableSchema::new(
            "test_table".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int64),
                Column::new("value".to_string(), DataType::Int32),
            ],
        );
        db.create_table(schema).unwrap();

        let table = db.get_table("test_table").unwrap();
        
        // Вставляем данные в обратном порядке
        for i in (0..count).rev() {
            let values = vec![
                Value::Int64(i as i64),
                Value::Int32(i as i32),
            ];
            table.insert(values).unwrap();
        }

        let start = Instant::now();
        let cpu_start = std::time::SystemTime::now();

        // Получаем все данные (требует сортировки)
        let all_rows = table.get_all().unwrap();
        let _sorted: Vec<_> = all_rows.iter().collect();

        let duration = start.elapsed();
        let cpu_end = std::time::SystemTime::now();
        let cpu_time = cpu_end.duration_since(cpu_start).unwrap_or(Duration::ZERO);
        let cpu_usage_percent = if duration.as_secs() > 0 {
            (cpu_time.as_secs_f64() / duration.as_secs_f64()) * 100.0
        } else {
            0.0
        };

        CpuBenchmarkResult {
            name: format!("CPU Sorting Test ({} rows)", count),
            operations: count as u64,
            duration,
            cpu_time,
            cpu_usage_percent,
        }
    }
}

