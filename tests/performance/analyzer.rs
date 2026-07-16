//! Анализатор результатов тестов производительности

use crate::performance::BenchmarkResult;
use crate::stress::StressTestResult;
use std::collections::HashMap;

/// Результат анализа производительности
#[derive(Debug, Clone)]
pub struct PerformanceAnalysis {
    pub benchmark_name: String,
    pub issues: Vec<PerformanceIssue>,
    pub recommendations: Vec<String>,
    pub metrics_summary: MetricsSummary,
}

/// Проблема производительности
#[derive(Debug, Clone)]
pub struct PerformanceIssue {
    pub severity: IssueSeverity,
    pub category: IssueCategory,
    pub description: String,
    pub metric: String,
    pub value: f64,
    pub threshold: f64,
}

/// Серьёзность проблемы
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IssueSeverity {
    Critical,
    High,
    Medium,
    Low,
}

/// Категория проблемы
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IssueCategory {
    Throughput,
    Latency,
    Memory,
    Cpu,
    Stability,
}

/// Сводка метрик
#[derive(Debug, Clone)]
pub struct MetricsSummary {
    pub avg_throughput: f64,
    pub avg_latency_ms: f64,
    pub p95_latency_ms: f64,
    pub p99_latency_ms: f64,
    pub success_rate: f64,
    pub error_count: usize,
}

/// Анализатор производительности
pub struct PerformanceAnalyzer {
    thresholds: PerformanceThresholds,
}

/// Пороговые значения для анализа
#[derive(Debug, Clone)]
pub struct PerformanceThresholds {
    pub min_throughput_ops_per_sec: f64,
    pub max_avg_latency_ms: f64,
    pub max_p95_latency_ms: f64,
    pub max_p99_latency_ms: f64,
    pub min_success_rate: f64,
    pub max_memory_mb: f64,
    pub max_cpu_usage_percent: f64,
}

impl Default for PerformanceThresholds {
    fn default() -> Self {
        Self {
            min_throughput_ops_per_sec: 1000.0,
            max_avg_latency_ms: 10.0,
            max_p95_latency_ms: 50.0,
            max_p99_latency_ms: 100.0,
            min_success_rate: 0.99, // 99%
            max_memory_mb: 1024.0, // 1GB
            max_cpu_usage_percent: 80.0,
        }
    }
}

impl PerformanceAnalyzer {
    /// Создать новый анализатор
    pub fn new() -> Self {
        Self {
            thresholds: PerformanceThresholds::default(),
        }
    }

    /// Создать анализатор с кастомными порогами
    pub fn with_thresholds(thresholds: PerformanceThresholds) -> Self {
        Self { thresholds }
    }

    /// Проанализировать результаты бенчмарка
    pub fn analyze_benchmark(&self, result: &BenchmarkResult) -> PerformanceAnalysis {
        let mut issues = Vec::new();
        let mut recommendations = Vec::new();

        // Анализ throughput
        if result.throughput < self.thresholds.min_throughput_ops_per_sec {
            issues.push(PerformanceIssue {
                severity: IssueSeverity::High,
                category: IssueCategory::Throughput,
                description: format!(
                    "Throughput {} ops/sec ниже порога {} ops/sec",
                    result.throughput, self.thresholds.min_throughput_ops_per_sec
                ),
                metric: "throughput".to_string(),
                value: result.throughput,
                threshold: self.thresholds.min_throughput_ops_per_sec,
            });
            recommendations.push("Рассмотреть оптимизацию операций записи/чтения".to_string());
            recommendations.push("Проверить использование индексов".to_string());
        }

        // Анализ latency
        let avg_latency_ms = result.avg_latency.as_secs_f64() * 1000.0;
        if avg_latency_ms > self.thresholds.max_avg_latency_ms {
            issues.push(PerformanceIssue {
                severity: IssueSeverity::High,
                category: IssueCategory::Latency,
                description: format!(
                    "Средняя задержка {:.2}ms превышает порог {:.2}ms",
                    avg_latency_ms, self.thresholds.max_avg_latency_ms
                ),
                metric: "avg_latency".to_string(),
                value: avg_latency_ms,
                threshold: self.thresholds.max_avg_latency_ms,
            });
            recommendations.push("Оптимизировать критические пути выполнения".to_string());
        }

        let p95_latency_ms = result.p95_latency.as_secs_f64() * 1000.0;
        if p95_latency_ms > self.thresholds.max_p95_latency_ms {
            issues.push(PerformanceIssue {
                severity: IssueSeverity::Medium,
                category: IssueCategory::Latency,
                description: format!(
                    "P95 задержка {:.2}ms превышает порог {:.2}ms",
                    p95_latency_ms, self.thresholds.max_p95_latency_ms
                ),
                metric: "p95_latency".to_string(),
                value: p95_latency_ms,
                threshold: self.thresholds.max_p95_latency_ms,
            });
            recommendations.push("Исследовать выбросы в производительности".to_string());
        }

        let p99_latency_ms = result.p99_latency.as_secs_f64() * 1000.0;
        if p99_latency_ms > self.thresholds.max_p99_latency_ms {
            issues.push(PerformanceIssue {
                severity: IssueSeverity::Critical,
                category: IssueCategory::Latency,
                description: format!(
                    "P99 задержка {:.2}ms превышает порог {:.2}ms",
                    p99_latency_ms, self.thresholds.max_p99_latency_ms
                ),
                metric: "p99_latency".to_string(),
                value: p99_latency_ms,
                threshold: self.thresholds.max_p99_latency_ms,
            });
            recommendations.push("Критично: оптимизировать худшие случаи производительности".to_string());
        }

        // Сводка метрик
        let metrics_summary = MetricsSummary {
            avg_throughput: result.throughput,
            avg_latency_ms,
            p95_latency_ms,
            p99_latency_ms,
            success_rate: 1.0, // Бенчмарки не отслеживают ошибки
            error_count: 0,
        };

        PerformanceAnalysis {
            benchmark_name: result.name.clone(),
            issues,
            recommendations,
            metrics_summary,
        }
    }

    /// Проанализировать результаты стресс-теста
    pub fn analyze_stress_test(&self, result: &StressTestResult) -> PerformanceAnalysis {
        let mut issues = Vec::new();
        let mut recommendations = Vec::new();

        // Анализ success rate
        let success_rate = if result.operations > 0 {
            result.successful_operations as f64 / result.operations as f64
        } else {
            0.0
        };

        if success_rate < self.thresholds.min_success_rate {
            issues.push(PerformanceIssue {
                severity: IssueSeverity::Critical,
                category: IssueCategory::Stability,
                description: format!(
                    "Success rate {:.2}% ниже порога {:.2}%",
                    success_rate * 100.0, self.thresholds.min_success_rate * 100.0
                ),
                metric: "success_rate".to_string(),
                value: success_rate,
                threshold: self.thresholds.min_success_rate,
            });
            recommendations.push("Критично: исправить ошибки, вызывающие падения".to_string());
            recommendations.push("Улучшить обработку ошибок и восстановление".to_string());
        }

        // Анализ throughput
        if result.avg_throughput < self.thresholds.min_throughput_ops_per_sec {
            issues.push(PerformanceIssue {
                severity: IssueSeverity::High,
                category: IssueCategory::Throughput,
                description: format!(
                    "Средний throughput {:.2} ops/sec ниже порога {:.2} ops/sec",
                    result.avg_throughput, self.thresholds.min_throughput_ops_per_sec
                ),
                metric: "avg_throughput".to_string(),
                value: result.avg_throughput,
                threshold: self.thresholds.min_throughput_ops_per_sec,
            });
            recommendations.push("Оптимизировать операции под нагрузкой".to_string());
        }

        // Анализ памяти
        if let Some(memory_mb) = result.memory_peak_mb {
            if memory_mb > self.thresholds.max_memory_mb {
                issues.push(PerformanceIssue {
                    severity: IssueSeverity::Medium,
                    category: IssueCategory::Memory,
                    description: format!(
                        "Пиковое использование памяти {:.2}MB превышает порог {:.2}MB",
                        memory_mb, self.thresholds.max_memory_mb
                    ),
                    metric: "memory_peak".to_string(),
                    value: memory_mb,
                    threshold: self.thresholds.max_memory_mb,
                });
                recommendations.push("Оптимизировать использование памяти".to_string());
                recommendations.push("Рассмотреть использование пулов объектов".to_string());
            }
        }

        // Анализ ошибок
        if result.errors.len() > 10 {
            issues.push(PerformanceIssue {
                severity: IssueSeverity::High,
                category: IssueCategory::Stability,
                description: format!(
                    "Обнаружено {} ошибок во время стресс-теста",
                    result.errors.len()
                ),
                metric: "error_count".to_string(),
                value: result.errors.len() as f64,
                threshold: 10.0,
            });
            recommendations.push("Исследовать и исправить повторяющиеся ошибки".to_string());
        }

        let metrics_summary = MetricsSummary {
            avg_throughput: result.avg_throughput,
            avg_latency_ms: 0.0, // Стресс-тесты не измеряют latency детально
            p95_latency_ms: 0.0,
            p99_latency_ms: 0.0,
            success_rate,
            error_count: result.errors.len(),
        };

        PerformanceAnalysis {
            benchmark_name: result.name.clone(),
            issues,
            recommendations,
            metrics_summary,
        }
    }

    /// Сравнить результаты до и после оптимизации
    pub fn compare_results(&self, before: &BenchmarkResult, after: &BenchmarkResult) -> ComparisonResult {
        let throughput_improvement = ((after.throughput - before.throughput) / before.throughput) * 100.0;
        let latency_improvement = {
            let before_ms = before.avg_latency.as_secs_f64() * 1000.0;
            let after_ms = after.avg_latency.as_secs_f64() * 1000.0;
            ((before_ms - after_ms) / before_ms) * 100.0
        };

        ComparisonResult {
            throughput_improvement,
            latency_improvement,
            is_improved: throughput_improvement > 0.0 && latency_improvement > 0.0,
        }
    }

    /// Вывести отчёт анализа
    pub fn print_analysis(&self, analysis: &PerformanceAnalysis) {
        println!("=== Performance Analysis: {} ===", analysis.benchmark_name);
        println!("\nMetrics Summary:");
        println!("  Avg Throughput: {:.2} ops/sec", analysis.metrics_summary.avg_throughput);
        println!("  Avg Latency: {:.2}ms", analysis.metrics_summary.avg_latency_ms);
        println!("  P95 Latency: {:.2}ms", analysis.metrics_summary.p95_latency_ms);
        println!("  P99 Latency: {:.2}ms", analysis.metrics_summary.p99_latency_ms);
        println!("  Success Rate: {:.2}%", analysis.metrics_summary.success_rate * 100.0);
        println!("  Errors: {}", analysis.metrics_summary.error_count);

        if !analysis.issues.is_empty() {
            println!("\nIssues Found ({}):", analysis.issues.len());
            for (i, issue) in analysis.issues.iter().enumerate() {
                println!("\n  {}. [{:?}] {} - {}", 
                    i + 1, 
                    issue.severity, 
                    format!("{:?}", issue.category),
                    issue.description
                );
            }
        } else {
            println!("\n✓ No issues found - performance is within acceptable thresholds");
        }

        if !analysis.recommendations.is_empty() {
            println!("\nRecommendations:");
            for (i, rec) in analysis.recommendations.iter().enumerate() {
                println!("  {}. {}", i + 1, rec);
            }
        }
        println!();
    }
}

/// Результат сравнения
#[derive(Debug, Clone)]
pub struct ComparisonResult {
    pub throughput_improvement: f64, // процент улучшения
    pub latency_improvement: f64,    // процент улучшения
    pub is_improved: bool,
}

impl ComparisonResult {
    /// Вывести результаты сравнения
    pub fn print(&self) {
        println!("=== Comparison Results ===");
        println!("Throughput Improvement: {:.2}%", self.throughput_improvement);
        println!("Latency Improvement: {:.2}%", self.latency_improvement);
        if self.is_improved {
            println!("✓ Performance improved!");
        } else {
            println!("⚠ Performance did not improve or degraded");
        }
        println!();
    }
}

impl Default for PerformanceAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

/// Утилита для автоматического анализа
pub struct AutoAnalyzer;

impl AutoAnalyzer {
    /// Запустить полный анализ производительности
    pub async fn run_full_analysis() {
        println!("=== Automatic Performance Analysis ===\n");

        let analyzer = PerformanceAnalyzer::new();

        // Запускаем бенчмарки и анализируем результаты
        println!("Running performance benchmarks...");
        let insert_result = super::ThroughputBenchmark::test_insert_throughput(1000).await;
        let insert_analysis = analyzer.analyze_benchmark(&insert_result);
        analyzer.print_analysis(&insert_analysis);

        let select_result = super::ThroughputBenchmark::test_select_throughput(1000).await;
        let select_analysis = analyzer.analyze_benchmark(&select_result);
        analyzer.print_analysis(&select_analysis);

        // Генерируем общий отчёт
        println!("=== Overall Analysis Summary ===");
        let all_issues: Vec<&PerformanceIssue> = vec![
            insert_analysis.issues.iter().collect::<Vec<_>>(),
            select_analysis.issues.iter().collect::<Vec<_>>(),
        ]
        .into_iter()
        .flatten()
        .collect();

        let critical_issues = all_issues.iter().filter(|i| i.severity == IssueSeverity::Critical).count();
        let high_issues = all_issues.iter().filter(|i| i.severity == IssueSeverity::High).count();
        let medium_issues = all_issues.iter().filter(|i| i.severity == IssueSeverity::Medium).count();

        println!("Critical Issues: {}", critical_issues);
        println!("High Priority Issues: {}", high_issues);
        println!("Medium Priority Issues: {}", medium_issues);

        if critical_issues > 0 {
            println!("\n⚠ WARNING: {} critical performance issues found!", critical_issues);
        } else if high_issues > 0 {
            println!("\n⚠ {} high priority issues found", high_issues);
        } else {
            println!("\n✓ No critical performance issues found");
        }
    }
}

