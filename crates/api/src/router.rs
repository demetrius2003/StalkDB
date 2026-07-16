//! Query Router для StalkDB

use stalkdb_core::error::{Result, StalkDBError};
use crate::sql::{parse_sql, SqlStatement, FromClause, SelectColumn, SelectStatement};
use crate::sql_render::render_select_statement;
use crate::correlation::{correlate_inner_sql, inner_sql_is_correlated};
use crate::rest::RestApiState;
use crate::profiling::Profiler;
use crate::query_cache::{QueryCache, CacheStrategy, CacheStats};
use crate::parallel::ParallelExecutor;
use crate::query_optimizer::CombinedQueryOptimizer;
use crate::websocket::broadcast_data_change;
use stalkdb_keyvalue::KeyValue;
use stalkdb_fulltext::{FullTextIndex, SearchQuery};
use stalkdb_fulltext::search::search;
use stalkdb_relational::Filter;
use stalkdb_relational::filter::condition_needs_router;
use stalkdb_relational::row::Row;
use stalkdb_relational::subquery::{check_in_list, SubqueryOperator};
use stalkdb_relational::column::Column;
use stalkdb_relational::table::TableSchema;
use stalkdb_relational::window::{
    apply_window_functions, OrderByColumn as WindowOrderByColumn, WindowFunctionCall,
    WindowFunction as RelWindowFunction,
};
use stalkdb_relational::aggregate::{aggregate, AggregateExpression, AggregateFunction as RelAggregateFunction, ComparisonOperator as RelComparisonOperator, GroupBy, Having};
use std::sync::Arc;
use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};
use std::collections::hash_map::DefaultHasher;
use tokio::sync::RwLock;
use serde_json::Value;
use base64::{engine::general_purpose, Engine};

/// Кэш релевантности: ключ `(column, query)` → `row_id → score`.
type MatchScoreCache = HashMap<(String, String), HashMap<u64, f64>>;

/// Условие на ключ для оптимизации доступа к Key-Value таблице
#[derive(Debug, Clone)]
enum KeyCondition {
    /// Точное совпадение ключа
    Equals(String),
    /// Диапазон ключей
    Range {
        min: String,
        max: String,
        min_inclusive: bool,
        max_inclusive: bool,
    },
    /// Префикс ключа
    Prefix(String),
    /// Несколько условий (для OR)
    #[allow(dead_code)]
    Multiple(Vec<KeyCondition>),
}

/// Тип запроса
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryType {
    Relational,
    KeyValue,
    FullText,
    Combined,
}

/// Запрос
#[derive(Debug, Clone)]
pub struct Query {
    pub query_type: QueryType,
    pub content: String,
}

/// Результат запроса
#[derive(Debug, Clone)]
pub struct QueryResult {
    pub rows: Vec<Vec<Value>>,
    pub columns: Vec<String>,
}

/// Кэш для решений роутера
#[derive(Debug, Clone)]
struct RoutingCacheEntry {
    query_type: QueryType,
    timestamp: u64,
}

/// Query Router - маршрутизирует запросы к соответствующим движкам
pub struct QueryRouter {
    state: RestApiState,
    /// Кэш для решений роутера (query_hash -> QueryType)
    routing_cache: Arc<RwLock<HashMap<u64, RoutingCacheEntry>>>,
    /// Максимальный размер кэша
    cache_max_size: usize,
    /// TTL для кэша (в секундах)
    cache_ttl: u64,
    /// Профилировщик производительности
    profiler: Arc<Profiler>,
    /// Кэш результатов запросов
    query_cache: Arc<QueryCache>,
    /// Менеджер параллельной обработки
    parallel_executor: Arc<ParallelExecutor>,
    /// Оптимизатор комбинированных запросов
    query_optimizer: CombinedQueryOptimizer,
}

impl QueryRouter {
    pub fn new(state: RestApiState) -> Self {
        Self {
            state,
            routing_cache: Arc::new(RwLock::new(HashMap::new())),
            cache_max_size: 1000,
            cache_ttl: 3600, // 1 час
            profiler: Arc::new(Profiler::new(true)),
            query_cache: Arc::new(QueryCache::new(1000, CacheStrategy::LRU)),
            parallel_executor: Arc::new(ParallelExecutor::new(crate::parallel::ParallelConfig::default())),
            query_optimizer: CombinedQueryOptimizer::new(),
        }
    }

    pub fn with_profiler(state: RestApiState, profiler: Arc<Profiler>) -> Self {
        Self {
            state,
            routing_cache: Arc::new(RwLock::new(HashMap::new())),
            cache_max_size: 1000,
            cache_ttl: 3600,
            profiler,
            query_cache: Arc::new(QueryCache::new(1000, CacheStrategy::LRU)),
            parallel_executor: Arc::new(ParallelExecutor::new(crate::parallel::ParallelConfig::default())),
            query_optimizer: CombinedQueryOptimizer::new(),
        }
    }

    pub fn with_query_cache(state: RestApiState, query_cache: Arc<QueryCache>) -> Self {
        Self {
            state,
            routing_cache: Arc::new(RwLock::new(HashMap::new())),
            cache_max_size: 1000,
            cache_ttl: 3600,
            profiler: Arc::new(Profiler::new(true)),
            query_cache,
            parallel_executor: Arc::new(ParallelExecutor::new(crate::parallel::ParallelConfig::default())),
            query_optimizer: CombinedQueryOptimizer::new(),
        }
    }

    pub fn with_parallel_executor(state: RestApiState, parallel_executor: Arc<ParallelExecutor>) -> Self {
        Self {
            state,
            routing_cache: Arc::new(RwLock::new(HashMap::new())),
            cache_max_size: 1000,
            cache_ttl: 3600,
            profiler: Arc::new(Profiler::new(true)),
            query_cache: Arc::new(QueryCache::new(1000, CacheStrategy::LRU)),
            parallel_executor,
            query_optimizer: CombinedQueryOptimizer::new(),
        }
    }

    pub fn get_query_cache(&self) -> Arc<QueryCache> {
        self.query_cache.clone()
    }

    pub fn get_parallel_executor(&self) -> Arc<ParallelExecutor> {
        self.parallel_executor.clone()
    }

    pub fn get_profiler(&self) -> Arc<Profiler> {
        self.profiler.clone()
    }

    fn emit_change(&self, event: &str, table: &str, model: &str, payload: serde_json::Value) {
        if let Some(channel) = &self.state.ws_notifications {
            broadcast_data_change(channel, event, table, model, payload);
        }
    }

    pub fn with_cache_size(mut self, max_size: usize) -> Self {
        self.cache_max_size = max_size;
        self
    }

    pub fn with_cache_ttl(mut self, ttl: u64) -> Self {
        self.cache_ttl = ttl;
        self
    }

    /// Определить тип запроса (с кэшированием)
    pub async fn detect_query_type(&self, query: &str) -> QueryType {
        // Вычисляем хэш запроса
        let query_hash = self.hash_query(query);
        
        // Проверяем кэш
        {
            let cache = self.routing_cache.read().await;
            if let Some(entry) = cache.get(&query_hash) {
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                
                // Проверяем TTL
                if now - entry.timestamp < self.cache_ttl {
                    return entry.query_type.clone();
                }
            }
        }

        // Определяем тип запроса
        let query_type = self.detect_query_type_internal(query);
        
        // Сохраняем в кэш
        {
            let mut cache = self.routing_cache.write().await;
            
            // Очищаем старые записи и ограничиваем размер
            if cache.len() >= self.cache_max_size {
                self.cleanup_cache(&mut cache).await;
            }
            
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_secs();
            
            cache.insert(query_hash, RoutingCacheEntry {
                query_type: query_type.clone(),
                timestamp: now,
            });
        }
        
        query_type
    }

    /// Внутренний метод определения типа запроса (без кэширования)
    fn detect_query_type_internal(&self, query: &str) -> QueryType {
        let query_lower = query.to_lowercase();
        
        // Простая эвристика для определения типа запроса
        if query_lower.starts_with("select") || 
           query_lower.starts_with("insert") ||
           query_lower.starts_with("update") ||
           query_lower.starts_with("delete") ||
           query_lower.starts_with("create table") {
            QueryType::Relational
        } else if query_lower.contains("match") || query_lower.contains("search") {
            QueryType::FullText
        } else if query_lower.starts_with("get") || 
                  query_lower.starts_with("set") ||
                  query_lower.starts_with("delete key") {
            QueryType::KeyValue
        } else {
            QueryType::Combined
        }
    }

    /// Вычислить хэш запроса
    fn hash_query(&self, query: &str) -> u64 {
        let mut hasher = DefaultHasher::new();
        query.hash(&mut hasher);
        hasher.finish()
    }

    /// Очистить кэш от устаревших записей
    async fn cleanup_cache(&self, cache: &mut HashMap<u64, RoutingCacheEntry>) {
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        
        cache.retain(|_, entry| now - entry.timestamp < self.cache_ttl);
        
        // Если всё ещё слишком много, удаляем самые старые
        if cache.len() >= self.cache_max_size {
            let mut entries: Vec<(u64, u64)> = cache.iter()
                .map(|(hash, entry)| (*hash, entry.timestamp))
                .collect();
            entries.sort_by_key(|(_, timestamp)| *timestamp);
            
            let to_remove = cache.len() - (self.cache_max_size * 9 / 10);
            for (hash, _) in entries.iter().take(to_remove) {
                cache.remove(hash);
            }
        }
    }

    /// Очистить весь кэш
    pub async fn clear_cache(&self) {
        let mut cache = self.routing_cache.write().await;
        cache.clear();
    }

    /// Получить статистику кэша
    pub async fn get_cache_stats(&self) -> CacheStats {
        let cache = self.routing_cache.read().await;
        let now = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        
        let mut valid_entries = 0;
        let mut expired_entries = 0;
        
        for entry in cache.values() {
            if now - entry.timestamp < self.cache_ttl {
                valid_entries += 1;
            } else {
                expired_entries += 1;
            }
        }
        
        let stats = self.query_cache.get_stats().await;
        CacheStats {
            total_entries: cache.len(),
            valid_entries,
            expired_entries,
            max_size: self.cache_max_size,
            strategy: stats.strategy,
            default_ttl: self.cache_ttl,
            enabled: true, // Кэш всегда включен, если создан
            total_access_count: stats.total_access_count,
        }
    }

    /// Маршрутизировать запрос
    pub async fn route(&self, query: Query) -> Result<QueryResult> {
        // Используем параллельный исполнитель для выполнения запроса
        // Клонируем все необходимые компоненты для использования в замыкании
        let executor = self.parallel_executor.clone();
        let profiler = self.profiler.clone();
        let query_cache = self.query_cache.clone();
        let routing_cache = self.routing_cache.clone();
        let state = self.state.clone();
        let cache_max_size = self.cache_max_size;
        let cache_ttl = self.cache_ttl;
        
        executor.execute_query(query.clone(), move |q| {
            let profiler = profiler.clone();
            let query_cache = query_cache.clone();
            let routing_cache = routing_cache.clone();
            let state = state.clone();
            async move {
                // Профилируем общее время маршрутизации
                profiler.measure_async("route_total", || async {
                    // Проверяем кэш результатов запросов (только для SELECT запросов)
                    let mut query = q;
                    if query.content.trim().to_uppercase().starts_with("SELECT") {
                        if let Some(cached_result) = query_cache.get(&query.content).await {
                            return Ok(cached_result);
                        }
                    }

                    // Если тип запроса не определён, определяем его (с кэшированием)
                    if matches!(query.query_type, QueryType::Combined) {
                        // Создаём временный роутер для определения типа запроса
                        let router = QueryRouter {
                            state: state.clone(),
                            routing_cache: routing_cache.clone(),
                            cache_max_size,
                            cache_ttl,
                            profiler: profiler.clone(),
                            query_cache: query_cache.clone(),
                            parallel_executor: Arc::new(ParallelExecutor::new(crate::parallel::ParallelConfig { enabled: false, ..Default::default() })),
                            query_optimizer: CombinedQueryOptimizer::new(),
                        };
                        query.query_type = profiler.measure_async("detect_query_type", || {
                            router.detect_query_type(&query.content)
                        }).await;
                    }
                    
                    // Создаём временный роутер для маршрутизации
                    let router = QueryRouter {
                        state: state.clone(),
                        routing_cache: routing_cache.clone(),
                        cache_max_size,
                        cache_ttl,
                        profiler: profiler.clone(),
                        query_cache: query_cache.clone(),
                        parallel_executor: Arc::new(ParallelExecutor::new(crate::parallel::ParallelConfig { enabled: false, ..Default::default() })),
                        query_optimizer: CombinedQueryOptimizer::new(),
                    };
                    
                    let result = match query.query_type {
                        QueryType::Relational => {
                            profiler.measure_async("route_relational", || {
                                router.route_relational(query.clone())
                            }).await
                        }
                        QueryType::KeyValue => {
                            profiler.measure_async("route_keyvalue", || {
                                router.route_keyvalue(query.clone())
                            }).await
                        }
                        QueryType::FullText => {
                            profiler.measure_async("route_fulltext", || {
                                router.route_fulltext(query.clone())
                            }).await
                        }
                        QueryType::Combined => {
                            profiler.measure_async("route_combined", || {
                                router.route_combined(query.clone())
                            }).await
                        }
                    }?;

                    // Сохраняем результат в кэш (только для SELECT запросов)
                    if query.content.trim().to_uppercase().starts_with("SELECT") {
                        query_cache.put(&query.content, result.clone()).await;
                    }

                    Ok(result)
                }).await
            }
        }).await
    }

    /// Маршрутизировать реляционный запрос
    async fn route_relational(&self, query: Query) -> Result<QueryResult> {
        // Парсим SQL запрос
        let sql_stmt = parse_sql(&query.content)
            .map_err(|e| StalkDBError::ParseError(format!("SQL parse error: {}", e)))?;
        
        // Оптимизируем запрос, если это комбинированный запрос (с MATCH или KV_TABLE)
        if self.is_combined_query(&sql_stmt) {
            match self.query_optimizer.optimize(&sql_stmt) {
                Ok(plan) => {
                    // Логируем план выполнения для отладки
                    tracing::debug!("Execution plan: {:?}, estimated cost: {}, estimated rows: {}", 
                        plan.steps, plan.estimated_cost, plan.estimated_rows);
                }
                Err(_) => {
                    // Если оптимизация не удалась, продолжаем без плана
                }
            }
        }

        match sql_stmt {
            SqlStatement::Select(select) => {
                // Выполняем SELECT запрос
                match &select.from {
                    FromClause::KeyValueTable { name: kv_table_name, .. } => {
                        // Обработка SELECT из Key-Value таблицы
                        let kv_table = self.state.keyvalue_store.get_table(kv_table_name)
                            .map_err(|e| StalkDBError::NotFound(format!("Key-Value table '{}' not found: {}", kv_table_name, e)))?;
                        
                        // Оптимизация: анализируем WHERE условие для оптимизации доступа
                        let kv_pairs = if let Some(where_clause) = &select.where_clause {
                            // Пытаемся оптимизировать доступ на основе WHERE условий
                            self.optimize_kv_access(&kv_table, &where_clause.condition)
                                .unwrap_or_else(|| {
                                    // Если оптимизация не удалась, используем get_all()
                                    kv_table.get_all()
                                        .map_err(|e| StalkDBError::ExecutionError(format!("Failed to get key-value pairs: {}", e)))
                                        .unwrap_or_default()
                                })
                        } else {
                            // Нет WHERE условий - получаем все пары
                            kv_table.get_all()
                                .map_err(|e| StalkDBError::ExecutionError(format!("Failed to get key-value pairs: {}", e)))?
                        };
                        
                        // Определяем колонки
                        let columns: Vec<String> = if select.columns.is_empty() || matches!(select.columns[0], SelectColumn::All) {
                            vec!["key".to_string(), "value".to_string()]
                        } else {
                            select.columns.iter().map(|c| match c {
                                SelectColumn::Column(name) => name.clone(),
                                SelectColumn::Alias { column, .. } => column.clone(),
                                _ => "unknown".to_string(),
                            }).collect()
                        };
                        
                        // Конвертируем key-value пары в строки результата
                        let mut result_rows: Vec<Vec<Value>> = Vec::new();
                        for (key, kv_value) in kv_pairs {
                            let mut row = Vec::new();
                            for col_name in &columns {
                                match col_name.as_str() {
                                    "key" => row.push(Value::String(key.clone())),
                                    "value" => row.push(self.keyvalue_to_json(&kv_value)),
                                    _ => row.push(Value::Null),
                                }
                            }
                            
                            // Применяем WHERE условие, если указано
                            if let Some(where_clause) = &select.where_clause {
                                if !self.evaluate_kv_condition(&where_clause.condition, &row, &columns) {
                                    continue; // Пропускаем строку, если условие не выполнено
                                }
                            }
                            
                            result_rows.push(row);
                        }
                        
                        // Применяем DISTINCT, если указан
                        if select.distinct {
                            use std::collections::HashSet;
                            let mut seen = HashSet::new();
                            result_rows.retain(|row| {
                                let key: Vec<String> = row.iter().map(|v| format!("{:?}", v)).collect();
                                seen.insert(key)
                            });
                        }
                        
                        // Применяем ORDER BY, если указан
                        if let Some(order_by) = &select.order_by {
                            result_rows.sort_by(|row_a, row_b| {
                                for order_col in &order_by.columns {
                                    let pos_a = columns.iter().position(|c| c == &order_col.column);
                                    let pos_b = columns.iter().position(|c| c == &order_col.column);
                                    
                                    if let (Some(pos_a), Some(pos_b)) = (pos_a, pos_b) {
                                        let cmp = self.compare_order_values(
                                            row_a.get(pos_a).unwrap_or(&Value::Null),
                                            row_b.get(pos_b).unwrap_or(&Value::Null),
                                        );

                                        if cmp != std::cmp::Ordering::Equal {
                                            return self.order_by_cmp(cmp, order_col.order);
                                        }
                                    }
                                }
                                std::cmp::Ordering::Equal
                            });
                        }
                        
                        Ok(QueryResult { rows: result_rows, columns })
                    }
                    FromClause::Table { name, .. } => {
                        // Обычная реляционная таблица
                        let table = self.state.relational_db.get_table(name)
                            .map_err(|e| StalkDBError::NotFound(format!("Table {} not found: {}", name, e)))?;

                        // Проверяем, есть ли MATCH функции в SELECT
                        let has_match_functions = select.columns.iter().any(|c| matches!(c, SelectColumn::MatchFunction { .. }));
                        let has_window_functions = select.columns.iter().any(|c| matches!(c, SelectColumn::WindowFunction { .. }));
                        let has_scalar_subqueries = select
                            .columns
                            .iter()
                            .any(|c| matches!(c, SelectColumn::ScalarSubquery { .. }));
                        
                        // Загружаем релевантность для каждой уникальной MATCH-функции в SELECT
                        let match_score_caches = if has_match_functions {
                            self.build_match_score_caches(name, &select.columns).await
                        } else {
                            HashMap::new()
                        };
                        
                        // Получаем строки
                        let mut rows = if let Some(wc) = &select.where_clause {
                            if condition_needs_router(&wc.condition) {
                                let all_rows = table
                                    .select(None)
                                    .map_err(|e| {
                                        StalkDBError::ExecutionError(format!(
                                            "Query execution error: {}",
                                            e
                                        ))
                                    })?;
                                let schema = table.schema().clone();
                                let mut subquery_cache = HashMap::new();
                                let mut filtered = Vec::new();
                                for row in all_rows {
                                    if self
                                        .evaluate_relational_condition(
                                            &wc.condition,
                                            &row,
                                            &schema,
                                            &mut subquery_cache,
                                        )
                                        .await?
                                    {
                                        filtered.push(row);
                                    }
                                }
                                filtered
                            } else {
                                let filter = Filter::new(
                                    wc.condition.clone(),
                                    table.schema.clone(),
                                );
                                table.select(Some(&filter)).map_err(|e| {
                                    StalkDBError::ExecutionError(format!(
                                        "Query execution error: {}",
                                        e
                                    ))
                                })?
                            }
                        } else {
                            table.select(None).map_err(|e| {
                                StalkDBError::ExecutionError(format!(
                                    "Query execution error: {}",
                                    e
                                ))
                            })?
                        };
                        
                        // Сохраняем схему левой таблицы для JOIN
                        let mut left_schema = table.schema().clone();
                        let mut left_column_names: Vec<String> = left_schema.columns.iter().map(|c| c.name.clone()).collect();
                        
                        // Обрабатываем JOIN операции последовательно
                        for join in &select.joins {
                            if let Some(kv_name) = join.table.strip_prefix("kv:") {
                                let kv_table = self.state.keyvalue_store.get_table(kv_name)
                                    .map_err(|e| StalkDBError::NotFound(format!("Key-Value table '{}' not found: {}", kv_name, e)))?;
                                let kv_pairs = kv_table.get_all()
                                    .map_err(|e| StalkDBError::ExecutionError(format!("Failed to get key-value pairs: {}", e)))?;

                                let (left_col_name, right_col_name) = match &join.condition {
                                    crate::sql::JoinCondition::On { left, right } => {
                                        let left_col = left.split('.').next_back().unwrap_or(left);
                                        let right_col = right.split('.').next_back().unwrap_or(right);
                                        (left_col.to_string(), right_col.to_string())
                                    }
                                    crate::sql::JoinCondition::Using(columns) => {
                                        if let Some(col) = columns.first() {
                                            (col.clone(), col.clone())
                                        } else {
                                            return Err(StalkDBError::ExecutionError("USING clause requires at least one column".to_string()));
                                        }
                                    }
                                };

                                let left_col_idx = left_schema.columns.iter()
                                    .position(|c| c.name == left_col_name)
                                    .ok_or_else(|| StalkDBError::ExecutionError(format!("Column '{}' not found in left table", left_col_name)))?;

                                let right_col_idx = match right_col_name.as_str() {
                                    "key" => 0,
                                    "value" => 1,
                                    other => {
                                        return Err(StalkDBError::ExecutionError(format!(
                                            "Column '{}' not found in KV_TABLE (expected 'key' or 'value')",
                                            other
                                        )));
                                    }
                                };

                                let mut joined_rows = Vec::new();
                                match join.join_type {
                                    crate::sql::JoinType::Inner => {
                                        for left_row in &rows {
                                            let left_value = &left_row.values[left_col_idx];
                                            for (key, kv_value) in &kv_pairs {
                                                let right_values = vec![
                                                    stalkdb_relational::Value::String(key.clone()),
                                                    self.kv_value_to_relational(kv_value),
                                                ];
                                                if self.compare_values_for_join(left_value, &right_values[right_col_idx]) {
                                                    let mut joined_row = left_row.values.clone();
                                                    joined_row.extend_from_slice(&right_values);
                                                    joined_rows.push(joined_row);
                                                }
                                            }
                                        }
                                    }
                                    _ => {
                                        return Err(StalkDBError::ExecutionError(
                                            "KV_TABLE JOIN supports INNER JOIN only".to_string(),
                                        ));
                                    }
                                }

                                rows = joined_rows.into_iter()
                                    .map(|values| stalkdb_relational::Row::new(0, values))
                                    .collect();

                                let kv_columns = vec![
                                    stalkdb_relational::Column::new("key".to_string(), stalkdb_relational::DataType::String(None)),
                                    stalkdb_relational::Column::new("value".to_string(), stalkdb_relational::DataType::String(None)),
                                ];
                                let mut new_columns = Vec::new();
                                new_columns.extend_from_slice(&left_schema.columns);
                                new_columns.extend_from_slice(&kv_columns);
                                left_schema = stalkdb_relational::TableSchema::new(
                                    format!("{}_join_{}", left_schema.name, join.table),
                                    new_columns,
                                );
                                left_column_names.extend_from_slice(&["key".to_string(), "value".to_string()]);
                                continue;
                            }

                            // Получаем правую таблицу (реляционную)
                            let right_table = self.state.relational_db.get_table(&join.table)
                                .map_err(|e| StalkDBError::NotFound(format!("Table {} not found: {}", join.table, e)))?;
                            
                            // Получаем все строки из правой таблицы (WHERE уже применён к левой таблице)
                            let right_rows = right_table.get_all()
                                .map_err(|e| StalkDBError::ExecutionError(format!("Failed to get rows from table {}: {}", join.table, e)))?;
                            
                            // Конвертируем условие JOIN
                            let (left_col_name, right_col_name) = match &join.condition {
                                crate::sql::JoinCondition::On { left, right } => {
                                    // Извлекаем имена колонок (убираем префикс таблицы/алиас, если есть)
                                    let left_col = left.split('.').next_back().unwrap_or(left);
                                    let right_col = right.split('.').next_back().unwrap_or(right);
                                    (left_col.to_string(), right_col.to_string())
                                }
                                crate::sql::JoinCondition::Using(columns) => {
                                    // USING использует одинаковые имена колонок
                                    if let Some(col) = columns.first() {
                                        (col.clone(), col.clone())
                                    } else {
                                        return Err(StalkDBError::ExecutionError("USING clause requires at least one column".to_string()));
                                    }
                                }
                            };
                            
                            // Находим индексы колонок для JOIN
                            let left_col_idx = left_schema.columns.iter()
                                .position(|c| c.name == left_col_name)
                                .ok_or_else(|| StalkDBError::ExecutionError(format!("Column '{}' not found in left table", left_col_name)))?;
                            
                            let right_schema = right_table.schema();
                            let right_col_idx = right_schema.columns.iter()
                                .position(|c| c.name == right_col_name)
                                .ok_or_else(|| StalkDBError::ExecutionError(format!("Column '{}' not found in table '{}'", right_col_name, join.table)))?;
                            
                            // Выполняем JOIN на уровне строк
                            let mut joined_rows = Vec::new();
                            let right_column_names: Vec<String> = right_schema.columns.iter().map(|c| c.name.clone()).collect();
                            
                            match join.join_type {
                                crate::sql::JoinType::Inner => {
                                    // INNER JOIN - только совпадающие строки
                                    for left_row in &rows {
                                        let left_value = &left_row.values[left_col_idx];
                                        for right_row in &right_rows {
                                            let right_value = &right_row.values[right_col_idx];
                                            if self.compare_values_for_join(left_value, right_value) {
                                                // Объединяем строки
                                                let mut joined_row = left_row.values.clone();
                                                joined_row.extend_from_slice(&right_row.values);
                                                joined_rows.push(joined_row);
                                            }
                                        }
                                    }
                                }
                                crate::sql::JoinType::Left => {
                                    // LEFT JOIN - все строки из левой таблицы
                                    for left_row in &rows {
                                        let left_value = &left_row.values[left_col_idx];
                                        let mut matched = false;
                                        for right_row in &right_rows {
                                            let right_value = &right_row.values[right_col_idx];
                                            if self.compare_values_for_join(left_value, right_value) {
                                                // Объединяем строки
                                                let mut joined_row = left_row.values.clone();
                                                joined_row.extend_from_slice(&right_row.values);
                                                joined_rows.push(joined_row);
                                                matched = true;
                                            }
                                        }
                                        // Если не было совпадений, добавляем строку с NULL для правой таблицы
                                        if !matched {
                                            let mut joined_row = left_row.values.clone();
                                            // Добавляем NULL значения для всех колонок правой таблицы
                                            for _ in &right_schema.columns {
                                                joined_row.push(stalkdb_relational::Value::Null);
                                            }
                                            joined_rows.push(joined_row);
                                        }
                                    }
                                }
                                crate::sql::JoinType::Right => {
                                    // RIGHT JOIN - все строки из правой таблицы
                                    for right_row in &right_rows {
                                        let right_value = &right_row.values[right_col_idx];
                                        let mut matched = false;
                                        for left_row in &rows {
                                            let left_value = &left_row.values[left_col_idx];
                                            if self.compare_values_for_join(left_value, right_value) {
                                                // Объединяем строки
                                                let mut joined_row = left_row.values.clone();
                                                joined_row.extend_from_slice(&right_row.values);
                                                joined_rows.push(joined_row);
                                                matched = true;
                                            }
                                        }
                                        // Если не было совпадений, добавляем строку с NULL для левой таблицы
                                        if !matched {
                                            let mut joined_row = vec![stalkdb_relational::Value::Null; left_schema.columns.len()];
                                            joined_row.extend_from_slice(&right_row.values);
                                            joined_rows.push(joined_row);
                                        }
                                    }
                                }
                                crate::sql::JoinType::FullOuter => {
                                    // FULL OUTER JOIN - все строки из обеих таблиц
                                    let mut left_matched = vec![false; rows.len()];
                                    let mut right_matched = vec![false; right_rows.len()];
                                    
                                    // Находим совпадения
                                    for (left_idx, left_row) in rows.iter().enumerate() {
                                        let left_value = &left_row.values[left_col_idx];
                                        for (right_idx, right_row) in right_rows.iter().enumerate() {
                                            let right_value = &right_row.values[right_col_idx];
                                            if self.compare_values_for_join(left_value, right_value) {
                                                // Объединяем строки
                                                let mut joined_row = left_row.values.clone();
                                                joined_row.extend_from_slice(&right_row.values);
                                                joined_rows.push(joined_row);
                                                left_matched[left_idx] = true;
                                                right_matched[right_idx] = true;
                                            }
                                        }
                                    }
                                    
                                    // Добавляем несовпавшие строки из левой таблицы
                                    for (idx, left_row) in rows.iter().enumerate() {
                                        if !left_matched[idx] {
                                            let mut joined_row = left_row.values.clone();
                                            for _ in &right_schema.columns {
                                                joined_row.push(stalkdb_relational::Value::Null);
                                            }
                                            joined_rows.push(joined_row);
                                        }
                                    }
                                    
                                    // Добавляем несовпавшие строки из правой таблицы
                                    for (idx, right_row) in right_rows.iter().enumerate() {
                                        if !right_matched[idx] {
                                            let mut joined_row = vec![stalkdb_relational::Value::Null; left_schema.columns.len()];
                                            joined_row.extend_from_slice(&right_row.values);
                                            joined_rows.push(joined_row);
                                        }
                                    }
                                }
                            }
                            
                            // Обновляем rows и схему для следующего JOIN
                            rows = joined_rows.into_iter()
                                .map(|values| stalkdb_relational::Row::new(0, values))
                                .collect();
                            
                            // Обновляем схему - объединяем колонки
                            let mut new_columns = Vec::new();
                            new_columns.extend_from_slice(&left_schema.columns);
                            new_columns.extend_from_slice(&right_schema.columns);
                            left_schema = stalkdb_relational::TableSchema::new(
                                format!("{}_join_{}", left_schema.name, join.table),
                                new_columns,
                            );
                            
                            // Обновляем имена колонок
                            left_column_names.extend_from_slice(&right_column_names);
                        }

                let has_aggregates = select
                    .columns
                    .iter()
                    .any(|c| matches!(c, SelectColumn::AggregateFunction { .. }));
                let has_grouping = select.group_by.is_some() || has_aggregates;
                let defer_window = has_window_functions && has_grouping;
                let defer_scalar_group = has_scalar_subqueries
                    && select.group_by.is_some()
                    && !has_aggregates
                    && !has_window_functions;

                let output_column_names = Self::build_select_output_column_names(&select);
                let mut columns: Vec<String> = if output_column_names.is_empty() {
                    left_column_names.clone()
                } else {
                    output_column_names.clone()
                };

                let window_rows = if has_window_functions && !defer_window {
                    let calls = self.build_window_calls(&select.columns)?;
                    let wr = apply_window_functions(rows.clone(), calls, &left_column_names)
                        .map_err(|e| {
                            StalkDBError::ExecutionError(format!("Window function error: {e}"))
                        })?;
                    rows = wr.rows.iter().map(|r| r.row.clone()).collect();
                    Some(wr)
                } else {
                    None
                };

                // Конвертируем результат
                        let mut result_rows: Vec<Vec<Value>> = if defer_window {
                            self.apply_deferred_window_pipeline(
                                &select,
                                &rows,
                                &left_schema,
                                &columns,
                                has_match_functions,
                                &match_score_caches,
                                has_scalar_subqueries,
                            )
                            .await?
                        } else if defer_scalar_group {
                            let rep_rows = self
                                .representative_rows_for_groups(&rows, &left_schema, &select)?;
                            let mut scalar_cache = HashMap::new();
                            let mut out = Vec::with_capacity(rep_rows.len());
                            for rep_row in &rep_rows {
                                out.push(
                                    self.project_select_row_async(
                                        rep_row,
                                        &select,
                                        &columns,
                                        &left_column_names,
                                        has_match_functions,
                                        &match_score_caches,
                                        None,
                                        &left_schema,
                                        &mut scalar_cache,
                                        None,
                                        None,
                                    )
                                    .await?,
                                );
                            }
                            out
                        } else if has_scalar_subqueries {
                            let mut scalar_cache = HashMap::new();
                            let mut out = Vec::new();
                            if has_aggregates && select.group_by.is_some() {
                                let (agg_rows, agg_cols) = self.run_select_aggregation_phase(
                                    &select,
                                    &rows,
                                    &left_schema,
                                )?;
                                let grouped_schema = Self::grouped_table_schema(&agg_cols);
                                let rep_rows = self.representative_rows_for_groups(
                                    &rows,
                                    &left_schema,
                                    &select,
                                )?;
                                for (i, agg_json) in agg_rows.iter().enumerate() {
                                    let rel_row = Row::new(
                                        (i + 1) as u64,
                                        agg_json
                                            .iter()
                                            .map(|j| self.json_to_relational_value(j))
                                            .collect(),
                                    );
                                    out.push(
                                        self.project_select_row_async(
                                            &rel_row,
                                            &select,
                                            &columns,
                                            &agg_cols,
                                            has_match_functions,
                                            &match_score_caches,
                                            None,
                                            &grouped_schema,
                                            &mut scalar_cache,
                                            Some(&rep_rows[i]),
                                            Some(&left_schema),
                                        )
                                        .await?,
                                    );
                                }
                            } else if let Some(ref wr) = window_rows {
                                for rww in &wr.rows {
                                    out.push(
                                        self.project_select_row_async(
                                            &rww.row,
                                            &select,
                                            &columns,
                                            &left_column_names,
                                            has_match_functions,
                                            &match_score_caches,
                                            Some(&rww.window_values),
                                            &left_schema,
                                            &mut scalar_cache,
                                            None,
                                            None,
                                        )
                                        .await?,
                                    );
                                }
                            } else {
                                for row in &rows {
                                    out.push(
                                        self.project_select_row_async(
                                            row,
                                            &select,
                                            &columns,
                                            &left_column_names,
                                            has_match_functions,
                                            &match_score_caches,
                                            None,
                                            &left_schema,
                                            &mut scalar_cache,
                                            None,
                                            None,
                                        )
                                        .await?,
                                    );
                                }
                            }
                            out
                        } else if let Some(ref wr) = window_rows {
                            wr.rows
                                .iter()
                                .map(|row_with_window| {
                                    self.project_select_row(
                                        &row_with_window.row,
                                        &select,
                                        &columns,
                                        &left_column_names,
                                        has_match_functions,
                                        &match_score_caches,
                                        Some(&row_with_window.window_values),
                                        &left_schema,
                                    )
                                })
                                .collect()
                        } else {
                            rows.iter()
                                .map(|row| {
                                    self.project_select_row(
                                        row,
                                        &select,
                                        &columns,
                                        &left_column_names,
                                        has_match_functions,
                                        &match_score_caches,
                                        None,
                                        &left_schema,
                                    )
                                })
                                .collect()
                        };

                        if !defer_window
                            && !defer_scalar_group
                            && !has_scalar_subqueries
                            && (select.group_by.is_some() || has_aggregates)
                        {
                            if has_aggregates {
                                let (agg_rows, agg_cols) = self
                                    .run_select_aggregation_phase(&select, &rows, &left_schema)?;
                                result_rows = agg_rows;
                                columns = agg_cols;
                            } else if select.group_by.is_some() {
                                let (gb_rows, gb_cols) = self
                                    .run_select_group_by_only(&select, &rows, &left_schema)?;
                                result_rows = gb_rows;
                                columns = gb_cols;
                            }
                        }

                        // Применяем DISTINCT, если указан
                        if select.distinct {
                            use std::collections::HashSet;
                            let mut seen = HashSet::new();
                            result_rows.retain(|row| {
                                // Создаём ключ из значений строки для проверки уникальности
                                let key: Vec<String> = row.iter().map(|v| format!("{:?}", v)).collect();
                                seen.insert(key)
                            });
                        }

                        // Применяем ORDER BY, если указан
                        if let Some(order_by) = &select.order_by {
                            // Создаём структуру для сортировки с сохранением row.id
                            let mut rows_with_ids: Vec<(u64, Vec<Value>)> = rows.iter()
                                .zip(result_rows.iter())
                                .map(|(row, values)| {
                                    (Self::fulltext_row_key(row, &left_schema), values.clone())
                                })
                                .collect();

                            // Сортируем по колонкам ORDER BY
                            rows_with_ids.sort_by(|(id_a, row_a), (id_b, row_b)| {
                                for order_col in &order_by.columns {
                                    let cmp = if order_col.column.to_uppercase().starts_with("MATCH")
                                        || (has_match_functions && order_col.column == "relevance")
                                    {
                                        let score_a = Self::order_by_match_score(
                                            &select.columns,
                                            &order_col.column,
                                            *id_a,
                                            &match_score_caches,
                                        );
                                        let score_b = Self::order_by_match_score(
                                            &select.columns,
                                            &order_col.column,
                                            *id_b,
                                            &match_score_caches,
                                        );
                                        score_a
                                            .partial_cmp(&score_b)
                                            .unwrap_or(std::cmp::Ordering::Equal)
                                    } else if let Some(pos) =
                                        columns.iter().position(|c| c == &order_col.column)
                                    {
                                        self.compare_order_values(
                                            row_a.get(pos).unwrap_or(&Value::Null),
                                            row_b.get(pos).unwrap_or(&Value::Null),
                                        )
                                    } else {
                                        std::cmp::Ordering::Equal
                                    };

                                    if cmp != std::cmp::Ordering::Equal {
                                        return self.order_by_cmp(cmp, order_col.order);
                                    }
                                }
                                std::cmp::Ordering::Equal
                            });

                            // Обновляем result_rows с отсортированными данными
                            result_rows = rows_with_ids.into_iter().map(|(_, values)| values).collect();
                        }

                        // Применяем OFFSET, если указан
                        if let Some(offset) = select.offset {
                            let offset_usize = offset.min(usize::MAX as u64) as usize;
                            if offset_usize >= result_rows.len() {
                                result_rows = Vec::new();
                            } else if offset_usize > 0 {
                                result_rows = result_rows.into_iter().skip(offset_usize).collect();
                            }
                        }

                        // Применяем LIMIT, если указан
                        if let Some(limit) = select.limit {
                            let limit_usize = limit.min(usize::MAX as u64) as usize;
                            if limit_usize < result_rows.len() {
                                result_rows = result_rows.into_iter().take(limit_usize).collect();
                            }
                        }

                Ok(QueryResult { rows: result_rows, columns })
                    }
                    FromClause::Subquery { query, alias } => {
                        let has_aggregates = select
                            .columns
                            .iter()
                            .any(|c| matches!(c, SelectColumn::AggregateFunction { .. }));
                        let inner_sql = render_select_statement(query)
                            .map_err(|e| StalkDBError::ParseError(e))?;
                        let inner_result = Box::pin(self.route_relational(Query {
                            query_type: QueryType::Relational,
                            content: inner_sql,
                        }))
                        .await?;

                        if has_aggregates {
                            let (rows, left_schema) = if select.joins.is_empty() {
                                let (rows, schema, _) = self.query_result_to_relational(
                                    inner_result,
                                    alias.as_deref(),
                                    true,
                                );
                                (rows, schema)
                            } else {
                                let (mut rows, mut left_schema, mut left_column_names) =
                                    self.query_result_to_relational(
                                        inner_result,
                                        alias.as_deref(),
                                        false,
                                    );
                                self.apply_relational_joins_inplace(
                                    &mut rows,
                                    &mut left_schema,
                                    &mut left_column_names,
                                    &select.joins,
                                )?;
                                (rows, left_schema)
                            };
                            let (mut result_rows, columns) = self
                                .run_select_aggregates(&select, &rows, &left_schema)?
                                .ok_or_else(|| {
                                    StalkDBError::ExecutionError(
                                        "aggregate SELECT on subquery FROM produced no result"
                                            .to_string(),
                                    )
                                })?;
                            if select.distinct {
                                let mut seen = HashSet::new();
                                result_rows.retain(|row| {
                                    let key: Vec<String> =
                                        row.iter().map(|v| format!("{v:?}")).collect();
                                    seen.insert(key)
                                });
                            }
                            if let Some(order_by) = &select.order_by {
                                result_rows.sort_by(|row_a, row_b| {
                                    for order_col in &order_by.columns {
                                        let pos =
                                            Self::column_position(&columns, &order_col.column);
                                        if let Some(pos) = pos {
                                            let cmp = self.compare_order_values(
                                                row_a.get(pos).unwrap_or(&Value::Null),
                                                row_b.get(pos).unwrap_or(&Value::Null),
                                            );
                                            if cmp != std::cmp::Ordering::Equal {
                                                return self.order_by_cmp(cmp, order_col.order);
                                            }
                                        }
                                    }
                                    std::cmp::Ordering::Equal
                                });
                            }
                            if let Some(offset) = select.offset {
                                let offset_usize = offset.min(usize::MAX as u64) as usize;
                                if offset_usize >= result_rows.len() {
                                    result_rows.clear();
                                } else if offset_usize > 0 {
                                    result_rows =
                                        result_rows.into_iter().skip(offset_usize).collect();
                                }
                            }
                            if let Some(limit) = select.limit {
                                let limit_usize = limit.min(usize::MAX as u64) as usize;
                                if limit_usize < result_rows.len() {
                                    result_rows =
                                        result_rows.into_iter().take(limit_usize).collect();
                                }
                            }
                            return Ok(QueryResult {
                                rows: result_rows,
                                columns,
                            });
                        } else if select.group_by.is_some() {
                            let (rows, left_schema) = if select.joins.is_empty() {
                                let (rows, schema, _) = self.query_result_to_relational(
                                    inner_result,
                                    alias.as_deref(),
                                    true,
                                );
                                (rows, schema)
                            } else {
                                let (mut rows, mut left_schema, mut left_column_names) =
                                    self.query_result_to_relational(
                                        inner_result,
                                        alias.as_deref(),
                                        false,
                                    );
                                self.apply_relational_joins_inplace(
                                    &mut rows,
                                    &mut left_schema,
                                    &mut left_column_names,
                                    &select.joins,
                                )?;
                                (rows, left_schema)
                            };
                            let (mut result_rows, columns) =
                                self.run_select_group_by_only(&select, &rows, &left_schema)?;
                            if select.distinct {
                                let mut seen = HashSet::new();
                                result_rows.retain(|row| {
                                    let key: Vec<String> =
                                        row.iter().map(|v| format!("{v:?}")).collect();
                                    seen.insert(key)
                                });
                            }
                            if let Some(order_by) = &select.order_by {
                                result_rows.sort_by(|row_a, row_b| {
                                    for order_col in &order_by.columns {
                                        let pos =
                                            Self::column_position(&columns, &order_col.column);
                                        if let Some(pos) = pos {
                                            let cmp = self.compare_order_values(
                                                row_a.get(pos).unwrap_or(&Value::Null),
                                                row_b.get(pos).unwrap_or(&Value::Null),
                                            );
                                            if cmp != std::cmp::Ordering::Equal {
                                                return self.order_by_cmp(cmp, order_col.order);
                                            }
                                        }
                                    }
                                    std::cmp::Ordering::Equal
                                });
                            }
                            if let Some(offset) = select.offset {
                                let offset_usize = offset.min(usize::MAX as u64) as usize;
                                if offset_usize >= result_rows.len() {
                                    result_rows.clear();
                                } else if offset_usize > 0 {
                                    result_rows =
                                        result_rows.into_iter().skip(offset_usize).collect();
                                }
                            }
                            if let Some(limit) = select.limit {
                                let limit_usize = limit.min(usize::MAX as u64) as usize;
                                if limit_usize < result_rows.len() {
                                    result_rows =
                                        result_rows.into_iter().take(limit_usize).collect();
                                }
                            }
                            return Ok(QueryResult {
                                rows: result_rows,
                                columns,
                            });
                        }

                        if select.joins.is_empty() {
                            return Box::pin(self.apply_select_on_subquery_result(&select, inner_result, None))
                                .await;
                        }

                        let (mut rows, mut left_schema, mut left_column_names) =
                            self.query_result_to_relational(inner_result, alias.as_deref(), false);
                        self.apply_relational_joins_inplace(
                            &mut rows,
                            &mut left_schema,
                            &mut left_column_names,
                            &select.joins,
                        )?;
                        let joined =
                            self.relational_rows_to_query_result(rows, left_column_names);
                        Box::pin(self.apply_select_on_subquery_result(
                            &select,
                            joined,
                            Some(left_schema),
                        ))
                        .await
                    }
                }
            }
            SqlStatement::Insert(insert) => {
                // Выполняем INSERT запрос
                let table = self.state.relational_db.get_table(&insert.table)
                    .map_err(|e| StalkDBError::NotFound(format!("Table {} not found: {}", insert.table, e)))?;

                let mut affected_rows = 0;
                for row_values in &insert.values {
                    let values: Vec<stalkdb_relational::Value> = row_values.iter().map(|v| self.sql_value_to_value(v)).collect();
                    table.insert(values)
                        .map_err(|e| StalkDBError::ExecutionError(format!("Insert error: {}", e)))?;
                    affected_rows += 1;
                }

                self.emit_change(
                    "insert",
                    &insert.table,
                    "relational",
                    serde_json::json!({ "affected_rows": affected_rows }),
                );

                Ok(QueryResult {
                    rows: vec![vec![Value::Number(serde_json::Number::from(affected_rows))]],
                    columns: vec!["affected_rows".to_string()],
                })
            }
            SqlStatement::Update(update) => {
                // Выполняем UPDATE запрос
                let table = self.state.relational_db.get_table(&update.table)
                    .map_err(|e| StalkDBError::NotFound(format!("Table {} not found: {}", update.table, e)))?;

                // Создаём фильтр из WHERE условия
                let filter = update.where_clause.as_ref().map(|wc| {
                    Filter::new(wc.condition.clone(), table.schema.clone())
                });

                // Получаем строки, соответствующие WHERE условию
                let rows = table.select(filter.as_ref())
                    .map_err(|e| StalkDBError::ExecutionError(format!("Query failed: {}", e)))?;

                // Подготавливаем значения для обновления
                let mut update_values = HashMap::new();
                for assignment in &update.set {
                    update_values.insert(assignment.column.clone(), assignment.value.clone());
                }

                // Обновляем каждую строку
                let mut updated_count = 0;
                let mut errors = Vec::new();
                for row in rows {
                    match table.update(row.id, update_values.clone()) {
                        Ok(_) => updated_count += 1,
                        Err(e) => {
                            errors.push(format!("Failed to update row {}: {}", row.id, e));
                        }
                    }
                }
                
                // Если были ошибки, возвращаем предупреждение, но не прерываем выполнение
                if !errors.is_empty() {
                    tracing::warn!("Some updates failed: {}", errors.join("; "));
                }

                self.emit_change(
                    "update",
                    &update.table,
                    "relational",
                    serde_json::json!({ "affected_rows": updated_count }),
                );

                Ok(QueryResult {
                    rows: vec![vec![Value::Number(serde_json::Number::from(updated_count))]],
                    columns: vec!["affected_rows".to_string()],
                })
            }
            SqlStatement::Delete(delete) => {
                // Выполняем DELETE запрос
                let table = self.state.relational_db.get_table(&delete.table)
                    .map_err(|e| StalkDBError::NotFound(format!("Table {} not found: {}", delete.table, e)))?;

                // Создаём фильтр из WHERE условия
                let filter = delete.where_clause.as_ref().map(|wc| {
                    Filter::new(wc.condition.clone(), table.schema.clone())
                });

                // Получаем строки, соответствующие WHERE условию
                let rows = table.select(filter.as_ref())
                    .map_err(|e| StalkDBError::ExecutionError(format!("Query failed: {}", e)))?;

                // Удаляем каждую строку
                let mut deleted_count = 0;
                let mut errors = Vec::new();
                for row in rows {
                    match table.delete(row.id) {
                        Ok(true) => deleted_count += 1,
                        Ok(false) => {
                            // Строка не найдена (возможно, уже удалена)
                        }
                        Err(e) => {
                            errors.push(format!("Failed to delete row {}: {}", row.id, e));
                        }
                    }
                }
                
                // Если были ошибки, возвращаем предупреждение, но не прерываем выполнение
                if !errors.is_empty() {
                    tracing::warn!("Some deletions failed: {}", errors.join("; "));
                }

                Ok(QueryResult {
                    rows: vec![vec![Value::Number(serde_json::Number::from(deleted_count))]],
                    columns: vec!["affected_rows".to_string()],
                })
            }
            SqlStatement::CreateTable(create) => {
                // Выполняем CREATE TABLE запрос
                let columns: Vec<stalkdb_relational::Column> = create.columns.iter().map(|c| {
                    stalkdb_relational::Column {
                        name: c.name.clone(),
                        data_type: c.data_type.clone(),
                        nullable: c.nullable.unwrap_or(true),
                        default: None,
                        unique: false,
                        primary_key: false,
                    }
                }).collect();

                let schema = stalkdb_relational::TableSchema {
                    name: create.table.clone(),
                    columns,
                    primary_key: None,
                };

                self.state.relational_db.create_table(schema)
                    .map_err(|e| StalkDBError::ExecutionError(format!("Create table error: {}", e)))?;

                Ok(QueryResult {
                    rows: vec![vec![Value::String("OK".to_string())]],
                    columns: vec!["status".to_string()],
                })
            }
            SqlStatement::DropTable(drop) => {
                // Выполняем DROP TABLE запрос
                self.state.relational_db.drop_table(&drop.table)
                    .map_err(|e| StalkDBError::ExecutionError(format!("Drop table error: {}", e)))?;

                Ok(QueryResult {
                    rows: vec![vec![Value::String("OK".to_string())]],
                    columns: vec!["status".to_string()],
                })
            }
            SqlStatement::KeyValue(kv_stmt) => {
                // Выполняем key-value запрос
                self.route_keyvalue_statement(kv_stmt).await
            }
            SqlStatement::FullText(ft_stmt) => {
                // Выполняем full-text запрос
                self.route_fulltext_statement(ft_stmt).await
            }
        }
    }

    /// Выполнить key-value statement
    pub async fn route_keyvalue_statement(
        &self,
        stmt: crate::sql::KeyValueStatement,
    ) -> Result<QueryResult> {
        match stmt {
            crate::sql::KeyValueStatement::Set { key, value, table } => {
                let table_name = table.unwrap_or_else(|| "default".to_string());
                let kv_table = self.state.keyvalue_store.get_table(&table_name)
                    .map_err(|e| StalkDBError::NotFound(format!("Table {} not found: {}", table_name, e)))?;

                let kv_value = self.sql_value_to_keyvalue(&value);
                kv_table.set(key.clone(), kv_value)
                    .map_err(|e| StalkDBError::ExecutionError(format!("Set error: {}", e)))?;

                self.emit_change(
                    "update",
                    &table_name,
                    "keyvalue",
                    serde_json::json!({ "key": key }),
                );

                Ok(QueryResult {
                    rows: vec![vec![Value::String("OK".to_string())]],
                    columns: vec!["status".to_string()],
                })
            }
            crate::sql::KeyValueStatement::Get { key, table } => {
                let table_name = table.unwrap_or_else(|| "default".to_string());
                let kv_table = self.state.keyvalue_store.get_table(&table_name)
                    .map_err(|e| StalkDBError::NotFound(format!("Table {} not found: {}", table_name, e)))?;

                if let Ok(Some(value)) = kv_table.get(&key) {
                    Ok(QueryResult {
                        rows: vec![vec![self.keyvalue_to_json(&value)]],
                        columns: vec!["value".to_string()],
                    })
                } else {
                    Ok(QueryResult {
                        rows: vec![],
                        columns: vec!["value".to_string()],
                    })
                }
            }
            crate::sql::KeyValueStatement::Delete { key, table } => {
                let table_name = table.unwrap_or_else(|| "default".to_string());
                let kv_table = self.state.keyvalue_store.get_table(&table_name)
                    .map_err(|e| StalkDBError::NotFound(format!("Table {} not found: {}", table_name, e)))?;

                kv_table.delete(&key)
                    .map_err(|e| StalkDBError::ExecutionError(format!("Delete error: {}", e)))?;

                Ok(QueryResult {
                    rows: vec![vec![Value::String("OK".to_string())]],
                    columns: vec!["status".to_string()],
                })
            }
            crate::sql::KeyValueStatement::Scan { table, condition } => {
                let table_name = table.unwrap_or_else(|| "default".to_string());
                let kv_table = self.state.keyvalue_store.get_table(&table_name)
                    .map_err(|e| StalkDBError::NotFound(format!("Table {} not found: {}", table_name, e)))?;

                // Получаем все пары ключ-значение
                let kv_pairs = kv_table.get_all()
                    .map_err(|e| StalkDBError::ExecutionError(format!("Failed to get key-value pairs: {}", e)))?;

                let columns = vec!["key".to_string(), "value".to_string()];
                
                // Конвертируем key-value пары в строки результата
                let mut result_rows: Vec<Vec<Value>> = Vec::new();
                for (key, kv_value) in kv_pairs {
                    let row = vec![
                        Value::String(key.clone()),
                        self.keyvalue_to_json(&kv_value),
                    ];
                    
                    // Применяем WHERE условие, если указано
                    if let Some(where_condition) = &condition {
                        if !self.evaluate_kv_condition(where_condition, &row, &columns) {
                            continue; // Пропускаем строку, если условие не выполнено
                        }
                    }
                    
                    result_rows.push(row);
                }
                
                Ok(QueryResult {
                    rows: result_rows,
                    columns,
                })
            }
        }
    }

    /// Выполнить full-text statement
    pub async fn route_fulltext_statement(
        &self,
        stmt: crate::sql::FullTextStatement,
    ) -> Result<QueryResult> {
        match stmt {
            crate::sql::FullTextStatement::Index { document_id, content, index_name } => {
                let mut indexes = self.state.fulltext_indexes.write().await;
                let index = indexes.entry(index_name.clone())
                    .or_insert_with(|| Arc::new(FullTextIndex::new(index_name.clone())));

                let mut document = stalkdb_fulltext::Document::new(document_id);
                document.fields.insert("content".to_string(), content);

                index.index_document(document)
                    .map_err(|e| StalkDBError::ExecutionError(format!("Index error: {}", e)))?;

                Ok(QueryResult {
                    rows: vec![vec![Value::String("OK".to_string())]],
                    columns: vec!["status".to_string()],
                })
            }
            crate::sql::FullTextStatement::Search { query, index_name, limit, offset } => {
                let indexes = self.state.fulltext_indexes.read().await;
                let index = indexes.get(&index_name)
                    .ok_or_else(|| StalkDBError::NotFound(format!("Index {} not found", index_name)))?;

                let search_query = SearchQuery {
                    query,
                    limit,
                    offset,
                };

                let results = search(index.as_ref(), &search_query)
                    .map_err(|e| StalkDBError::ExecutionError(format!("Search error: {}", e)))?;

                let rows: Vec<Vec<Value>> = results.iter().map(|r| {
                    // Получаем документ для получения контента
                    let document = index.get_document(&r.document_id).ok().flatten();
                    let content = document.map(|d| d.get_text_content()).unwrap_or_else(|| "".to_string());
                    
                    vec![
                        Value::String(r.document_id.clone()),
                        Value::Number(serde_json::Number::from_f64(r.score).unwrap_or(serde_json::Number::from(0))),
                        Value::String(content),
                    ]
                }).collect();

                Ok(QueryResult {
                    rows,
                    columns: vec!["id".to_string(), "score".to_string(), "content".to_string()],
                })
            }
            crate::sql::FullTextStatement::DropIndex { index_name } => {
                let mut indexes = self.state.fulltext_indexes.write().await;
                indexes.remove(&index_name);

                Ok(QueryResult {
                    rows: vec![vec![Value::String("OK".to_string())]],
                    columns: vec!["status".to_string()],
                })
            }
        }
    }

    /// Конвертировать SqlValue (Value) в KeyValue
    #[allow(clippy::only_used_in_recursion)]
    fn sql_value_to_keyvalue(&self, sql_value: &stalkdb_relational::Value) -> KeyValue {
        match sql_value {
            stalkdb_relational::Value::Null => KeyValue::Null,
            stalkdb_relational::Value::Int32(v) => KeyValue::Int(*v),
            stalkdb_relational::Value::Int64(v) => KeyValue::Int64(*v),
            stalkdb_relational::Value::Float32(v) => KeyValue::Float(*v as f64),
            stalkdb_relational::Value::Float64(v) => KeyValue::Float(*v),
            stalkdb_relational::Value::String(v) => KeyValue::String(v.clone()),
            stalkdb_relational::Value::Boolean(v) => KeyValue::String(if *v { "true".to_string() } else { "false".to_string() }),
            stalkdb_relational::Value::Blob(v) => KeyValue::Blob(v.clone()),
            stalkdb_relational::Value::DateTime(v) => KeyValue::String(v.to_rfc3339()),
            stalkdb_relational::Value::Date(v) => KeyValue::String(v.format("%Y-%m-%d").to_string()),
            stalkdb_relational::Value::Time(v) => KeyValue::String(v.format("%H:%M:%S%.3f").to_string()),
            stalkdb_relational::Value::Json(v) => KeyValue::String(serde_json::to_string(v).unwrap_or_default()),
            stalkdb_relational::Value::Array(v) => KeyValue::List(v.iter().map(|item| self.sql_value_to_keyvalue(item)).collect()),
        }
    }

    /// Маршрутизировать key-value запрос
    async fn route_keyvalue(&self, query: Query) -> Result<QueryResult> {
        let parts: Vec<&str> = query.content.split_whitespace().collect();
        if parts.is_empty() {
            return Err(StalkDBError::ParseError("Empty key-value query".to_string()));
        }

        let command = parts[0].to_lowercase();
        match command.as_str() {
            "get" => {
                if parts.len() < 2 {
                    return Err(StalkDBError::ParseError("GET requires a key".to_string()));
                }
                let key = parts[1].to_string();
                let table = self.state.keyvalue_store.get_table("default")
                    .map_err(|e| StalkDBError::NotFound(format!("Default table not found: {}", e)))?;

                if let Ok(Some(value)) = table.get(&key) {
                    Ok(QueryResult {
                        rows: vec![vec![self.keyvalue_to_json(&value)]],
                        columns: vec!["value".to_string()],
                    })
                } else {
                    Ok(QueryResult {
                        rows: vec![],
                        columns: vec!["value".to_string()],
                    })
                }
            }
            "set" => {
                if parts.len() < 3 {
                    return Err(StalkDBError::ParseError("SET requires key and value".to_string()));
                }
                let key = parts[1].to_string();
                let value_str = parts[2..].join(" ");
                let table = self.state.keyvalue_store.get_table("default")
                    .map_err(|e| StalkDBError::NotFound(format!("Default table not found: {}", e)))?;

                let value = KeyValue::String(value_str);
                table.set(key, value)
                    .map_err(|e| StalkDBError::ExecutionError(format!("Set error: {}", e)))?;

                Ok(QueryResult {
                    rows: vec![vec![Value::String("OK".to_string())]],
                    columns: vec!["status".to_string()],
                })
            }
            "delete" => {
                if parts.len() < 2 {
                    return Err(StalkDBError::ParseError("DELETE requires a key".to_string()));
                }
                let key = parts[1].to_string();
                let table = self.state.keyvalue_store.get_table("default")
                    .map_err(|e| StalkDBError::NotFound(format!("Default table not found: {}", e)))?;

                table.delete(&key)
                    .map_err(|e| StalkDBError::ExecutionError(format!("Delete error: {}", e)))?;

                Ok(QueryResult {
                    rows: vec![vec![Value::String("OK".to_string())]],
                    columns: vec!["status".to_string()],
                })
            }
            _ => Err(StalkDBError::ParseError(format!("Unknown key-value command: {}", command))),
        }
    }

    /// Маршрутизировать full-text запрос
    async fn route_fulltext(&self, query: Query) -> Result<QueryResult> {
        let query_lower = query.content.to_lowercase();
        
        if query_lower.starts_with("search") || query_lower.starts_with("match") {
            // Извлекаем индекс и запрос поиска
            let parts: Vec<&str> = query.content.split_whitespace().collect();
            if parts.len() < 3 {
                return Err(StalkDBError::ParseError("SEARCH requires index and query".to_string()));
            }

            let index_name = parts[1].to_string();
            let search_query_str = parts[2..].join(" ");

            let indexes = self.state.fulltext_indexes.read().await;
            let index = indexes.get(&index_name)
                .ok_or_else(|| StalkDBError::NotFound(format!("Index {} not found", index_name)))?;

            let search_query = SearchQuery {
                query: search_query_str,
                limit: Some(100),
                offset: Some(0),
            };

            let results = search(index.as_ref(), &search_query)
                .map_err(|e| StalkDBError::ExecutionError(format!("Search error: {}", e)))?;

            let rows: Vec<Vec<Value>> = results.iter().map(|r| {
                // Получаем документ для получения контента
                let document = index.get_document(&r.document_id).ok().flatten();
                let content = document.map(|d| d.get_text_content()).unwrap_or_else(|| "".to_string());
                
                vec![
                    Value::String(r.document_id.clone()),
                    Value::Number(serde_json::Number::from_f64(r.score).unwrap_or(serde_json::Number::from(0))),
                    Value::String(content),
                ]
            }).collect();

            Ok(QueryResult {
                rows,
                columns: vec!["id".to_string(), "score".to_string(), "content".to_string()],
            })
        } else if query_lower.starts_with("index") {
            // Индексация документа
            let parts: Vec<&str> = query.content.split_whitespace().collect();
            if parts.len() < 4 {
                return Err(StalkDBError::ParseError("INDEX requires index_name, doc_id, and content".to_string()));
            }

            let index_name = parts[1].to_string();
            let doc_id = parts[2].to_string();
            let content = parts[3..].join(" ");

            let mut indexes = self.state.fulltext_indexes.write().await;
            let index = indexes.entry(index_name.clone())
                .or_insert_with(|| Arc::new(FullTextIndex::new(index_name.clone())));

            let mut document = stalkdb_fulltext::Document::new(doc_id);
            document.fields.insert("content".to_string(), content);

            index.index_document(document)
                .map_err(|e| StalkDBError::ExecutionError(format!("Index error: {}", e)))?;

            Ok(QueryResult {
                rows: vec![vec![Value::String("OK".to_string())]],
                columns: vec!["status".to_string()],
            })
        } else {
            Err(StalkDBError::ParseError("Unknown full-text command".to_string()))
        }
    }

    /// Маршрутизировать комбинированный запрос
    async fn route_combined(&self, query: Query) -> Result<QueryResult> {
        // Пытаемся определить тип запроса более точно
        let query_lower = query.content.to_lowercase();
        
        // Если содержит SQL ключевые слова, обрабатываем как реляционный
        if query_lower.contains("select") || query_lower.contains("from") || 
           query_lower.contains("join") || query_lower.contains("where") {
            let rel_query = Query {
                query_type: QueryType::Relational,
                content: query.content,
            };
            return self.route_relational(rel_query).await;
        }
        
        // Если содержит MATCH, обрабатываем как full-text
        if query_lower.contains("match") {
            let ft_query = Query {
                query_type: QueryType::FullText,
                content: query.content,
            };
            return self.route_fulltext(ft_query).await;
        }

        // По умолчанию возвращаем ошибку
        Err(StalkDBError::ParseError("Cannot determine query type".to_string()))
    }

    // Вспомогательные методы для конвертации

    #[allow(clippy::only_used_in_recursion)]
    fn value_to_json(&self, value: &stalkdb_relational::Value) -> Value {
        match value {
            stalkdb_relational::Value::Null => Value::Null,
            stalkdb_relational::Value::Int32(v) => Value::Number((*v as i64).into()),
            stalkdb_relational::Value::Int64(v) => Value::Number((*v).into()),
            stalkdb_relational::Value::Float32(v) => {
                Value::Number(serde_json::Number::from_f64(*v as f64).unwrap_or(serde_json::Number::from(0)))
            }
            stalkdb_relational::Value::Float64(v) => {
                Value::Number(serde_json::Number::from_f64(*v).unwrap_or(serde_json::Number::from(0)))
            }
            stalkdb_relational::Value::String(v) => Value::String(v.clone()),
            stalkdb_relational::Value::Boolean(v) => Value::Bool(*v),
            stalkdb_relational::Value::Blob(v) => Value::String(general_purpose::STANDARD.encode(v)),
            stalkdb_relational::Value::DateTime(v) => Value::String(v.to_rfc3339()),
            stalkdb_relational::Value::Date(v) => Value::String(v.format("%Y-%m-%d").to_string()),
            stalkdb_relational::Value::Time(v) => Value::String(v.format("%H:%M:%S%.3f").to_string()),
            stalkdb_relational::Value::Json(v) => v.clone(),
            stalkdb_relational::Value::Array(v) => Value::Array(v.iter().map(|item| self.value_to_json(item)).collect()),
        }
    }

    /// Конвертировать HAVING условие из SQL Condition в HavingCondition
    fn convert_having_condition(
        &self,
        condition: &stalkdb_relational::Condition,
        aggregates: &[AggregateExpression],
    ) -> Result<Having> {
        use stalkdb_relational::Condition;
        use stalkdb_relational::aggregate::HavingCondition;
        
        match condition {
            Condition::Equals { column, value } => {
                self.create_having_compare(column, value, aggregates, RelComparisonOperator::Equals)
            }
            Condition::NotEquals { column, value } => {
                self.create_having_compare(column, value, aggregates, RelComparisonOperator::NotEquals)
            }
            Condition::GreaterThan { column, value } => {
                self.create_having_compare(column, value, aggregates, RelComparisonOperator::GreaterThan)
            }
            Condition::LessThan { column, value } => {
                self.create_having_compare(column, value, aggregates, RelComparisonOperator::LessThan)
            }
            Condition::GreaterOrEqual { column, value } => {
                self.create_having_compare(column, value, aggregates, RelComparisonOperator::GreaterThanOrEqual)
            }
            Condition::LessOrEqual { column, value } => {
                self.create_having_compare(column, value, aggregates, RelComparisonOperator::LessThanOrEqual)
            }
            Condition::And(left, right) => {
                Ok(Having {
                    condition: HavingCondition::And {
                        left: Box::new(self.convert_having_condition(left, aggregates)?.condition),
                        right: Box::new(self.convert_having_condition(right, aggregates)?.condition),
                    },
                })
            }
            Condition::Or(left, right) => {
                Ok(Having {
                    condition: HavingCondition::Or {
                        left: Box::new(self.convert_having_condition(left, aggregates)?.condition),
                        right: Box::new(self.convert_having_condition(right, aggregates)?.condition),
                    },
                })
            }
            _ => {
                Err(StalkDBError::ExecutionError(format!("Unsupported condition type in HAVING: {:?}", condition)))
            }
        }
    }
    
    /// Создать HAVING условие сравнения
    fn create_having_compare(
        &self,
        column: &str,
        value: &crate::sql::SqlValue,
        aggregates: &[AggregateExpression],
        operator: RelComparisonOperator,
    ) -> Result<Having> {
        use stalkdb_relational::aggregate::HavingCondition;
        
        // Пытаемся найти агрегатную функцию по имени колонки
        if let Some(agg) = self.find_aggregate_by_column(column, aggregates) {
            let sql_value = self.sql_value_to_value(value);
            Ok(Having {
                condition: HavingCondition::Compare {
                    aggregate: agg.clone(),
                    operator,
                    value: sql_value,
                },
            })
        } else {
            // Если не найдена агрегатная функция, пытаемся создать из имени колонки
            // Предполагаем, что это агрегатная функция вида "SUM(column)" или "COUNT(*)"
            let (func_name, col_name) = self.parse_aggregate_name(column)?;
            let agg_func = match func_name.to_uppercase().as_str() {
                "SUM" => RelAggregateFunction::Sum,
                "AVG" => RelAggregateFunction::Avg,
                "COUNT" => RelAggregateFunction::Count,
                "MIN" => RelAggregateFunction::Min,
                "MAX" => RelAggregateFunction::Max,
                "COUNT_DISTINCT" => RelAggregateFunction::CountDistinct,
                _ => return Err(StalkDBError::ExecutionError(format!("Unknown aggregate function in HAVING: {}", func_name))),
            };
            let sql_value = self.sql_value_to_value(value);
            Ok(Having {
                condition: HavingCondition::Compare {
                    aggregate: AggregateExpression {
                        function: agg_func,
                        column: col_name,
                    },
                    operator,
                    value: sql_value,
                },
            })
        }
    }
    
    /// Найти агрегатную функцию по имени колонки
    fn find_aggregate_by_column<'a>(&self, column: &str, aggregates: &'a [AggregateExpression]) -> Option<&'a AggregateExpression> {
        // Пытаемся найти по полному имени "FUNCTION(column)"
        aggregates.iter().find(|agg| {
            let agg_key = format!("{}({})", 
                match agg.function {
                    RelAggregateFunction::Sum => "SUM",
                    RelAggregateFunction::Avg => "AVG",
                    RelAggregateFunction::Count => "COUNT",
                    RelAggregateFunction::Min => "MIN",
                    RelAggregateFunction::Max => "MAX",
                    RelAggregateFunction::CountDistinct => "COUNT_DISTINCT",
                },
                agg.column
            );
            agg_key == column || agg.column == column
        })
    }
    
    /// Парсить имя агрегатной функции из строки вида "SUM(column)" или "COUNT(*)"
    fn parse_aggregate_name(&self, name: &str) -> Result<(String, String)> {
        // Убираем пробелы
        let name = name.trim();
        
        // Ищем открывающую скобку
        if let Some(open_paren) = name.find('(') {
            let func_name = name[..open_paren].trim().to_string();
            if let Some(close_paren) = name.find(')') {
                let col_name = name[open_paren + 1..close_paren].trim();
                // Убираем кавычки, если есть
                let col_name = col_name.trim_matches('"').trim_matches('\'').to_string();
                Ok((func_name, col_name))
            } else {
                Err(StalkDBError::ExecutionError(format!("Invalid aggregate function syntax: {}", name)))
            }
        } else {
            // Если нет скобок, предполагаем, что это просто имя колонки
            Err(StalkDBError::ExecutionError(format!("HAVING condition must reference an aggregate function, got: {}", name)))
        }
    }

    fn query_result_to_relational(
        &self,
        inner: QueryResult,
        alias: Option<&str>,
        bare_column_names: bool,
    ) -> (Vec<Row>, TableSchema, Vec<String>) {
        use stalkdb_relational::DataType;
        let table_prefix = alias.unwrap_or("subquery");
        let left_column_names: Vec<String> = if bare_column_names {
            inner.columns.clone()
        } else {
            inner
                .columns
                .iter()
                .map(|n| format!("{table_prefix}.{n}"))
                .collect()
        };
        let schema_columns: Vec<Column> = left_column_names
            .iter()
            .map(|n| Column::new(n.clone(), DataType::String(None)))
            .collect();
        let left_schema = TableSchema::new(table_prefix.to_string(), schema_columns);
        let rows: Vec<Row> = inner
            .rows
            .into_iter()
            .enumerate()
            .map(|(idx, json_row)| {
                let values: Vec<stalkdb_relational::Value> = json_row
                    .iter()
                    .map(|j| self.json_to_relational_value(j))
                    .collect();
                Row::new((idx + 1) as u64, values)
            })
            .collect();
        (rows, left_schema, left_column_names)
    }

    fn relational_rows_to_query_result(
        &self,
        rows: Vec<Row>,
        column_names: Vec<String>,
    ) -> QueryResult {
        QueryResult {
            columns: column_names,
            rows: rows
                .into_iter()
                .map(|r| r.values.iter().map(|v| self.value_to_json(v)).collect())
                .collect(),
        }
    }

    fn apply_relational_joins_inplace(
        &self,
        rows: &mut Vec<Row>,
        left_schema: &mut TableSchema,
        left_column_names: &mut Vec<String>,
        joins: &[crate::sql::JoinClause],
    ) -> Result<()> {
        use stalkdb_relational::DataType;

        for join in joins {
            if let Some(kv_name) = join.table.strip_prefix("kv:") {
                if join.join_type != crate::sql::JoinType::Inner {
                    return Err(StalkDBError::ExecutionError(
                        "KV_TABLE JOIN supports INNER JOIN only".to_string(),
                    ));
                }

                let kv_table = self
                    .state
                    .keyvalue_store
                    .get_table(kv_name)
                    .map_err(|e| {
                        StalkDBError::NotFound(format!(
                            "Key-Value table '{kv_name}' not found: {e}"
                        ))
                    })?;
                let kv_pairs = kv_table.get_all().map_err(|e| {
                    StalkDBError::ExecutionError(format!("Failed to get key-value pairs: {e}"))
                })?;

                let (left_col_name, right_col_name) = match &join.condition {
                    crate::sql::JoinCondition::On { left, right } => {
                        let left_col = left.split('.').next_back().unwrap_or(left);
                        let right_col = right.split('.').next_back().unwrap_or(right);
                        (left_col.to_string(), right_col.to_string())
                    }
                    crate::sql::JoinCondition::Using(columns) => {
                        if let Some(col) = columns.first() {
                            (col.clone(), col.clone())
                        } else {
                            return Err(StalkDBError::ExecutionError(
                                "USING clause requires at least one column".to_string(),
                            ));
                        }
                    }
                };

                let left_col_idx = left_schema
                    .columns
                    .iter()
                    .position(|c| Self::column_name_matches(&c.name, &left_col_name))
                    .ok_or_else(|| {
                        StalkDBError::ExecutionError(format!(
                            "Column '{left_col_name}' not found in left side"
                        ))
                    })?;

                let right_col_idx = match right_col_name.as_str() {
                    "key" => 0,
                    "value" => 1,
                    other => {
                        return Err(StalkDBError::ExecutionError(format!(
                            "Column '{other}' not found in KV_TABLE (expected 'key' or 'value')"
                        )));
                    }
                };

                let mut joined_rows = Vec::new();
                for left_row in rows.iter() {
                    let left_value = &left_row.values[left_col_idx];
                    for (key, kv_value) in &kv_pairs {
                        let right_values = vec![
                            stalkdb_relational::Value::String(key.clone()),
                            self.kv_value_to_relational(kv_value),
                        ];
                        if self.compare_values_for_join(left_value, &right_values[right_col_idx])
                        {
                            let mut joined_row = left_row.values.clone();
                            joined_row.extend_from_slice(&right_values);
                            joined_rows.push(joined_row);
                        }
                    }
                }

                *rows = joined_rows
                    .into_iter()
                    .map(|values| Row::new(0, values))
                    .collect();

                let kv_prefix = join.alias.as_deref().unwrap_or(kv_name);
                let right_column_names = vec![
                    format!("{kv_prefix}.key"),
                    format!("{kv_prefix}.value"),
                ];
                let mut new_columns = left_schema.columns.clone();
                new_columns.extend(
                    right_column_names
                        .iter()
                        .map(|n| Column::new(n.clone(), DataType::String(None))),
                );
                *left_schema = TableSchema::new(
                    format!("{}_join_{}", left_schema.name, join.table),
                    new_columns,
                );
                left_column_names.extend(right_column_names);
                continue;
            }

            let right_table = self
                .state
                .relational_db
                .get_table(&join.table)
                .map_err(|e| {
                    StalkDBError::NotFound(format!("Table {} not found: {}", join.table, e))
                })?;
            let right_rows = right_table.get_all().map_err(|e| {
                StalkDBError::ExecutionError(format!(
                    "Failed to get rows from table {}: {}",
                    join.table, e
                ))
            })?;

            let (left_col_name, right_col_name) = match &join.condition {
                crate::sql::JoinCondition::On { left, right } => {
                    let left_col = left.split('.').next_back().unwrap_or(left);
                    let right_col = right.split('.').next_back().unwrap_or(right);
                    (left_col.to_string(), right_col.to_string())
                }
                crate::sql::JoinCondition::Using(columns) => {
                    if let Some(col) = columns.first() {
                        (col.clone(), col.clone())
                    } else {
                        return Err(StalkDBError::ExecutionError(
                            "USING clause requires at least one column".to_string(),
                        ));
                    }
                }
            };

            let left_col_idx = left_schema
                .columns
                .iter()
                .position(|c| Self::column_name_matches(&c.name, &left_col_name))
                .ok_or_else(|| {
                    StalkDBError::ExecutionError(format!(
                        "Column '{left_col_name}' not found in left side"
                    ))
                })?;

            let right_schema = right_table.schema();
            let right_col_idx = right_schema
                .columns
                .iter()
                .position(|c| c.name == right_col_name)
                .ok_or_else(|| {
                    StalkDBError::ExecutionError(format!(
                        "Column '{right_col_name}' not found in table '{}'",
                        join.table
                    ))
                })?;

            let right_prefix = join.alias.as_deref().unwrap_or(&join.table);
            let right_column_names: Vec<String> = right_schema
                .columns
                .iter()
                .map(|c| format!("{right_prefix}.{}", c.name))
                .collect();
            let mut joined_rows = Vec::new();

            match join.join_type {
                crate::sql::JoinType::Inner => {
                    for left_row in rows.iter() {
                        let left_value = &left_row.values[left_col_idx];
                        for right_row in &right_rows {
                            let right_value = &right_row.values[right_col_idx];
                            if self.compare_values_for_join(left_value, right_value) {
                                let mut joined_row = left_row.values.clone();
                                joined_row.extend_from_slice(&right_row.values);
                                joined_rows.push(joined_row);
                            }
                        }
                    }
                }
                crate::sql::JoinType::Left => {
                    for left_row in rows.iter() {
                        let left_value = &left_row.values[left_col_idx];
                        let mut matched = false;
                        for right_row in &right_rows {
                            let right_value = &right_row.values[right_col_idx];
                            if self.compare_values_for_join(left_value, right_value) {
                                let mut joined_row = left_row.values.clone();
                                joined_row.extend_from_slice(&right_row.values);
                                joined_rows.push(joined_row);
                                matched = true;
                            }
                        }
                        if !matched {
                            let mut joined_row = left_row.values.clone();
                            for _ in &right_schema.columns {
                                joined_row.push(stalkdb_relational::Value::Null);
                            }
                            joined_rows.push(joined_row);
                        }
                    }
                }
                crate::sql::JoinType::Right => {
                    for right_row in &right_rows {
                        let right_value = &right_row.values[right_col_idx];
                        let mut matched = false;
                        for left_row in rows.iter() {
                            let left_value = &left_row.values[left_col_idx];
                            if self.compare_values_for_join(left_value, right_value) {
                                let mut joined_row = left_row.values.clone();
                                joined_row.extend_from_slice(&right_row.values);
                                joined_rows.push(joined_row);
                                matched = true;
                            }
                        }
                        if !matched {
                            let mut joined_row =
                                vec![stalkdb_relational::Value::Null; left_schema.columns.len()];
                            joined_row.extend_from_slice(&right_row.values);
                            joined_rows.push(joined_row);
                        }
                    }
                }
                crate::sql::JoinType::FullOuter => {
                    let mut left_matched = vec![false; rows.len()];
                    let mut right_matched = vec![false; right_rows.len()];

                    for (left_idx, left_row) in rows.iter().enumerate() {
                        let left_value = &left_row.values[left_col_idx];
                        for (right_idx, right_row) in right_rows.iter().enumerate() {
                            let right_value = &right_row.values[right_col_idx];
                            if self.compare_values_for_join(left_value, right_value) {
                                let mut joined_row = left_row.values.clone();
                                joined_row.extend_from_slice(&right_row.values);
                                joined_rows.push(joined_row);
                                left_matched[left_idx] = true;
                                right_matched[right_idx] = true;
                            }
                        }
                    }

                    for (idx, left_row) in rows.iter().enumerate() {
                        if !left_matched[idx] {
                            let mut joined_row = left_row.values.clone();
                            for _ in &right_schema.columns {
                                joined_row.push(stalkdb_relational::Value::Null);
                            }
                            joined_rows.push(joined_row);
                        }
                    }

                    for (idx, right_row) in right_rows.iter().enumerate() {
                        if !right_matched[idx] {
                            let mut joined_row =
                                vec![stalkdb_relational::Value::Null; left_schema.columns.len()];
                            joined_row.extend_from_slice(&right_row.values);
                            joined_rows.push(joined_row);
                        }
                    }
                }
            }

            *rows = joined_rows
                .into_iter()
                .map(|values| Row::new(0, values))
                .collect();

            let mut new_columns = left_schema.columns.clone();
            new_columns.extend(
                right_column_names
                    .iter()
                    .map(|n| Column::new(n.clone(), DataType::String(None))),
            );
            *left_schema = TableSchema::new(
                format!("{}_join_{}", left_schema.name, join.table),
                new_columns,
            );
            left_column_names.extend(right_column_names);
        }

        Ok(())
    }

    /// Сравнить два значения для JOIN условия (только равенство)
    fn compare_values_for_join(&self, left: &stalkdb_relational::Value, right: &stalkdb_relational::Value) -> bool {
        use stalkdb_relational::Value;
        match (left, right) {
            (Value::Int32(l), Value::Int32(r)) => l == r,
            (Value::Int64(l), Value::Int64(r)) => l == r,
            (Value::Float64(l), Value::Float64(r)) => (l - r).abs() < f64::EPSILON,
            (Value::String(l), Value::String(r)) => l == r,
            (Value::Boolean(l), Value::Boolean(r)) => l == r,
            (Value::Int32(l), Value::String(r)) | (Value::String(r), Value::Int32(l)) => l.to_string() == *r,
            (Value::Int64(l), Value::String(r)) | (Value::String(r), Value::Int64(l)) => l.to_string() == *r,
            (Value::Null, Value::Null) => false,
            _ => false,
        }
    }

    fn kv_value_to_relational(&self, kv: &KeyValue) -> stalkdb_relational::Value {
        match kv {
            KeyValue::Null => stalkdb_relational::Value::Null,
            KeyValue::Int(v) => stalkdb_relational::Value::Int32(*v),
            KeyValue::Int64(v) => stalkdb_relational::Value::Int64(*v),
            KeyValue::Float(v) => stalkdb_relational::Value::Float64(*v),
            KeyValue::String(v) => stalkdb_relational::Value::String(v.clone()),
            KeyValue::Blob(v) => stalkdb_relational::Value::Blob(v.clone()),
            KeyValue::List(_) | KeyValue::Map(_) => {
                stalkdb_relational::Value::String(self.keyvalue_to_json(kv).to_string())
            }
        }
    }

    fn column_name_matches(schema_name: &str, reference: &str) -> bool {
        schema_name == reference
            || schema_name
                .rsplit_once('.')
                .map(|(_, bare)| bare == reference)
                .unwrap_or(false)
    }

    /// Ключ строки для сопоставления с `document_id` в full-text индексе (обычно PK).
    fn fulltext_row_key(row: &Row, schema: &TableSchema) -> u64 {
        if let Some(pk_cols) = &schema.primary_key {
            if let Some(pk_name) = pk_cols.first() {
                if let Some(idx) = schema.find_column_index(pk_name) {
                    if let Some(val) = row.get(idx) {
                        return match val {
                            stalkdb_relational::Value::Int32(v) => *v as u64,
                            stalkdb_relational::Value::Int64(v) => *v as u64,
                            stalkdb_relational::Value::String(s) => {
                                s.parse().unwrap_or(row.id)
                            }
                            _ => row.id,
                        };
                    }
                }
            }
        }
        row.id
    }

    fn column_position<'a>(columns: &'a [String], name: &str) -> Option<usize> {
        if let Some(pos) = columns.iter().position(|c| c == name) {
            return Some(pos);
        }
        let bare = name.rsplit('.').next().unwrap_or(name);
        if let Some(pos) = columns.iter().position(|c| c == bare) {
            return Some(pos);
        }
        let qualifier = name.rsplit_once('.').map(|(q, _)| q);
        columns.iter().position(|c| {
            match (qualifier, c.rsplit_once('.')) {
                (Some(q), Some((cq, cb))) => cb == bare && (cq == q || c == name),
                _ => c.rsplit_once('.').map(|(_, cb)| cb) == Some(bare),
            }
        })
    }

    fn value_to_f64(&self, value: &Value) -> f64 {
        match value {
            Value::Number(n) => n.as_f64().unwrap_or(0.0),
            Value::String(s) => s.parse::<f64>().unwrap_or(0.0),
            _ => 0.0,
        }
    }

    fn compare_order_values(&self, left: &Value, right: &Value) -> std::cmp::Ordering {
        match (left, right) {
            (Value::Null, Value::Null) => std::cmp::Ordering::Equal,
            (Value::Null, _) => std::cmp::Ordering::Less,
            (_, Value::Null) => std::cmp::Ordering::Greater,
            (Value::String(a), Value::String(b)) => a.cmp(b),
            (Value::Bool(a), Value::Bool(b)) => a.cmp(b),
            (Value::Number(a), Value::Number(b)) => {
                let af = a.as_f64().unwrap_or(0.0);
                let bf = b.as_f64().unwrap_or(0.0);
                af.partial_cmp(&bf).unwrap_or(std::cmp::Ordering::Equal)
            }
            _ => {
                let af = self.value_to_f64(left);
                let bf = self.value_to_f64(right);
                af.partial_cmp(&bf).unwrap_or(std::cmp::Ordering::Equal)
            }
        }
    }

    fn order_by_cmp(
        &self,
        cmp: std::cmp::Ordering,
        direction: crate::sql::OrderDirection,
    ) -> std::cmp::Ordering {
        match direction {
            crate::sql::OrderDirection::Asc => cmp,
            crate::sql::OrderDirection::Desc => cmp.reverse(),
        }
    }

    fn sql_value_to_value(&self, sql_value: &crate::sql::SqlValue) -> stalkdb_relational::Value {
        // SqlValue is an alias for stalkdb_relational::Value, so we can clone it directly
        sql_value.clone()
    }

    #[allow(dead_code)]
    fn sql_type_to_data_type(&self, sql_type: &str) -> stalkdb_relational::DataType {
        match sql_type.to_lowercase().as_str() {
            "int" | "integer" => stalkdb_relational::DataType::Int32,
            "bigint" => stalkdb_relational::DataType::Int64,
            "float" | "real" => stalkdb_relational::DataType::Float32,
            "double" => stalkdb_relational::DataType::Float64,
            "text" | "varchar" | "string" => stalkdb_relational::DataType::String(None),
            "boolean" | "bool" => stalkdb_relational::DataType::Boolean,
            _ => stalkdb_relational::DataType::String(None),
        }
    }

    /// Применить внешний SELECT (проекция, WHERE, DISTINCT, ORDER, LIMIT) к результату подзапроса.
    async fn apply_select_on_subquery_result(
        &self,
        select: &SelectStatement,
        inner: QueryResult,
        outer_schema: Option<TableSchema>,
    ) -> Result<QueryResult> {
        let columns = inner.columns;
        let mut rows = inner.rows;

        if let Some(where_clause) = &select.where_clause {
            rows.retain(|row| self.evaluate_kv_condition(&where_clause.condition, row, &columns));
        }

        let has_scalar_subqueries = select
            .columns
            .iter()
            .any(|c| matches!(c, SelectColumn::ScalarSubquery { .. }));
        let corr_schema = outer_schema.unwrap_or_else(|| {
            TableSchema::new(
                "subquery".to_string(),
                columns
                    .iter()
                    .map(|n| Column::new(n.clone(), stalkdb_relational::DataType::String(None)))
                    .collect(),
            )
        });

        let (out_columns, mut out_rows) = if select.columns.is_empty()
            || matches!(select.columns.first(), Some(SelectColumn::All))
        {
            (columns, rows)
        } else {
            let out_columns: Vec<String> = select
                .columns
                .iter()
                .map(|c| match c {
                    SelectColumn::Column(name) => name.clone(),
                    SelectColumn::Alias { alias, .. } => alias.clone(),
                    SelectColumn::AggregateFunction { column, .. } => column.clone(),
                    SelectColumn::ScalarSubquery { alias, .. } => alias
                        .clone()
                        .unwrap_or_else(|| "scalar_subquery".to_string()),
                    other => format!("{other:?}"),
                })
                .collect();
            let mut projected = Vec::with_capacity(rows.len());
            if has_scalar_subqueries {
                let mut scalar_cache = HashMap::new();
                for (idx, row) in rows.iter().enumerate() {
                    let rel_values: Vec<stalkdb_relational::Value> = row
                        .iter()
                        .map(|j| self.json_to_relational_value(j))
                        .collect();
                    let rel_row = Row::new((idx + 1) as u64, rel_values);
                    projected.push(
                        self.project_select_row_async(
                            &rel_row,
                            select,
                            &out_columns,
                            &columns,
                            false,
                            &HashMap::new(),
                            None,
                            &corr_schema,
                            &mut scalar_cache,
                            None,
                            None,
                        )
                        .await?,
                    );
                }
            } else {
                for row in &rows {
                    let mut out_row = Vec::with_capacity(select.columns.len());
                    for col in &select.columns {
                        match col {
                            SelectColumn::Column(name)
                            | SelectColumn::Alias { column: name, .. } => {
                                let pos = Self::column_position(&columns, name);
                                out_row.push(
                                    pos.and_then(|i| row.get(i))
                                        .cloned()
                                        .unwrap_or(Value::Null),
                                );
                            }
                            SelectColumn::All => {
                                out_row.extend(row.clone());
                            }
                            _ => out_row.push(Value::Null),
                        }
                    }
                    projected.push(out_row);
                }
            }
            (out_columns, projected)
        };

        if select.distinct {
            let mut seen = HashSet::new();
            out_rows.retain(|row| {
                let key: Vec<String> = row.iter().map(|v| format!("{v:?}")).collect();
                seen.insert(key)
            });
        }

        if let Some(order_by) = &select.order_by {
            out_rows.sort_by(|row_a, row_b| {
                for order_col in &order_by.columns {
                    let pos = Self::column_position(&out_columns, &order_col.column);
                    if let Some(pos) = pos {
                        let cmp = self.compare_order_values(
                            row_a.get(pos).unwrap_or(&Value::Null),
                            row_b.get(pos).unwrap_or(&Value::Null),
                        );
                        if cmp != std::cmp::Ordering::Equal {
                            return self.order_by_cmp(cmp, order_col.order);
                        }
                    }
                }
                std::cmp::Ordering::Equal
            });
        }

        if let Some(offset) = select.offset {
            let offset_usize = offset.min(usize::MAX as u64) as usize;
            if offset_usize >= out_rows.len() {
                out_rows.clear();
            } else if offset_usize > 0 {
                out_rows = out_rows.into_iter().skip(offset_usize).collect();
            }
        }

        if let Some(limit) = select.limit {
            let limit_usize = limit.min(usize::MAX as u64) as usize;
            if limit_usize < out_rows.len() {
                out_rows = out_rows.into_iter().take(limit_usize).collect();
            }
        }

        Ok(QueryResult {
            rows: out_rows,
            columns: out_columns,
        })
    }

    fn run_select_aggregates(
        &self,
        select: &SelectStatement,
        rows: &[Row],
        left_schema: &TableSchema,
    ) -> Result<Option<(Vec<Vec<Value>>, Vec<String>)>> {
        let has_aggregates = select
            .columns
            .iter()
            .any(|c| matches!(c, SelectColumn::AggregateFunction { .. }));
        if !has_aggregates {
            return Ok(None);
        }

        let rel_group_by = select
            .group_by
            .as_ref()
            .map(|gb| GroupBy {
                columns: gb.columns.clone(),
            });

        let mut aggregates = Vec::new();
        for col in &select.columns {
            if let SelectColumn::AggregateFunction { function, column, .. } = col {
                let rel_func = match function {
                    crate::sql::AggregateFunction::Sum => RelAggregateFunction::Sum,
                    crate::sql::AggregateFunction::Avg => RelAggregateFunction::Avg,
                    crate::sql::AggregateFunction::Count => RelAggregateFunction::Count,
                    crate::sql::AggregateFunction::Min => RelAggregateFunction::Min,
                    crate::sql::AggregateFunction::Max => RelAggregateFunction::Max,
                    crate::sql::AggregateFunction::CountDistinct => {
                        RelAggregateFunction::CountDistinct
                    }
                };
                aggregates.push(AggregateExpression {
                    function: rel_func,
                    column: column.clone(),
                });
            }
        }

        let rel_having = if let Some(having) = &select.having {
            Some(self.convert_having_condition(&having.condition, &aggregates)?)
        } else {
            None
        };

        let agg_result = aggregate(rows, left_schema, rel_group_by.as_ref(), &aggregates, rel_having.as_ref())
            .map_err(|e| StalkDBError::ExecutionError(format!("Aggregation error: {e}")))?;

        let mut agg_columns = Vec::new();
        if let Some(gb) = &rel_group_by {
            agg_columns.extend_from_slice(&gb.columns);
        }
        for agg in &aggregates {
            agg_columns.push(format!(
                "{}({})",
                match agg.function {
                    RelAggregateFunction::Sum => "SUM",
                    RelAggregateFunction::Avg => "AVG",
                    RelAggregateFunction::Count => "COUNT",
                    RelAggregateFunction::Min => "MIN",
                    RelAggregateFunction::Max => "MAX",
                    RelAggregateFunction::CountDistinct => "COUNT_DISTINCT",
                },
                agg.column
            ));
        }

        let mut agg_rows = Vec::new();
        for group in &agg_result.groups {
            let mut row = Vec::new();
            for val in &group.group_values {
                row.push(self.value_to_json(val));
            }
            for agg in &aggregates {
                let key = format!(
                    "{}({})",
                    match agg.function {
                        RelAggregateFunction::Sum => "SUM",
                        RelAggregateFunction::Avg => "AVG",
                        RelAggregateFunction::Count => "COUNT",
                        RelAggregateFunction::Min => "MIN",
                        RelAggregateFunction::Max => "MAX",
                        RelAggregateFunction::CountDistinct => "COUNT_DISTINCT",
                    },
                    agg.column
                );
                if let Some(val) = group.aggregates.get(&key) {
                    row.push(self.value_to_json(val));
                } else {
                    row.push(Value::Null);
                }
            }
            agg_rows.push(row);
        }

        Ok(Some((agg_rows, agg_columns)))
    }

    /// GROUP BY без агрегатов: одна строка на уникальную комбинацию ключей группировки.
    fn build_select_output_column_names(select: &SelectStatement) -> Vec<String> {
        if select.columns.is_empty() || matches!(select.columns.first(), Some(SelectColumn::All)) {
            return Vec::new();
        }
        select
            .columns
            .iter()
            .map(|c| match c {
                SelectColumn::Column(name) => name.clone(),
                SelectColumn::Alias { column, .. } => column.clone(),
                SelectColumn::AggregateFunction { column, alias, .. } => alias
                    .clone()
                    .unwrap_or_else(|| column.clone()),
                SelectColumn::MatchFunction { column, query, alias } => alias
                    .clone()
                    .unwrap_or_else(|| format!("MATCH({column}, '{query}')")),
                SelectColumn::WindowFunction {
                    function,
                    column,
                    alias,
                    ..
                } => {
                    if let Some(alias) = alias {
                        alias.clone()
                    } else {
                        let func_name = match function {
                            crate::sql::WindowFunction::RowNumber => "ROW_NUMBER",
                            crate::sql::WindowFunction::Rank => "RANK",
                            crate::sql::WindowFunction::DenseRank => "DENSE_RANK",
                            crate::sql::WindowFunction::Sum => "SUM",
                            crate::sql::WindowFunction::Avg => "AVG",
                            crate::sql::WindowFunction::Count => "COUNT",
                            crate::sql::WindowFunction::Min => "MIN",
                            crate::sql::WindowFunction::Max => "MAX",
                        };
                        if let Some(col) = column {
                            format!("{func_name}({col})")
                        } else {
                            format!("{func_name}()")
                        }
                    }
                }
                SelectColumn::ScalarSubquery { alias, .. } => alias
                    .clone()
                    .unwrap_or_else(|| "scalar_subquery".to_string()),
                SelectColumn::All => "*".to_string(),
            })
            .collect()
    }

    fn sql_agg_storage_column_name(
        function: &crate::sql::AggregateFunction,
        column: &str,
    ) -> String {
        let func = match function {
            crate::sql::AggregateFunction::Sum => "SUM",
            crate::sql::AggregateFunction::Avg => "AVG",
            crate::sql::AggregateFunction::Count => "COUNT",
            crate::sql::AggregateFunction::Min => "MIN",
            crate::sql::AggregateFunction::Max => "MAX",
            crate::sql::AggregateFunction::CountDistinct => "COUNT_DISTINCT",
        };
        format!("{func}({column})")
    }

    fn aggregate_value_from_row(
        &self,
        row: &Row,
        left_column_names: &[String],
        function: &crate::sql::AggregateFunction,
        column: &str,
        alias: Option<&str>,
    ) -> Value {
        let storage_name = Self::sql_agg_storage_column_name(function, column);
        if let Some(pos) = Self::column_position(left_column_names, &storage_name) {
            if pos < row.values.len() {
                return self.value_to_json(&row.values[pos]);
            }
        }
        if let Some(alias) = alias {
            if let Some(pos) = Self::column_position(left_column_names, alias) {
                if pos < row.values.len() {
                    return self.value_to_json(&row.values[pos]);
                }
            }
        }
        Value::Null
    }

    fn run_select_aggregation_phase(
        &self,
        select: &SelectStatement,
        rows: &[Row],
        left_schema: &TableSchema,
    ) -> Result<(Vec<Vec<Value>>, Vec<String>)> {
        let has_aggregates = select
            .columns
            .iter()
            .any(|c| matches!(c, SelectColumn::AggregateFunction { .. }));

        if has_aggregates {
            let rel_group_by = select.group_by.as_ref().map(|gb| GroupBy {
                columns: gb.columns.clone(),
            });

            let mut aggregates = Vec::new();
            for col in &select.columns {
                if let SelectColumn::AggregateFunction { function, column, .. } = col {
                    let rel_func = match function {
                        crate::sql::AggregateFunction::Sum => RelAggregateFunction::Sum,
                        crate::sql::AggregateFunction::Avg => RelAggregateFunction::Avg,
                        crate::sql::AggregateFunction::Count => RelAggregateFunction::Count,
                        crate::sql::AggregateFunction::Min => RelAggregateFunction::Min,
                        crate::sql::AggregateFunction::Max => RelAggregateFunction::Max,
                        crate::sql::AggregateFunction::CountDistinct => {
                            RelAggregateFunction::CountDistinct
                        }
                    };
                    aggregates.push(AggregateExpression {
                        function: rel_func,
                        column: column.clone(),
                    });
                }
            }

            let rel_having = if let Some(having) = &select.having {
                Some(self.convert_having_condition(&having.condition, &aggregates)?)
            } else {
                None
            };

            let agg_result = aggregate(rows, left_schema, rel_group_by.as_ref(), &aggregates, rel_having.as_ref())
                .map_err(|e| StalkDBError::ExecutionError(format!("Aggregation error: {e}")))?;

            let mut agg_columns = Vec::new();
            if let Some(gb) = &rel_group_by {
                agg_columns.extend_from_slice(&gb.columns);
            }
            for agg in &aggregates {
                agg_columns.push(Self::rel_aggregate_column_name(agg));
            }

            let mut agg_rows = Vec::new();
            for group in &agg_result.groups {
                let mut row = Vec::new();
                for val in &group.group_values {
                    row.push(self.value_to_json(val));
                }
                for agg in &aggregates {
                    let key = Self::rel_aggregate_column_name(agg);
                    if let Some(val) = group.aggregates.get(&key) {
                        row.push(self.value_to_json(val));
                    } else {
                        row.push(Value::Null);
                    }
                }
                agg_rows.push(row);
            }

            Ok((agg_rows, agg_columns))
        } else if select.group_by.is_some() {
            self.run_select_group_by_only(select, rows, left_schema)
        } else {
            Err(StalkDBError::ExecutionError(
                "GROUP BY or aggregates required for aggregation phase".to_string(),
            ))
        }
    }

    fn rel_aggregate_column_name(agg: &AggregateExpression) -> String {
        format!(
            "{}({})",
            match agg.function {
                RelAggregateFunction::Sum => "SUM",
                RelAggregateFunction::Avg => "AVG",
                RelAggregateFunction::Count => "COUNT",
                RelAggregateFunction::Min => "MIN",
                RelAggregateFunction::Max => "MAX",
                RelAggregateFunction::CountDistinct => "COUNT_DISTINCT",
            },
            agg.column
        )
    }

    fn grouped_table_schema(column_names: &[String]) -> TableSchema {
        TableSchema::new(
            "grouped".to_string(),
            column_names
                .iter()
                .map(|n| Column::new(n.clone(), stalkdb_relational::DataType::String(None)))
                .collect(),
        )
    }

    async fn apply_deferred_window_pipeline(
        &self,
        select: &SelectStatement,
        source_rows: &[Row],
        left_schema: &TableSchema,
        output_column_names: &[String],
        has_match_functions: bool,
        match_score_caches: &MatchScoreCache,
        has_scalar_subqueries: bool,
    ) -> Result<Vec<Vec<Value>>> {
        let (agg_rows, agg_cols) =
            self.run_select_aggregation_phase(select, source_rows, left_schema)?;
        let grouped_schema = Self::grouped_table_schema(&agg_cols);
        let rel_rows: Vec<Row> = agg_rows
            .iter()
            .enumerate()
            .map(|(i, json_row)| {
                Row::new(
                    (i + 1) as u64,
                    json_row
                        .iter()
                        .map(|j| self.json_to_relational_value(j))
                        .collect(),
                )
            })
            .collect();

        let calls = self.build_window_calls(&select.columns)?;
        let wr = apply_window_functions(rel_rows, calls, &agg_cols).map_err(|e| {
            StalkDBError::ExecutionError(format!("Window function error: {e}"))
        })?;

        if has_scalar_subqueries {
            let rep_rows =
                self.representative_rows_for_groups(source_rows, left_schema, select)?;
            let mut scalar_cache = HashMap::new();
            let mut out = Vec::with_capacity(wr.rows.len());
            for (rww, rep_row) in wr.rows.iter().zip(rep_rows.iter()) {
                out.push(
                    self.project_select_row_async(
                        &rww.row,
                        select,
                        output_column_names,
                        &agg_cols,
                        has_match_functions,
                        match_score_caches,
                        Some(&rww.window_values),
                        &grouped_schema,
                        &mut scalar_cache,
                        Some(rep_row),
                        Some(left_schema),
                    )
                    .await?,
                );
            }
            Ok(out)
        } else {
            Ok(wr
                .rows
                .iter()
                .map(|row_with_window| {
                    self.project_select_row(
                        &row_with_window.row,
                        select,
                        output_column_names,
                        &agg_cols,
                        has_match_functions,
                        match_score_caches,
                        Some(&row_with_window.window_values),
                        &grouped_schema,
                    )
                })
                .collect())
        }
    }

    fn apply_window_on_grouped_rows(
        &self,
        select: &SelectStatement,
        grouped_rows: Vec<Vec<Value>>,
        grouped_column_names: &[String],
        output_column_names: &[String],
        has_match_functions: bool,
        match_score_caches: &MatchScoreCache,
    ) -> Result<Vec<Vec<Value>>> {
        let grouped_schema = TableSchema::new(
            "grouped".to_string(),
            grouped_column_names
                .iter()
                .map(|n| Column::new(n.clone(), stalkdb_relational::DataType::String(None)))
                .collect(),
        );
        let rel_rows: Vec<Row> = grouped_rows
            .iter()
            .enumerate()
            .map(|(i, json_row)| {
                Row::new(
                    (i + 1) as u64,
                    json_row
                        .iter()
                        .map(|j| self.json_to_relational_value(j))
                        .collect(),
                )
            })
            .collect();

        let calls = self.build_window_calls(&select.columns)?;
        let wr = apply_window_functions(rel_rows, calls, grouped_column_names).map_err(|e| {
            StalkDBError::ExecutionError(format!("Window function error: {e}"))
        })?;

        Ok(wr
            .rows
            .iter()
            .map(|row_with_window| {
                self.project_select_row(
                    &row_with_window.row,
                    select,
                    output_column_names,
                    grouped_column_names,
                    has_match_functions,
                    match_score_caches,
                    Some(&row_with_window.window_values),
                    &grouped_schema,
                )
            })
            .collect())
    }

    fn representative_rows_for_groups(
        &self,
        rows: &[Row],
        left_schema: &TableSchema,
        select: &SelectStatement,
    ) -> Result<Vec<Row>> {
        let group_by = select.group_by.as_ref().ok_or_else(|| {
            StalkDBError::ExecutionError("GROUP BY clause is required".to_string())
        })?;
        let rel_group_by = GroupBy {
            columns: group_by.columns.clone(),
        };
        let agg_result = aggregate(rows, left_schema, Some(&rel_group_by), &[], None).map_err(
            |e| StalkDBError::ExecutionError(format!("GROUP BY error: {e}")),
        )?;

        let mut reps = Vec::new();
        for group in &agg_result.groups {
            let rep = rows.iter().find(|row| {
                rel_group_by.columns.iter().enumerate().all(|(i, col)| {
                    let bare = col.split('.').next_back().unwrap_or(col);
                    left_schema
                        .find_column_index(bare)
                        .map(|pos| &row.values[pos] == &group.group_values[i])
                        .unwrap_or(false)
                })
            });
            reps.push(rep.cloned().unwrap_or_else(|| {
                Row::new(0, group.group_values.clone())
            }));
        }
        Ok(reps)
    }

    fn run_select_group_by_only(
        &self,
        select: &SelectStatement,
        rows: &[Row],
        left_schema: &TableSchema,
    ) -> Result<(Vec<Vec<Value>>, Vec<String>)> {
        let group_by = select.group_by.as_ref().ok_or_else(|| {
            StalkDBError::ExecutionError("GROUP BY clause is required".to_string())
        })?;
        let rel_group_by = GroupBy {
            columns: group_by.columns.clone(),
        };

        let agg_result = aggregate(rows, left_schema, Some(&rel_group_by), &[], None).map_err(
            |e| StalkDBError::ExecutionError(format!("GROUP BY error: {e}")),
        )?;

        let out_columns: Vec<String> = if select.columns.is_empty()
            || matches!(select.columns.first(), Some(SelectColumn::All))
        {
            rel_group_by.columns.clone()
        } else {
            select
                .columns
                .iter()
                .map(|c| match c {
                    SelectColumn::Column(name) => name.clone(),
                    SelectColumn::Alias { alias, .. } => alias.clone(),
                    other => {
                        format!("{other:?}")
                    }
                })
                .collect()
        };

        let mut out_rows = Vec::new();
        for group in &agg_result.groups {
            let mut row = Vec::with_capacity(out_columns.len());
            for out_col in &out_columns {
                let pos = rel_group_by
                    .columns
                    .iter()
                    .position(|gb_col| gb_col == out_col || Self::column_name_matches(gb_col, out_col));
                if let Some(idx) = pos {
                    row.push(self.value_to_json(&group.group_values[idx]));
                } else {
                    row.push(Value::Null);
                }
            }
            out_rows.push(row);
        }

        Ok((out_rows, out_columns))
    }

    /// Оценить WHERE с подзапросами / MATCH для одной строки реляционной таблицы.
    async fn evaluate_relational_condition(
        &self,
        condition: &stalkdb_relational::Condition,
        row: &Row,
        schema: &TableSchema,
        cache: &mut HashMap<String, QueryResult>,
    ) -> Result<bool> {
        use stalkdb_relational::Condition;

        match condition {
            Condition::And(left, right) => {
                Ok(Box::pin(self.evaluate_relational_condition(left, row, schema, cache))
                    .await?
                    && Box::pin(self.evaluate_relational_condition(right, row, schema, cache))
                        .await?)
            }
            Condition::Or(left, right) => {
                Ok(Box::pin(self.evaluate_relational_condition(left, row, schema, cache))
                    .await?
                    || Box::pin(self.evaluate_relational_condition(right, row, schema, cache))
                        .await?)
            }
            Condition::Not(inner) => {
                Ok(!Box::pin(self.evaluate_relational_condition(inner, row, schema, cache))
                    .await?)
            }
            Condition::Subquery {
                column,
                operator,
                inner_sql,
                compare_op,
            } => {
                self.evaluate_subquery_condition(
                    column.as_deref(),
                    *operator,
                    compare_op.as_ref(),
                    inner_sql,
                    row,
                    schema,
                    cache,
                )
                .await
            }
            Condition::FullTextMatch {
                column,
                query,
                compare_op,
                threshold,
            } => {
                self.evaluate_fulltext_match_condition(
                    column,
                    query,
                    compare_op.as_deref(),
                    threshold.as_ref(),
                    row,
                    schema,
                )
                .await
            }
            other => {
                let filter = Filter::new(other.clone(), schema.clone());
                filter
                    .matches(row)
                    .map_err(|e| StalkDBError::ExecutionError(e.to_string()))
            }
        }
    }

    async fn evaluate_subquery_condition(
        &self,
        column: Option<&str>,
        operator: SubqueryOperator,
        compare_op: Option<&SubqueryOperator>,
        inner_sql: &str,
        row: &Row,
        schema: &TableSchema,
        cache: &mut HashMap<String, QueryResult>,
    ) -> Result<bool> {
        let correlated = inner_sql_is_correlated(inner_sql, schema);
        let cache_key = if correlated {
            format!("{inner_sql}:{}", row.id)
        } else {
            inner_sql.to_string()
        };

        let result = if let Some(cached) = cache.get(&cache_key) {
            cached.clone()
        } else {
            let sql = if correlated {
                correlate_inner_sql(inner_sql, row, schema)
                    .map_err(|e| StalkDBError::ExecutionError(e))?
            } else {
                inner_sql.to_string()
            };
            let qr = Box::pin(self.route_relational(Query {
                query_type: QueryType::Relational,
                content: sql,
            }))
            .await?;
            cache.insert(cache_key, qr.clone());
            qr
        };

        match operator {
            SubqueryOperator::Exists => Ok(!result.rows.is_empty()),
            SubqueryOperator::NotExists => Ok(result.rows.is_empty()),
            SubqueryOperator::In | SubqueryOperator::NotIn => {
                let col = column.as_deref().ok_or_else(|| {
                    StalkDBError::ExecutionError("IN subquery requires a column".to_string())
                })?;
                let col_name = col.rsplit('.').next().unwrap_or(col);
                let col_idx = schema.find_column_index(col_name).ok_or_else(|| {
                    StalkDBError::ExecutionError(format!("Column '{}' not found", col))
                })?;
                let row_val = row.get(col_idx).cloned().ok_or_else(|| {
                    StalkDBError::ExecutionError("Column index out of bounds".to_string())
                })?;
                let values: Vec<Vec<stalkdb_relational::Value>> = result
                    .rows
                    .iter()
                    .filter(|r| !r.is_empty())
                    .map(|r| vec![self.json_to_relational_value(&r[0])])
                    .collect();
                let in_list = check_in_list(&row_val, &values);
                Ok(match operator {
                    SubqueryOperator::In => in_list,
                    SubqueryOperator::NotIn => !in_list,
                    _ => unreachable!(),
                })
            }
            SubqueryOperator::Equal
            | SubqueryOperator::NotEqual
            | SubqueryOperator::GreaterThan
            | SubqueryOperator::LessThan
            | SubqueryOperator::GreaterOrEqual
            | SubqueryOperator::LessOrEqual => {
                let col = column.as_deref().ok_or_else(|| {
                    StalkDBError::ExecutionError(
                        "Scalar subquery comparison requires a column".to_string(),
                    )
                })?;
                if result.rows.len() != 1 || result.rows.first().map(|r| r.len()) != Some(1) {
                    return Ok(false);
                }
                let col_name = col.rsplit('.').next().unwrap_or(col);
                let col_idx = schema.find_column_index(col_name).ok_or_else(|| {
                    StalkDBError::ExecutionError(format!("Column '{}' not found", col))
                })?;
                let row_val = row.get(col_idx).cloned().ok_or_else(|| {
                    StalkDBError::ExecutionError("Column index out of bounds".to_string())
                })?;
                let scalar = self.json_to_relational_value(&result.rows[0][0]);
                Ok(self.compare_relational_values(&row_val, &scalar, operator))
            }
            SubqueryOperator::Any | SubqueryOperator::All => {
                let col = column.ok_or_else(|| {
                    StalkDBError::ExecutionError("ANY/ALL subquery requires a column".to_string())
                })?;
                let cmp = compare_op.ok_or_else(|| {
                    StalkDBError::ExecutionError(
                        "ANY/ALL subquery requires a comparison operator".to_string(),
                    )
                })?;
                let col_name = col.rsplit('.').next().unwrap_or(col);
                let col_idx = schema.find_column_index(col_name).ok_or_else(|| {
                    StalkDBError::ExecutionError(format!("Column '{col}' not found"))
                })?;
                let row_val = row.get(col_idx).cloned().ok_or_else(|| {
                    StalkDBError::ExecutionError("Column index out of bounds".to_string())
                })?;
                let values: Vec<Vec<stalkdb_relational::Value>> = result
                    .rows
                    .iter()
                    .filter(|r| !r.is_empty())
                    .map(|r| vec![self.json_to_relational_value(&r[0])])
                    .collect();
                match operator {
                    SubqueryOperator::Any => {
                        for v in &values {
                            if self.compare_relational_values(&row_val, &v[0], *cmp) {
                                return Ok(true);
                            }
                        }
                        Ok(false)
                    }
                    SubqueryOperator::All => {
                        if values.is_empty() {
                            return Ok(true);
                        }
                        for v in &values {
                            if !self.compare_relational_values(&row_val, &v[0], *cmp) {
                                return Ok(false);
                            }
                        }
                        Ok(true)
                    }
                    _ => unreachable!(),
                }
            }
        }
    }

    async fn evaluate_scalar_select_subquery(
        &self,
        query: &SelectStatement,
        outer_row: &Row,
        outer_schema: &TableSchema,
        cache: &mut HashMap<String, QueryResult>,
    ) -> Result<Value> {
        let inner_sql = render_select_statement(query)
            .map_err(|e| StalkDBError::ParseError(e))?;
        let correlated = inner_sql_is_correlated(&inner_sql, outer_schema);
        let cache_key = if correlated {
            format!("{inner_sql}:{}", outer_row.id)
        } else {
            inner_sql.clone()
        };

        let result = if let Some(cached) = cache.get(&cache_key) {
            cached.clone()
        } else {
            let sql = if correlated {
                correlate_inner_sql(&inner_sql, outer_row, outer_schema)
                    .map_err(|e| StalkDBError::ExecutionError(e))?
            } else {
                inner_sql
            };
            let qr = Box::pin(self.route_relational(Query {
                query_type: QueryType::Relational,
                content: sql,
            }))
            .await?;
            cache.insert(cache_key, qr.clone());
            qr
        };

        if result.rows.len() != 1 || result.rows.first().map(|r| r.len()) != Some(1) {
            return Err(StalkDBError::ExecutionError(
                "Scalar subquery must return exactly one row and one column".to_string(),
            ));
        }
        Ok(result.rows[0][0].clone())
    }

    fn match_cache_key(column: &str, query: &str) -> (String, String) {
        (column.to_string(), query.to_string())
    }

    async fn build_match_score_caches(
        &self,
        table_name: &str,
        select_columns: &[SelectColumn],
    ) -> MatchScoreCache {
        let mut caches = MatchScoreCache::new();
        for col in select_columns {
            if let SelectColumn::MatchFunction { column, query, .. } = col {
                let key = Self::match_cache_key(column, query);
                if caches.contains_key(&key) {
                    continue;
                }
                let mut scores = HashMap::new();
                let index_name = format!("{table_name}_{column}");
                let indexes = self.state.fulltext_indexes.read().await;
                if let Some(index) = indexes.get(&index_name) {
                    let search_query = SearchQuery::new(query.clone());
                    if let Ok(results) = search(index.as_ref(), &search_query) {
                        for result in results {
                            if let Ok(doc_id) = result.document_id.parse::<u64>() {
                                let score = if result.score > 0.0 {
                                    result.score
                                } else {
                                    1.0
                                };
                                scores.insert(doc_id, score);
                            }
                        }
                    }
                }
                caches.insert(key, scores);
            }
        }
        caches
    }

    fn lookup_match_score(
        caches: &MatchScoreCache,
        column: &str,
        query: &str,
        row_id: u64,
    ) -> f64 {
        caches
            .get(&Self::match_cache_key(column, query))
            .and_then(|m| m.get(&row_id))
            .copied()
            .unwrap_or(0.0)
    }

    fn order_by_match_score(
        select_columns: &[SelectColumn],
        order_column: &str,
        row_id: u64,
        caches: &MatchScoreCache,
    ) -> f64 {
        for col in select_columns {
            if let SelectColumn::MatchFunction {
                column,
                query,
                alias,
            } = col
            {
                let name = alias
                    .as_deref()
                    .unwrap_or_else(|| column.as_str());
                if order_column == name
                    || order_column.eq_ignore_ascii_case(column)
                    || order_column.to_uppercase().starts_with("MATCH")
                {
                    return Self::lookup_match_score(caches, column, query, row_id);
                }
            }
        }
        0.0
    }

    async fn fulltext_score_for_row(
        &self,
        table_name: &str,
        column: &str,
        query: &str,
        row_key: u64,
    ) -> f64 {
        let index_name = format!("{table_name}_{column}");
        let indexes = self.state.fulltext_indexes.read().await;
        let Some(index) = indexes.get(&index_name) else {
            return 0.0;
        };
        let search_query = SearchQuery::new(query.to_string());
        match search(index.as_ref(), &search_query) {
            Ok(results) => results
                .iter()
                .find(|r| r.document_id.parse::<u64>().ok() == Some(row_key))
                .map(|r| if r.score > 0.0 { r.score } else { 1.0 })
                .unwrap_or(0.0),
            Err(_) => 0.0,
        }
    }

    async fn evaluate_fulltext_match_condition(
        &self,
        column: &str,
        query: &str,
        compare_op: Option<&str>,
        threshold: Option<&stalkdb_relational::Value>,
        row: &Row,
        schema: &TableSchema,
    ) -> Result<bool> {
        let score = self
            .fulltext_score_for_row(&schema.name, column, query, Self::fulltext_row_key(row, schema))
            .await;
        let op = compare_op.unwrap_or(">");
        let threshold_val = threshold
            .cloned()
            .unwrap_or(stalkdb_relational::Value::Float64(0.0));
        let threshold_f64 = self.value_to_f64(&self.value_to_json(&threshold_val));
        Ok(match op {
            ">" => score > threshold_f64,
            ">=" => score >= threshold_f64,
            "<" => score < threshold_f64,
            "<=" => score <= threshold_f64,
            "=" => (score - threshold_f64).abs() < f64::EPSILON,
            "<>" | "!=" => (score - threshold_f64).abs() >= f64::EPSILON,
            _ => score > 0.0,
        })
    }

    async fn project_select_row_async(
        &self,
        row: &Row,
        select: &SelectStatement,
        columns: &[String],
        left_column_names: &[String],
        has_match_functions: bool,
        match_score_caches: &MatchScoreCache,
        window_values: Option<&[stalkdb_relational::Value]>,
        left_schema: &TableSchema,
        scalar_cache: &mut HashMap<String, QueryResult>,
        correlation_row: Option<&Row>,
        correlation_schema: Option<&TableSchema>,
    ) -> Result<Vec<Value>> {
        let scalar_row = correlation_row.unwrap_or(row);
        let scalar_schema = correlation_schema.unwrap_or(left_schema);
        let mut window_idx = 0usize;
        let use_all_columns = select.columns.is_empty()
            || matches!(select.columns.first(), Some(SelectColumn::All));

        let mut result = if columns.len() == left_column_names.len()
            && !has_match_functions
            && window_values.is_none()
            && select.joins.is_empty()
            && use_all_columns
            && !select
                .columns
                .iter()
                .any(|c| matches!(c, SelectColumn::ScalarSubquery { .. }))
        {
            row.values.iter().map(|v| self.value_to_json(v)).collect()
        } else {
            let mut row_result = Vec::new();
            for col in &select.columns {
                match col {
                    SelectColumn::Column(name) | SelectColumn::Alias { column: name, .. } => {
                        if let Some(pos) = Self::column_position(left_column_names, name) {
                            if pos < row.values.len() {
                                row_result.push(self.value_to_json(&row.values[pos]));
                            } else {
                                row_result.push(Value::Null);
                            }
                        } else {
                            row_result.push(Value::Null);
                        }
                    }
                    SelectColumn::ScalarSubquery { query, .. } => {
                        let scalar = self
                            .evaluate_scalar_select_subquery(
                                query,
                                scalar_row,
                                scalar_schema,
                                scalar_cache,
                            )
                            .await?;
                        row_result.push(scalar);
                    }
                    SelectColumn::MatchFunction { column, query, .. } => {
                        let row_key = Self::fulltext_row_key(scalar_row, scalar_schema);
                        let score =
                            Self::lookup_match_score(match_score_caches, column, query, row_key);
                        row_result.push(Value::Number(
                            serde_json::Number::from_f64(score)
                                .unwrap_or(serde_json::Number::from(0)),
                        ));
                    }
                    SelectColumn::AggregateFunction { function, column, alias, .. } => {
                        row_result.push(self.aggregate_value_from_row(
                            row,
                            left_column_names,
                            function,
                            column,
                            alias.as_deref(),
                        ));
                    }
                    SelectColumn::WindowFunction { .. } => {
                        if let Some(vals) = window_values {
                            if let Some(val) = vals.get(window_idx) {
                                row_result.push(self.value_to_json(val));
                            } else {
                                row_result.push(Value::Null);
                            }
                            window_idx += 1;
                        } else {
                            row_result.push(Value::Null);
                        }
                    }
                    SelectColumn::All => {
                        row_result.extend(row.values.iter().map(|v| self.value_to_json(v)));
                    }
                }
            }
            row_result
        };

        if has_match_functions
            && columns.len() == left_column_names.len()
            && select.joins.is_empty()
            && window_values.is_none()
        {
            let score = select
                .columns
                .iter()
                .find_map(|c| {
                    if let SelectColumn::MatchFunction { column, query, .. } = c {
                        Some(Self::lookup_match_score(
                            match_score_caches,
                            column,
                            query,
                            Self::fulltext_row_key(row, left_schema),
                        ))
                    } else {
                        None
                    }
                })
                .unwrap_or(0.0);
            result.push(Value::Number(
                serde_json::Number::from_f64(score).unwrap_or(serde_json::Number::from(0)),
            ));
        }

        Ok(result)
    }

    fn compare_relational_values(
        &self,
        left: &stalkdb_relational::Value,
        right: &stalkdb_relational::Value,
        operator: SubqueryOperator,
    ) -> bool {
        use stalkdb_relational::Value;
        use std::cmp::Ordering;

        let ord = match (left, right) {
            (Value::Int32(l), Value::Int32(r)) => l.cmp(r),
            (Value::Int64(l), Value::Int64(r)) => l.cmp(r),
            (Value::Int32(l), Value::Int64(r)) => (*l as i64).cmp(r),
            (Value::Int64(l), Value::Int32(r)) => l.cmp(&(*r as i64)),
            (Value::Float64(l), Value::Float64(r)) => l.partial_cmp(r).unwrap_or(Ordering::Equal),
            (Value::String(l), Value::String(r)) => l.cmp(r),
            (Value::Boolean(l), Value::Boolean(r)) => l.cmp(r),
            _ => return false,
        };

        match operator {
            SubqueryOperator::Equal => ord == Ordering::Equal,
            SubqueryOperator::NotEqual => ord != Ordering::Equal,
            SubqueryOperator::GreaterThan => ord == Ordering::Greater,
            SubqueryOperator::LessThan => ord == Ordering::Less,
            SubqueryOperator::GreaterOrEqual => ord != Ordering::Less,
            SubqueryOperator::LessOrEqual => ord != Ordering::Greater,
            _ => false,
        }
    }

    fn build_window_calls(
        &self,
        columns: &[SelectColumn],
    ) -> Result<Vec<WindowFunctionCall>> {
        columns
            .iter()
            .filter_map(|col| {
                if let SelectColumn::WindowFunction {
                    function,
                    column,
                    partition_by,
                    order_by,
                    ..
                } = col
                {
                    Some(Ok(WindowFunctionCall {
                        function: self.map_sql_window_function(function),
                        column: column.clone(),
                        partition_by: partition_by.clone(),
                        order_by: order_by
                            .iter()
                            .map(|o| WindowOrderByColumn {
                                column: o.column.clone(),
                                ascending: o.ascending,
                            })
                            .collect(),
                    }))
                } else {
                    None
                }
            })
            .collect()
    }

    fn map_sql_window_function(&self, function: &crate::sql::WindowFunction) -> RelWindowFunction {
        match function {
            crate::sql::WindowFunction::RowNumber => RelWindowFunction::RowNumber,
            crate::sql::WindowFunction::Rank => RelWindowFunction::Rank,
            crate::sql::WindowFunction::DenseRank => RelWindowFunction::DenseRank,
            crate::sql::WindowFunction::Sum => RelWindowFunction::Sum,
            crate::sql::WindowFunction::Avg => RelWindowFunction::Avg,
            crate::sql::WindowFunction::Count => RelWindowFunction::Count,
            crate::sql::WindowFunction::Min => RelWindowFunction::Min,
            crate::sql::WindowFunction::Max => RelWindowFunction::Max,
        }
    }

    fn project_select_row(
        &self,
        row: &Row,
        select: &SelectStatement,
        columns: &[String],
        left_column_names: &[String],
        has_match_functions: bool,
        match_score_caches: &MatchScoreCache,
        window_values: Option<&[stalkdb_relational::Value]>,
        left_schema: &TableSchema,
    ) -> Vec<Value> {
        let mut window_idx = 0usize;
        let use_all_columns = select.columns.is_empty()
            || matches!(select.columns.first(), Some(SelectColumn::All));

        let mut result = if columns.len() == left_column_names.len()
            && !has_match_functions
            && window_values.is_none()
            && select.joins.is_empty()
            && use_all_columns
        {
            row.values.iter().map(|v| self.value_to_json(v)).collect()
        } else {
            let mut row_result = Vec::new();
            for col in &select.columns {
                match col {
                    SelectColumn::Column(name) | SelectColumn::Alias { column: name, .. } => {
                        if let Some(pos) = Self::column_position(left_column_names, name) {
                            if pos < row.values.len() {
                                row_result.push(self.value_to_json(&row.values[pos]));
                            } else {
                                row_result.push(Value::Null);
                            }
                        } else {
                            row_result.push(Value::Null);
                        }
                    }
                    SelectColumn::MatchFunction { column, query, .. } => {
                        let row_key = Self::fulltext_row_key(row, left_schema);
                        let score =
                            Self::lookup_match_score(match_score_caches, column, query, row_key);
                        row_result.push(Value::Number(
                            serde_json::Number::from_f64(score)
                                .unwrap_or(serde_json::Number::from(0)),
                        ));
                    }
                    SelectColumn::AggregateFunction { function, column, alias, .. } => {
                        row_result.push(self.aggregate_value_from_row(
                            row,
                            left_column_names,
                            function,
                            column,
                            alias.as_deref(),
                        ));
                    }
                    SelectColumn::WindowFunction { .. } => {
                        if let Some(vals) = window_values {
                            if let Some(val) = vals.get(window_idx) {
                                row_result.push(self.value_to_json(val));
                            } else {
                                row_result.push(Value::Null);
                            }
                            window_idx += 1;
                        } else {
                            row_result.push(Value::Null);
                        }
                    }
                    SelectColumn::All => {
                        row_result.extend(row.values.iter().map(|v| self.value_to_json(v)));
                    }
                    SelectColumn::ScalarSubquery { .. } => row_result.push(Value::Null),
                }
            }
            row_result
        };

        if has_match_functions
            && columns.len() == left_column_names.len()
            && select.joins.is_empty()
            && window_values.is_none()
        {
            let score = select
                .columns
                .iter()
                .find_map(|c| {
                    if let SelectColumn::MatchFunction { column, query, .. } = c {
                        Some(Self::lookup_match_score(
                            match_score_caches,
                            column,
                            query,
                            Self::fulltext_row_key(row, left_schema),
                        ))
                    } else {
                        None
                    }
                })
                .unwrap_or(0.0);
            result.push(Value::Number(
                serde_json::Number::from_f64(score).unwrap_or(serde_json::Number::from(0)),
            ));
        }

        result
    }

    fn json_to_relational_value(&self, value: &Value) -> stalkdb_relational::Value {
        match value {
            Value::Null => stalkdb_relational::Value::Null,
            Value::Bool(b) => stalkdb_relational::Value::Boolean(*b),
            Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    if i >= i32::MIN as i64 && i <= i32::MAX as i64 {
                        stalkdb_relational::Value::Int32(i as i32)
                    } else {
                        stalkdb_relational::Value::Int64(i)
                    }
                } else if let Some(f) = n.as_f64() {
                    stalkdb_relational::Value::Float64(f)
                } else {
                    stalkdb_relational::Value::Null
                }
            }
            Value::String(s) => stalkdb_relational::Value::String(s.clone()),
            other => stalkdb_relational::Value::String(other.to_string()),
        }
    }

    /// Оценить WHERE условие для KV_TABLE строки
    fn evaluate_kv_condition(&self, condition: &stalkdb_relational::Condition, row: &[Value], columns: &[String]) -> bool {
        match condition {
            stalkdb_relational::Condition::Equals { column, value } => {
                self.compare_kv_values(column, value, row, columns, |a, b| a == b)
            }
            stalkdb_relational::Condition::NotEquals { column, value } => {
                !self.compare_kv_values(column, value, row, columns, |a, b| a == b)
            }
            stalkdb_relational::Condition::GreaterThan { column, value } => {
                self.compare_kv_values(column, value, row, columns, |a, b| {
                    self.compare_values(a, b) == std::cmp::Ordering::Greater
                })
            }
            stalkdb_relational::Condition::LessThan { column, value } => {
                self.compare_kv_values(column, value, row, columns, |a, b| {
                    self.compare_values(a, b) == std::cmp::Ordering::Less
                })
            }
            stalkdb_relational::Condition::GreaterOrEqual { column, value } => {
                self.compare_kv_values(column, value, row, columns, |a, b| {
                    matches!(self.compare_values(a, b), std::cmp::Ordering::Greater | std::cmp::Ordering::Equal)
                })
            }
            stalkdb_relational::Condition::LessOrEqual { column, value } => {
                self.compare_kv_values(column, value, row, columns, |a, b| {
                    matches!(self.compare_values(a, b), std::cmp::Ordering::Less | std::cmp::Ordering::Equal)
                })
            }
            stalkdb_relational::Condition::Like { column, pattern } => {
                if let Some(pos) = Self::column_position(columns, column) {
                    if let Some(Value::String(s)) = row.get(pos) {
                        return self.match_like(s, pattern);
                    }
                }
                false
            }
            stalkdb_relational::Condition::In { column, values } => {
                if let Some(pos) = Self::column_position(columns, column) {
                    if let Some(row_value) = row.get(pos) {
                        let sql_value = self.value_to_sql_value(row_value);
                        return values.iter().any(|v| v == &sql_value);
                    }
                }
                false
            }
            stalkdb_relational::Condition::ColumnEquals { left, right } => {
                let left_pos = Self::column_position(columns, left);
                let right_pos = Self::column_position(columns, right);
                match (left_pos, right_pos) {
                    (Some(li), Some(ri)) => row.get(li) == row.get(ri),
                    _ => false,
                }
            }
            stalkdb_relational::Condition::Subquery { .. } => false,
            stalkdb_relational::Condition::FullTextMatch { .. } => false,
            stalkdb_relational::Condition::Not(cond) => {
                !self.evaluate_kv_condition(cond, row, columns)
            }
            stalkdb_relational::Condition::And(left, right) => {
                self.evaluate_kv_condition(left, row, columns) && 
                self.evaluate_kv_condition(right, row, columns)
            }
            stalkdb_relational::Condition::Or(left, right) => {
                self.evaluate_kv_condition(left, row, columns) || 
                self.evaluate_kv_condition(right, row, columns)
            }
        }
    }
    
    /// Сравнить значения для KV_TABLE
    fn compare_kv_values<F>(&self, column: &str, value: &stalkdb_relational::Value, row: &[Value], columns: &[String], cmp: F) -> bool
    where
        F: Fn(&Value, &Value) -> bool,
    {
        if let Some(pos) = Self::column_position(columns, column) {
            if let Some(row_value) = row.get(pos) {
                // Конвертируем SQL Value в JSON Value для сравнения
                let value_json = self.value_to_json(value);
                return cmp(row_value, &value_json);
            }
        }
        false
    }
    
    /// Сравнить два значения
    fn compare_values(&self, a: &Value, b: &Value) -> std::cmp::Ordering {
        match (a, b) {
            (Value::String(a_str), Value::String(b_str)) => a_str.cmp(b_str),
            (Value::Number(a_num), Value::Number(b_num)) => {
                let a_f64 = a_num.as_f64().unwrap_or(0.0);
                let b_f64 = b_num.as_f64().unwrap_or(0.0);
                a_f64.partial_cmp(&b_f64).unwrap_or(std::cmp::Ordering::Equal)
            }
            _ => std::cmp::Ordering::Equal,
        }
    }
    
    /// Оптимизировать доступ к Key-Value таблице на основе WHERE условий
    fn optimize_kv_access(&self, kv_table: &Arc<stalkdb_keyvalue::KeyValueTable>, condition: &stalkdb_relational::Condition) -> Option<Vec<(String, stalkdb_keyvalue::KeyValue)>> {
        // Извлекаем условия на ключ из WHERE
        if let Some(key_condition) = self.extract_key_condition(condition) {
            match key_condition {
                KeyCondition::Equals(key) => {
                    // Точное совпадение ключа - используем get()
                    if let Ok(Some(value)) = kv_table.get(&key) {
                        return Some(vec![(key, value)]);
                    }
                    return Some(vec![]);
                }
                KeyCondition::Range { min, max, min_inclusive, max_inclusive } => {
                    // Диапазон ключей - используем range() и затем get() для каждого ключа
                    let start = if min.is_empty() { None } else { Some(min.as_str()) };
                    let end = if max.is_empty() { None } else { Some(max.as_str()) };
                    
                    if let Ok(keys) = kv_table.range(start, end) {
                        let mut pairs = Vec::new();
                        for key in keys {
                            if let Ok(Some(value)) = kv_table.get(&key) {
                                // Применяем границы диапазона
                                let above_min = min.is_empty()
                                    || if min_inclusive {
                                        key.as_str() >= min.as_str()
                                    } else {
                                        key.as_str() > min.as_str()
                                    };
                                let below_max = max.is_empty()
                                    || if max_inclusive {
                                        key.as_str() <= max.as_str()
                                    } else {
                                        key.as_str() < max.as_str()
                                    };
                                if above_min && below_max {
                                    pairs.push((key, value));
                                }
                            }
                        }
                        return Some(pairs);
                    }
                }
                KeyCondition::Prefix(prefix) => {
                    // Префикс ключа - используем get_all() с фильтрацией по префиксу
                    if let Ok(pairs) = kv_table.get_all() {
                        let filtered: Vec<_> = pairs.into_iter()
                            .filter(|(k, _)| k.starts_with(&prefix))
                            .collect();
                        return Some(filtered);
                    }
                }
                KeyCondition::Multiple(_) => {
                    // Несколько условий - используем get_all() и фильтруем в памяти
                    // Это менее оптимально, но поддерживает сложные условия
                }
            }
        }
        None
    }
    
    /// Извлечь условие на ключ из WHERE условия
    #[allow(clippy::only_used_in_recursion)]
    fn extract_key_condition(&self, condition: &stalkdb_relational::Condition) -> Option<KeyCondition> {
        match condition {
            stalkdb_relational::Condition::Equals { column, value } if column == "key" => {
                if let stalkdb_relational::Value::String(key) = value {
                    Some(KeyCondition::Equals(key.clone()))
                } else {
                    None
                }
            }
            stalkdb_relational::Condition::GreaterThan { column, value } if column == "key" => {
                if let stalkdb_relational::Value::String(key) = value {
                    Some(KeyCondition::Range { 
                        min: key.clone(), 
                        max: String::new(), 
                        min_inclusive: false, 
                        max_inclusive: false 
                    })
                } else {
                    None
                }
            }
            stalkdb_relational::Condition::LessThan { column, value } if column == "key" => {
                if let stalkdb_relational::Value::String(key) = value {
                    Some(KeyCondition::Range { 
                        min: String::new(), 
                        max: key.clone(), 
                        min_inclusive: false, 
                        max_inclusive: false 
                    })
                } else {
                    None
                }
            }
            stalkdb_relational::Condition::GreaterOrEqual { column, value } if column == "key" => {
                if let stalkdb_relational::Value::String(key) = value {
                    Some(KeyCondition::Range { 
                        min: key.clone(), 
                        max: String::new(), 
                        min_inclusive: true, 
                        max_inclusive: false 
                    })
                } else {
                    None
                }
            }
            stalkdb_relational::Condition::LessOrEqual { column, value } if column == "key" => {
                if let stalkdb_relational::Value::String(key) = value {
                    Some(KeyCondition::Range { 
                        min: String::new(), 
                        max: key.clone(), 
                        min_inclusive: false, 
                        max_inclusive: true 
                    })
                } else {
                    None
                }
            }
            stalkdb_relational::Condition::Like { column, pattern } if column == "key" => {
                // LIKE 'prefix%' можно оптимизировать как префикс
                if pattern.ends_with('%') && !pattern.contains('_') {
                    let prefix = pattern.trim_end_matches('%');
                    Some(KeyCondition::Prefix(prefix.to_string()))
                } else {
                    None
                }
            }
            stalkdb_relational::Condition::And(left, right) => {
                // Для AND пытаемся объединить условия диапазона
                let left_cond = self.extract_key_condition(left);
                let right_cond = self.extract_key_condition(right);
                
                match (left_cond, right_cond) {
                    (Some(KeyCondition::Range { min: min1, max: max1, min_inclusive: min_inc1, max_inclusive: max_inc1 }), 
                     Some(KeyCondition::Range { min: min2, max: max2, min_inclusive: min_inc2, max_inclusive: max_inc2 })) => {
                        // Объединяем диапазоны
                        let min = if min1.is_empty() { min2.clone() } 
                                  else if min2.is_empty() { min1.clone() }
                                  else { min1.max(min2.clone()) };
                        let max = if max1.is_empty() { max2.clone() }
                                  else if max2.is_empty() { max1.clone() }
                                  else { max1.min(max2.clone()) };
                        Some(KeyCondition::Range {
                            min,
                            max,
                            min_inclusive: min_inc1 || min_inc2,
                            max_inclusive: max_inc1 || max_inc2,
                        })
                    }
                    (Some(l), None) => Some(l),
                    (None, Some(r)) => Some(r),
                    (None, None) => None,
                    _ => None, // Не поддерживаем другие комбинации
                }
            }
            _ => None,
        }
    }

    /// Проверить соответствие строки паттерну LIKE
    fn match_like(&self, text: &str, pattern: &str) -> bool {
        // Простая реализация LIKE с поддержкой % и _
        let pattern = pattern.replace("%", ".*").replace("_", ".");
        let regex = regex::Regex::new(&format!("^{}$", pattern));
        match regex {
            Ok(re) => re.is_match(text),
            Err(_) => text.contains(pattern.trim_matches('*').trim_matches('.').trim_matches('%')),
        }
    }
    
    /// Проверить, является ли запрос комбинированным (использует несколько моделей)
    fn is_combined_query(&self, sql_stmt: &SqlStatement) -> bool {
        match sql_stmt {
            SqlStatement::Select(select) => {
                // Проверяем, есть ли MATCH функции в SELECT
                let has_match = select.columns.iter().any(|c| matches!(c, SelectColumn::MatchFunction { .. }));
                // Проверяем, есть ли KV_TABLE в FROM
                let has_kv_table = matches!(select.from, FromClause::KeyValueTable { .. });
                has_match || has_kv_table
            }
            _ => false,
        }
    }

    /// Конвертировать JSON Value в SQL Value
    fn value_to_sql_value(&self, value: &Value) -> stalkdb_relational::Value {
        match value {
            Value::Null => stalkdb_relational::Value::Null,
            Value::Bool(b) => stalkdb_relational::Value::Boolean(*b),
            Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    if i >= i32::MIN as i64 && i <= i32::MAX as i64 {
                        stalkdb_relational::Value::Int32(i as i32)
                    } else {
                        stalkdb_relational::Value::Int64(i)
                    }
                } else if let Some(f) = n.as_f64() {
                    stalkdb_relational::Value::Float64(f)
                } else {
                    stalkdb_relational::Value::Null
                }
            }
            Value::String(s) => stalkdb_relational::Value::String(s.clone()),
            Value::Array(_) => stalkdb_relational::Value::Null,
            Value::Object(_) => stalkdb_relational::Value::Null,
        }
    }

    #[allow(clippy::only_used_in_recursion)]
    fn keyvalue_to_json(&self, kv: &KeyValue) -> Value {
        match kv {
            KeyValue::Null => Value::Null,
            KeyValue::Int(v) => Value::Number((*v as i64).into()),
            KeyValue::Int64(v) => Value::Number((*v).into()),
            KeyValue::Float(v) => {
                Value::Number(serde_json::Number::from_f64(*v).unwrap_or(serde_json::Number::from(0)))
            }
            KeyValue::String(v) => Value::String(v.clone()),
            KeyValue::Blob(v) => Value::String(general_purpose::STANDARD.encode(v)),
            KeyValue::List(v) => {
                Value::Array(v.iter().map(|item| self.keyvalue_to_json(item)).collect())
            }
            KeyValue::Map(v) => {
                Value::Object(v.iter().map(|(k, v)| {
                    (k.clone(), self.keyvalue_to_json(v))
                }).collect())
            }
        }
    }
}

// Удаляем Default, так как теперь требуется RestApiState

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_detect_query_type() {
        use crate::rest::RestApiState;
        let state = RestApiState::new();
        let router = QueryRouter::new(state);
        
        assert_eq!(
            router.detect_query_type("SELECT * FROM users").await,
            QueryType::Relational
        );
        
        assert_eq!(
            router.detect_query_type("GET key1").await,
            QueryType::KeyValue
        );
        
        assert_eq!(
            router.detect_query_type("MATCH('keyword')").await,
            QueryType::FullText
        );
    }

    #[tokio::test]
    async fn test_cache() {
        use crate::rest::RestApiState;
        let state = RestApiState::new();
        let router = QueryRouter::new(state).with_cache_size(10).with_cache_ttl(60);
        
        // Первый вызов - кэш пуст
        let query = "SELECT * FROM users";
        let _ = router.detect_query_type(query).await;
        
        // Второй вызов - из кэша
        let stats = router.get_cache_stats().await;
        assert_eq!(stats.valid_entries, 1);
        
        // Очистка кэша
        router.clear_cache().await;
        let stats = router.get_cache_stats().await;
        assert_eq!(stats.total_entries, 0);
    }
}

