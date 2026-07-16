//! Оптимизатор комбинированных запросов для StalkDB
//! Анализирует и оптимизирует запросы, использующие несколько моделей данных

use crate::sql::{SqlStatement, SelectStatement, FromClause, JoinClause, OrderDirection};
use stalkdb_core::error::{Result, StalkDBError};
use std::collections::HashMap;

/// План выполнения запроса
#[derive(Debug, Clone)]
pub struct ExecutionPlan {
    /// Шаги выполнения
    pub steps: Vec<ExecutionStep>,
    /// Оценка стоимости выполнения
    pub estimated_cost: f64,
    /// Оценка количества строк результата
    pub estimated_rows: usize,
}

/// Шаг выполнения запроса
#[derive(Debug, Clone)]
pub enum ExecutionStep {
    /// Сканирование реляционной таблицы
    ScanRelationalTable {
        table_name: String,
        filter: Option<String>,
    },
    /// Сканирование key-value таблицы
    ScanKeyValueTable {
        table_name: String,
        key_filter: Option<String>,
    },
    /// Полнотекстовый поиск
    FullTextSearch {
        index_name: String,
        query: String,
    },
    /// JOIN операция
    Join {
        left: Box<ExecutionStep>,
        right: Box<ExecutionStep>,
        join_type: JoinType,
        condition: String,
    },
    /// Фильтрация результатов
    Filter {
        input: Box<ExecutionStep>,
        condition: String,
    },
    /// Сортировка
    Sort {
        input: Box<ExecutionStep>,
        columns: Vec<String>,
        ascending: bool,
    },
    /// Группировка
    GroupBy {
        input: Box<ExecutionStep>,
        columns: Vec<String>,
    },
    /// Агрегация
    Aggregate {
        input: Box<ExecutionStep>,
        functions: Vec<String>,
    },
}

/// Тип JOIN
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JoinType {
    Inner,
    Left,
    Right,
    FullOuter,
}

/// Оптимизатор комбинированных запросов
pub struct CombinedQueryOptimizer {
    /// Статистика по таблицам (для оценки стоимости)
    table_stats: HashMap<String, TableStats>,
}

/// Статистика по таблице
#[derive(Debug, Clone)]
pub struct TableStats {
    /// Количество строк
    pub row_count: usize,
    /// Средний размер строки (в байтах)
    pub avg_row_size: usize,
    /// Наличие индексов
    pub has_indexes: bool,
}

impl CombinedQueryOptimizer {
    /// Создать новый оптимизатор
    pub fn new() -> Self {
        Self {
            table_stats: HashMap::new(),
        }
    }

    /// Оптимизировать SQL запрос
    pub fn optimize(&self, statement: &SqlStatement) -> Result<ExecutionPlan> {
        match statement {
            SqlStatement::Select(select) => self.optimize_select(select),
            _ => Err(StalkDBError::ParseError(
                "Only SELECT queries can be optimized".to_string()
            )),
        }
    }

    /// Оптимизировать SELECT запрос
    fn optimize_select(&self, select: &SelectStatement) -> Result<ExecutionPlan> {
        let mut steps = Vec::new();
        let mut estimated_cost = 0.0;

        // Шаг 1: Обработка FROM clause
        let from_step = self.optimize_from(&select.from)?;
        steps.push(from_step.clone());
        estimated_cost += self.estimate_step_cost(&from_step);
        let mut estimated_rows = self.estimate_step_rows(&from_step);

        // Шаг 2: Обработка JOIN операций
        for join in &select.joins {
            let join_step = self.optimize_join(&from_step, join)?;
            steps.push(join_step.clone());
            estimated_cost += self.estimate_step_cost(&join_step);
            estimated_rows = (estimated_rows as f64 * 0.5) as usize; // Примерная оценка
        }

        // Шаг 3: Обработка WHERE clause
        if let Some(where_clause) = &select.where_clause {
            let filter_step = ExecutionStep::Filter {
                input: Box::new(steps.last().unwrap().clone()),
                condition: format!("{:?}", where_clause.condition),
            };
            steps.push(filter_step.clone());
            estimated_cost += self.estimate_step_cost(&filter_step);
            estimated_rows = (estimated_rows as f64 * 0.3) as usize; // Примерная оценка фильтрации
        }

        // Шаг 4: Обработка GROUP BY
        if let Some(group_by) = &select.group_by {
            let group_step = ExecutionStep::GroupBy {
                input: Box::new(steps.last().unwrap().clone()),
                columns: group_by.columns.clone(),
            };
            steps.push(group_step.clone());
            estimated_cost += self.estimate_step_cost(&group_step);
            estimated_rows = (estimated_rows as f64 * 0.1) as usize; // Примерная оценка группировки
        }

        // Шаг 5: Обработка ORDER BY
        if let Some(order_by) = &select.order_by {
            let sort_step = ExecutionStep::Sort {
                input: Box::new(steps.last().unwrap().clone()),
                columns: order_by.columns.iter().map(|c| c.column.clone()).collect(),
                ascending: order_by.columns[0].order == OrderDirection::Asc,
            };
            steps.push(sort_step);
            estimated_cost += estimated_rows as f64 * 0.1; // Стоимость сортировки
        }

        Ok(ExecutionPlan {
            steps,
            estimated_cost,
            estimated_rows,
        })
    }

    /// Оптимизировать FROM clause
    fn optimize_from(&self, from: &FromClause) -> Result<ExecutionStep> {
        match from {
            FromClause::Table { name: table_name, .. } => {
                Ok(ExecutionStep::ScanRelationalTable {
                    table_name: table_name.clone(),
                    filter: None,
                })
            }
            FromClause::KeyValueTable { name: table_name, .. } => {
                Ok(ExecutionStep::ScanKeyValueTable {
                    table_name: table_name.clone(),
                    key_filter: None,
                })
            }
            FromClause::Subquery { query, .. } => {
                let subplan = self.optimize_select(query)?;
                // Используем последний шаг подзапроса
                Ok(subplan.steps.last().unwrap().clone())
            }
        }
    }

    /// Оптимизировать JOIN операцию
    fn optimize_join(
        &self,
        left: &ExecutionStep,
        join: &JoinClause,
    ) -> Result<ExecutionStep> {
        let right = match &join.table {
            table_name if table_name.starts_with("KV_TABLE") => {
                // Извлекаем имя таблицы из KV_TABLE('name')
                let table_name = table_name
                    .strip_prefix("KV_TABLE('")
                    .and_then(|s| s.strip_suffix("')"))
                    .unwrap_or(table_name);
                ExecutionStep::ScanKeyValueTable {
                    table_name: table_name.to_string(),
                    key_filter: None,
                }
            }
            table_name => {
                ExecutionStep::ScanRelationalTable {
                    table_name: table_name.clone(),
                    filter: None,
                }
            }
        };

        let join_type = match join.join_type {
            crate::sql::JoinType::Inner => JoinType::Inner,
            crate::sql::JoinType::Left => JoinType::Left,
            crate::sql::JoinType::Right => JoinType::Right,
            crate::sql::JoinType::FullOuter => JoinType::FullOuter,
        };

        let condition = match &join.condition {
            crate::sql::JoinCondition::On { left: l, right: r } => {
                format!("{} = {}", l, r)
            }
            crate::sql::JoinCondition::Using(columns) => {
                format!("USING({})", columns.join(", "))
            }
        };

        Ok(ExecutionStep::Join {
            left: Box::new(left.clone()),
            right: Box::new(right),
            join_type,
            condition,
        })
    }

    /// Оценить стоимость шага выполнения
    fn estimate_step_cost(&self, step: &ExecutionStep) -> f64 {
        match step {
            ExecutionStep::ScanRelationalTable { table_name, .. } => {
                // Базовая стоимость сканирования таблицы
                let stats = self.table_stats.get(table_name);
                if let Some(stats) = stats {
                    (stats.row_count as f64) * 0.001 // Примерная стоимость на строку
                } else {
                    1000.0 // Дефолтная стоимость
                }
            }
            ExecutionStep::ScanKeyValueTable { .. } => {
                // Key-value таблицы обычно быстрее
                100.0
            }
            ExecutionStep::FullTextSearch { .. } => {
                // Полнотекстовый поиск может быть дорогим
                500.0
            }
            ExecutionStep::Join { left, right, .. } => {
                // Стоимость JOIN зависит от размера обеих таблиц
                self.estimate_step_cost(left) + self.estimate_step_cost(right) + 200.0
            }
            ExecutionStep::Filter { input, .. } => {
                // Фильтрация добавляет небольшую стоимость
                self.estimate_step_cost(input) + 50.0
            }
            ExecutionStep::Sort { input, .. } => {
                // Сортировка зависит от количества строк входных данных
                // Оцениваем количество строк из входного шага
                let input_cost = self.estimate_step_cost(input);
                input_cost * 1.5  // Сортировка увеличивает стоимость на 50%
            }
            ExecutionStep::GroupBy { input, .. } => {
                // Группировка добавляет стоимость
                self.estimate_step_cost(input) + 100.0
            }
            ExecutionStep::Aggregate { input, .. } => {
                // Агрегация добавляет стоимость
                self.estimate_step_cost(input) + 50.0
            }
        }
    }

    /// Оценить количество строк результата шага
    fn estimate_step_rows(&self, step: &ExecutionStep) -> usize {
        match step {
            ExecutionStep::ScanRelationalTable { table_name, .. } => {
                let stats = self.table_stats.get(table_name);
                stats.map(|s| s.row_count).unwrap_or(1000)
            }
            ExecutionStep::ScanKeyValueTable { .. } => {
                // Key-value таблицы обычно меньше
                100
            }
            ExecutionStep::FullTextSearch { .. } => {
                // Полнотекстовый поиск возвращает ограниченное количество результатов
                50
            }
            ExecutionStep::Join { left, right, .. } => {
                // JOIN обычно уменьшает количество строк
                (self.estimate_step_rows(left) + self.estimate_step_rows(right)) / 2
            }
            ExecutionStep::Filter { input, .. } => {
                // Фильтрация уменьшает количество строк
                self.estimate_step_rows(input) / 3
            }
            ExecutionStep::Sort { input, .. } => {
                // Сортировка не меняет количество строк
                self.estimate_step_rows(input)
            }
            ExecutionStep::GroupBy { input, .. } => {
                // Группировка уменьшает количество строк
                self.estimate_step_rows(input) / 5
            }
            ExecutionStep::Aggregate { input: _, .. } => {
                // Агрегация обычно возвращает одну строку
                1
            }
        }
    }

    /// Обновить статистику по таблице
    pub fn update_table_stats(&mut self, table_name: String, stats: TableStats) {
        self.table_stats.insert(table_name, stats);
    }

    /// Получить статистику по таблице
    pub fn get_table_stats(&self, table_name: &str) -> Option<&TableStats> {
        self.table_stats.get(table_name)
    }
}

impl Default for CombinedQueryOptimizer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sql::parse_sql;

    #[test]
    fn test_optimize_simple_select() {
        let optimizer = CombinedQueryOptimizer::new();
        let sql = "SELECT * FROM users";
        let statement = parse_sql(sql).unwrap();
        let plan = optimizer.optimize(&statement).unwrap();
        
        assert!(!plan.steps.is_empty());
        assert!(plan.estimated_cost > 0.0);
    }

    #[test]
    fn test_optimize_select_with_join() {
        let optimizer = CombinedQueryOptimizer::new();
        let sql = "SELECT * FROM users u JOIN orders o ON u.id = o.user_id";
        let statement = parse_sql(sql).unwrap();
        let plan = optimizer.optimize(&statement).unwrap();
        
        assert!(plan.steps.len() >= 2); // FROM + JOIN
        assert!(plan.estimated_cost > 0.0);
    }

    #[test]
    fn test_optimize_select_with_keyvalue() {
        let optimizer = CombinedQueryOptimizer::new();
        let sql = "SELECT * FROM KV_TABLE('sessions')";
        let statement = parse_sql(sql).unwrap();
        let plan = optimizer.optimize(&statement).unwrap();
        
        assert!(!plan.steps.is_empty());
        if let ExecutionStep::ScanKeyValueTable { .. } = plan.steps[0] {
            // Правильный тип шага
        } else {
            panic!("Expected ScanKeyValueTable step");
        }
    }
}

