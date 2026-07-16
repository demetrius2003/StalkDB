//! Операции над множествами для реляционного движка

use crate::row::Row;
use crate::error::{Result, RelationalError};
use std::collections::HashSet;

/// Тип операции над множествами
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SetOperation {
    Union,
    Intersect,
    Except,
}

/// Результат операции над множествами
#[derive(Debug, Clone)]
pub struct SetOperationResult {
    pub rows: Vec<Row>,
}

impl SetOperationResult {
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

impl Default for SetOperationResult {
    fn default() -> Self {
        Self::new()
    }
}

/// Выполнить операцию над множествами
pub fn set_operation(
    left: &[Row],
    right: &[Row],
    operation: SetOperation,
) -> Result<SetOperationResult> {
    // Проверяем, что схемы совместимы
    if !left.is_empty()
        && !right.is_empty()
        && left[0].values.len() != right[0].values.len()
    {
        return Err(RelationalError::InvalidOperation(
            "Set operations require tables with the same number of columns".to_string()
        ));
    }

    match operation {
        SetOperation::Union => union(left, right),
        SetOperation::Intersect => intersect(left, right),
        SetOperation::Except => except(left, right),
    }
}

/// UNION - объединение множеств (все уникальные строки из обоих наборов)
fn union(left: &[Row], right: &[Row]) -> Result<SetOperationResult> {
    let mut result = SetOperationResult::new();
    let mut seen = HashSet::new();

    // Добавляем строки из левого набора
    for row in left {
        let row_hash = hash_row(row)?;
        if seen.insert(row_hash) {
            result.rows.push(row.clone());
        }
    }

    // Добавляем строки из правого набора
    for row in right {
        let row_hash = hash_row(row)?;
        if seen.insert(row_hash) {
            result.rows.push(row.clone());
        }
    }

    Ok(result)
}

/// INTERSECT - пересечение множеств (только общие строки)
fn intersect(left: &[Row], right: &[Row]) -> Result<SetOperationResult> {
    let mut result = SetOperationResult::new();
    
    // Создаём хеш-таблицу для правого набора
    let mut right_set = HashSet::new();
    for row in right {
        let row_hash = hash_row(row)?;
        right_set.insert(row_hash);
    }

    // Проверяем строки из левого набора
    let mut seen = HashSet::new();
    for row in left {
        let row_hash = hash_row(row)?;
        
        // Если строка есть в правом наборе и ещё не добавлена
        if right_set.contains(&row_hash) && seen.insert(row_hash) {
            result.rows.push(row.clone());
        }
    }

    Ok(result)
}

/// EXCEPT (MINUS) - разность множеств (строки из левого набора, которых нет в правом)
fn except(left: &[Row], right: &[Row]) -> Result<SetOperationResult> {
    let mut result = SetOperationResult::new();
    
    // Создаём хеш-таблицу для правого набора
    let mut right_set = HashSet::new();
    for row in right {
        let row_hash = hash_row(row)?;
        right_set.insert(row_hash);
    }

    // Добавляем строки из левого набора, которых нет в правом
    let mut seen = HashSet::new();
    for row in left {
        let row_hash = hash_row(row)?;
        
        // Если строка не в правом наборе и ещё не добавлена
        if !right_set.contains(&row_hash) && seen.insert(row_hash) {
            result.rows.push(row.clone());
        }
    }

    Ok(result)
}

/// Хешировать строку для сравнения
fn hash_row(row: &Row) -> Result<u64> {
    use std::hash::{Hash, Hasher};
    use std::collections::hash_map::DefaultHasher;
    
    let mut hasher = DefaultHasher::new();
    
    // Используем встроенную реализацию Hash для Value
    for value in &row.values {
        value.hash(&mut hasher);
    }
    
    Ok(hasher.finish())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::row::Value;

    fn create_test_rows() -> (Vec<Row>, Vec<Row>) {
        let left = vec![
            Row::new(1, vec![Value::Int32(1), Value::String("Alice".to_string())]),
            Row::new(2, vec![Value::Int32(2), Value::String("Bob".to_string())]),
            Row::new(3, vec![Value::Int32(3), Value::String("Charlie".to_string())]),
        ];
        
        let right = vec![
            Row::new(2, vec![Value::Int32(2), Value::String("Bob".to_string())]),
            Row::new(3, vec![Value::Int32(3), Value::String("Charlie".to_string())]),
            Row::new(4, vec![Value::Int32(4), Value::String("David".to_string())]),
        ];
        
        (left, right)
    }

    #[test]
    fn test_union() {
        let (left, right) = create_test_rows();
        
        let result = union(&left, &right).unwrap();
        
        // UNION должен содержать все уникальные строки: 1, 2, 3, 4
        assert_eq!(result.len(), 4);
    }

    #[test]
    fn test_intersect() {
        let (left, right) = create_test_rows();
        
        let result = intersect(&left, &right).unwrap();
        
        // INTERSECT должен содержать только общие строки: 2, 3
        assert_eq!(result.len(), 2);
    }

    #[test]
    fn test_except() {
        let (left, right) = create_test_rows();
        
        let result = except(&left, &right).unwrap();
        
        // EXCEPT должен содержать строки из left, которых нет в right: 1
        assert_eq!(result.len(), 1);
        assert_eq!(result.rows[0].values[0], Value::Int32(1));
    }

    #[test]
    fn test_union_with_duplicates() {
        let left = vec![
            Row::new(1, vec![Value::Int32(1)]),
            Row::new(2, vec![Value::Int32(2)]),
            Row::new(3, vec![Value::Int32(1)]), // Дубликат
        ];
        
        let right = vec![
            Row::new(4, vec![Value::Int32(2)]), // Дубликат
            Row::new(5, vec![Value::Int32(3)]),
        ];
        
        let result = union(&left, &right).unwrap();
        
        // UNION должен удалить дубликаты: 1, 2, 3
        assert_eq!(result.len(), 3);
    }

    #[test]
    fn test_set_operation_incompatible_schemas() {
        let left = vec![
            Row::new(1, vec![Value::Int32(1)]),
        ];
        
        let right = vec![
            Row::new(2, vec![Value::Int32(2), Value::String("test".to_string())]),
        ];
        
        let result = set_operation(&left, &right, SetOperation::Union);
        
        assert!(result.is_err());
    }
}

