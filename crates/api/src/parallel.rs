//! Параллельная обработка запросов для StalkDB
//! Оптимизация параллельного выполнения запросов, индексации и поиска

use std::sync::Arc;
use tokio::sync::Semaphore;
use tokio::task::JoinHandle;
use std::collections::HashMap;
use tokio::sync::RwLock;
use serde::{Serialize, Deserialize};

use crate::router::{Query, QueryResult};
use stalkdb_core::error::Result;

/// Конфигурация параллельной обработки
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParallelConfig {
    /// Максимальное количество параллельных запросов
    pub max_concurrent_queries: usize,
    /// Максимальное количество параллельных операций индексации
    pub max_concurrent_indexing: usize,
    /// Максимальное количество параллельных операций поиска
    pub max_concurrent_search: usize,
    /// Включена ли параллельная обработка
    pub enabled: bool,
}

impl Default for ParallelConfig {
    fn default() -> Self {
        Self {
            max_concurrent_queries: 100,
            max_concurrent_indexing: 10,
            max_concurrent_search: 50,
            enabled: true,
        }
    }
}

/// Менеджер параллельной обработки
pub struct ParallelExecutor {
    /// Конфигурация
    config: ParallelConfig,
    /// Семафор для ограничения параллельных запросов
    query_semaphore: Arc<Semaphore>,
    /// Семафор для ограничения параллельных операций индексации
    indexing_semaphore: Arc<Semaphore>,
    /// Семафор для ограничения параллельных операций поиска
    search_semaphore: Arc<Semaphore>,
    /// Активные задачи
    active_tasks: Arc<RwLock<HashMap<u64, JoinHandle<Result<QueryResult>>>>>,
    /// Счётчик задач
    task_counter: Arc<RwLock<u64>>,
}

impl ParallelExecutor {
    /// Создать новый менеджер параллельной обработки
    pub fn new(config: ParallelConfig) -> Self {
        Self {
            query_semaphore: Arc::new(Semaphore::new(config.max_concurrent_queries)),
            indexing_semaphore: Arc::new(Semaphore::new(config.max_concurrent_indexing)),
            search_semaphore: Arc::new(Semaphore::new(config.max_concurrent_search)),
            active_tasks: Arc::new(RwLock::new(HashMap::new())),
            task_counter: Arc::new(RwLock::new(0)),
            config,
        }
    }

    /// Выполнить запрос параллельно
    pub async fn execute_query<F, Fut>(
        &self,
        query: Query,
        executor: F,
    ) -> Result<QueryResult>
    where
        F: FnOnce(Query) -> Fut + Send + 'static,
        Fut: std::future::Future<Output = Result<QueryResult>> + Send + 'static,
    {
        if !self.config.enabled {
            return executor(query).await;
        }

        // Получаем разрешение на выполнение
        let _permit = self.query_semaphore.acquire().await
            .map_err(|e| stalkdb_core::error::StalkDBError::ExecutionError(
                format!("Failed to acquire semaphore: {}", e)
            ))?;

        // Генерируем ID задачи
        let task_id = {
            let mut counter = self.task_counter.write().await;
            *counter += 1;
            *counter
        };

        // Выполняем запрос
        let result = executor(query).await;

        // Удаляем задачу из активных
        {
            let mut tasks = self.active_tasks.write().await;
            tasks.remove(&task_id);
        }

        result
    }

    /// Выполнить операцию индексации параллельно
    pub async fn execute_indexing<F, Fut>(
        &self,
        operation: F,
    ) -> Result<()>
    where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: std::future::Future<Output = Result<()>> + Send + 'static,
    {
        if !self.config.enabled {
            return operation().await;
        }

        // Получаем разрешение на выполнение
        let _permit = self.indexing_semaphore.acquire().await
            .map_err(|e| stalkdb_core::error::StalkDBError::ExecutionError(
                format!("Failed to acquire indexing semaphore: {}", e)
            ))?;

        // Выполняем операцию
        operation().await
    }

    /// Выполнить операцию поиска параллельно
    pub async fn execute_search<F, Fut>(
        &self,
        operation: F,
    ) -> Result<QueryResult>
    where
        F: FnOnce() -> Fut + Send + 'static,
        Fut: std::future::Future<Output = Result<QueryResult>> + Send + 'static,
    {
        if !self.config.enabled {
            return operation().await;
        }

        // Получаем разрешение на выполнение
        let _permit = self.search_semaphore.acquire().await
            .map_err(|e| stalkdb_core::error::StalkDBError::ExecutionError(
                format!("Failed to acquire search semaphore: {}", e)
            ))?;

        // Выполняем операцию
        operation().await
    }

    /// Выполнить несколько запросов параллельно
    pub async fn execute_queries_parallel<F, Fut>(
        &self,
        queries: Vec<Query>,
        executor: F,
    ) -> Vec<Result<QueryResult>>
    where
        F: Fn(Query) -> Fut + Send + Sync + 'static,
        Fut: std::future::Future<Output = Result<QueryResult>> + Send + 'static,
    {
        if !self.config.enabled {
            // Последовательное выполнение
            let mut results = Vec::new();
            for query in queries {
                results.push(executor(query).await);
            }
            return results;
        }

        // Параллельное выполнение
        // Обёртываем executor в Arc для безопасного использования в async move
        let executor_arc = Arc::new(executor);
        let mut handles = Vec::new();
        for query in queries {
            let semaphore = self.query_semaphore.clone();
            let executor_clone = executor_arc.clone();
            
            let handle = tokio::spawn(async move {
                let _permit = semaphore.acquire().await.ok();
                executor_clone(query).await
            });
            
            handles.push(handle);
        }

        // Ждём завершения всех задач
        let mut results = Vec::new();
        for handle in handles {
            match handle.await {
                Ok(result) => results.push(result),
                Err(e) => results.push(Err(stalkdb_core::error::StalkDBError::ExecutionError(
                    format!("Task panicked: {}", e)
                ))),
            }
        }

        results
    }

    /// Получить статистику параллельной обработки
    pub async fn get_stats(&self) -> ParallelStats {
        let tasks = self.active_tasks.read().await;
        let counter = self.task_counter.read().await;
        
        ParallelStats {
            active_tasks: tasks.len(),
            total_tasks: *counter,
            max_concurrent_queries: self.config.max_concurrent_queries,
            max_concurrent_indexing: self.config.max_concurrent_indexing,
            max_concurrent_search: self.config.max_concurrent_search,
            available_query_slots: self.query_semaphore.available_permits(),
            available_indexing_slots: self.indexing_semaphore.available_permits(),
            available_search_slots: self.search_semaphore.available_permits(),
            enabled: self.config.enabled,
        }
    }

    /// Обновить конфигурацию
    pub fn update_config(&mut self, config: ParallelConfig) {
        self.config = config.clone();
        // Обновляем семафоры
        self.query_semaphore = Arc::new(Semaphore::new(config.max_concurrent_queries));
        self.indexing_semaphore = Arc::new(Semaphore::new(config.max_concurrent_indexing));
        self.search_semaphore = Arc::new(Semaphore::new(config.max_concurrent_search));
    }

    /// Включить параллельную обработку
    pub fn enable(&mut self) {
        self.config.enabled = true;
    }

    /// Выключить параллельную обработку
    pub fn disable(&mut self) {
        self.config.enabled = false;
    }

    /// Проверить, включена ли параллельная обработка
    pub fn is_enabled(&self) -> bool {
        self.config.enabled
    }
}

/// Статистика параллельной обработки
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ParallelStats {
    /// Количество активных задач
    pub active_tasks: usize,
    /// Общее количество выполненных задач
    pub total_tasks: u64,
    /// Максимальное количество параллельных запросов
    pub max_concurrent_queries: usize,
    /// Максимальное количество параллельных операций индексации
    pub max_concurrent_indexing: usize,
    /// Максимальное количество параллельных операций поиска
    pub max_concurrent_search: usize,
    /// Доступные слоты для запросов
    pub available_query_slots: usize,
    /// Доступные слоты для индексации
    pub available_indexing_slots: usize,
    /// Доступные слоты для поиска
    pub available_search_slots: usize,
    /// Включена ли параллельная обработка
    pub enabled: bool,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn test_parallel_executor_creation() {
        let config = ParallelConfig::default();
        let executor = ParallelExecutor::new(config);
        assert!(executor.is_enabled());
    }

    #[tokio::test]
    async fn test_execute_query() {
        let config = ParallelConfig {
            max_concurrent_queries: 10,
            max_concurrent_indexing: 5,
            max_concurrent_search: 10,
            enabled: true,
        };
        let executor = ParallelExecutor::new(config);
        
        let query = Query {
            query_type: crate::router::QueryType::Relational,
            content: "SELECT * FROM test".to_string(),
        };

        let result = executor.execute_query(query, |_q| async move {
            // Симуляция выполнения запроса
            tokio::time::sleep(Duration::from_millis(10)).await;
            Ok(QueryResult {
                rows: vec![],
                columns: vec![],
            })
        }).await;

        assert!(result.is_ok());
    }

    #[tokio::test]
    async fn test_execute_queries_parallel() {
        let config = ParallelConfig {
            max_concurrent_queries: 10,
            max_concurrent_indexing: 5,
            max_concurrent_search: 10,
            enabled: true,
        };
        let executor = ParallelExecutor::new(config);
        
        let queries = vec![
            Query {
                query_type: crate::router::QueryType::Relational,
                content: "SELECT * FROM test1".to_string(),
            },
            Query {
                query_type: crate::router::QueryType::Relational,
                content: "SELECT * FROM test2".to_string(),
            },
            Query {
                query_type: crate::router::QueryType::Relational,
                content: "SELECT * FROM test3".to_string(),
            },
        ];

        let results = executor.execute_queries_parallel(queries, |_q| async move {
            // Симуляция выполнения запроса
            tokio::time::sleep(Duration::from_millis(10)).await;
            Ok(QueryResult {
                rows: vec![],
                columns: vec![],
            })
        }).await;

        assert_eq!(results.len(), 3);
        for result in results {
            assert!(result.is_ok());
        }
    }

    #[tokio::test]
    async fn test_get_stats() {
        let config = ParallelConfig::default();
        let executor = ParallelExecutor::new(config);
        
        let stats = executor.get_stats().await;
        assert_eq!(stats.max_concurrent_queries, 100);
        assert_eq!(stats.max_concurrent_indexing, 10);
        assert_eq!(stats.max_concurrent_search, 50);
        assert!(stats.enabled);
    }

    #[tokio::test]
    async fn test_disable_parallel() {
        let mut executor = ParallelExecutor::new(ParallelConfig::default());
        executor.disable();
        assert!(!executor.is_enabled());
    }
}

