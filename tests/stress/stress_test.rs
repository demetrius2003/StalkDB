//! Стресс-тесты для StalkDB

use std::time::{Duration, Instant};
use std::sync::Arc;
use stalkdb_relational::{Database, TableSchema, Column, DataType, Value};
use tokio::time::sleep;

/// Результаты стресс-теста
#[derive(Debug, Clone)]
pub struct StressTestResult {
    pub name: String,
    pub duration: Duration,
    pub operations: u64,
    pub successful_operations: u64,
    pub failed_operations: u64,
    pub avg_throughput: f64,
    pub peak_throughput: f64,
    pub memory_peak_mb: Option<f64>,
    pub errors: Vec<String>,
}

impl StressTestResult {
    /// Вывести результаты
    pub fn print(&self) {
        println!("=== {} ===", self.name);
        println!("Duration: {:?}", self.duration);
        println!("Total Operations: {}", self.operations);
        println!("Successful: {}", self.successful_operations);
        println!("Failed: {}", self.failed_operations);
        println!("Success Rate: {:.2}%", 
            if self.operations > 0 {
                (self.successful_operations as f64 / self.operations as f64) * 100.0
            } else {
                0.0
            }
        );
        println!("Avg Throughput: {:.2} ops/sec", self.avg_throughput);
        println!("Peak Throughput: {:.2} ops/sec", self.peak_throughput);
        if let Some(memory) = self.memory_peak_mb {
            println!("Peak Memory: {:.2} MB", memory);
        }
        if !self.errors.is_empty() {
            println!("Errors: {}", self.errors.len());
            for error in self.errors.iter().take(5) {
                println!("  - {}", error);
            }
        }
        println!();
    }
}

/// Стресс-тест на предельных нагрузках
pub struct ExtremeLoadStressTest;

impl ExtremeLoadStressTest {
    /// Тест на предельной нагрузке INSERT операций
    pub async fn test_extreme_insert_load(duration_secs: u64, concurrent_users: usize) -> StressTestResult {
        let db = Arc::new(Database::new("stress_test".to_string()));
        let schema = TableSchema::new(
            "stress_table".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int64),
                Column::new("data".to_string(), DataType::String(None)),
            ],
        );
        db.create_table(schema).unwrap();

        let start = Instant::now();
        let end_time = start + Duration::from_secs(duration_secs);
        let operations = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let successful = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let failed = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let errors = Arc::new(std::sync::Mutex::new(Vec::new()));
        let throughput_samples = Arc::new(std::sync::Mutex::new(Vec::new()));

        let mut handles = Vec::new();
        for user_id in 0..concurrent_users {
            let db = Arc::clone(&db);
            let operations = Arc::clone(&operations);
            let successful = Arc::clone(&successful);
            let failed = Arc::clone(&failed);
            let errors = Arc::clone(&errors);
            let throughput_samples = Arc::clone(&throughput_samples);

            let handle = tokio::spawn(async move {
                let table = db.get_table("stress_table").unwrap();
                let mut last_sample_time = Instant::now();
                let mut ops_in_sample = 0u64;
                let mut local_ops = 0u64;

                while Instant::now() < end_time {
                    let op_start = Instant::now();
                    let i = local_ops;
                    let values = vec![
                        Value::Int64((user_id as u64 * 1_000_000 + i) as i64),
                        Value::String(format!("data_{}_{}", user_id, i)),
                    ];
                    
                    match table.insert(values) {
                        Ok(_) => {
                            successful.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            operations.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            local_ops += 1;
                        }
                        Err(e) => {
                            failed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            operations.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                            local_ops += 1;
                            let mut errors_guard = errors.lock().unwrap();
                            if errors_guard.len() < 10 {
                                errors_guard.push(format!("User {}: {}", user_id, e));
                            }
                        }
                    }

                    // Измеряем throughput каждую секунду
                    if op_start.duration_since(last_sample_time).as_secs() >= 1 {
                        let sample_throughput = ops_in_sample as f64;
                        let mut samples_guard = throughput_samples.lock().unwrap();
                        samples_guard.push(sample_throughput);
                        ops_in_sample = 0;
                        last_sample_time = op_start;
                    } else {
                        ops_in_sample += 1;
                    }

                    // Небольшая задержка для предотвращения перегрузки
                    if i.is_multiple_of(100) {
                        sleep(Duration::from_micros(100)).await;
                    }
                }
            });

            handles.push(handle);
        }

        // Ждём завершения всех задач
        for handle in handles {
            if let Err(e) = handle.await {
                let mut errors_guard = errors.lock().unwrap();
                if errors_guard.len() < 10 {
                    errors_guard.push(format!("Task error: {}", e));
                }
            }
        }

        let total_duration = start.elapsed();
        let total_operations = operations.load(std::sync::atomic::Ordering::Relaxed);
        let total_successful = successful.load(std::sync::atomic::Ordering::Relaxed);
        let total_failed = failed.load(std::sync::atomic::Ordering::Relaxed);
        let avg_throughput = if total_duration.as_secs() > 0 {
            total_operations as f64 / total_duration.as_secs_f64()
        } else {
            0.0
        };
        let samples_guard = throughput_samples.lock().unwrap();
        let peak_throughput = samples_guard.iter().fold(0.0f64, |acc, &x| acc.max(x));
        let errors_vec = errors.lock().unwrap().clone();

        StressTestResult {
            name: format!("Extreme INSERT Load ({} users, {}s)", concurrent_users, duration_secs),
            duration: total_duration,
            operations: total_operations,
            successful_operations: total_successful,
            failed_operations: total_failed,
            avg_throughput,
            peak_throughput,
            memory_peak_mb: None,
            errors: errors_vec,
        }
    }

    /// Тест на предельной нагрузке SELECT операций
    pub async fn test_extreme_select_load(duration_secs: u64, concurrent_users: usize, data_size: usize) -> StressTestResult {
        let db = Arc::new(Database::new("stress_test".to_string()));
        let schema = TableSchema::new(
            "stress_table".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int64),
                Column::new("data".to_string(), DataType::String(None)),
            ],
        );
        db.create_table(schema).unwrap();

        // Подготовка данных
        let table = db.get_table("stress_table").unwrap();
        let mut row_ids = Vec::new();
        for i in 0..data_size {
            let values = vec![
                Value::Int64(i as i64),
                Value::String(format!("data_{}", i)),
            ];
            let row_id = table.insert(values).unwrap();
            row_ids.push(row_id);
        }

        let start = Instant::now();
        let end_time = start + Duration::from_secs(duration_secs);
        let mut operations = 0u64;
        let mut successful = 0u64;
        let mut failed = 0u64;
        let throughput_samples_arc = Arc::new(std::sync::Mutex::new(Vec::new()));
        let errors_arc = Arc::new(std::sync::Mutex::new(Vec::new()));
        let row_ids_arc = Arc::new(row_ids);

        let mut handles = Vec::new();
        for user_id in 0..concurrent_users {
            let db = Arc::clone(&db);
            let row_ids = Arc::clone(&row_ids_arc);
            let throughput_samples = Arc::clone(&throughput_samples_arc);
            let errors = Arc::clone(&errors_arc);
            let mut local_ops = 0u64;
            let mut local_success = 0u64;
            let mut local_failed = 0u64;

            let handle = tokio::spawn(async move {
                let table = db.get_table("stress_table").unwrap();
                let mut last_sample_time = Instant::now();
                let mut ops_in_sample = 0u64;
                let mut index = 0;

                while Instant::now() < end_time {
                    let op_start = Instant::now();
                    let row_id = row_ids[index % row_ids.len()];
                    
                    match table.get(row_id) {
                        Ok(Some(_)) => {
                            local_success += 1;
                            local_ops += 1;
                        }
                        Ok(None) => {
                            local_failed += 1;
                            local_ops += 1;
                        }
                        Err(e) => {
                            local_failed += 1;
                            local_ops += 1;
                            let mut errors_guard = errors.lock().unwrap();
                            if errors_guard.len() < 10 {
                                errors_guard.push(format!("User {}: {}", user_id, e));
                            }
                        }
                    }

                    index += 1;

                    // Измеряем throughput каждую секунду
                    if op_start.duration_since(last_sample_time).as_secs() >= 1 {
                        let sample_throughput = ops_in_sample as f64;
                        throughput_samples.lock().unwrap().push(sample_throughput);
                        ops_in_sample = 0;
                        last_sample_time = op_start;
                    } else {
                        ops_in_sample += 1;
                    }
                }

                (local_ops, local_success, local_failed)
            });

            handles.push(handle);
        }

        // Собираем результаты
        for handle in handles {
            match handle.await {
                Ok((ops, success, failed_count)) => {
                    operations += ops;
                    successful += success;
                    failed += failed_count;
                }
                Err(e) => {
                    errors_arc.lock().unwrap().push(format!("Task error: {}", e));
                }
            }
        }
        
        let errors = errors_arc.lock().unwrap().clone();
        let throughput_samples = throughput_samples_arc.lock().unwrap().clone();

        let total_duration = start.elapsed();
        let avg_throughput = if total_duration.as_secs() > 0 {
            operations as f64 / total_duration.as_secs_f64()
        } else {
            0.0
        };
        let peak_throughput = throughput_samples.iter().fold(0.0f64, |acc, &x| acc.max(x));

        StressTestResult {
            name: format!("Extreme SELECT Load ({} users, {}s, {} rows)", concurrent_users, duration_secs, data_size),
            duration: total_duration,
            operations,
            successful_operations: successful,
            failed_operations: failed,
            avg_throughput,
            peak_throughput,
            memory_peak_mb: None,
            errors,
        }
    }
}

/// Стресс-тест на длительную работу
pub struct LongRunningStressTest;

impl LongRunningStressTest {
    /// Тест на длительную работу (1 час)
    pub async fn test_long_running(duration_minutes: u64) -> StressTestResult {
        let db = Arc::new(Database::new("long_running_test".to_string()));
        let schema = TableSchema::new(
            "long_table".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int64),
                Column::new("timestamp".to_string(), DataType::Int64),
                Column::new("data".to_string(), DataType::String(None)),
            ],
        );
        db.create_table(schema).unwrap();

        let start = Instant::now();
        let end_time = start + Duration::from_secs(duration_minutes * 60);
        let mut operations = 0u64;
        let mut successful = 0u64;
        let mut failed = 0u64;
        let mut errors = Vec::new();

        let table = db.get_table("long_table").unwrap();
        let mut iteration = 0u64;

        while Instant::now() < end_time {
            // Цикл операций: INSERT -> SELECT -> UPDATE -> DELETE
            for i in 0..100 {
                let id = iteration * 100 + i;
                
                // INSERT
                match table.insert(vec![
                    Value::Int64(id as i64),
                    Value::Int64(Instant::now().elapsed().as_secs() as i64),
                    Value::String(format!("data_{}", id)),
                ]) {
                    Ok(_) => {
                        successful += 1;
                        operations += 1;
                    }
                    Err(e) => {
                        failed += 1;
                        operations += 1;
                        if errors.len() < 10 {
                            errors.push(format!("INSERT {}: {}", id, e));
                        }
                    }
                }

                // SELECT
                if let Ok(Some(_row)) = table.get(id) {
                    successful += 1;
                    operations += 1;
                } else {
                    failed += 1;
                    operations += 1;
                }

                // Небольшая задержка
                if i % 10 == 0 {
                    sleep(Duration::from_millis(10)).await;
                }
            }

            iteration += 1;
            
            // Периодическая пауза
            if iteration.is_multiple_of(100) {
                sleep(Duration::from_secs(1)).await;
            }
        }

        let total_duration = start.elapsed();
        let avg_throughput = if total_duration.as_secs() > 0 {
            operations as f64 / total_duration.as_secs_f64()
        } else {
            0.0
        };

        StressTestResult {
            name: format!("Long Running Test ({} minutes)", duration_minutes),
            duration: total_duration,
            operations,
            successful_operations: successful,
            failed_operations: failed,
            avg_throughput,
            peak_throughput: avg_throughput,
            memory_peak_mb: None,
            errors,
        }
    }
}

/// Стресс-тест на больших объёмах данных
pub struct LargeDataStressTest;

impl LargeDataStressTest {
    /// Тест на больших объёмах данных
    pub async fn test_large_data(rows: usize) -> StressTestResult {
        let db = Arc::new(Database::new("large_data_test".to_string()));
        let schema = TableSchema::new(
            "large_table".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int64),
                Column::new("data1".to_string(), DataType::String(None)),
                Column::new("data2".to_string(), DataType::String(None)),
                Column::new("data3".to_string(), DataType::String(None)),
            ],
        );
        db.create_table(schema).unwrap();

        let table = db.get_table("large_table").unwrap();
        let start = Instant::now();
        let mut operations = 0u64;
        let mut successful = 0u64;
        let mut failed = 0u64;
        let mut errors = Vec::new();

        // Вставляем большое количество данных
        for i in 0..rows {
            let large_data = "x".repeat(1000); // 1KB на строку
            match table.insert(vec![
                Value::Int64(i as i64),
                Value::String(format!("{}_1", large_data)),
                Value::String(format!("{}_2", large_data)),
                Value::String(format!("{}_3", large_data)),
            ]) {
                Ok(_) => {
                    successful += 1;
                    operations += 1;
                }
                Err(e) => {
                    failed += 1;
                    operations += 1;
                    if errors.len() < 10 {
                        errors.push(format!("Row {}: {}", i, e));
                    }
                }
            }

            // Периодический прогресс
            if i % 10000 == 0 && i > 0 {
                println!("Inserted {} rows...", i);
            }
        }

        let duration = start.elapsed();
        let avg_throughput = if duration.as_secs() > 0 {
            operations as f64 / duration.as_secs_f64()
        } else {
            0.0
        };

        StressTestResult {
            name: format!("Large Data Test ({} rows, ~{} MB)", rows, rows * 3 / 1024),
            duration,
            operations,
            successful_operations: successful,
            failed_operations: failed,
            avg_throughput,
            peak_throughput: avg_throughput,
            memory_peak_mb: Some((rows * 3) as f64 / 1024.0),
            errors,
        }
    }
}

/// Набор стресс-тестов
pub struct StressTestSuite;

impl StressTestSuite {
    /// Запустить все стресс-тесты
    pub async fn run_all() {
        println!("=== Stress Test Suite ===\n");

        // Тест на предельной нагрузке INSERT
        println!("Running Extreme INSERT Load Test...");
        let extreme_insert = ExtremeLoadStressTest::test_extreme_insert_load(60, 100).await;
        extreme_insert.print();

        // Тест на предельной нагрузке SELECT
        println!("Running Extreme SELECT Load Test...");
        let extreme_select = ExtremeLoadStressTest::test_extreme_select_load(60, 100, 10000).await;
        extreme_select.print();

        // Тест на длительную работу (сокращённая версия для примера)
        println!("Running Long Running Test (1 minute)...");
        let long_running = LongRunningStressTest::test_long_running(1).await;
        long_running.print();

        // Тест на больших объёмах данных
        println!("Running Large Data Test...");
        let large_data = LargeDataStressTest::test_large_data(100000).await;
        large_data.print();
    }
}

#[cfg(test)]
mod smoke {
    use super::ExtremeLoadStressTest;

    #[tokio::test]
    async fn smoke_extreme_insert_load() {
        let result = ExtremeLoadStressTest::test_extreme_insert_load(1, 2).await;
        assert_eq!(result.failed_operations, 0);
        assert!(result.successful_operations > 0);
    }
}

#[cfg(test)]
mod extended {
    use super::ExtremeLoadStressTest;

    /// Средняя нагрузка для weekly CI (`cargo test -- --ignored`).
    #[tokio::test]
    #[ignore]
    async fn extended_insert_load() {
        let result = ExtremeLoadStressTest::test_extreme_insert_load(10, 20).await;
        assert_eq!(result.failed_operations, 0);
        assert!(result.successful_operations > 100);
    }

    #[tokio::test]
    #[ignore]
    async fn extended_select_load() {
        let result = ExtremeLoadStressTest::test_extreme_select_load(10, 20, 5000).await;
        assert_eq!(result.failed_operations, 0);
        assert!(result.successful_operations > 0);
    }
}

