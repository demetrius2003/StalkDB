//! Корреляция подзапросов: подстановка значений внешней строки в inner SQL.

use crate::sql::{parse_sql, SqlStatement};
use crate::sql_render::render_select_statement;
use stalkdb_relational::row::Row;
use stalkdb_relational::subquery::{condition_references_outer_schema, resolve_condition_with_schema};
use stalkdb_relational::table::TableSchema;
use stalkdb_relational::Condition;

/// Подставить значения из внешней строки в WHERE внутреннего SELECT.
pub fn correlate_inner_sql(
    inner_sql: &str,
    outer_row: &Row,
    outer_schema: &TableSchema,
) -> Result<String, String> {
    let mut select = match parse_sql(inner_sql) {
        Ok(SqlStatement::Select(s)) => s,
        _ => return Err("inner subquery must be a SELECT".to_string()),
    };
    if let Some(wc) = &mut select.where_clause {
        wc.condition = resolve_condition_with_schema(&wc.condition, outer_row, outer_schema)
            .map_err(|e| e.to_string())?;
    }
    render_select_statement(&select)
}

/// Нужна ли построчная корреляция для inner SQL относительно внешней схемы.
pub fn inner_sql_is_correlated(inner_sql: &str, outer_schema: &TableSchema) -> bool {
    let select = match parse_sql(inner_sql) {
        Ok(SqlStatement::Select(s)) => s,
        _ => return false,
    };
    select
        .where_clause
        .as_ref()
        .map(|wc| condition_references_outer_schema(&wc.condition, outer_schema))
        .unwrap_or(false)
}

/// Рекурсивно проверить условие на подзапросы (включая вложенные в AND/OR).
pub fn condition_has_subquery(condition: &Condition) -> bool {
    stalkdb_relational::filter::condition_contains_subquery(condition)
}
