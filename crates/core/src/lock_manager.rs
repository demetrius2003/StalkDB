//! Lock Manager для StalkDB

use crate::error::{Result, StalkDBError};
use crate::transaction::TransactionId;
use std::collections::{HashMap, HashSet, VecDeque};

/// Тип блокировки
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LockType {
    Shared,    // Для чтения
    Exclusive, // Для записи
}

/// Блокировка (совместимость типов)
#[derive(Debug, Clone)]
pub struct Lock {
    pub key: Vec<u8>,
    pub lock_type: LockType,
    pub transaction_id: TransactionId,
    pub granted: bool,
    pub waiters: VecDeque<TransactionId>,
}

impl Lock {
    pub fn new(key: Vec<u8>, lock_type: LockType, transaction_id: TransactionId) -> Self {
        Self {
            key,
            lock_type,
            transaction_id,
            granted: false,
            waiters: VecDeque::new(),
        }
    }

    /// Проверить совместимость удерживаемой и запрашиваемой блокировок
    pub fn is_compatible(&self, other_type: LockType) -> bool {
        Self::types_compatible(self.lock_type, other_type)
    }

    pub fn types_compatible(held: LockType, requested: LockType) -> bool {
        matches!((held, requested), (LockType::Shared, LockType::Shared))
    }
}

/// Состояние блокировки на одном ключе
#[derive(Debug, Clone, Default)]
struct LockEntry {
    holders: HashMap<TransactionId, LockType>,
    waiters: VecDeque<(TransactionId, LockType)>,
}

impl LockEntry {
    fn can_grant(&self, lock_type: LockType, tx_id: TransactionId) -> bool {
        if let Some(&held) = self.holders.get(&tx_id) {
            return held == lock_type
                || (held == LockType::Shared && lock_type == LockType::Shared)
                || (held == LockType::Shared
                    && lock_type == LockType::Exclusive
                    && self.holders.len() == 1);
        }
        if self.holders.is_empty() {
            return true;
        }
        if lock_type == LockType::Shared {
            return self
                .holders
                .values()
                .all(|&t| t == LockType::Shared);
        }
        false
    }
}

/// Lock Manager - управляет блокировками
pub struct LockManager {
    locks: HashMap<Vec<u8>, LockEntry>,
    transaction_locks: HashMap<TransactionId, Vec<Vec<u8>>>,
}

impl LockManager {
    pub fn new() -> Self {
        Self {
            locks: HashMap::new(),
            transaction_locks: HashMap::new(),
        }
    }

    fn track_lock(&mut self, tx_id: TransactionId, key: Vec<u8>) {
        let keys = self.transaction_locks.entry(tx_id).or_default();
        if !keys.contains(&key) {
            keys.push(key);
        }
    }

    fn grant_compatible_waiters(&mut self, key: &[u8]) {
        let key_vec = key.to_vec();
        let mut granted: Vec<(TransactionId, LockType)> = Vec::new();
        {
            let Some(entry) = self.locks.get_mut(&key_vec) else {
                return;
            };
            while let Some(&(front_tx, front_type)) = entry.waiters.front() {
                if entry.can_grant(front_type, front_tx) {
                    entry.waiters.pop_front();
                    entry.holders.insert(front_tx, front_type);
                    granted.push((front_tx, front_type));
                } else {
                    break;
                }
            }
            if entry.holders.is_empty() && entry.waiters.is_empty() {
                self.locks.remove(&key_vec);
            }
        }
        for (tx_id, _) in granted {
            self.track_lock(tx_id, key_vec.clone());
        }
    }

    /// Запросить блокировку
    pub fn acquire(
        &mut self,
        tx_id: TransactionId,
        key: &[u8],
        lock_type: LockType,
    ) -> Result<()> {
        let key_vec = key.to_vec();
        let entry = self.locks.entry(key_vec.clone()).or_default();

        if entry.can_grant(lock_type, tx_id) {
            if let Some(&held) = entry.holders.get(&tx_id) {
                if held == LockType::Shared && lock_type == LockType::Exclusive {
                    entry.holders.insert(tx_id, LockType::Exclusive);
                }
            } else {
                entry.holders.insert(tx_id, lock_type);
                self.track_lock(tx_id, key_vec);
            }
            return Ok(());
        }

        entry.waiters.push_back((tx_id, lock_type));

        if let Some(cycle) = self.detect_deadlock() {
            if cycle.contains(&tx_id) {
                if let Some(entry) = self.locks.get_mut(&key_vec) {
                    entry.waiters.retain(|&(w, _)| w != tx_id);
                    if entry.holders.is_empty() && entry.waiters.is_empty() {
                        self.locks.remove(&key_vec);
                    }
                }
                return Err(StalkDBError::Transaction(format!(
                    "Deadlock detected involving transaction {tx_id}"
                )));
            }
        }

        Err(StalkDBError::Transaction(format!(
            "Lock conflict: transaction {tx_id} waiting for lock on key"
        )))
    }

    /// Освободить блокировку
    pub fn release(&mut self, tx_id: TransactionId, key: &[u8]) -> Result<()> {
        let key_vec = key.to_vec();

        if let Some(entry) = self.locks.get_mut(&key_vec) {
            if !entry.holders.contains_key(&tx_id) {
                return Err(StalkDBError::InvalidArgument(format!(
                    "Transaction {tx_id} does not own lock on key"
                )));
            }
            entry.holders.remove(&tx_id);
            if entry.holders.is_empty() {
                self.grant_compatible_waiters(&key_vec);
            }
        }

        if let Some(locks) = self.transaction_locks.get_mut(&tx_id) {
            locks.retain(|k| k != &key_vec);
            if locks.is_empty() {
                self.transaction_locks.remove(&tx_id);
            }
        }

        Ok(())
    }

    /// Освободить все блокировки транзакции
    pub fn release_all(&mut self, tx_id: TransactionId) -> Result<()> {
        let keys = self
            .transaction_locks
            .remove(&tx_id)
            .unwrap_or_default();
        for key in keys {
            if let Some(entry) = self.locks.get_mut(&key) {
                entry.holders.remove(&tx_id);
            }
            self.grant_compatible_waiters(&key);
        }
        Ok(())
    }

    /// Обнаружить deadlock
    pub fn detect_deadlock(&self) -> Option<Vec<TransactionId>> {
        let mut wait_graph: HashMap<TransactionId, HashSet<TransactionId>> = HashMap::new();

        for entry in self.locks.values() {
            for &(waiter, wait_type) in &entry.waiters {
                for (&holder, &holder_type) in &entry.holders {
                    if !Lock::types_compatible(holder_type, wait_type) {
                        wait_graph.entry(waiter).or_default().insert(holder);
                    }
                }
            }
        }

        if wait_graph.is_empty() {
            return None;
        }

        let mut visited = HashSet::new();
        let mut rec_stack = HashSet::new();
        let mut cycle_path = Vec::new();

        for &start_tx in wait_graph.keys() {
            if !visited.contains(&start_tx)
                && Self::dfs_find_cycle(
                    &wait_graph,
                    start_tx,
                    &mut visited,
                    &mut rec_stack,
                    &mut cycle_path,
                )
            {
                return Some(cycle_path);
            }
        }

        None
    }

    fn dfs_find_cycle(
        graph: &HashMap<TransactionId, HashSet<TransactionId>>,
        node: TransactionId,
        visited: &mut HashSet<TransactionId>,
        rec_stack: &mut HashSet<TransactionId>,
        path: &mut Vec<TransactionId>,
    ) -> bool {
        visited.insert(node);
        rec_stack.insert(node);
        path.push(node);

        if let Some(neighbors) = graph.get(&node) {
            for &neighbor in neighbors {
                if !visited.contains(&neighbor) {
                    if Self::dfs_find_cycle(graph, neighbor, visited, rec_stack, path) {
                        return true;
                    }
                } else if rec_stack.contains(&neighbor) {
                    if let Some(pos) = path.iter().position(|&x| x == neighbor) {
                        path.drain(0..pos);
                        path.push(neighbor);
                        return true;
                    }
                }
            }
        }

        rec_stack.remove(&node);
        path.pop();
        false
    }

    /// Выбрать транзакцию-жертву для разрешения deadlock
    pub fn resolve_deadlock(&self, deadlock_cycle: &[TransactionId]) -> Option<TransactionId> {
        if deadlock_cycle.is_empty() {
            return None;
        }

        let mut best_victim = deadlock_cycle[0];
        let mut min_locks = self.get_transaction_locks(best_victim).len();

        for &tx_id in deadlock_cycle.iter().skip(1) {
            let lock_count = self.get_transaction_locks(tx_id).len();
            if lock_count < min_locks || (lock_count == min_locks && tx_id < best_victim) {
                best_victim = tx_id;
                min_locks = lock_count;
            }
        }

        Some(best_victim)
    }

    /// Принудительно освободить блокировки транзакции (для разрешения deadlock)
    pub fn force_release(&mut self, tx_id: TransactionId) -> Result<()> {
        for entry in self.locks.values_mut() {
            entry.waiters.retain(|&(waiter, _)| waiter != tx_id);
        }
        self.release_all(tx_id)
    }

    /// Получить список блокировок транзакции
    pub fn get_transaction_locks(&self, tx_id: TransactionId) -> Vec<Vec<u8>> {
        self.transaction_locks
            .get(&tx_id)
            .cloned()
            .unwrap_or_default()
    }
}

impl Default for LockManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
impl LockManager {
    /// Добавить ожидающую транзакцию без проверки deadlock (для unit-тестов графа ожидания).
    fn enqueue_waiter_for_test(
        &mut self,
        tx_id: TransactionId,
        key: &[u8],
        lock_type: LockType,
    ) {
        self.locks
            .entry(key.to_vec())
            .or_default()
            .waiters
            .push_back((tx_id, lock_type));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lock_acquire_release() {
        let mut manager = LockManager::new();
        let tx_id = 1;

        manager.acquire(tx_id, b"key1", LockType::Exclusive).unwrap();
        manager.release(tx_id, b"key1").unwrap();
    }

    #[test]
    fn test_shared_locks_compatible() {
        let mut manager = LockManager::new();

        manager.acquire(1, b"key1", LockType::Shared).unwrap();
        manager.acquire(2, b"key1", LockType::Shared).unwrap();

        assert_eq!(manager.get_transaction_locks(1).len(), 1);
        assert_eq!(manager.get_transaction_locks(2).len(), 1);

        manager.release(1, b"key1").unwrap();
        manager.release(2, b"key1").unwrap();
    }

    #[test]
    fn test_lock_conflict() {
        let mut manager = LockManager::new();
        let tx1 = 1;
        let tx2 = 2;

        manager.acquire(tx1, b"key1", LockType::Exclusive).unwrap();

        let result = manager.acquire(tx2, b"key1", LockType::Exclusive);
        assert!(result.is_err());

        manager.release(tx1, b"key1").unwrap();
        manager.acquire(tx2, b"key1", LockType::Exclusive).unwrap();
    }

    #[test]
    fn test_lock_release_all() {
        let mut manager = LockManager::new();
        let tx_id = 1;

        manager.acquire(tx_id, b"key1", LockType::Exclusive).unwrap();
        manager.acquire(tx_id, b"key2", LockType::Exclusive).unwrap();

        manager.release_all(tx_id).unwrap();

        assert!(manager.get_transaction_locks(tx_id).is_empty());
    }

    #[test]
    fn test_acquire_detects_deadlock() {
        let mut manager = LockManager::new();
        let tx1 = 1;
        let tx2 = 2;

        manager.acquire(tx1, b"key1", LockType::Exclusive).unwrap();
        manager.acquire(tx2, b"key2", LockType::Exclusive).unwrap();

        let _ = manager.acquire(tx1, b"key2", LockType::Exclusive);
        let result = manager.acquire(tx2, b"key1", LockType::Exclusive);
        assert!(result.is_err());
        assert!(
            result
                .unwrap_err()
                .to_string()
                .contains("Deadlock detected")
        );
    }

    #[test]
    fn test_detect_deadlock_simple() {
        let mut manager = LockManager::new();

        let tx1 = 1;
        let tx2 = 2;

        manager.acquire(tx1, b"key1", LockType::Exclusive).unwrap();
        manager.acquire(tx2, b"key2", LockType::Exclusive).unwrap();

        let _ = manager.acquire(tx1, b"key2", LockType::Exclusive);
        manager.enqueue_waiter_for_test(tx2, b"key1", LockType::Exclusive);

        let deadlock = manager.detect_deadlock();
        assert!(deadlock.is_some());
        let cycle = deadlock.unwrap();
        assert!(cycle.contains(&tx1));
        assert!(cycle.contains(&tx2));
    }

    #[test]
    fn test_detect_deadlock_three_way() {
        let mut manager = LockManager::new();

        let tx1 = 1;
        let tx2 = 2;
        let tx3 = 3;

        manager.acquire(tx1, b"key1", LockType::Exclusive).unwrap();
        manager.acquire(tx2, b"key2", LockType::Exclusive).unwrap();
        manager.acquire(tx3, b"key3", LockType::Exclusive).unwrap();

        let _ = manager.acquire(tx1, b"key2", LockType::Exclusive);
        let _ = manager.acquire(tx2, b"key3", LockType::Exclusive);
        manager.enqueue_waiter_for_test(tx3, b"key1", LockType::Exclusive);

        let deadlock = manager.detect_deadlock();
        assert!(deadlock.is_some());
        let cycle = deadlock.unwrap();
        assert!(cycle.len() >= 3);
        assert!(cycle.contains(&tx1));
        assert!(cycle.contains(&tx2));
        assert!(cycle.contains(&tx3));
    }

    #[test]
    fn test_no_deadlock() {
        let mut manager = LockManager::new();

        let tx1 = 1;
        let tx2 = 2;

        manager.acquire(tx1, b"key1", LockType::Exclusive).unwrap();
        let _ = manager.acquire(tx2, b"key1", LockType::Exclusive);

        let deadlock = manager.detect_deadlock();
        assert!(deadlock.is_none());
    }

    #[test]
    fn test_resolve_deadlock() {
        let mut manager = LockManager::new();

        let tx1 = 1;
        let tx2 = 2;

        manager.acquire(tx1, b"key1", LockType::Exclusive).unwrap();
        manager.acquire(tx2, b"key2", LockType::Exclusive).unwrap();

        let _ = manager.acquire(tx1, b"key2", LockType::Exclusive);
        manager.enqueue_waiter_for_test(tx2, b"key1", LockType::Exclusive);

        let deadlock = manager.detect_deadlock().unwrap();
        let victim = manager.resolve_deadlock(&deadlock);

        assert!(victim.is_some());
        let victim_id = victim.unwrap();
        assert!(deadlock.contains(&victim_id));

        manager.force_release(victim_id).unwrap();

        assert!(manager.detect_deadlock().is_none());
    }

    #[test]
    fn test_force_release() {
        let mut manager = LockManager::new();

        let tx1 = 1;
        let tx2 = 2;

        manager.acquire(tx1, b"key1", LockType::Exclusive).unwrap();
        manager.acquire(tx2, b"key2", LockType::Exclusive).unwrap();

        let _ = manager.acquire(tx1, b"key2", LockType::Exclusive);

        let entry = manager.locks.get(b"key2".as_slice()).unwrap();
        assert!(entry.waiters.iter().any(|&(w, _)| w == tx1));

        manager.force_release(tx1).unwrap();

        let entry = manager.locks.get(b"key2".as_slice()).unwrap();
        assert!(!entry.waiters.iter().any(|&(w, _)| w == tx1));
        assert!(manager.get_transaction_locks(tx1).is_empty());
    }

    #[test]
    fn test_exclusive_blocks_shared() {
        let mut manager = LockManager::new();

        manager.acquire(1, b"key1", LockType::Exclusive).unwrap();
        let result = manager.acquire(2, b"key1", LockType::Shared);
        assert!(result.is_err());

        manager.release(1, b"key1").unwrap();
        manager.acquire(2, b"key1", LockType::Shared).unwrap();
    }
}
