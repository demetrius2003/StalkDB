//! MVCC (Multi-Version Concurrency Control) для StalkDB

use crate::error::{Result, StalkDBError};
use crate::transaction::{TransactionId, IsolationLevel};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::{SystemTime, UNIX_EPOCH};

/// Версия данных для MVCC
#[derive(Debug, Clone)]
pub struct Version {
    pub transaction_id: TransactionId,
    pub timestamp: u64,
    pub data: Vec<u8>,
    pub next: Option<Arc<Version>>,
    pub created_by: TransactionId,
    pub deleted: bool,
}

impl Version {
    pub fn new(
        transaction_id: TransactionId,
        data: Vec<u8>,
        created_by: TransactionId,
    ) -> Self {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        
        Self {
            transaction_id,
            timestamp,
            data,
            next: None,
            created_by,
            deleted: false,
        }
    }

    /// Проверить видимость версии для транзакции
    pub fn is_visible_to(
        &self,
        tx_id: TransactionId,
        isolation: IsolationLevel,
        active_transactions: &HashMap<TransactionId, u64>, // tx_id -> start_timestamp
    ) -> bool {
        match isolation {
            IsolationLevel::ReadUncommitted => {
                // Видны все версии, даже незакоммиченные
                true
            }
            IsolationLevel::ReadCommitted => {
                // Видны только закоммиченные версии
                // Или версии созданные этой транзакцией
                self.transaction_id == tx_id || 
                !active_transactions.contains_key(&self.transaction_id)
            }
            IsolationLevel::RepeatableRead | IsolationLevel::Serializable => {
                // Видны только версии закоммиченные до начала транзакции
                // Или версии созданные этой транзакцией
                if self.transaction_id == tx_id {
                    return true;
                }
                
                let tx_start = active_transactions.get(&tx_id).copied().unwrap_or(0);
                !active_transactions.contains_key(&self.transaction_id) &&
                self.timestamp < tx_start
            }
        }
    }
}

/// MVCC Storage - хранилище версий данных
pub struct MVCCStorage {
    versions: HashMap<Vec<u8>, Arc<Version>>, // key -> latest version
    active_transactions: HashMap<TransactionId, u64>, // tx_id -> start_timestamp
}

impl Default for MVCCStorage {
    fn default() -> Self {
        Self::new()
    }
}

impl MVCCStorage {
    pub fn new() -> Self {
        Self {
            versions: HashMap::new(),
            active_transactions: HashMap::new(),
        }
    }

    /// Получить видимую версию для транзакции
    pub fn get_visible_version(
        &self,
        key: &[u8],
        tx_id: TransactionId,
        isolation: IsolationLevel,
    ) -> Option<Arc<Version>> {
        let mut current = self.versions.get(key)?.clone();
        
        loop {
            if current.is_visible_to(tx_id, isolation, &self.active_transactions) {
                if current.deleted {
                    return None; // Версия удалена
                }
                return Some(current);
            }
            
            // Переходим к предыдущей версии
            match &current.next {
                Some(next) => current = next.clone(),
                None => return None, // Нет видимой версии
            }
        }
    }

    /// Создать новую версию
    pub fn create_version(
        &mut self,
        key: Vec<u8>,
        data: Vec<u8>,
        tx_id: TransactionId,
    ) -> Result<()> {
        let version = Arc::new(Version::new(tx_id, data, tx_id));
        
        // Вставляем новую версию в начало цепочки
        if let Some(old_version) = self.versions.get(&key) {
            // Создаём новую версию с ссылкой на старую
            let new_version = Arc::new(Version {
                transaction_id: tx_id,
                timestamp: version.timestamp,
                data: version.data.clone(),
                next: Some(old_version.clone()),
                created_by: tx_id,
                deleted: false,
            });
            self.versions.insert(key, new_version);
        } else {
            self.versions.insert(key, version);
        }
        
        Ok(())
    }

    /// Пометить версию как удалённую
    pub fn mark_deleted(
        &mut self,
        key: &[u8],
        tx_id: TransactionId,
    ) -> Result<()> {
        if let Some(version) = self.versions.get(key) {
            // Создаём новую версию с deleted=true
            let deleted_version = Arc::new(Version {
                transaction_id: tx_id,
                timestamp: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_millis() as u64,
                data: vec![],
                next: Some(version.clone()),
                created_by: tx_id,
                deleted: true,
            });
            self.versions.insert(key.to_vec(), deleted_version);
        }
        
        Ok(())
    }

    /// Зарегистрировать активную транзакцию
    pub fn register_transaction(&mut self, tx_id: TransactionId) {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis() as u64;
        self.active_transactions.insert(tx_id, timestamp);
    }

    /// Удалить транзакцию из активных
    pub fn unregister_transaction(&mut self, tx_id: TransactionId) {
        self.active_transactions.remove(&tx_id);
    }

    /// Очистить старые версии
    pub fn cleanup_old_versions(&mut self, before_timestamp: u64) -> usize {
        let mut cleaned = 0;
        
        // Упрощённая реализация: удаляем версии старше указанного timestamp
        // В реальной реализации нужно быть осторожнее с цепочками версий
        self.versions.retain(|_, version| {
            if version.timestamp < before_timestamp && 
               !self.active_transactions.contains_key(&version.transaction_id) {
                cleaned += 1;
                false
            } else {
                true
            }
        });
        
        cleaned
    }

    fn collect_chain(head: &Arc<Version>) -> Vec<Arc<Version>> {
        let mut chain = Vec::new();
        let mut current = Some(head.clone());
        while let Some(version) = current {
            chain.push(version.clone());
            current = version.next.clone();
        }
        chain
    }

    fn rebuild_chain(kept: &[Arc<Version>]) -> Option<Arc<Version>> {
        if kept.is_empty() {
            return None;
        }
        let mut new_head: Option<Arc<Version>> = None;
        for version in kept.iter().rev() {
            new_head = Some(Arc::new(Version {
                transaction_id: version.transaction_id,
                timestamp: version.timestamp,
                data: version.data.clone(),
                next: new_head,
                created_by: version.created_by,
                deleted: version.deleted,
            }));
        }
        new_head
    }

    /// Удалить все версии, созданные указанной транзакцией
    pub fn purge_transaction_versions(&mut self, tx_id: TransactionId) -> usize {
        let keys: Vec<Vec<u8>> = self.versions.keys().cloned().collect();
        let mut purged = 0;

        for key in keys {
            if let Some(head) = self.versions.get(&key).cloned() {
                let chain = Self::collect_chain(&head);
                let before = chain.len();
                let kept: Vec<_> = chain
                    .into_iter()
                    .filter(|v| v.created_by != tx_id)
                    .collect();
                purged += before - kept.len();

                if let Some(new_head) = Self::rebuild_chain(&kept) {
                    self.versions.insert(key, new_head);
                } else {
                    self.versions.remove(&key);
                }
            }
        }

        self.unregister_transaction(tx_id);
        purged
    }
}

/// MVCC Manager - управляет MVCC
pub struct MVCCManager {
    storage: Arc<RwLock<MVCCStorage>>,
    #[allow(dead_code)]
    clock: Arc<std::sync::atomic::AtomicU64>,
}

impl MVCCManager {
    pub fn new() -> Self {
        Self {
            storage: Arc::new(RwLock::new(MVCCStorage::new())),
            clock: Arc::new(std::sync::atomic::AtomicU64::new(1)),
        }
    }

    /// Начать транзакцию
    pub fn begin_transaction(&self, tx_id: TransactionId) -> Result<()> {
        let mut storage = self.storage.write()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("MVCC lock error: {}", e)
            )))?;
        
        storage.register_transaction(tx_id);
        Ok(())
    }

    /// Прочитать данные
    pub fn read(
        &self,
        tx_id: TransactionId,
        key: &[u8],
        isolation: IsolationLevel,
    ) -> Result<Option<Vec<u8>>> {
        let storage = self.storage.read()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("MVCC lock error: {}", e)
            )))?;
        
        match storage.get_visible_version(key, tx_id, isolation) {
            Some(version) => Ok(Some(version.data.clone())),
            None => Ok(None),
        }
    }

    /// Записать данные
    pub fn write(
        &self,
        tx_id: TransactionId,
        key: &[u8],
        value: &[u8],
    ) -> Result<()> {
        let mut storage = self.storage.write()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("MVCC lock error: {}", e)
            )))?;
        
        storage.create_version(key.to_vec(), value.to_vec(), tx_id)?;
        Ok(())
    }

    /// Удалить данные
    pub fn delete(
        &self,
        tx_id: TransactionId,
        key: &[u8],
    ) -> Result<()> {
        let mut storage = self.storage.write()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("MVCC lock error: {}", e)
            )))?;
        
        storage.mark_deleted(key, tx_id)?;
        Ok(())
    }

    /// Зафиксировать транзакцию
    pub fn commit(&self, tx_id: TransactionId) -> Result<()> {
        let mut storage = self.storage.write()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("MVCC lock error: {}", e)
            )))?;
        
        // Удаляем транзакцию из активных
        storage.unregister_transaction(tx_id);
        Ok(())
    }

    /// Откатить транзакцию
    pub fn abort(&self, tx_id: TransactionId) -> Result<()> {
        let mut storage = self.storage.write()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("MVCC lock error: {}", e)
            )))?;
        
        // Удаляем все версии, созданные этой транзакцией
        storage.purge_transaction_versions(tx_id);

        Ok(())
    }

    /// Очистить старые версии
    pub fn cleanup_old_versions(&self, before_timestamp: u64) -> Result<usize> {
        let mut storage = self.storage.write()
            .map_err(|e| StalkDBError::Io(std::io::Error::other(format!("MVCC lock error: {}", e)
            )))?;
        
        Ok(storage.cleanup_old_versions(before_timestamp))
    }
}

impl Default for MVCCManager {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_mvcc_read_write() {
        let mvcc = MVCCManager::new();
        let tx_id = 1;
        
        mvcc.begin_transaction(tx_id).unwrap();
        mvcc.write(tx_id, b"key1", b"value1").unwrap();
        
        let value = mvcc.read(tx_id, b"key1", IsolationLevel::ReadCommitted).unwrap();
        assert_eq!(value, Some(b"value1".to_vec()));
        
        mvcc.commit(tx_id).unwrap();
    }

    #[test]
    fn test_mvcc_isolation_read_committed() {
        let mvcc = MVCCManager::new();
        
        // Транзакция 1 записывает данные
        let tx1 = 1;
        mvcc.begin_transaction(tx1).unwrap();
        mvcc.write(tx1, b"key1", b"value1").unwrap();
        
        // Транзакция 2 не видит незакоммиченные данные
        let tx2 = 2;
        mvcc.begin_transaction(tx2).unwrap();
        let value = mvcc.read(tx2, b"key1", IsolationLevel::ReadCommitted).unwrap();
        assert_eq!(value, None); // Не видит незакоммиченные данные
        
        // Коммитим транзакцию 1
        mvcc.commit(tx1).unwrap();
        
        // Теперь транзакция 2 видит данные
        let value = mvcc.read(tx2, b"key1", IsolationLevel::ReadCommitted).unwrap();
        assert_eq!(value, Some(b"value1".to_vec()));
        
        mvcc.commit(tx2).unwrap();
    }

    #[test]
    fn test_mvcc_delete() {
        let mvcc = MVCCManager::new();
        let tx_id = 1;
        
        mvcc.begin_transaction(tx_id).unwrap();
        mvcc.write(tx_id, b"key1", b"value1").unwrap();
        mvcc.commit(tx_id).unwrap();
        
        // Удаляем
        let tx2 = 2;
        mvcc.begin_transaction(tx2).unwrap();
        mvcc.delete(tx2, b"key1").unwrap();
        
        // Проверяем что удалено
        let value = mvcc.read(tx2, b"key1", IsolationLevel::ReadCommitted).unwrap();
        assert_eq!(value, None);
        
        mvcc.commit(tx2).unwrap();
    }

    #[test]
    fn test_mvcc_abort_purges_uncommitted() {
        let mvcc = MVCCManager::new();

        let tx1 = 1;
        mvcc.begin_transaction(tx1).unwrap();
        mvcc.write(tx1, b"key1", b"committed").unwrap();
        mvcc.commit(tx1).unwrap();

        let tx2 = 2;
        mvcc.begin_transaction(tx2).unwrap();
        mvcc.write(tx2, b"key1", b"uncommitted").unwrap();
        mvcc.write(tx2, b"newkey", b"only_tx2").unwrap();

        let tx3 = 3;
        mvcc.begin_transaction(tx3).unwrap();
        assert_eq!(
            mvcc.read(tx3, b"key1", IsolationLevel::ReadCommitted).unwrap(),
            Some(b"committed".to_vec())
        );

        mvcc.abort(tx2).unwrap();

        assert_eq!(
            mvcc.read(tx3, b"key1", IsolationLevel::ReadCommitted).unwrap(),
            Some(b"committed".to_vec())
        );
        assert_eq!(
            mvcc.read(tx3, b"newkey", IsolationLevel::ReadCommitted).unwrap(),
            None
        );
        mvcc.commit(tx3).unwrap();
    }
}

