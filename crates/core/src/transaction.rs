//! Transaction manager для StalkDB

use crate::error::{Result, StalkDBError};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, RwLock};
use chrono::{DateTime, Utc};

/// Уровень изоляции транзакций
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IsolationLevel {
    ReadUncommitted,
    ReadCommitted,
    RepeatableRead,
    Serializable,
}

/// Состояние транзакции
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TransactionState {
    Active,
    Committing,
    Committed,
    Aborting,
    Aborted,
}

/// Изменение в транзакции
#[derive(Debug, Clone)]
pub enum Change {
    Write { key: Vec<u8>, value: Vec<u8>, old_value: Option<Vec<u8>> },
    Delete { key: Vec<u8>, old_value: Vec<u8> },
}

/// Транзакция
#[derive(Clone)]
pub struct Transaction {
    pub id: TransactionId,
    pub isolation_level: IsolationLevel,
    pub state: TransactionState,
    pub start_time: DateTime<Utc>,
    pub changes: Vec<Change>,
    pub read_set: HashSet<Vec<u8>>,
    pub write_set: HashSet<Vec<u8>>,
}

pub type TransactionId = u64;

impl Transaction {
    pub fn new(id: TransactionId, isolation_level: IsolationLevel) -> Self {
        Self {
            id,
            isolation_level,
            state: TransactionState::Active,
            start_time: Utc::now(),
            changes: Vec::new(),
            read_set: HashSet::new(),
            write_set: HashSet::new(),
        }
    }

    pub fn id(&self) -> TransactionId {
        self.id
    }

    pub fn isolation_level(&self) -> IsolationLevel {
        self.isolation_level
    }

    pub fn state(&self) -> TransactionState {
        self.state
    }

    /// Добавить изменение
    pub fn add_change(&mut self, change: Change) {
        match &change {
            Change::Write { key, .. } => {
                self.write_set.insert(key.clone());
                self.changes.push(change);
            }
            Change::Delete { key, .. } => {
                self.write_set.insert(key.clone());
                self.changes.push(change);
            }
        }
    }

    /// Добавить ключ в read set
    pub fn add_read(&mut self, key: Vec<u8>) {
        self.read_set.insert(key);
    }

    /// Откатить все изменения
    pub fn rollback_changes(&mut self) {
        self.changes.clear();
        self.read_set.clear();
        self.write_set.clear();
        self.state = TransactionState::Aborted;
    }
}

/// Менеджер транзакций
pub struct TransactionManager {
    active_transactions: Arc<RwLock<HashMap<TransactionId, Transaction>>>,
    next_id: std::sync::atomic::AtomicU64,
}

impl TransactionManager {
    pub fn new() -> Self {
        Self {
            active_transactions: Arc::new(RwLock::new(HashMap::new())),
            next_id: std::sync::atomic::AtomicU64::new(1),
        }
    }

    /// Начать новую транзакцию
    pub fn begin(&self, isolation_level: IsolationLevel) -> Result<TransactionId> {
        let id = self.next_id.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let transaction = Transaction::new(id, isolation_level);
        
        let mut transactions = self.active_transactions.write()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("Transaction lock error: {}", e)
            )))?;
        
        transactions.insert(id, transaction);
        
        Ok(id)
    }

    /// Получить транзакцию
    pub fn get_transaction(&self, id: TransactionId) -> Result<Transaction> {
        let transactions = self.active_transactions.read()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("Transaction lock error: {}", e)
            )))?;
        
        transactions.get(&id)
            .cloned()
            .ok_or_else(|| StalkDBError::InvalidArgument(
                format!("Transaction {} not found", id)
            ))
    }

    /// Зафиксировать транзакцию
    pub fn commit(&self, id: TransactionId) -> Result<Vec<Change>> {
        let mut transactions = self.active_transactions.write()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("Transaction lock error: {}", e)
            )))?;
        
        let mut transaction = transactions.remove(&id)
            .ok_or_else(|| StalkDBError::InvalidArgument(
                format!("Transaction {} not found", id)
            ))?;
        
        if transaction.state != TransactionState::Active {
            return Err(StalkDBError::InvalidArgument(
                format!("Transaction {} is not active", id)
            ));
        }
        
        transaction.state = TransactionState::Committed;
        let changes = transaction.changes.clone();
        
        Ok(changes)
    }

    /// Откатить транзакцию
    pub fn rollback(&self, id: TransactionId) -> Result<()> {
        let mut transactions = self.active_transactions.write()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("Transaction lock error: {}", e)
            )))?;
        
        let mut transaction = transactions.remove(&id)
            .ok_or_else(|| StalkDBError::InvalidArgument(
                format!("Transaction {} not found", id)
            ))?;
        
        transaction.rollback_changes();
        
        Ok(())
    }

    /// Проверить существует ли транзакция
    pub fn exists(&self, id: TransactionId) -> bool {
        let transactions = self.active_transactions.read()
            .unwrap_or_else(|_| panic!("Transaction lock poisoned"));
        transactions.contains_key(&id)
    }

    /// Получить список активных транзакций
    pub fn active_transactions(&self) -> Vec<TransactionId> {
        let transactions = self.active_transactions.read()
            .unwrap_or_else(|_| panic!("Transaction lock poisoned"));
        transactions.keys().cloned().collect()
    }

    /// Получить количество активных транзакций
    pub fn active_transactions_count(&self) -> usize {
        let transactions = self.active_transactions.read()
            .unwrap_or_else(|_| panic!("Transaction lock poisoned"));
        transactions.len()
    }
}

impl Default for TransactionManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_transaction_manager_begin() {
        let manager = TransactionManager::new();
        let tx_id = manager.begin(IsolationLevel::ReadCommitted).unwrap();
        assert_eq!(tx_id, 1);
    }

    #[test]
    fn test_transaction_commit() {
        let manager = TransactionManager::new();
        let tx_id = manager.begin(IsolationLevel::ReadCommitted).unwrap();
        
        let transaction = manager.get_transaction(tx_id).unwrap();
        assert_eq!(transaction.state(), TransactionState::Active);
        
        let changes = manager.commit(tx_id).unwrap();
        assert_eq!(changes.len(), 0);
        
        assert!(!manager.exists(tx_id));
    }

    #[test]
    fn test_transaction_rollback() {
        let manager = TransactionManager::new();
        let tx_id = manager.begin(IsolationLevel::ReadCommitted).unwrap();
        
        manager.rollback(tx_id).unwrap();
        
        assert!(!manager.exists(tx_id));
    }

    #[test]
    fn test_transaction_changes() {
        let manager = TransactionManager::new();
        let tx_id = manager.begin(IsolationLevel::ReadCommitted).unwrap();
        
        let mut transaction = manager.get_transaction(tx_id).unwrap();
        transaction.add_change(Change::Write {
            key: b"key1".to_vec(),
            value: b"value1".to_vec(),
            old_value: None,
        });
        
        assert_eq!(transaction.write_set.len(), 1);
        assert_eq!(transaction.changes.len(), 1);
    }
}


