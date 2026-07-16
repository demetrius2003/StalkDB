//! Парсинг SQL WHERE-фильтров для запросов к таблицам (REST, gRPC)

use crate::sql::{parse_sql, SqlStatement};
use stalkdb_relational::{Condition, Filter, TableSchema, Value};

/// Разобрать строку фильтра (SQL WHERE) в `Filter` для таблицы.
/// Пустая строка → `None` (без фильтрации).
pub fn parse_table_filter(
    table_name: &str,
    filter_str: &str,
    schema: TableSchema,
) -> Option<Filter> {
    let filter_str = filter_str.trim();
    if filter_str.is_empty() {
        return None;
    }

    let sql_query = format!("SELECT * FROM {} WHERE {}", table_name, filter_str);

    match parse_sql(&sql_query) {
        Ok(SqlStatement::Select(select)) => select
            .where_clause
            .map(|wc| Filter::new(wc.condition, schema)),
        _ => parse_simple_equals(filter_str, schema),
    }
}

fn parse_simple_equals(filter_str: &str, schema: TableSchema) -> Option<Filter> {
    let (col, val) = filter_str.split_once('=')?;
    let col = col.trim();
    let val = val.trim().trim_matches('\'').trim_matches('"');

    let value = if let Ok(num) = val.parse::<i64>() {
        if (i32::MIN as i64..=i32::MAX as i64).contains(&num) {
            Value::Int32(num as i32)
        } else {
            Value::Int64(num)
        }
    } else if let Ok(num) = val.parse::<f64>() {
        Value::Float64(num)
    } else if val.eq_ignore_ascii_case("true") || val.eq_ignore_ascii_case("false") {
        Value::Boolean(val.eq_ignore_ascii_case("true"))
    } else {
        Value::String(val.to_string())
    };

    Some(Filter::new(
        Condition::Equals {
            column: col.to_string(),
            value,
        },
        schema,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalkdb_relational::Column;
    use stalkdb_relational::DataType;

    fn test_schema() -> TableSchema {
        TableSchema::new(
            "users".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("name".to_string(), DataType::String(None)),
            ],
        )
    }

    #[test]
    fn test_parse_empty_filter() {
        assert!(parse_table_filter("users", "", test_schema()).is_none());
    }

    #[test]
    fn test_parse_sql_where() {
        let filter = parse_table_filter("users", "id = 1", test_schema()).unwrap();
        assert!(matches!(
            filter.condition,
            Condition::Equals { .. }
        ));
    }

    #[test]
    fn test_parse_simple_equals() {
        let filter = parse_table_filter("users", "id=2", test_schema()).unwrap();
        if let Condition::Equals { column, value } = filter.condition {
            assert_eq!(column, "id");
            assert!(matches!(value, Value::Int32(2) | Value::Int64(2)));
        } else {
            panic!("expected Equals");
        }
    }
}
