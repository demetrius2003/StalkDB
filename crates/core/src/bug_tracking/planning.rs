//! Планирование исправлений багов

use super::{Bug, BugPriority, BugStatus, BugSeverity, BugCategory};
use std::collections::HashMap;

/// План исправления багов
#[derive(Debug, Clone)]
pub struct BugFixPlan {
    pub sprints: Vec<Sprint>,
    pub estimated_days: f64,
    pub critical_bugs_count: usize,
    pub high_priority_bugs_count: usize,
}

/// Спринт исправлений
#[derive(Debug, Clone)]
pub struct Sprint {
    pub name: String,
    pub bugs: Vec<String>, // Bug IDs
    pub estimated_days: f64,
    pub priority: BugPriority,
}

/// Планировщик исправлений
pub struct BugFixPlanner;

impl BugFixPlanner {
    /// Создать план исправления багов
    pub fn create_plan(bugs: &[Bug], sprint_duration_days: f64) -> BugFixPlan {
        // Группируем баги по приоритету
        let mut by_priority: HashMap<BugPriority, Vec<&Bug>> = HashMap::new();
        
        for bug in bugs {
            if bug.status != BugStatus::Resolved 
                && bug.status != BugStatus::Closed 
                && bug.status != BugStatus::WonFix
                && bug.status != BugStatus::Invalid {
                by_priority.entry(bug.priority).or_default().push(bug);
            }
        }

        let mut sprints = Vec::new();
        let mut sprint_number = 1;
        let mut total_days = 0.0;
        let mut critical_count = 0;
        let mut high_count = 0;

        // Создаём спринты по приоритетам
        for priority in [BugPriority::P0, BugPriority::P1, BugPriority::P2, BugPriority::P3, BugPriority::P4] {
            if let Some(bugs_in_priority) = by_priority.get(&priority) {
                let mut current_sprint_bugs = Vec::new();
                let mut current_sprint_days = 0.0;

                for bug in bugs_in_priority {
                    let estimated_days = Self::estimate_fix_time(bug);
                    
                    if current_sprint_days + estimated_days > sprint_duration_days && !current_sprint_bugs.is_empty() {
                        // Завершаем текущий спринт
                        sprints.push(Sprint {
                            name: format!("Sprint {}", sprint_number),
                            bugs: current_sprint_bugs.clone(),
                            estimated_days: current_sprint_days,
                            priority,
                        });
                        total_days += current_sprint_days;
                        sprint_number += 1;
                        current_sprint_bugs.clear();
                        current_sprint_days = 0.0;
                    }

                    current_sprint_bugs.push(bug.id.clone());
                    current_sprint_days += estimated_days;

                    if priority == BugPriority::P0 {
                        critical_count += 1;
                    } else if priority == BugPriority::P1 {
                        high_count += 1;
                    }
                }

                // Добавляем последний спринт для этого приоритета
                if !current_sprint_bugs.is_empty() {
                    sprints.push(Sprint {
                        name: format!("Sprint {}", sprint_number),
                        bugs: current_sprint_bugs,
                        estimated_days: current_sprint_days,
                        priority,
                    });
                    total_days += current_sprint_days;
                    sprint_number += 1;
                }
            }
        }

        BugFixPlan {
            sprints,
            estimated_days: total_days,
            critical_bugs_count: critical_count,
            high_priority_bugs_count: high_count,
        }
    }

    /// Оценить время на исправление бага
    fn estimate_fix_time(bug: &Bug) -> f64 {
        // Базовая оценка в зависимости от серьёзности и категории
        let base_time = match bug.severity {
            BugSeverity::Critical => 2.0,  // 2 дня
            BugSeverity::High => 1.0,     // 1 день
            BugSeverity::Medium => 0.5,   // 0.5 дня
            BugSeverity::Low => 0.25,     // 0.25 дня
            BugSeverity::Trivial => 0.1,  // 0.1 дня
        };

        // Множитель в зависимости от категории
        let category_multiplier = match bug.category {
            BugCategory::Security => 1.5,      // Security баги требуют больше времени
            BugCategory::DataLoss => 2.0,     // Потеря данных - критично
            BugCategory::Performance => 1.2,  // Производительность требует профилирования
            BugCategory::Crash => 1.3,        // Падения требуют отладки
            _ => 1.0,
        };

        base_time * category_multiplier
    }

    /// Вывести план в читаемом формате
    pub fn print_plan(plan: &BugFixPlan) {
        println!("=== Bug Fix Plan ===");
        println!("Total Estimated Days: {:.2}", plan.estimated_days);
        println!("Critical Bugs (P0): {}", plan.critical_bugs_count);
        println!("High Priority Bugs (P1): {}", plan.high_priority_bugs_count);
        println!("\nSprints:");
        
        for sprint in &plan.sprints {
            println!("\n  {} ({:?})", sprint.name, sprint.priority);
            println!("    Bugs: {}", sprint.bugs.len());
            println!("    Estimated Days: {:.2}", sprint.estimated_days);
            println!("    Bug IDs: {}", sprint.bugs.join(", "));
        }
        println!();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_create_plan() {
        let bugs = vec![
            create_test_bug("BUG-001", BugPriority::P0, BugSeverity::Critical),
            create_test_bug("BUG-002", BugPriority::P1, BugSeverity::High),
            create_test_bug("BUG-003", BugPriority::P2, BugSeverity::Medium),
        ];

        let plan = BugFixPlanner::create_plan(&bugs, 5.0);
        assert!(!plan.sprints.is_empty());
        assert_eq!(plan.critical_bugs_count, 1);
        assert_eq!(plan.high_priority_bugs_count, 1);
    }

    fn create_test_bug(id: &str, priority: BugPriority, severity: BugSeverity) -> Bug {
        use std::time::{SystemTime, UNIX_EPOCH};
        
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();

        Bug {
            id: id.to_string(),
            title: "Test".to_string(),
            description: "Test".to_string(),
            severity,
            priority,
            status: BugStatus::New,
            category: BugCategory::Other,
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

