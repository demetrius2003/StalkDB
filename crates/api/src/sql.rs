//! SQL Parser для StalkDB

use nom::{
    IResult,
    bytes::complete::{tag, take_while},
    character::complete::{multispace0, multispace1, char, digit1, alphanumeric1},
    combinator::{opt, map, recognize},
    sequence::{delimited, tuple, preceded, pair},
    multi::{many0, separated_list1},
    branch::alt,
};
use stalkdb_relational::{Condition, Value, DataType};
use stalkdb_relational::subquery::SubqueryOperator;
use crate::sql_render::render_select_statement;

/// SQL Statement
#[derive(Debug, Clone)]
#[allow(clippy::large_enum_variant)]
pub enum SqlStatement {
    Select(SelectStatement),
    Insert(InsertStatement),
    Update(UpdateStatement),
    Delete(DeleteStatement),
    CreateTable(CreateTableStatement),
    DropTable(DropTableStatement),
    /// Key-Value операции
    KeyValue(KeyValueStatement),
    /// Full-Text операции
    FullText(FullTextStatement),
}

/// SQL Value type (alias for Value from relational)
pub type SqlValue = Value;

/// Key-Value statement
#[derive(Debug, Clone)]
pub enum KeyValueStatement {
    /// SET key = value [IN TABLE table_name]
    Set {
        key: String,
        value: SqlValue,
        table: Option<String>,
    },
    /// GET key [FROM TABLE table_name]
    Get {
        key: String,
        table: Option<String>,
    },
    /// DELETE key [FROM TABLE table_name]
    Delete {
        key: String,
        table: Option<String>,
    },
    /// SCAN [FROM TABLE table_name] [WHERE condition]
    Scan {
        table: Option<String>,
        condition: Option<Condition>,
    },
}

// KeyValueStatement не реализует PartialEq, так как содержит Condition, который не реализует PartialEq

/// Full-Text statement
#[derive(Debug, Clone)]
pub enum FullTextStatement {
    /// INDEX document_id INTO index_name WITH CONTENT 'content'
    Index {
        document_id: String,
        content: String,
        index_name: String,
    },
    /// SEARCH 'query' IN index_name [LIMIT n] [OFFSET m]
    Search {
        query: String,
        index_name: String,
        limit: Option<usize>,
        offset: Option<usize>,
    },
    /// DROP INDEX index_name
    DropIndex {
        index_name: String,
    },
}

/// SELECT statement
#[derive(Debug, Clone)]
pub struct SelectStatement {
    pub distinct: bool,
    pub columns: Vec<SelectColumn>,
    pub from: FromClause,
    pub joins: Vec<JoinClause>,
    pub where_clause: Option<WhereClause>,
    pub group_by: Option<GroupByClause>,
    pub having: Option<HavingClause>,
    pub order_by: Option<OrderByClause>,
    pub limit: Option<u64>,
    pub offset: Option<u64>,
}

/// FROM clause
#[derive(Debug, Clone)]
pub enum FromClause {
    Table { name: String, alias: Option<String> },
    Subquery {
        query: Box<SelectStatement>,
        alias: Option<String>,
    },
    /// Key-Value table access (KV_TABLE('table_name'))
    KeyValueTable { name: String, alias: Option<String> },
}

/// JOIN clause
#[derive(Debug, Clone)]
pub struct JoinClause {
    pub join_type: JoinType,
    pub table: String,
    pub alias: Option<String>,
    pub condition: JoinCondition,
}

/// JOIN type
#[derive(Debug, Clone, PartialEq)]
pub enum JoinType {
    Inner,
    Left,
    Right,
    FullOuter,
}

/// JOIN condition
#[derive(Debug, Clone, PartialEq)]
pub enum JoinCondition {
    On { left: String, right: String },
    Using(Vec<String>),
}

/// GROUP BY clause
#[derive(Debug, Clone, PartialEq)]
pub struct GroupByClause {
    pub columns: Vec<String>,
}

/// HAVING clause
#[derive(Debug, Clone)]
pub struct HavingClause {
    pub condition: Condition,
}

/// ORDER BY clause
#[derive(Debug, Clone, PartialEq)]
pub struct OrderByClause {
    pub columns: Vec<OrderByColumn>,
}

/// ORDER BY column
#[derive(Debug, Clone, PartialEq)]
pub struct OrderByColumn {
    pub column: String,
    pub order: OrderDirection,
}

/// ORDER direction
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum OrderDirection {
    Asc,
    Desc,
}

/// SELECT column
#[derive(Debug, Clone)]
pub enum SelectColumn {
    All,
    Column(String),
    Alias { column: String, alias: String },
    AggregateFunction {
        function: AggregateFunction,
        column: String,
        alias: Option<String>,
    },
    WindowFunction {
        function: WindowFunction,
        column: Option<String>,
        partition_by: Vec<String>,
        order_by: Vec<WindowOrderByColumn>,
        alias: Option<String>,
    },
    MatchFunction {
        column: String,
        query: String,
        alias: Option<String>,
    },
    /// Scalar subquery in SELECT list: `(SELECT …) [AS alias]`
    ScalarSubquery {
        query: Box<SelectStatement>,
        alias: Option<String>,
    },
}

/// Aggregate function
#[derive(Debug, Clone, PartialEq)]
pub enum AggregateFunction {
    Sum,
    Avg,
    Count,
    Min,
    Max,
    CountDistinct,
}

/// Window function
#[derive(Debug, Clone, PartialEq)]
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

/// Window ORDER BY column
#[derive(Debug, Clone, PartialEq)]
pub struct WindowOrderByColumn {
    pub column: String,
    pub ascending: bool,
}

/// WHERE clause
#[derive(Debug, Clone)]
pub struct WhereClause {
    pub condition: Condition,
}

/// INSERT statement
#[derive(Debug, Clone, PartialEq)]
pub struct InsertStatement {
    pub table: String,
    pub columns: Option<Vec<String>>,
    pub values: Vec<Vec<Value>>,
}

/// UPDATE statement
#[derive(Debug, Clone)]
pub struct UpdateStatement {
    pub table: String,
    pub set: Vec<Assignment>,
    pub where_clause: Option<WhereClause>,
}

/// Assignment (column = value)
#[derive(Debug, Clone, PartialEq)]
pub struct Assignment {
    pub column: String,
    pub value: Value,
}

/// DELETE statement
#[derive(Debug, Clone)]
pub struct DeleteStatement {
    pub table: String,
    pub where_clause: Option<WhereClause>,
}

/// CREATE TABLE statement
#[derive(Debug, Clone, PartialEq)]
pub struct CreateTableStatement {
    pub table: String,
    pub columns: Vec<ColumnDefinition>,
}

/// Column definition
#[derive(Debug, Clone, PartialEq)]
pub struct ColumnDefinition {
    pub name: String,
    pub data_type: DataType,
    pub nullable: Option<bool>,
}

/// DROP TABLE statement
#[derive(Debug, Clone, PartialEq)]
pub struct DropTableStatement {
    pub table: String,
}

/// Парсить SQL statement
pub fn parse_sql(input: &str) -> Result<SqlStatement, String> {
    let input = input.trim();
    match sql_statement(input) {
        Ok(("", stmt)) => Ok(stmt),
        Ok((remaining, _)) => Err(format!("Unexpected input after statement: {}", remaining)),
        Err(e) => Err(format!("Parse error: {:?}", e)),
    }
}

/// SQL statement parser
fn sql_statement(input: &str) -> IResult<&str, SqlStatement> {
    alt((
        map(select_statement, SqlStatement::Select),
        map(insert_statement, SqlStatement::Insert),
        map(update_statement, SqlStatement::Update),
        map(delete_statement, SqlStatement::Delete),
        map(create_table_statement, SqlStatement::CreateTable),
        map(drop_table_statement, SqlStatement::DropTable),
        map(keyvalue_statement, SqlStatement::KeyValue),
        map(fulltext_statement, SqlStatement::FullText),
    ))(input)
}

/// SELECT statement parser
fn select_statement(input: &str) -> IResult<&str, SelectStatement> {
    let (input, _) = tag_no_case("SELECT")(input)?;
    let (input, _) = multispace1(input)?;
    
    // Парсим DISTINCT (опционально)
    let (input, distinct) = opt(tag_no_case("DISTINCT"))(input)?;
    let distinct = distinct.is_some();
    let input = if distinct {
        let (input, _) = multispace1(input)?;
        input
    } else {
        input
    };
    
    let (input, columns) = select_columns(input)?;
    let (input, _) = multispace1(input)?;
    let (input, _) = tag_no_case("FROM")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, from) = from_clause(input)?;
    let (input, _) = multispace0(input)?;
    let (input, joins) = many0(join_clause)(input)?;
    let (input, _) = multispace0(input)?;
    let (input, where_clause) = opt(where_clause)(input)?;
    let (input, _) = multispace0(input)?;
    let (input, group_by) = opt(group_by_clause)(input)?;
    let (input, _) = multispace0(input)?;
    let (input, having) = opt(having_clause)(input)?;
    let (input, _) = multispace0(input)?;
    let (input, order_by) = opt(order_by_clause)(input)?;
    let (input, _) = multispace0(input)?;
    let (input, limit) = opt(limit_clause)(input)?;
    let (input, _) = multispace0(input)?;
    let (input, offset) = opt(offset_clause)(input)?;
    
    Ok((input, SelectStatement {
        distinct,
        columns,
        from,
        joins,
        where_clause,
        group_by,
        having,
        order_by,
        limit,
        offset,
    }))
}

/// SELECT columns parser
fn select_columns(input: &str) -> IResult<&str, Vec<SelectColumn>> {
    alt((
        map(tag("*"), |_| vec![SelectColumn::All]),
        separated_list1(
            delimited(multispace0, char(','), multispace0),
            select_column,
        ),
    ))(input)
}

/// SELECT column parser
fn select_column(input: &str) -> IResult<&str, SelectColumn> {
    alt((
        scalar_subquery_column,
        match_function_column,
        window_function_column,
        aggregate_function_column,
        simple_column,
    ))(input)
}

/// `(SELECT …) [AS alias]` in SELECT list
fn scalar_subquery_column(input: &str) -> IResult<&str, SelectColumn> {
    let (input, _) = char('(')(input)?;
    let (input, stmt) = select_statement(input)?;
    let (input, _) = char(')')(input)?;
    let (input, alias) = opt(preceded(
        multispace1,
        preceded(tag_no_case("AS"), preceded(multispace1, identifier)),
    ))(input)?;
    Ok((
        input,
        SelectColumn::ScalarSubquery {
            query: Box::new(stmt),
            alias,
        },
    ))
}

/// Simple column parser
fn simple_column(input: &str) -> IResult<&str, SelectColumn> {
    // Пытаемся распарсить table.column или table.*
    let (input, table_col) = opt(pair(
        identifier,
        preceded(char('.'), alt((
            map(tag("*"), |_| None),
            map(identifier, Some),
        ))),
    ))(input)?;
    
    if let Some((table, col)) = table_col {
        // table.column или table.*
        if let Some(col_name) = col {
            // table.column
            let (input, alias) = opt(preceded(
                multispace1,
                preceded(tag_no_case("AS"), preceded(multispace1, identifier)),
            ))(input)?;
            
            if let Some(alias) = alias {
                Ok((input, SelectColumn::Alias { column: format!("{}.{}", table, col_name), alias }))
            } else {
                Ok((input, SelectColumn::Column(format!("{}.{}", table, col_name))))
            }
        } else {
            // table.* - обрабатываем как All для этой таблицы
            // Для простоты, возвращаем как Column с именем "table.*"
            Ok((input, SelectColumn::Column(format!("{}.*", table))))
        }
    } else {
        // Обычная колонка без таблицы
        let (input, col) = identifier(input)?;
        let (input, alias) = opt(preceded(
            multispace1,
            preceded(tag_no_case("AS"), preceded(multispace1, identifier)),
        ))(input)?;
        
        if let Some(alias) = alias {
            Ok((input, SelectColumn::Alias { column: col, alias }))
        } else {
            Ok((input, SelectColumn::Column(col)))
        }
    }
}

/// Aggregate function column parser
fn aggregate_function_column(input: &str) -> IResult<&str, SelectColumn> {
    let (input, function) = aggregate_function(input)?;
    let (input, _) = char('(')(input)?;
    let (input, _) = multispace0(input)?;
    let (input, column) = alt((
        map(tag("*"), |_| "*".to_string()),
        map(identifier, |s: String| s),
    ))(input)?;
    let (input, _) = multispace0(input)?;
    let (input, _) = char(')')(input)?;
    let (input, alias) = opt(preceded(
        multispace1,
        preceded(tag_no_case("AS"), preceded(multispace1, identifier)),
    ))(input)?;
    
    Ok((input, SelectColumn::AggregateFunction {
        function,
        column,
        alias,
    }))
}

/// Aggregate function parser
fn aggregate_function(input: &str) -> IResult<&str, AggregateFunction> {
    alt((
        map(tag_no_case("SUM"), |_| AggregateFunction::Sum),
        map(tag_no_case("AVG"), |_| AggregateFunction::Avg),
        map(tag_no_case("COUNT"), |_| AggregateFunction::Count),
        map(tag_no_case("MIN"), |_| AggregateFunction::Min),
        map(tag_no_case("MAX"), |_| AggregateFunction::Max),
        map(tag_no_case("COUNT_DISTINCT"), |_| AggregateFunction::CountDistinct),
    ))(input)
}

/// Window function column parser
/// Example: ROW_NUMBER() OVER (PARTITION BY col1 ORDER BY col2)
fn window_function_column(input: &str) -> IResult<&str, SelectColumn> {
    let (input, function) = window_function(input)?;
    let (input, _) = char('(')(input)?;
    let (input, _) = multispace0(input)?;
    
    // Для некоторых функций (ROW_NUMBER, RANK, DENSE_RANK) нет аргумента
    // Для других (SUM, AVG, COUNT, MIN, MAX) есть аргумент
    let (input, column) = if matches!(function, WindowFunction::RowNumber | WindowFunction::Rank | WindowFunction::DenseRank) {
        (input, None)
    } else {
        let (input, col) = identifier(input)?;
        (input, Some(col))
    };
    
    let (input, _) = multispace0(input)?;
    let (input, _) = char(')')(input)?;
    let (input, _) = multispace1(input)?;
    let (input, _) = tag_no_case("OVER")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, _) = char('(')(input)?;
    let (input, _) = multispace0(input)?;
    
    let (input, _) = multispace0(input)?;

    // Парсим PARTITION BY (опционально)
    let (input, partition_by) = opt(window_partition_by)(input)?;
    let partition_by = partition_by.unwrap_or_default();

    let (input, _) = multispace0(input)?;

    // Парсим ORDER BY (опционально)
    let (input, order_by) = opt(window_order_by)(input)?;
    let order_by = order_by.unwrap_or_default();

    let (input, _) = multispace0(input)?;
    let (input, _) = char(')')(input)?;
    
    let (input, alias) = opt(preceded(
        multispace1,
        preceded(tag_no_case("AS"), preceded(multispace1, identifier)),
    ))(input)?;
    
    Ok((input, SelectColumn::WindowFunction {
        function,
        column,
        partition_by,
        order_by,
        alias,
    }))
}

/// Window function parser
fn window_function(input: &str) -> IResult<&str, WindowFunction> {
    alt((
        map(tag_no_case("ROW_NUMBER"), |_| WindowFunction::RowNumber),
        map(tag_no_case("RANK"), |_| WindowFunction::Rank),
        map(tag_no_case("DENSE_RANK"), |_| WindowFunction::DenseRank),
        map(tag_no_case("SUM"), |_| WindowFunction::Sum),
        map(tag_no_case("AVG"), |_| WindowFunction::Avg),
        map(tag_no_case("COUNT"), |_| WindowFunction::Count),
        map(tag_no_case("MIN"), |_| WindowFunction::Min),
        map(tag_no_case("MAX"), |_| WindowFunction::Max),
    ))(input)
}

/// Window PARTITION BY parser
fn window_partition_by(input: &str) -> IResult<&str, Vec<String>> {
    let (input, _) = tag_no_case("PARTITION")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, _) = tag_no_case("BY")(input)?;
    let (input, _) = multispace1(input)?;
    separated_list1(
        delimited(multispace0, char(','), multispace0),
        identifier,
    )(input)
}

/// Window ORDER BY parser
fn window_order_by(input: &str) -> IResult<&str, Vec<WindowOrderByColumn>> {
    let (input, _) = tag_no_case("ORDER")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, _) = tag_no_case("BY")(input)?;
    let (input, _) = multispace1(input)?;
    separated_list1(
        delimited(multispace0, char(','), multispace0),
        window_order_by_column,
    )(input)
}

/// Window ORDER BY column parser
fn window_order_by_column(input: &str) -> IResult<&str, WindowOrderByColumn> {
    let (input, column) = window_order_expression(input)?;
    let (input, direction) = opt(preceded(
        multispace1,
        alt((
            map(tag_no_case("ASC"), |_| true),
            map(tag_no_case("DESC"), |_| false),
        )),
    ))(input)?;

    Ok((
        input,
        WindowOrderByColumn {
            column,
            ascending: direction.unwrap_or(true),
        },
    ))
}

/// ORDER BY expression inside OVER (...): identifier or aggregate call.
fn window_order_expression(input: &str) -> IResult<&str, String> {
    alt((
        map(
            tuple((
                aggregate_function,
                char('('),
                multispace0,
                alt((
                    map(tag("*"), |_| "*".to_string()),
                    qualified_identifier,
                    identifier,
                )),
                multispace0,
                char(')'),
            )),
            |(function, _, _, column, _, _)| {
                let fname = match function {
                    AggregateFunction::Sum => "SUM",
                    AggregateFunction::Avg => "AVG",
                    AggregateFunction::Count => "COUNT",
                    AggregateFunction::Min => "MIN",
                    AggregateFunction::Max => "MAX",
                    AggregateFunction::CountDistinct => "COUNT_DISTINCT",
                };
                format!("{fname}({column})")
            },
        ),
        qualified_identifier,
    ))(input)
}

/// WHERE clause parser
fn where_clause(input: &str) -> IResult<&str, WhereClause> {
    let (input, _) = multispace0(input)?;
    let (input, _) = tag_no_case("WHERE")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, condition) = condition_expression(input)?;
    
    Ok((input, WhereClause { condition }))
}

/// Condition expression parser
fn condition_expression(input: &str) -> IResult<&str, Condition> {
    alt((
        and_condition,
        or_condition,
        condition_atom,
    ))(input)
}

/// Atomic WHERE condition (no AND/OR at this level).
fn condition_atom(input: &str) -> IResult<&str, Condition> {
    alt((
        exists_condition,
        in_condition,
        match_condition,
        like_condition,
        comparison_condition,
    ))(input)
}

/// `EXISTS (SELECT …)` / `NOT EXISTS (SELECT …)`
fn exists_condition(input: &str) -> IResult<&str, Condition> {
    let (input, _) = multispace0(input)?;
    let (input, not_exists) = opt(tuple((tag_no_case("NOT"), multispace1)))(input)?;
    let (input, _) = tag_no_case("EXISTS")(input)?;
    let (input, _) = multispace0(input)?;
    let (input, stmt) = parenthesized_select(input)?;
    let inner_sql = inner_sql_from_select(&stmt).map_err(|_| {
        nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Tag))
    })?;
    let operator = if not_exists.is_some() {
        SubqueryOperator::NotExists
    } else {
        SubqueryOperator::Exists
    };
    Ok((
        input,
        Condition::Subquery {
            column: None,
            operator,
            inner_sql,
            compare_op: None,
        },
    ))
}

/// `column [NOT] IN (SELECT …)`
fn in_condition(input: &str) -> IResult<&str, Condition> {
    let (input, column) = qualified_identifier(input)?;
    let (input, _) = multispace0(input)?;
    let (input, not_in) = opt(tuple((tag_no_case("NOT"), multispace1)))(input)?;
    let (input, _) = tag_no_case("IN")(input)?;
    let (input, _) = multispace0(input)?;
    let (input, stmt) = parenthesized_select(input)?;
    let inner_sql = inner_sql_from_select(&stmt).map_err(|_| {
        nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Tag))
    })?;
    let operator = if not_in.is_some() {
        SubqueryOperator::NotIn
    } else {
        SubqueryOperator::In
    };
    Ok((
        input,
        Condition::Subquery {
            column: Some(column),
            operator,
            inner_sql,
            compare_op: None,
        },
    ))
}

fn parenthesized_select(input: &str) -> IResult<&str, SelectStatement> {
    let (input, _) = multispace0(input)?;
    let (input, _) = char('(')(input)?;
    let (input, _) = multispace0(input)?;
    let (input, stmt) = select_statement(input)?;
    let (input, _) = multispace0(input)?;
    let (input, _) = char(')')(input)?;
    Ok((input, stmt))
}

fn inner_sql_from_select(stmt: &SelectStatement) -> Result<String, ()> {
    render_select_statement(stmt).map_err(|_| ())
}

fn subquery_operator_from_cmp(op: &str) -> Option<SubqueryOperator> {
    match op {
        "=" => Some(SubqueryOperator::Equal),
        "<>" | "!=" => Some(SubqueryOperator::NotEqual),
        ">" => Some(SubqueryOperator::GreaterThan),
        "<" => Some(SubqueryOperator::LessThan),
        ">=" => Some(SubqueryOperator::GreaterOrEqual),
        "<=" => Some(SubqueryOperator::LessOrEqual),
        _ => None,
    }
}

fn any_all_quantifier(input: &str) -> IResult<&str, SubqueryOperator> {
    alt((
        map(tag_no_case("ANY"), |_| SubqueryOperator::Any),
        map(tag_no_case("ALL"), |_| SubqueryOperator::All),
    ))(input)
}

/// AND condition parser
fn and_condition(input: &str) -> IResult<&str, Condition> {
    let (input, left) = condition_atom(input)?;
    let (input, _) = multispace1(input)?;
    let (input, _) = tag_no_case("AND")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, right) = condition_expression(input)?;
    
    Ok((input, Condition::And(Box::new(left), Box::new(right))))
}

/// OR condition parser
fn or_condition(input: &str) -> IResult<&str, Condition> {
    let (input, left) = condition_atom(input)?;
    let (input, _) = multispace1(input)?;
    let (input, _) = tag_no_case("OR")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, right) = condition_expression(input)?;
    
    Ok((input, Condition::Or(Box::new(left), Box::new(right))))
}

/// MATCH function column parser (for full-text search in SELECT)
/// Example: MATCH(column, 'query') AS relevance
fn match_function_column(input: &str) -> IResult<&str, SelectColumn> {
    let (input, _) = tag_no_case("MATCH")(input)?;
    let (input, _) = char('(')(input)?;
    let (input, _) = multispace0(input)?;
    let (input, column) = identifier(input)?;
    let (input, _) = multispace0(input)?;
    let (input, _) = char(',')(input)?;
    let (input, _) = multispace0(input)?;
    let (input, query_value) = string_value(input)?;
    let (input, _) = multispace0(input)?;
    let (input, _) = char(')')(input)?;
    
    // Извлекаем строку из Value::String
    if let Value::String(query_str) = query_value {
        let (input, alias) = opt(preceded(
            multispace1,
            preceded(tag_no_case("AS"), preceded(multispace1, identifier)),
        ))(input)?;
        
        Ok((input, SelectColumn::MatchFunction {
            column,
            query: query_str,
            alias,
        }))
    } else {
        Err(nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Tag)))
    }
}

/// MATCH condition parser (for full-text search in WHERE)
fn match_condition(input: &str) -> IResult<&str, Condition> {
    let (input, _) = tag_no_case("MATCH")(input)?;
    let (input, _) = char('(')(input)?;
    let (input, _) = multispace0(input)?;
    let (input, column) = identifier(input)?;
    let (input, _) = multispace0(input)?;
    let (input, _) = char(',')(input)?;
    let (input, _) = multispace0(input)?;
    let (input, query) = string_value(input)?;
    let (input, _) = multispace0(input)?;
    let (input, _) = char(')')(input)?;

    let Value::String(query_str) = query else {
        return Err(nom::Err::Error(nom::error::Error::new(
            input,
            nom::error::ErrorKind::Tag,
        )));
    };

    let (input, compare) = opt(tuple((
        multispace0,
        comparison_operator,
        multispace0,
        sql_value,
    )))(input)?;

    let (compare_op, threshold) = match compare {
        Some((_, op, _, value)) => (Some(op.to_string()), Some(value)),
        None => (None, None),
    };

    Ok((
        input,
        Condition::FullTextMatch {
            column,
            query: query_str,
            compare_op,
            threshold,
        },
    ))
}

/// LIKE condition parser
fn like_condition(input: &str) -> IResult<&str, Condition> {
    let (input, column) = identifier(input)?;
    let (input, _) = multispace0(input)?;
    let (input, _) = tag_no_case("LIKE")(input)?;
    let (input, _) = multispace0(input)?;
    let (input, pattern_value) = string_value(input)?;
    
    // Извлекаем строку из Value::String
    if let Value::String(pattern) = pattern_value {
        Ok((input, Condition::Like { column, pattern }))
    } else {
        Err(nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Tag)))
    }
}

/// Comparison condition parser
fn comparison_condition(input: &str) -> IResult<&str, Condition> {
    // Проверяем, не является ли это MATCH условием
    if input.trim_start().to_uppercase().starts_with("MATCH") {
        return Err(nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Tag)));
    }
    
    // Проверяем, не является ли это LIKE условием
    if input.trim_start().to_uppercase().contains("LIKE") {
        return Err(nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Tag)));
    }
    
    let (input, column) = qualified_identifier(input)?;
    let (input, _) = multispace0(input)?;
    let (input, op) = comparison_operator(input)?;
    let (input, _) = multispace0(input)?;

    if let Ok((input, quantifier)) = any_all_quantifier(input) {
        let compare_op = subquery_operator_from_cmp(op).ok_or_else(|| {
            nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Tag))
        })?;
        let (input, stmt) = parenthesized_select(input)?;
        let inner_sql = inner_sql_from_select(&stmt).map_err(|_| {
            nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Tag))
        })?;
        return Ok((
            input,
            Condition::Subquery {
                column: Some(column),
                operator: quantifier,
                inner_sql,
                compare_op: Some(compare_op),
            },
        ));
    }

    if input.trim_start().starts_with('(') {
        let (input, stmt) = parenthesized_select(input)?;
        let inner_sql = inner_sql_from_select(&stmt).map_err(|_| {
            nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Tag))
        })?;
        let operator = subquery_operator_from_cmp(op).ok_or_else(|| {
            nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Tag))
        })?;
        return Ok((
            input,
            Condition::Subquery {
                column: Some(column),
                operator,
                inner_sql,
                compare_op: None,
            },
        ));
    }

    if let Ok((input, value)) = sql_value(input) {
        let condition = match op {
            "=" => Condition::Equals { column, value },
            "<>" | "!=" => Condition::NotEquals { column, value },
            ">" => Condition::GreaterThan { column, value },
            "<" => Condition::LessThan { column, value },
            ">=" => Condition::GreaterOrEqual { column, value },
            "<=" => Condition::LessOrEqual { column, value },
            _ => return Err(nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Tag))),
        };
        return Ok((input, condition));
    }

    if let Ok((input, right_col)) = qualified_identifier(input) {
        if op == "=" {
            return Ok((
                input,
                Condition::ColumnEquals {
                    left: column,
                    right: right_col,
                },
            ));
        }
        if op == "<>" || op == "!=" {
            return Ok((
                input,
                Condition::Not(Box::new(Condition::ColumnEquals {
                    left: column,
                    right: right_col,
                })),
            ));
        }
    }

    Err(nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Tag)))
}

/// Comparison operator parser
fn comparison_operator(input: &str) -> IResult<&str, &str> {
    alt((
        tag(">="),
        tag("<="),
        tag("<>"),
        tag("!="),
        tag("="),
        tag(">"),
        tag("<"),
    ))(input)
}

/// SQL value parser
fn sql_value(input: &str) -> IResult<&str, Value> {
    alt((
        null_value,
        boolean_value,
        string_value,
        number_value,
    ))(input)
}

/// NULL value parser
fn null_value(input: &str) -> IResult<&str, Value> {
    map(tag_no_case("NULL"), |_| Value::Null)(input)
}

/// Boolean value parser
fn boolean_value(input: &str) -> IResult<&str, Value> {
    alt((
        map(tag_no_case("TRUE"), |_| Value::Boolean(true)),
        map(tag_no_case("FALSE"), |_| Value::Boolean(false)),
    ))(input)
}

/// String value parser
fn string_value(input: &str) -> IResult<&str, Value> {
    delimited(
        char('\''),
        map(
            take_while(|c| c != '\''),
            |s: &str| Value::String(s.to_string()),
        ),
        char('\''),
    )(input)
}

/// Number value parser
fn number_value(input: &str) -> IResult<&str, Value> {
    alt((
        map(
            recognize(tuple((
                opt(char('-')),
                digit1,
                opt(preceded(char('.'), digit1)),
            ))),
            |s: &str| {
                if s.contains('.') {
                    Value::Float64(s.parse().unwrap_or(0.0))
                } else {
                    Value::Int64(s.parse().unwrap_or(0))
                }
            },
        ),
    ))(input)
}

/// INSERT statement parser
fn insert_statement(input: &str) -> IResult<&str, InsertStatement> {
    let (input, _) = tag_no_case("INSERT")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, _) = tag_no_case("INTO")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, table) = identifier(input)?;
    let (input, _) = multispace0(input)?;
    let (input, columns) = opt(column_list)(input)?;
    let (input, _) = multispace1(input)?;
    let (input, _) = tag_no_case("VALUES")(input)?;
    let (input, _) = multispace0(input)?;
    let (input, values) = separated_list1(
        delimited(multispace0, char(','), multispace0),
        value_list,
    )(input)?;
    
    Ok((input, InsertStatement {
        table,
        columns,
        values,
    }))
}

/// Column list parser
fn column_list(input: &str) -> IResult<&str, Vec<String>> {
    delimited(
        char('('),
        separated_list1(
            delimited(multispace0, char(','), multispace0),
            identifier,
        ),
        char(')'),
    )(input)
}

/// Value list parser
fn value_list(input: &str) -> IResult<&str, Vec<Value>> {
    delimited(
        char('('),
        separated_list1(
            delimited(multispace0, char(','), multispace0),
            sql_value,
        ),
        char(')'),
    )(input)
}

/// UPDATE statement parser
fn update_statement(input: &str) -> IResult<&str, UpdateStatement> {
    let (input, _) = tag_no_case("UPDATE")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, table) = identifier(input)?;
    let (input, _) = multispace1(input)?;
    let (input, _) = tag_no_case("SET")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, set) = separated_list1(
        delimited(multispace0, char(','), multispace0),
        assignment,
    )(input)?;
    let (input, where_clause) = opt(where_clause)(input)?;
    
    Ok((input, UpdateStatement {
        table,
        set,
        where_clause,
    }))
}

/// Assignment parser
fn assignment(input: &str) -> IResult<&str, Assignment> {
    let (input, column) = identifier(input)?;
    let (input, _) = multispace0(input)?;
    let (input, _) = char('=')(input)?;
    let (input, _) = multispace0(input)?;
    let (input, value) = sql_value(input)?;
    
    Ok((input, Assignment { column, value }))
}

/// DELETE statement parser
fn delete_statement(input: &str) -> IResult<&str, DeleteStatement> {
    let (input, _) = tag_no_case("DELETE")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, _) = tag_no_case("FROM")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, table) = identifier(input)?;
    let (input, where_clause) = opt(where_clause)(input)?;
    
    Ok((input, DeleteStatement {
        table,
        where_clause,
    }))
}

/// CREATE TABLE statement parser
fn create_table_statement(input: &str) -> IResult<&str, CreateTableStatement> {
    let (input, _) = tag_no_case("CREATE")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, _) = tag_no_case("TABLE")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, table) = identifier(input)?;
    let (input, _) = multispace0(input)?;
    let (input, columns) = delimited(
        char('('),
        separated_list1(
            delimited(multispace0, char(','), multispace0),
            column_definition,
        ),
        char(')'),
    )(input)?;
    
    Ok((input, CreateTableStatement {
        table,
        columns,
    }))
}

/// Column definition parser
fn column_definition(input: &str) -> IResult<&str, ColumnDefinition> {
    let (input, name) = identifier(input)?;
    let (input, _) = multispace1(input)?;
    let (input, data_type) = data_type_parser(input)?;
    let (input, nullable) = opt(nullable_clause)(input)?;
    
    Ok((input, ColumnDefinition {
        name,
        data_type,
        nullable,
    }))
}

/// Data type parser
fn data_type_parser(input: &str) -> IResult<&str, DataType> {
    alt((
        map(tag_no_case("INT32"), |_| DataType::Int32),
        map(tag_no_case("INT64"), |_| DataType::Int64),
        map(tag_no_case("FLOAT32"), |_| DataType::Float32),
        map(tag_no_case("FLOAT64"), |_| DataType::Float64),
        map(tag_no_case("TEXT"), |_| DataType::Text),
        map(tag_no_case("BLOB"), |_| DataType::Blob),
        map(tag_no_case("DATETIME"), |_| DataType::DateTime),
        map(tag_no_case("DATE"), |_| DataType::Date),
        map(tag_no_case("TIME"), |_| DataType::Time),
        map(tag_no_case("BOOLEAN"), |_| DataType::Boolean),
        map(tag_no_case("JSON"), |_| DataType::Json),
        map(
            tuple((
                tag_no_case("STRING"),
                opt(delimited(
                    char('('),
                    digit1,
                    char(')'),
                )),
            )),
            |(_, len)| DataType::String(len.map(|l| l.parse().unwrap_or(0))),
        ),
    ))(input)
}

/// NULLABLE clause parser
fn nullable_clause(input: &str) -> IResult<&str, bool> {
    alt((
        map(tag_no_case("NOT NULL"), |_| false),
        map(tag_no_case("NULL"), |_| true),
    ))(input)
}

/// DROP TABLE statement parser
fn drop_table_statement(input: &str) -> IResult<&str, DropTableStatement> {
    let (input, _) = tag_no_case("DROP")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, _) = tag_no_case("TABLE")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, table) = identifier(input)?;
    
    Ok((input, DropTableStatement { table }))
}

/// FROM clause parser
fn from_clause(input: &str) -> IResult<&str, FromClause> {
    alt((
        subquery_from,
        map(kv_table_with_alias, |(name, alias)| FromClause::KeyValueTable { name, alias }),
        map(table_with_alias, |(name, alias)| FromClause::Table { name, alias }),
    ))(input)
}

/// `(SELECT ...) [AS] alias`
fn subquery_from(input: &str) -> IResult<&str, FromClause> {
    let (input, _) = char('(')(input)?;
    let (input, stmt) = select_statement(input)?;
    let (input, _) = char(')')(input)?;
    let (input, alias) = optional_from_alias(input)?;
    Ok((
        input,
        FromClause::Subquery {
            query: Box::new(stmt),
            alias,
        },
    ))
}

/// Optional `[AS] identifier` after a table or subquery in FROM.
fn optional_from_alias(input: &str) -> IResult<&str, Option<String>> {
    if input.is_empty() || !input.starts_with(char::is_whitespace) {
        return Ok((input, None));
    }
    let (input_after_space, _) = multispace1(input)?;
    if input_after_space.is_empty() {
        return Ok((input_after_space, None));
    }
    let input_upper = input_after_space.to_uppercase();
    let is_keyword_immediate = input_upper.starts_with("WHERE")
        || input_upper.starts_with("GROUP")
        || input_upper.starts_with("ORDER")
        || input_upper.starts_with("LIMIT")
        || input_upper.starts_with("OFFSET");
    if is_keyword_immediate {
        return Ok((input, None));
    }
    match identifier(input_after_space) {
        Ok((rest, alias)) => {
            let (rest, _) = multispace0(rest)?;
            Ok((rest, Some(alias)))
        }
        Err(_) => Ok((input, None)),
    }
}

/// Table with optional alias parser: table_name [alias]
fn table_with_alias(input: &str) -> IResult<&str, (String, Option<String>)> {
    let (input, name) = identifier(input)?;
    let (input, alias) = optional_from_alias(input)?;
    Ok((input, (name, alias)))
}

/// KV_TABLE with optional alias parser: KV_TABLE('table_name') [alias]
fn kv_table_with_alias(input: &str) -> IResult<&str, (String, Option<String>)> {
    let (input, name) = kv_table_parser(input)?;
    
    // Проверяем, есть ли пробел после имени таблицы
    let has_space = input.starts_with(char::is_whitespace);
    
    // Если вход пустой, нет алиаса
    if input.is_empty() {
        return Ok((input, (name, None)));
    }
    
    if has_space {
        // Есть пробел, пытаемся распарсить алиас
        let (input_after_space, _) = multispace1(input)?;
        
        // Если вход пустой после пробела, нет алиаса
        if input_after_space.is_empty() {
            return Ok((input_after_space, (name, None)));
        }
        
        // Проверяем, не является ли следующий токен ключевым словом (без пробела)
        // НЕ проверяем JOIN, так как алиас может быть перед JOIN
        let input_upper = input_after_space.to_uppercase();
        let is_keyword_immediate = input_upper.starts_with("WHERE")
            || input_upper.starts_with("GROUP")
            || input_upper.starts_with("ORDER")
            || input_upper.starts_with("LIMIT")
            || input_upper.starts_with("OFFSET");
        
        if is_keyword_immediate {
            // Ключевое слово следует после пробела — алиаса нет, пробел оставляем для парсера ORDER BY / WHERE
            Ok((input, (name, None)))
        } else {
            // Парсим алиас (даже если после него идёт JOIN или другое ключевое слово)
            // Алиас может быть перед JOIN, поэтому парсим его всегда, если это идентификатор
            let (input, alias) = identifier(input_after_space)?;
            // После парсинга алиаса съедаем возможный пробел
            let (input, _) = multispace0(input)?;
            Ok((input, (name, Some(alias))))
        }
    } else {
        // Нет пробела, значит это не алиас
        Ok((input, (name, None)))
    }
}

/// KV_TABLE parser: KV_TABLE('table_name')
fn kv_table_parser(input: &str) -> IResult<&str, String> {
    let (input, _) = multispace0(input)?;
    let (input, _) = tag_no_case("KV_TABLE")(input)?;
    let (input, _) = multispace0(input)?;
    let (input, _) = char('(')(input)?;
    let (input, _) = multispace0(input)?;
    let (input, table_name) = delimited(
        char('\''),
        take_while(|c: char| c != '\''),
        char('\''),
    )(input)?;
    let (input, _) = multispace0(input)?;
    let (input, _) = char(')')(input)?;
    
    Ok((input, table_name.to_string()))
}

/// JOIN clause parser
fn join_clause(input: &str) -> IResult<&str, JoinClause> {
    let (input, _) = multispace0(input)?;
    let (input, join_type) = opt(join_type_parser)(input)?;
    let (input, _) = multispace0(input)?;
    let (input, _) = tag_no_case("JOIN")(input)?;
    let (input, _) = multispace1(input)?;
    // Поддерживаем как обычные таблицы, так и KV_TABLE в JOIN
    let (input, table) = alt((
        map(kv_table_with_alias, |(name, alias)| (format!("kv:{}", name), alias)),
        table_with_alias,
    ))(input)?;
    let (input, _) = multispace0(input)?;
    let (input, condition) = join_condition(input)?;
    
    Ok((input, JoinClause {
        join_type: join_type.unwrap_or(JoinType::Inner),
        table: table.0,
        alias: table.1,
        condition,
    }))
}

/// JOIN type parser
fn join_type_parser(input: &str) -> IResult<&str, JoinType> {
    alt((
        map(tag_no_case("INNER"), |_| JoinType::Inner),
        map(tag_no_case("LEFT"), |_| JoinType::Left),
        map(tag_no_case("RIGHT"), |_| JoinType::Right),
        map(tag_no_case("FULL OUTER"), |_| JoinType::FullOuter),
    ))(input)
}

/// JOIN condition parser
fn join_condition(input: &str) -> IResult<&str, JoinCondition> {
    alt((
        join_on_condition,
        join_using_condition,
    ))(input)
}

/// JOIN ON condition parser
fn join_on_condition(input: &str) -> IResult<&str, JoinCondition> {
    let (input, _) = tag_no_case("ON")(input)?;
    let (input, _) = multispace1(input)?;
    // Парсим table.column или просто column
    let (input, left) = alt((
        map(
            pair(
                identifier,
                preceded(char('.'), identifier),
            ),
            |(table, col)| format!("{}.{}", table, col),
        ),
        map(identifier, |col| col),
    ))(input)?;
    let (input, _) = multispace0(input)?;
    let (input, _) = char('=')(input)?;
    let (input, _) = multispace0(input)?;
    // Парсим table.column или просто column для right
    let (input, right) = alt((
        map(
            pair(
                identifier,
                preceded(char('.'), identifier),
            ),
            |(table, col)| format!("{}.{}", table, col),
        ),
        map(identifier, |col| col),
    ))(input)?;
    
    Ok((input, JoinCondition::On { left, right }))
}

/// JOIN USING condition parser
fn join_using_condition(input: &str) -> IResult<&str, JoinCondition> {
    let (input, _) = tag_no_case("USING")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, columns) = delimited(
        char('('),
        separated_list1(
            delimited(multispace0, char(','), multispace0),
            identifier,
        ),
        char(')'),
    )(input)?;
    
    Ok((input, JoinCondition::Using(columns)))
}

/// GROUP BY clause parser
fn group_by_clause(input: &str) -> IResult<&str, GroupByClause> {
    let (input, _) = tag_no_case("GROUP BY")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, columns) = separated_list1(
        delimited(multispace0, char(','), multispace0),
        qualified_identifier,
    )(input)?;

    Ok((input, GroupByClause { columns }))
}

fn aggregate_function_label(col: SelectColumn) -> String {
    if let SelectColumn::AggregateFunction { function, column, .. } = col {
        let name = match function {
            AggregateFunction::Sum => "SUM",
            AggregateFunction::Avg => "AVG",
            AggregateFunction::Count => "COUNT",
            AggregateFunction::Min => "MIN",
            AggregateFunction::Max => "MAX",
            AggregateFunction::CountDistinct => "COUNT_DISTINCT",
        };
        format!("{name}({column})")
    } else {
        "AGG(?)".to_string()
    }
}

fn condition_from_comparison_op(column: String, op: &str, value: Value) -> Result<Condition, ()> {
    Ok(match op {
        "=" => Condition::Equals { column, value },
        "<>" | "!=" => Condition::NotEquals { column, value },
        ">" => Condition::GreaterThan { column, value },
        "<" => Condition::LessThan { column, value },
        ">=" => Condition::GreaterOrEqual { column, value },
        "<=" => Condition::LessOrEqual { column, value },
        _ => return Err(()),
    })
}

fn having_aggregate_comparison(input: &str) -> IResult<&str, Condition> {
    let (input, agg) = aggregate_function_column(input)?;
    let column = aggregate_function_label(agg);
    let (input, _) = multispace0(input)?;
    let (input, op) = comparison_operator(input)?;
    let (input, _) = multispace0(input)?;
    let (input, value) = sql_value(input)?;
    let condition = condition_from_comparison_op(column, op, value).map_err(|_| {
        nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Tag))
    })?;
    Ok((input, condition))
}

fn having_condition(input: &str) -> IResult<&str, Condition> {
    alt((
        map(
            tuple((
                having_aggregate_comparison,
                multispace1,
                tag_no_case("AND"),
                multispace1,
                having_condition,
            )),
            |(left, _, _, _, right)| Condition::And(Box::new(left), Box::new(right)),
        ),
        map(
            tuple((
                having_aggregate_comparison,
                multispace1,
                tag_no_case("OR"),
                multispace1,
                having_condition,
            )),
            |(left, _, _, _, right)| Condition::Or(Box::new(left), Box::new(right)),
        ),
        having_aggregate_comparison,
    ))(input)
}

/// HAVING clause parser
fn having_clause(input: &str) -> IResult<&str, HavingClause> {
    let (input, _) = tag_no_case("HAVING")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, condition) = having_condition(input)?;

    Ok((input, HavingClause { condition }))
}

/// ORDER BY clause parser
fn order_by_clause(input: &str) -> IResult<&str, OrderByClause> {
    let (input, _) = tag_no_case("ORDER BY")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, columns) = separated_list1(
        delimited(multispace0, char(','), multispace0),
        order_by_column,
    )(input)?;
    
    Ok((input, OrderByClause { columns }))
}

/// ORDER BY column parser
fn order_by_column(input: &str) -> IResult<&str, OrderByColumn> {
    let (input, column) = qualified_identifier(input)?;
    let (input, order) = opt(preceded(
        multispace1,
        alt((
            map(tag_no_case("ASC"), |_| OrderDirection::Asc),
            map(tag_no_case("DESC"), |_| OrderDirection::Desc),
        )),
    ))(input)?;
    
    Ok((input, OrderByColumn {
        column,
        order: order.unwrap_or(OrderDirection::Asc),
    }))
}

/// LIMIT clause parser
fn limit_clause(input: &str) -> IResult<&str, u64> {
    let (input, _) = multispace0(input)?;
    let (input, _) = tag_no_case("LIMIT")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, limit) = digit1(input)?;
    
    Ok((input, limit.parse().unwrap_or(0)))
}

/// OFFSET clause parser
fn offset_clause(input: &str) -> IResult<&str, u64> {
    let (input, _) = multispace0(input)?;
    let (input, _) = tag_no_case("OFFSET")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, offset) = digit1(input)?;
    
    Ok((input, offset.parse().unwrap_or(0)))
}

/// Identifier parser
fn identifier(input: &str) -> IResult<&str, String> {
    map(
        recognize(pair(
            alt((alphanumeric1, tag("_"))),
            take_while(|c: char| c.is_alphanumeric() || c == '_'),
        )),
        |s: &str| s.to_string(),
    )(input)
}

/// `table.column` или простой идентификатор
fn qualified_identifier(input: &str) -> IResult<&str, String> {
    let (input, first) = identifier(input)?;
    if let Ok((rest, _)) = char::<_, nom::error::Error<&str>>('.')(input) {
        let (input, second) = identifier(rest)?;
        Ok((input, format!("{first}.{second}")))
    } else {
        Ok((input, first))
    }
}

/// Case-insensitive tag
fn tag_no_case(tag: &'static str) -> impl Fn(&str) -> IResult<&str, &str> {
    move |input: &str| {
        let tag_lower = tag.to_lowercase();
        let input_lower = input.to_lowercase();
        
        if input_lower.starts_with(&tag_lower) {
            let len = tag.len();
            Ok((&input[len..], &input[..len]))
        } else {
            Err(nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Tag)))
        }
    }
}

/// Key-Value statement parser
fn keyvalue_statement(input: &str) -> IResult<&str, KeyValueStatement> {
    alt((
        keyvalue_set,
        keyvalue_get,
        keyvalue_delete,
        keyvalue_scan,
    ))(input)
}

/// Key-Value SET parser: SET key = value [IN TABLE table_name]
fn keyvalue_set(input: &str) -> IResult<&str, KeyValueStatement> {
    let (input, _) = tag_no_case("SET")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, key) = identifier(input)?;
    let (input, _) = multispace0(input)?;
    let (input, _) = char('=')(input)?;
    let (input, _) = multispace0(input)?;
    let (input, value) = sql_value(input)?;
    let (input, table) = opt(keyvalue_table_clause)(input)?;
    
    Ok((input, KeyValueStatement::Set {
        key,
        value,
        table,
    }))
}

/// Key-Value GET parser: GET key [FROM TABLE table_name]
fn keyvalue_get(input: &str) -> IResult<&str, KeyValueStatement> {
    let (input, _) = tag_no_case("GET")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, key) = identifier(input)?;
    let (input, table) = opt(keyvalue_from_table)(input)?;
    
    Ok((input, KeyValueStatement::Get {
        key,
        table,
    }))
}

/// Key-Value DELETE parser: DELETE key [FROM TABLE table_name]
fn keyvalue_delete(input: &str) -> IResult<&str, KeyValueStatement> {
    let (input, _) = tag_no_case("DELETE")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, key) = identifier(input)?;
    let (input, table) = opt(keyvalue_from_table)(input)?;
    
    Ok((input, KeyValueStatement::Delete {
        key,
        table,
    }))
}

/// Key-Value SCAN parser: SCAN [FROM TABLE table_name] [WHERE condition]
fn keyvalue_scan(input: &str) -> IResult<&str, KeyValueStatement> {
    let (input, _) = tag_no_case("SCAN")(input)?;
    let (input, table) = opt(keyvalue_from_table)(input)?;
    let (input, where_clause) = opt(where_clause)(input)?;
    
    Ok((input, KeyValueStatement::Scan {
        table,
        condition: where_clause.map(|w| w.condition),
    }))
}

/// Key-Value FROM TABLE clause parser: FROM TABLE table_name
fn keyvalue_from_table(input: &str) -> IResult<&str, String> {
    let (input, _) = multispace0(input)?;
    let (input, _) = tag_no_case("FROM")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, _) = tag_no_case("TABLE")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, table) = identifier(input)?;
    
    Ok((input, table))
}

/// Key-Value IN TABLE clause parser: IN TABLE table_name
fn keyvalue_table_clause(input: &str) -> IResult<&str, String> {
    let (input, _) = multispace0(input)?;
    let (input, _) = tag_no_case("IN")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, _) = tag_no_case("TABLE")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, table) = identifier(input)?;
    
    Ok((input, table))
}

/// Full-Text statement parser
fn fulltext_statement(input: &str) -> IResult<&str, FullTextStatement> {
    alt((
        fulltext_index,
        fulltext_search,
        fulltext_drop_index,
    ))(input)
}

/// Full-Text INDEX parser: INDEX document_id INTO index_name WITH CONTENT 'content'
fn fulltext_index(input: &str) -> IResult<&str, FullTextStatement> {
    let (input, _) = tag_no_case("INDEX")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, document_id) = identifier(input)?;
    let (input, _) = multispace1(input)?;
    let (input, _) = tag_no_case("INTO")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, index_name) = identifier(input)?;
    let (input, _) = multispace1(input)?;
    let (input, _) = tag_no_case("WITH")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, _) = tag_no_case("CONTENT")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, content_value) = string_value(input)?;
    
    // Извлекаем строку из Value::String
    if let Value::String(content_str) = content_value {
        Ok((input, FullTextStatement::Index {
            document_id,
            content: content_str,
            index_name,
        }))
    } else {
        Err(nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Tag)))
    }
}

/// Full-Text SEARCH parser: SEARCH 'query' IN index_name [LIMIT n] [OFFSET m]
fn fulltext_search(input: &str) -> IResult<&str, FullTextStatement> {
    let (input, _) = tag_no_case("SEARCH")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, query_value) = string_value(input)?;
    let (input, _) = multispace1(input)?;
    let (input, _) = tag_no_case("IN")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, index_name) = identifier(input)?;
    let (input, limit) = opt(limit_clause)(input)?;
    let (input, offset) = opt(offset_clause)(input)?;
    
    // Извлекаем строку из Value::String
    if let Value::String(query_str) = query_value {
        Ok((input, FullTextStatement::Search {
            query: query_str,
            index_name,
            limit: limit.map(|l| l as usize),
            offset: offset.map(|o| o as usize),
        }))
    } else {
        Err(nom::Err::Error(nom::error::Error::new(input, nom::error::ErrorKind::Tag)))
    }
}

/// Full-Text DROP INDEX parser: DROP INDEX index_name
fn fulltext_drop_index(input: &str) -> IResult<&str, FullTextStatement> {
    let (input, _) = tag_no_case("DROP")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, _) = tag_no_case("INDEX")(input)?;
    let (input, _) = multispace1(input)?;
    let (input, index_name) = identifier(input)?;
    
    Ok((input, FullTextStatement::DropIndex {
        index_name,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_select() {
        let sql = "SELECT * FROM users";
        let result = parse_sql(sql).unwrap();
        assert!(matches!(result, SqlStatement::Select(_)));
    }

    #[test]
    fn test_parse_select_with_where() {
        let sql = "SELECT id, name FROM users WHERE id = 1";
        let result = parse_sql(sql).unwrap();
        assert!(matches!(result, SqlStatement::Select(_)));
    }

    #[test]
    fn test_parse_insert() {
        let sql = "INSERT INTO users (id, name) VALUES (1, 'John')";
        let result = parse_sql(sql).unwrap();
        assert!(matches!(result, SqlStatement::Insert(_)));
    }

    #[test]
    fn test_parse_update() {
        let sql = "UPDATE users SET name = 'Jane' WHERE id = 1";
        let result = parse_sql(sql).unwrap();
        assert!(matches!(result, SqlStatement::Update(_)));
    }

    #[test]
    fn test_parse_delete() {
        let sql = "DELETE FROM users WHERE id = 1";
        let result = parse_sql(sql).unwrap();
        assert!(matches!(result, SqlStatement::Delete(_)));
    }

    #[test]
    fn test_parse_create_table() {
        let sql = "CREATE TABLE users (id INT32, name TEXT)";
        let result = parse_sql(sql).unwrap();
        assert!(matches!(result, SqlStatement::CreateTable(_)));
    }

    #[test]
    fn test_parse_select_with_match() {
        let sql = "SELECT * FROM documents WHERE MATCH(content, 'search query')";
        let result = parse_sql(sql).unwrap();
        if let SqlStatement::Select(select) = result {
            assert!(select.where_clause.is_some());
        } else {
            panic!("Expected SELECT statement");
        }
    }

    #[test]
    fn test_parse_where_match_comparison() {
        let sql = "SELECT id FROM articles WHERE MATCH(content, 'Rust') > 0";
        let result = parse_sql(sql).unwrap();
        if let SqlStatement::Select(select) = result {
            let wc = select.where_clause.expect("WHERE");
            assert!(matches!(
                wc.condition,
                Condition::FullTextMatch { .. }
            ));
        } else {
            panic!("Expected SELECT");
        }
    }

    #[test]
    fn test_parse_select_with_match_order_by_alias() {
        let sql = "SELECT id, MATCH(content, 'Rust') AS relevance FROM articles ORDER BY relevance DESC";
        let result = parse_sql(sql).unwrap();
        if let SqlStatement::Select(select) = result {
            let order_by = select.order_by.expect("ORDER BY should be parsed");
            assert_eq!(order_by.columns.len(), 1);
            assert_eq!(order_by.columns[0].column, "relevance");
            assert_eq!(order_by.columns[0].order, OrderDirection::Desc);
        } else {
            panic!("Expected SELECT statement");
        }
    }

    #[test]
    fn test_parse_select_with_qualified_order_by() {
        let sql = "SELECT sq.dept FROM t sq GROUP BY sq.dept ORDER BY sq.dept";
        let result = parse_sql(sql).unwrap();
        if let SqlStatement::Select(select) = result {
            let order_by = select.order_by.expect("ORDER BY should be parsed");
            assert_eq!(order_by.columns.len(), 1);
            assert_eq!(order_by.columns[0].column, "sq.dept");
        } else {
            panic!("Expected SELECT statement");
        }
    }

    #[test]
    fn test_parse_select_with_keyvalue_table() {
        let sql = "SELECT * FROM KV_TABLE('sessions')";
        let result = parse_sql(sql).unwrap();
        if let SqlStatement::Select(select) = result {
            match select.from {
                FromClause::KeyValueTable { name: table_name, .. } => {
                    assert_eq!(table_name, "sessions");
                }
                _ => panic!("Expected KeyValueTable, got {:?}", select.from),
            }
        } else {
            panic!("Expected SELECT statement");
        }
    }

    #[test]
    fn test_parse_select_with_keyvalue_join() {
        let sql = "SELECT u.*, kv.value FROM users u JOIN KV_TABLE('sessions') kv ON u.id = kv.key";
        let result = parse_sql(sql).unwrap();
        if let SqlStatement::Select(select) = result {
            assert!(!select.joins.is_empty());
        } else {
            panic!("Expected SELECT statement");
        }
    }

    #[test]
    fn test_parse_keyvalue_set() {
        let sql = "SET key1 = 'value1' IN TABLE sessions";
        let result = parse_sql(sql).unwrap();
        if let SqlStatement::KeyValue(KeyValueStatement::Set { key, value: _, table }) = result {
            assert_eq!(key, "key1");
            assert_eq!(table, Some("sessions".to_string()));
        } else {
            panic!("Expected KeyValue SET statement");
        }
    }

    #[test]
    fn test_parse_keyvalue_get() {
        let sql = "GET key1 FROM TABLE sessions";
        let result = parse_sql(sql).unwrap();
        if let SqlStatement::KeyValue(KeyValueStatement::Get { key, table }) = result {
            assert_eq!(key, "key1");
            assert_eq!(table, Some("sessions".to_string()));
        } else {
            panic!("Expected KeyValue GET statement");
        }
    }

    #[test]
    fn test_parse_fulltext_index() {
        let sql = "INDEX doc1 INTO my_index WITH CONTENT 'some text content'";
        let result = parse_sql(sql).unwrap();
        if let SqlStatement::FullText(FullTextStatement::Index { document_id, content, index_name }) = result {
            assert_eq!(document_id, "doc1");
            assert_eq!(index_name, "my_index");
            assert_eq!(content, "some text content");
        } else {
            panic!("Expected FullText INDEX statement");
        }
    }

    #[test]
    fn test_parse_window_function() {
        let sql = "SELECT ROW_NUMBER() OVER (ORDER BY id) FROM users";
        let result = parse_sql(sql);
        assert!(result.is_ok(), "parse failed: {:?}", result.err());
    }

    #[test]
    fn test_parse_window_partition_and_order() {
        let col = "ROW_NUMBER() OVER (PARTITION BY id ORDER BY id)";
        let parsed = select_column(col);
        assert!(parsed.is_ok(), "column parse failed: {:?}", parsed.err());
        let sql = "SELECT ROW_NUMBER() OVER (PARTITION BY id ORDER BY id) FROM users";
        let result = parse_sql(sql);
        assert!(result.is_ok(), "parse failed: {:?}", result.err());
    }

    #[test]
    fn test_parse_window_order_by_aggregate() {
        let sql = "SELECT dept, SUM(salary) AS total, ROW_NUMBER() OVER (ORDER BY SUM(salary)) AS rn FROM staff GROUP BY dept";
        let result = parse_sql(sql);
        assert!(result.is_ok(), "parse failed: {:?}", result.err());
        if let Ok(SqlStatement::Select(select)) = result {
            if let SelectColumn::WindowFunction { order_by, .. } = &select.columns[2] {
                assert_eq!(order_by[0].column, "SUM(salary)");
            } else {
                panic!("expected window column");
            }
        }
    }

    #[test]
    fn test_parse_subquery_from_with_alias() {
        let sql = "SELECT * FROM (SELECT id FROM users) u";
        let result = parse_sql(sql).unwrap();
        if let SqlStatement::Select(select) = result {
            match select.from {
                FromClause::Subquery { alias, .. } => assert_eq!(alias.as_deref(), Some("u")),
                other => panic!("expected subquery FROM, got {other:?}"),
            }
        } else {
            panic!("Expected SELECT statement");
        }
    }

    #[test]
    fn test_parse_join_preserves_alias() {
        let sql = "SELECT * FROM users u JOIN orders o ON u.id = o.user_id";
        let result = parse_sql(sql).unwrap();
        if let SqlStatement::Select(select) = result {
            assert_eq!(select.joins.len(), 1);
            assert_eq!(select.joins[0].alias.as_deref(), Some("o"));
        } else {
            panic!("Expected SELECT statement");
        }
    }

    #[test]
    fn test_parse_where_exists() {
        use stalkdb_relational::Condition;
        use stalkdb_relational::subquery::SubqueryOperator;
        let sql = "SELECT id FROM users WHERE EXISTS (SELECT 1 FROM orders WHERE orders.user_id = users.id)";
        let result = parse_sql(sql).unwrap();
        if let SqlStatement::Select(select) = result {
            let wc = select.where_clause.expect("where");
            match wc.condition {
                Condition::Subquery {
                    column,
                    operator,
                    inner_sql,
                    compare_op: None,
                } => {
                    assert!(column.is_none());
                    assert_eq!(operator, SubqueryOperator::Exists);
                    assert!(inner_sql.contains("orders"));
                }
                other => panic!("expected subquery condition, got {other:?}"),
            }
        } else {
            panic!("expected select");
        }
    }

    #[test]
    fn test_parse_where_in_subquery() {
        use stalkdb_relational::Condition;
        use stalkdb_relational::subquery::SubqueryOperator;
        let sql = "SELECT id FROM users WHERE id IN (SELECT user_id FROM orders)";
        let result = parse_sql(sql).unwrap();
        if let SqlStatement::Select(select) = result {
            match select.where_clause.unwrap().condition {
                Condition::Subquery {
                    column,
                    operator,
                    ..
                } => {
                    assert_eq!(column.as_deref(), Some("id"));
                    assert_eq!(operator, SubqueryOperator::In);
                }
                other => panic!("expected IN subquery, got {other:?}"),
            }
        } else {
            panic!("expected select");
        }
    }

    #[test]
    fn test_parse_scalar_subquery_in_select() {
        let sql = "SELECT id, (SELECT MAX(id) FROM orders) AS max_id FROM users";
        let stmt = parse_sql(sql).expect("parse");
        match stmt {
            SqlStatement::Select(select) => {
                assert_eq!(select.columns.len(), 2);
                assert!(matches!(
                    select.columns[1],
                    SelectColumn::ScalarSubquery { .. }
                ));
            }
            _ => panic!("expected select"),
        }
    }

    #[test]
    fn test_parse_where_any_subquery() {
        use stalkdb_relational::Condition;
        use stalkdb_relational::subquery::SubqueryOperator;
        let sql = "SELECT id FROM users WHERE score > ANY (SELECT amount FROM orders)";
        let result = parse_sql(sql).unwrap();
        if let SqlStatement::Select(select) = result {
            match select.where_clause.unwrap().condition {
                Condition::Subquery {
                    column,
                    operator,
                    compare_op,
                    ..
                } => {
                    assert_eq!(column.as_deref(), Some("score"));
                    assert_eq!(operator, SubqueryOperator::Any);
                    assert_eq!(compare_op, Some(SubqueryOperator::GreaterThan));
                }
                other => panic!("expected ANY subquery, got {other:?}"),
            }
        } else {
            panic!("expected select");
        }
    }
}

