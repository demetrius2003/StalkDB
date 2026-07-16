//! Key-Value хранилище для StalkDB

use crate::table::KeyValueTable;
use crate::error::{Result, KeyValueError};
use std::collections::HashMap;
use std::sync::{Arc, RwLock, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::time::interval;

/// Key-Value хранилище
pub struct KeyValueStore {
    pub name: String,
    pub tables: Arc<RwLock<HashMap<String, Arc<KeyValueTable>>>>,
    cleanup_interval: Duration,
    shutdown_tx: Arc<Mutex<Option<mpsc::Sender<()>>>>,
}

impl KeyValueStore {
    /// Создать новое хранилище
    pub fn new(name: String) -> Self {
        Self::with_cleanup_interval(name, Duration::from_secs(60))
    }

    /// Создать новое хранилище с настраиваемым интервалом очистки
    pub fn with_cleanup_interval(name: String, cleanup_interval: Duration) -> Self {
        Self {
            name,
            tables: Arc::new(RwLock::new(HashMap::new())),
            cleanup_interval,
            shutdown_tx: Arc::new(Mutex::new(None)),
        }
    }

    /// Запустить фоновый процесс очистки TTL
    pub fn start_cleanup_task(&self) {
        let tables = Arc::clone(&self.tables);
        let interval_duration = self.cleanup_interval;
        let (tx, mut rx) = mpsc::channel::<()>(1);
        *self.shutdown_tx.lock().unwrap() = Some(tx);

        tokio::spawn(async move {
            let mut interval = interval(interval_duration);
            loop {
                tokio::select! {
                    _ = interval.tick() => {
                        // Очистка истёкших записей во всех таблицах
                        let tables_guard = match tables.read() {
                            Ok(guard) => guard,
                            Err(_) => continue,
                        };
                        
                        let table_names: Vec<String> = tables_guard.keys().cloned().collect();
                        drop(tables_guard);
                        
                        for table_name in table_names {
                            if let Ok(tables_guard) = tables.read() {
                                if let Some(table) = tables_guard.get(&table_name) {
                                    let _ = table.cleanup_expired();
                                }
                            }
                        }
                    }
                    _ = rx.recv() => {
                        // Получен сигнал остановки
                        break;
                    }
                }
            }
        });
    }

    /// Остановить фоновый процесс очистки TTL
    pub fn stop_cleanup_task(&self) {
        if let Some(tx) = self.shutdown_tx.lock().unwrap().take() {
            let _ = tx.try_send(());
        }
    }

    /// Создать таблицу
    pub fn create_table(&self, name: String) -> Result<()> {
        let mut tables = self.tables.write()
            .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
        
        if tables.contains_key(&name) {
            return Err(KeyValueError::TableExists(name));
        }
        
        let table = Arc::new(KeyValueTable::new(name.clone()));
        tables.insert(name, table);
        
        Ok(())
    }

    /// Удалить таблицу
    pub fn drop_table(&self, name: &str) -> Result<()> {
        let mut tables = self.tables.write()
            .map_err(|_| KeyValueError::Storage("Failed to acquire write lock".to_string()))?;
        
        tables.remove(name)
            .ok_or_else(|| KeyValueError::TableNotFound(name.to_string()))?;
        
        Ok(())
    }

    /// Получить таблицу
    pub fn get_table(&self, name: &str) -> Result<Arc<KeyValueTable>> {
        let tables = self.tables.read()
            .map_err(|_| KeyValueError::Storage("Failed to acquire read lock".to_string()))?;
        
        tables.get(name)
            .cloned()
            .ok_or_else(|| KeyValueError::TableNotFound(name.to_string()))
    }

    /// Получить список таблиц
    pub fn list_tables(&self) -> Result<Vec<String>> {
        let tables = self.tables.read()
            .map_err(|_| KeyValueError::Storage("Failed to acquire read lock".to_string()))?;
        
        Ok(tables.keys().cloned().collect())
    }

    /// Проверить существует ли таблица
    pub fn table_exists(&self, name: &str) -> bool {
        let tables = self.tables.read()
            .unwrap_or_else(|_| panic!("Table lock poisoned"));
        tables.contains_key(name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_store_create_table() {
        let store = KeyValueStore::new("test_store".to_string());
        store.create_table("table1".to_string()).unwrap();
        assert!(store.table_exists("table1"));
    }

    #[test]
    fn test_store_drop_table() {
        let store = KeyValueStore::new("test_store".to_string());
        store.create_table("table1".to_string()).unwrap();
        store.drop_table("table1").unwrap();
        assert!(!store.table_exists("table1"));
    }

    #[tokio::test]
    async fn test_cleanup_task() {
        let store = KeyValueStore::with_cleanup_interval(
            "test_store".to_string(),
            std::time::Duration::from_millis(100)
        );
        
        // Создаём таблицу и добавляем ключ с TTL (1 секунда)
        store.create_table("test_table".to_string()).unwrap();
        let table = store.get_table("test_table").unwrap();
        table.set_with_ttl(
            "key1".to_string(),
            crate::KeyValue::String("value1".to_string()),
            1
        ).unwrap();
        
        // Проверяем, что ключ существует
        assert!(table.get("key1").unwrap().is_some());
        
        // Запускаем фоновый процесс очистки
        store.start_cleanup_task();
        
        // Ждём, пока TTL истечёт (1 секунда) + время на очистку
        tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
        
        // Проверяем, что ключ удалён
        assert!(table.get("key1").unwrap().is_none());
        
        // Останавливаем процесс очистки
        store.stop_cleanup_task();
        
        // Даём время на завершение задачи
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }
}

