//! Подзапросы для реляционного движка

use crate::database::Database;
use crate::row::Row;
use crate::query::{Query, QueryType, QueryResult};
use crate::error::{Result, RelationalError};
use crate::table::TableSchema;

/// Подзапрос
#[derive(Debug, Clone)]
pub enum Subquery {
    /// Подзапрос в WHERE (EXISTS, IN, сравнения)
    WhereSubquery {
        query: Query,
        operator: SubqueryOperator,
    },
    /// Подзапрос в FROM (derived table)
    FromSubquery {
        query: Query,
        alias: Option<String>,
    },
    /// Подзапрос в SELECT (scalar subquery)
    SelectSubquery {
        query: Query,
    },
}

/// Оператор для подзапросов в WHERE
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubqueryOperator {
    Exists,
    NotExists,
    In,
    NotIn,
    Equal,
    NotEqual,
    GreaterThan,
    LessThan,
    GreaterOrEqual,
    LessOrEqual,
    Any,
    All,
}

/// Выполнить подзапрос
pub fn execute_subquery(
    subquery: &Subquery,
    database: &Database,
    outer_row: Option<&Row>,
) -> Result<SubqueryResult> {
    execute_subquery_with_schema(subquery, database, outer_row, None)
}

/// Выполнить подзапрос с информацией о схеме внешней таблицы (для коррелированных подзапросов)
pub fn execute_subquery_with_schema(
    subquery: &Subquery,
    database: &Database,
    outer_row: Option<&Row>,
    outer_table_schema: Option<&TableSchema>,
) -> Result<SubqueryResult> {
    match subquery {
        Subquery::WhereSubquery { query, operator } => {
            execute_where_subquery_with_schema(query, database, outer_row, outer_table_schema, *operator)
        }
        Subquery::FromSubquery { query, alias } => {
            execute_from_subquery_with_schema(query, database, outer_row, outer_table_schema, alias.clone())
        }
        Subquery::SelectSubquery { query } => {
            execute_select_subquery_with_schema(query, database, outer_row, outer_table_schema)
        }
    }
}

/// Результат выполнения подзапроса
#[derive(Debug, Clone)]
pub enum SubqueryResult {
    /// Булево значение (для EXISTS, сравнений)
    Boolean(bool),
    /// Множество значений (для IN)
    Values(Vec<Vec<crate::row::Value>>),
    /// Таблица (для FROM подзапросов)
    Table(Vec<Row>, Vec<String>), // rows, column_names
    /// Скалярное значение (для SELECT подзапросов)
    Scalar(crate::row::Value),
}

/// Выполнить подзапрос в WHERE
#[allow(dead_code)]
fn execute_where_subquery(
    query: &Query,
    database: &Database,
    outer_row: Option<&Row>,
    operator: SubqueryOperator,
) -> Result<SubqueryResult> {
    execute_where_subquery_with_schema(query, database, outer_row, None, operator)
}

/// Выполнить подзапрос в WHERE с информацией о схеме внешней таблицы
fn execute_where_subquery_with_schema(
    query: &Query,
    database: &Database,
    outer_row: Option<&Row>,
    outer_table_schema: Option<&TableSchema>,
    operator: SubqueryOperator,
) -> Result<SubqueryResult> {
    // Заменяем параметры подзапроса значениями из внешней строки
    let resolved_query = resolve_query_parameters(query, outer_row, outer_table_schema)?;
    
    // Выполняем запрос
    let result = execute_query(&resolved_query, database)?;
    
    match operator {
        SubqueryOperator::Exists | SubqueryOperator::NotExists => {
            let exists = !result.rows.is_empty();
            let value = match operator {
                SubqueryOperator::Exists => exists,
                SubqueryOperator::NotExists => !exists,
                _ => unreachable!(),
            };
            Ok(SubqueryResult::Boolean(value))
        }
        SubqueryOperator::In | SubqueryOperator::NotIn => {
            let values: Vec<Vec<crate::row::Value>> = result.rows
                .into_iter()
                .map(|row| row.values)
                .collect();
            Ok(SubqueryResult::Values(values))
        }
        SubqueryOperator::Equal
        | SubqueryOperator::NotEqual
        | SubqueryOperator::GreaterThan
        | SubqueryOperator::LessThan
        | SubqueryOperator::GreaterOrEqual
        | SubqueryOperator::LessOrEqual => {
            // Скалярное сравнение - подзапрос должен вернуть одну строку с одним значением
            if result.rows.len() != 1 {
                return             Err(RelationalError::Query(
                "Subquery must return exactly one row for comparison".to_string(),
            ));
            }
            if result.rows[0].values.len() != 1 {
                return Err(RelationalError::InvalidQuery(
                    "Subquery must return exactly one column for comparison".to_string(),
                ));
            }
            let value = result.rows[0].values[0].clone();
            Ok(SubqueryResult::Scalar(value))
        }
        SubqueryOperator::Any | SubqueryOperator::All => {
            // ANY/ALL требуют сравнения с каждым значением
            let values: Vec<Vec<crate::row::Value>> = result.rows
                .into_iter()
                .map(|row| row.values)
                .collect();
            Ok(SubqueryResult::Values(values))
        }
    }
}

/// Выполнить подзапрос в FROM
#[allow(dead_code)]
fn execute_from_subquery(
    query: &Query,
    database: &Database,
    outer_row: Option<&Row>,
    alias: Option<String>,
) -> Result<SubqueryResult> {
    execute_from_subquery_with_schema(query, database, outer_row, None, alias)
}

/// Выполнить подзапрос в FROM с информацией о схеме внешней таблицы
fn execute_from_subquery_with_schema(
    query: &Query,
    database: &Database,
    outer_row: Option<&Row>,
    outer_table_schema: Option<&TableSchema>,
    _alias: Option<String>,
) -> Result<SubqueryResult> {
    // Заменяем параметры подзапроса значениями из внешней строки
    let resolved_query = resolve_query_parameters(query, outer_row, outer_table_schema)?;
    
    // Выполняем запрос
    let result = execute_query(&resolved_query, database)?;
    
    // Получаем имена колонок из запроса
    let column_names = get_column_names(&resolved_query, database)?;
    
    Ok(SubqueryResult::Table(result.rows, column_names))
}

/// Выполнить подзапрос в SELECT
#[allow(dead_code)]
fn execute_select_subquery(
    query: &Query,
    database: &Database,
    outer_row: Option<&Row>,
) -> Result<SubqueryResult> {
    execute_select_subquery_with_schema(query, database, outer_row, None)
}

/// Выполнить подзапрос в SELECT с информацией о схеме внешней таблицы
fn execute_select_subquery_with_schema(
    query: &Query,
    database: &Database,
    outer_row: Option<&Row>,
    outer_table_schema: Option<&TableSchema>,
) -> Result<SubqueryResult> {
    // Заменяем параметры подзапроса значениями из внешней строки
    let resolved_query = resolve_query_parameters(query, outer_row, outer_table_schema)?;
    
    // Выполняем запрос
    let result = execute_query(&resolved_query, database)?;
    
    // Подзапрос в SELECT должен вернуть одну строку с одним значением
    if result.rows.len() != 1 {
        return Err(RelationalError::InvalidQuery(
            "Subquery in SELECT must return exactly one row".to_string(),
        ));
    }
    if result.rows[0].values.len() != 1 {
        return Err(RelationalError::InvalidQuery(
            "Subquery in SELECT must return exactly one column".to_string(),
        ));
    }
    
    let value = result.rows[0].values[0].clone();
    Ok(SubqueryResult::Scalar(value))
}

/// Разрешить параметры запроса значениями из внешней строки
/// Для коррелированных подзапросов заменяет ссылки на внешние таблицы значениями из outer_row
/// 
/// Базовая реализация коррелированных подзапросов:
/// - Если outer_table_schema предоставлена, заменяет ссылки на внешние колонки
///   значениями из outer_row на основе имени колонки
/// - Для полноценной поддержки требуется интеграция с SQL парсером для
///   идентификации внешних ссылок в формате table.column
pub(crate) fn resolve_query_parameters(
    query: &Query,
    outer_row: Option<&Row>,
    outer_table_schema: Option<&TableSchema>,
) -> Result<Query> {
    // Если нет внешней строки или схемы, возвращаем запрос без изменений
    let (Some(outer_row), Some(outer_schema)) = (outer_row, outer_table_schema) else {
        return Ok(query.clone());
    };
    
    // Клонируем запрос для модификации
    let mut resolved_query = query.clone();
    
    // Разрешаем условия, заменяя ссылки на внешние таблицы
    resolved_query.conditions = resolved_query.conditions
        .iter()
        .map(|condition| resolve_condition_with_schema(condition, outer_row, outer_schema))
        .collect::<Result<Vec<_>>>()?;
    
    Ok(resolved_query)
}

/// Разрешить условие, заменив ссылки на внешние таблицы значениями из outer_row
/// 
/// Базовая реализация: пытается разрешить ссылки на колонки, которые существуют
/// во внешней схеме. Для полноценной поддержки требуется парсер, который идентифицирует
/// внешние ссылки (например, u.id в подзапросе для таблицы users u).
pub fn resolve_condition_with_schema(
    condition: &crate::query::Condition,
    outer_row: &Row,
    outer_schema: &TableSchema,
) -> Result<crate::query::Condition> {
    use crate::query::Condition;
    
    match condition {
        Condition::Equals { column, value } => {
            resolve_column_reference(column, value, outer_row, outer_schema)
                .map(|(col, val)| Condition::Equals { column: col, value: val })
        }
        Condition::NotEquals { column, value } => {
            resolve_column_reference(column, value, outer_row, outer_schema)
                .map(|(col, val)| Condition::NotEquals { column: col, value: val })
        }
        Condition::GreaterThan { column, value } => {
            resolve_column_reference(column, value, outer_row, outer_schema)
                .map(|(col, val)| Condition::GreaterThan { column: col, value: val })
        }
        Condition::LessThan { column, value } => {
            resolve_column_reference(column, value, outer_row, outer_schema)
                .map(|(col, val)| Condition::LessThan { column: col, value: val })
        }
        Condition::GreaterOrEqual { column, value } => {
            resolve_column_reference(column, value, outer_row, outer_schema)
                .map(|(col, val)| Condition::GreaterOrEqual { column: col, value: val })
        }
        Condition::LessOrEqual { column, value } => {
            resolve_column_reference(column, value, outer_row, outer_schema)
                .map(|(col, val)| Condition::LessOrEqual { column: col, value: val })
        }
        Condition::Like { column, pattern } => {
            // Для LIKE разрешаем только pattern, если он ссылается на внешнюю таблицу
            // (что редко, но возможно)
            Ok(Condition::Like {
                column: column.clone(),
                pattern: pattern.clone(),
            })
        }
        Condition::In { column, values } => {
            // Для IN пока оставляем значения без изменений
            Ok(Condition::In {
                column: column.clone(),
                values: values.clone(),
            })
        }
        Condition::ColumnEquals { left, right } => {
            if let Some(idx) = outer_schema.find_column_index(column_basename(right)) {
                let val = outer_row
                    .get(idx)
                    .cloned()
                    .unwrap_or(crate::row::Value::Null);
                Ok(Condition::Equals {
                    column: column_basename(left).to_string(),
                    value: val,
                })
            } else if let Some(idx) = outer_schema.find_column_index(column_basename(left)) {
                let val = outer_row
                    .get(idx)
                    .cloned()
                    .unwrap_or(crate::row::Value::Null);
                Ok(Condition::Equals {
                    column: column_basename(right).to_string(),
                    value: val,
                })
            } else {
                Ok(Condition::ColumnEquals {
                    left: left.clone(),
                    right: right.clone(),
                })
            }
        }
        Condition::Subquery { .. } => Ok(condition.clone()),
        Condition::FullTextMatch { .. } => Ok(condition.clone()),
        Condition::And(left, right) => {
            Ok(Condition::And(
                Box::new(resolve_condition_with_schema(left, outer_row, outer_schema)?),
                Box::new(resolve_condition_with_schema(right, outer_row, outer_schema)?),
            ))
        }
        Condition::Or(left, right) => {
            Ok(Condition::Or(
                Box::new(resolve_condition_with_schema(left, outer_row, outer_schema)?),
                Box::new(resolve_condition_with_schema(right, outer_row, outer_schema)?),
            ))
        }
        Condition::Not(inner) => {
            Ok(Condition::Not(Box::new(resolve_condition_with_schema(inner, outer_row, outer_schema)?)))
        }
    }
}

fn column_basename(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// Проверить, ссылается ли условие на колонки внешней схемы (корреляция).
pub fn condition_references_outer_schema(
    condition: &crate::query::Condition,
    outer_schema: &TableSchema,
) -> bool {
    use crate::query::Condition;
    match condition {
        Condition::ColumnEquals { left, right } => {
            outer_schema.find_column_index(column_basename(left)).is_some()
                || outer_schema.find_column_index(column_basename(right)).is_some()
        }
        Condition::And(left, right) | Condition::Or(left, right) => {
            condition_references_outer_schema(left, outer_schema)
                || condition_references_outer_schema(right, outer_schema)
        }
        Condition::Not(inner) => condition_references_outer_schema(inner, outer_schema),
        _ => false,
    }
}

/// Разрешить ссылку на колонку внешней таблицы
/// 
/// Базовая реализация коррелированных подзапросов:
/// - Если имя колонки (с учётом table.column формата) существует во внешней схеме,
///   заменяет значение на значение из outer_row
/// - Это работает для простых случаев, когда условие типа `column = value` где
///   column может быть ссылкой на внешнюю таблицу
pub(crate) fn resolve_column_reference(
    column: &str,
    value: &crate::row::Value,
    outer_row: &Row,
    outer_schema: &TableSchema,
) -> Result<(String, crate::row::Value)> {
    // Извлекаем имя колонки (убираем префикс table. если есть)
    let column_name = if let Some(dot_pos) = column.find('.') {
        &column[dot_pos + 1..]
    } else {
        column
    };
    
    // Если эта колонка существует во внешней схеме, считаем это коррелированной ссылкой
    // и заменяем значение на значение из outer_row
    let resolved_value = if let Some(col_idx) = outer_schema.find_column_index(column_name) {
        // Найдена колонка во внешней схеме - заменяем value на значение из outer_row
        outer_row.get(col_idx)
            .cloned()
            .unwrap_or_else(|| value.clone())
    } else {
        // Колонка не найдена во внешней схеме - оставляем значение без изменений
        value.clone()
    };
    
    Ok((column.to_string(), resolved_value))
}

/// Выполнить запрос
fn execute_query(query: &Query, database: &Database) -> Result<QueryResult> {
    if query.query_type != QueryType::Select {
        return Err(RelationalError::Query(
            "Only SELECT queries are supported in subqueries".to_string(),
        ));
    }
    
    let table_ref = database.get_table(&query.table_name)
        .map_err(|_| RelationalError::TableNotFound(query.table_name.clone()))?;
    
    let rows = if !query.conditions.is_empty() {
        // Создаём фильтр из условий
        use crate::filter::Filter;
        let filter = Filter::new(
            query.conditions[0].clone(),
            table_ref.schema.clone(),
        );
        table_ref.select(Some(&filter))?
    } else {
        table_ref.get_all()?
    };
    
    Ok(QueryResult {
        rows,
        columns: if query.columns.is_empty() {
            table_ref.schema.columns.iter().map(|c| c.name.clone()).collect()
        } else {
            query.columns.clone()
        },
    })
}

/// Получить имена колонок из запроса
fn get_column_names(query: &Query, database: &Database) -> Result<Vec<String>> {
    if query.query_type != QueryType::Select {
        return Err(RelationalError::Query(
            "Only SELECT queries are supported in subqueries".to_string(),
        ));
    }
    
    let table_ref = database.get_table(&query.table_name)
        .map_err(|_| RelationalError::TableNotFound(query.table_name.clone()))?;
    
    Ok(if query.columns.is_empty() {
        table_ref.schema.columns.iter().map(|c| c.name.clone()).collect()
    } else {
        query.columns.clone()
    })
}

/// Проверить, является ли значение в IN списке
pub fn check_in_list(
    value: &crate::row::Value,
    values: &[Vec<crate::row::Value>],
) -> bool {
    for row_values in values {
        if row_values.len() == 1 && value == &row_values[0] {
            return true;
        }
    }
    false
}

/// Сравнить значение с результатом подзапроса
pub fn compare_with_subquery(
    value: &crate::row::Value,
    subquery_result: &SubqueryResult,
    operator: SubqueryOperator,
) -> Result<bool> {
    match subquery_result {
        SubqueryResult::Boolean(b) => {
            // Для EXISTS/NOT EXISTS просто возвращаем булево значение
            Ok(*b)
        }
        SubqueryResult::Values(values) => {
            match operator {
                SubqueryOperator::In => Ok(check_in_list(value, values)),
                SubqueryOperator::NotIn => Ok(!check_in_list(value, values)),
                SubqueryOperator::Any => {
                    // ANY: значение должно быть больше/меньше хотя бы одного значения
                    for row_values in values {
                        if row_values.len() == 1
                            && compare_values(value, &row_values[0], operator)?
                        {
                            return Ok(true);
                        }
                    }
                    Ok(false)
                }
                SubqueryOperator::All => {
                    // ALL: значение должно быть больше/меньше всех значений
                    for row_values in values {
                        if row_values.len() == 1
                            && !compare_values(value, &row_values[0], operator)?
                        {
                            return Ok(false);
                        }
                    }
                    Ok(true)
                }
                _ => Err(RelationalError::InvalidQuery(
                    format!("Invalid operator {:?} for subquery values", operator),
                )),
            }
        }
        SubqueryResult::Scalar(scalar_value) => {
            compare_values(value, scalar_value, operator)
        }
        SubqueryResult::Table(_, _) => {
            Err(RelationalError::Query(
                "Table subquery cannot be used in comparison".to_string(),
            ))
        }
    }
}

/// Сравнить два значения
fn compare_values(
    left: &crate::row::Value,
    right: &crate::row::Value,
    operator: SubqueryOperator,
) -> Result<bool> {
    use crate::row::Value;
    
    match (left, right) {
        (Value::Int32(l), Value::Int32(r)) => {
            Ok(match operator {
                SubqueryOperator::Equal => l == r,
                SubqueryOperator::NotEqual => l != r,
                SubqueryOperator::GreaterThan => l > r,
                SubqueryOperator::LessThan => l < r,
                SubqueryOperator::GreaterOrEqual => l >= r,
                SubqueryOperator::LessOrEqual => l <= r,
                _ => return Err(RelationalError::InvalidQuery(
                    format!("Invalid operator {:?} for comparison", operator),
                )),
            })
        }
        (Value::Int64(l), Value::Int64(r)) => {
            Ok(match operator {
                SubqueryOperator::Equal => l == r,
                SubqueryOperator::NotEqual => l != r,
                SubqueryOperator::GreaterThan => l > r,
                SubqueryOperator::LessThan => l < r,
                SubqueryOperator::GreaterOrEqual => l >= r,
                SubqueryOperator::LessOrEqual => l <= r,
                _ => return Err(RelationalError::InvalidQuery(
                    format!("Invalid operator {:?} for comparison", operator),
                )),
            })
        }
        (Value::Float64(l), Value::Float64(r)) => {
            Ok(match operator {
                SubqueryOperator::Equal => (l - r).abs() < f64::EPSILON,
                SubqueryOperator::NotEqual => (l - r).abs() >= f64::EPSILON,
                SubqueryOperator::GreaterThan => l > r,
                SubqueryOperator::LessThan => l < r,
                SubqueryOperator::GreaterOrEqual => l >= r,
                SubqueryOperator::LessOrEqual => l <= r,
                _ => return Err(RelationalError::InvalidQuery(
                    format!("Invalid operator {:?} for comparison", operator),
                )),
            })
        }
        (Value::String(l), Value::String(r)) => {
            Ok(match operator {
                SubqueryOperator::Equal => l == r,
                SubqueryOperator::NotEqual => l != r,
                SubqueryOperator::GreaterThan => l > r,
                SubqueryOperator::LessThan => l < r,
                SubqueryOperator::GreaterOrEqual => l >= r,
                SubqueryOperator::LessOrEqual => l <= r,
                _ => return Err(RelationalError::InvalidQuery(
                    format!("Invalid operator {:?} for comparison", operator),
                )),
            })
        }
        _ => Err(RelationalError::InvalidQuery(
            format!("Cannot compare {:?} with {:?}", left, right),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::row::{Value, Row};
    use crate::query::{Query, QueryType, Condition};
    use crate::table::TableSchema;
    use crate::column::{Column, DataType};

    #[test]
    fn test_check_in_list() {
        let value = Value::Int32(5);
        let values = vec![
            vec![Value::Int32(1)],
            vec![Value::Int32(5)],
            vec![Value::Int32(10)],
        ];
        
        assert!(check_in_list(&value, &values));
        
        let value2 = Value::Int32(7);
        assert!(!check_in_list(&value2, &values));
    }

    #[test]
    fn test_compare_values() {
        let left = Value::Int32(5);
        let right = Value::Int32(3);
        
        assert!(compare_values(&left, &right, SubqueryOperator::GreaterThan).unwrap());
        assert!(!compare_values(&left, &right, SubqueryOperator::LessThan).unwrap());
        assert!(!compare_values(&left, &right, SubqueryOperator::Equal).unwrap());
    }

    #[test]
    fn test_resolve_column_reference() {
        // Создаём схему внешней таблицы
        let outer_schema = TableSchema::new(
            "users".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("name".to_string(), DataType::String(None)),
            ],
        );
        
        // Создаём внешнюю строку
        let outer_row = Row::new(1, vec![
            Value::Int32(1),
            Value::String("Alice".to_string()),
        ]);
        
        // Тест: разрешение ссылки на колонку id
        let (col, val) = resolve_column_reference(
            "id",
            &Value::Int32(999), // Это значение должно быть заменено
            &outer_row,
            &outer_schema,
        ).unwrap();
        
        assert_eq!(col, "id");
        assert_eq!(val, Value::Int32(1)); // Значение из outer_row
        
        // Тест: разрешение ссылки на колонку name
        let (col, val) = resolve_column_reference(
            "name",
            &Value::String("dummy".to_string()),
            &outer_row,
            &outer_schema,
        ).unwrap();
        
        assert_eq!(col, "name");
        assert_eq!(val, Value::String("Alice".to_string()));
        
        // Тест: ссылка на несуществующую колонку (не должна изменяться)
        let (col, val) = resolve_column_reference(
            "nonexistent",
            &Value::Int32(42),
            &outer_row,
            &outer_schema,
        ).unwrap();
        
        assert_eq!(col, "nonexistent");
        assert_eq!(val, Value::Int32(42)); // Значение не изменилось
    }

    #[test]
    fn test_resolve_column_reference_with_table_prefix() {
        // Тест разрешения ссылок в формате table.column
        let outer_schema = TableSchema::new(
            "users".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
            ],
        );
        
        let outer_row = Row::new(1, vec![Value::Int32(100)]);
        
        // Тест: разрешение ссылки u.id
        let (col, val) = resolve_column_reference(
            "u.id",
            &Value::Int32(0),
            &outer_row,
            &outer_schema,
        ).unwrap();
        
        assert_eq!(col, "u.id"); // Имя колонки сохраняется
        assert_eq!(val, Value::Int32(100)); // Значение заменено
    }

    #[test]
    fn test_resolve_condition_with_schema() {
        let outer_schema = TableSchema::new(
            "users".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
            ],
        );
        
        let outer_row = Row::new(1, vec![Value::Int32(5)]);
        
        // Тест: разрешение условия Equals
        let condition = Condition::Equals {
            column: "id".to_string(),
            value: Value::Int32(0), // Это должно быть заменено на 5
        };
        
        let resolved = resolve_condition_with_schema(&condition, &outer_row, &outer_schema).unwrap();
        
        match resolved {
            Condition::Equals { column, value } => {
                assert_eq!(column, "id");
                assert_eq!(value, Value::Int32(5));
            }
            _ => panic!("Expected Equals condition"),
        }
    }

    #[test]
    fn test_resolve_query_parameters() {
        let outer_schema = TableSchema::new(
            "users".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
            ],
        );
        
        let outer_row = Row::new(1, vec![Value::Int32(10)]);
        
        // Создаём запрос с условием, которое ссылается на внешнюю колонку
        let query = Query {
            query_type: QueryType::Select,
            table_name: "orders".to_string(),
            conditions: vec![
                Condition::Equals {
                    column: "user_id".to_string(),
                    value: Value::Int32(0), // Это должно быть заменено
                },
            ],
            columns: vec![],
        };
        
        // Разрешаем параметры
        let _resolved = resolve_query_parameters(&query, Some(&outer_row), Some(&outer_schema)).unwrap();
        
        // Проверяем, что условие было разрешено
        // (В данном случае user_id не существует во внешней схеме, поэтому значение не изменится)
        // Но если бы было условие с id, оно бы разрешилось
        
        // Тест с условием, которое действительно ссылается на внешнюю колонку
        let query2 = Query {
            query_type: QueryType::Select,
            table_name: "orders".to_string(),
            conditions: vec![
                Condition::Equals {
                    column: "id".to_string(), // Это колонка из внешней схемы
                    value: Value::Int32(0),
                },
            ],
            columns: vec![],
        };
        
        let resolved2 = resolve_query_parameters(&query2, Some(&outer_row), Some(&outer_schema)).unwrap();
        
        match &resolved2.conditions[0] {
            Condition::Equals { column, value } => {
                assert_eq!(column, "id");
                assert_eq!(*value, Value::Int32(10)); // Значение заменено
            }
            _ => panic!("Expected Equals condition"),
        }
    }

    #[test]
    fn test_resolve_query_parameters_no_outer_row() {
        // Тест: если нет outer_row, запрос не должен изменяться
        let query = Query {
            query_type: QueryType::Select,
            table_name: "orders".to_string(),
            conditions: vec![
                Condition::Equals {
                    column: "user_id".to_string(),
                    value: Value::Int32(5),
                },
            ],
            columns: vec![],
        };
        
        let resolved = resolve_query_parameters(&query, None, None).unwrap();
        
        // Запрос должен остаться без изменений
        assert_eq!(resolved.conditions.len(), 1);
        match &resolved.conditions[0] {
            Condition::Equals { column, value } => {
                assert_eq!(column, "user_id");
                assert_eq!(*value, Value::Int32(5));
            }
            _ => panic!("Expected Equals condition"),
        }
    }

    #[test]
    fn test_resolve_condition_complex() {
        // Тест разрешения сложных условий (AND, OR, NOT)
        let outer_schema = TableSchema::new(
            "users".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
            ],
        );
        
        let outer_row = Row::new(1, vec![Value::Int32(7)]);
        
        // Создаём сложное условие: (id = 0) AND (user_id > 0)
        let condition = Condition::And(
            Box::new(Condition::Equals {
                column: "id".to_string(),
                value: Value::Int32(0),
            }),
            Box::new(Condition::GreaterThan {
                column: "user_id".to_string(),
                value: Value::Int32(0),
            }),
        );
        
        let resolved = resolve_condition_with_schema(&condition, &outer_row, &outer_schema).unwrap();
        
        match resolved {
            Condition::And(left, right) => {
                // Левая часть должна быть разрешена (id = 7)
                match *left {
                    Condition::Equals { column, value } => {
                        assert_eq!(column, "id");
                        assert_eq!(value, Value::Int32(7));
                    }
                    _ => panic!("Expected Equals in left part"),
                }
                // Правая часть не должна изменяться (user_id не в схеме)
                match *right {
                    Condition::GreaterThan { column, value } => {
                        assert_eq!(column, "user_id");
                        assert_eq!(value, Value::Int32(0));
                    }
                    _ => panic!("Expected GreaterThan in right part"),
                }
            }
            _ => panic!("Expected And condition"),
        }
    }
}

