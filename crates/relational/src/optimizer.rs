//! Оптимизатор запросов для реляционного движка

use crate::row::Value;
use crate::error::Result;
use crate::index::{IndexManager, IndexType};
use crate::filter::Filter;
use std::collections::HashMap;

/// План выполнения запроса
#[derive(Debug, Clone)]
pub struct QueryPlan {
    pub steps: Vec<PlanStep>,
    pub estimated_cost: f64,
}

/// Шаг плана выполнения
#[derive(Debug, Clone)]
pub enum PlanStep {
    /// Полное сканирование таблицы
    FullTableScan {
        table_name: String,
        estimated_rows: usize,
    },
    /// Использование индекса
    IndexScan {
        table_name: String,
        index_name: String,
        index_type: IndexType,
        condition: IndexCondition,
        estimated_rows: usize,
    },
    /// Фильтрация
    Filter {
        filter: Filter,
        estimated_rows: usize,
    },
    /// JOIN
    Join {
        join_type: JoinType,
        left_table: String,
        right_table: String,
        condition: JoinCondition,
        estimated_rows: usize,
    },
    /// Сортировка
    Sort {
        columns: Vec<String>,
        estimated_cost: f64,
    },
    /// Агрегация
    Aggregate {
        group_by: Option<Vec<String>>,
        aggregates: Vec<String>,
        estimated_rows: usize,
    },
}

/// Условие для использования индекса
#[derive(Debug, Clone)]
pub enum IndexCondition {
    /// Точное совпадение
    Equals(Value),
    /// Диапазон
    Range {
        min: Option<Value>,
        max: Option<Value>,
    },
    /// Множество значений
    In(Vec<Value>),
}

/// Тип JOIN
#[derive(Debug, Clone, Copy)]
pub enum JoinType {
    Inner,
    Left,
    Right,
    FullOuter,
}

/// Условие JOIN
#[derive(Debug, Clone)]
pub struct JoinCondition {
    pub left_column: String,
    pub right_column: String,
}

/// Оптимизатор запросов
pub struct QueryOptimizer {
    table_stats: HashMap<String, TableStats>,
}

/// Статистика таблицы
#[derive(Debug, Clone)]
pub struct TableStats {
    pub row_count: usize,
    pub column_stats: HashMap<String, ColumnStats>,
}

/// Статистика колонки
#[derive(Debug, Clone)]
pub struct ColumnStats {
    pub distinct_count: usize,
    pub null_count: usize,
    pub min_value: Option<Value>,
    pub max_value: Option<Value>,
}

impl QueryOptimizer {
    pub fn new() -> Self {
        Self {
            table_stats: HashMap::new(),
        }
    }

    /// Оптимизировать запрос
    pub fn optimize(
        &self,
        table_name: &str,
        filter: Option<&Filter>,
        index_manager: &IndexManager,
        available_indexes: &HashMap<String, (IndexType, usize)>,
    ) -> Result<QueryPlan> {
        let mut steps = Vec::new();
        let mut total_cost = 0.0;

        // Получаем статистику таблицы
        let table_stats = self.table_stats.get(table_name);
        let estimated_rows = table_stats
            .map(|s| s.row_count)
            .unwrap_or(1000); // Дефолтная оценка

        // Пытаемся использовать индекс
        if let Some(filter) = filter {
            if let Some((best_index, condition)) = self.choose_best_index(
                filter,
                available_indexes,
                index_manager,
            )? {
                let index_type = available_indexes[&best_index].0;
                let estimated_index_rows = self.estimate_index_rows(
                    &condition,
                    table_stats,
                    &best_index,
                );

                steps.push(PlanStep::IndexScan {
                    table_name: table_name.to_string(),
                    index_name: best_index,
                    index_type,
                    condition,
                    estimated_rows: estimated_index_rows,
                });

                total_cost += self.estimate_index_cost(estimated_index_rows, index_type);
            } else {
                // Полное сканирование таблицы
                steps.push(PlanStep::FullTableScan {
                    table_name: table_name.to_string(),
                    estimated_rows,
                });
                total_cost += self.estimate_scan_cost(estimated_rows);

                // Затем фильтрация
                steps.push(PlanStep::Filter {
                    filter: filter.clone(),
                    estimated_rows: self.estimate_filtered_rows(filter, estimated_rows),
                });
                total_cost += self.estimate_filter_cost(estimated_rows);
            }
        } else {
            // Нет фильтра - полное сканирование
            steps.push(PlanStep::FullTableScan {
                table_name: table_name.to_string(),
                estimated_rows,
            });
            total_cost += self.estimate_scan_cost(estimated_rows);
        }

        Ok(QueryPlan {
            steps,
            estimated_cost: total_cost,
        })
    }

    /// Выбрать лучший индекс для фильтра
    fn choose_best_index(
        &self,
        filter: &Filter,
        available_indexes: &HashMap<String, (IndexType, usize)>,
        _index_manager: &IndexManager,
    ) -> Result<Option<(String, IndexCondition)>> {
        // Упрощённая версия - выбираем первый подходящий индекс
        // В реальной реализации нужно анализировать фильтр и выбирать оптимальный
        
        for (index_name, (index_type, column_index)) in available_indexes {
            if let Some(condition) = self.extract_index_condition(filter, *column_index)? {
                // Проверяем, подходит ли индекс для этого условия
                match (index_type, &condition) {
                    (IndexType::Hash, IndexCondition::Equals(_)) => {
                        return Ok(Some((index_name.clone(), condition)));
                    }
                    (IndexType::BTree, _) => {
                        return Ok(Some((index_name.clone(), condition)));
                    }
                    _ => continue,
                }
            }
        }

        Ok(None)
    }

    /// Извлечь условие для индекса из фильтра
    fn extract_index_condition(
        &self,
        filter: &Filter,
        column_index: usize,
    ) -> Result<Option<IndexCondition>> {
        use crate::query::Condition;

        let matches_index = |condition_column: &str| -> bool {
            filter
                .schema
                .find_column_index(condition_column)
                .is_some_and(|idx| idx == column_index)
        };
        
        match &filter.condition {
            Condition::Equals { column, value } => {
                if matches_index(column) {
                    Ok(Some(IndexCondition::Equals(value.clone())))
                } else {
                    Ok(None)
                }
            }
            Condition::GreaterThan { column, value } => {
                if matches_index(column) {
                    Ok(Some(IndexCondition::Range {
                        min: Some(value.clone()),
                        max: None,
                    }))
                } else {
                    Ok(None)
                }
            }
            Condition::LessThan { column, value } => {
                if matches_index(column) {
                    Ok(Some(IndexCondition::Range {
                        min: None,
                        max: Some(value.clone()),
                    }))
                } else {
                    Ok(None)
                }
            }
            Condition::In { column, values } => {
                if matches_index(column) {
                    Ok(Some(IndexCondition::In(values.clone())))
                } else {
                    Ok(None)
                }
            }
            _ => Ok(None),
        }
    }

    /// Оценить количество строк после использования индекса
    fn estimate_index_rows(
        &self,
        condition: &IndexCondition,
        table_stats: Option<&TableStats>,
        _index_name: &str,
    ) -> usize {
        match condition {
            IndexCondition::Equals(_) => {
                // Для точного совпадения ожидаем 1 строку (или немного больше)
                1
            }
            IndexCondition::Range { min: _, max: _ } => {
                // Оценка на основе статистики
                if let Some(stats) = table_stats {
                    // Упрощённая оценка: 10% от общего количества строк
                    stats.row_count / 10
                } else {
                    100
                }
            }
            IndexCondition::In(values) => {
                values.len()
            }
        }
    }

    /// Оценить стоимость сканирования
    fn estimate_scan_cost(&self, row_count: usize) -> f64 {
        // Стоимость = количество строк * стоимость чтения одной строки
        row_count as f64 * 1.0
    }

    /// Оценить стоимость использования индекса
    fn estimate_index_cost(&self, row_count: usize, index_type: IndexType) -> f64 {
        match index_type {
            IndexType::Hash => {
                // Hash индекс: O(1) поиск + чтение строк
                1.0 + row_count as f64 * 0.5
            }
            IndexType::BTree => {
                // B-tree индекс: O(log n) поиск + чтение строк
                (row_count as f64).log2() + row_count as f64 * 0.5
            }
        }
    }

    /// Оценить стоимость фильтрации
    fn estimate_filter_cost(&self, row_count: usize) -> f64 {
        // Стоимость фильтрации пропорциональна количеству строк
        row_count as f64 * 0.1
    }

    /// Оценить количество строк после фильтрации
    fn estimate_filtered_rows(&self, _filter: &Filter, total_rows: usize) -> usize {
        // Упрощённая оценка: 10% строк проходят фильтр
        total_rows / 10
    }

    /// Обновить статистику таблицы
    pub fn update_table_stats(&mut self, table_name: String, stats: TableStats) {
        self.table_stats.insert(table_name, stats);
    }
}

impl Default for QueryOptimizer {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::filter::Filter;
    use crate::query::Condition;
    use crate::index::IndexManager;
    use crate::table::TableSchema;
    use crate::column::{Column, DataType};

    #[test]
    fn test_optimize_with_index() {
        let optimizer = QueryOptimizer::new();
        let index_manager = IndexManager::new();
        
        let mut available_indexes = HashMap::new();
        available_indexes.insert("idx_id".to_string(), (IndexType::Hash, 0));
        
        let schema = TableSchema::new(
            "test_table".to_string(),
            vec![Column::new("id".to_string(), DataType::Int32)],
        );
        
        let filter = Filter {
            condition: Condition::Equals {
                column: "id".to_string(),
                value: Value::Int32(1),
            },
            schema,
        };
        
        let plan = optimizer.optimize(
            "test_table",
            Some(&filter),
            &index_manager,
            &available_indexes,
        ).unwrap();
        
        assert!(!plan.steps.is_empty());
    }

    #[test]
    fn test_optimize_without_index() {
        let optimizer = QueryOptimizer::new();
        let index_manager = IndexManager::new();
        
        let schema = TableSchema::new(
            "test_table".to_string(),
            vec![Column::new("name".to_string(), DataType::String(None))],
        );
        
        let filter = Filter {
            condition: Condition::Equals {
                column: "name".to_string(),
                value: Value::String("test".to_string()),
            },
            schema,
        };
        
        let plan = optimizer.optimize(
            "test_table",
            Some(&filter),
            &index_manager,
            &HashMap::new(),
        ).unwrap();
        
        // Должен быть FullTableScan
        match &plan.steps[0] {
            PlanStep::FullTableScan { .. } => {}
            _ => panic!("Expected FullTableScan"),
        }
    }

    #[test]
    fn test_optimize_index_skipped_when_column_mismatch() {
        let optimizer = QueryOptimizer::new();
        let index_manager = IndexManager::new();

        let mut available_indexes = HashMap::new();
        available_indexes.insert("idx_id".to_string(), (IndexType::Hash, 0));

        let schema = TableSchema::new(
            "test_table".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("name".to_string(), DataType::String(None)),
            ],
        );

        let filter = Filter {
            condition: Condition::Equals {
                column: "name".to_string(),
                value: Value::String("alice".to_string()),
            },
            schema,
        };

        let plan = optimizer
            .optimize(
                "test_table",
                Some(&filter),
                &index_manager,
                &available_indexes,
            )
            .unwrap();

        match &plan.steps[0] {
            PlanStep::FullTableScan { .. } => {}
            PlanStep::IndexScan { .. } => panic!("index on id must not be used for name filter"),
            _ => panic!("Expected FullTableScan"),
        }
    }
}

