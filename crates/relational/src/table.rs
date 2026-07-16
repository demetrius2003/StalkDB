//! Таблицы для реляционного движка

use crate::column::{Column, DataType};
use crate::row::{Row, RowId, Value};
use crate::error::{Result, RelationalError};
use crate::index::{IndexManager, TableIndex};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

/// Тип условия для использования индекса
#[derive(Debug, Clone)]
enum IndexConditionType {
    Equals,
    Range { min: Option<Value>, max: Option<Value> },
    In,
}

/// Схема таблицы
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableSchema {
    pub name: String,
    pub columns: Vec<Column>,
    pub primary_key: Option<Vec<String>>,
}

impl TableSchema {
    pub fn new(name: String, columns: Vec<Column>) -> Self {
        Self {
            name,
            columns,
            primary_key: None,
        }
    }

    pub fn with_primary_key(mut self, primary_key: Vec<String>) -> Self {
        self.primary_key = Some(primary_key);
        self
    }

    /// Найти индекс столбца по имени
    pub fn find_column_index(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|c| c.name == name)
    }

    /// Получить столбец по имени
    pub fn get_column(&self, name: &str) -> Option<&Column> {
        self.columns.iter().find(|c| c.name == name)
    }
}

/// Таблица
pub struct Table {
    pub schema: TableSchema,
    pub rows: Arc<RwLock<Vec<Row>>>,
    pub next_row_id: Arc<std::sync::atomic::AtomicU64>,
    /// Индекс для быстрого доступа по row_id (HashMap<row_id, index_in_vec>)
    row_id_index: Arc<RwLock<HashMap<RowId, usize>>>,
    /// Менеджер индексов для оптимизации поиска
    index_manager: Arc<RwLock<IndexManager>>,
}

impl Table {
    pub fn new(schema: TableSchema) -> Self {
        Self {
            schema,
            rows: Arc::new(RwLock::new(Vec::new())),
            next_row_id: Arc::new(std::sync::atomic::AtomicU64::new(1)),
            row_id_index: Arc::new(RwLock::new(HashMap::new())),
            index_manager: Arc::new(RwLock::new(IndexManager::new())),
        }
    }
    
    /// Получить схему таблицы
    pub fn schema(&self) -> &TableSchema {
        &self.schema
    }

    /// Получить менеджер индексов (для тестирования и бенчмарков)
    pub fn index_manager(&self) -> &Arc<RwLock<IndexManager>> {
        &self.index_manager
    }

    /// Вставить строку
    pub fn insert(&self, values: Vec<Value>) -> Result<RowId> {
        // Валидация количества значений
        if values.len() != self.schema.columns.len() {
            return Err(RelationalError::Query(
                format!(
                    "Expected {} values, got {}",
                    self.schema.columns.len(),
                    values.len()
                )
            ));
        }

        // Валидация типов и значений
        for (value, column) in values.iter().zip(self.schema.columns.iter()) {
            // Проверка NULL
            if matches!(value, Value::Null) && !column.nullable {
                return Err(RelationalError::ConstraintViolation(
                    format!("Column '{}' cannot be NULL", column.name)
                ));
            }

            // Проверка типа (упрощённая)
            if !matches!(value, Value::Null)
                && !Self::is_type_compatible(value, &column.data_type)
            {
                return Err(RelationalError::InvalidDataType(
                    format!(
                        "Column '{}' expects {:?}, got {}",
                        column.name,
                        column.data_type,
                        value.type_name()
                    )
                ));
            }
        }

        // Генерируем ID
        let row_id = self.next_row_id.fetch_add(1, std::sync::atomic::Ordering::SeqCst);

        // Создаём строку
        let row = Row::new(row_id, values);

        // Добавляем в таблицу
        let mut rows = self.rows.write()
            .map_err(|_| RelationalError::Query("Failed to acquire write lock".to_string()))?;
        let pos = rows.len(); // Позиция новой строки
        rows.push(row.clone());
        
        // Обновляем индекс для быстрого доступа по row_id
        let mut index = self.row_id_index.write()
            .map_err(|_| RelationalError::Query("Failed to acquire write lock on index".to_string()))?;
        index.insert(row_id, pos);

        // Обновляем индексы таблицы (оптимизация: один раз для всех индексов)
        let mut index_manager = self.index_manager.write()
            .map_err(|_| RelationalError::Query("Failed to acquire write lock on index manager".to_string()))?;
        index_manager.on_insert(&row, row_id)?;

        Ok(row_id)
    }

    /// Пакетная вставка строк (оптимизированная версия)
    pub fn batch_insert(&self, values_list: Vec<Vec<Value>>) -> Result<Vec<RowId>> {
        if values_list.is_empty() {
            return Ok(Vec::new());
        }

        // Валидация всех строк перед вставкой
        for values in &values_list {
            // Валидация количества значений
            if values.len() != self.schema.columns.len() {
                return Err(RelationalError::Query(
                    format!(
                        "Expected {} values, got {}",
                        self.schema.columns.len(),
                        values.len()
                    )
                ));
            }

            // Валидация типов и значений
            for (value, column) in values.iter().zip(self.schema.columns.iter()) {
                // Проверка NULL
                if matches!(value, Value::Null) && !column.nullable {
                    return Err(RelationalError::ConstraintViolation(
                        format!("Column '{}' cannot be NULL", column.name)
                    ));
                }

                // Проверка типа
                if !matches!(value, Value::Null)
                    && !Self::is_type_compatible(value, &column.data_type)
                {
                    return Err(RelationalError::InvalidDataType(
                        format!(
                            "Column '{}' expects {:?}, got {}",
                            column.name,
                            column.data_type,
                            value.type_name()
                        )
                    ));
                }
            }
        }

        // Получаем блокировку один раз для всех операций
        let mut rows = self.rows.write()
            .map_err(|_| RelationalError::Query("Failed to acquire write lock".to_string()))?;
        
        let mut index = self.row_id_index.write()
            .map_err(|_| RelationalError::Query("Failed to acquire write lock on index".to_string()))?;
        
        let mut index_manager = self.index_manager.write()
            .map_err(|_| RelationalError::Query("Failed to acquire write lock on index manager".to_string()))?;
        
        let mut row_ids = Vec::with_capacity(values_list.len());
        let mut rows_to_index = Vec::with_capacity(values_list.len());

        // Генерируем ID и создаём строки
        for values in values_list {
            let row_id = self.next_row_id.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let row = Row::new(row_id, values);
            let pos = rows.len();
            rows.push(row.clone());
            index.insert(row_id, pos);
            rows_to_index.push((row, row_id));
            row_ids.push(row_id);
        }

        // Оптимизация: обновляем все индексы пакетно
        for (row, row_id) in rows_to_index {
            index_manager.on_insert(&row, row_id)?;
        }

        Ok(row_ids)
    }

    /// Получить строку по ID
    pub fn get(&self, row_id: RowId) -> Result<Option<Row>> {
        // Оптимизация: используем индекс для быстрого доступа
        let index = self.row_id_index.read()
            .map_err(|_| RelationalError::Query("Failed to acquire read lock on index".to_string()))?;
        
        if let Some(&pos) = index.get(&row_id) {
            let rows = self.rows.read()
                .map_err(|_| RelationalError::Query("Failed to acquire read lock".to_string()))?;
            
            if let Some(row) = rows.get(pos) {
                // Проверяем, что row_id всё ещё совпадает (на случай, если индекс устарел)
                if row.id == row_id {
                    return Ok(Some(row.clone()));
                }
            }
        }
        
        // Fallback: если индекс не помог, используем линейный поиск
        // (это может произойти, если индекс не был обновлён)
        let rows = self.rows.read()
            .map_err(|_| RelationalError::Query("Failed to acquire read lock".to_string()))?;
        
        Ok(rows.iter().find(|r| r.id == row_id).cloned())
    }

    /// Обновить строку
    pub fn update(&self, row_id: RowId, values: HashMap<String, Value>) -> Result<()> {
        // Оптимизация: используем индекс для быстрого поиска
        let index = self.row_id_index.read()
            .map_err(|_| RelationalError::Query("Failed to acquire read lock on index".to_string()))?;
        
        let mut rows = self.rows.write()
            .map_err(|_| RelationalError::Query("Failed to acquire write lock".to_string()))?;
        
        // Сохраняем старую строку для обновления индексов
        let old_row = if let Some(&pos) = index.get(&row_id) {
            if pos < rows.len() && rows[pos].id == row_id {
                Some(rows[pos].clone())
            } else {
                rows.iter().find(|r| r.id == row_id).cloned()
            }
        } else {
            rows.iter().find(|r| r.id == row_id).cloned()
        };

        let old_row = old_row.ok_or_else(|| RelationalError::Query(format!("Row {} not found", row_id)))?;

        let row = if let Some(&pos) = index.get(&row_id) {
            if pos < rows.len() && rows[pos].id == row_id {
                &mut rows[pos]
            } else {
                // Индекс устарел, используем fallback
                rows.iter_mut()
                    .find(|r| r.id == row_id)
                    .ok_or_else(|| RelationalError::Query(format!("Row {} not found", row_id)))?
            }
        } else {
            // Индекс не содержит row_id, используем fallback
            rows.iter_mut()
                .find(|r| r.id == row_id)
                .ok_or_else(|| RelationalError::Query(format!("Row {} not found", row_id)))?
        };

        // Обновляем значения
        for (column_name, value) in values {
            if let Some(index) = self.schema.find_column_index(&column_name) {
                // Валидация
                let column = &self.schema.columns[index];
                if matches!(value, Value::Null) && !column.nullable {
                    return Err(RelationalError::ConstraintViolation(
                        format!("Column '{}' cannot be NULL", column.name)
                    ));
                }
                
                if !matches!(value, Value::Null) && !Self::is_type_compatible(&value, &column.data_type) {
                    return Err(RelationalError::InvalidDataType(
                        format!("Invalid type for column '{}'", column.name)
                    ));
                }
                
                row.set(index, value).map_err(RelationalError::Query)?;
            }
        }

        // Обновляем индексы таблицы
        let new_row = row.clone();
        let mut index_manager = self.index_manager.write()
            .map_err(|_| RelationalError::Query("Failed to acquire write lock on index manager".to_string()))?;
        index_manager.on_update(&old_row, &new_row, row_id)?;

        Ok(())
    }

    /// Удалить строку
    pub fn delete(&self, row_id: RowId) -> Result<bool> {
        // Оптимизация: используем индекс для быстрого поиска
        let mut index = self.row_id_index.write()
            .map_err(|_| RelationalError::Query("Failed to acquire write lock on index".to_string()))?;
        
        let mut rows = self.rows.write()
            .map_err(|_| RelationalError::Query("Failed to acquire write lock".to_string()))?;
        
        if let Some(&pos) = index.get(&row_id) {
            if pos < rows.len() && rows[pos].id == row_id {
                // Удаляем строку по индексу
                rows.remove(pos);
                index.remove(&row_id);
                
                // Обновляем индексы для всех строк после удалённой
                for (_id, idx) in index.iter_mut() {
                    if *idx > pos {
                        *idx -= 1;
                    }
                }
                
                return Ok(true);
            }
        }
        
        // Fallback: если индекс не помог, используем retain
        let mut removed = false;
        let mut removed_row: Option<Row> = None;
        rows.retain(|r| {
            if r.id == row_id {
                removed = true;
                removed_row = Some(r.clone());
                false
            } else {
                true
            }
        });
        
        if removed {
            // Перестраиваем индекс после удаления
            index.clear();
            for (pos, row) in rows.iter().enumerate() {
                index.insert(row.id, pos);
            }
            
            // Обновляем индексы таблицы
            if let Some(row) = removed_row {
                let mut index_manager = self.index_manager.write()
                    .map_err(|_| RelationalError::Query("Failed to acquire write lock on index manager".to_string()))?;
                index_manager.on_delete(&row, row_id)?;
            }
        }
        
        Ok(removed)
    }

    /// Получить все строки
    pub fn get_all(&self) -> Result<Vec<Row>> {
        let rows = self.rows.read()
            .map_err(|_| RelationalError::Query("Failed to acquire read lock".to_string()))?;
        
        Ok(rows.clone())
    }

    /// Состояние таблицы для snapshot (строки + следующий row id).
    pub fn snapshot_state(&self) -> Result<(Vec<Row>, u64)> {
        Ok((
            self.get_all()?,
            self.next_row_id
                .load(std::sync::atomic::Ordering::SeqCst),
        ))
    }

    /// Восстановить строки из snapshot (перестраивает индексы строк).
    pub fn load_snapshot_state(&self, rows: Vec<Row>, next_row_id: u64) -> Result<()> {
        let mut stored_rows = self.rows.write().map_err(|_| {
            RelationalError::Query("Failed to acquire write lock".to_string())
        })?;
        let mut row_id_index = self.row_id_index.write().map_err(|_| {
            RelationalError::Query("Failed to acquire write lock on index".to_string())
        })?;
        let mut index_manager = self.index_manager.write().map_err(|_| {
            RelationalError::Query("Failed to acquire write lock on index manager".to_string())
        })?;

        stored_rows.clear();
        row_id_index.clear();
        *index_manager = IndexManager::new();

        for (pos, row) in rows.iter().enumerate() {
            stored_rows.push(row.clone());
            row_id_index.insert(row.id, pos);
            index_manager.on_insert(row, row.id)?;
        }

        self.next_row_id
            .store(next_row_id, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }

    /// Выбрать строки с фильтром (оптимизированная версия с использованием индексов)
    pub fn select(&self, filter: Option<&crate::filter::Filter>) -> Result<Vec<Row>> {
        let rows = self.rows.read()
            .map_err(|_| RelationalError::Query("Failed to acquire read lock".to_string()))?;
        
        if let Some(filter) = filter {
            // Пытаемся использовать индекс для оптимизации поиска
            if let Some(row_ids) = self.try_use_index(filter)? {
                // Используем индекс: получаем строки по ID из индекса
                let mut result = Vec::with_capacity(row_ids.len());
                let row_id_index = self.row_id_index.read()
                    .map_err(|_| RelationalError::Query("Failed to acquire read lock on index".to_string()))?;
                
                for row_id in row_ids {
                    if let Some(&pos) = row_id_index.get(&row_id) {
                        if let Some(row) = rows.get(pos) {
                            // Дополнительная проверка фильтром (на случай, если индекс не точный)
                            if filter.matches(row)? {
                                result.push(row.clone());
                            }
                        }
                    }
                }
                Ok(result)
            } else {
                // Fallback: полное сканирование таблицы
                let mut result = Vec::new();
                for row in rows.iter() {
                    if filter.matches(row)? {
                        result.push(row.clone());
                    }
                }
                Ok(result)
            }
        } else {
            Ok(rows.clone())
        }
    }

    /// Попытаться использовать индекс для фильтра
    fn try_use_index(&self, filter: &crate::filter::Filter) -> Result<Option<Vec<RowId>>> {
        let index_manager = self.index_manager.read()
            .map_err(|_| RelationalError::Query("Failed to acquire read lock on index manager".to_string()))?;
        
        // Извлекаем простое условие из фильтра для использования индекса
        if let Some((column_name, condition_type, value)) = Self::extract_indexable_condition(&filter.condition) {
            if let Some(column_index) = self.schema.find_column_index(&column_name) {
                // Пытаемся использовать Hash индекс для точного совпадения
                for (_index_name, hash_index) in index_manager.hash_indexes.iter() {
                    if hash_index.column_index() == column_index {
                        if let Some(value) = value {
                            let row_ids = hash_index.get_row_ids(&value);
                            return Ok(Some(row_ids));
                        }
                    }
                }
                
                // Пытаемся использовать B-tree индекс для диапазонов и сравнений
                for (_index_name, btree_index) in index_manager.btree_indexes.iter() {
                    if btree_index.column_index() == column_index {
                        match condition_type {
                            IndexConditionType::Equals => {
                                if let Some(value) = value {
                                    let row_ids = btree_index.get_row_ids(&value);
                                    return Ok(Some(row_ids));
                                }
                            }
                            IndexConditionType::Range { min, max } => {
                                let row_ids = btree_index.get_row_ids_range(
                                    min.as_ref().unwrap_or(&Value::Null),
                                    max.as_ref().unwrap_or(&Value::Null)
                                );
                                return Ok(Some(row_ids));
                            }
                            IndexConditionType::In => {
                                // Для IN нужно получить все значения из условия
                                // Пока возвращаем None, чтобы использовать полное сканирование
                                return Ok(None);
                            }
                        }
                    }
                }
            }
        }
        
        Ok(None)
    }

    /// Извлечь условие, которое можно использовать с индексом
    fn extract_indexable_condition(condition: &crate::query::Condition) -> Option<(String, IndexConditionType, Option<Value>)> {
        match condition {
            crate::query::Condition::Equals { column, value } => {
                Some((column.clone(), IndexConditionType::Equals, Some(value.clone())))
            }
            crate::query::Condition::GreaterThan { column, value } => {
                Some((column.clone(), IndexConditionType::Range { min: Some(value.clone()), max: None }, None))
            }
            crate::query::Condition::LessThan { column, value } => {
                Some((column.clone(), IndexConditionType::Range { min: None, max: Some(value.clone()) }, None))
            }
            crate::query::Condition::GreaterOrEqual { column, value } => {
                Some((column.clone(), IndexConditionType::Range { min: Some(value.clone()), max: None }, None))
            }
            crate::query::Condition::LessOrEqual { column, value } => {
                Some((column.clone(), IndexConditionType::Range { min: None, max: Some(value.clone()) }, None))
            }
            crate::query::Condition::In { column, values: _ } => {
                // Для IN можно использовать индекс, но нужна специальная обработка
                Some((column.clone(), IndexConditionType::In, None))
            }
            _ => None, // Сложные условия (AND, OR, NOT) пока не поддерживаются для индексов
        }
    }

    /// Количество строк
    pub fn len(&self) -> Result<usize> {
        let rows = self.rows.read()
            .map_err(|_| RelationalError::Query("Failed to acquire read lock".to_string()))?;
        
        Ok(rows.len())
    }

    pub fn is_empty(&self) -> Result<bool> {
        Ok(self.len()? == 0)
    }

    /// Проверить совместимость типа значения с типом столбца
    fn is_type_compatible(value: &Value, data_type: &DataType) -> bool {
        matches!(
            (value, data_type),
            (Value::Int32(_), DataType::Int32)
                | (Value::Int64(_), DataType::Int64)
                | (Value::Float32(_), DataType::Float32)
                | (Value::Float64(_), DataType::Float64)
                | (Value::String(_), DataType::String(_))
                | (Value::String(_), DataType::Text)
                | (Value::Blob(_), DataType::Blob)
                | (Value::DateTime(_), DataType::DateTime)
                | (Value::Date(_), DataType::Date)
                | (Value::Time(_), DataType::Time)
                | (Value::Boolean(_), DataType::Boolean)
                | (Value::Json(_), DataType::Json)
                | (Value::Array(_), DataType::Array(_))
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_table_insert() {
        let schema = TableSchema::new(
            "users".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("name".to_string(), DataType::String(None)),
            ],
        );
        
        let table = Table::new(schema);
        let row_id = table.insert(vec![
            Value::Int32(1),
            Value::String("John".to_string()),
        ]).unwrap();
        
        assert_eq!(row_id, 1);
    }

    #[test]
    fn test_table_get() {
        let schema = TableSchema::new(
            "users".to_string(),
            vec![Column::new("id".to_string(), DataType::Int32)],
        );
        
        let table = Table::new(schema);
        let row_id = table.insert(vec![Value::Int32(42)]).unwrap();
        
        let row = table.get(row_id).unwrap().unwrap();
        assert_eq!(row.id, row_id);
    }
}

