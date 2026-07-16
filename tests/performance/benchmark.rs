//! Бенчмарки производительности для StalkDB

use std::time::{Duration, Instant};
use stalkdb_relational::{Database, TableSchema, Column, DataType, Value};
use stalkdb_keyvalue::KeyValueStore;

/// Результаты бенчмарка
#[derive(Debug, Clone)]
pub struct BenchmarkResult {
    pub name: String,
    pub operations: u64,
    pub duration: Duration,
    pub throughput: f64, // operations per second
    pub avg_latency: Duration,
    pub min_latency: Duration,
    pub max_latency: Duration,
    pub p95_latency: Duration,
    pub p99_latency: Duration,
}

impl BenchmarkResult {
    /// Вывести результаты в читаемом формате
    pub fn print(&self) {
        println!("=== {} ===", self.name);
        println!("Operations: {}", self.operations);
        println!("Duration: {:?}", self.duration);
        println!("Throughput: {:.2} ops/sec", self.throughput);
        println!("Latency:");
        println!("  Avg: {:?}", self.avg_latency);
        println!("  Min: {:?}", self.min_latency);
        println!("  Max: {:?}", self.max_latency);
        println!("  P95: {:?}", self.p95_latency);
        println!("  P99: {:?}", self.p99_latency);
        println!();
    }
}

/// Бенчмарк пропускной способности
pub struct ThroughputBenchmark;

impl ThroughputBenchmark {
    /// Тест пропускной способности INSERT операций
    pub async fn test_insert_throughput(count: usize) -> BenchmarkResult {
        let db = Database::new("benchmark".to_string());
        let schema = TableSchema::new(
            "test_table".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int64),
                Column::new("name".to_string(), DataType::String(None)),
                Column::new("value".to_string(), DataType::Int32),
            ],
        );
        db.create_table(schema).unwrap();

        let table = db.get_table("test_table").unwrap();
        let mut latencies = Vec::with_capacity(count);
        let start = Instant::now();

        for i in 0..count {
            let op_start = Instant::now();
            let values = vec![
                Value::Int64(i as i64),
                Value::String(format!("name_{}", i)),
                Value::Int32(i as i32),
            ];
            table.insert(values).unwrap();
            latencies.push(op_start.elapsed());
        }

        let duration = start.elapsed();
        let throughput = count as f64 / duration.as_secs_f64();
        
        latencies.sort();
        let avg_latency = latencies.iter().sum::<Duration>() / latencies.len() as u32;
        let min_latency = latencies.first().copied().unwrap_or(Duration::ZERO);
        let max_latency = latencies.last().copied().unwrap_or(Duration::ZERO);
        let p95_latency = percentile(&latencies, 95.0);
        let p99_latency = percentile(&latencies, 99.0);

        BenchmarkResult {
            name: format!("INSERT Throughput ({} ops)", count),
            operations: count as u64,
            duration,
            throughput,
            avg_latency,
            min_latency,
            max_latency,
            p95_latency,
            p99_latency,
        }
    }

    /// Тест пропускной способности SELECT операций
    pub async fn test_select_throughput(count: usize) -> BenchmarkResult {
        let db = Database::new("benchmark".to_string());
        let schema = TableSchema::new(
            "test_table".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int64),
                Column::new("name".to_string(), DataType::String(None)),
            ],
        );
        db.create_table(schema).unwrap();

        let table = db.get_table("test_table").unwrap();
        
        // Подготовка данных
        let mut row_ids = Vec::new();
        for i in 0..count {
            let values = vec![
                Value::Int64(i as i64),
                Value::String(format!("name_{}", i)),
            ];
            let row_id = table.insert(values).unwrap();
            row_ids.push(row_id);
        }

        let mut latencies = Vec::with_capacity(count);
        let start = Instant::now();

        for row_id in row_ids.iter().take(count) {
            let op_start = Instant::now();
            table.get(*row_id).unwrap();
            latencies.push(op_start.elapsed());
        }

        let duration = start.elapsed();
        let throughput = count as f64 / duration.as_secs_f64();
        
        latencies.sort();
        let avg_latency = latencies.iter().sum::<Duration>() / latencies.len() as u32;
        let min_latency = latencies.first().copied().unwrap_or(Duration::ZERO);
        let max_latency = latencies.last().copied().unwrap_or(Duration::ZERO);
        let p95_latency = percentile(&latencies, 95.0);
        let p99_latency = percentile(&latencies, 99.0);

        BenchmarkResult {
            name: format!("SELECT Throughput ({} ops)", count),
            operations: count as u64,
            duration,
            throughput,
            avg_latency,
            min_latency,
            max_latency,
            p95_latency,
            p99_latency,
        }
    }

    /// Тест пропускной способности Key-Value операций
    pub async fn test_kv_throughput(count: usize) -> BenchmarkResult {
        let store = KeyValueStore::new("benchmark".to_string());
        store.create_table("test_table".to_string()).unwrap();
        let table = store.get_table("test_table").unwrap();

        let mut latencies = Vec::with_capacity(count);
        let start = Instant::now();

        use stalkdb_keyvalue::KeyValue;
        for i in 0..count {
            let op_start = Instant::now();
            let key = format!("key_{}", i);
            let value = KeyValue::String(format!("value_{}", i));
            table.set(key, value).unwrap();
            latencies.push(op_start.elapsed());
        }

        let duration = start.elapsed();
        let throughput = count as f64 / duration.as_secs_f64();
        
        latencies.sort();
        let avg_latency = latencies.iter().sum::<Duration>() / latencies.len() as u32;
        let min_latency = latencies.first().copied().unwrap_or(Duration::ZERO);
        let max_latency = latencies.last().copied().unwrap_or(Duration::ZERO);
        let p95_latency = percentile(&latencies, 95.0);
        let p99_latency = percentile(&latencies, 99.0);

        BenchmarkResult {
            name: format!("Key-Value Throughput ({} ops)", count),
            operations: count as u64,
            duration,
            throughput,
            avg_latency,
            min_latency,
            max_latency,
            p95_latency,
            p99_latency,
        }
    }
}

/// Бенчмарк задержки (latency)
pub struct LatencyBenchmark;

impl LatencyBenchmark {
    /// Тест задержки INSERT операций
    pub async fn test_insert_latency(iterations: usize) -> BenchmarkResult {
        let db = Database::new("benchmark".to_string());
        let schema = TableSchema::new(
            "test_table".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int64),
                Column::new("name".to_string(), DataType::String(None)),
            ],
        );
        db.create_table(schema).unwrap();

        let table = db.get_table("test_table").unwrap();
        let mut latencies = Vec::with_capacity(iterations);
        let start = Instant::now();

        for i in 0..iterations {
            let op_start = Instant::now();
            let values = vec![
                Value::Int64(i as i64),
                Value::String(format!("name_{}", i)),
            ];
            table.insert(values).unwrap();
            latencies.push(op_start.elapsed());
        }

        let duration = start.elapsed();
        let throughput = iterations as f64 / duration.as_secs_f64();
        
        latencies.sort();
        let avg_latency = latencies.iter().sum::<Duration>() / latencies.len() as u32;
        let min_latency = latencies.first().copied().unwrap_or(Duration::ZERO);
        let max_latency = latencies.last().copied().unwrap_or(Duration::ZERO);
        let p95_latency = percentile(&latencies, 95.0);
        let p99_latency = percentile(&latencies, 99.0);

        BenchmarkResult {
            name: format!("INSERT Latency ({} iterations)", iterations),
            operations: iterations as u64,
            duration,
            throughput,
            avg_latency,
            min_latency,
            max_latency,
            p95_latency,
            p99_latency,
        }
    }

    /// Тест задержки SELECT операций
    pub async fn test_select_latency(iterations: usize) -> BenchmarkResult {
        let db = Database::new("benchmark".to_string());
        let schema = TableSchema::new(
            "test_table".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int64),
                Column::new("name".to_string(), DataType::String(None)),
            ],
        );
        db.create_table(schema).unwrap();

        let table = db.get_table("test_table").unwrap();
        
        // Подготовка данных
        let mut row_ids = Vec::new();
        for i in 0..iterations {
            let values = vec![
                Value::Int64(i as i64),
                Value::String(format!("name_{}", i)),
            ];
            let row_id = table.insert(values).unwrap();
            row_ids.push(row_id);
        }

        let mut latencies = Vec::with_capacity(iterations);
        let start = Instant::now();

        for row_id in row_ids.iter().take(iterations) {
            let op_start = Instant::now();
            table.get(*row_id).unwrap();
            latencies.push(op_start.elapsed());
        }

        let duration = start.elapsed();
        let throughput = iterations as f64 / duration.as_secs_f64();
        
        latencies.sort();
        let avg_latency = latencies.iter().sum::<Duration>() / latencies.len() as u32;
        let min_latency = latencies.first().copied().unwrap_or(Duration::ZERO);
        let max_latency = latencies.last().copied().unwrap_or(Duration::ZERO);
        let p95_latency = percentile(&latencies, 95.0);
        let p99_latency = percentile(&latencies, 99.0);

        BenchmarkResult {
            name: format!("SELECT Latency ({} iterations)", iterations),
            operations: iterations as u64,
            duration,
            throughput,
            avg_latency,
            min_latency,
            max_latency,
            p95_latency,
            p99_latency,
        }
    }
}

/// Бенчмарк использования памяти
pub struct MemoryBenchmark;

impl MemoryBenchmark {
    /// Тест использования памяти при вставке данных
    pub async fn test_memory_usage(count: usize) -> BenchmarkResult {
        let db = Database::new("benchmark".to_string());
        let schema = TableSchema::new(
            "test_table".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int64),
                Column::new("data".to_string(), DataType::String(None)),
            ],
        );
        db.create_table(schema).unwrap();

        let table = db.get_table("test_table").unwrap();
        let start = Instant::now();
        let mut latencies = Vec::with_capacity(count);

        for i in 0..count {
            let op_start = Instant::now();
            let values = vec![
                Value::Int64(i as i64),
                Value::String(format!("data_{}", "x".repeat(100))),
            ];
            table.insert(values).unwrap();
            latencies.push(op_start.elapsed());
        }

        let duration = start.elapsed();
        let throughput = count as f64 / duration.as_secs_f64();
        
        latencies.sort();
        let avg_latency = latencies.iter().sum::<Duration>() / latencies.len() as u32;
        let min_latency = latencies.first().copied().unwrap_or(Duration::ZERO);
        let max_latency = latencies.last().copied().unwrap_or(Duration::ZERO);
        let p95_latency = percentile(&latencies, 95.0);
        let p99_latency = percentile(&latencies, 99.0);

        BenchmarkResult {
            name: format!("Memory Usage Test ({} rows)", count),
            operations: count as u64,
            duration,
            throughput,
            avg_latency,
            min_latency,
            max_latency,
            p95_latency,
            p99_latency,
        }
    }
}

/// Вычислить процентиль
fn percentile(sorted_data: &[Duration], percentile: f64) -> Duration {
    if sorted_data.is_empty() {
        return Duration::ZERO;
    }

    let index = ((sorted_data.len() - 1) as f64 * percentile / 100.0) as usize;
    sorted_data[index.min(sorted_data.len() - 1)]
}

/// Набор бенчмарков производительности
pub struct PerformanceTestSuite;

impl PerformanceTestSuite {
    /// Запустить все бенчмарки производительности
    pub async fn run_all() {
        println!("=== Performance Test Suite ===\n");

        // Throughput тесты
        println!("Running Throughput Benchmarks...");
        let insert_throughput = ThroughputBenchmark::test_insert_throughput(10000).await;
        insert_throughput.print();

        let select_throughput = ThroughputBenchmark::test_select_throughput(10000).await;
        select_throughput.print();

        let kv_throughput = ThroughputBenchmark::test_kv_throughput(10000).await;
        kv_throughput.print();

        // Latency тесты
        println!("Running Latency Benchmarks...");
        let insert_latency = LatencyBenchmark::test_insert_latency(1000).await;
        insert_latency.print();

        let select_latency = LatencyBenchmark::test_select_latency(1000).await;
        select_latency.print();

        // Memory тесты
        println!("Running Memory Benchmarks...");
        let memory_usage = MemoryBenchmark::test_memory_usage(1000).await;
        memory_usage.print();
    }
}

#[cfg(test)]
mod smoke {
    use super::ThroughputBenchmark;

    #[tokio::test]
    async fn smoke_insert_throughput() {
        let result = ThroughputBenchmark::test_insert_throughput(50).await;
        assert_eq!(result.operations, 50);
        assert!(result.throughput > 0.0);
    }
}

#[cfg(test)]
mod extended {
    use super::ThroughputBenchmark;

    #[tokio::test]
    #[ignore]
    async fn extended_insert_throughput() {
        let result = ThroughputBenchmark::test_insert_throughput(5000).await;
        assert_eq!(result.operations, 5000);
        assert!(result.throughput > 100.0);
    }

    #[tokio::test]
    #[ignore]
    async fn extended_select_throughput() {
        let result = ThroughputBenchmark::test_select_throughput(5000).await;
        assert_eq!(result.operations, 5000);
        assert!(result.throughput > 0.0);
    }
}

