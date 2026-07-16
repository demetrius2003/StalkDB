//! Агрегация и группировка для реляционного движка

use crate::row::{Row, Value};
use crate::error::{Result, RelationalError};
use crate::table::TableSchema;
use std::collections::HashMap;

/// Агрегатная функция
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AggregateFunction {
    Sum,
    Avg,
    Count,
    Min,
    Max,
    CountDistinct,
}

/// Группировка строк
#[derive(Debug, Clone)]
pub struct GroupBy {
    pub columns: Vec<String>,
}

/// Условие HAVING
#[derive(Debug, Clone)]
pub struct Having {
    pub condition: HavingCondition,
}

/// Условие для HAVING
#[derive(Debug, Clone)]
pub enum HavingCondition {
    Compare {
        aggregate: AggregateExpression,
        operator: ComparisonOperator,
        value: Value,
    },
    And {
        left: Box<HavingCondition>,
        right: Box<HavingCondition>,
    },
    Or {
        left: Box<HavingCondition>,
        right: Box<HavingCondition>,
    },
}

/// Агрегатное выражение
#[derive(Debug, Clone)]
pub struct AggregateExpression {
    pub function: AggregateFunction,
    pub column: String,
}

/// Оператор сравнения
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComparisonOperator {
    Equals,
    NotEquals,
    GreaterThan,
    LessThan,
    GreaterThanOrEqual,
    LessThanOrEqual,
}

/// Результат агрегации
#[derive(Debug, Clone)]
pub struct AggregateResult {
    pub groups: Vec<GroupResult>,
}

/// Результат группы
#[derive(Debug, Clone)]
pub struct GroupResult {
    pub group_values: Vec<Value>,
    pub aggregates: HashMap<String, Value>,
}

/// Выполнить агрегацию с группировкой
pub fn aggregate(
    rows: &[Row],
    schema: &TableSchema,
    group_by: Option<&GroupBy>,
    aggregates: &[AggregateExpression],
    having: Option<&Having>,
) -> Result<AggregateResult> {
    if let Some(group_by) = group_by {
        aggregate_with_grouping(rows, schema, group_by, aggregates, having)
    } else {
        aggregate_without_grouping(rows, schema, aggregates)
    }
}

/// Агрегация с группировкой
fn aggregate_with_grouping(
    rows: &[Row],
    schema: &TableSchema,
    group_by: &GroupBy,
    aggregates: &[AggregateExpression],
    having: Option<&Having>,
) -> Result<AggregateResult> {
    let group_column_indices: Vec<usize> = group_by.columns.iter()
        .map(|col_name| {
            schema.find_column_index(col_name)
                .ok_or_else(|| RelationalError::ColumnNotFound(col_name.clone()))
        })
        .collect::<Result<Vec<_>>>()?;
    
    // Группируем строки
    let mut groups: HashMap<Vec<Value>, Vec<&Row>> = HashMap::new();
    
    for row in rows {
        let group_key: Vec<Value> = group_column_indices.iter()
            .map(|&idx| row.values.get(idx).cloned().unwrap_or(Value::Null))
            .collect();
        
        groups.entry(group_key).or_default().push(row);
    }
    
    // Вычисляем агрегаты для каждой группы
    let mut group_results = Vec::new();
    
    for (group_values, group_rows) in groups {
        let mut group_aggregates = HashMap::new();
        
        for aggregate_expr in aggregates {
            let value = compute_aggregate(group_rows.as_slice(), schema, aggregate_expr)?;
            let key = format!("{}({})", function_name(aggregate_expr.function), aggregate_expr.column);
            group_aggregates.insert(key, value);
        }
        
        let group_result = GroupResult {
            group_values: group_values.clone(),
            aggregates: group_aggregates,
        };
        
        // Применяем HAVING фильтр
        if let Some(having) = having {
            if evaluate_having(&group_result, having)? {
                group_results.push(group_result);
            }
        } else {
            group_results.push(group_result);
        }
    }
    
    Ok(AggregateResult {
        groups: group_results,
    })
}

/// Агрегация без группировки
fn aggregate_without_grouping(
    rows: &[Row],
    schema: &TableSchema,
    aggregates: &[AggregateExpression],
) -> Result<AggregateResult> {
    let mut group_aggregates = HashMap::new();
    
    for aggregate_expr in aggregates {
        let row_refs: Vec<&Row> = rows.iter().collect();
        let value = compute_aggregate(&row_refs, schema, aggregate_expr)?;
        let key = format!("{}({})", function_name(aggregate_expr.function), aggregate_expr.column);
        group_aggregates.insert(key, value);
    }
    
    Ok(AggregateResult {
        groups: vec![GroupResult {
            group_values: vec![],
            aggregates: group_aggregates,
        }],
    })
}

/// Вычислить агрегатную функцию
fn compute_aggregate(
    rows: &[&Row],
    schema: &TableSchema,
    aggregate_expr: &AggregateExpression,
) -> Result<Value> {
    if aggregate_expr.column == "*" {
        return match aggregate_expr.function {
            AggregateFunction::Count => Ok(Value::Int64(rows.len() as i64)),
            _ => Err(RelationalError::InvalidOperation(
                format!("{}(*) is not supported", function_name(aggregate_expr.function)),
            )),
        };
    }

    let column_index = schema.find_column_index(&aggregate_expr.column)
        .ok_or_else(|| RelationalError::ColumnNotFound(aggregate_expr.column.clone()))?;
    
    let values: Vec<&Value> = rows.iter()
        .filter_map(|row| row.values.get(column_index))
        .collect();
    
    if values.is_empty() {
        return Ok(Value::Null);
    }
    
    match aggregate_expr.function {
        AggregateFunction::Sum => compute_sum(&values),
        AggregateFunction::Avg => compute_avg(&values),
        AggregateFunction::Count => Ok(Value::Int64(values.len() as i64)),
        AggregateFunction::CountDistinct => {
            let distinct_count = count_distinct(&values);
            Ok(Value::Int64(distinct_count as i64))
        }
        AggregateFunction::Min => compute_min(&values),
        AggregateFunction::Max => compute_max(&values),
    }
}

/// Вычислить SUM
fn compute_sum(values: &[&Value]) -> Result<Value> {
    let mut sum_int = 0i64;
    let mut sum_float = 0.0f64;
    let mut has_int = false;
    let mut has_float = false;
    
    for value in values {
        match value {
            Value::Int32(v) => {
                sum_int += *v as i64;
                has_int = true;
            }
            Value::Int64(v) => {
                sum_int += *v;
                has_int = true;
            }
            Value::Float32(v) => {
                sum_float += *v as f64;
                has_float = true;
            }
            Value::Float64(v) => {
                sum_float += *v;
                has_float = true;
            }
            Value::Null => continue,
            _ => return Err(RelationalError::InvalidOperation(
                "SUM can only be applied to numeric types".to_string()
            )),
        }
    }
    
    if has_float {
        Ok(Value::Float64(sum_float + sum_int as f64))
    } else if has_int {
        Ok(Value::Int64(sum_int))
    } else {
        Ok(Value::Null)
    }
}

/// Вычислить AVG
fn compute_avg(values: &[&Value]) -> Result<Value> {
    let sum_result = compute_sum(values)?;
    let count = values.len() as f64;
    
    match sum_result {
        Value::Int64(v) => Ok(Value::Float64(v as f64 / count)),
        Value::Float64(v) => Ok(Value::Float64(v / count)),
        _ => Ok(Value::Null),
    }
}

/// Вычислить MIN
fn compute_min(values: &[&Value]) -> Result<Value> {
    let mut min_value: Option<Value> = None;
    
    for value in values {
        if let Value::Null = value {
            continue;
        }
        
        if let Some(ref current_min) = min_value {
            if compare_values(value, current_min)?.is_lt() {
                min_value = Some((*value).clone());
            }
        } else {
            min_value = Some((*value).clone());
        }
    }
    
    Ok(min_value.unwrap_or(Value::Null))
}

/// Вычислить MAX
fn compute_max(values: &[&Value]) -> Result<Value> {
    let mut max_value: Option<Value> = None;
    
    for value in values {
        if let Value::Null = value {
            continue;
        }
        
        if let Some(ref current_max) = max_value {
            if compare_values(value, current_max)?.is_gt() {
                max_value = Some((*value).clone());
            }
        } else {
            max_value = Some((*value).clone());
        }
    }
    
    Ok(max_value.unwrap_or(Value::Null))
}

/// Подсчитать уникальные значения
fn count_distinct(values: &[&Value]) -> usize {
    use std::collections::HashSet;
    let mut seen = HashSet::new();
    
    for value in values {
        if let Value::Null = value {
            continue;
        }
        seen.insert(value);
    }
    
    seen.len()
}

/// Сравнить значения
fn compare_values(left: &Value, right: &Value) -> Result<std::cmp::Ordering> {
    match (left, right) {
        (Value::Int32(l), Value::Int32(r)) => Ok(l.cmp(r)),
        (Value::Int64(l), Value::Int64(r)) => Ok(l.cmp(r)),
        (Value::Float32(l), Value::Float32(r)) => {
            l.partial_cmp(r).ok_or_else(|| RelationalError::InvalidOperation(
                "Cannot compare NaN values".to_string()
            ))
        }
        (Value::Float64(l), Value::Float64(r)) => {
            l.partial_cmp(r).ok_or_else(|| RelationalError::InvalidOperation(
                "Cannot compare NaN values".to_string()
            ))
        }
        (Value::String(l), Value::String(r)) => Ok(l.cmp(r)),
        (Value::Boolean(l), Value::Boolean(r)) => Ok(l.cmp(r)),
        _ => Err(RelationalError::InvalidOperation(
            "Cannot compare different types".to_string()
        )),
    }
}

/// Вычислить HAVING условие
fn evaluate_having(
    group_result: &GroupResult,
    having: &Having,
) -> Result<bool> {
    evaluate_having_condition(&having.condition, group_result)
}

/// Вычислить условие HAVING
fn evaluate_having_condition(
    condition: &HavingCondition,
    group_result: &GroupResult,
) -> Result<bool> {
    match condition {
        HavingCondition::Compare { aggregate, operator, value } => {
            let aggregate_value = group_result.aggregates.get(&format!(
                "{}({})",
                function_name(aggregate.function),
                aggregate.column
            )).ok_or_else(|| RelationalError::ColumnNotFound(
                format!("{}({})", function_name(aggregate.function), aggregate.column)
            ))?;
            
            let matches = match operator {
                ComparisonOperator::Equals => aggregate_value == value,
                ComparisonOperator::NotEquals => aggregate_value != value,
                ComparisonOperator::GreaterThan => {
                    compare_values(aggregate_value, value)?.is_gt()
                }
                ComparisonOperator::LessThan => {
                    compare_values(aggregate_value, value)?.is_lt()
                }
                ComparisonOperator::GreaterThanOrEqual => {
                    !compare_values(aggregate_value, value)?.is_lt()
                }
                ComparisonOperator::LessThanOrEqual => {
                    !compare_values(aggregate_value, value)?.is_gt()
                }
            };
            
            Ok(matches)
        }
        HavingCondition::And { left, right } => {
            Ok(evaluate_having_condition(left, group_result)? &&
               evaluate_having_condition(right, group_result)?)
        }
        HavingCondition::Or { left, right } => {
            Ok(evaluate_having_condition(left, group_result)? ||
               evaluate_having_condition(right, group_result)?)
        }
    }
}

/// Имя функции
fn function_name(func: AggregateFunction) -> &'static str {
    match func {
        AggregateFunction::Sum => "SUM",
        AggregateFunction::Avg => "AVG",
        AggregateFunction::Count => "COUNT",
        AggregateFunction::Min => "MIN",
        AggregateFunction::Max => "MAX",
        AggregateFunction::CountDistinct => "COUNT_DISTINCT",
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::row::Value;

    #[test]
    fn test_compute_sum() {
        let values = vec![
            &Value::Int32(10),
            &Value::Int32(20),
            &Value::Int32(30),
        ];
        
        let result = compute_sum(&values).unwrap();
        assert_eq!(result, Value::Int64(60));
    }

    #[test]
    fn test_compute_avg() {
        let values = vec![
            &Value::Int32(10),
            &Value::Int32(20),
            &Value::Int32(30),
        ];
        
        let result = compute_avg(&values).unwrap();
        match result {
            Value::Float64(v) => assert!((v - 20.0).abs() < 0.001),
            _ => panic!("Expected Float64"),
        }
    }

    #[test]
    fn test_compute_min() {
        let values = vec![
            &Value::Int32(30),
            &Value::Int32(10),
            &Value::Int32(20),
        ];
        
        let result = compute_min(&values).unwrap();
        assert_eq!(result, Value::Int32(10));
    }

    #[test]
    fn test_compute_max() {
        let values = vec![
            &Value::Int32(10),
            &Value::Int32(30),
            &Value::Int32(20),
        ];
        
        let result = compute_max(&values).unwrap();
        assert_eq!(result, Value::Int32(30));
    }

    #[test]
    fn test_count_distinct() {
        let values = vec![
            &Value::Int32(10),
            &Value::Int32(20),
            &Value::Int32(10),
            &Value::Int32(30),
        ];
        
        let count = count_distinct(&values);
        assert_eq!(count, 3);
    }

    #[test]
    fn test_aggregate_group_by_uses_schema_column_indices() {
        use crate::column::{Column, DataType};
        use crate::table::TableSchema;

        let schema = TableSchema::new(
            "sales".to_string(),
            vec![
                Column::new("region".to_string(), DataType::String(None)),
                Column::new("amount".to_string(), DataType::Int32),
            ],
        );

        let rows = vec![
            Row::new(1, vec![Value::String("east".to_string()), Value::Int32(10)]),
            Row::new(2, vec![Value::String("west".to_string()), Value::Int32(20)]),
            Row::new(3, vec![Value::String("east".to_string()), Value::Int32(30)]),
        ];

        let result = aggregate(
            &rows,
            &schema,
            Some(&GroupBy { columns: vec!["region".to_string()] }),
            &[AggregateExpression {
                function: AggregateFunction::Sum,
                column: "amount".to_string(),
            }],
            None,
        ).unwrap();

        assert_eq!(result.groups.len(), 2);

        let east = result.groups.iter()
            .find(|g| g.group_values == vec![Value::String("east".to_string())])
            .expect("east group");
        assert_eq!(east.aggregates.get("SUM(amount)"), Some(&Value::Int64(40)));

        let west = result.groups.iter()
            .find(|g| g.group_values == vec![Value::String("west".to_string())])
            .expect("west group");
        assert_eq!(west.aggregates.get("SUM(amount)"), Some(&Value::Int64(20)));
    }

    #[test]
    fn test_aggregate_group_by_multi_column() {
        use crate::column::{Column, DataType};
        use crate::table::TableSchema;

        let schema = TableSchema::new(
            "sales".to_string(),
            vec![
                Column::new("region".to_string(), DataType::String(None)),
                Column::new("category".to_string(), DataType::String(None)),
                Column::new("amount".to_string(), DataType::Int32),
            ],
        );

        let rows = vec![
            Row::new(
                1,
                vec![
                    Value::String("east".to_string()),
                    Value::String("a".to_string()),
                    Value::Int32(10),
                ],
            ),
            Row::new(
                2,
                vec![
                    Value::String("east".to_string()),
                    Value::String("a".to_string()),
                    Value::Int32(20),
                ],
            ),
            Row::new(
                3,
                vec![
                    Value::String("east".to_string()),
                    Value::String("b".to_string()),
                    Value::Int32(5),
                ],
            ),
            Row::new(
                4,
                vec![
                    Value::String("west".to_string()),
                    Value::String("a".to_string()),
                    Value::Int32(30),
                ],
            ),
        ];

        let result = aggregate(
            &rows,
            &schema,
            Some(&GroupBy {
                columns: vec!["region".to_string(), "category".to_string()],
            }),
            &[AggregateExpression {
                function: AggregateFunction::Sum,
                column: "amount".to_string(),
            }],
            None,
        )
        .unwrap();

        assert_eq!(result.groups.len(), 3);

        let east_a = result
            .groups
            .iter()
            .find(|g| {
                g.group_values
                    == vec![
                        Value::String("east".to_string()),
                        Value::String("a".to_string()),
                    ]
            })
            .expect("east/a group");
        assert_eq!(east_a.aggregates.get("SUM(amount)"), Some(&Value::Int64(30)));

        let east_b = result
            .groups
            .iter()
            .find(|g| {
                g.group_values
                    == vec![
                        Value::String("east".to_string()),
                        Value::String("b".to_string()),
                    ]
            })
            .expect("east/b group");
        assert_eq!(east_b.aggregates.get("SUM(amount)"), Some(&Value::Int64(5)));

        let west_a = result
            .groups
            .iter()
            .find(|g| {
                g.group_values
                    == vec![
                        Value::String("west".to_string()),
                        Value::String("a".to_string()),
                    ]
            })
            .expect("west/a group");
        assert_eq!(west_a.aggregates.get("SUM(amount)"), Some(&Value::Int64(30)));
    }
}

