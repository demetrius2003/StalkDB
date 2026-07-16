//! Оконные функции для реляционного движка

use crate::row::{Row, Value};
use crate::error::{Result, RelationalError};
use std::cmp::Ordering;

/// Оконная функция
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WindowFunction {
    RowNumber,
    Rank,
    DenseRank,
    Sum,
    Avg,
    Count,
    Min,
    Max,
}

/// Оконная функция с параметрами
#[derive(Debug, Clone)]
pub struct WindowFunctionCall {
    pub function: WindowFunction,
    pub column: Option<String>,
    pub partition_by: Vec<String>,
    pub order_by: Vec<OrderByColumn>,
}

/// Колонка для ORDER BY в окне
#[derive(Debug, Clone)]
pub struct OrderByColumn {
    pub column: String,
    pub ascending: bool,
}

/// Результат применения оконной функции
#[derive(Debug, Clone)]
pub struct WindowResult {
    pub rows: Vec<RowWithWindow>,
}

/// Строка с результатами оконных функций
#[derive(Debug, Clone)]
pub struct RowWithWindow {
    pub row: Row,
    pub window_values: Vec<Value>,
}

/// Применить оконные функции к строкам
pub fn apply_window_functions(
    rows: Vec<Row>,
    functions: Vec<WindowFunctionCall>,
    column_names: &[String],
) -> Result<WindowResult> {
    if functions.is_empty() {
        return Ok(WindowResult {
            rows: rows.into_iter()
                .map(|row| RowWithWindow {
                    row,
                    window_values: vec![],
                })
                .collect(),
        });
    }

    // Группируем строки по PARTITION BY
    let partitions = partition_rows(&rows, &functions[0].partition_by, column_names)?;
    
    // Применяем функции к каждой партиции
    let mut result_rows = Vec::new();
    for partition in partitions {
        let partition_result = apply_functions_to_partition(
            partition,
            &functions,
            column_names,
        )?;
        result_rows.extend(partition_result);
    }
    
    Ok(WindowResult {
        rows: result_rows,
    })
}

/// Разделить строки на партиции
fn partition_rows(
    rows: &[Row],
    partition_by: &[String],
    column_names: &[String],
) -> Result<Vec<Vec<Row>>> {
    if partition_by.is_empty() {
        // Нет партиций - все строки в одной партиции
        return Ok(vec![rows.to_vec()]);
    }
    
    use std::collections::HashMap;
    let mut partitions: HashMap<Vec<Value>, Vec<Row>> = HashMap::new();
    
    for row in rows {
        let partition_key: Vec<Value> = partition_by
            .iter()
            .map(|col| {
                let idx = column_names.iter()
                    .position(|n| n == col)
                    .ok_or_else(|| RelationalError::Query(
                        format!("Column {} not found", col)
                    ))?;
                Ok(row.values.get(idx)
                    .cloned()
                    .unwrap_or(Value::Null))
            })
            .collect::<Result<Vec<Value>>>()?;
        
        partitions.entry(partition_key)
            .or_default()
            .push(row.clone());
    }
    
    Ok(partitions.into_values().collect())
}

/// Применить функции к партиции
fn apply_functions_to_partition(
    mut partition: Vec<Row>,
    functions: &[WindowFunctionCall],
    column_names: &[String],
) -> Result<Vec<RowWithWindow>> {
    // Сортируем партицию по ORDER BY
    if !functions.is_empty() && !functions[0].order_by.is_empty() {
        partition.sort_by(|a, b| {
            compare_rows_by_order_by(a, b, &functions[0].order_by, column_names)
        });
    }
    
    // Применяем каждую функцию
    let mut window_values_vec: Vec<Vec<Value>> = vec![vec![]; partition.len()];
    
    for function in functions {
        let values = apply_single_function(&partition, function, column_names)?;
        for (i, value) in values.into_iter().enumerate() {
            window_values_vec[i].push(value);
        }
    }
    
    // Объединяем строки с результатами оконных функций
    Ok(partition.into_iter()
        .enumerate()
        .map(|(i, row)| RowWithWindow {
            row,
            window_values: window_values_vec[i].clone(),
        })
        .collect())
}

/// Применить одну оконную функцию
fn apply_single_function(
    partition: &[Row],
    function: &WindowFunctionCall,
    column_names: &[String],
) -> Result<Vec<Value>> {
    match function.function {
        WindowFunction::RowNumber => {
            Ok((1..=partition.len() as i64)
                .map(Value::Int64)
                .collect())
        }
        WindowFunction::Rank => {
            apply_rank_function(partition, &function.order_by, column_names, false)
        }
        WindowFunction::DenseRank => {
            apply_rank_function(partition, &function.order_by, column_names, true)
        }
        WindowFunction::Sum => {
            apply_aggregate_window(partition, function, column_names, |acc, v| {
                match (acc.clone(), v) {
                    (Some(Value::Int64(a)), Value::Int64(b)) => Some(Value::Int64(a + b)),
                    (Some(Value::Float64(a)), Value::Float64(b)) => Some(Value::Float64(a + b)),
                    (Some(Value::Int64(a)), Value::Float64(b)) => Some(Value::Float64(a as f64 + b)),
                    (Some(Value::Float64(a)), Value::Int64(b)) => Some(Value::Float64(a + *b as f64)),
                    (None, v) => Some(v.clone()),
                    _ => acc,
                }
            })
        }
        WindowFunction::Avg => {
            apply_aggregate_window(partition, function, column_names, |acc, v| {
                match (acc.clone(), v) {
                    (Some(Value::Float64(a)), Value::Float64(b)) => Some(Value::Float64(a + b)),
                    (Some(Value::Int64(a)), Value::Int64(b)) => Some(Value::Float64(a as f64 + *b as f64)),
                    (None, v) => match v {
                        Value::Int64(n) => Some(Value::Float64(*n as f64)),
                        Value::Float64(n) => Some(Value::Float64(*n)),
                        _ => None,
                    },
                    _ => acc,
                }
            })
            .map(|sums| {
                sums.into_iter()
                    .map(|sum| {
                        match sum {
                            Value::Float64(s) => Value::Float64(s / partition.len() as f64),
                            _ => Value::Null,
                        }
                    })
                    .collect()
            })
        }
        WindowFunction::Count => {
            apply_aggregate_window(partition, function, column_names, |acc, v| {
                match (acc.clone(), v) {
                    (Some(Value::Int64(a)), _) if v != &Value::Null => Some(Value::Int64(a + 1)),
                    (None, _) if v != &Value::Null => Some(Value::Int64(1)),
                    _ => acc,
                }
            })
        }
        WindowFunction::Min => {
            apply_aggregate_window(partition, function, column_names, |acc, v| {
                match (acc.clone(), v) {
                    (Some(a), b) if compare_values(&a, b).unwrap_or(Ordering::Equal) == Ordering::Greater => Some(b.clone()),
                    (None, b) => Some(b.clone()),
                    _ => acc,
                }
            })
        }
        WindowFunction::Max => {
            apply_aggregate_window(partition, function, column_names, |acc, v| {
                match (acc.clone(), v) {
                    (Some(a), b) if compare_values(&a, b).unwrap_or(Ordering::Equal) == Ordering::Less => Some(b.clone()),
                    (None, b) => Some(b.clone()),
                    _ => acc,
                }
            })
        }
    }
}

/// Применить функцию ранжирования
fn apply_rank_function(
    partition: &[Row],
    order_by: &[OrderByColumn],
    column_names: &[String],
    dense: bool,
) -> Result<Vec<Value>> {
    if partition.is_empty() {
        return Ok(vec![]);
    }
    
    let mut ranks = vec![1i64; partition.len()];
    let mut current_rank = 1i64;
    
    for i in 1..partition.len() {
        let prev_row = &partition[i - 1];
        let curr_row = &partition[i];
        
        // Сравниваем строки по ORDER BY
        let cmp = compare_rows_by_order_by(prev_row, curr_row, order_by, column_names);
        
        if cmp != Ordering::Equal {
            if dense {
                current_rank += 1;
            } else {
                current_rank = i as i64 + 1;
            }
        }
        
        ranks[i] = current_rank;
    }
    
    Ok(ranks.into_iter().map(Value::Int64).collect())
}

/// Применить агрегатную оконную функцию
fn apply_aggregate_window<F>(
    partition: &[Row],
    function: &WindowFunctionCall,
    column_names: &[String],
    mut accumulator: F,
) -> Result<Vec<Value>>
where
    F: FnMut(Option<Value>, &Value) -> Option<Value>,
{
    let column = function.column.as_ref()
        .ok_or_else(|| RelationalError::Query(
            "Aggregate window function requires a column".to_string()
        ))?;
    
    let col_idx = column_names.iter()
        .position(|n| n == column)
        .ok_or_else(|| RelationalError::Query(
            format!("Column {} not found", column)
        ))?;
    
    // Вычисляем накопительные значения
    let mut result = Vec::new();
    let mut acc = None;
    
    for row in partition {
        let value = row.values.get(col_idx)
            .unwrap_or(&Value::Null);
        acc = accumulator(acc, value);
        result.push(acc.clone().unwrap_or(Value::Null));
    }
    
    Ok(result)
}

/// Сравнить строки по ORDER BY
fn compare_rows_by_order_by(
    a: &Row,
    b: &Row,
    order_by: &[OrderByColumn],
    column_names: &[String],
) -> Ordering {
    for order_col in order_by {
        let col_idx = match column_names.iter().position(|n| n == &order_col.column) {
            Some(idx) => idx,
            None => return Ordering::Equal,
        };
        
        let a_val = a.values.get(col_idx).unwrap_or(&Value::Null);
        let b_val = b.values.get(col_idx).unwrap_or(&Value::Null);
        
        let cmp = compare_values(a_val, b_val).unwrap_or(Ordering::Equal);
        
        if cmp != Ordering::Equal {
            return if order_col.ascending {
                cmp
            } else {
                cmp.reverse()
            };
        }
    }
    
    Ordering::Equal
}

/// Сравнить два значения
fn compare_values(a: &Value, b: &Value) -> Result<Ordering> {
    use crate::row::Value;
    
    match (a, b) {
        (Value::Int32(a), Value::Int32(b)) => Ok(a.cmp(b)),
        (Value::Int64(a), Value::Int64(b)) => Ok(a.cmp(b)),
        (Value::Float64(a), Value::Float64(b)) => {
            Ok(a.partial_cmp(b).unwrap_or(Ordering::Equal))
        }
        (Value::String(a), Value::String(b)) => Ok(a.cmp(b)),
        (Value::Null, Value::Null) => Ok(Ordering::Equal),
        (Value::Null, _) => Ok(Ordering::Less),
        (_, Value::Null) => Ok(Ordering::Greater),
        _ => Err(RelationalError::Query(
            format!("Cannot compare {:?} with {:?}", a, b)
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::row::{Row, Value};

    #[test]
    fn test_row_number() {
        let rows = vec![
            Row::new(1, vec![Value::Int32(1)]),
            Row::new(2, vec![Value::Int32(2)]),
            Row::new(3, vec![Value::Int32(3)]),
        ];
        
        let function = WindowFunctionCall {
            function: WindowFunction::RowNumber,
            column: None,
            partition_by: vec![],
            order_by: vec![],
        };
        
        let result = apply_window_functions(rows, vec![function], &["id".to_string()]).unwrap();
        
        assert_eq!(result.rows.len(), 3);
        assert_eq!(result.rows[0].window_values[0], Value::Int64(1));
        assert_eq!(result.rows[1].window_values[0], Value::Int64(2));
        assert_eq!(result.rows[2].window_values[0], Value::Int64(3));
    }

    #[test]
    fn test_rank() {
        let rows = vec![
            Row::new(1, vec![Value::Int32(10)]),
            Row::new(2, vec![Value::Int32(20)]),
            Row::new(3, vec![Value::Int32(20)]),
            Row::new(4, vec![Value::Int32(30)]),
        ];
        
        let function = WindowFunctionCall {
            function: WindowFunction::Rank,
            column: None,
            partition_by: vec![],
            order_by: vec![OrderByColumn {
                column: "value".to_string(),
                ascending: true,
            }],
        };
        
        let result = apply_window_functions(rows, vec![function], &["value".to_string()]).unwrap();
        
        assert_eq!(result.rows.len(), 4);
        assert_eq!(result.rows[0].window_values[0], Value::Int64(1));
        assert_eq!(result.rows[1].window_values[0], Value::Int64(2));
        assert_eq!(result.rows[2].window_values[0], Value::Int64(2));
        assert_eq!(result.rows[3].window_values[0], Value::Int64(4));
    }

    #[test]
    fn test_dense_rank() {
        let rows = vec![
            Row::new(1, vec![Value::Int32(10)]),
            Row::new(2, vec![Value::Int32(20)]),
            Row::new(3, vec![Value::Int32(20)]),
            Row::new(4, vec![Value::Int32(30)]),
        ];
        
        let function = WindowFunctionCall {
            function: WindowFunction::DenseRank,
            column: None,
            partition_by: vec![],
            order_by: vec![OrderByColumn {
                column: "value".to_string(),
                ascending: true,
            }],
        };
        
        let result = apply_window_functions(rows, vec![function], &["value".to_string()]).unwrap();
        
        assert_eq!(result.rows.len(), 4);
        assert_eq!(result.rows[0].window_values[0], Value::Int64(1));
        assert_eq!(result.rows[1].window_values[0], Value::Int64(2));
        assert_eq!(result.rows[2].window_values[0], Value::Int64(2));
        assert_eq!(result.rows[3].window_values[0], Value::Int64(3));
    }
}

