//! Сортировка для реляционного движка

use crate::row::{Row, Value};
use crate::error::{Result, RelationalError};
use std::cmp::Ordering;

/// Направление сортировки
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDirection {
    Ascending,
    Descending,
}

/// Правило сортировки для колонки
#[derive(Debug, Clone)]
pub struct SortRule {
    pub column: String,
    pub direction: SortDirection,
}

/// Множественные правила сортировки
#[derive(Debug, Clone)]
pub struct SortOrder {
    pub rules: Vec<SortRule>,
}

impl SortOrder {
    pub fn new() -> Self {
        Self {
            rules: Vec::new(),
        }
    }

    pub fn with_rule(mut self, column: String, direction: SortDirection) -> Self {
        self.rules.push(SortRule { column, direction });
        self
    }

    pub fn add_rule(&mut self, column: String, direction: SortDirection) {
        self.rules.push(SortRule { column, direction });
    }
}

impl Default for SortOrder {
    fn default() -> Self {
        Self::new()
    }
}

/// Отсортировать строки
pub fn sort_rows(
    rows: &mut [Row],
    sort_order: &SortOrder,
    column_indices: &HashMap<String, usize>,
) -> Result<()> {
    if sort_order.rules.is_empty() {
        return Ok(()); // Нет правил сортировки
    }

    rows.sort_by(|a, b| {
        compare_rows(a, b, sort_order, column_indices)
            .unwrap_or(Ordering::Equal)
    });

    Ok(())
}

/// Сравнить две строки по правилам сортировки
fn compare_rows(
    left: &Row,
    right: &Row,
    sort_order: &SortOrder,
    column_indices: &HashMap<String, usize>,
) -> Result<Ordering> {
    for rule in &sort_order.rules {
        let column_idx = column_indices.get(&rule.column)
            .ok_or_else(|| RelationalError::ColumnNotFound(rule.column.clone()))?;

        let left_value = left.values.get(*column_idx)
            .ok_or_else(|| RelationalError::InvalidOperation(
                format!("Column index {} out of bounds", column_idx)
            ))?;

        let right_value = right.values.get(*column_idx)
            .ok_or_else(|| RelationalError::InvalidOperation(
                format!("Column index {} out of bounds", column_idx)
            ))?;

        let ordering = compare_values(left_value, right_value)?;

        match ordering {
            Ordering::Equal => continue, // Переходим к следующему правилу
            Ordering::Less => {
                return Ok(match rule.direction {
                    SortDirection::Ascending => Ordering::Less,
                    SortDirection::Descending => Ordering::Greater,
                });
            }
            Ordering::Greater => {
                return Ok(match rule.direction {
                    SortDirection::Ascending => Ordering::Greater,
                    SortDirection::Descending => Ordering::Less,
                });
            }
        }
    }

    Ok(Ordering::Equal)
}

/// Сравнить два значения
fn compare_values(left: &Value, right: &Value) -> Result<Ordering> {
    use Value::*;

    // NULL всегда идёт последним
    match (left, right) {
        (Null, Null) => Ok(Ordering::Equal),
        (Null, _) => Ok(Ordering::Greater),
        (_, Null) => Ok(Ordering::Less),
        
        (Int32(l), Int32(r)) => Ok(l.cmp(r)),
        (Int64(l), Int64(r)) => Ok(l.cmp(r)),
        (Float32(l), Float32(r)) => {
            l.partial_cmp(r).ok_or_else(|| RelationalError::InvalidOperation(
                "Cannot compare NaN values".to_string()
            ))
        }
        (Float64(l), Float64(r)) => {
            l.partial_cmp(r).ok_or_else(|| RelationalError::InvalidOperation(
                "Cannot compare NaN values".to_string()
            ))
        }
        (String(l), String(r)) => Ok(l.cmp(r)),
        (Boolean(l), Boolean(r)) => Ok(l.cmp(r)),
        (Date(l), Date(r)) => Ok(l.cmp(r)),
        (Time(l), Time(r)) => Ok(l.cmp(r)),
        (DateTime(l), DateTime(r)) => Ok(l.cmp(r)),
        
        // Приведение типов для числовых значений
        (Int32(l), Int64(r)) => Ok((*l as i64).cmp(r)),
        (Int64(l), Int32(r)) => Ok(l.cmp(&(*r as i64))),
        (Int32(l), Float32(r)) => Ok((*l as f32).partial_cmp(r).unwrap_or(Ordering::Equal)),
        (Int32(l), Float64(r)) => Ok((*l as f64).partial_cmp(r).unwrap_or(Ordering::Equal)),
        (Int64(l), Float32(r)) => Ok((*l as f32).partial_cmp(r).unwrap_or(Ordering::Equal)),
        (Int64(l), Float64(r)) => Ok((*l as f64).partial_cmp(r).unwrap_or(Ordering::Equal)),
        (Float32(l), Int32(r)) => Ok(l.partial_cmp(&(*r as f32)).unwrap_or(Ordering::Equal)),
        (Float32(l), Int64(r)) => Ok(l.partial_cmp(&(*r as f32)).unwrap_or(Ordering::Equal)),
        (Float64(l), Int32(r)) => Ok(l.partial_cmp(&(*r as f64)).unwrap_or(Ordering::Equal)),
        (Float64(l), Int64(r)) => Ok(l.partial_cmp(&(*r as f64)).unwrap_or(Ordering::Equal)),
        (Float32(l), Float64(r)) => Ok((*l as f64).partial_cmp(r).unwrap_or(Ordering::Equal)),
        (Float64(l), Float32(r)) => Ok(l.partial_cmp(&(*r as f64)).unwrap_or(Ordering::Equal)),
        
        _ => Err(RelationalError::InvalidOperation(
            format!("Cannot compare {} and {}", 
                left.type_name(), 
                right.type_name())
        )),
    }
}

/// Внешняя сортировка для больших объёмов данных
/// Использует merge sort для сортировки по частям
pub fn external_sort(
    rows: &mut [Row],
    sort_order: &SortOrder,
    column_indices: &HashMap<String, usize>,
    chunk_size: usize,
) -> Result<()> {
    if rows.len() <= chunk_size {
        // Если данные помещаются в память, используем обычную сортировку
        return sort_rows(rows, sort_order, column_indices);
    }

    // Разбиваем на чанки и сортируем каждый
    let mut chunks: Vec<Vec<Row>> = Vec::new();
    
    for chunk in rows.chunks_mut(chunk_size) {
        let mut chunk_vec = chunk.to_vec();
        sort_rows(&mut chunk_vec, sort_order, column_indices)?;
        chunks.push(chunk_vec);
    }

    // Сливаем отсортированные чанки
    merge_sorted_chunks(&mut chunks, sort_order, column_indices)?;
    
    // Копируем результат обратно
    let mut idx = 0;
    for chunk in chunks {
        for row in chunk {
            if idx < rows.len() {
                rows[idx] = row;
                idx += 1;
            }
        }
    }

    Ok(())
}

/// Слить отсортированные чанки
fn merge_sorted_chunks(
    chunks: &mut Vec<Vec<Row>>,
    sort_order: &SortOrder,
    column_indices: &HashMap<String, usize>,
) -> Result<()> {
    while chunks.len() > 1 {
        let mut merged: Vec<Vec<Row>> = Vec::new();
        
        for pair in chunks.chunks(2) {
            if pair.len() == 2 {
                let merged_chunk = merge_two_chunks(&pair[0], &pair[1], sort_order, column_indices)?;
                merged.push(merged_chunk);
            } else {
                merged.push(pair[0].clone());
            }
        }
        
        *chunks = merged;
    }

    Ok(())
}

/// Слить два отсортированных чанка
fn merge_two_chunks(
    left: &[Row],
    right: &[Row],
    sort_order: &SortOrder,
    column_indices: &HashMap<String, usize>,
) -> Result<Vec<Row>> {
    let mut result = Vec::with_capacity(left.len() + right.len());
    let mut left_idx = 0;
    let mut right_idx = 0;

    while left_idx < left.len() && right_idx < right.len() {
        let ordering = compare_rows(&left[left_idx], &right[right_idx], sort_order, column_indices)?;
        
        match ordering {
            Ordering::Less | Ordering::Equal => {
                result.push(left[left_idx].clone());
                left_idx += 1;
            }
            Ordering::Greater => {
                result.push(right[right_idx].clone());
                right_idx += 1;
            }
        }
    }

    // Добавляем оставшиеся элементы
    while left_idx < left.len() {
        result.push(left[left_idx].clone());
        left_idx += 1;
    }

    while right_idx < right.len() {
        result.push(right[right_idx].clone());
        right_idx += 1;
    }

    Ok(result)
}

use std::collections::HashMap;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::row::Value;

    fn create_test_rows() -> Vec<Row> {
        vec![
            Row::new(3, vec![Value::Int32(3), Value::String("Charlie".to_string())]),
            Row::new(1, vec![Value::Int32(1), Value::String("Alice".to_string())]),
            Row::new(2, vec![Value::Int32(2), Value::String("Bob".to_string())]),
        ]
    }

    #[test]
    fn test_sort_ascending() {
        let mut rows = create_test_rows();
        let mut sort_order = SortOrder::new();
        sort_order.add_rule("col0".to_string(), SortDirection::Ascending);
        
        let mut column_indices = HashMap::new();
        column_indices.insert("col0".to_string(), 0);
        
        sort_rows(&mut rows, &sort_order, &column_indices).unwrap();
        
        assert_eq!(rows[0].values[0], Value::Int32(1));
        assert_eq!(rows[1].values[0], Value::Int32(2));
        assert_eq!(rows[2].values[0], Value::Int32(3));
    }

    #[test]
    fn test_sort_descending() {
        let mut rows = create_test_rows();
        let mut sort_order = SortOrder::new();
        sort_order.add_rule("col0".to_string(), SortDirection::Descending);
        
        let mut column_indices = HashMap::new();
        column_indices.insert("col0".to_string(), 0);
        
        sort_rows(&mut rows, &sort_order, &column_indices).unwrap();
        
        assert_eq!(rows[0].values[0], Value::Int32(3));
        assert_eq!(rows[1].values[0], Value::Int32(2));
        assert_eq!(rows[2].values[0], Value::Int32(1));
    }

    #[test]
    fn test_sort_multiple_columns() {
        let mut rows = vec![
            Row::new(1, vec![Value::Int32(1), Value::String("Bob".to_string())]),
            Row::new(2, vec![Value::Int32(1), Value::String("Alice".to_string())]),
            Row::new(3, vec![Value::Int32(2), Value::String("Charlie".to_string())]),
        ];
        
        let mut sort_order = SortOrder::new();
        sort_order.add_rule("col0".to_string(), SortDirection::Ascending);
        sort_order.add_rule("col1".to_string(), SortDirection::Ascending);
        
        let mut column_indices = HashMap::new();
        column_indices.insert("col0".to_string(), 0);
        column_indices.insert("col1".to_string(), 1);
        
        sort_rows(&mut rows, &sort_order, &column_indices).unwrap();
        
        assert_eq!(rows[0].values[1], Value::String("Alice".to_string()));
        assert_eq!(rows[1].values[1], Value::String("Bob".to_string()));
    }

    #[test]
    fn test_sort_with_null() {
        let mut rows = vec![
            Row::new(2, vec![Value::Int32(2)]),
            Row::new(1, vec![Value::Null]),
            Row::new(3, vec![Value::Int32(1)]),
        ];
        
        let mut sort_order = SortOrder::new();
        sort_order.add_rule("col0".to_string(), SortDirection::Ascending);
        
        let mut column_indices = HashMap::new();
        column_indices.insert("col0".to_string(), 0);
        
        sort_rows(&mut rows, &sort_order, &column_indices).unwrap();
        
        // NULL должен быть последним
        assert_eq!(rows[0].values[0], Value::Int32(1));
        assert_eq!(rows[1].values[0], Value::Int32(2));
        assert_eq!(rows[2].values[0], Value::Null);
    }
}

