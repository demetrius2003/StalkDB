//! Изоляция транзакций между моделями данных для StalkDB
//! Обеспечивает изоляцию транзакций, работающих с разными моделями данных

use crate::error::{Result, StalkDBError};
use crate::cross_model_transaction::{DataModel, CrossModelTransaction};
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use tokio::sync::RwLock;

/// Уровень изоляции между моделями
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrossModelIsolationLevel {
    /// Нет изоляции (только для чтения)
    None,
    /// Изоляция чтения (read isolation)
    ReadIsolation,
    /// Полная изоляция (full isolation)
    FullIsolation,
}

/// Блокировка ресурса
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct ResourceLock {
    /// Модель данных
    pub model: DataModel,
    /// Идентификатор ресурса (таблица, ключ, индекс)
    pub resource_id: String,
    /// Тип блокировки
    pub lock_type: LockType,
}

/// Тип блокировки
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LockType {
    /// Блокировка для чтения (shared lock)
    Shared,
    /// Блокировка для записи (exclusive lock)
    Exclusive,
    /// Блокировка для обновления (update lock)
    Update,
}

/// Конфликт блокировок
#[derive(Debug, Clone)]
pub struct LockConflict {
    /// Транзакция, которая запрашивает блокировку
    pub requesting_transaction: uuid::Uuid,
    /// Транзакция, которая удерживает блокировку
    pub holding_transaction: uuid::Uuid,
    /// Ресурс, на котором возник конфликт
    pub resource: ResourceLock,
}

/// Менеджер изоляции между моделями
pub struct CrossModelIsolationManager {
    /// Уровень изоляции
    isolation_level: CrossModelIsolationLevel,
    /// Активные блокировки (resource -> transaction_id -> lock_type)
    locks: Arc<RwLock<HashMap<ResourceLock, HashMap<uuid::Uuid, LockType>>>>,
    /// Ожидающие транзакции (transaction_id -> Vec<ResourceLock>)
    waiting_transactions: Arc<RwLock<HashMap<uuid::Uuid, Vec<ResourceLock>>>>,
    /// Граф ожидания (для обнаружения deadlock)
    wait_graph: Arc<RwLock<HashMap<uuid::Uuid, HashSet<uuid::Uuid>>>>,
    /// Каналы для уведомлений о разблокировке (resource -> Vec<tokio::sync::oneshot::Sender>)
    lock_notifiers: Arc<RwLock<HashMap<ResourceLock, Vec<tokio::sync::oneshot::Sender<()>>>>>,
}

impl CrossModelIsolationManager {
    /// Создать новый менеджер изоляции
    pub fn new(isolation_level: CrossModelIsolationLevel) -> Self {
        Self {
            isolation_level,
            locks: Arc::new(RwLock::new(HashMap::new())),
            waiting_transactions: Arc::new(RwLock::new(HashMap::new())),
            wait_graph: Arc::new(RwLock::new(HashMap::new())),
            lock_notifiers: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Заблокировать ресурс
    pub async fn acquire_lock(
        &self,
        transaction_id: uuid::Uuid,
        resource: ResourceLock,
    ) -> Result<()> {
        // Пытаемся приобрести блокировку с повторными попытками
        let mut attempts = 0;
        const MAX_ATTEMPTS: u32 = 100;
        
        loop {
            // Проверяем совместимость блокировок
            if self.can_acquire_lock(transaction_id, &resource).await? {
                // Приобретаем блокировку
                let mut locks = self.locks.write().await;
                let resource_locks = locks.entry(resource.clone()).or_insert_with(HashMap::new);
                resource_locks.insert(transaction_id, resource.lock_type);
                
                // Удаляем из ожидающих, если был там
                let mut waiting = self.waiting_transactions.write().await;
                if let Some(waiting_resources) = waiting.get_mut(&transaction_id) {
                    waiting_resources.retain(|r| r != &resource);
                    if waiting_resources.is_empty() {
                        waiting.remove(&transaction_id);
                    }
                }
                
                return Ok(());
            }
            
            // Добавляем транзакцию в очередь ожидания
            self.add_waiting_transaction(transaction_id, resource.clone()).await;
            
            // Проверяем на deadlock
            if self.detect_deadlock(transaction_id).await? {
                // Удаляем из ожидающих
                let mut waiting = self.waiting_transactions.write().await;
                waiting.remove(&transaction_id);
                return Err(StalkDBError::ExecutionError(
                    "Deadlock detected".to_string()
                ));
            }
            
            // Создаём канал для уведомления о разблокировке
            let (tx, rx) = tokio::sync::oneshot::channel();
            {
                let mut notifiers = self.lock_notifiers.write().await;
                notifiers.entry(resource.clone())
                    .or_insert_with(Vec::new)
                    .push(tx);
            }
            
            // Ждём уведомления или таймаут
            attempts += 1;
            if attempts > MAX_ATTEMPTS {
                // Удаляем из ожидающих
                let mut waiting = self.waiting_transactions.write().await;
                waiting.remove(&transaction_id);
                return Err(StalkDBError::ExecutionError(
                    "Timeout waiting for lock".to_string()
                ));
            }
            
            // Ждём уведомления с таймаутом
            tokio::select! {
                _ = rx => {
                    // Получили уведомление, пробуем снова
                    continue;
                }
                _ = tokio::time::sleep(tokio::time::Duration::from_millis(100)) => {
                    // Таймаут, проверяем снова
                    continue;
                }
            }
        }
    }

    /// Освободить блокировку
    pub async fn release_lock(
        &self,
        transaction_id: uuid::Uuid,
        resource: &ResourceLock,
    ) -> Result<()> {
        let mut locks = self.locks.write().await;
        let mut was_empty = false;
        
        if let Some(resource_locks) = locks.get_mut(resource) {
            resource_locks.remove(&transaction_id);
            
            // Если больше нет блокировок на этот ресурс, удаляем запись
            if resource_locks.is_empty() {
                locks.remove(resource);
                was_empty = true;
            }
        }

        // Удаляем из графа ожидания
        let mut wait_graph = self.wait_graph.write().await;
        wait_graph.remove(&transaction_id);

        // Уведомляем ожидающие транзакции
        if was_empty {
            let mut notifiers = self.lock_notifiers.write().await;
            if let Some(notifier_list) = notifiers.remove(resource) {
                // Отправляем уведомления всем ожидающим
                for notifier in notifier_list {
                    let _ = notifier.send(());
                }
            }
        }
        
        Ok(())
    }

    /// Освободить все блокировки транзакции
    pub async fn release_all_locks(&self, transaction_id: uuid::Uuid) -> Result<()> {
        let mut locks = self.locks.write().await;
        let mut wait_graph = self.wait_graph.write().await;
        let mut waiting = self.waiting_transactions.write().await;
        let mut notifiers = self.lock_notifiers.write().await;

        // Собираем ресурсы, которые освобождаются
        let mut freed_resources = Vec::new();

        // Удаляем все блокировки транзакции
        locks.retain(|resource, resource_locks| {
            resource_locks.remove(&transaction_id);
            if resource_locks.is_empty() {
                freed_resources.push(resource.clone());
                false
            } else {
                true
            }
        });

        // Удаляем из графа ожидания
        wait_graph.remove(&transaction_id);
        waiting.remove(&transaction_id);

        // Уведомляем ожидающие транзакции об освобождённых ресурсах
        for resource in freed_resources {
            if let Some(notifier_list) = notifiers.remove(&resource) {
                for notifier in notifier_list {
                    let _ = notifier.send(());
                }
            }
        }

        Ok(())
    }

    /// Проверить, может ли транзакция приобрести блокировку
    async fn can_acquire_lock(
        &self,
        transaction_id: uuid::Uuid,
        resource: &ResourceLock,
    ) -> Result<bool> {
        let locks = self.locks.read().await;
        
        if let Some(resource_locks) = locks.get(resource) {
            // Проверяем совместимость с существующими блокировками
            for (other_tx_id, other_lock_type) in resource_locks.iter() {
                if *other_tx_id == transaction_id {
                    // Транзакция уже имеет блокировку на этот ресурс
                    // Можем обновить тип блокировки (например, Shared -> Exclusive)
                    return Ok(self.can_upgrade_lock(resource.lock_type, *other_lock_type));
                }
                
                if !self.are_locks_compatible(resource.lock_type, *other_lock_type) {
                    return Ok(false);
                }
            }
        }

        Ok(true)
    }

    /// Проверить совместимость блокировок
    fn are_locks_compatible(&self, requested: LockType, existing: LockType) -> bool {
        match (requested, existing) {
            // Shared блокировки совместимы друг с другом
            (LockType::Shared, LockType::Shared) => true,
            // Exclusive блокировка несовместима ни с чем
            (LockType::Exclusive, _) | (_, LockType::Exclusive) => false,
            // Update блокировка несовместима с Exclusive
            (LockType::Update, LockType::Update) => false,
            (LockType::Update, LockType::Shared) => true,
            (LockType::Shared, LockType::Update) => true,
        }
    }

    /// Проверить, можно ли обновить блокировку
    fn can_upgrade_lock(&self, requested: LockType, existing: LockType) -> bool {
        match (existing, requested) {
            // Можно обновить Shared -> Update -> Exclusive
            (LockType::Shared, LockType::Update) => true,
            (LockType::Shared, LockType::Exclusive) => true,
            (LockType::Update, LockType::Exclusive) => true,
            // Нельзя понизить уровень блокировки
            _ => false,
        }
    }

    /// Добавить транзакцию в очередь ожидания
    async fn add_waiting_transaction(&self, transaction_id: uuid::Uuid, resource: ResourceLock) {
        let mut waiting = self.waiting_transactions.write().await;
        waiting.entry(transaction_id)
            .or_insert_with(Vec::new)
            .push(resource);
    }

    /// Обнаружить deadlock
    async fn detect_deadlock(&self, transaction_id: uuid::Uuid) -> Result<bool> {
        let locks = self.locks.read().await;
        let mut wait_graph = self.wait_graph.write().await;

        // Строим граф ожидания
        for (resource, resource_locks) in locks.iter() {
            // Находим транзакции, которые удерживают блокировки на этом ресурсе
            let holding_txs: Vec<uuid::Uuid> = resource_locks.keys().cloned().collect();
            
            // Находим транзакции, которые ждут этот ресурс
            let waiting = self.waiting_transactions.read().await;
            for (waiting_tx_id, waiting_resources) in waiting.iter() {
                if waiting_resources.contains(resource) {
                    // Добавляем рёбра в граф ожидания
                    for holding_tx in &holding_txs {
                        wait_graph.entry(*waiting_tx_id)
                            .or_insert_with(HashSet::new)
                            .insert(*holding_tx);
                    }
                }
            }
        }

        // Проверяем наличие цикла в графе ожидания (DFS)
        let graph = wait_graph.clone();
        drop(wait_graph);
        
        Ok(self.has_cycle(&graph, transaction_id))
    }

    /// Проверить наличие цикла в графе (DFS)
    fn has_cycle(&self, graph: &HashMap<uuid::Uuid, HashSet<uuid::Uuid>>, start: uuid::Uuid) -> bool {
        let mut visited = HashSet::new();
        let mut rec_stack = HashSet::new();
        
        Self::dfs_cycle(graph, start, &mut visited, &mut rec_stack)
    }

    /// DFS для обнаружения цикла
    fn dfs_cycle(
        graph: &HashMap<uuid::Uuid, HashSet<uuid::Uuid>>,
        node: uuid::Uuid,
        visited: &mut HashSet<uuid::Uuid>,
        rec_stack: &mut HashSet<uuid::Uuid>,
    ) -> bool {
        visited.insert(node);
        rec_stack.insert(node);

        if let Some(neighbors) = graph.get(&node) {
            for neighbor in neighbors {
                if !visited.contains(neighbor) {
                    if Self::dfs_cycle(graph, *neighbor, visited, rec_stack) {
                        return true;
                    }
                } else if rec_stack.contains(neighbor) {
                    // Найден цикл
                    return true;
                }
            }
        }

        rec_stack.remove(&node);
        false
    }

    /// Предотвратить конфликт между транзакциями
    pub async fn prevent_conflict(
        &self,
        transaction1: &CrossModelTransaction,
        transaction2: &CrossModelTransaction,
    ) -> Result<()> {
        // Проверяем, работают ли транзакции с одними и теми же ресурсами
        let resources1 = self.get_transaction_resources(transaction1).await;
        let resources2 = self.get_transaction_resources(transaction2).await;

        // Находим пересечение ресурсов
        let intersection: Vec<_> = resources1.iter()
            .filter(|r| resources2.contains(r))
            .cloned()
            .collect();

        if !intersection.is_empty() {
            // Есть конфликт - применяем стратегию изоляции
            match self.isolation_level {
                CrossModelIsolationLevel::None => {
                    // Нет изоляции - разрешаем конфликт
                    Ok(())
                }
                CrossModelIsolationLevel::ReadIsolation => {
                    // Изоляция чтения - проверяем, что хотя бы одна транзакция только читает
                    if self.is_read_only(transaction1) || self.is_read_only(transaction2) {
                        Ok(())
                    } else {
                        Err(StalkDBError::ExecutionError(
                            "Write conflict detected".to_string()
                        ))
                    }
                }
                CrossModelIsolationLevel::FullIsolation => {
                    // Полная изоляция - конфликт недопустим
                    Err(StalkDBError::ExecutionError(
                        "Transaction conflict detected".to_string()
                    ))
                }
            }
        } else {
            Ok(())
        }
    }

    /// Получить ресурсы транзакции
    async fn get_transaction_resources(
        &self,
        transaction: &CrossModelTransaction,
    ) -> Vec<ResourceLock> {
        let mut resources = Vec::new();
        
        for operation in &transaction.operations {
            match operation {
                crate::cross_model_transaction::CrossModelOperation::Relational { model, params, .. } => {
                    if let Some(table_name) = params.first() {
                        resources.push(ResourceLock {
                            model: *model,
                            resource_id: table_name.clone(),
                            lock_type: LockType::Exclusive,
                        });
                    }
                }
                crate::cross_model_transaction::CrossModelOperation::KeyValue { model, key, .. } => {
                    resources.push(ResourceLock {
                        model: *model,
                        resource_id: key.clone(),
                        lock_type: LockType::Exclusive,
                    });
                }
                crate::cross_model_transaction::CrossModelOperation::FullText { model, index_name, .. } => {
                    resources.push(ResourceLock {
                        model: *model,
                        resource_id: index_name.clone(),
                        lock_type: LockType::Exclusive,
                    });
                }
            }
        }
        
        resources
    }

    /// Проверить, является ли транзакция только для чтения
    fn is_read_only(&self, transaction: &CrossModelTransaction) -> bool {
        use crate::cross_model_transaction::CrossModelOperation;
        
        // Проверяем все операции транзакции
        for operation in &transaction.operations {
            match operation {
                CrossModelOperation::Relational { operation, .. } => {
                    if matches!(operation.as_str(), "INSERT" | "UPDATE" | "DELETE" | "CREATE" | "DROP") {
                        return false;
                    }
                }
                CrossModelOperation::KeyValue { operation, .. } => {
                    if matches!(operation.as_str(), "SET" | "DELETE") {
                        return false;
                    }
                }
                CrossModelOperation::FullText { operation, .. } => {
                    if matches!(operation.as_str(), "INDEX" | "DELETE") {
                        return false;
                    }
                }
            }
        }
        
        true
    }

    /// Получить уровень изоляции
    pub fn get_isolation_level(&self) -> CrossModelIsolationLevel {
        self.isolation_level
    }

    /// Установить уровень изоляции
    pub fn set_isolation_level(&mut self, level: CrossModelIsolationLevel) {
        self.isolation_level = level;
    }

    /// Получить статистику блокировок
    pub async fn get_lock_stats(&self) -> LockStats {
        let locks = self.locks.read().await;
        let waiting = self.waiting_transactions.read().await;
        
        LockStats {
            total_locks: locks.len(),
            total_waiting: waiting.len(),
            locks_by_model: {
                let mut stats = HashMap::new();
                for resource in locks.keys() {
                    *stats.entry(resource.model).or_insert(0) += 1;
                }
                stats
            },
        }
    }
}

/// Статистика блокировок
#[derive(Debug, Clone)]
pub struct LockStats {
    /// Общее количество активных блокировок
    pub total_locks: usize,
    /// Количество ожидающих транзакций
    pub total_waiting: usize,
    /// Блокировки по моделям данных
    pub locks_by_model: HashMap<DataModel, usize>,
}

impl Default for CrossModelIsolationManager {
    fn default() -> Self {
        Self::new(CrossModelIsolationLevel::FullIsolation)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cross_model_transaction::TransactionStatus;

    #[tokio::test]
    async fn test_lock_acquisition() {
        let manager = CrossModelIsolationManager::new(CrossModelIsolationLevel::FullIsolation);
        let tx_id = uuid::Uuid::new_v4();
        let resource = ResourceLock {
            model: DataModel::Relational,
            resource_id: "users".to_string(),
            lock_type: LockType::Shared,
        };

        let result = manager.acquire_lock(tx_id, resource.clone()).await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_lock_compatibility() {
        let manager = CrossModelIsolationManager::new(CrossModelIsolationLevel::FullIsolation);
        
        // Shared блокировки совместимы
        assert!(manager.are_locks_compatible(LockType::Shared, LockType::Shared));
        
        // Exclusive блокировка несовместима
        assert!(!manager.are_locks_compatible(LockType::Exclusive, LockType::Shared));
    }

    #[tokio::test]
    async fn test_lock_release() {
        let manager = CrossModelIsolationManager::new(CrossModelIsolationLevel::FullIsolation);
        let tx_id = uuid::Uuid::new_v4();
        let resource = ResourceLock {
            model: DataModel::Relational,
            resource_id: "users".to_string(),
            lock_type: LockType::Shared,
        };

        manager.acquire_lock(tx_id, resource.clone()).await.unwrap();
        let result = manager.release_lock(tx_id, &resource).await;
        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_deadlock_detection() {
        let manager = CrossModelIsolationManager::new(CrossModelIsolationLevel::FullIsolation);
        let tx1 = uuid::Uuid::new_v4();
        let tx2 = uuid::Uuid::new_v4();
        
        // Создаём простой граф ожидания для теста
        let mut wait_graph = manager.wait_graph.write().await;
        wait_graph.insert(tx1, [tx2].iter().cloned().collect());
        wait_graph.insert(tx2, [tx1].iter().cloned().collect());
        drop(wait_graph);

        // Проверяем наличие цикла
        let wait_graph_guard = manager.wait_graph.read().await;
        let has_cycle = manager.has_cycle(&wait_graph_guard, tx1);
        assert!(has_cycle);
    }

    #[tokio::test]
    async fn test_prevent_conflict() {
        use crate::cross_model_transaction::CrossModelTransaction;
        
        let manager = CrossModelIsolationManager::new(CrossModelIsolationLevel::FullIsolation);
        
        // Создаём две транзакции с конфликтующими ресурсами
        let tx1 = CrossModelTransaction {
            id: uuid::Uuid::new_v4(),
            operations: vec![
                crate::cross_model_transaction::CrossModelOperation::Relational {
                    model: DataModel::Relational,
                    operation: "UPDATE".to_string(),
                    params: vec!["users".to_string()],
                    old_value: None,
                    result: None,
                },
            ],
            status: TransactionStatus::Active,
            created_at: 0,
        };
        
        let tx2 = CrossModelTransaction {
            id: uuid::Uuid::new_v4(),
            operations: vec![
                crate::cross_model_transaction::CrossModelOperation::Relational {
                    model: DataModel::Relational,
                    operation: "UPDATE".to_string(),
                    params: vec!["users".to_string()],
                    old_value: None,
                    result: None,
                },
            ],
            status: TransactionStatus::Active,
            created_at: 0,
        };
        
        // При полной изоляции должен быть конфликт
        let result = manager.prevent_conflict(&tx1, &tx2).await;
        assert!(result.is_err());
    }

    #[tokio::test]
    async fn test_read_only_detection() {
        use crate::cross_model_transaction::CrossModelTransaction;
        
        let manager = CrossModelIsolationManager::new(CrossModelIsolationLevel::ReadIsolation);
        
        // Транзакция только для чтения
        let read_tx = CrossModelTransaction {
            id: uuid::Uuid::new_v4(),
            operations: vec![
                crate::cross_model_transaction::CrossModelOperation::Relational {
                    model: DataModel::Relational,
                    operation: "SELECT".to_string(),
                    params: vec!["users".to_string()],
                    old_value: None,
                    result: None,
                },
            ],
            status: TransactionStatus::Active,
            created_at: 0,
        };
        
        assert!(manager.is_read_only(&read_tx));
        
        // Транзакция с записью
        let write_tx = CrossModelTransaction {
            id: uuid::Uuid::new_v4(),
            operations: vec![
                crate::cross_model_transaction::CrossModelOperation::Relational {
                    model: DataModel::Relational,
                    operation: "INSERT".to_string(),
                    params: vec!["users".to_string()],
                    old_value: None,
                    result: None,
                },
            ],
            status: TransactionStatus::Active,
            created_at: 0,
        };
        
        assert!(!manager.is_read_only(&write_tx));
    }

    #[tokio::test]
    async fn test_lock_upgrade() {
        let manager = CrossModelIsolationManager::new(CrossModelIsolationLevel::FullIsolation);
        let tx_id = uuid::Uuid::new_v4();
        let resource = ResourceLock {
            model: DataModel::Relational,
            resource_id: "users".to_string(),
            lock_type: LockType::Shared,
        };
        
        // Приобретаем Shared блокировку
        manager.acquire_lock(tx_id, resource.clone()).await.unwrap();
        
        // Должно быть возможно обновление Shared -> Exclusive
        assert!(manager.can_upgrade_lock(LockType::Exclusive, LockType::Shared));
    }

    #[tokio::test]
    async fn test_release_all_locks() {
        let manager = CrossModelIsolationManager::new(CrossModelIsolationLevel::FullIsolation);
        let tx_id = uuid::Uuid::new_v4();
        
        let resource1 = ResourceLock {
            model: DataModel::Relational,
            resource_id: "users".to_string(),
            lock_type: LockType::Shared,
        };
        
        let resource2 = ResourceLock {
            model: DataModel::KeyValue,
            resource_id: "key1".to_string(),
            lock_type: LockType::Exclusive,
        };
        
        // Приобретаем несколько блокировок
        manager.acquire_lock(tx_id, resource1.clone()).await.unwrap();
        manager.acquire_lock(tx_id, resource2.clone()).await.unwrap();
        
        // Освобождаем все блокировки
        let result = manager.release_all_locks(tx_id).await;
        assert!(result.is_ok());
        
        // Проверяем, что блокировки освобождены
        let locks = manager.locks.read().await;
        assert!(locks.is_empty());
    }

    #[tokio::test]
    async fn test_get_lock_stats() {
        let manager = CrossModelIsolationManager::new(CrossModelIsolationLevel::FullIsolation);
        let tx_id = uuid::Uuid::new_v4();
        
        let resource = ResourceLock {
            model: DataModel::Relational,
            resource_id: "users".to_string(),
            lock_type: LockType::Shared,
        };
        
        manager.acquire_lock(tx_id, resource).await.unwrap();
        
        let stats = manager.get_lock_stats().await;
        assert_eq!(stats.total_locks, 1);
        assert_eq!(stats.total_waiting, 0);
        assert_eq!(stats.locks_by_model.get(&DataModel::Relational), Some(&1));
    }
}

