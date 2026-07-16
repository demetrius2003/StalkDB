//! Logging и мониторинг для StalkDB

use tracing::info;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicU64, Ordering};

/// Инициализация логирования
pub fn init_logging(level: &str) {
    let filter = match level {
        "trace" => tracing::Level::TRACE,
        "debug" => tracing::Level::DEBUG,
        "info" => tracing::Level::INFO,
        "warn" => tracing::Level::WARN,
        "error" => tracing::Level::ERROR,
        _ => tracing::Level::INFO,
    };

    tracing_subscriber::fmt()
        .with_max_level(filter)
        .init();

    info!("Logging initialized with level: {}", level);
}

/// Метрики для мониторинга
pub struct Metrics {
    counters: Arc<Mutex<HashMap<String, AtomicU64>>>,
    gauges: Arc<Mutex<HashMap<String, AtomicU64>>>,
}

impl Metrics {
    pub fn new() -> Self {
        Self {
            counters: Arc::new(Mutex::new(HashMap::new())),
            gauges: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Увеличить счётчик
    pub fn increment(&self, name: &str, value: u64) {
        let mut counters = self.counters.lock().unwrap();
        let counter = counters.entry(name.to_string())
            .or_insert_with(|| AtomicU64::new(0));
        counter.fetch_add(value, Ordering::Relaxed);
    }

    /// Установить значение gauge
    pub fn set_gauge(&self, name: &str, value: u64) {
        let mut gauges = self.gauges.lock().unwrap();
        let gauge = gauges.entry(name.to_string())
            .or_insert_with(|| AtomicU64::new(0));
        gauge.store(value, Ordering::Relaxed);
    }

    /// Получить значение счётчика
    pub fn get_counter(&self, name: &str) -> u64 {
        let counters = self.counters.lock().unwrap();
        counters.get(name)
            .map(|c| c.load(Ordering::Relaxed))
            .unwrap_or(0)
    }

    /// Получить значение gauge
    pub fn get_gauge(&self, name: &str) -> u64 {
        let gauges = self.gauges.lock().unwrap();
        gauges.get(name)
            .map(|g| g.load(Ordering::Relaxed))
            .unwrap_or(0)
    }

    /// Экспортировать метрики в Prometheus формате
    pub fn export_prometheus(&self) -> String {
        let mut output = String::new();
        
        // Экспортируем счётчики
        let counters = self.counters.lock().unwrap();
        for (name, value) in counters.iter() {
            output.push_str(&format!("# TYPE {} counter\n", name));
            output.push_str(&format!("{} {}\n", name, value.load(Ordering::Relaxed)));
        }
        
        // Экспортируем gauges
        let gauges = self.gauges.lock().unwrap();
        for (name, value) in gauges.iter() {
            output.push_str(&format!("# TYPE {} gauge\n", name));
            output.push_str(&format!("{} {}\n", name, value.load(Ordering::Relaxed)));
        }
        
        output
    }
}

impl Default for Metrics {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tracing::{debug, info};

    #[test]
    fn test_logging_init() {
        init_logging("debug");
        debug!("Test debug message");
        info!("Test info message");
    }

    #[test]
    fn test_metrics() {
        let metrics = Metrics::new();
        
        metrics.increment("requests", 1);
        metrics.increment("requests", 2);
        assert_eq!(metrics.get_counter("requests"), 3);
        
        metrics.set_gauge("active_connections", 10);
        assert_eq!(metrics.get_gauge("active_connections"), 10);
    }
}

