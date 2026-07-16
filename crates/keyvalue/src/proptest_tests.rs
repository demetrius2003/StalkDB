//! Property-based тесты для Key-Value движка

#[cfg(test)]
#[allow(clippy::module_inception)]
mod proptest_tests {
    use proptest::prelude::*;
    use crate::table::KeyValueTable;
    use crate::value::KeyValue;

    /// Генератор для скалярных KeyValue (без вложенных List/Map)
    fn keyvalue_leaf_strategy() -> impl Strategy<Value = KeyValue> {
        prop_oneof![
            any::<i32>().prop_map(KeyValue::Int),
            any::<i64>().prop_map(KeyValue::Int64),
            any::<f64>().prop_map(KeyValue::Float),
            any::<String>().prop_map(KeyValue::String),
            Just(KeyValue::Null),
        ]
    }

    /// Генератор для KeyValue (включая вложенные структуры на основе leaf)
    fn keyvalue_strategy() -> impl Strategy<Value = KeyValue> {
        prop_oneof![
            keyvalue_leaf_strategy(),
            prop::collection::vec(keyvalue_leaf_strategy(), 0..10).prop_map(KeyValue::List),
            prop::collection::hash_map(".+", keyvalue_leaf_strategy(), 0..10).prop_map(KeyValue::Map),
        ]
    }

    proptest! {
        #[test]
        fn prop_set_get_idempotent(
            key in ".+",
            value in keyvalue_strategy()
        ) {
            let table = KeyValueTable::new("test".to_string());

            table.set(key.clone(), value.clone()).unwrap();
            let retrieved = table.get(&key).unwrap();

            prop_assert_eq!(retrieved, Some(value));
        }

        #[test]
        fn prop_multiple_sets_preserve_all(
            items in prop::collection::hash_map(".+", keyvalue_strategy(), 1..100)
        ) {
            let table = KeyValueTable::new("test".to_string());

            for (key, value) in &items {
                table.set(key.clone(), value.clone()).unwrap();
            }

            for (key, expected_value) in &items {
                let retrieved = table.get(key).unwrap();
                prop_assert_eq!(retrieved, Some(expected_value.clone()));
            }

            let len = table.len().unwrap();
            prop_assert_eq!(len, items.len());
        }

        #[test]
        fn prop_delete_removes_key(
            key in ".+",
            value in keyvalue_strategy()
        ) {
            let table = KeyValueTable::new("test".to_string());

            table.set(key.clone(), value).unwrap();
            prop_assert!(table.get(&key).unwrap().is_some());

            let deleted = table.delete(&key).unwrap();
            prop_assert!(deleted);
            prop_assert_eq!(table.get(&key).unwrap(), None);
        }

        #[test]
        fn prop_overwrite_updates_value(
            key in ".+",
            value1 in keyvalue_strategy(),
            value2 in keyvalue_strategy()
        ) {
            let table = KeyValueTable::new("test".to_string());

            table.set(key.clone(), value1.clone()).unwrap();
            prop_assert_eq!(table.get(&key).unwrap(), Some(value1));

            table.set(key.clone(), value2.clone()).unwrap();
            prop_assert_eq!(table.get(&key).unwrap(), Some(value2));
        }

        #[test]
        fn prop_batch_set_equivalent_to_multiple_sets(
            items in prop::collection::hash_map(".+", keyvalue_strategy(), 1..50)
        ) {
            let table1 = KeyValueTable::new("test1".to_string());
            let table2 = KeyValueTable::new("test2".to_string());

            for (key, value) in &items {
                table1.set(key.clone(), value.clone()).unwrap();
            }

            let batch_items: Vec<(String, KeyValue)> = items.iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            table2.batch_set(batch_items).unwrap();

            for (key, expected_value) in &items {
                let value1 = table1.get(key).unwrap();
                let value2 = table2.get(key).unwrap();
                prop_assert_eq!(&value1, &value2);
                prop_assert_eq!(value1.as_ref(), Some(expected_value));
            }
        }
    }
}
