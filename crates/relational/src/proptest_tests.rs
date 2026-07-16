//! Property-based тесты для реляционного движка

#[cfg(test)]
#[allow(clippy::module_inception, dead_code, unused_doc_comments)]
mod proptest_tests {
    use proptest::prelude::*;
    use crate::table::{Table, TableSchema};
    use crate::row::Value;
    use crate::column::{Column, DataType};

    use std::collections::HashMap;

    /// Генератор для Value
    fn value_strategy() -> impl Strategy<Value = Value> {
        prop_oneof![
            any::<i32>().prop_map(Value::Int32),
            any::<i64>().prop_map(Value::Int64),
            any::<f64>().prop_map(Value::Float64),
            any::<String>().prop_map(Value::String),
            any::<bool>().prop_map(Value::Boolean),
            Just(Value::Null),
        ]
    }

    /// Генератор для строки значений
    fn values_strategy(size: usize) -> impl Strategy<Value = Vec<Value>> {
        prop::collection::vec(value_strategy(), size)
    }

    /// Property: вставка и получение строки должны быть идемпотентными
    proptest! {
        #[test]
        fn prop_insert_get_idempotent(
            id in any::<i64>(),
            name in ".+",
            value in any::<i32>()
        ) {
            let schema = TableSchema::new(
                "test".to_string(),
                vec![
                    Column::new("id".to_string(), DataType::Int64),
                    Column::new("name".to_string(), DataType::String(Some(100))),
                    Column::new("value".to_string(), DataType::Int32),
                ],
            );
            let table = Table::new(schema);
            
            let values = vec![
                Value::Int64(id),
                Value::String(name.clone()),
                Value::Int32(value),
            ];
            
            let row_id = table.insert(values.clone()).unwrap();
            let retrieved = table.get(row_id).unwrap().expect("row must exist");
            
            // Проверяем, что полученные значения соответствуют вставленным
            prop_assert_eq!(&retrieved.values[0], &Value::Int64(id));
            prop_assert_eq!(&retrieved.values[1], &Value::String(name));
            prop_assert_eq!(&retrieved.values[2], &Value::Int32(value));
        }

        /// Property: множественные вставки должны сохранять все строки
        #[test]
        fn prop_multiple_inserts_preserve_all(
            rows in prop::collection::vec(
                (any::<i64>(), ".+", any::<i32>()),
                1..100
            )
        ) {
            let schema = TableSchema::new(
                "test".to_string(),
                vec![
                    Column::new("id".to_string(), DataType::Int64),
                    Column::new("name".to_string(), DataType::String(Some(100))),
                    Column::new("value".to_string(), DataType::Int32),
                ],
            );
            let table = Table::new(schema);
            
            let mut row_ids = Vec::new();
            for (id, name, value) in &rows {
                let values = vec![
                    Value::Int64(*id),
                    Value::String(name.clone()),
                    Value::Int32(*value),
                ];
                let row_id = table.insert(values).unwrap();
                row_ids.push((row_id, *id, name.clone(), *value));
            }
            
            // Проверяем, что все строки можно получить
            for (row_id, id, name, value) in &row_ids {
                let retrieved = table.get(*row_id).unwrap().expect("row must exist");
                prop_assert_eq!(&retrieved.values[0], &Value::Int64(*id));
                prop_assert_eq!(&retrieved.values[1], &Value::String(name.clone()));
                prop_assert_eq!(&retrieved.values[2], &Value::Int32(*value));
            }
            
            // Проверяем, что количество строк правильное
            let all_rows = table.get_all().unwrap();
            prop_assert_eq!(all_rows.len(), rows.len());
        }

        /// Property: удаление строки должно удалять её
        #[test]
        fn prop_delete_removes_row(
            id in any::<i64>(),
            name in ".+",
            value in any::<i32>()
        ) {
            let schema = TableSchema::new(
                "test".to_string(),
                vec![
                    Column::new("id".to_string(), DataType::Int64),
                    Column::new("name".to_string(), DataType::String(Some(100))),
                    Column::new("value".to_string(), DataType::Int32),
                ],
            );
            let table = Table::new(schema);
            
            let values = vec![
                Value::Int64(id),
                Value::String(name),
                Value::Int32(value),
            ];
            
            let row_id = table.insert(values).unwrap();
            
            // Проверяем, что строка существует
            prop_assert!(table.get(row_id).unwrap().is_some());
            
            // Удаляем строку
            table.delete(row_id).unwrap();
            
            // Проверяем, что строка больше не существует
            prop_assert!(table.get(row_id).unwrap().is_none());
        }

        /// Property: обновление строки должно изменять её значения
        #[test]
        fn prop_update_changes_values(
            id in any::<i64>(),
            name in ".+",
            value in any::<i32>(),
            new_value in any::<i32>()
        ) {
            let schema = TableSchema::new(
                "test".to_string(),
                vec![
                    Column::new("id".to_string(), DataType::Int64),
                    Column::new("name".to_string(), DataType::String(Some(100))),
                    Column::new("value".to_string(), DataType::Int32),
                ],
            );
            let table = Table::new(schema);
            
            let values = vec![
                Value::Int64(id),
                Value::String(name.clone()),
                Value::Int32(value),
            ];
            
            let row_id = table.insert(values).unwrap();
            
            // Обновляем значение
            let mut new_values = HashMap::new();
            new_values.insert("value".to_string(), Value::Int32(new_value));
            table.update(row_id, new_values).unwrap();
            
            // Проверяем, что значение изменилось
            let retrieved = table.get(row_id).unwrap().expect("row must exist");
            prop_assert_eq!(&retrieved.values[2], &Value::Int32(new_value));
            prop_assert_eq!(&retrieved.values[0], &Value::Int64(id));
            prop_assert_eq!(&retrieved.values[1], &Value::String(name));
        }
    }
}

