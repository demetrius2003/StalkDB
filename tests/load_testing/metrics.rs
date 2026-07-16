//! Метрики для нагрузочного тестирования

use std::time::{Duration, Instant};
use std::sync::{Arc, Mutex};
use std::collections::VecDeque;

/// Метрики производительности
#[derive(Debug, Clone)]
pub struct PerformanceMetrics {
    pub total_requests: u64,
    pub successful_requests: u64,
    pub failed_requests: u64,
    pub total_duration: Duration,
    pub min_latency: Duration,
    pub max_latency: Duration,
    pub avg_latency: Duration,
    pub p50_latency: Duration,
    pub p95_latency: Duration,
    pub p99_latency: Duration,
    pub requests_per_second: f64,
}

/// Сборщик метрик
pub struct MetricsCollector {
    latencies: Arc<Mutex<VecDeque<Duration>>>,
    start_time: Instant,
    total_requests: Arc<Mutex<u64>>,
    successful_requests: Arc<Mutex<u64>>,
    failed_requests: Arc<Mutex<u64>>,
}

impl MetricsCollector {
    /// Создать новый сборщик метрик
    pub fn new() -> Self {
        Self {
            latencies: Arc::new(Mutex::new(VecDeque::new())),
            start_time: Instant::now(),
            total_requests: Arc::new(Mutex::new(0)),
            successful_requests: Arc::new(Mutex::new(0)),
            failed_requests: Arc::new(Mutex::new(0)),
        }
    }

    /// Записать метрику запроса
    pub fn record_request(&self, latency: Duration, success: bool) {
        let mut total = self.total_requests.lock().unwrap();
        *total += 1;
        drop(total);

        if success {
            let mut success_count = self.successful_requests.lock().unwrap();
            *success_count += 1;
        } else {
            let mut failed_count = self.failed_requests.lock().unwrap();
            *failed_count += 1;
        }

        let mut latencies = self.latencies.lock().unwrap();
        latencies.push_back(latency);
        
        // Ограничиваем размер для экономии памяти
        if latencies.len() > 100000 {
            latencies.pop_front();
        }
    }

    /// Получить итоговые метрики
    pub fn get_metrics(&self) -> PerformanceMetrics {
        let total_requests = *self.total_requests.lock().unwrap();
        let successful_requests = *self.successful_requests.lock().unwrap();
        let failed_requests = *self.failed_requests.lock().unwrap();
        let total_duration = self.start_time.elapsed();

        let latencies = self.latencies.lock().unwrap();
        let mut sorted_latencies: Vec<Duration> = latencies.iter().cloned().collect();
        sorted_latencies.sort();

        let min_latency = sorted_latencies.first().copied().unwrap_or(Duration::ZERO);
        let max_latency = sorted_latencies.last().copied().unwrap_or(Duration::ZERO);
        
        let avg_latency = if !sorted_latencies.is_empty() {
            let sum: Duration = sorted_latencies.iter().sum();
            sum / sorted_latencies.len() as u32
        } else {
            Duration::ZERO
        };

        let p50_latency = percentile(&sorted_latencies, 50.0);
        let p95_latency = percentile(&sorted_latencies, 95.0);
        let p99_latency = percentile(&sorted_latencies, 99.0);

        let requests_per_second = if total_duration.as_secs() > 0 {
            total_requests as f64 / total_duration.as_secs_f64()
        } else {
            0.0
        };

        PerformanceMetrics {
            total_requests,
            successful_requests,
            failed_requests,
            total_duration,
            min_latency,
            max_latency,
            avg_latency,
            p50_latency,
            p95_latency,
            p99_latency,
            requests_per_second,
        }
    }

    /// Сбросить метрики
    pub fn reset(&mut self) {
        let mut latencies = self.latencies.lock().unwrap();
        latencies.clear();
        drop(latencies);

        *self.total_requests.lock().unwrap() = 0;
        *self.successful_requests.lock().unwrap() = 0;
        *self.failed_requests.lock().unwrap() = 0;
        self.start_time = Instant::now();
    }
}

impl Default for MetricsCollector {
    fn default() -> Self {
        Self::new()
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

impl PerformanceMetrics {
    /// Вывести метрики в читаемом формате
    pub fn print(&self) {
        println!("=== Performance Metrics ===");
        println!("Total Requests: {}", self.total_requests);
        println!("Successful: {}", self.successful_requests);
        println!("Failed: {}", self.failed_requests);
        println!("Total Duration: {:?}", self.total_duration);
        println!("Requests/sec: {:.2}", self.requests_per_second);
        println!("\nLatency:");
        println!("  Min: {:?}", self.min_latency);
        println!("  Max: {:?}", self.max_latency);
        println!("  Avg: {:?}", self.avg_latency);
        println!("  P50: {:?}", self.p50_latency);
        println!("  P95: {:?}", self.p95_latency);
        println!("  P99: {:?}", self.p99_latency);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_metrics_collector() {
        let collector = MetricsCollector::new();
        
        collector.record_request(Duration::from_millis(100), true);
        collector.record_request(Duration::from_millis(200), true);
        collector.record_request(Duration::from_millis(150), false);
        
        let metrics = collector.get_metrics();
        assert_eq!(metrics.total_requests, 3);
        assert_eq!(metrics.successful_requests, 2);
        assert_eq!(metrics.failed_requests, 1);
    }
}

