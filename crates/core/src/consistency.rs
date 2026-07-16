//! Гарантии консистентности данных для StalkDB
//! Обеспечивает консистентность данных между различными моделями данных

use crate::error::Result;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::RwLock;
use serde::{Serialize, Deserialize};

/// Источник данных для проверок консистентности (подключается движками/API).
pub trait ConsistencyBackend: Send + Sync {
    fn check_uniqueness(&self, table: &str, column: &str) -> Result<Vec<ConsistencyViolation>>;

    fn check_referential_integrity(
        &self,
        source_table: &str,
        target_table: &str,
        foreign_key: &str,
    ) -> Result<Vec<ConsistencyViolation>> {
        let _ = (source_table, target_table, foreign_key);
        Ok(Vec::new())
    }

    fn check_cross_model(
        &self,
        relational_table: &str,
        keyvalue_table: &str,
        relation: &str,
    ) -> Result<Vec<ConsistencyViolation>> {
        let _ = (relational_table, keyvalue_table, relation);
        Ok(Vec::new())
    }

    fn check_fulltext_index(
        &self,
        index_name: &str,
        expected_document_count: usize,
    ) -> Result<Vec<ConsistencyViolation>> {
        let _ = (index_name, expected_document_count);
        Ok(Vec::new())
    }

    fn repair_duplicate_key(&self, table: &str, column: &str, value: &str) -> Result<()> {
        let _ = (table, column, value);
        Ok(())
    }

    fn repair_referential_integrity(
        &self,
        source_table: &str,
        foreign_key: &str,
        orphan_value: &str,
    ) -> Result<()> {
        let _ = (source_table, foreign_key, orphan_value);
        Ok(())
    }

    fn repair_cross_model_mismatch(
        &self,
        relational_table: &str,
        keyvalue_table: &str,
        relation: &str,
        relational_id: &str,
    ) -> Result<()> {
        let _ = (relational_table, keyvalue_table, relation, relational_id);
        Ok(())
    }

    fn repair_fulltext_index(&self, index_name: &str, expected_count: usize) -> Result<()> {
        let _ = (index_name, expected_count);
        Ok(())
    }
}

/// table -> column -> value -> count
type UniquenessIndex = HashMap<String, HashMap<String, HashMap<String, usize>>>;

/// In-memory backend для тестов и простых сценариев миграции.
#[derive(Default)]
pub struct InMemoryConsistencyBackend {
    values: std::sync::RwLock<UniquenessIndex>,
    foreign_keys: std::sync::RwLock<HashMap<String, HashMap<String, Vec<String>>>>,
    primary_keys: std::sync::RwLock<HashMap<String, HashSet<String>>>,
    cross_model: std::sync::RwLock<HashMap<String, Vec<(String, String)>>>,
    kv_keys: std::sync::RwLock<HashMap<String, HashSet<String>>>,
    fulltext_counts: std::sync::RwLock<HashMap<String, usize>>,
}

fn cross_model_key(relational_table: &str, keyvalue_table: &str, relation: &str) -> String {
    format!("{relational_table}|{keyvalue_table}|{relation}")
}

impl InMemoryConsistencyBackend {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert_value(&self, table: &str, column: &str, value: &str) {
        let mut data = self.values.write().expect("consistency index lock");
        *data
            .entry(table.to_string())
            .or_default()
            .entry(column.to_string())
            .or_default()
            .entry(value.to_string())
            .or_default() += 1;
    }

    pub fn insert_primary_key(&self, table: &str, key: &str) {
        self.primary_keys
            .write()
            .expect("consistency index lock")
            .entry(table.to_string())
            .or_default()
            .insert(key.to_string());
    }

    pub fn insert_foreign_key(&self, source_table: &str, foreign_key: &str, value: &str) {
        self.foreign_keys
            .write()
            .expect("consistency index lock")
            .entry(source_table.to_string())
            .or_default()
            .entry(foreign_key.to_string())
            .or_default()
            .push(value.to_string());
    }

    pub fn insert_kv_key(&self, keyvalue_table: &str, key: &str) {
        self.kv_keys
            .write()
            .expect("consistency index lock")
            .entry(keyvalue_table.to_string())
            .or_default()
            .insert(key.to_string());
    }

    pub fn insert_cross_model_link(
        &self,
        relational_table: &str,
        keyvalue_table: &str,
        relation: &str,
        relational_id: &str,
        kv_key: &str,
    ) {
        self.cross_model
            .write()
            .expect("consistency index lock")
            .entry(cross_model_key(relational_table, keyvalue_table, relation))
            .or_default()
            .push((relational_id.to_string(), kv_key.to_string()));
    }

    pub fn set_fulltext_document_count(&self, index_name: &str, count: usize) {
        self.fulltext_counts
            .write()
            .expect("consistency index lock")
            .insert(index_name.to_string(), count);
    }
}

impl ConsistencyBackend for InMemoryConsistencyBackend {
    fn check_uniqueness(&self, table: &str, column: &str) -> Result<Vec<ConsistencyViolation>> {
        let data = self.values.read().expect("consistency index lock");
        let mut violations = Vec::new();
        if let Some(columns) = data.get(table) {
            if let Some(counts) = columns.get(column) {
                for (value, count) in counts {
                    if *count > 1 {
                        let mut affected = HashMap::new();
                        affected.insert("table".to_string(), table.to_string());
                        affected.insert("column".to_string(), column.to_string());
                        affected.insert("value".to_string(), value.clone());
                        affected.insert("count".to_string(), count.to_string());
                        violations.push(ConsistencyViolation {
                            violation_type: ViolationType::DuplicateKey,
                            description: format!(
                                "Duplicate value '{}' in {}.{} ({} occurrences)",
                                value, table, column, count
                            ),
                            affected_data: affected,
                        });
                    }
                }
            }
        }
        Ok(violations)
    }

    fn check_referential_integrity(
        &self,
        source_table: &str,
        target_table: &str,
        foreign_key: &str,
    ) -> Result<Vec<ConsistencyViolation>> {
        let fk_data = self.foreign_keys.read().expect("consistency index lock");
        let pk_data = self.primary_keys.read().expect("consistency index lock");
        let mut violations = Vec::new();

        let fk_values = fk_data
            .get(source_table)
            .and_then(|cols| cols.get(foreign_key));

        let valid_targets = pk_data.get(target_table);

        if let Some(values) = fk_values {
            for value in values {
                let is_valid = valid_targets
                    .map(|set| set.contains(value))
                    .unwrap_or(false);
                if !is_valid {
                    let mut affected = HashMap::new();
                    affected.insert("source_table".to_string(), source_table.to_string());
                    affected.insert("target_table".to_string(), target_table.to_string());
                    affected.insert("foreign_key".to_string(), foreign_key.to_string());
                    affected.insert("orphan_value".to_string(), value.clone());
                    violations.push(ConsistencyViolation {
                        violation_type: ViolationType::ReferentialIntegrity,
                        description: format!(
                            "Orphan FK value '{}' in {}.{} (no match in {})",
                            value, source_table, foreign_key, target_table
                        ),
                        affected_data: affected,
                    });
                }
            }
        }

        Ok(violations)
    }

    fn check_cross_model(
        &self,
        relational_table: &str,
        keyvalue_table: &str,
        relation: &str,
    ) -> Result<Vec<ConsistencyViolation>> {
        let links = self.cross_model.read().expect("consistency index lock");
        let kv_keys = self.kv_keys.read().expect("consistency index lock");
        let mut violations = Vec::new();

        let key = cross_model_key(relational_table, keyvalue_table, relation);
        if let Some(pairs) = links.get(&key) {
            let kv_set = kv_keys.get(keyvalue_table);
            for (rel_id, kv_key) in pairs {
                let missing_kv = kv_set.map(|s| !s.contains(kv_key)).unwrap_or(true);
                let id_mismatch = relation == "id_to_key" && rel_id != kv_key;
                if missing_kv || id_mismatch {
                    let mut affected = HashMap::new();
                    affected.insert("relational_table".to_string(), relational_table.to_string());
                    affected.insert("keyvalue_table".to_string(), keyvalue_table.to_string());
                    affected.insert("relation".to_string(), relation.to_string());
                    affected.insert("relational_id".to_string(), rel_id.clone());
                    affected.insert("kv_key".to_string(), kv_key.clone());
                    violations.push(ConsistencyViolation {
                        violation_type: ViolationType::CrossModelMismatch,
                        description: format!(
                            "Cross-model mismatch: {} -> {} (relation {})",
                            rel_id, kv_key, relation
                        ),
                        affected_data: affected,
                    });
                }
            }
        }

        Ok(violations)
    }

    fn check_fulltext_index(
        &self,
        index_name: &str,
        expected_document_count: usize,
    ) -> Result<Vec<ConsistencyViolation>> {
        let counts = self.fulltext_counts.read().expect("consistency index lock");
        let actual = counts.get(index_name).copied().unwrap_or(0);
        if actual == expected_document_count {
            return Ok(Vec::new());
        }

        let mut affected = HashMap::new();
        affected.insert("index_name".to_string(), index_name.to_string());
        affected.insert("actual_count".to_string(), actual.to_string());
        affected.insert("expected_count".to_string(), expected_document_count.to_string());

        Ok(vec![ConsistencyViolation {
            violation_type: ViolationType::MissingIndex,
            description: format!(
                "Full-text index '{}' document count mismatch: {} vs expected {}",
                index_name, actual, expected_document_count
            ),
            affected_data: affected,
        }])
    }

    fn repair_duplicate_key(&self, table: &str, column: &str, value: &str) -> Result<()> {
        let mut data = self.values.write().expect("consistency index lock");
        if let Some(count) = data
            .get_mut(table)
            .and_then(|cols| cols.get_mut(column))
            .and_then(|counts| counts.get_mut(value))
        {
            *count = 1;
        }
        Ok(())
    }

    fn repair_referential_integrity(
        &self,
        source_table: &str,
        foreign_key: &str,
        orphan_value: &str,
    ) -> Result<()> {
        let mut fk_data = self.foreign_keys.write().expect("consistency index lock");
        if let Some(values) = fk_data
            .get_mut(source_table)
            .and_then(|cols| cols.get_mut(foreign_key))
        {
            values.retain(|v| v != orphan_value);
        }
        Ok(())
    }

    fn repair_cross_model_mismatch(
        &self,
        relational_table: &str,
        keyvalue_table: &str,
        relation: &str,
        relational_id: &str,
    ) -> Result<()> {
        let key = cross_model_key(relational_table, keyvalue_table, relation);
        let mut links = self.cross_model.write().expect("consistency index lock");
        if let Some(pairs) = links.get_mut(&key) {
            for (rel_id, kv_key) in pairs.iter_mut() {
                if rel_id == relational_id {
                    *kv_key = relational_id.to_string();
                }
            }
        }
        let mut kv_keys = self.kv_keys.write().expect("consistency index lock");
        kv_keys
            .entry(keyvalue_table.to_string())
            .or_default()
            .insert(relational_id.to_string());
        Ok(())
    }

    fn repair_fulltext_index(&self, index_name: &str, expected_count: usize) -> Result<()> {
        self.fulltext_counts
            .write()
            .expect("consistency index lock")
            .insert(index_name.to_string(), expected_count);
        Ok(())
    }
}

/// Уровень консистентности
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConsistencyLevel {
    /// Строгая консистентность (ACID)
    Strong,
    /// Слабая консистентность (eventual consistency)
    Weak,
    /// Консистентность чтения (read consistency)
    ReadConsistent,
}

/// Проверка консистентности данных
#[derive(Debug, Clone)]
pub struct ConsistencyCheck {
    /// Идентификатор проверки
    pub check_id: String,
    /// Тип проверки
    pub check_type: ConsistencyCheckType,
    /// Результат проверки
    pub result: ConsistencyCheckResult,
    /// Время проверки
    pub timestamp: u64,
}

/// Тип проверки консистентности
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConsistencyCheckType {
    /// Проверка ссылочной целостности
    ReferentialIntegrity {
        source_table: String,
        target_table: String,
        foreign_key: String,
    },
    /// Проверка уникальности ключей
    Uniqueness {
        table: String,
        column: String,
    },
    /// Проверка кросс-модельной консистентности
    CrossModel {
        relational_table: String,
        keyvalue_table: String,
        relation: String,
    },
    /// Проверка полнотекстового индекса
    FullTextIndex {
        index_name: String,
        document_count: usize,
    },
}

/// Результат проверки консистентности
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConsistencyCheckResult {
    /// Консистентность соблюдена
    Consistent,
    /// Найдены нарушения консистентности
    Inconsistent {
        violations: Vec<ConsistencyViolation>,
    },
    /// Ошибка при проверке
    Error(String),
}

/// Нарушение консистентности
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConsistencyViolation {
    /// Тип нарушения
    pub violation_type: ViolationType,
    /// Описание нарушения
    pub description: String,
    /// Затронутые данные
    pub affected_data: HashMap<String, String>,
}

/// Тип нарушения консистентности
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViolationType {
    /// Нарушение ссылочной целостности
    ReferentialIntegrity,
    /// Дублирование ключей
    DuplicateKey,
    /// Несоответствие между моделями
    CrossModelMismatch,
    /// Отсутствующий индекс
    MissingIndex,
    /// Повреждённые данные
    CorruptedData,
}

/// Менеджер консистентности данных
pub struct ConsistencyManager {
    /// Уровень консистентности
    consistency_level: ConsistencyLevel,
    /// История проверок консистентности
    check_history: Arc<RwLock<Vec<ConsistencyCheck>>>,
    /// Правила консистентности
    rules: Arc<RwLock<HashMap<String, ConsistencyRule>>>,
    /// Опциональный backend с реальными данными
    backend: Option<Arc<dyn ConsistencyBackend>>,
}

/// Правило консистентности
#[derive(Debug, Clone)]
pub struct ConsistencyRule {
    /// Идентификатор правила
    pub rule_id: String,
    /// Тип правила
    pub rule_type: ConsistencyCheckType,
    /// Обязательность правила
    pub required: bool,
    /// Автоматическое исправление
    pub auto_fix: bool,
}

impl ConsistencyManager {
    /// Создать новый менеджер консистентности
    pub fn new(consistency_level: ConsistencyLevel) -> Self {
        Self {
            consistency_level,
            check_history: Arc::new(RwLock::new(Vec::new())),
            rules: Arc::new(RwLock::new(HashMap::new())),
            backend: None,
        }
    }

    pub fn with_backend(consistency_level: ConsistencyLevel, backend: Arc<dyn ConsistencyBackend>) -> Self {
        Self {
            consistency_level,
            check_history: Arc::new(RwLock::new(Vec::new())),
            rules: Arc::new(RwLock::new(HashMap::new())),
            backend: Some(backend),
        }
    }

    /// Проверить консистентность данных
    pub async fn check_consistency(&self, check_type: ConsistencyCheckType) -> Result<ConsistencyCheckResult> {
        let check_id = format!("check_{}", uuid::Uuid::new_v4());
        let timestamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();

        let result = match &check_type {
            ConsistencyCheckType::ReferentialIntegrity { source_table, target_table, foreign_key } => {
                self.check_referential_integrity(source_table, target_table, foreign_key).await?
            }
            ConsistencyCheckType::Uniqueness { table, column } => {
                self.check_uniqueness(table, column).await?
            }
            ConsistencyCheckType::CrossModel { relational_table, keyvalue_table, relation } => {
                self.check_cross_model(relational_table, keyvalue_table, relation).await?
            }
            ConsistencyCheckType::FullTextIndex { index_name, document_count } => {
                self.check_fulltext_index(index_name, *document_count).await?
            }
        };

        let check = ConsistencyCheck {
            check_id,
            check_type,
            result: result.clone(),
            timestamp,
        };

        // Сохраняем результат проверки
        let mut history = self.check_history.write().await;
        history.push(check);

        Ok(result)
    }

    /// Проверить ссылочную целостность
    async fn check_referential_integrity(
        &self,
        source_table: &str,
        target_table: &str,
        foreign_key: &str,
    ) -> Result<ConsistencyCheckResult> {
        if let Some(backend) = &self.backend {
            let violations =
                backend.check_referential_integrity(source_table, target_table, foreign_key)?;
            if violations.is_empty() {
                Ok(ConsistencyCheckResult::Consistent)
            } else {
                Ok(ConsistencyCheckResult::Inconsistent { violations })
            }
        } else {
            Ok(ConsistencyCheckResult::Consistent)
        }
    }

    /// Проверить уникальность ключей
    async fn check_uniqueness(
        &self,
        table: &str,
        column: &str,
    ) -> Result<ConsistencyCheckResult> {
        if let Some(backend) = &self.backend {
            let violations = backend.check_uniqueness(table, column)?;
            if violations.is_empty() {
                Ok(ConsistencyCheckResult::Consistent)
            } else {
                Ok(ConsistencyCheckResult::Inconsistent { violations })
            }
        } else {
            Ok(ConsistencyCheckResult::Consistent)
        }
    }

    /// Проверить кросс-модельную консистентность
    async fn check_cross_model(
        &self,
        relational_table: &str,
        keyvalue_table: &str,
        relation: &str,
    ) -> Result<ConsistencyCheckResult> {
        if let Some(backend) = &self.backend {
            let violations =
                backend.check_cross_model(relational_table, keyvalue_table, relation)?;
            if violations.is_empty() {
                Ok(ConsistencyCheckResult::Consistent)
            } else {
                Ok(ConsistencyCheckResult::Inconsistent { violations })
            }
        } else {
            Ok(ConsistencyCheckResult::Consistent)
        }
    }

    /// Проверить полнотекстовый индекс
    async fn check_fulltext_index(
        &self,
        index_name: &str,
        expected_document_count: usize,
    ) -> Result<ConsistencyCheckResult> {
        if let Some(backend) = &self.backend {
            let violations =
                backend.check_fulltext_index(index_name, expected_document_count)?;
            if violations.is_empty() {
                Ok(ConsistencyCheckResult::Consistent)
            } else {
                Ok(ConsistencyCheckResult::Inconsistent { violations })
            }
        } else {
            Ok(ConsistencyCheckResult::Consistent)
        }
    }

    /// Восстановить консистентность данных
    pub async fn repair_consistency(
        &self,
        violations: &[ConsistencyViolation],
    ) -> Result<RepairResult> {
        let mut repaired = 0;
        let mut failed = 0;
        let mut errors = Vec::new();

        for violation in violations {
            match self.repair_violation(violation).await {
                Ok(_) => repaired += 1,
                Err(e) => {
                    failed += 1;
                    errors.push(format!("Failed to repair violation: {}", e));
                }
            }
        }

        Ok(RepairResult {
            repaired,
            failed,
            errors,
        })
    }

    /// Восстановить одно нарушение
    async fn repair_violation(&self, violation: &ConsistencyViolation) -> Result<()> {
        if let Some(backend) = &self.backend {
            match &violation.violation_type {
                ViolationType::ReferentialIntegrity => {
                    let source = violation.affected_data.get("source_table").map(String::as_str);
                    let fk = violation.affected_data.get("foreign_key").map(String::as_str);
                    let orphan = violation.affected_data.get("orphan_value").map(String::as_str);
                    if let (Some(source_table), Some(foreign_key), Some(orphan_value)) =
                        (source, fk, orphan)
                    {
                        backend.repair_referential_integrity(source_table, foreign_key, orphan_value)?;
                    }
                }
                ViolationType::DuplicateKey => {
                    let table = violation.affected_data.get("table").map(String::as_str);
                    let column = violation.affected_data.get("column").map(String::as_str);
                    let value = violation.affected_data.get("value").map(String::as_str);
                    if let (Some(table), Some(column), Some(value)) = (table, column, value) {
                        backend.repair_duplicate_key(table, column, value)?;
                    }
                }
                ViolationType::CrossModelMismatch => {
                    let rel_table = violation
                        .affected_data
                        .get("relational_table")
                        .map(String::as_str);
                    let kv_table = violation
                        .affected_data
                        .get("keyvalue_table")
                        .map(String::as_str);
                    let relation = violation.affected_data.get("relation").map(String::as_str);
                    let rel_id = violation
                        .affected_data
                        .get("relational_id")
                        .map(String::as_str);
                    if let (Some(relational_table), Some(keyvalue_table), Some(relation), Some(relational_id)) =
                        (rel_table, kv_table, relation, rel_id)
                    {
                        backend.repair_cross_model_mismatch(
                            relational_table,
                            keyvalue_table,
                            relation,
                            relational_id,
                        )?;
                    }
                }
                ViolationType::MissingIndex => {
                    let index_name = violation.affected_data.get("index_name").map(String::as_str);
                    let expected = violation
                        .affected_data
                        .get("expected_count")
                        .and_then(|s| s.parse().ok());
                    if let (Some(index_name), Some(expected_count)) = (index_name, expected) {
                        backend.repair_fulltext_index(index_name, expected_count)?;
                    }
                }
                ViolationType::CorruptedData => {}
            }
        }
        Ok(())
    }

    /// Добавить правило консистентности
    pub async fn add_rule(&self, rule: ConsistencyRule) -> Result<()> {
        let mut rules = self.rules.write().await;
        rules.insert(rule.rule_id.clone(), rule);
        Ok(())
    }

    /// Удалить правило консистентности
    pub async fn remove_rule(&self, rule_id: &str) -> Result<()> {
        let mut rules = self.rules.write().await;
        rules.remove(rule_id);
        Ok(())
    }

    /// Получить все правила консистентности
    pub async fn get_rules(&self) -> Vec<ConsistencyRule> {
        let rules = self.rules.read().await;
        rules.values().cloned().collect()
    }

    /// Получить историю проверок
    pub async fn get_check_history(&self, limit: Option<usize>) -> Vec<ConsistencyCheck> {
        let history = self.check_history.read().await;
        if let Some(limit) = limit {
            history.iter().rev().take(limit).cloned().collect()
        } else {
            history.iter().rev().cloned().collect()
        }
    }

    /// Получить уровень консистентности
    pub fn get_consistency_level(&self) -> ConsistencyLevel {
        self.consistency_level
    }

    /// Установить уровень консистентности
    pub fn set_consistency_level(&mut self, level: ConsistencyLevel) {
        self.consistency_level = level;
    }

    /// Проверить все правила консистентности
    pub async fn check_all_rules(&self) -> Result<Vec<ConsistencyCheck>> {
        let rules = self.rules.read().await;
        let mut checks = Vec::new();

        for rule in rules.values() {
            let result = self.check_consistency(rule.rule_type.clone()).await?;
            let check = ConsistencyCheck {
                check_id: format!("check_{}", std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()),
                check_type: rule.rule_type.clone(),
                result,
                timestamp: std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_secs(),
            };
            checks.push(check);
        }

        Ok(checks)
    }
}

/// Результат восстановления консистентности
#[derive(Debug, Clone)]
pub struct RepairResult {
    /// Количество восстановленных нарушений
    pub repaired: usize,
    /// Количество неудачных попыток
    pub failed: usize,
    /// Ошибки при восстановлении
    pub errors: Vec<String>,
}

impl Default for ConsistencyManager {
    fn default() -> Self {
        Self::new(ConsistencyLevel::Strong)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_consistency_manager_creation() {
        let manager = ConsistencyManager::new(ConsistencyLevel::Strong);
        assert_eq!(manager.get_consistency_level(), ConsistencyLevel::Strong);
    }

    #[tokio::test]
    async fn test_add_rule() {
        let manager = ConsistencyManager::new(ConsistencyLevel::Strong);
        let rule = ConsistencyRule {
            rule_id: "rule1".to_string(),
            rule_type: ConsistencyCheckType::Uniqueness {
                table: "users".to_string(),
                column: "id".to_string(),
            },
            required: true,
            auto_fix: false,
        };

        manager.add_rule(rule).await.unwrap();
        let rules = manager.get_rules().await;
        assert_eq!(rules.len(), 1);
    }

    #[tokio::test]
    async fn test_check_consistency() {
        let manager = ConsistencyManager::new(ConsistencyLevel::Strong);
        let check_type = ConsistencyCheckType::Uniqueness {
            table: "users".to_string(),
            column: "id".to_string(),
        };

        let result = manager.check_consistency(check_type).await.unwrap();
        assert!(matches!(result, ConsistencyCheckResult::Consistent));
    }

    #[tokio::test]
    async fn test_check_history() {
        let manager = ConsistencyManager::new(ConsistencyLevel::Strong);
        let check_type = ConsistencyCheckType::Uniqueness {
            table: "users".to_string(),
            column: "id".to_string(),
        };

        manager.check_consistency(check_type).await.unwrap();
        let history = manager.get_check_history(Some(10)).await;
        assert!(!history.is_empty());
    }

    #[tokio::test]
    async fn test_uniqueness_violation_with_backend() {
        let backend = Arc::new(InMemoryConsistencyBackend::new());
        backend.insert_value("users", "email", "a@example.com");
        backend.insert_value("users", "email", "a@example.com");

        let manager = ConsistencyManager::with_backend(ConsistencyLevel::Strong, backend);
        let result = manager
            .check_consistency(ConsistencyCheckType::Uniqueness {
                table: "users".to_string(),
                column: "email".to_string(),
            })
            .await
            .unwrap();

        match result {
            ConsistencyCheckResult::Inconsistent { violations } => {
                assert_eq!(violations.len(), 1);
                assert_eq!(violations[0].violation_type, ViolationType::DuplicateKey);
            }
            other => panic!("expected inconsistent result, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_referential_integrity_violation_with_backend() {
        let backend = Arc::new(InMemoryConsistencyBackend::new());
        backend.insert_primary_key("departments", "10");
        backend.insert_foreign_key("employees", "dept_id", "10");
        backend.insert_foreign_key("employees", "dept_id", "99");

        let manager = ConsistencyManager::with_backend(ConsistencyLevel::Strong, backend);
        let result = manager
            .check_consistency(ConsistencyCheckType::ReferentialIntegrity {
                source_table: "employees".to_string(),
                target_table: "departments".to_string(),
                foreign_key: "dept_id".to_string(),
            })
            .await
            .unwrap();

        match result {
            ConsistencyCheckResult::Inconsistent { violations } => {
                assert_eq!(violations.len(), 1);
                assert_eq!(violations[0].violation_type, ViolationType::ReferentialIntegrity);
            }
            other => panic!("expected inconsistent result, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_cross_model_violation_with_backend() {
        let backend = Arc::new(InMemoryConsistencyBackend::new());
        backend.insert_cross_model_link("users", "sessions", "id_to_key", "1", "session_wrong");
        backend.insert_kv_key("sessions", "session_ok");

        let manager = ConsistencyManager::with_backend(ConsistencyLevel::Strong, backend);
        let result = manager
            .check_consistency(ConsistencyCheckType::CrossModel {
                relational_table: "users".to_string(),
                keyvalue_table: "sessions".to_string(),
                relation: "id_to_key".to_string(),
            })
            .await
            .unwrap();

        match result {
            ConsistencyCheckResult::Inconsistent { violations } => {
                assert!(!violations.is_empty());
                assert_eq!(violations[0].violation_type, ViolationType::CrossModelMismatch);
            }
            other => panic!("expected inconsistent result, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_fulltext_index_violation_with_backend() {
        let backend = Arc::new(InMemoryConsistencyBackend::new());
        backend.set_fulltext_document_count("articles", 3);

        let manager = ConsistencyManager::with_backend(ConsistencyLevel::Strong, backend);
        let result = manager
            .check_consistency(ConsistencyCheckType::FullTextIndex {
                index_name: "articles".to_string(),
                document_count: 5,
            })
            .await
            .unwrap();

        match result {
            ConsistencyCheckResult::Inconsistent { violations } => {
                assert_eq!(violations.len(), 1);
                assert_eq!(violations[0].violation_type, ViolationType::MissingIndex);
            }
            other => panic!("expected inconsistent result, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_repair_duplicate_key_with_backend() {
        let backend = Arc::new(InMemoryConsistencyBackend::new());
        backend.insert_value("users", "email", "dup@example.com");
        backend.insert_value("users", "email", "dup@example.com");

        let manager = ConsistencyManager::with_backend(ConsistencyLevel::Strong, backend);
        let check = manager
            .check_consistency(ConsistencyCheckType::Uniqueness {
                table: "users".to_string(),
                column: "email".to_string(),
            })
            .await
            .unwrap();

        let violations = match check {
            ConsistencyCheckResult::Inconsistent { violations } => violations,
            other => panic!("expected inconsistent result, got {:?}", other),
        };

        let repair = manager.repair_consistency(&violations).await.unwrap();
        assert_eq!(repair.repaired, 1);
        assert_eq!(repair.failed, 0);

        let recheck = manager
            .check_consistency(ConsistencyCheckType::Uniqueness {
                table: "users".to_string(),
                column: "email".to_string(),
            })
            .await
            .unwrap();
        assert!(matches!(recheck, ConsistencyCheckResult::Consistent));
    }
}

