//! Автоматическая приоритизация багов

use super::{Bug, BugSeverity, BugPriority, BugStatus};

/// Автоматический приоритизатор багов
pub struct BugPrioritizer;

impl BugPrioritizer {
    /// Автоматически определить приоритет бага на основе его характеристик
    pub fn auto_prioritize(bug: &Bug) -> BugPriority {
        // Критерии приоритизации:
        // 1. Критичность серьёзности
        // 2. Статус бага
        // 3. Категория (Security и DataLoss всегда высокий приоритет)

        match bug.severity {
            BugSeverity::Critical => {
                // Критические баги всегда P0
                BugPriority::P0
            }
            BugSeverity::High => {
                // Высокие баги - P0 или P1 в зависимости от категории
                match bug.category {
                    super::BugCategory::Security => BugPriority::P0,
                    super::BugCategory::DataLoss => BugPriority::P0,
                    super::BugCategory::Crash => BugPriority::P0,
                    _ => BugPriority::P1,
                }
            }
            BugSeverity::Medium => {
                // Средние баги - P1 или P2
                match bug.category {
                    super::BugCategory::Security => BugPriority::P1,
                    super::BugCategory::DataLoss => BugPriority::P1,
                    super::BugCategory::Performance => BugPriority::P1,
                    _ => BugPriority::P2,
                }
            }
            BugSeverity::Low => BugPriority::P3,
            BugSeverity::Trivial => BugPriority::P4,
        }
    }

    /// Получить рекомендуемый порядок исправления багов
    pub fn get_fix_order(bugs: &[Bug]) -> Vec<usize> {
        let mut indexed: Vec<(usize, &Bug)> = bugs.iter().enumerate().collect();
        
        // Сортируем по приоритету и серьёзности
        indexed.sort_by(|(_, a), (_, b)| {
            // Сначала по приоритету
            match a.priority.cmp(&b.priority) {
                std::cmp::Ordering::Equal => {
                    // Затем по серьёзности
                    match b.severity.cmp(&a.severity) {
                        std::cmp::Ordering::Equal => {
                            // Затем по статусу (новые баги в приоритете)
                            match (a.status, b.status) {
                                (BugStatus::New, BugStatus::New) => std::cmp::Ordering::Equal,
                                (BugStatus::New, _) => std::cmp::Ordering::Less,
                                (_, BugStatus::New) => std::cmp::Ordering::Greater,
                                _ => std::cmp::Ordering::Equal,
                            }
                        }
                        other => other,
                    }
                }
                other => other,
            }
        });

        indexed.into_iter().map(|(idx, _)| idx).collect()
    }

    /// Оценить срочность исправления бага
    pub fn estimate_urgency(bug: &Bug) -> UrgencyLevel {
        match bug.priority {
            BugPriority::P0 => UrgencyLevel::Critical,
            BugPriority::P1 => UrgencyLevel::High,
            BugPriority::P2 => UrgencyLevel::Medium,
            BugPriority::P3 => UrgencyLevel::Low,
            BugPriority::P4 => UrgencyLevel::VeryLow,
        }
    }
}

/// Уровень срочности
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum UrgencyLevel {
    Critical,  // Критическая срочность - исправить немедленно
    High,      // Высокая срочность - исправить сегодня
    Medium,    // Средняя срочность - исправить на этой неделе
    Low,       // Низкая срочность - исправить в следующей итерации
    VeryLow,   // Очень низкая срочность - исправить когда будет время
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bug_tracking::{BugCategory, BugPriority};

    #[test]
    fn test_auto_prioritize() {
        // Критический баг должен быть P0
        let bug = create_test_bug(BugSeverity::Critical, BugCategory::Other);
        assert_eq!(BugPrioritizer::auto_prioritize(&bug), BugPriority::P0);

        // Security баг с высокой серьёзностью должен быть P0
        let bug = create_test_bug(BugSeverity::High, BugCategory::Security);
        assert_eq!(BugPrioritizer::auto_prioritize(&bug), BugPriority::P0);
    }

    fn create_test_bug(severity: BugSeverity, category: BugCategory) -> Bug {
        use std::time::{SystemTime, UNIX_EPOCH};
        
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();

        Bug {
            id: "TEST-001".to_string(),
            title: "Test".to_string(),
            description: "Test".to_string(),
            severity,
            priority: BugPriority::P2,
            status: BugStatus::New,
            category,
            component: "core".to_string(),
            reporter: "test".to_string(),
            assignee: None,
            created_at: now,
            updated_at: now,
            resolved_at: None,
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

