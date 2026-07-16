//! Минимальный SQL renderer для рекурсивного выполнения подзапросов.

use crate::sql::{
    AggregateFunction, FromClause, JoinClause, JoinCondition, JoinType, OrderDirection,
    SelectColumn, SelectStatement,
};
use stalkdb_relational::{Condition, Value};
use stalkdb_relational::subquery::SubqueryOperator;

/// Сериализовать `SELECT` обратно в SQL (для вложенных подзапросов).
pub fn render_select_statement(select: &SelectStatement) -> Result<String, String> {
    let distinct = if select.distinct { "DISTINCT " } else { "" };
    let columns = render_columns(&select.columns);
    let from = render_from(&select.from)?;
    let mut sql = format!("SELECT {distinct}{columns} FROM {from}");

    if !select.joins.is_empty() {
        sql.push(' ');
        sql.push_str(&render_joins(&select.joins)?);
    }

    if let Some(where_clause) = &select.where_clause {
        sql.push_str(" WHERE ");
        sql.push_str(&render_condition(&where_clause.condition));
    }
    if let Some(group_by) = &select.group_by {
        sql.push_str(" GROUP BY ");
        sql.push_str(&group_by.columns.join(", "));
    }
    if let Some(having) = &select.having {
        sql.push_str(" HAVING ");
        sql.push_str(&render_condition(&having.condition));
    }
    if let Some(order_by) = &select.order_by {
        let parts: Vec<String> = order_by
            .columns
            .iter()
            .map(|c| {
                let dir = match c.order {
                    OrderDirection::Asc => "ASC",
                    OrderDirection::Desc => "DESC",
                };
                format!("{} {}", c.column, dir)
            })
            .collect();
        sql.push_str(" ORDER BY ");
        sql.push_str(&parts.join(", "));
    }
    if let Some(limit) = select.limit {
        sql.push_str(&format!(" LIMIT {limit}"));
    }
    if let Some(offset) = select.offset {
        sql.push_str(&format!(" OFFSET {offset}"));
    }

    Ok(sql)
}

fn render_joins(joins: &[JoinClause]) -> Result<String, String> {
    joins
        .iter()
        .map(|join| {
            let join_type = match join.join_type {
                JoinType::Inner => "INNER JOIN",
                JoinType::Left => "LEFT JOIN",
                JoinType::Right => "RIGHT JOIN",
                JoinType::FullOuter => "FULL OUTER JOIN",
            };
            let target = render_join_target(&join.table, join.alias.as_deref())?;
            let cond = match &join.condition {
                JoinCondition::On { left, right } => format!("ON {left} = {right}"),
                JoinCondition::Using(cols) => format!("USING ({})", cols.join(", ")),
            };
            Ok(format!("{join_type} {target} {cond}"))
        })
        .collect::<Result<Vec<_>, String>>()
        .map(|parts| parts.join(" "))
}

fn render_join_target(table: &str, alias: Option<&str>) -> Result<String, String> {
    let base = if let Some(kv_name) = table.strip_prefix("kv:") {
        format!("KV_TABLE('{kv_name}')")
    } else {
        table.to_string()
    };
    Ok(match alias {
        Some(a) => format!("{base} {a}"),
        None => base,
    })
}

fn render_columns(columns: &[SelectColumn]) -> String {
    if columns.is_empty() || matches!(columns.first(), Some(SelectColumn::All)) {
        return "*".to_string();
    }
    columns
        .iter()
        .map(render_column)
        .collect::<Vec<_>>()
        .join(", ")
}

fn render_aggregate_name(function: &AggregateFunction) -> &'static str {
    match function {
        AggregateFunction::Sum => "SUM",
        AggregateFunction::Avg => "AVG",
        AggregateFunction::Count => "COUNT",
        AggregateFunction::Min => "MIN",
        AggregateFunction::Max => "MAX",
        AggregateFunction::CountDistinct => "COUNT_DISTINCT",
    }
}

fn render_column(col: &SelectColumn) -> String {
    match col {
        SelectColumn::All => "*".to_string(),
        SelectColumn::Column(name) => name.clone(),
        SelectColumn::Alias { column, alias } => format!("{column} AS {alias}"),
        SelectColumn::AggregateFunction {
            function,
            column,
            alias,
        } => {
            let name = render_aggregate_name(function);
            let expr = format!("{name}({column})");
            if let Some(alias) = alias {
                format!("{expr} AS {alias}")
            } else {
                expr
            }
        }
        SelectColumn::MatchFunction { column, query, alias } => {
            let expr = format!("MATCH({column}, '{}')", escape_sql_string(query));
            if let Some(alias) = alias {
                format!("{expr} AS {alias}")
            } else {
                expr
            }
        }
        SelectColumn::ScalarSubquery { query, alias } => {
            let inner = render_select_statement(query).unwrap_or_else(|_| "SELECT 1".to_string());
            if let Some(alias) = alias {
                format!("({inner}) AS {alias}")
            } else {
                format!("({inner})")
            }
        }
        other => format!("/* unsupported column {other:?} */"),
    }
}

fn render_from(from: &FromClause) -> Result<String, String> {
    match from {
        FromClause::Table { name, alias } => Ok(match alias {
            Some(a) => format!("{name} {a}"),
            None => name.clone(),
        }),
        FromClause::KeyValueTable { name, alias } => {
            let base = format!("KV_TABLE('{name}')");
            Ok(match alias {
                Some(a) => format!("{base} {a}"),
                None => base,
            })
        }
        FromClause::Subquery { query, alias } => {
            let inner = render_select_statement(query)?;
            let alias = alias.as_deref().unwrap_or("subquery");
            Ok(format!("({inner}) {alias}"))
        }
    }
}

fn render_condition(cond: &Condition) -> String {
    match cond {
        Condition::Equals { column, value } => format!("{column} = {}", render_value(value)),
        Condition::NotEquals { column, value } => format!("{column} <> {}", render_value(value)),
        Condition::GreaterThan { column, value } => format!("{column} > {}", render_value(value)),
        Condition::LessThan { column, value } => format!("{column} < {}", render_value(value)),
        Condition::GreaterOrEqual { column, value } => {
            format!("{column} >= {}", render_value(value))
        }
        Condition::LessOrEqual { column, value } => format!("{column} <= {}", render_value(value)),
        Condition::Like { column, pattern } => {
            format!("{column} LIKE '{}'", escape_sql_string(pattern))
        }
        Condition::In { column, values } => {
            let list = values.iter().map(render_value).collect::<Vec<_>>().join(", ");
            format!("{column} IN ({list})")
        }
        Condition::ColumnEquals { left, right } => format!("{left} = {right}"),
        Condition::Subquery {
            column,
            operator,
            inner_sql,
            compare_op,
        } => {
            let cmp = compare_op
                .map(render_subquery_compare_op)
                .unwrap_or("=");
            match operator {
                SubqueryOperator::Exists => format!("EXISTS ({inner_sql})"),
                SubqueryOperator::NotExists => format!("NOT EXISTS ({inner_sql})"),
                SubqueryOperator::In => format!(
                    "{} IN ({inner_sql})",
                    column.as_deref().unwrap_or("?")
                ),
                SubqueryOperator::NotIn => format!(
                    "{} NOT IN ({inner_sql})",
                    column.as_deref().unwrap_or("?")
                ),
                SubqueryOperator::Any => format!(
                    "{} {cmp} ANY ({inner_sql})",
                    column.as_deref().unwrap_or("?")
                ),
                SubqueryOperator::All => format!(
                    "{} {cmp} ALL ({inner_sql})",
                    column.as_deref().unwrap_or("?")
                ),
                other => format!(
                    "{} {} ({inner_sql})",
                    column.as_deref().unwrap_or("?"),
                    render_subquery_compare_op(*other)
                ),
            }
        }
        Condition::And(left, right) => {
            format!("({}) AND ({})", render_condition(left), render_condition(right))
        }
        Condition::Or(left, right) => {
            format!("({}) OR ({})", render_condition(left), render_condition(right))
        }
        Condition::Not(inner) => format!("NOT ({})", render_condition(inner)),
        Condition::FullTextMatch {
            column,
            query,
            compare_op,
            threshold,
        } => {
            let base = format!("MATCH({column}, '{}')", escape_sql_string(query));
            match (compare_op.as_deref(), threshold) {
                (Some(op), Some(val)) => format!("{base} {op} {}", render_value(val)),
                _ => base,
            }
        }
    }
}

fn render_subquery_compare_op(op: SubqueryOperator) -> &'static str {
    match op {
        SubqueryOperator::Equal => "=",
        SubqueryOperator::NotEqual => "<>",
        SubqueryOperator::GreaterThan => ">",
        SubqueryOperator::LessThan => "<",
        SubqueryOperator::GreaterOrEqual => ">=",
        SubqueryOperator::LessOrEqual => "<=",
        _ => "=",
    }
}

fn render_value(value: &Value) -> String {
    match value {
        Value::Null => "NULL".to_string(),
        Value::Int32(v) => v.to_string(),
        Value::Int64(v) => v.to_string(),
        Value::Float32(v) => v.to_string(),
        Value::Float64(v) => v.to_string(),
        Value::String(s) => format!("'{}'", escape_sql_string(s)),
        Value::Boolean(b) => b.to_string(),
        other => format!("'{}'", escape_sql_string(&format!("{other:?}"))),
    }
}

fn escape_sql_string(s: &str) -> String {
    s.replace('\'', "''")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sql::parse_sql;

    #[test]
    fn test_render_simple_select_round_trip() {
        let sql = "SELECT id, name FROM users WHERE id = 1 ORDER BY id ASC LIMIT 10";
        let stmt = match parse_sql(sql).unwrap() {
            crate::sql::SqlStatement::Select(s) => s,
            _ => panic!("expected select"),
        };
        let rendered = render_select_statement(&stmt).unwrap();
        let reparsed = parse_sql(&rendered).unwrap();
        assert!(matches!(reparsed, crate::sql::SqlStatement::Select(_)));
    }

    #[test]
    fn test_render_subquery_from() {
        let sql = "SELECT sq.id FROM (SELECT id, name FROM users) sq";
        let stmt = match parse_sql(sql).unwrap() {
            crate::sql::SqlStatement::Select(s) => s,
            _ => panic!("expected select"),
        };
        if let FromClause::Subquery { query, alias } = &stmt.from {
            let inner = render_select_statement(query).unwrap();
            assert_eq!(inner, "SELECT id, name FROM users");
            assert_eq!(alias.as_deref(), Some("sq"));
        } else {
            panic!("expected subquery from");
        }
    }

    #[test]
    fn test_render_group_by_and_having() {
        let sql = "SELECT dept, COUNT(*) AS cnt FROM employees GROUP BY dept HAVING COUNT(*) > 1";
        let stmt = match parse_sql(sql).unwrap() {
            crate::sql::SqlStatement::Select(s) => s,
            _ => panic!("expected select"),
        };
        let rendered = render_select_statement(&stmt).unwrap();
        assert!(rendered.contains("GROUP BY dept"));
        assert!(rendered.contains("HAVING"));
        assert!(rendered.contains("COUNT(*)"));
        parse_sql(&rendered).expect("rendered SQL should parse");
    }

    #[test]
    fn test_render_join_kv_table() {
        let sql =
            "SELECT u.name FROM users u JOIN KV_TABLE('sessions') kv ON u.id = kv.key";
        let stmt = match parse_sql(sql).unwrap() {
            crate::sql::SqlStatement::Select(s) => s,
            _ => panic!("expected select"),
        };
        let rendered = render_select_statement(&stmt).unwrap();
        assert!(rendered.contains("INNER JOIN KV_TABLE('sessions') kv"));
        assert!(rendered.contains("ON u.id = kv.key"));
    }
}
