//! JOIN операции для реляционного движка

use crate::table::Table;
use crate::row::{Row, RowId, Value};
use crate::error::{Result, RelationalError};
use std::collections::HashMap;

/// Тип JOIN операции
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinType {
    Inner,
    Left,
    Right,
    FullOuter,
}

/// Условие JOIN
#[derive(Debug, Clone)]
pub struct JoinCondition {
    pub left_column: String,
    pub right_column: String,
    pub operator: JoinOperator,
}

/// Оператор для JOIN условия
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinOperator {
    Equals,
    NotEquals,
    GreaterThan,
    LessThan,
    GreaterThanOrEqual,
    LessThanOrEqual,
}

/// Результат JOIN операции
#[derive(Debug, Clone)]
pub struct JoinResult {
    pub rows: Vec<JoinedRow>,
}

/// Объединённая строка из двух таблиц
#[derive(Debug, Clone)]
pub struct JoinedRow {
    pub left_row: Row,
    pub right_row: Option<Row>,
    pub left_row_id: RowId,
    pub right_row_id: Option<RowId>,
}

impl JoinResult {
    pub fn new() -> Self {
        Self {
            rows: Vec::new(),
        }
    }

    pub fn len(&self) -> usize {
        self.rows.len()
    }

    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }
}

impl Default for JoinResult {
    fn default() -> Self {
        Self::new()
    }
}

/// Выполнить JOIN между двумя таблицами
pub fn join_tables(
    left_table: &Table,
    right_table: &Table,
    join_type: JoinType,
    condition: &JoinCondition,
) -> Result<JoinResult> {
    match join_type {
        JoinType::Inner => inner_join(left_table, right_table, condition),
        JoinType::Left => left_join(left_table, right_table, condition),
        JoinType::Right => right_join(left_table, right_table, condition),
        JoinType::FullOuter => full_outer_join(left_table, right_table, condition),
    }
}

/// Порог размера таблицы для использования Hash Join вместо Nested Loop
const HASH_JOIN_THRESHOLD: usize = 100;

/// INNER JOIN - только совпадающие строки
fn inner_join(
    left_table: &Table,
    right_table: &Table,
    condition: &JoinCondition,
) -> Result<JoinResult> {
    // Выбираем алгоритм на основе оператора и размера таблиц
    let left_rows = left_table.get_all()?;
    let right_rows = right_table.get_all()?;
    
    // Используем Hash Join для Equals оператора, если таблицы достаточно большие
    if condition.operator == JoinOperator::Equals 
        && (left_rows.len() > HASH_JOIN_THRESHOLD || right_rows.len() > HASH_JOIN_THRESHOLD) {
        return hash_join_inner(left_table, right_table, condition);
    }
    
    // Иначе используем Nested Loop Join
    nested_loop_inner_join(left_table, right_table, condition)
}

/// Nested Loop INNER JOIN - базовый алгоритм
fn nested_loop_inner_join(
    left_table: &Table,
    right_table: &Table,
    condition: &JoinCondition,
) -> Result<JoinResult> {
    let mut result = JoinResult::new();
    
    // Получаем все строки из обеих таблиц
    let left_rows = left_table.get_all()?;
    let right_rows = right_table.get_all()?;
    
    // Находим индексы колонок
    let left_col_idx = left_table.schema()
        .columns
        .iter()
        .position(|c| c.name == condition.left_column)
        .ok_or_else(|| RelationalError::ColumnNotFound(condition.left_column.clone()))?;
    
    let right_col_idx = right_table.schema()
        .columns
        .iter()
        .position(|c| c.name == condition.right_column)
        .ok_or_else(|| RelationalError::ColumnNotFound(condition.right_column.clone()))?;
    
    // Выполняем JOIN
    for (left_row_id, left_row) in left_rows.iter().enumerate() {
        let left_value = &left_row.values[left_col_idx];
        
        for (right_row_id, right_row) in right_rows.iter().enumerate() {
            let right_value = &right_row.values[right_col_idx];
            
            if matches_condition(left_value, right_value, condition.operator) {
                result.rows.push(JoinedRow {
                    left_row: left_row.clone(),
                    right_row: Some(right_row.clone()),
                    left_row_id: left_row_id as u64,
                    right_row_id: Some(right_row_id as u64),
                });
            }
        }
    }
    
    Ok(result)
}

/// Hash Join для INNER JOIN - оптимизированный алгоритм для больших таблиц
fn hash_join_inner(
    left_table: &Table,
    right_table: &Table,
    condition: &JoinCondition,
) -> Result<JoinResult> {
    let mut result = JoinResult::new();
    
    // Получаем все строки из обеих таблиц
    let left_rows = left_table.get_all()?;
    let right_rows = right_table.get_all()?;
    
    // Находим индексы колонок
    let left_col_idx = left_table.schema()
        .columns
        .iter()
        .position(|c| c.name == condition.left_column)
        .ok_or_else(|| RelationalError::ColumnNotFound(condition.left_column.clone()))?;
    
    let right_col_idx = right_table.schema()
        .columns
        .iter()
        .position(|c| c.name == condition.right_column)
        .ok_or_else(|| RelationalError::ColumnNotFound(condition.right_column.clone()))?;
    
    // Выбираем меньшую таблицу для построения хэш-таблицы (build phase)
    // Обычно лучше строить хэш-таблицу для меньшей таблицы
    let use_right_for_build = right_rows.len() <= left_rows.len();
    
    let (build_col_idx, probe_col_idx, build_rows, probe_rows) = 
        if use_right_for_build {
            // Строим хэш-таблицу для правой таблицы
            (right_col_idx, left_col_idx, &right_rows, &left_rows)
        } else {
            // Строим хэш-таблицу для левой таблицы
            (left_col_idx, right_col_idx, &left_rows, &right_rows)
        };
    
    // Build phase: строим хэш-таблицу из меньшей таблицы
    let mut hash_table: HashMap<Value, Vec<(usize, &Row)>> = HashMap::new();
    for (build_row_id, build_row) in build_rows.iter().enumerate() {
        let build_value = &build_row.values[build_col_idx];
        // Пропускаем NULL значения (они не могут совпадать в Equals join)
        if !matches!(build_value, Value::Null) {
            hash_table.entry(build_value.clone())
                .or_default()
                .push((build_row_id, build_row));
        }
    }
    
    // Probe phase: проверяем каждую строку из большей таблицы
    for (probe_row_id, probe_row) in probe_rows.iter().enumerate() {
        let probe_value = &probe_row.values[probe_col_idx];
        
        // Пропускаем NULL значения
        if matches!(probe_value, Value::Null) {
            continue;
        }
        
        // Ищем совпадения в хэш-таблице
        if let Some(matched_rows) = hash_table.get(probe_value) {
            for (build_row_id, build_row) in matched_rows {
                // Создаем JoinedRow с правильным порядком left/right
                if use_right_for_build {
                    // Хэш-таблица построена для правой таблицы
                    result.rows.push(JoinedRow {
                        left_row: probe_row.clone(),
                        right_row: Some((*build_row).clone()),
                        left_row_id: probe_row_id as u64,
                        right_row_id: Some(*build_row_id as u64),
                    });
                } else {
                    // Хэш-таблица построена для левой таблицы
                    result.rows.push(JoinedRow {
                        left_row: (*build_row).clone(),
                        right_row: Some(probe_row.clone()),
                        left_row_id: *build_row_id as u64,
                        right_row_id: Some(probe_row_id as u64),
                    });
                }
            }
        }
    }
    
    Ok(result)
}

/// LEFT JOIN - все строки из левой таблицы + совпадающие из правой
fn left_join(
    left_table: &Table,
    right_table: &Table,
    condition: &JoinCondition,
) -> Result<JoinResult> {
    // Выбираем алгоритм на основе оператора и размера таблиц
    let left_rows = left_table.get_all()?;
    let right_rows = right_table.get_all()?;
    
    // Используем Hash Join для Equals оператора, если таблицы достаточно большие
    if condition.operator == JoinOperator::Equals 
        && (left_rows.len() > HASH_JOIN_THRESHOLD || right_rows.len() > HASH_JOIN_THRESHOLD) {
        return hash_join_left(left_table, right_table, condition);
    }
    
    // Иначе используем Nested Loop Join
    nested_loop_left_join(left_table, right_table, condition)
}

/// Nested Loop LEFT JOIN - базовый алгоритм
fn nested_loop_left_join(
    left_table: &Table,
    right_table: &Table,
    condition: &JoinCondition,
) -> Result<JoinResult> {
    let mut result = JoinResult::new();
    
    let left_rows = left_table.get_all()?;
    let right_rows = right_table.get_all()?;
    
    let left_col_idx = left_table.schema()
        .columns
        .iter()
        .position(|c| c.name == condition.left_column)
        .ok_or_else(|| RelationalError::ColumnNotFound(condition.left_column.clone()))?;
    
    let right_col_idx = right_table.schema()
        .columns
        .iter()
        .position(|c| c.name == condition.right_column)
        .ok_or_else(|| RelationalError::ColumnNotFound(condition.right_column.clone()))?;
    
    // Для каждой строки из левой таблицы
    for (left_row_id, left_row) in left_rows.iter().enumerate() {
        let left_value = &left_row.values[left_col_idx];
        let mut matched = false;
        
        // Ищем совпадения в правой таблице
        for (right_row_id, right_row) in right_rows.iter().enumerate() {
            let right_value = &right_row.values[right_col_idx];
            
            if matches_condition(left_value, right_value, condition.operator) {
                result.rows.push(JoinedRow {
                    left_row: left_row.clone(),
                    right_row: Some(right_row.clone()),
                    left_row_id: left_row_id as u64,
                    right_row_id: Some(right_row_id as u64),
                });
                matched = true;
            }
        }
        
        // Если не найдено совпадений, добавляем строку с NULL справа
        if !matched {
            result.rows.push(JoinedRow {
                left_row: left_row.clone(),
                right_row: None,
                left_row_id: left_row_id as u64,
                right_row_id: None,
            });
        }
    }
    
    Ok(result)
}

/// Hash Join для LEFT JOIN - оптимизированный алгоритм для больших таблиц
fn hash_join_left(
    left_table: &Table,
    right_table: &Table,
    condition: &JoinCondition,
) -> Result<JoinResult> {
    let mut result = JoinResult::new();
    
    let left_rows = left_table.get_all()?;
    let right_rows = right_table.get_all()?;
    
    let left_col_idx = left_table.schema()
        .columns
        .iter()
        .position(|c| c.name == condition.left_column)
        .ok_or_else(|| RelationalError::ColumnNotFound(condition.left_column.clone()))?;
    
    let right_col_idx = right_table.schema()
        .columns
        .iter()
        .position(|c| c.name == condition.right_column)
        .ok_or_else(|| RelationalError::ColumnNotFound(condition.right_column.clone()))?;
    
    // Build phase: строим хэш-таблицу из правой таблицы
    let mut hash_table: HashMap<Value, Vec<(usize, &Row)>> = HashMap::new();
    for (right_row_id, right_row) in right_rows.iter().enumerate() {
        let right_value = &right_row.values[right_col_idx];
        // Пропускаем NULL значения
        if !matches!(right_value, Value::Null) {
            hash_table.entry(right_value.clone())
                .or_default()
                .push((right_row_id, right_row));
        }
    }
    
    // Probe phase: проверяем каждую строку из левой таблицы
    for (left_row_id, left_row) in left_rows.iter().enumerate() {
        let left_value = &left_row.values[left_col_idx];
        let mut matched = false;
        
        // Пропускаем NULL значения
        if !matches!(left_value, Value::Null) {
            // Ищем совпадения в хэш-таблице
            if let Some(matched_rows) = hash_table.get(left_value) {
                for (right_row_id, right_row) in matched_rows {
                    result.rows.push(JoinedRow {
                        left_row: left_row.clone(),
                        right_row: Some((*right_row).clone()),
                        left_row_id: left_row_id as u64,
                        right_row_id: Some(*right_row_id as u64),
                    });
                    matched = true;
                }
            }
        }
        
        // Если не найдено совпадений, добавляем строку с NULL справа
        if !matched {
            result.rows.push(JoinedRow {
                left_row: left_row.clone(),
                right_row: None,
                left_row_id: left_row_id as u64,
                right_row_id: None,
            });
        }
    }
    
    Ok(result)
}

/// RIGHT JOIN - все строки из правой таблицы + совпадающие из левой
fn right_join(
    left_table: &Table,
    right_table: &Table,
    condition: &JoinCondition,
) -> Result<JoinResult> {
    // RIGHT JOIN = обращённый LEFT JOIN
    let mut result = left_join(right_table, left_table, &JoinCondition {
        left_column: condition.right_column.clone(),
        right_column: condition.left_column.clone(),
        operator: condition.operator,
    })?;
    
    // Меняем местами left и right
    for row in &mut result.rows {
        let temp_row = row.right_row.take();
        let temp_left = std::mem::replace(&mut row.left_row, temp_row.unwrap_or_else(|| Row::new(0, vec![])));
        row.right_row = Some(temp_left);
        // Меняем местами ID
        let temp_id = row.left_row_id;
        if let Some(right_id) = row.right_row_id {
            row.left_row_id = right_id;
            row.right_row_id = Some(temp_id);
        }
    }
    
    Ok(result)
}

/// FULL OUTER JOIN - все строки из обеих таблиц
fn full_outer_join(
    left_table: &Table,
    right_table: &Table,
    condition: &JoinCondition,
) -> Result<JoinResult> {
    let mut result = JoinResult::new();
    
    // Начинаем с LEFT JOIN
    let left_join_result = left_join(left_table, right_table, condition)?;
    result.rows.extend(left_join_result.rows);
    
    // Добавляем строки из правой таблицы, которых нет в результате
    let right_rows = right_table.get_all()?;
    let right_col_idx = right_table.schema()
        .columns
        .iter()
        .position(|c| c.name == condition.right_column)
        .ok_or_else(|| RelationalError::ColumnNotFound(condition.right_column.clone()))?;
    
    let left_rows = left_table.get_all()?;
    let left_col_idx = left_table.schema()
        .columns
        .iter()
        .position(|c| c.name == condition.left_column)
        .ok_or_else(|| RelationalError::ColumnNotFound(condition.left_column.clone()))?;
    
    // Проверяем, какие строки из правой таблицы уже есть в результате
    for (right_row_id, right_row) in right_rows.iter().enumerate() {
        let right_value = &right_row.values[right_col_idx];
        let mut found = false;
        
        // Проверяем, есть ли эта строка в результате
        for joined_row in &result.rows {
            if let Some(ref existing_right_row) = joined_row.right_row {
                if existing_right_row.values[right_col_idx] == *right_value {
                    found = true;
                    break;
                }
            }
        }
        
        // Если не найдено, проверяем совпадения с левой таблицей
        if !found {
            let mut matched = false;
            for left_row in &left_rows {
                let left_value = &left_row.values[left_col_idx];
                if matches_condition(left_value, right_value, condition.operator) {
                    matched = true;
                    break;
                }
            }
            
            // Если не совпадает ни с одной строкой из левой таблицы, добавляем
            if !matched {
                result.rows.push(JoinedRow {
                    left_row: Row::new(0, vec![]), // Пустая строка слева
                    right_row: Some(right_row.clone()),
                    left_row_id: 0,
                    right_row_id: Some(right_row_id as u64),
                });
            }
        }
    }
    
    Ok(result)
}

/// Проверка условия JOIN
fn matches_condition(
    left_value: &crate::row::Value,
    right_value: &crate::row::Value,
    operator: JoinOperator,
) -> bool {
    match operator {
        JoinOperator::Equals => left_value == right_value,
        JoinOperator::NotEquals => left_value != right_value,
        JoinOperator::GreaterThan => {
            compare_values(left_value, right_value).map(|ord| ord.is_gt()).unwrap_or(false)
        }
        JoinOperator::LessThan => {
            compare_values(left_value, right_value).map(|ord| ord.is_lt()).unwrap_or(false)
        }
        JoinOperator::GreaterThanOrEqual => {
            compare_values(left_value, right_value).map(|ord| !ord.is_lt()).unwrap_or(false)
        }
        JoinOperator::LessThanOrEqual => {
            compare_values(left_value, right_value).map(|ord| !ord.is_gt()).unwrap_or(false)
        }
    }
}

/// Сравнение значений для JOIN
fn compare_values(
    left: &crate::row::Value,
    right: &crate::row::Value,
) -> Option<std::cmp::Ordering> {
    use crate::row::Value;
    
    match (left, right) {
        (Value::Int32(l), Value::Int32(r)) => Some(l.cmp(r)),
        (Value::Int64(l), Value::Int64(r)) => Some(l.cmp(r)),
        (Value::Float32(l), Value::Float32(r)) => l.partial_cmp(r),
        (Value::Float64(l), Value::Float64(r)) => l.partial_cmp(r),
        (Value::String(l), Value::String(r)) => Some(l.cmp(r)),
        (Value::Boolean(l), Value::Boolean(r)) => Some(l.cmp(r)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::table::{Table, TableSchema};
    use crate::column::{Column, DataType};
    use crate::row::Value;

    fn create_test_tables() -> (Table, Table) {
        let left_schema = TableSchema::new(
            "left_table".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("name".to_string(), DataType::String(Some(50))),
            ],
        );
        
        let right_schema = TableSchema::new(
            "right_table".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("value".to_string(), DataType::String(Some(50))),
            ],
        );
        
        let left_table = Table::new(left_schema);
        let right_table = Table::new(right_schema);
        
        // Добавляем тестовые данные
        left_table.insert(vec![Value::Int32(1), Value::String("Alice".to_string())]).unwrap();
        left_table.insert(vec![Value::Int32(2), Value::String("Bob".to_string())]).unwrap();
        left_table.insert(vec![Value::Int32(3), Value::String("Charlie".to_string())]).unwrap();
        
        right_table.insert(vec![Value::Int32(1), Value::String("Value1".to_string())]).unwrap();
        right_table.insert(vec![Value::Int32(2), Value::String("Value2".to_string())]).unwrap();
        right_table.insert(vec![Value::Int32(4), Value::String("Value4".to_string())]).unwrap();
        
        (left_table, right_table)
    }

    #[test]
    fn test_inner_join() {
        let (left_table, right_table) = create_test_tables();
        
        let condition = JoinCondition {
            left_column: "id".to_string(),
            right_column: "id".to_string(),
            operator: JoinOperator::Equals,
        };
        
        let result = inner_join(&left_table, &right_table, &condition).unwrap();
        
        // Должно быть 2 совпадения (id=1 и id=2)
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn test_left_join() {
        let (left_table, right_table) = create_test_tables();
        
        let condition = JoinCondition {
            left_column: "id".to_string(),
            right_column: "id".to_string(),
            operator: JoinOperator::Equals,
        };
        
        let result = left_join(&left_table, &right_table, &condition).unwrap();
        
        // Должно быть 3 строки (все из левой таблицы)
        assert_eq!(result.len(), 3);
        
        // Проверяем, что есть строка с NULL справа (id=3)
        let has_null = result.rows.iter().any(|r| r.right_row.is_none());
        assert!(has_null);
    }

    #[test]
    fn test_right_join() {
        let (left_table, right_table) = create_test_tables();
        
        let condition = JoinCondition {
            left_column: "id".to_string(),
            right_column: "id".to_string(),
            operator: JoinOperator::Equals,
        };
        
        let result = right_join(&left_table, &right_table, &condition).unwrap();
        
        // Должно быть 3 строки (все из правой таблицы)
        assert_eq!(result.len(), 3);
    }

    fn create_large_test_tables() -> (Table, Table) {
        let left_schema = TableSchema::new(
            "left_table".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("name".to_string(), DataType::String(Some(50))),
            ],
        );
        
        let right_schema = TableSchema::new(
            "right_table".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("value".to_string(), DataType::String(Some(50))),
            ],
        );
        
        let left_table = Table::new(left_schema);
        let right_table = Table::new(right_schema);
        
        // Добавляем больше данных для тестирования Hash Join (> HASH_JOIN_THRESHOLD)
        for i in 1..=150 {
            left_table.insert(vec![
                Value::Int32(i),
                Value::String(format!("Name{}", i))
            ]).unwrap();
        }
        
        // Добавляем данные в правую таблицу (пересекающиеся ID)
        for i in 1..=120 {
            right_table.insert(vec![
                Value::Int32(i),
                Value::String(format!("Value{}", i))
            ]).unwrap();
        }
        
        (left_table, right_table)
    }

    #[test]
    fn test_hash_join_inner() {
        let (left_table, right_table) = create_large_test_tables();
        
        let condition = JoinCondition {
            left_column: "id".to_string(),
            right_column: "id".to_string(),
            operator: JoinOperator::Equals,
        };
        
        let result = inner_join(&left_table, &right_table, &condition).unwrap();
        
        // Должно быть 120 совпадений (ID от 1 до 120 присутствуют в обеих таблицах)
        assert_eq!(result.len(), 120);
        
        // Проверяем, что результаты корректны
        for joined_row in &result.rows {
            assert!(joined_row.right_row.is_some());
            let left_id = match &joined_row.left_row.values[0] {
                Value::Int32(id) => *id,
                _ => panic!("Expected Int32"),
            };
            let right_id = match &joined_row.right_row.as_ref().unwrap().values[0] {
                Value::Int32(id) => *id,
                _ => panic!("Expected Int32"),
            };
            assert_eq!(left_id, right_id);
        }
    }

    #[test]
    fn test_hash_join_left() {
        let (left_table, right_table) = create_large_test_tables();
        
        let condition = JoinCondition {
            left_column: "id".to_string(),
            right_column: "id".to_string(),
            operator: JoinOperator::Equals,
        };
        
        let result = left_join(&left_table, &right_table, &condition).unwrap();
        
        // Должно быть 150 строк (все из левой таблицы)
        assert_eq!(result.len(), 150);
        
        // Проверяем, что есть строки с NULL справа (ID > 120)
        let has_null = result.rows.iter().any(|r| r.right_row.is_none());
        assert!(has_null);
        
        // Проверяем, что строки с совпадениями имеют правильные данные
        for joined_row in &result.rows {
            if let Some(ref right_row) = joined_row.right_row {
                let left_id = match &joined_row.left_row.values[0] {
                    Value::Int32(id) => *id,
                    _ => panic!("Expected Int32"),
                };
                let right_id = match &right_row.values[0] {
                    Value::Int32(id) => *id,
                    _ => panic!("Expected Int32"),
                };
                assert_eq!(left_id, right_id);
            }
        }
    }

    #[test]
    fn test_nested_loop_for_non_equals() {
        // Неравенства должны использовать nested loop даже для больших таблиц
        let (left_table, right_table) = create_large_test_tables();
        
        let condition = JoinCondition {
            left_column: "id".to_string(),
            right_column: "id".to_string(),
            operator: JoinOperator::GreaterThan,
        };
        
        let result = inner_join(&left_table, &right_table, &condition).unwrap();
        
        // Проверяем, что результаты есть (хотя бы некоторые)
        // Точное количество зависит от данных, но должно быть больше 0
        assert!(!result.is_empty());
    }
}

