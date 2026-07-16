//! Запросы для реляционного движка

use crate::row::Row;
use crate::subquery::SubqueryOperator;

/// Запрос
#[derive(Debug, Clone)]
pub struct Query {
    pub query_type: QueryType,
    pub table_name: String,
    pub conditions: Vec<Condition>,
    pub columns: Vec<String>,
}

/// Тип запроса
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QueryType {
    Select,
    Insert,
    Update,
    Delete,
}

/// Условие WHERE
#[derive(Debug, Clone)]
pub enum Condition {
    Equals { column: String, value: crate::row::Value },
    NotEquals { column: String, value: crate::row::Value },
    GreaterThan { column: String, value: crate::row::Value },
    LessThan { column: String, value: crate::row::Value },
    GreaterOrEqual { column: String, value: crate::row::Value },
    LessOrEqual { column: String, value: crate::row::Value },
    Like { column: String, pattern: String },
    In { column: String, values: Vec<crate::row::Value> },
    /// Сравнение двух колонок (`orders.user_id = users.id` в коррелированных подзапросах)
    ColumnEquals { left: String, right: String },
    /// Подзапрос в WHERE (`EXISTS`, `IN (SELECT …)`, скалярное сравнение, `> ANY (SELECT …)`)
    Subquery {
        column: Option<String>,
        operator: SubqueryOperator,
        inner_sql: String,
        /// Оператор сравнения для `ANY`/`ALL` (`score > ANY (…)` → `Some(GreaterThan)`).
        compare_op: Option<SubqueryOperator>,
    },
    /// Full-text MATCH в WHERE (`MATCH(column, 'query')` или `MATCH(column, 'query') > 0`)
    FullTextMatch {
        column: String,
        query: String,
        compare_op: Option<String>,
        threshold: Option<crate::row::Value>,
    },
    And(Box<Condition>, Box<Condition>),
    Or(Box<Condition>, Box<Condition>),
    Not(Box<Condition>),
}

/// Результат запроса
#[derive(Debug, Clone)]
pub struct QueryResult {
    pub rows: Vec<Row>,
    pub columns: Vec<String>,
}

impl QueryResult {
    pub fn new(rows: Vec<Row>, columns: Vec<String>) -> Self {
        Self { rows, columns }
    }

    pub fn empty() -> Self {
        Self {
            rows: vec![],
            columns: vec![],
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_query_result() {
        let result = QueryResult::empty();
        assert_eq!(result.rows.len(), 0);
    }
}

