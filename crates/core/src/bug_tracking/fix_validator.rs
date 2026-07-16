//! Валидатор исправлений багов

use super::{Bug, BugStatus, BugSeverity, BugCategory};
use crate::error::Result;

/// Результат валидации исправления
#[derive(Debug, Clone)]
pub struct FixValidationResult {
    pub is_valid: bool,
    pub issues: Vec<ValidationIssue>,
    pub recommendations: Vec<String>,
}

/// Проблема валидации
#[derive(Debug, Clone)]
pub struct ValidationIssue {
    pub severity: ValidationSeverity,
    pub description: String,
    pub field: Option<String>,
}

/// Серьёзность проблемы валидации
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidationSeverity {
    Error,   // Критическая ошибка - исправление не может быть принято
    Warning, // Предупреждение - исправление может быть принято, но требует внимания
    Info,    // Информация - рекомендация
}

/// Валидатор исправлений багов
pub struct FixValidator;

impl FixValidator {
    /// Валидировать исправление бага
    pub fn validate_fix(bug: &Bug, fix_description: &str, test_results: &FixTestResults) -> FixValidationResult {
        let mut issues = Vec::new();
        let mut recommendations = Vec::new();

        // Проверка 1: Описание исправления не пустое
        if fix_description.trim().is_empty() {
            issues.push(ValidationIssue {
                severity: ValidationSeverity::Error,
                description: "Описание исправления не может быть пустым".to_string(),
                field: Some("fix_description".to_string()),
            });
        }

        // Проверка 2: Для критичных багов требуется детальное описание
        if bug.severity == BugSeverity::Critical && fix_description.len() < 100 {
            issues.push(ValidationIssue {
                severity: ValidationSeverity::Warning,
                description: "Для критичных багов рекомендуется более детальное описание исправления".to_string(),
                field: Some("fix_description".to_string()),
            });
        }

        // Проверка 3: Для Security багов требуется проверка безопасности
        if bug.category == BugCategory::Security {
            if !fix_description.to_lowercase().contains("security") 
                && !fix_description.to_lowercase().contains("безопасн") {
                issues.push(ValidationIssue {
                    severity: ValidationSeverity::Warning,
                    description: "Для Security багов рекомендуется явно упомянуть меры безопасности".to_string(),
                    field: Some("fix_description".to_string()),
                });
            }
            recommendations.push("Провести security review исправления".to_string());
        }

        // Проверка 4: Для DataLoss багов требуется проверка целостности данных
        if bug.category == BugCategory::DataLoss {
            recommendations.push("Проверить целостность данных после исправления".to_string());
            recommendations.push("Убедиться, что нет риска потери данных".to_string());
        }

        // Проверка 5: Результаты тестов
        if !test_results.all_tests_passed {
            issues.push(ValidationIssue {
                severity: ValidationSeverity::Error,
                description: "Не все тесты прошли успешно".to_string(),
                field: Some("test_results".to_string()),
            });
        }

        if test_results.failed_tests > 0 {
            issues.push(ValidationIssue {
                severity: ValidationSeverity::Error,
                description: format!("{} тестов провалились", test_results.failed_tests),
                field: Some("test_results".to_string()),
            });
        }

        // Проверка 6: Для Performance багов требуется проверка производительности
        if bug.category == BugCategory::Performance {
            if test_results.performance_degraded {
                issues.push(ValidationIssue {
                    severity: ValidationSeverity::Warning,
                    description: "Обнаружена деградация производительности после исправления".to_string(),
                    field: Some("performance".to_string()),
                });
            }
            recommendations.push("Провести бенчмарки производительности".to_string());
        }

        // Проверка 7: Регрессионные тесты
        if !test_results.regression_tests_passed {
            issues.push(ValidationIssue {
                severity: ValidationSeverity::Warning,
                description: "Регрессионные тесты не прошли - возможна регрессия".to_string(),
                field: Some("regression_tests".to_string()),
            });
        }

        // Проверка 8: Покрытие тестами
        if test_results.test_coverage < 80.0 && bug.severity >= BugSeverity::High {
            issues.push(ValidationIssue {
                severity: ValidationSeverity::Warning,
                description: format!("Покрытие тестами {:.1}% ниже рекомендуемого 80%", test_results.test_coverage),
                field: Some("test_coverage".to_string()),
            });
        }

        let is_valid = !issues.iter().any(|i| i.severity == ValidationSeverity::Error);

        FixValidationResult {
            is_valid,
            issues,
            recommendations,
        }
    }

    /// Проверить, можно ли закрыть баг
    pub fn can_close_bug(bug: &Bug, validation_result: &FixValidationResult) -> bool {
        // Баг можно закрыть только если:
        // 1. Валидация прошла успешно
        // 2. Баг в статусе Resolved
        // 3. Нет критических проблем валидации

        bug.status == BugStatus::Resolved
            && validation_result.is_valid
            && !validation_result.issues.iter().any(|i| i.severity == ValidationSeverity::Error)
    }

    /// Вывести результаты валидации
    pub fn print_validation(result: &FixValidationResult) {
        println!("=== Fix Validation Results ===");
        
        if result.is_valid {
            println!("✓ Fix is VALID");
        } else {
            println!("✗ Fix is INVALID");
        }

        if !result.issues.is_empty() {
            println!("\nIssues:");
            for (i, issue) in result.issues.iter().enumerate() {
                let icon = match issue.severity {
                    ValidationSeverity::Error => "✗",
                    ValidationSeverity::Warning => "⚠",
                    ValidationSeverity::Info => "ℹ",
                };
                println!("  {}. {} [{:?}] {}", i + 1, icon, issue.severity, issue.description);
                if let Some(ref field) = issue.field {
                    println!("     Field: {}", field);
                }
            }
        }

        if !result.recommendations.is_empty() {
            println!("\nRecommendations:");
            for (i, rec) in result.recommendations.iter().enumerate() {
                println!("  {}. {}", i + 1, rec);
            }
        }
        println!();
    }
}

/// Результаты тестирования исправления
#[derive(Debug, Clone)]
pub struct FixTestResults {
    pub all_tests_passed: bool,
    pub total_tests: usize,
    pub passed_tests: usize,
    pub failed_tests: usize,
    pub skipped_tests: usize,
    pub regression_tests_passed: bool,
    pub test_coverage: f64, // процент покрытия
    pub performance_degraded: bool,
    pub performance_improvement: Option<f64>, // процент улучшения
}

impl Default for FixTestResults {
    fn default() -> Self {
        Self {
            all_tests_passed: true,
            total_tests: 0,
            passed_tests: 0,
            failed_tests: 0,
            skipped_tests: 0,
            regression_tests_passed: true,
            test_coverage: 100.0,
            performance_degraded: false,
            performance_improvement: None,
        }
    }
}

/// Утилита для автоматической валидации исправлений
pub struct AutoFixValidator;

impl AutoFixValidator {
    /// Валидировать исправление с автоматическим запуском тестов
    pub async fn validate_with_tests(
        bug: &Bug,
        fix_description: &str,
    ) -> Result<FixValidationResult> {
        // В реальной реализации здесь должен быть запуск тестов
        // Пока используем заглушку
        let test_results = FixTestResults {
            all_tests_passed: true,
            total_tests: 100,
            passed_tests: 100,
            failed_tests: 0,
            skipped_tests: 0,
            regression_tests_passed: true,
            test_coverage: 85.0,
            performance_degraded: false,
            performance_improvement: Some(5.0),
        };

        Ok(FixValidator::validate_fix(bug, fix_description, &test_results))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bug_tracking::BugPriority;

    #[test]
    fn test_validate_fix() {
        let bug = create_test_bug(BugSeverity::High, BugCategory::Functionality);
        let fix_description = "Fixed the issue by adding proper validation";
        let test_results = FixTestResults {
            all_tests_passed: true,
            total_tests: 50,
            passed_tests: 50,
            failed_tests: 0,
            skipped_tests: 0,
            regression_tests_passed: true,
            test_coverage: 90.0,
            performance_degraded: false,
            performance_improvement: None,
        };

        let result = FixValidator::validate_fix(&bug, fix_description, &test_results);
        assert!(result.is_valid);
    }

    #[test]
    fn test_validate_fix_with_failed_tests() {
        let bug = create_test_bug(BugSeverity::Critical, BugCategory::Crash);
        let fix_description = "Fixed crash";
        let test_results = FixTestResults {
            all_tests_passed: false,
            total_tests: 50,
            passed_tests: 45,
            failed_tests: 5,
            skipped_tests: 0,
            regression_tests_passed: true,
            test_coverage: 80.0,
            performance_degraded: false,
            performance_improvement: None,
        };

        let result = FixValidator::validate_fix(&bug, fix_description, &test_results);
        assert!(!result.is_valid);
        assert!(result.issues.iter().any(|i| i.severity == ValidationSeverity::Error));
    }

    fn create_test_bug(severity: BugSeverity, category: BugCategory) -> Bug {
        use std::time::{SystemTime, UNIX_EPOCH};
        
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();

        Bug {
            id: "TEST-001".to_string(),
            title: "Test bug".to_string(),
            description: "Test".to_string(),
            severity,
            priority: BugPriority::P1,
            status: BugStatus::Resolved,
            category,
            component: "core".to_string(),
            reporter: "test".to_string(),
            assignee: Some("developer".to_string()),
            created_at: now,
            updated_at: now,
            resolved_at: Some(now),
            tags: vec![],
            steps_to_reproduce: vec![],
            expected_behavior: "".to_string(),
            actual_behavior: "".to_string(),
            environment: None,
            related_bugs: vec![],
            comments: vec![],
        }
    }
}

