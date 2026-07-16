//! Фильтрация и WHERE условия для реляционного движка

use crate::row::{Row, Value};
use crate::table::TableSchema;
use crate::query::Condition;
use crate::error::{Result, RelationalError};

/// Фильтр для строк
#[derive(Debug, Clone)]
pub struct Filter {
    pub condition: Condition,
    pub schema: TableSchema,
}

impl Filter {
    pub fn new(condition: Condition, schema: TableSchema) -> Self {
        Self { condition, schema }
    }

    /// Проверить соответствует ли строка условию
    pub fn matches(&self, row: &Row) -> Result<bool> {
        self.evaluate_condition(&self.condition, row)
    }

    /// Вычислить условие
    fn evaluate_condition(&self, condition: &Condition, row: &Row) -> Result<bool> {
        match condition {
            Condition::Equals { column, value } => {
                self.compare_equals(column, value, row)
            }
            Condition::NotEquals { column, value } => {
                self.compare_equals(column, value, row).map(|b| !b)
            }
            Condition::GreaterThan { column, value } => {
                self.compare(column, value, row, |a, b| {
                    crate::filter::operators::greater_than(a, b)
                })
            }
            Condition::LessThan { column, value } => {
                self.compare(column, value, row, |a, b| {
                    crate::filter::operators::less_than(a, b)
                })
            }
            Condition::GreaterOrEqual { column, value } => {
                self.compare(column, value, row, |a, b| {
                    crate::filter::operators::greater_or_equal(a, b)
                })
            }
            Condition::LessOrEqual { column, value } => {
                self.compare(column, value, row, |a, b| {
                    crate::filter::operators::less_or_equal(a, b)
                })
            }
            Condition::Like { column, pattern } => {
                self.compare_like(column, pattern, row)
            }
            Condition::In { column, values } => {
                self.compare_in(column, values, row)
            }
            Condition::ColumnEquals { left, right } => {
                self.compare_column_equals(left, right, row)
            }
            Condition::Subquery { .. } => Err(RelationalError::Query(
                "Subquery conditions must be evaluated by the query router".to_string(),
            )),
            Condition::FullTextMatch { .. } => Err(RelationalError::Query(
                "Full-text MATCH conditions must be evaluated by the query router".to_string(),
            )),
            Condition::Not(condition) => {
                self.evaluate_condition(condition, row).map(|b| !b)
            }
            Condition::And(left, right) => {
                let left_result = self.evaluate_condition(left, row)?;
                if !left_result {
                    return Ok(false);
                }
                self.evaluate_condition(right, row)
            }
            Condition::Or(left, right) => {
                let left_result = self.evaluate_condition(left, row)?;
                if left_result {
                    return Ok(true);
                }
                self.evaluate_condition(right, row)
            }
        }
    }

    /// Сравнить на равенство
    fn compare_equals(&self, column: &str, value: &Value, row: &Row) -> Result<bool> {
        let column_index = self.schema.find_column_index(column)
            .ok_or_else(|| RelationalError::ColumnNotFound(column.to_string()))?;
        
        let row_value = row.get(column_index)
            .ok_or_else(|| RelationalError::Query("Column index out of bounds".to_string()))?;
        
        Ok(values_equal(row_value, value))
    }

    /// Сравнить значения
    fn compare<F>(&self, column: &str, value: &Value, row: &Row, cmp: F) -> Result<bool>
    where
        F: Fn(&Value, &Value) -> bool,
    {
        let column_index = self.schema.find_column_index(column)
            .ok_or_else(|| RelationalError::ColumnNotFound(column.to_string()))?;
        
        let row_value = row.get(column_index)
            .ok_or_else(|| RelationalError::Query("Column index out of bounds".to_string()))?;
        
        // NULL сравнения всегда возвращают false
        if matches!(row_value, Value::Null) || matches!(value, Value::Null) {
            return Ok(false);
        }
        
        Ok(cmp(row_value, value))
    }

    /// LIKE оператор
    fn compare_like(&self, column: &str, pattern: &str, row: &Row) -> Result<bool> {
        let column_index = self.schema.find_column_index(column)
            .ok_or_else(|| RelationalError::ColumnNotFound(column.to_string()))?;
        
        let row_value = row.get(column_index)
            .ok_or_else(|| RelationalError::Query("Column index out of bounds".to_string()))?;
        
        match row_value {
            Value::String(text) => Ok(operators::like(text, pattern)),
            Value::Null => Ok(false),
            _ => Err(RelationalError::InvalidDataType(
                format!("LIKE operator can only be used with String, got {}", row_value.type_name())
            )),
        }
    }

    /// IN оператор
    fn compare_in(&self, column: &str, values: &[Value], row: &Row) -> Result<bool> {
        let column_index = self.schema.find_column_index(column)
            .ok_or_else(|| RelationalError::ColumnNotFound(column.to_string()))?;
        
        let row_value = row.get(column_index)
            .ok_or_else(|| RelationalError::Query("Column index out of bounds".to_string()))?;
        
        Ok(operators::in_list(row_value, values))
    }

    fn compare_column_equals(&self, left: &str, right: &str, row: &Row) -> Result<bool> {
        let left_idx = self
            .schema
            .find_column_index(column_basename(left))
            .ok_or_else(|| RelationalError::ColumnNotFound(left.to_string()))?;
        let right_idx = self
            .schema
            .find_column_index(column_basename(right))
            .ok_or_else(|| RelationalError::ColumnNotFound(right.to_string()))?;
        let left_val = row
            .get(left_idx)
            .ok_or_else(|| RelationalError::Query("Column index out of bounds".to_string()))?;
        let right_val = row
            .get(right_idx)
            .ok_or_else(|| RelationalError::Query("Column index out of bounds".to_string()))?;
        Ok(values_equal(left_val, right_val))
    }
}

fn column_basename(name: &str) -> &str {
    name.rsplit('.').next().unwrap_or(name)
}

/// Проверить, содержит ли условие подзапрос (нужен QueryRouter для выполнения).
pub fn condition_contains_subquery(condition: &Condition) -> bool {
    match condition {
        Condition::Subquery { .. } => true,
        Condition::And(left, right) | Condition::Or(left, right) => {
            condition_contains_subquery(left) || condition_contains_subquery(right)
        }
        Condition::Not(inner) => condition_contains_subquery(inner),
        _ => false,
    }
}

/// Проверить, содержит ли условие full-text MATCH (нужен QueryRouter для выполнения).
pub fn condition_contains_fulltext_match(condition: &Condition) -> bool {
    match condition {
        Condition::FullTextMatch { .. } => true,
        Condition::And(left, right) | Condition::Or(left, right) => {
            condition_contains_fulltext_match(left) || condition_contains_fulltext_match(right)
        }
        Condition::Not(inner) => condition_contains_fulltext_match(inner),
        _ => false,
    }
}

/// Условие требует асинхронной оценки в QueryRouter (подзапросы или MATCH).
pub fn condition_needs_router(condition: &Condition) -> bool {
    condition_contains_subquery(condition) || condition_contains_fulltext_match(condition)
}

/// Операторы сравнения
pub mod operators {
    use super::Value;

    /// Сравнить два значения
    pub fn compare_values(a: &Value, b: &Value) -> Option<std::cmp::Ordering> {
        match (a, b) {
            (Value::Int32(a), Value::Int32(b)) => Some(a.cmp(b)),
            (Value::Int64(a), Value::Int64(b)) => Some(a.cmp(b)),
            // Поддержка сравнения между Int32 и Int64
            (Value::Int32(a), Value::Int64(b)) => Some((*a as i64).cmp(b)),
            (Value::Int64(a), Value::Int32(b)) => Some(a.cmp(&(*b as i64))),
            // Поддержка сравнения с Float
            (Value::Int32(a), Value::Float64(b)) => (*a as f64).partial_cmp(b),
            (Value::Float64(a), Value::Int32(b)) => a.partial_cmp(&(*b as f64)),
            (Value::Int64(a), Value::Float64(b)) => (*a as f64).partial_cmp(b),
            (Value::Float64(a), Value::Int64(b)) => a.partial_cmp(&(*b as f64)),
            (Value::Float32(a), Value::Float32(b)) => a.partial_cmp(b),
            (Value::Float64(a), Value::Float64(b)) => a.partial_cmp(b),
            (Value::Float32(a), Value::Float64(b)) => (*a as f64).partial_cmp(b),
            (Value::Float64(a), Value::Float32(b)) => a.partial_cmp(&(*b as f64)),
            (Value::String(a), Value::String(b)) => Some(a.cmp(b)),
            (Value::DateTime(a), Value::DateTime(b)) => Some(a.cmp(b)),
            (Value::Date(a), Value::Date(b)) => Some(a.cmp(b)),
            (Value::Time(a), Value::Time(b)) => Some(a.cmp(b)),
            (Value::Boolean(a), Value::Boolean(b)) => Some(a.cmp(b)),
            _ => None,
        }
    }

    /// Проверить равенство значений
    pub fn equals(a: &Value, b: &Value) -> bool {
        a == b
    }

    /// Проверить больше
    pub fn greater_than(a: &Value, b: &Value) -> bool {
        compare_values(a, b).map(|o| o == std::cmp::Ordering::Greater).unwrap_or(false)
    }

    /// Проверить меньше
    pub fn less_than(a: &Value, b: &Value) -> bool {
        compare_values(a, b).map(|o| o == std::cmp::Ordering::Less).unwrap_or(false)
    }

    /// Проверить больше или равно
    pub fn greater_or_equal(a: &Value, b: &Value) -> bool {
        compare_values(a, b).map(|o| o != std::cmp::Ordering::Less).unwrap_or(false)
    }

    /// Проверить меньше или равно
    pub fn less_or_equal(a: &Value, b: &Value) -> bool {
        compare_values(a, b).map(|o| o != std::cmp::Ordering::Greater).unwrap_or(false)
    }

    /// SQL LIKE: `%` — любая подстрока, `_` — ровно один символ.
    /// Обратный слэш экранирует `%`, `_` и сам себя.
    pub fn like(text: &str, pattern: &str) -> bool {
        like_with_escape(text, pattern, '\\')
    }

    fn like_with_escape(text: &str, pattern: &str, escape: char) -> bool {
        let text: Vec<char> = text.chars().collect();
        let pattern: Vec<char> = pattern.chars().collect();
        like_match(&text, &pattern, 0, 0, escape)
    }

    fn like_match(
        text: &[char],
        pattern: &[char],
        mut ti: usize,
        mut pi: usize,
        escape: char,
    ) -> bool {
        while pi < pattern.len() {
            if pattern[pi] == escape {
                if pi + 1 >= pattern.len() {
                    return false;
                }
                if ti >= text.len() || text[ti] != pattern[pi + 1] {
                    return false;
                }
                ti += 1;
                pi += 2;
                continue;
            }

            if pattern[pi] == '%' {
                pi += 1;
                if pi == pattern.len() {
                    return true;
                }
                while ti <= text.len() {
                    if like_match(text, pattern, ti, pi, escape) {
                        return true;
                    }
                    ti += 1;
                }
                return false;
            }

            if pattern[pi] == '_' {
                if ti >= text.len() {
                    return false;
                }
                ti += 1;
                pi += 1;
                continue;
            }

            if ti >= text.len() || text[ti] != pattern[pi] {
                return false;
            }
            ti += 1;
            pi += 1;
        }

        ti == text.len()
    }

    /// IN оператор
    pub fn in_list(value: &Value, list: &[Value]) -> bool {
        list.contains(value)
    }
}

/// Сравнение значений с приведением числовых типов (Int32/Int64 и float).
fn values_equal(a: &Value, b: &Value) -> bool {
    if a == b {
        return true;
    }
    match (a, b) {
        (Value::Int32(x), Value::Int64(y)) => *x as i64 == *y,
        (Value::Int64(x), Value::Int32(y)) => *x == *y as i64,
        (Value::Float32(x), Value::Float64(y)) => (*x as f64 - *y).abs() < f64::EPSILON,
        (Value::Float64(x), Value::Float32(y)) => (*x - *y as f64).abs() < f64::EPSILON,
        (Value::Int32(x), Value::Float64(y)) => (*y - *x as f64).abs() < f64::EPSILON,
        (Value::Int64(x), Value::Float64(y)) => (*y - *x as f64).abs() < f64::EPSILON,
        (Value::Float64(y), Value::Int32(x)) => (*y - *x as f64).abs() < f64::EPSILON,
        (Value::Float64(y), Value::Int64(x)) => (*y - *x as f64).abs() < f64::EPSILON,
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::column::{Column, DataType};
    use crate::table::TableSchema;

    #[test]
    fn test_filter_equals() {
        let schema = TableSchema::new(
            "test".to_string(),
            vec![Column::new("id".to_string(), DataType::Int32)],
        );
        
        let condition = Condition::Equals {
            column: "id".to_string(),
            value: Value::Int32(42),
        };
        
        let filter = Filter::new(condition, schema);
        let row = Row::new(1, vec![Value::Int32(42)]);
        
        assert!(filter.matches(&row).unwrap());
    }

    #[test]
    fn test_filter_and() {
        let schema = TableSchema::new(
            "test".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("name".to_string(), DataType::String(None)),
            ],
        );
        
        let condition = Condition::And(
            Box::new(Condition::Equals {
                column: "id".to_string(),
                value: Value::Int32(42),
            }),
            Box::new(Condition::Equals {
                column: "name".to_string(),
                value: Value::String("John".to_string()),
            }),
        );
        
        let filter = Filter::new(condition, schema);
        let row = Row::new(1, vec![
            Value::Int32(42),
            Value::String("John".to_string()),
        ]);
        
        assert!(filter.matches(&row).unwrap());
    }

    #[test]
    fn test_filter_int32_int64_equality() {
        let schema = TableSchema::new(
            "test".to_string(),
            vec![Column::new("id".to_string(), DataType::Int32)],
        );
        let condition = Condition::Equals {
            column: "id".to_string(),
            value: Value::Int64(2),
        };
        let filter = Filter::new(condition, schema);
        let row = Row::new(1, vec![Value::Int32(2)]);
        assert!(filter.matches(&row).unwrap());
    }

    #[test]
    fn test_operators_compare() {
        assert!(operators::greater_than(&Value::Int32(10), &Value::Int32(5)));
        assert!(operators::less_than(&Value::Int32(5), &Value::Int32(10)));
        assert!(operators::equals(&Value::Int32(5), &Value::Int32(5)));
    }

    #[test]
    fn test_operators_like() {
        assert!(operators::like("hello", "h%o"));
        assert!(operators::like("hello", "%ell%"));
        assert!(operators::like("hello", "h_llo"));
        assert!(operators::like("hello", "%"));
        assert!(operators::like("", "%"));
        assert!(!operators::like("hello", "world"));
        assert!(!operators::like("hello", "h_l"));
        assert!(operators::like("100%", "100\\%"));
        assert!(!operators::like("100x", "100\\%"));
        assert!(operators::like("a_b", "a\\_b"));
        assert!(!operators::like("axb", "a\\_b"));
    }
}

