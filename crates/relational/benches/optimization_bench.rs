//! Бенчмарки производительности для оптимизаций критичных путей

use criterion::{black_box, criterion_group, criterion_main, Criterion, BenchmarkId};
use stalkdb_relational::{
    Table, TableSchema, Column, DataType, Value, Filter, Condition,
};

/// Бенчмарк операций чтения (get по row_id)
fn bench_read_operations(c: &mut Criterion) {
    let mut group = c.benchmark_group("read_operations");
    
    for size in [100, 1000, 10000, 100000].iter() {
        // Подготовка таблицы с данными
        let schema = TableSchema::new(
            "test".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int64),
                Column::new("name".to_string(), DataType::String(Some(100))),
                Column::new("value".to_string(), DataType::Int32),
            ],
        );
        let table = Table::new(schema);
        
        // Вставляем данные
        let mut row_ids = Vec::new();
        for i in 0..*size {
            let values = vec![
                Value::Int64(i as i64),
                Value::String(format!("name_{}", i)),
                Value::Int32(i),
            ];
            let row_id = table.insert(values).unwrap();
            row_ids.push(row_id);
        }
        
        // Бенчмарк чтения по row_id (оптимизированная версия с индексом)
        group.bench_with_input(
            BenchmarkId::new("get_by_id", size),
            size,
            |b, size| {
                b.iter(|| {
                    for row_id in row_ids.iter().take((*size as usize).min(row_ids.len())) {
                        let row = table.get(*row_id).unwrap();
                        black_box(row);
                    }
                });
            },
        );
    }
    
    group.finish();
}

/// Бенчмарк операций записи (insert vs batch_insert)
fn bench_write_operations(c: &mut Criterion) {
    let mut group = c.benchmark_group("write_operations");
    
    for size in [10, 100, 1000, 10000].iter() {
        // Бенчмарк обычной вставки
        group.bench_with_input(
            BenchmarkId::new("insert", size),
            size,
            |b, &size| {
                b.iter(|| {
                    let schema = TableSchema::new(
                        "test".to_string(),
                        vec![
                            Column::new("id".to_string(), DataType::Int64),
                            Column::new("name".to_string(), DataType::String(Some(100))),
                        ],
                    );
                    let table = Table::new(schema);
                    
                    for i in 0..size {
                        let values = vec![
                            Value::Int64(i as i64),
                            Value::String(format!("name_{}", i)),
                        ];
                        table.insert(values).unwrap();
                    }
                    black_box(table);
                });
            },
        );
        
        // Бенчмарк пакетной вставки (оптимизированная версия)
        group.bench_with_input(
            BenchmarkId::new("batch_insert", size),
            size,
            |b, &size| {
                b.iter(|| {
                    let schema = TableSchema::new(
                        "test".to_string(),
                        vec![
                            Column::new("id".to_string(), DataType::Int64),
                            Column::new("name".to_string(), DataType::String(Some(100))),
                        ],
                    );
                    let table = Table::new(schema);
                    
                    let mut values_list = Vec::with_capacity(size);
                    for i in 0..size {
                        values_list.push(vec![
                            Value::Int64(i as i64),
                            Value::String(format!("name_{}", i)),
                        ]);
                    }
                    table.batch_insert(values_list).unwrap();
                    black_box(table);
                });
            },
        );
    }
    
    group.finish();
}

/// Бенчмарк операций поиска (с индексом и без)
fn bench_search_operations(c: &mut Criterion) {
    let mut group = c.benchmark_group("search_operations");
    
    for size in [100, 1000, 10000, 100000].iter() {
        // Подготовка таблицы с данными
        let schema = TableSchema::new(
            "test".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int64),
                Column::new("name".to_string(), DataType::String(Some(100))),
                Column::new("value".to_string(), DataType::Int32),
            ],
        );
        let table = Table::new(schema);
        
        // Вставляем данные
        for i in 0..*size {
            let values = vec![
                Value::Int64(i as i64),
                Value::String(format!("name_{}", i)),
                Value::Int32(i),
            ];
            table.insert(values).unwrap();
        }
        
        // Создаём индекс для оптимизации поиска
        {
            let mut index_manager = table.index_manager().write().unwrap();
            index_manager.create_hash_index("idx_id".to_string(), 0).unwrap();
        }
        
        // Бенчмарк поиска с индексом (оптимизированная версия)
        let filter_with_index = Filter::new(
            Condition::Equals {
                column: "id".to_string(),
                value: Value::Int64((*size / 2) as i64),
            },
            table.schema.clone(),
        );
        
        group.bench_with_input(
            BenchmarkId::new("select_with_index", size),
            size,
            |b, _size| {
                b.iter(|| {
                    let result = table.select(Some(&filter_with_index)).unwrap();
                    black_box(result);
                });
            },
        );
        
        // Бенчмарк поиска без индекса (полное сканирование)
        let filter_no_index = Filter::new(
            Condition::Equals {
                column: "name".to_string(),
                value: Value::String(format!("name_{}", size / 2)),
            },
            table.schema.clone(),
        );
        
        group.bench_with_input(
            BenchmarkId::new("select_full_scan", size),
            size,
            |b, _size| {
                b.iter(|| {
                    let result = table.select(Some(&filter_no_index)).unwrap();
                    black_box(result);
                });
            },
        );
    }
    
    group.finish();
}

/// Бенчмарк операций индексации
fn bench_indexing_operations(c: &mut Criterion) {
    let mut group = c.benchmark_group("indexing_operations");
    
    for size in [100, 1000, 10000].iter() {
        // Подготовка таблицы с данными
        let schema = TableSchema::new(
            "test".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int64),
                Column::new("name".to_string(), DataType::String(Some(100))),
            ],
        );
        let table = Table::new(schema);
        
        // Вставляем данные
        for i in 0..*size {
            let values = vec![
                Value::Int64(i as i64),
                Value::String(format!("name_{}", i)),
            ];
            table.insert(values).unwrap();
        }
        
        // Бенчмарк создания индекса после вставки данных
        group.bench_with_input(
            BenchmarkId::new("create_index_after_insert", size),
            size,
            |b, _size| {
                b.iter(|| {
                    let mut index_manager = table.index_manager().write().unwrap();
                    index_manager.create_hash_index("idx_id".to_string(), 0).unwrap();
                    // Перестраиваем индекс для существующих данных
                    let rows = table.get_all().unwrap();
                    for row in rows.iter() {
                        index_manager.on_insert(row, row.id).unwrap();
                    }
                    drop(black_box(index_manager));
                });
            },
        );
    }
    
    group.finish();
}

/// Бенчмарк диапазонных запросов с B-tree индексом
fn bench_range_queries(c: &mut Criterion) {
    let mut group = c.benchmark_group("range_queries");
    
    for size in [100, 1000, 10000, 100000].iter() {
        // Подготовка таблицы с данными
        let schema = TableSchema::new(
            "test".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int64),
                Column::new("value".to_string(), DataType::Int32),
            ],
        );
        let table = Table::new(schema);
        
        // Вставляем данные
        for i in 0..*size {
            let values = vec![
                Value::Int64(i as i64),
                Value::Int32(i),
            ];
            table.insert(values).unwrap();
        }
        
        // Создаём B-tree индекс для диапазонных запросов
        {
            let mut index_manager = table.index_manager().write().unwrap();
            index_manager.create_btree_index("idx_value".to_string(), 1).unwrap();
            // Перестраиваем индекс для существующих данных
            let rows = table.get_all().unwrap();
            for row in rows.iter() {
                index_manager.on_insert(row, row.id).unwrap();
            }
        }
        
        // Бенчмарк диапазонного запроса с индексом
        let filter_range = Filter::new(
            Condition::GreaterThan {
                column: "value".to_string(),
                value: Value::Int32(*size / 4),
            },
            table.schema.clone(),
        );
        
        group.bench_with_input(
            BenchmarkId::new("range_query_with_index", size),
            size,
            |b, _size| {
                b.iter(|| {
                    let result = table.select(Some(&filter_range)).unwrap();
                    black_box(result);
                });
            },
        );
        
        // Бенчмарк диапазонного запроса без индекса
        let filter_range_no_index = Filter::new(
            Condition::GreaterThan {
                column: "id".to_string(),
                value: Value::Int64((*size / 4) as i64),
            },
            table.schema.clone(),
        );
        
        group.bench_with_input(
            BenchmarkId::new("range_query_full_scan", size),
            size,
            |b, _size| {
                b.iter(|| {
                    let result = table.select(Some(&filter_range_no_index)).unwrap();
                    black_box(result);
                });
            },
        );
    }
    
    group.finish();
}

criterion_group!(
    benches,
    bench_read_operations,
    bench_write_operations,
    bench_search_operations,
    bench_indexing_operations,
    bench_range_queries
);
criterion_main!(benches);

