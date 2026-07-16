//! Query Builder для построения и валидации запросов

use crate::sql::{SqlStatement, SelectStatement, FromClause, JoinClause, JoinType, SelectColumn, AggregateFunction, WindowFunction};
use stalkdb_relational::{Database, DataType};

/// AST (Abstract Syntax Tree) для запроса
#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum QueryAst {
    Select(SelectAst),
    Insert(InsertAst),
    Update(UpdateAst),
    Delete(DeleteAst),
    CreateTable(CreateTableAst),
    DropTable(DropTableAst),
    KeyValue(crate::sql::KeyValueStatement),
    FullText(crate::sql::FullTextStatement),
}

/// SELECT AST
#[derive(Debug, Clone)]
pub struct SelectAst {
    pub distinct: bool,
    pub columns: Vec<SelectColumnAst>,
    pub from: FromAst,
    pub joins: Vec<JoinAst>,
    pub where_clause: Option<WhereAst>,
    pub group_by: Option<GroupByAst>,
    pub having: Option<HavingAst>,
    pub order_by: Option<OrderByAst>,
    pub limit: Option<u64>,
    pub offset: Option<u64>,
}

/// SELECT column AST
#[derive(Debug, Clone)]
pub enum SelectColumnAst {
    All,
    Column { table: Option<String>, column: String, alias: Option<String> },
    Aggregate {
        function: AggregateFunction,
        column: String,
        alias: Option<String>,
    },
    WindowFunction {
        function: WindowFunction,
        column: Option<String>,
        partition_by: Vec<String>,
        order_by: Vec<WindowOrderByColumnAst>,
        alias: Option<String>,
    },
    Match {
        column: String,
        query: String,
        alias: Option<String>,
    },
    Expression { expression: String, alias: Option<String> },
}

/// Window ORDER BY column in AST
#[derive(Debug, Clone)]
pub struct WindowOrderByColumnAst {
    pub column: String,
    pub ascending: bool,
}

/// FROM AST
#[derive(Debug, Clone)]
pub enum FromAst {
    Table { name: String, alias: Option<String> },
    Subquery { query: Box<SelectAst>, alias: String },
}

/// JOIN AST
#[derive(Debug, Clone)]
pub struct JoinAst {
    pub join_type: JoinType,
    pub table: String,
    pub alias: Option<String>,
    pub condition: JoinConditionAst,
}

/// JOIN condition AST
#[derive(Debug, Clone)]
pub enum JoinConditionAst {
    On { left: String, right: String },
    Using(Vec<String>),
}

/// WHERE AST
#[derive(Debug, Clone)]
pub struct WhereAst {
    pub condition: ConditionAst,
}

/// Condition AST
#[derive(Debug, Clone)]
pub enum ConditionAst {
    Equals { left: String, right: ValueAst },
    NotEquals { left: String, right: ValueAst },
    GreaterThan { left: String, right: ValueAst },
    LessThan { left: String, right: ValueAst },
    GreaterOrEqual { left: String, right: ValueAst },
    LessOrEqual { left: String, right: ValueAst },
    Like { column: String, pattern: String },
    In { column: String, values: Vec<ValueAst> },
    IsNull { column: String },
    IsNotNull { column: String },
    And(Box<ConditionAst>, Box<ConditionAst>),
    Or(Box<ConditionAst>, Box<ConditionAst>),
    Not(Box<ConditionAst>),
    Subquery { column: String, operator: SubqueryOperator, query: Box<SelectAst> },
    FullTextMatch {
        column: String,
        query: String,
        compare_op: Option<String>,
        threshold: Option<stalkdb_relational::Value>,
    },
}

/// Subquery operator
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

/// Value AST
#[derive(Debug, Clone)]
pub enum ValueAst {
    Literal(stalkdb_relational::Value),
    Column { table: Option<String>, column: String },
    Subquery(Box<SelectAst>),
    Function { name: String, args: Vec<ValueAst> },
}

/// GROUP BY AST
#[derive(Debug, Clone)]
pub struct GroupByAst {
    pub columns: Vec<String>,
}

/// HAVING AST
#[derive(Debug, Clone)]
pub struct HavingAst {
    pub condition: ConditionAst,
}

/// ORDER BY AST
#[derive(Debug, Clone)]
pub struct OrderByAst {
    pub columns: Vec<OrderByColumnAst>,
}

/// ORDER BY column AST
#[derive(Debug, Clone)]
pub struct OrderByColumnAst {
    pub column: String,
    pub ascending: bool,
}

/// INSERT AST
#[derive(Debug, Clone)]
pub struct InsertAst {
    pub table: String,
    pub columns: Option<Vec<String>>,
    pub values: Vec<Vec<ValueAst>>,
}

/// UPDATE AST
#[derive(Debug, Clone)]
pub struct UpdateAst {
    pub table: String,
    pub assignments: Vec<AssignmentAst>,
    pub where_clause: Option<WhereAst>,
}

/// Assignment AST
#[derive(Debug, Clone)]
pub struct AssignmentAst {
    pub column: String,
    pub value: ValueAst,
}

/// DELETE AST
#[derive(Debug, Clone)]
pub struct DeleteAst {
    pub table: String,
    pub where_clause: Option<WhereAst>,
}

/// CREATE TABLE AST
#[derive(Debug, Clone)]
pub struct CreateTableAst {
    pub table: String,
    pub columns: Vec<ColumnDefinitionAst>,
}

/// Column definition AST
#[derive(Debug, Clone)]
pub struct ColumnDefinitionAst {
    pub name: String,
    pub data_type: DataType,
    pub nullable: bool,
    pub default: Option<ValueAst>,
}

/// DROP TABLE AST
#[derive(Debug, Clone)]
pub struct DropTableAst {
    pub table: String,
}

/// Построить AST из SQL statement
pub fn build_ast(statement: &SqlStatement) -> Result<QueryAst, String> {
    match statement {
        SqlStatement::Select(select) => {
            Ok(QueryAst::Select(build_select_ast(select)?))
        }
        SqlStatement::Insert(insert) => {
            Ok(QueryAst::Insert(build_insert_ast(insert)?))
        }
        SqlStatement::Update(update) => {
            Ok(QueryAst::Update(build_update_ast(update)?))
        }
        SqlStatement::Delete(delete) => {
            Ok(QueryAst::Delete(build_delete_ast(delete)?))
        }
        SqlStatement::CreateTable(create) => {
            Ok(QueryAst::CreateTable(build_create_table_ast(create)?))
        }
        SqlStatement::DropTable(drop) => {
            Ok(QueryAst::DropTable(build_drop_table_ast(drop)?))
        }
        SqlStatement::KeyValue(kv_stmt) => {
            Ok(QueryAst::KeyValue(kv_stmt.clone()))
        }
        SqlStatement::FullText(ft_stmt) => {
            Ok(QueryAst::FullText(ft_stmt.clone()))
        }
    }
}

/// Построить SELECT AST
fn build_select_ast(select: &SelectStatement) -> Result<SelectAst, String> {
    Ok(SelectAst {
        distinct: select.distinct,
        columns: select.columns.iter()
            .map(build_select_column_ast)
            .collect(),
        from: build_from_ast(&select.from)?,
        joins: select.joins.iter()
            .map(build_join_ast)
            .collect(),
        where_clause: select.where_clause.as_ref()
            .map(build_where_ast),
        group_by: select.group_by.as_ref()
            .map(|g| GroupByAst { columns: g.columns.clone() }),
        having: select.having.as_ref()
            .map(build_having_ast),
        order_by: select.order_by.as_ref()
            .map(build_order_by_ast),
        limit: select.limit,
        offset: select.offset,
    })
}

/// Построить SELECT column AST
fn build_select_column_ast(column: &SelectColumn) -> SelectColumnAst {
    match column {
        SelectColumn::All => SelectColumnAst::All,
        SelectColumn::Column(col) => SelectColumnAst::Column {
            table: None,
            column: col.clone(),
            alias: None,
        },
        SelectColumn::Alias { column: col, alias } => SelectColumnAst::Column {
            table: None,
            column: col.clone(),
            alias: Some(alias.clone()),
        },
        SelectColumn::AggregateFunction { function, column: col, alias } => {
            SelectColumnAst::Aggregate {
                function: function.clone(),
                column: col.clone(),
                alias: alias.clone(),
            }
        },
        SelectColumn::WindowFunction {
            function,
            column,
            partition_by,
            order_by,
            alias,
        } => SelectColumnAst::WindowFunction {
            function: function.clone(),
            column: column.clone(),
            partition_by: partition_by.clone(),
            order_by: order_by
                .iter()
                .map(|o| WindowOrderByColumnAst {
                    column: o.column.clone(),
                    ascending: o.ascending,
                })
                .collect(),
            alias: alias.clone(),
        },
        SelectColumn::MatchFunction { column, query, alias } => SelectColumnAst::Match {
            column: column.clone(),
            query: query.clone(),
            alias: alias.clone(),
        },
        SelectColumn::ScalarSubquery { query, alias } => {
            let sql = crate::sql_render::render_select_statement(query)
                .unwrap_or_else(|_| "(SELECT 1)".to_string());
            SelectColumnAst::Expression {
                expression: format!("({sql})"),
                alias: alias.clone(),
            }
        }
    }
}

/// Построить FROM AST
fn build_from_ast(from: &FromClause) -> Result<FromAst, String> {
    match from {
        FromClause::Table { name, alias } => Ok(FromAst::Table {
            name: name.clone(),
            alias: alias.clone(),
        }),
        FromClause::Subquery { query, alias } => Ok(FromAst::Subquery {
            query: Box::new(build_select_ast(query)?),
            alias: alias
                .clone()
                .unwrap_or_else(|| "subquery".to_string()),
        }),
        FromClause::KeyValueTable { name, alias } => Ok(FromAst::Table {
            name: format!("kv:{}", name),
            alias: alias.clone(),
        }),
    }
}

/// Построить JOIN AST
fn build_join_ast(join: &JoinClause) -> JoinAst {
    JoinAst {
        join_type: join.join_type.clone(),
        table: join.table.clone(),
        alias: join.alias.clone(),
        condition: match &join.condition {
            crate::sql::JoinCondition::On { left, right } => {
                JoinConditionAst::On {
                    left: left.clone(),
                    right: right.clone(),
                }
            }
            crate::sql::JoinCondition::Using(columns) => {
                JoinConditionAst::Using(columns.clone())
            }
            },
        }
    }

/// Построить WHERE AST
fn build_where_ast(where_clause: &crate::sql::WhereClause) -> WhereAst {
    WhereAst {
        condition: build_condition_ast(&where_clause.condition),
    }
}

/// Построить condition AST
fn empty_select_ast() -> SelectAst {
    SelectAst {
        distinct: false,
        columns: vec![],
        from: FromAst::Table {
            name: "_inner".to_string(),
            alias: None,
        },
        joins: vec![],
        where_clause: None,
        group_by: None,
        having: None,
        order_by: None,
        limit: None,
        offset: None,
    }
}

fn map_rel_subquery_operator(op: stalkdb_relational::subquery::SubqueryOperator) -> SubqueryOperator {
    use stalkdb_relational::subquery::SubqueryOperator as R;
    match op {
        R::Exists => SubqueryOperator::Exists,
        R::NotExists => SubqueryOperator::NotExists,
        R::In => SubqueryOperator::In,
        R::NotIn => SubqueryOperator::NotIn,
        R::Equal => SubqueryOperator::Equal,
        R::NotEqual => SubqueryOperator::NotEqual,
        R::GreaterThan => SubqueryOperator::GreaterThan,
        R::LessThan => SubqueryOperator::LessThan,
        R::GreaterOrEqual => SubqueryOperator::GreaterOrEqual,
        R::LessOrEqual => SubqueryOperator::LessOrEqual,
        R::Any => SubqueryOperator::Any,
        R::All => SubqueryOperator::All,
    }
}

/// Построить condition AST
fn build_condition_ast(condition: &stalkdb_relational::Condition) -> ConditionAst {
    match condition {
        stalkdb_relational::Condition::Equals { column, value } => {
            ConditionAst::Equals {
                left: column.clone(),
                right: ValueAst::Literal(value.clone()),
            }
        }
        stalkdb_relational::Condition::NotEquals { column, value } => {
            ConditionAst::NotEquals {
                left: column.clone(),
                right: ValueAst::Literal(value.clone()),
            }
        }
        stalkdb_relational::Condition::GreaterThan { column, value } => {
            ConditionAst::GreaterThan {
                left: column.clone(),
                right: ValueAst::Literal(value.clone()),
            }
        }
        stalkdb_relational::Condition::LessThan { column, value } => {
            ConditionAst::LessThan {
                left: column.clone(),
                right: ValueAst::Literal(value.clone()),
            }
        }
        stalkdb_relational::Condition::GreaterOrEqual { column, value } => {
            ConditionAst::GreaterOrEqual {
                left: column.clone(),
                right: ValueAst::Literal(value.clone()),
            }
        }
        stalkdb_relational::Condition::LessOrEqual { column, value } => {
            ConditionAst::LessOrEqual {
                left: column.clone(),
                right: ValueAst::Literal(value.clone()),
            }
        }
        stalkdb_relational::Condition::Like { column, pattern } => {
            ConditionAst::Like {
                column: column.clone(),
                pattern: pattern.clone(),
            }
        }
        stalkdb_relational::Condition::In { column, values } => {
            ConditionAst::In {
                column: column.clone(),
                values: values.iter()
                    .map(|v| ValueAst::Literal(v.clone()))
                    .collect(),
            }
        }
        stalkdb_relational::Condition::ColumnEquals { left, right } => {
            ConditionAst::Equals {
                left: left.clone(),
                right: ValueAst::Column {
                    table: None,
                    column: right.clone(),
                },
            }
        }
        stalkdb_relational::Condition::Subquery {
            column,
            operator,
            inner_sql,
            compare_op: _,
        } => {
            let query = match crate::sql::parse_sql(inner_sql) {
                Ok(crate::sql::SqlStatement::Select(s)) => {
                    build_select_ast(&s).unwrap_or_else(|_| empty_select_ast())
                }
                _ => empty_select_ast(),
            };
            ConditionAst::Subquery {
                column: column.clone().unwrap_or_default(),
                operator: map_rel_subquery_operator(*operator),
                query: Box::new(query),
            }
        }
        stalkdb_relational::Condition::FullTextMatch {
            column,
            query,
            compare_op,
            threshold,
        } => ConditionAst::FullTextMatch {
            column: column.clone(),
            query: query.clone(),
            compare_op: compare_op.clone(),
            threshold: threshold.clone(),
        },
        stalkdb_relational::Condition::And(left, right) => {
            ConditionAst::And(
                Box::new(build_condition_ast(left)),
                Box::new(build_condition_ast(right)),
            )
        }
        stalkdb_relational::Condition::Or(left, right) => {
            ConditionAst::Or(
                Box::new(build_condition_ast(left)),
                Box::new(build_condition_ast(right)),
            )
        }
        stalkdb_relational::Condition::Not(cond) => {
            ConditionAst::Not(Box::new(build_condition_ast(cond)))
        }
    }
}

/// Построить HAVING AST
fn build_having_ast(having: &crate::sql::HavingClause) -> HavingAst {
    HavingAst {
        condition: build_condition_ast(&having.condition),
    }
}

/// Построить ORDER BY AST
fn build_order_by_ast(order_by: &crate::sql::OrderByClause) -> OrderByAst {
    OrderByAst {
        columns: order_by.columns.iter()
            .map(|c| OrderByColumnAst {
                column: c.column.clone(),
                ascending: matches!(c.order, crate::sql::OrderDirection::Asc),
            })
            .collect(),
    }
}

/// Построить INSERT AST
fn build_insert_ast(insert: &crate::sql::InsertStatement) -> Result<InsertAst, String> {
    Ok(InsertAst {
        table: insert.table.clone(),
        columns: insert.columns.clone(),
        values: insert.values.iter()
            .map(|row| row.iter().map(|v| ValueAst::Literal(v.clone())).collect())
            .collect(),
    })
}

/// Построить UPDATE AST
fn build_update_ast(update: &crate::sql::UpdateStatement) -> Result<UpdateAst, String> {
    Ok(UpdateAst {
        table: update.table.clone(),
        assignments: update.set.iter()
            .map(|a| AssignmentAst {
                column: a.column.clone(),
                value: ValueAst::Literal(a.value.clone()),
            })
            .collect(),
        where_clause: update.where_clause.as_ref()
            .map(build_where_ast),
    })
}

/// Построить DELETE AST
fn build_delete_ast(delete: &crate::sql::DeleteStatement) -> Result<DeleteAst, String> {
    Ok(DeleteAst {
        table: delete.table.clone(),
        where_clause: delete.where_clause.as_ref()
            .map(build_where_ast),
    })
}

/// Построить CREATE TABLE AST
fn build_create_table_ast(create: &crate::sql::CreateTableStatement) -> Result<CreateTableAst, String> {
    Ok(CreateTableAst {
        table: create.table.clone(),
        columns: create.columns.iter()
            .map(|c| ColumnDefinitionAst {
                name: c.name.clone(),
                data_type: c.data_type.clone(),
                nullable: c.nullable.unwrap_or(true),
                default: None,
            })
            .collect(),
    })
}

/// Построить DROP TABLE AST
fn build_drop_table_ast(drop: &crate::sql::DropTableStatement) -> Result<DropTableAst, String> {
    Ok(DropTableAst {
        table: drop.table.clone(),
    })
}

/// Валидировать AST
pub fn validate_ast(ast: &QueryAst, database: &Database) -> Result<(), ValidationError> {
    match ast {
        QueryAst::Select(select) => validate_select_ast(select, database),
        QueryAst::Insert(insert) => validate_insert_ast(insert, database),
        QueryAst::Update(update) => validate_update_ast(update, database),
        QueryAst::Delete(delete) => validate_delete_ast(delete, database),
        QueryAst::CreateTable(create) => validate_create_table_ast(create, database),
        QueryAst::DropTable(drop) => validate_drop_table_ast(drop, database),
        QueryAst::KeyValue(_) => Ok(()), // Key-Value statements не требуют валидации через AST
        QueryAst::FullText(_) => Ok(()), // Full-Text statements не требуют валидации через AST
    }
}

/// Ошибка валидации
#[derive(Debug, Clone)]
pub enum ValidationError {
    TableNotFound(String),
    ColumnNotFound(String, String),
    InvalidType(String, DataType, DataType),
    InvalidExpression(String),
    DuplicateColumn(String),
    Other(String),
}

impl std::fmt::Display for ValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ValidationError::TableNotFound(table) => {
                write!(f, "Table not found: {}", table)
            }
            ValidationError::ColumnNotFound(table, column) => {
                write!(f, "Column {} not found in table {}", column, table)
            }
            ValidationError::InvalidType(column, expected, actual) => {
                write!(f, "Invalid type for column {}: expected {:?}, got {:?}", column, expected, actual)
            }
            ValidationError::InvalidExpression(expr) => {
                write!(f, "Invalid expression: {}", expr)
            }
            ValidationError::DuplicateColumn(column) => {
                write!(f, "Duplicate column: {}", column)
            }
            ValidationError::Other(msg) => {
                write!(f, "{}", msg)
            }
        }
    }
}

impl std::error::Error for ValidationError {}

/// Валидировать SELECT AST
fn validate_select_ast(select: &SelectAst, database: &Database) -> Result<(), ValidationError> {
    // Валидировать FROM
    validate_from_ast(&select.from, database)?;
    
    // Валидировать JOINs
    for join in &select.joins {
        if is_kv_table_ref(&join.table) {
            continue;
        }
        if database.get_table(&join.table).is_err() {
            return Err(ValidationError::TableNotFound(join.table.clone()));
        }
    }
    
    // Валидировать колонки
    for column in &select.columns {
        validate_select_column_ast(column, select, database)?;
    }
    
    // Валидировать WHERE
    if let Some(where_clause) = &select.where_clause {
        validate_condition_ast(&where_clause.condition, select, database)?;
    }
    
    // Валидировать GROUP BY
    if let Some(group_by) = &select.group_by {
        for col in &group_by.columns {
            validate_column_exists(col, select, database)?;
        }
    }
    
    // Валидировать HAVING
    if let Some(having) = &select.having {
        validate_condition_ast(&having.condition, select, database)?;
    }
    
    // Валидировать ORDER BY
    if let Some(order_by) = &select.order_by {
        for col in &order_by.columns {
            validate_column_exists(&col.column, select, database)?;
        }
    }
    
    Ok(())
}

/// Валидировать FROM AST
fn validate_from_ast(from: &FromAst, database: &Database) -> Result<(), ValidationError> {
    match from {
        FromAst::Table { name, .. } => {
            if is_kv_table_ref(name) {
                return Ok(());
            }
            database
                .get_table(name)
                .map_err(|_| ValidationError::TableNotFound(name.clone()))?;
            Ok(())
        }
        FromAst::Subquery { query, .. } => validate_select_ast(query, database),
    }
}

/// Валидировать SELECT column AST
fn validate_select_column_ast(
    column: &SelectColumnAst,
    select: &SelectAst,
    database: &Database,
) -> Result<(), ValidationError> {
    match column {
        SelectColumnAst::All => Ok(()),
        SelectColumnAst::Column { table, column: col, .. } => {
            let qualified = if let Some(t) = table {
                format!("{t}.{col}")
            } else {
                col.clone()
            };
            validate_column_exists(&qualified, select, database)
        }
        SelectColumnAst::Aggregate { column: col, .. } => {
            validate_column_exists(col, select, database)
        }
        SelectColumnAst::WindowFunction {
            column,
            partition_by,
            order_by,
            ..
        } => {
            if let Some(col) = column {
                validate_column_exists(col, select, database)?;
            }
            for col in partition_by {
                validate_column_exists(col, select, database)?;
            }
            for ob in order_by {
                validate_column_exists(&ob.column, select, database)?;
            }
            Ok(())
        }
        SelectColumnAst::Match { column, .. } => validate_column_exists(column, select, database),
        SelectColumnAst::Expression { expression, .. } => {
            validate_expression(expression, select, database)
        }
    }
}

fn split_column_ref(column: &str) -> (Option<&str>, &str) {
    column
        .rsplit_once('.')
        .map(|(table, col)| (Some(table), col))
        .unwrap_or((None, column))
}

fn is_kv_table_ref(name: &str) -> bool {
    name.starts_with("kv:")
}

fn kv_table_label(name: &str) -> &str {
    name.strip_prefix("kv:").unwrap_or(name)
}

fn validate_kv_column(col_name: &str, table_label: &str) -> Result<(), ValidationError> {
    if col_name == "key" || col_name == "value" {
        Ok(())
    } else {
        Err(ValidationError::ColumnNotFound(
            table_label.to_string(),
            col_name.to_string(),
        ))
    }
}

fn ast_column_output_name(col: &SelectColumnAst) -> Option<String> {
    match col {
        SelectColumnAst::All => None,
        SelectColumnAst::Column { column, alias, .. } => {
            Some(alias.clone().unwrap_or_else(|| column.clone()))
        }
        SelectColumnAst::Aggregate {
            function,
            column,
            alias,
        } => Some(alias.clone().unwrap_or_else(|| {
            let func = match function {
                AggregateFunction::Sum => "SUM",
                AggregateFunction::Avg => "AVG",
                AggregateFunction::Count | AggregateFunction::CountDistinct => "COUNT",
                AggregateFunction::Min => "MIN",
                AggregateFunction::Max => "MAX",
            };
            if column == "*" {
                format!("{func}(*)")
            } else {
                format!("{func}({column})")
            }
        })),
        SelectColumnAst::WindowFunction {
            function,
            column,
            alias,
            ..
        } => Some(alias.clone().unwrap_or_else(|| {
            let func_name = match function {
                WindowFunction::RowNumber => "ROW_NUMBER",
                WindowFunction::Rank => "RANK",
                WindowFunction::DenseRank => "DENSE_RANK",
                WindowFunction::Sum => "SUM",
                WindowFunction::Avg => "AVG",
                WindowFunction::Count => "COUNT",
                WindowFunction::Min => "MIN",
                WindowFunction::Max => "MAX",
            };
            if let Some(c) = column {
                format!("{func_name}({c})")
            } else {
                format!("{func_name}()")
            }
        })),
        SelectColumnAst::Match { column, query, alias } => Some(
            alias
                .clone()
                .unwrap_or_else(|| format!("MATCH({column}, '{query}')")),
        ),
        SelectColumnAst::Expression { alias, expression } => {
            alias.clone().or_else(|| Some(expression.clone()))
        }
    }
}

fn collect_from_output_columns(
    from: &FromAst,
    database: &Database,
) -> Result<Vec<String>, ValidationError> {
    match from {
        FromAst::Table { name, .. } => {
            if is_kv_table_ref(name) {
                return Ok(vec!["key".to_string(), "value".to_string()]);
            }
            let table = database
                .get_table(name)
                .map_err(|_| ValidationError::TableNotFound(name.clone()))?;
            Ok(table
                .schema
                .columns
                .iter()
                .map(|c| c.name.clone())
                .collect())
        }
        FromAst::Subquery { query, .. } => collect_select_output_columns(query, database),
    }
}

fn collect_select_output_columns(
    select: &SelectAst,
    database: &Database,
) -> Result<Vec<String>, ValidationError> {
    if select.columns.is_empty() || matches!(select.columns.first(), Some(SelectColumnAst::All)) {
        return collect_from_output_columns(&select.from, database);
    }
    select
        .columns
        .iter()
        .map(|c| {
            ast_column_output_name(c).ok_or_else(|| {
                ValidationError::Other(
                    "SELECT * output columns cannot be validated statically".to_string(),
                )
            })
        })
        .collect()
}

fn validate_column_in_subquery_output(
    col_name: &str,
    subquery: &SelectAst,
    database: &Database,
) -> Result<(), ValidationError> {
    let outputs = collect_select_output_columns(subquery, database)?;
    if outputs.iter().any(|c| c == col_name) {
        Ok(())
    } else {
        Err(ValidationError::ColumnNotFound(
            "subquery".to_string(),
            col_name.to_string(),
        ))
    }
}

fn validate_column_in_join(
    col_name: &str,
    join: &JoinAst,
    database: &Database,
) -> Result<(), ValidationError> {
    if is_kv_table_ref(&join.table) {
        validate_kv_column(col_name, kv_table_label(&join.table))
    } else {
        validate_column_in_table(col_name, &join.table, database)
    }
}

fn resolve_table_in_select<'a>(
    table_hint: Option<&str>,
    select: &'a SelectAst,
) -> Result<&'a str, ValidationError> {
    match &select.from {
        FromAst::Table { name, alias } => {
            if let Some(hint) = table_hint {
                if hint == name.as_str() || alias.as_deref() == Some(hint) {
                    return Ok(name);
                }
                for join in &select.joins {
                    if join.table == hint || join.alias.as_deref() == Some(hint) {
                        return Ok(&join.table);
                    }
                }
                return Err(ValidationError::TableNotFound(hint.to_string()));
            }
            Ok(name)
        }
        FromAst::Subquery { alias, .. } => {
            if let Some(hint) = table_hint {
                if hint == alias.as_str() {
                    return Err(ValidationError::Other(
                        "use validate_column_exists for subquery FROM columns".to_string(),
                    ));
                }
                return Err(ValidationError::TableNotFound(hint.to_string()));
            }
            Err(ValidationError::Other(
                "unqualified columns require a table FROM clause".to_string(),
            ))
        }
    }
}

/// Валидировать condition AST в контексте SELECT
fn validate_condition_ast(
    condition: &ConditionAst,
    select: &SelectAst,
    database: &Database,
) -> Result<(), ValidationError> {
    match condition {
        ConditionAst::Equals { left, .. }
        | ConditionAst::NotEquals { left, .. }
        | ConditionAst::GreaterThan { left, .. }
        | ConditionAst::LessThan { left, .. }
        | ConditionAst::GreaterOrEqual { left, .. }
        | ConditionAst::LessOrEqual { left, .. } => {
            validate_column_exists(left, select, database)
        }
        ConditionAst::Like { column, .. } => {
            validate_column_exists(column, select, database)
        }
        ConditionAst::In { column, .. } => {
            validate_column_exists(column, select, database)
        }
        ConditionAst::IsNull { column } | ConditionAst::IsNotNull { column } => {
            validate_column_exists(column, select, database)
        }
        ConditionAst::And(left, right) | ConditionAst::Or(left, right) => {
            validate_condition_ast(left, select, database)?;
            validate_condition_ast(right, select, database)
        }
        ConditionAst::Not(cond) => validate_condition_ast(cond, select, database),
        ConditionAst::Subquery { column, query, .. } => {
            validate_column_exists(column, select, database)?;
            validate_select_ast(query, database)
        }
        ConditionAst::FullTextMatch { column, .. } => {
            validate_column_exists(column, select, database)
        }
    }
}

fn validate_column_in_table(
    column: &str,
    table_name: &str,
    database: &Database,
) -> Result<(), ValidationError> {
    let (_, col_name) = split_column_ref(column);
    if col_name.is_empty() {
        return Err(ValidationError::ColumnNotFound(
            table_name.to_string(),
            column.to_string(),
        ));
    }
    let table = database
        .get_table(table_name)
        .map_err(|_| ValidationError::TableNotFound(table_name.to_string()))?;
    if table.schema.find_column_index(col_name).is_none() {
        return Err(ValidationError::ColumnNotFound(
            table_name.to_string(),
            col_name.to_string(),
        ));
    }
    Ok(())
}

fn validate_condition_for_table(
    condition: &ConditionAst,
    table_name: &str,
    database: &Database,
) -> Result<(), ValidationError> {
    match condition {
        ConditionAst::Equals { left, .. }
        | ConditionAst::NotEquals { left, .. }
        | ConditionAst::GreaterThan { left, .. }
        | ConditionAst::LessThan { left, .. }
        | ConditionAst::GreaterOrEqual { left, .. }
        | ConditionAst::LessOrEqual { left, .. } => validate_column_in_table(left, table_name, database),
        ConditionAst::Like { column, .. } => validate_column_in_table(column, table_name, database),
        ConditionAst::In { column, .. } => validate_column_in_table(column, table_name, database),
        ConditionAst::IsNull { column } | ConditionAst::IsNotNull { column } => {
            validate_column_in_table(column, table_name, database)
        }
        ConditionAst::And(left, right) | ConditionAst::Or(left, right) => {
            validate_condition_for_table(left, table_name, database)?;
            validate_condition_for_table(right, table_name, database)
        }
        ConditionAst::Not(cond) => validate_condition_for_table(cond, table_name, database),
        ConditionAst::Subquery { query, .. } => validate_select_ast(query, database),
        ConditionAst::FullTextMatch { column, .. } => {
            validate_column_in_table(column, table_name, database)
        }
    }
}

/// Валидировать простое выражение (идентификатор или `table.column`).
fn validate_expression(
    expression: &str,
    select: &SelectAst,
    database: &Database,
) -> Result<(), ValidationError> {
    let trimmed = expression.trim();
    if trimmed.is_empty() {
        return Err(ValidationError::InvalidExpression(expression.to_string()));
    }
    let is_simple_ref = trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.');
    if is_simple_ref && !trimmed.contains(' ') {
        return validate_column_exists(trimmed, select, database);
    }
    Ok(())
}

/// Проверить существование колонки в контексте SELECT
fn validate_column_exists(
    column: &str,
    select: &SelectAst,
    database: &Database,
) -> Result<(), ValidationError> {
    let (table_hint, col_name) = split_column_ref(column);
    if col_name.is_empty() {
        return Err(ValidationError::ColumnNotFound(
            "unknown".to_string(),
            column.to_string(),
        ));
    }

    if let FromAst::Subquery { query, alias } = &select.from {
        if let Some(hint) = table_hint {
            if hint == alias.as_str() {
                return validate_column_in_subquery_output(col_name, query, database);
            }
            for join in &select.joins {
                if join.table == hint || join.alias.as_deref() == Some(hint) {
                    return validate_column_in_join(col_name, join, database);
                }
            }
            return Err(ValidationError::TableNotFound(hint.to_string()));
        }
        if validate_column_in_subquery_output(col_name, query, database).is_ok() {
            return Ok(());
        }
        for join in &select.joins {
            if validate_column_in_join(col_name, join, database).is_ok() {
                return Ok(());
            }
        }
        return Err(ValidationError::ColumnNotFound(
            alias.clone(),
            col_name.to_string(),
        ));
    }

    let table_name = resolve_table_in_select(table_hint, select)?;
    if is_kv_table_ref(table_name) {
        return validate_kv_column(col_name, kv_table_label(table_name));
    }
    validate_column_in_table(col_name, table_name, database)
}

/// Валидировать INSERT AST
fn validate_insert_ast(insert: &InsertAst, database: &Database) -> Result<(), ValidationError> {
    let table = database.get_table(&insert.table)
        .map_err(|_| ValidationError::TableNotFound(insert.table.clone()))?;
    
    if let Some(columns) = &insert.columns {
        // Проверяем, что все колонки существуют
        for col in columns {
            table.schema.columns.iter()
                .find(|c| c.name == *col)
                .ok_or_else(|| ValidationError::ColumnNotFound(insert.table.clone(), col.clone()))?;
        }
    }
    
    Ok(())
}

/// Валидировать UPDATE AST
fn validate_update_ast(update: &UpdateAst, database: &Database) -> Result<(), ValidationError> {
    let _table = database.get_table(&update.table)
        .map_err(|_| ValidationError::TableNotFound(update.table.clone()))?;
    
    // Валидировать WHERE
    if let Some(where_clause) = &update.where_clause {
        validate_condition_for_table(&where_clause.condition, &update.table, database)?;
    }
    
    Ok(())
}

/// Валидировать DELETE AST
fn validate_delete_ast(delete: &DeleteAst, database: &Database) -> Result<(), ValidationError> {
    let _table = database.get_table(&delete.table)
        .map_err(|_| ValidationError::TableNotFound(delete.table.clone()))?;
    
    // Валидировать WHERE
    if let Some(where_clause) = &delete.where_clause {
        validate_condition_for_table(&where_clause.condition, &delete.table, database)?;
    }
    
    Ok(())
}

/// Валидировать CREATE TABLE AST
fn validate_create_table_ast(create: &CreateTableAst, database: &Database) -> Result<(), ValidationError> {
    // Проверяем, что таблица не существует
    if database.get_table(&create.table).is_ok() {
        return Err(ValidationError::Other(format!("Table {} already exists", create.table)));
    }
    
    // Проверяем уникальность колонок
    let mut column_names = std::collections::HashSet::new();
    for col in &create.columns {
        if !column_names.insert(&col.name) {
            return Err(ValidationError::DuplicateColumn(col.name.clone()));
        }
    }
    
    Ok(())
}

/// Валидировать DROP TABLE AST
fn validate_drop_table_ast(drop: &DropTableAst, database: &Database) -> Result<(), ValidationError> {
    database.get_table(&drop.table)
        .map_err(|_| ValidationError::TableNotFound(drop.table.clone()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sql::parse_sql;
    use stalkdb_relational::{Database, TableSchema, Column, DataType};

    #[test]
    fn test_build_select_ast() {
        let sql = "SELECT id, name FROM users";
        let statement = parse_sql(sql).unwrap();
        let ast = build_ast(&statement).unwrap();
        
        assert!(matches!(ast, QueryAst::Select(_)));
    }

    #[test]
    fn test_validate_select_ast() {
        let db = Database::new("test".to_string());
        let schema = TableSchema {
            name: "users".to_string(),
            columns: vec![
                Column { 
                    name: "id".to_string(), 
                    data_type: DataType::Int32, 
                    nullable: false,
                    default: None,
                    unique: false,
                    primary_key: false,
                },
                Column { 
                    name: "name".to_string(), 
                    data_type: DataType::Text, 
                    nullable: false,
                    default: None,
                    unique: false,
                    primary_key: false,
                },
            ],
            primary_key: None,
        };
        db.create_table(schema).unwrap();
        
        let sql = "SELECT id, name FROM users";
        let statement = parse_sql(sql).unwrap();
        let ast = build_ast(&statement).unwrap();
        
        assert!(validate_ast(&ast, &db).is_ok());
    }

    #[test]
    fn test_validate_rejects_unknown_column() {
        let db = Database::new("test".to_string());
        let schema = TableSchema {
            name: "users".to_string(),
            columns: vec![Column {
                name: "id".to_string(),
                data_type: DataType::Int32,
                nullable: false,
                default: None,
                unique: false,
                primary_key: false,
            }],
            primary_key: None,
        };
        db.create_table(schema).unwrap();

        let sql = "SELECT missing FROM users";
        let statement = parse_sql(sql).unwrap();
        let ast = build_ast(&statement).unwrap();

        assert!(validate_ast(&ast, &db).is_err());
    }

    #[test]
    fn test_build_window_ast() {
        let sql = "SELECT ROW_NUMBER() OVER (PARTITION BY id ORDER BY id) FROM users";
        let statement = parse_sql(sql).unwrap();
        let ast = build_ast(&statement).unwrap();
        if let QueryAst::Select(select) = ast {
            assert!(matches!(
                select.columns[0],
                SelectColumnAst::WindowFunction { .. }
            ));
        } else {
            panic!("expected SELECT ast");
        }
    }

    #[test]
    fn test_build_match_ast() {
        let sql = "SELECT MATCH(content, 'Rust') AS score FROM articles";
        let statement = parse_sql(sql).unwrap();
        let ast = build_ast(&statement).unwrap();
        if let QueryAst::Select(select) = ast {
            assert!(matches!(select.columns[0], SelectColumnAst::Match { .. }));
        } else {
            panic!("expected SELECT ast");
        }
    }

    #[test]
    fn test_build_subquery_from_alias() {
        let sql = "SELECT sq.id FROM (SELECT id FROM users) sq";
        let statement = parse_sql(sql).unwrap();
        let ast = build_ast(&statement).unwrap();
        if let QueryAst::Select(select) = ast {
            assert!(matches!(
                select.from,
                FromAst::Subquery { alias, .. } if alias == "sq"
            ));
        } else {
            panic!("expected SELECT ast");
        }
    }

    fn users_test_db() -> Database {
        let db = Database::new("test".to_string());
        let schema = TableSchema {
            name: "users".to_string(),
            columns: vec![
                Column {
                    name: "id".to_string(),
                    data_type: DataType::Int32,
                    nullable: false,
                    default: None,
                    unique: false,
                    primary_key: false,
                },
                Column {
                    name: "name".to_string(),
                    data_type: DataType::Text,
                    nullable: false,
                    default: None,
                    unique: false,
                    primary_key: false,
                },
            ],
            primary_key: None,
        };
        db.create_table(schema).unwrap();
        db
    }

    #[test]
    fn test_validate_subquery_from_columns() {
        let db = users_test_db();
        let sql = "SELECT sq.id, sq.name FROM (SELECT id, name FROM users) sq";
        let ast = build_ast(&parse_sql(sql).unwrap()).unwrap();
        assert!(validate_ast(&ast, &db).is_ok());
    }

    #[test]
    fn test_validate_subquery_from_missing_column() {
        let db = users_test_db();
        let sql = "SELECT sq.missing FROM (SELECT id FROM users) sq";
        let ast = build_ast(&parse_sql(sql).unwrap()).unwrap();
        assert!(validate_ast(&ast, &db).is_err());
    }

    #[test]
    fn test_validate_subquery_from_join_kv_columns() {
        let db = users_test_db();
        let sql = "SELECT sq.name, kv.value FROM (SELECT id, name FROM users) sq JOIN KV_TABLE('prefs') kv ON sq.id = kv.key";
        let ast = build_ast(&parse_sql(sql).unwrap()).unwrap();
        assert!(validate_ast(&ast, &db).is_ok());
    }
}

