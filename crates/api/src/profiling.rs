//! Профилирование производительности для StalkDB
//! Инструменты для анализа производительности и выявления узких мест

use std::time::{Duration, Instant};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use serde::{Serialize, Deserialize};

/// Метрика производительности
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PerformanceMetric {
    /// Имя метрики
    pub name: String,
    /// Общее время выполнения
    pub duration: Duration,
    /// Количество вызовов
    pub count: u64,
    /// Среднее время выполнения
    pub avg_duration: Duration,
    /// Минимальное время выполнения
    pub min_duration: Duration,
    /// Максимальное время выполнения
    pub max_duration: Duration,
    /// Процентили (p50, p95, p99)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub percentiles: Option<Percentiles>,
    /// История измерений (для вычисления процентилей)
    #[serde(skip)]
    durations: Vec<Duration>,
    /// Дополнительные данные
    pub metadata: HashMap<String, String>,
}

/// Процентили времени выполнения
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Percentiles {
    /// 50-й процентиль (медиана)
    pub p50: Duration,
    /// 95-й процентиль
    pub p95: Duration,
    /// 99-й процентиль
    pub p99: Duration,
}

impl PerformanceMetric {
    fn new(name: String) -> Self {
        Self {
            name,
            duration: Duration::ZERO,
            count: 0,
            avg_duration: Duration::ZERO,
            min_duration: Duration::MAX,
            max_duration: Duration::ZERO,
            percentiles: None,
            durations: Vec::new(),
            metadata: HashMap::new(),
        }
    }

    fn add_duration(&mut self, duration: Duration) {
        self.duration += duration;
        self.count += 1;
        self.avg_duration = Duration::from_nanos((self.duration.as_nanos() as u64) / self.count);
        self.min_duration = self.min_duration.min(duration);
        self.max_duration = self.max_duration.max(duration);
        
        // Храним последние 1000 измерений для вычисления процентилей
        self.durations.push(duration);
        if self.durations.len() > 1000 {
            self.durations.remove(0);
        }
        
        // Пересчитываем процентили каждые 100 измерений или если их меньше 100
        if self.durations.len().is_multiple_of(100) || self.durations.len() < 100 {
            self.update_percentiles();
        }
    }

    fn update_percentiles(&mut self) {
        if self.durations.is_empty() {
            return;
        }

        let mut sorted = self.durations.clone();
        sorted.sort();

        let len = sorted.len();
        let p50_idx = (len as f64 * 0.50) as usize;
        let p95_idx = (len as f64 * 0.95) as usize;
        let p99_idx = (len as f64 * 0.99) as usize;

        self.percentiles = Some(Percentiles {
            p50: sorted[p50_idx.min(len - 1)],
            p95: sorted[p95_idx.min(len - 1)],
            p99: sorted[p99_idx.min(len - 1)],
        });
    }
}

/// Профилировщик производительности
pub struct Profiler {
    /// Метрики производительности
    metrics: Arc<RwLock<HashMap<String, PerformanceMetric>>>,
    /// Включено ли профилирование
    enabled: bool,
}

impl Profiler {
    /// Создать новый профилировщик
    pub fn new(enabled: bool) -> Self {
        Self {
            metrics: Arc::new(RwLock::new(HashMap::new())),
            enabled,
        }
    }

    /// Измерить время выполнения операции
    pub async fn measure<F, R>(&self, name: &str, f: F) -> R
    where
        F: FnOnce() -> R,
    {
        if !self.enabled {
            return f();
        }

        let start = Instant::now();
        let result = f();
        let duration = start.elapsed();

        self.record_metric(name, duration, HashMap::new()).await;

        result
    }

    /// Измерить время выполнения асинхронной операции
    pub async fn measure_async<F, Fut, R>(&self, name: &str, f: F) -> R
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = R>,
    {
        if !self.enabled {
            return f().await;
        }

        let start = Instant::now();
        let result = f().await;
        let duration = start.elapsed();

        self.record_metric(name, duration, HashMap::new()).await;

        result
    }

    /// Записать метрику
    async fn record_metric(
        &self,
        name: &str,
        duration: Duration,
        metadata: HashMap<String, String>,
    ) {
        let mut metrics = self.metrics.write().await;
        let metric = metrics.entry(name.to_string()).or_insert_with(|| {
            PerformanceMetric::new(name.to_string())
        });

        metric.add_duration(duration);
        
        // Обновляем метаданные
        for (key, value) in metadata {
            metric.metadata.insert(key, value);
        }
    }

    /// Получить метрику по имени
    pub async fn get_metric(&self, name: &str) -> Option<PerformanceMetric> {
        let metrics = self.metrics.read().await;
        metrics.get(name).cloned()
    }

    /// Получить все метрики
    pub async fn get_all_metrics(&self) -> Vec<PerformanceMetric> {
        let metrics = self.metrics.read().await;
        metrics.values().cloned().collect()
    }

    /// Получить метрики, отсортированные по времени выполнения
    pub async fn get_sorted_metrics(&self) -> Vec<PerformanceMetric> {
        let mut metrics = self.get_all_metrics().await;
        metrics.sort_by(|a, b| b.avg_duration.cmp(&a.avg_duration));
        metrics
    }

    /// Очистить все метрики
    pub async fn clear_metrics(&self) {
        let mut metrics = self.metrics.write().await;
        metrics.clear();
    }

    /// Сбросить метрику по имени
    pub async fn reset_metric(&self, name: &str) {
        let mut metrics = self.metrics.write().await;
        metrics.remove(name);
    }

    /// Включить профилирование
    pub fn enable(&mut self) {
        self.enabled = true;
    }

    /// Выключить профилирование
    pub fn disable(&mut self) {
        self.enabled = false;
    }

    /// Проверить, включено ли профилирование
    pub fn is_enabled(&self) -> bool {
        self.enabled
    }

    /// Получить статистику профилирования
    pub async fn get_stats(&self) -> ProfilingStats {
        let metrics = self.metrics.read().await;
        let total_operations = metrics.values().map(|m| m.count).sum();
        let total_duration: Duration = metrics.values().map(|m| m.duration).sum();
        
        ProfilingStats {
            total_metrics: metrics.len(),
            total_operations,
            total_duration,
            enabled: self.enabled,
        }
    }

    /// Выявить узкие места (bottlenecks)
    /// Возвращает метрики, которые превышают заданный порог по среднему времени выполнения
    pub async fn identify_bottlenecks(&self, threshold_ms: u64) -> Vec<Bottleneck> {
        let metrics = self.metrics.read().await;
        let threshold = Duration::from_millis(threshold_ms);
        let mut bottlenecks = Vec::new();

        for metric in metrics.values() {
            if metric.avg_duration > threshold {
                bottlenecks.push(Bottleneck {
                    name: metric.name.clone(),
                    avg_duration: metric.avg_duration,
                    count: metric.count,
                    total_duration: metric.duration,
                    severity: if metric.avg_duration > threshold * 10 {
                        BottleneckSeverity::Critical
                    } else if metric.avg_duration > threshold * 5 {
                        BottleneckSeverity::High
                    } else {
                        BottleneckSeverity::Medium
                    },
                });
            }
        }

        bottlenecks.sort_by(|a, b| b.avg_duration.cmp(&a.avg_duration));
        bottlenecks
    }

    /// Получить топ-N самых медленных операций
    pub async fn get_top_operations(&self, n: usize) -> Vec<PerformanceMetric> {
        let mut metrics = self.get_all_metrics().await;
        metrics.sort_by(|a, b| b.avg_duration.cmp(&a.avg_duration));
        metrics.into_iter().take(n).collect()
    }

    /// Экспортировать все метрики в JSON
    pub async fn export_json(&self) -> Result<String, serde_json::Error> {
        let metrics = self.get_all_metrics().await;
        serde_json::to_string_pretty(&metrics)
    }

    /// Экспортировать узкие места в JSON
    pub async fn export_bottlenecks_json(&self, threshold_ms: u64) -> Result<String, serde_json::Error> {
        let bottlenecks = self.identify_bottlenecks(threshold_ms).await;
        serde_json::to_string_pretty(&bottlenecks)
    }

    /// Получить критичные пути (critical paths)
    /// Критичные пути - это последовательности операций, которые занимают наибольшее время
    pub async fn get_critical_paths(&self) -> Vec<CriticalPath> {
        let metrics = self.get_all_metrics().await;
        let mut paths = Vec::new();

        // Группируем метрики по префиксам (например, "query.parse", "query.execute")
        let mut path_groups: HashMap<String, Vec<&PerformanceMetric>> = HashMap::new();
        
        for metric in &metrics {
            if let Some(dot_pos) = metric.name.find('.') {
                let prefix = metric.name[..dot_pos].to_string();
                path_groups.entry(prefix).or_default().push(metric);
            } else {
                // Метрики без префикса считаем отдельными путями
                paths.push(CriticalPath {
                    name: metric.name.clone(),
                    total_duration: metric.duration,
                    operation_count: metric.count,
                    avg_duration: metric.avg_duration,
                });
            }
        }

        // Для каждой группы вычисляем общее время
        for (prefix, group_metrics) in path_groups {
            let total_duration: Duration = group_metrics.iter().map(|m| m.duration).sum();
            let total_count: u64 = group_metrics.iter().map(|m| m.count).sum();
            let avg_duration = if total_count > 0 {
                Duration::from_nanos((total_duration.as_nanos() as u64) / total_count)
            } else {
                Duration::ZERO
            };

            paths.push(CriticalPath {
                name: prefix,
                total_duration,
                operation_count: total_count,
                avg_duration,
            });
        }

        paths.sort_by(|a, b| b.total_duration.cmp(&a.total_duration));
        paths
    }
}

/// Статистика профилирования
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProfilingStats {
    /// Общее количество метрик
    pub total_metrics: usize,
    /// Общее количество операций
    pub total_operations: u64,
    /// Общее время выполнения
    pub total_duration: Duration,
    /// Включено ли профилирование
    pub enabled: bool,
}

/// Узкое место (bottleneck)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bottleneck {
    /// Имя операции
    pub name: String,
    /// Среднее время выполнения
    pub avg_duration: Duration,
    /// Количество вызовов
    pub count: u64,
    /// Общее время выполнения
    pub total_duration: Duration,
    /// Серьёзность узкого места
    pub severity: BottleneckSeverity,
}

/// Серьёзность узкого места
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BottleneckSeverity {
    /// Средняя серьёзность (в 5-10 раз превышает порог)
    Medium,
    /// Высокая серьёзность (в 10+ раз превышает порог)
    High,
    /// Критическая серьёзность (в 20+ раз превышает порог)
    Critical,
}

/// Критичный путь (critical path)
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CriticalPath {
    /// Имя пути (префикс или имя операции)
    pub name: String,
    /// Общее время выполнения
    pub total_duration: Duration,
    /// Количество операций
    pub operation_count: u64,
    /// Среднее время выполнения операции
    pub avg_duration: Duration,
}

impl Default for Profiler {
    fn default() -> Self {
        Self::new(true)
    }
}

/// Макрос для профилирования синхронного блока кода
#[macro_export]
macro_rules! profile {
    ($profiler:expr, $name:expr, $block:block) => {
        $profiler.measure($name, || $block)
    };
}

/// Макрос для профилирования асинхронного блока кода
#[macro_export]
macro_rules! profile_async {
    ($profiler:expr, $name:expr, $block:block) => {
        $profiler.measure_async($name, || async $block).await
    };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn test_profiler_creation() {
        let profiler = Profiler::new(true);
        assert!(profiler.is_enabled());
    }

    #[tokio::test]
    async fn test_measure_operation() {
        let profiler = Profiler::new(true);
        
        profiler.measure("test_operation", || {
            std::thread::sleep(Duration::from_millis(10));
        }).await;

        let metric = profiler.get_metric("test_operation").await;
        assert!(metric.is_some());
        let metric = metric.unwrap();
        assert_eq!(metric.count, 1);
        assert!(metric.duration >= Duration::from_millis(10));
    }

    #[tokio::test]
    async fn test_measure_multiple_times() {
        let profiler = Profiler::new(true);
        
        for _ in 0..5 {
            profiler.measure("test_operation", || {
                std::thread::sleep(Duration::from_millis(1));
            }).await;
        }

        let metric = profiler.get_metric("test_operation").await;
        assert!(metric.is_some());
        let metric = metric.unwrap();
        assert_eq!(metric.count, 5);
    }

    #[tokio::test]
    async fn test_profiler_disabled() {
        let mut profiler = Profiler::new(false);
        profiler.disable();
        
        profiler.measure("test_operation", || {
            std::thread::sleep(Duration::from_millis(10));
        }).await;

        let metric = profiler.get_metric("test_operation").await;
        assert!(metric.is_none());
    }

    #[tokio::test]
    async fn test_get_stats() {
        let profiler = Profiler::new(true);
        
        profiler.measure("test_operation", || {
            std::thread::sleep(Duration::from_millis(10));
        }).await;

        let stats = profiler.get_stats().await;
        assert_eq!(stats.total_metrics, 1);
        assert_eq!(stats.total_operations, 1);
    }

    #[tokio::test]
    async fn test_percentiles() {
        let profiler = Profiler::new(true);
        
        // Делаем несколько измерений с разным временем
        for i in 0..200 {
            let delay = Duration::from_millis(i as u64 % 100);
            profiler.measure("test_percentiles", || {
                std::thread::sleep(delay);
            }).await;
        }

        let metric = profiler.get_metric("test_percentiles").await;
        assert!(metric.is_some());
        let metric = metric.unwrap();
        assert!(metric.percentiles.is_some());
        
        let percentiles = metric.percentiles.unwrap();
        // p50 должен быть меньше p95, p95 меньше p99
        assert!(percentiles.p50 <= percentiles.p95);
        assert!(percentiles.p95 <= percentiles.p99);
    }

    #[tokio::test]
    async fn test_identify_bottlenecks() {
        let profiler = Profiler::new(true);
        
        // Быстрая операция
        for _ in 0..10 {
            profiler.measure("fast_operation", || {
                std::thread::sleep(Duration::from_millis(1));
            }).await;
        }
        
        // Медленная операция
        for _ in 0..10 {
            profiler.measure("slow_operation", || {
                std::thread::sleep(Duration::from_millis(50));
            }).await;
        }

        let bottlenecks = profiler.identify_bottlenecks(10).await; // Порог 10ms
        
        // Должна быть найдена медленная операция
        assert!(!bottlenecks.is_empty());
        assert!(bottlenecks.iter().any(|b| b.name == "slow_operation"));
        
        // Быстрая операция не должна быть в списке
        assert!(!bottlenecks.iter().any(|b| b.name == "fast_operation"));
    }

    #[tokio::test]
    async fn test_get_top_operations() {
        let profiler = Profiler::new(true);
        
        profiler.measure("operation_1", || {
            std::thread::sleep(Duration::from_millis(10));
        }).await;
        
        profiler.measure("operation_2", || {
            std::thread::sleep(Duration::from_millis(20));
        }).await;
        
        profiler.measure("operation_3", || {
            std::thread::sleep(Duration::from_millis(5));
        }).await;

        let top = profiler.get_top_operations(2).await;
        assert_eq!(top.len(), 2);
        assert_eq!(top[0].name, "operation_2"); // Самая медленная
        assert_eq!(top[1].name, "operation_1");
    }

    #[tokio::test]
    async fn test_critical_paths() {
        let profiler = Profiler::new(true);
        
        // Операции с префиксами
        profiler.measure("query.parse", || {
            std::thread::sleep(Duration::from_millis(5));
        }).await;
        
        profiler.measure("query.execute", || {
            std::thread::sleep(Duration::from_millis(20));
        }).await;
        
        profiler.measure("query.format", || {
            std::thread::sleep(Duration::from_millis(2));
        }).await;

        let paths = profiler.get_critical_paths().await;
        
        // Должен быть найден путь "query" с общим временем
        assert!(paths.iter().any(|p| p.name == "query"));
    }

    #[tokio::test]
    async fn test_export_json() {
        let profiler = Profiler::new(true);
        
        profiler.measure("test_export", || {
            std::thread::sleep(Duration::from_millis(1));
        }).await;

        let json = profiler.export_json().await;
        assert!(json.is_ok());
        let json_str = json.unwrap();
        assert!(json_str.contains("test_export"));
    }

    #[tokio::test]
    async fn test_bottleneck_severity() {
        let profiler = Profiler::new(true);
        
        // Критическая операция (более 200ms при пороге 10ms)
        for _ in 0..5 {
            profiler.measure("critical_operation", || {
                std::thread::sleep(Duration::from_millis(50));
            }).await;
        }

        let bottlenecks = profiler.identify_bottlenecks(10).await;
        let critical = bottlenecks.iter().find(|b| b.name == "critical_operation");
        assert!(critical.is_some());
        
        let critical = critical.unwrap();
        // Должна быть критическая или высокая серьёзность
        assert!(matches!(critical.severity, BottleneckSeverity::Critical | BottleneckSeverity::High));
    }
}

