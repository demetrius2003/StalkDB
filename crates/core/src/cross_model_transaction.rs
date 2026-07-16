//! Кросс-модельные транзакции для StalkDB
//! Поддержка транзакций, охватывающих реляционную, key-value и full-text модели

use crate::error::{Result, StalkDBError};
use crate::transaction::{IsolationLevel, TransactionManager};
use crate::consistency::{ConsistencyLevel, ConsistencyCheckResult, ConsistencyManager};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::RwLock;
use uuid::Uuid;

/// Бэкенд реляционных операций для 2PC
pub trait CrossModelRelationalBackend: Send + Sync {
    fn execute(&self, operation: &str, params: &[String]) -> Result<Option<String>>;
    fn rollback(&self, operation: &str, params: &[String], undo_token: Option<&str>) -> Result<()>;
}

/// Бэкенд key-value операций для 2PC
pub trait CrossModelKeyValueBackend: Send + Sync {
    fn execute(&self, operation: &str, key: &str, value: Option<&str>) -> Result<Option<String>>;
    fn rollback(&self, operation: &str, key: &str, old_value: Option<&str>) -> Result<()>;
}

/// Бэкенд full-text операций для 2PC
pub trait CrossModelFullTextBackend: Send + Sync {
    fn execute(&self, operation: &str, index_name: &str, params: &[String]) -> Result<Option<String>>;
    fn rollback(
        &self,
        operation: &str,
        index_name: &str,
        params: &[String],
        old_value: Option<&str>,
    ) -> Result<()>;
}

/// Подключённые движки и координаторы транзакций
#[derive(Default)]
pub struct CrossModelEngines {
    pub relational_backend: Option<Arc<dyn CrossModelRelationalBackend>>,
    pub keyvalue_backend: Option<Arc<dyn CrossModelKeyValueBackend>>,
    pub fulltext_backend: Option<Arc<dyn CrossModelFullTextBackend>>,
    pub relational_tm: Option<Arc<TransactionManager>>,
    pub keyvalue_tm: Option<Arc<TransactionManager>>,
    pub fulltext_tm: Option<Arc<TransactionManager>>,
    pub consistency: Option<Arc<ConsistencyManager>>,
}

/// Тип модели данных
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DataModel {
    Relational,
    KeyValue,
    FullText,
}

/// Операция в кросс-модельной транзакции
#[derive(Debug, Clone)]
pub enum CrossModelOperation {
    /// Реляционная операция
    Relational {
        model: DataModel,
        operation: String,
        params: Vec<String>,
        /// Старое значение для отката (если операция изменяет данные)
        old_value: Option<String>,
        /// Результат выполнения операции (для проверки успешности)
        result: Option<OperationResult>,
    },
    /// Key-Value операция
    KeyValue {
        model: DataModel,
        operation: String,
        key: String,
        value: Option<String>,
        /// Старое значение для отката
        old_value: Option<String>,
        /// Результат выполнения операции
        result: Option<OperationResult>,
    },
    /// Full-Text операция
    FullText {
        model: DataModel,
        operation: String,
        index_name: String,
        params: Vec<String>,
        /// Старое значение для отката (например, старый документ)
        old_value: Option<String>,
        /// Результат выполнения операции
        result: Option<OperationResult>,
    },
}

/// Результат выполнения операции
#[derive(Debug, Clone)]
pub enum OperationResult {
    /// Операция выполнена успешно
    Success,
    /// Операция выполнена с предупреждением
    Warning(String),
    /// Операция не выполнена (для отката)
    NotExecuted,
}

/// Кросс-модельная транзакция
#[derive(Debug, Clone)]
pub struct CrossModelTransaction {
    /// ID транзакции
    pub id: Uuid,
    /// Операции в транзакции
    pub operations: Vec<CrossModelOperation>,
    /// Статус транзакции
    pub status: TransactionStatus,
    /// Время создания
    pub created_at: u64,
}

/// Статус транзакции
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransactionStatus {
    Active,
    Committed,
    RolledBack,
    Aborted,
}

/// Менеджер кросс-модельных транзакций
pub struct CrossModelTransactionManager {
    /// Активные транзакции
    transactions: Arc<RwLock<HashMap<Uuid, CrossModelTransaction>>>,
    engines: CrossModelEngines,
}

impl CrossModelTransactionManager {
    /// Создать новый менеджер (без движков — режим валидации/симуляции)
    pub fn new() -> Self {
        Self {
            transactions: Arc::new(RwLock::new(HashMap::new())),
            engines: CrossModelEngines::default(),
        }
    }

    /// Создать с подключёнными движками и менеджерами транзакций
    pub fn with_engines(engines: CrossModelEngines) -> Self {
        Self {
            transactions: Arc::new(RwLock::new(HashMap::new())),
            engines,
        }
    }

    /// Создать с менеджерами транзакций для каждой модели (без бэкендов)
    pub fn with_managers(
        relational_tm: Option<Arc<TransactionManager>>,
        keyvalue_tm: Option<Arc<TransactionManager>>,
        fulltext_tm: Option<Arc<TransactionManager>>,
    ) -> Self {
        Self::with_engines(CrossModelEngines {
            relational_tm,
            keyvalue_tm,
            fulltext_tm,
            ..CrossModelEngines::default()
        })
    }

    /// Начать новую кросс-модельную транзакцию
    pub async fn begin(&self) -> Result<Uuid> {
        let id = Uuid::new_v4();
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();

        let transaction = CrossModelTransaction {
            id,
            operations: Vec::new(),
            status: TransactionStatus::Active,
            created_at: now,
        };

        let mut transactions = self.transactions.write().await;
        transactions.insert(id, transaction);

        Ok(id)
    }

    /// Добавить операцию в транзакцию
    pub async fn add_operation(
        &self,
        transaction_id: Uuid,
        operation: CrossModelOperation,
    ) -> Result<()> {
        let mut transactions = self.transactions.write().await;
        
        let transaction = transactions.get_mut(&transaction_id)
            .ok_or_else(|| StalkDBError::Transaction("Transaction not found".to_string()))?;

        if transaction.status != TransactionStatus::Active {
            return Err(StalkDBError::Transaction(
                format!("Transaction {} is not active", transaction_id)
            ));
        }

        transaction.operations.push(operation);
        Ok(())
    }

    /// Зафиксировать транзакцию (двухфазный коммит)
    pub async fn commit(&self, transaction_id: Uuid) -> Result<()> {
        let mut transactions = self.transactions.write().await;

        let transaction = transactions
            .get_mut(&transaction_id)
            .ok_or_else(|| StalkDBError::Transaction("Transaction not found".to_string()))?;

        if transaction.status != TransactionStatus::Active {
            return Err(StalkDBError::Transaction(format!(
                "Transaction {} is not active",
                transaction_id
            )));
        }

        let mut prepared_models = HashSet::new();
        let mut prepare_errors: Vec<String> = Vec::new();

        for (idx, operation) in transaction.operations.iter().enumerate() {
            if let Err(msg) = Self::validate_operation(operation, idx) {
                prepare_errors.push(msg);
            } else {
                Self::mark_prepared_model(operation, &mut prepared_models);
            }
        }

        if !prepare_errors.is_empty() {
            transaction.status = TransactionStatus::Aborted;
            return Err(StalkDBError::Transaction(format!(
                "Prepare phase failed: {}",
                prepare_errors.join("; ")
            )));
        }

        let engine_tx_ids = self.begin_engine_transactions(&prepared_models)?;
        let mut commit_errors: Vec<String> = Vec::new();

        for (idx, operation) in transaction.operations.iter_mut().enumerate() {
            if let Err(e) = self.execute_operation(operation) {
                commit_errors.push(format!("Operation {} at index {}: {}", Self::operation_name(operation), idx, e));
            }
        }

        if !commit_errors.is_empty() {
            Self::rollback_operations(self, transaction, &engine_tx_ids)?;
            transaction.status = TransactionStatus::Aborted;
            return Err(StalkDBError::Transaction(format!(
                "Commit phase failed: {}",
                commit_errors.join("; ")
            )));
        }

        if let Some(cm) = &self.engines.consistency {
            if cm.get_consistency_level() == ConsistencyLevel::Strong {
                for rule in cm.get_rules().await {
                    if !rule.required {
                        continue;
                    }
                    match cm.check_consistency(rule.rule_type).await {
                        Ok(ConsistencyCheckResult::Consistent) => {}
                        Ok(ConsistencyCheckResult::Inconsistent { violations }) => {
                            let descriptions: Vec<_> =
                                violations.iter().map(|v| v.description.clone()).collect();
                            Self::rollback_operations(self, transaction, &engine_tx_ids)?;
                            transaction.status = TransactionStatus::Aborted;
                            return Err(StalkDBError::Transaction(format!(
                                "Consistency check failed: {}",
                                descriptions.join("; ")
                            )));
                        }
                        Ok(ConsistencyCheckResult::Error(msg)) => {
                            Self::rollback_operations(self, transaction, &engine_tx_ids)?;
                            transaction.status = TransactionStatus::Aborted;
                            return Err(StalkDBError::Transaction(format!(
                                "Consistency check error: {}",
                                msg
                            )));
                        }
                        Err(e) => {
                            Self::rollback_operations(self, transaction, &engine_tx_ids)?;
                            transaction.status = TransactionStatus::Aborted;
                            return Err(e);
                        }
                    }
                }
            }
        }

        self.commit_engine_transactions(&engine_tx_ids)?;
        transaction.status = TransactionStatus::Committed;
        Ok(())
    }

    /// Откатить транзакцию
    pub async fn rollback(&self, transaction_id: Uuid) -> Result<()> {
        let mut transactions = self.transactions.write().await;

        let transaction = transactions
            .get_mut(&transaction_id)
            .ok_or_else(|| StalkDBError::Transaction("Transaction not found".to_string()))?;

        if transaction.status != TransactionStatus::Active {
            return Err(StalkDBError::Transaction(format!(
                "Transaction {} is not active",
                transaction_id
            )));
        }

        Self::rollback_operations(self, transaction, &HashMap::new())?;
        transaction.status = TransactionStatus::RolledBack;
        Ok(())
    }

    /// Prepare-phase validation for a single operation (commit prepare phase).
    pub fn validate_operation(operation: &CrossModelOperation, idx: usize) -> std::result::Result<(), String> {
        match operation {
            CrossModelOperation::Relational { model, operation, params, .. } => {
                if *model != DataModel::Relational {
                    return Ok(());
                }
                if params.is_empty()
                    && (operation == "INSERT" || operation == "UPDATE" || operation == "DELETE")
                {
                    return Err(format!(
                        "Operation {} at index {} requires parameters",
                        operation, idx
                    ));
                }
            }
            CrossModelOperation::KeyValue {
                model,
                operation,
                key,
                value,
                ..
            } => {
                if *model != DataModel::KeyValue {
                    return Ok(());
                }
                if key.is_empty() {
                    return Err(format!(
                        "Key-Value operation {} at index {} requires a key",
                        operation, idx
                    ));
                }
                if operation == "SET" && value.is_none() {
                    return Err(format!("SET operation at index {} requires a value", idx));
                }
            }
            CrossModelOperation::FullText {
                model,
                operation,
                index_name,
                params,
                ..
            } => {
                if *model != DataModel::FullText {
                    return Ok(());
                }
                if index_name.is_empty() {
                    return Err(format!(
                        "Full-text operation {} at index {} requires an index name",
                        operation, idx
                    ));
                }
                if operation == "INDEX" && params.is_empty() {
                    return Err(format!(
                        "INDEX operation at index {} requires document content",
                        idx
                    ));
                }
            }
        }
        Ok(())
    }

    fn mark_prepared_model(operation: &CrossModelOperation, prepared: &mut HashSet<DataModel>) {
        match operation {
            CrossModelOperation::Relational { model, .. } if *model == DataModel::Relational => {
                prepared.insert(DataModel::Relational);
            }
            CrossModelOperation::KeyValue { model, .. } if *model == DataModel::KeyValue => {
                prepared.insert(DataModel::KeyValue);
            }
            CrossModelOperation::FullText { model, .. } if *model == DataModel::FullText => {
                prepared.insert(DataModel::FullText);
            }
            _ => {}
        }
    }

    fn begin_engine_transactions(
        &self,
        prepared_models: &HashSet<DataModel>,
    ) -> Result<HashMap<DataModel, u64>> {
        let mut engine_tx_ids = HashMap::new();
        if prepared_models.contains(&DataModel::Relational) {
            if let Some(tm) = &self.engines.relational_tm {
                let tx_id = tm.begin(IsolationLevel::ReadCommitted)?;
                engine_tx_ids.insert(DataModel::Relational, tx_id);
            }
        }
        if prepared_models.contains(&DataModel::KeyValue) {
            if let Some(tm) = &self.engines.keyvalue_tm {
                let tx_id = tm.begin(IsolationLevel::ReadCommitted)?;
                engine_tx_ids.insert(DataModel::KeyValue, tx_id);
            }
        }
        if prepared_models.contains(&DataModel::FullText) {
            if let Some(tm) = &self.engines.fulltext_tm {
                let tx_id = tm.begin(IsolationLevel::ReadCommitted)?;
                engine_tx_ids.insert(DataModel::FullText, tx_id);
            }
        }
        Ok(engine_tx_ids)
    }

    fn commit_engine_transactions(&self, engine_tx_ids: &HashMap<DataModel, u64>) -> Result<()> {
        for (model, tx_id) in engine_tx_ids {
            match model {
                DataModel::Relational => {
                    if let Some(tm) = &self.engines.relational_tm {
                        tm.commit(*tx_id)?;
                    }
                }
                DataModel::KeyValue => {
                    if let Some(tm) = &self.engines.keyvalue_tm {
                        tm.commit(*tx_id)?;
                    }
                }
                DataModel::FullText => {
                    if let Some(tm) = &self.engines.fulltext_tm {
                        tm.commit(*tx_id)?;
                    }
                }
            }
        }
        Ok(())
    }

    fn abort_engine_transactions(&self, engine_tx_ids: &HashMap<DataModel, u64>) {
        for (model, tx_id) in engine_tx_ids {
            match model {
                DataModel::Relational => {
                    if let Some(tm) = &self.engines.relational_tm {
                        let _ = tm.rollback(*tx_id);
                    }
                }
                DataModel::KeyValue => {
                    if let Some(tm) = &self.engines.keyvalue_tm {
                        let _ = tm.rollback(*tx_id);
                    }
                }
                DataModel::FullText => {
                    if let Some(tm) = &self.engines.fulltext_tm {
                        let _ = tm.rollback(*tx_id);
                    }
                }
            }
        }
    }

    fn execute_operation(&self, operation: &mut CrossModelOperation) -> Result<()> {
        match operation {
            CrossModelOperation::Relational {
                model,
                operation: op,
                params,
                old_value,
                result,
                ..
            } => {
                if *model != DataModel::Relational {
                    return Ok(());
                }
                if let Some(backend) = &self.engines.relational_backend {
                    let undo = backend.execute(op, params)?;
                    if old_value.is_none() {
                        *old_value = undo;
                    }
                }
                *result = Some(OperationResult::Success);
            }
            CrossModelOperation::KeyValue {
                model,
                operation: op,
                key,
                value,
                old_value,
                result,
                ..
            } => {
                if *model != DataModel::KeyValue {
                    return Ok(());
                }
                if let Some(backend) = &self.engines.keyvalue_backend {
                    let previous = backend.execute(op, key, value.as_deref())?;
                    if old_value.is_none() {
                        *old_value = previous;
                    }
                }
                *result = Some(OperationResult::Success);
            }
            CrossModelOperation::FullText {
                model,
                operation: op,
                index_name,
                params,
                old_value,
                result,
                ..
            } => {
                if *model != DataModel::FullText {
                    return Ok(());
                }
                if let Some(backend) = &self.engines.fulltext_backend {
                    let previous = backend.execute(op, index_name, params)?;
                    if old_value.is_none() {
                        *old_value = previous;
                    }
                }
                *result = Some(OperationResult::Success);
            }
        }
        Ok(())
    }

    fn rollback_operations(
        manager: &CrossModelTransactionManager,
        transaction: &mut CrossModelTransaction,
        engine_tx_ids: &HashMap<DataModel, u64>,
    ) -> Result<()> {
        let mut rollback_errors: Vec<String> = Vec::new();

        for operation in transaction.operations.iter_mut().rev() {
            let was_executed = match operation {
                CrossModelOperation::Relational { result, .. }
                | CrossModelOperation::KeyValue { result, .. }
                | CrossModelOperation::FullText { result, .. } => matches!(
                    result,
                    Some(OperationResult::Success) | Some(OperationResult::Warning(_))
                ),
            };

            if !was_executed {
                continue;
            }

            let rollback_result = match operation {
                CrossModelOperation::Relational {
                    model,
                    operation: op,
                    params,
                    old_value,
                    result,
                    ..
                } => {
                    if *model != DataModel::Relational {
                        Ok(())
                    } else if let Some(backend) = &manager.engines.relational_backend {
                        backend
                            .rollback(op, params, old_value.as_deref())
                            .map(|_| *result = Some(OperationResult::NotExecuted))
                    } else {
                        *result = Some(OperationResult::NotExecuted);
                        Ok(())
                    }
                }
                CrossModelOperation::KeyValue {
                    model,
                    operation: op,
                    key,
                    old_value,
                    result,
                    ..
                } => {
                    if *model != DataModel::KeyValue {
                        Ok(())
                    } else if let Some(backend) = &manager.engines.keyvalue_backend {
                        backend
                            .rollback(op, key, old_value.as_deref())
                            .map(|_| *result = Some(OperationResult::NotExecuted))
                    } else {
                        *result = Some(OperationResult::NotExecuted);
                        Ok(())
                    }
                }
                CrossModelOperation::FullText {
                    model,
                    operation: op,
                    index_name,
                    params,
                    old_value,
                    result,
                    ..
                } => {
                    if *model != DataModel::FullText {
                        Ok(())
                    } else if let Some(backend) = &manager.engines.fulltext_backend {
                        backend
                            .rollback(op, index_name, params, old_value.as_deref())
                            .map(|_| *result = Some(OperationResult::NotExecuted))
                    } else {
                        *result = Some(OperationResult::NotExecuted);
                        Ok(())
                    }
                }
            };

            if let Err(e) = rollback_result {
                rollback_errors.push(e.to_string());
            }
        }

        manager.abort_engine_transactions(engine_tx_ids);

        if !rollback_errors.is_empty() {
            tracing::warn!(
                "Some rollback operations failed: {}",
                rollback_errors.join("; ")
            );
        }

        Ok(())
    }

    fn operation_name(operation: &CrossModelOperation) -> &str {
        match operation {
            CrossModelOperation::Relational { operation, .. } => operation,
            CrossModelOperation::KeyValue { operation, .. } => operation,
            CrossModelOperation::FullText { operation, .. } => operation,
        }
    }

    /// Получить статус транзакции
    pub async fn get_status(&self, transaction_id: Uuid) -> Result<TransactionStatus> {
        let transactions = self.transactions.read().await;
        
        let transaction = transactions.get(&transaction_id)
            .ok_or_else(|| StalkDBError::Transaction("Transaction not found".to_string()))?;

        Ok(transaction.status)
    }

    /// Получить информацию о транзакции
    pub async fn get_transaction(&self, transaction_id: Uuid) -> Result<CrossModelTransaction> {
        let transactions = self.transactions.read().await;
        
        let transaction = transactions.get(&transaction_id)
            .ok_or_else(|| StalkDBError::Transaction("Transaction not found".to_string()))?
            .clone();

        Ok(transaction)
    }

    /// Очистить завершённые транзакции
    pub async fn cleanup(&self, max_age_seconds: u64) -> Result<usize> {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_secs();

        let mut transactions = self.transactions.write().await;
        let initial_len = transactions.len();

        transactions.retain(|_, transaction| {
            let is_finished = transaction.status == TransactionStatus::Committed ||
                             transaction.status == TransactionStatus::RolledBack ||
                             transaction.status == TransactionStatus::Aborted;
            
            !(is_finished && (now - transaction.created_at) > max_age_seconds)
        });

        Ok(initial_len - transactions.len())
    }
}

impl Default for CrossModelTransactionManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_cross_model_transaction_begin() {
        let manager = CrossModelTransactionManager::new();

        let id = manager.begin().await.unwrap();
        let status = manager.get_status(id).await.unwrap();
        assert_eq!(status, TransactionStatus::Active);
    }

    #[tokio::test]
    async fn test_cross_model_transaction_commit() {
        let manager = CrossModelTransactionManager::new();

        let id = manager.begin().await.unwrap();
        
        let operation = CrossModelOperation::Relational {
            model: DataModel::Relational,
            operation: "INSERT".to_string(),
            params: vec!["users".to_string(), "1".to_string()],
            old_value: None,
            result: None,
        };
        
        manager.add_operation(id, operation).await.unwrap();
        manager.commit(id).await.unwrap();
        
        let status = manager.get_status(id).await.unwrap();
        assert_eq!(status, TransactionStatus::Committed);
    }

    #[tokio::test]
    async fn test_cross_model_transaction_rollback() {
        let manager = CrossModelTransactionManager::new();

        let id = manager.begin().await.unwrap();
        
        let operation = CrossModelOperation::KeyValue {
            model: DataModel::KeyValue,
            operation: "SET".to_string(),
            key: "test_key".to_string(),
            value: Some("test_value".to_string()),
            old_value: None,
            result: None,
        };
        
        manager.add_operation(id, operation).await.unwrap();
        manager.rollback(id).await.unwrap();
        
        let status = manager.get_status(id).await.unwrap();
        assert_eq!(status, TransactionStatus::RolledBack);
    }
}

