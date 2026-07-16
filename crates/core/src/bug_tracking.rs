//! Система отслеживания багов для StalkDB

pub mod prioritizer;
pub mod planning;
pub mod fix_validator;

use crate::error::{Result, StalkDBError};
use serde::{Serialize, Deserialize};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};
use uuid::Uuid;

/// Баг-трекер
pub struct BugTracker {
    bugs: Arc<Mutex<HashMap<String, Bug>>>,
    next_id: Arc<Mutex<u64>>,
}

/// Баг
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Bug {
    pub id: String,
    pub title: String,
    pub description: String,
    pub severity: BugSeverity,
    pub priority: BugPriority,
    pub status: BugStatus,
    pub category: BugCategory,
    pub component: String,
    pub reporter: String,
    pub assignee: Option<String>,
    pub created_at: u64,
    pub updated_at: u64,
    pub resolved_at: Option<u64>,
    pub tags: Vec<String>,
    pub steps_to_reproduce: Vec<String>,
    pub expected_behavior: String,
    pub actual_behavior: String,
    pub environment: Option<String>,
    pub related_bugs: Vec<String>,
    pub comments: Vec<BugComment>,
}

/// Серьёзность бага
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum BugSeverity {
    Critical,  // Критический - система не работает
    High,      // Высокий - основная функциональность нарушена
    Medium,    // Средний - частичная функциональность нарушена
    Low,       // Низкий - незначительные проблемы
    Trivial,   // Тривиальный - косметические проблемы
}

/// Приоритет бага
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum BugPriority {
    P0, // Критический - исправить немедленно
    P1, // Высокий - исправить в ближайшее время
    P2, // Средний - исправить в следующей итерации
    P3, // Низкий - исправить когда будет время
    P4, // Очень низкий - может быть отложено
}

/// Статус бага
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BugStatus {
    New,           // Новый
    Assigned,      // Назначен
    InProgress,    // В работе
    InReview,      // На проверке
    Resolved,      // Решён
    Closed,        // Закрыт
    Reopened,      // Переоткрыт
    WonFix,        // Не будет исправлен
    Duplicate,     // Дубликат
    Invalid,       // Некорректный
}

/// Категория бага
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BugCategory {
    Security,      // Безопасность
    DataLoss,      // Потеря данных
    Performance,   // Производительность
    Crash,         // Падение системы
    Functionality, // Функциональность
    UI,            // Интерфейс
    Documentation, // Документация
    Other,         // Другое
}

/// Комментарий к багу
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BugComment {
    pub id: String,
    pub author: String,
    pub content: String,
    pub created_at: u64,
    pub is_internal: bool, // Внутренний комментарий (не виден пользователям)
}

impl BugTracker {
    /// Создать новый баг-трекер
    pub fn new() -> Self {
        Self {
            bugs: Arc::new(Mutex::new(HashMap::new())),
            next_id: Arc::new(Mutex::new(1)),
        }
    }

    /// Создать новый баг
    pub fn create_bug(&self, bug: CreateBugRequest) -> Result<String> {
        let mut bugs = self.bugs.lock()
            .map_err(|_| StalkDBError::Lock("Failed to acquire lock".to_string()))?;
        
        let mut next_id = self.next_id.lock()
            .map_err(|_| StalkDBError::Lock("Failed to acquire lock".to_string()))?;
        
        let id = format!("BUG-{:06}", *next_id);
        *next_id += 1;

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();

        let bug = Bug {
            id: id.clone(),
            title: bug.title,
            description: bug.description,
            severity: bug.severity,
            priority: bug.priority,
            status: BugStatus::New,
            category: bug.category,
            component: bug.component,
            reporter: bug.reporter,
            assignee: None,
            created_at: now,
            updated_at: now,
            resolved_at: None,
            tags: bug.tags,
            steps_to_reproduce: bug.steps_to_reproduce,
            expected_behavior: bug.expected_behavior,
            actual_behavior: bug.actual_behavior,
            environment: bug.environment,
            related_bugs: Vec::new(),
            comments: Vec::new(),
        };

        bugs.insert(id.clone(), bug);
        Ok(id)
    }

    /// Получить баг по ID
    pub fn get_bug(&self, id: &str) -> Result<Bug> {
        let bugs = self.bugs.lock()
            .map_err(|_| StalkDBError::Lock("Failed to acquire lock".to_string()))?;
        
        bugs.get(id)
            .cloned()
            .ok_or_else(|| StalkDBError::NotFound(format!("Bug {} not found", id)))
    }

    /// Обновить баг
    pub fn update_bug(&self, id: &str, update: BugUpdate) -> Result<()> {
        let mut bugs = self.bugs.lock()
            .map_err(|_| StalkDBError::Lock("Failed to acquire lock".to_string()))?;
        
        let bug = bugs.get_mut(id)
            .ok_or_else(|| StalkDBError::NotFound(format!("Bug {} not found", id)))?;

        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();

        if let Some(status) = update.status {
            bug.status = status;
            if status == BugStatus::Resolved || status == BugStatus::Closed {
                bug.resolved_at = Some(now);
            }
        }

        if let Some(assignee) = update.assignee {
            bug.assignee = Some(assignee);
            if bug.status == BugStatus::New {
                bug.status = BugStatus::Assigned;
            }
        }

        if let Some(priority) = update.priority {
            bug.priority = priority;
        }

        if let Some(severity) = update.severity {
            bug.severity = severity;
        }

        bug.updated_at = now;
        Ok(())
    }

    /// Добавить комментарий к багу
    pub fn add_comment(&self, bug_id: &str, author: String, content: String, is_internal: bool) -> Result<String> {
        let mut bugs = self.bugs.lock()
            .map_err(|_| StalkDBError::Lock("Failed to acquire lock".to_string()))?;
        
        let bug = bugs.get_mut(bug_id)
            .ok_or_else(|| StalkDBError::NotFound(format!("Bug {} not found", bug_id)))?;

        let comment_id = Uuid::new_v4().to_string();
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs();

        let comment = BugComment {
            id: comment_id.clone(),
            author,
            content,
            created_at: now,
            is_internal,
        };

        bug.comments.push(comment);
        bug.updated_at = now;

        Ok(comment_id)
    }

    /// Получить список багов с фильтрацией
    pub fn list_bugs(&self, filter: Option<BugFilter>) -> Result<Vec<Bug>> {
        let bugs = self.bugs.lock()
            .map_err(|_| StalkDBError::Lock("Failed to acquire lock".to_string()))?;
        
        let mut result: Vec<Bug> = bugs.values().cloned().collect();

        if let Some(filter) = filter {
            result.retain(|bug| {
                if let Some(status) = filter.status {
                    if bug.status != status {
                        return false;
                    }
                }
                if let Some(severity) = filter.severity {
                    if bug.severity != severity {
                        return false;
                    }
                }
                if let Some(priority) = filter.priority {
                    if bug.priority != priority {
                        return false;
                    }
                }
                if let Some(category) = filter.category {
                    if bug.category != category {
                        return false;
                    }
                }
                if let Some(ref component) = filter.component {
                    if bug.component != *component {
                        return false;
                    }
                }
                if let Some(ref assignee) = filter.assignee {
                    if bug.assignee.as_ref() != Some(assignee) {
                        return false;
                    }
                }
                true
            });
        }

        // Сортировка по приоритету и серьёзности
        result.sort_by(|a, b| {
            match a.priority.cmp(&b.priority) {
                std::cmp::Ordering::Equal => b.severity.cmp(&a.severity),
                other => other,
            }
        });

        Ok(result)
    }

    /// Получить статистику багов
    pub fn get_statistics(&self) -> BugStatistics {
        let bugs = self.bugs.lock()
            .unwrap_or_else(|_| panic!("Bug tracker lock poisoned"));
        
        let mut stats = BugStatistics::default();

        for bug in bugs.values() {
            stats.total += 1;

            match bug.status {
                BugStatus::New => stats.new += 1,
                BugStatus::Assigned => stats.assigned += 1,
                BugStatus::InProgress => stats.in_progress += 1,
                BugStatus::InReview => stats.in_review += 1,
                BugStatus::Resolved => stats.resolved += 1,
                BugStatus::Closed => stats.closed += 1,
                BugStatus::Reopened => stats.reopened += 1,
                BugStatus::WonFix => stats.won_fix += 1,
                BugStatus::Duplicate => stats.duplicate += 1,
                BugStatus::Invalid => stats.invalid += 1,
            }

            match bug.severity {
                BugSeverity::Critical => stats.critical += 1,
                BugSeverity::High => stats.high += 1,
                BugSeverity::Medium => stats.medium += 1,
                BugSeverity::Low => stats.low += 1,
                BugSeverity::Trivial => stats.trivial += 1,
            }

            match bug.priority {
                BugPriority::P0 => stats.p0 += 1,
                BugPriority::P1 => stats.p1 += 1,
                BugPriority::P2 => stats.p2 += 1,
                BugPriority::P3 => stats.p3 += 1,
                BugPriority::P4 => stats.p4 += 1,
            }
        }

        stats
    }

    /// Приоритизировать баги (автоматически)
    pub fn prioritize_bugs(&self) -> Result<Vec<String>> {
        let bugs = self.bugs.lock()
            .map_err(|_| StalkDBError::Lock("Failed to acquire lock".to_string()))?;
        
        let mut bug_list: Vec<(&String, &Bug)> = bugs.iter().collect();
        
        // Сортируем по приоритету и серьёзности
        bug_list.sort_by(|(_, a), (_, b)| {
            match a.priority.cmp(&b.priority) {
                std::cmp::Ordering::Equal => b.severity.cmp(&a.severity),
                other => other,
            }
        });

        Ok(bug_list.into_iter().map(|(id, _)| id.clone()).collect())
    }
}

/// Запрос на создание бага
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreateBugRequest {
    pub title: String,
    pub description: String,
    pub severity: BugSeverity,
    pub priority: BugPriority,
    pub category: BugCategory,
    pub component: String,
    pub reporter: String,
    pub tags: Vec<String>,
    pub steps_to_reproduce: Vec<String>,
    pub expected_behavior: String,
    pub actual_behavior: String,
    pub environment: Option<String>,
}

/// Обновление бага
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BugUpdate {
    pub status: Option<BugStatus>,
    pub assignee: Option<String>,
    pub priority: Option<BugPriority>,
    pub severity: Option<BugSeverity>,
}

/// Фильтр для поиска багов
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BugFilter {
    pub status: Option<BugStatus>,
    pub severity: Option<BugSeverity>,
    pub priority: Option<BugPriority>,
    pub category: Option<BugCategory>,
    pub component: Option<String>,
    pub assignee: Option<String>,
}

/// Статистика багов
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BugStatistics {
    pub total: usize,
    pub new: usize,
    pub assigned: usize,
    pub in_progress: usize,
    pub in_review: usize,
    pub resolved: usize,
    pub closed: usize,
    pub reopened: usize,
    pub won_fix: usize,
    pub duplicate: usize,
    pub invalid: usize,
    pub critical: usize,
    pub high: usize,
    pub medium: usize,
    pub low: usize,
    pub trivial: usize,
    pub p0: usize,
    pub p1: usize,
    pub p2: usize,
    pub p3: usize,
    pub p4: usize,
}

impl BugStatistics {
    /// Вывести статистику в читаемом формате
    pub fn print(&self) {
        println!("=== Bug Statistics ===");
        println!("Total: {}", self.total);
        println!("\nBy Status:");
        println!("  New: {}", self.new);
        println!("  Assigned: {}", self.assigned);
        println!("  In Progress: {}", self.in_progress);
        println!("  In Review: {}", self.in_review);
        println!("  Resolved: {}", self.resolved);
        println!("  Closed: {}", self.closed);
        println!("\nBy Severity:");
        println!("  Critical: {}", self.critical);
        println!("  High: {}", self.high);
        println!("  Medium: {}", self.medium);
        println!("  Low: {}", self.low);
        println!("  Trivial: {}", self.trivial);
        println!("\nBy Priority:");
        println!("  P0: {}", self.p0);
        println!("  P1: {}", self.p1);
        println!("  P2: {}", self.p2);
        println!("  P3: {}", self.p3);
        println!("  P4: {}", self.p4);
        println!();
    }
}

impl Default for BugTracker {
    fn default() -> Self {
        Self::new()
    }
}

// Re-export подмодулей
pub use prioritizer::{BugPrioritizer, UrgencyLevel};
pub use planning::{BugFixPlanner, BugFixPlan, Sprint};
pub use fix_validator::{FixValidator, FixValidationResult, ValidationIssue, ValidationSeverity, FixTestResults, AutoFixValidator};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_create_bug() {
        let tracker = BugTracker::new();
        
        let request = CreateBugRequest {
            title: "Test bug".to_string(),
            description: "Test description".to_string(),
            severity: BugSeverity::High,
            priority: BugPriority::P1,
            category: BugCategory::Functionality,
            component: "core".to_string(),
            reporter: "test_user".to_string(),
            tags: vec!["test".to_string()],
            steps_to_reproduce: vec!["Step 1".to_string()],
            expected_behavior: "Should work".to_string(),
            actual_behavior: "Doesn't work".to_string(),
            environment: Some("test".to_string()),
        };

        let bug_id = tracker.create_bug(request).unwrap();
        assert!(bug_id.starts_with("BUG-"));
        
        let bug = tracker.get_bug(&bug_id).unwrap();
        assert_eq!(bug.title, "Test bug");
        assert_eq!(bug.status, BugStatus::New);
    }

    #[test]
    fn test_update_bug() {
        let tracker = BugTracker::new();
        
        let request = CreateBugRequest {
            title: "Test bug".to_string(),
            description: "Test".to_string(),
            severity: BugSeverity::Medium,
            priority: BugPriority::P2,
            category: BugCategory::Other,
            component: "core".to_string(),
            reporter: "test".to_string(),
            tags: vec![],
            steps_to_reproduce: vec![],
            expected_behavior: "".to_string(),
            actual_behavior: "".to_string(),
            environment: None,
        };

        let bug_id = tracker.create_bug(request).unwrap();
        
        let update = BugUpdate {
            status: Some(BugStatus::InProgress),
            assignee: Some("developer".to_string()),
            priority: Some(BugPriority::P1),
            severity: None,
        };

        tracker.update_bug(&bug_id, update).unwrap();
        
        let bug = tracker.get_bug(&bug_id).unwrap();
        assert_eq!(bug.status, BugStatus::InProgress);
        assert_eq!(bug.assignee, Some("developer".to_string()));
        assert_eq!(bug.priority, BugPriority::P1);
    }

    #[test]
    fn test_filter_bugs() {
        let tracker = BugTracker::new();
        
        // Создаём несколько багов
        for i in 0..5 {
            let request = CreateBugRequest {
                title: format!("Bug {}", i),
                description: "Test".to_string(),
                severity: if i < 2 { BugSeverity::Critical } else { BugSeverity::Low },
                priority: if i < 2 { BugPriority::P0 } else { BugPriority::P3 },
                category: BugCategory::Other,
                component: "core".to_string(),
                reporter: "test".to_string(),
                tags: vec![],
                steps_to_reproduce: vec![],
                expected_behavior: "".to_string(),
                actual_behavior: "".to_string(),
                environment: None,
            };
            tracker.create_bug(request).unwrap();
        }

        let filter = BugFilter {
            status: None,
            severity: Some(BugSeverity::Critical),
            priority: Some(BugPriority::P0),
            category: None,
            component: None,
            assignee: None,
        };

        let bugs = tracker.list_bugs(Some(filter)).unwrap();
        assert_eq!(bugs.len(), 2);
    }

    #[test]
    fn test_statistics() {
        let tracker = BugTracker::new();
        
        let request = CreateBugRequest {
            title: "Test".to_string(),
            description: "Test".to_string(),
            severity: BugSeverity::High,
            priority: BugPriority::P1,
            category: BugCategory::Other,
            component: "core".to_string(),
            reporter: "test".to_string(),
            tags: vec![],
            steps_to_reproduce: vec![],
            expected_behavior: "".to_string(),
            actual_behavior: "".to_string(),
            environment: None,
        };

        tracker.create_bug(request).unwrap();
        
        let stats = tracker.get_statistics();
        assert_eq!(stats.total, 1);
        assert_eq!(stats.new, 1);
        assert_eq!(stats.high, 1);
        assert_eq!(stats.p1, 1);
    }
}

