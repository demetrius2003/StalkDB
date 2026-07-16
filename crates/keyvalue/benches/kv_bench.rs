//! Бенчмарки производительности для Key-Value движка

use criterion::{black_box, criterion_group, criterion_main, Criterion, BenchmarkId};
use stalkdb_keyvalue::{KeyValueStore, KeyValue};

/// Бенчмарк операций SET
fn bench_set_operations(c: &mut Criterion) {
    let mut group = c.benchmark_group("kv_set");
    
    for size in [10, 100, 1000, 10000].iter() {
        group.bench_with_input(
            BenchmarkId::from_parameter(size),
            size,
            |b, &size| {
                b.iter(|| {
                    let store = KeyValueStore::new("bench".to_string());
                    store.create_table("default".to_string()).unwrap();
                    let table = store.get_table("default").unwrap();
                    for i in 0..size {
                        let key = format!("key{:08}", i);
                        table.set(key, KeyValue::String(format!("value_{}", i))).unwrap();
                    }
                    black_box(store);
                });
            },
        );
    }
    
    group.finish();
}

/// Бенчмарк операций GET
fn bench_get_operations(c: &mut Criterion) {
    let mut group = c.benchmark_group("kv_get");
    
    for size in [10, 100, 1000, 10000].iter() {
        // Подготовка данных
        let store = KeyValueStore::new("bench".to_string());
        store.create_table("default".to_string()).unwrap();
        let table = store.get_table("default").unwrap();
        let mut keys = Vec::new();
        for i in 0..*size {
            let key = format!("key{:08}", i);
            table.set(key.clone(), KeyValue::String(format!("value_{}", i))).unwrap();
            keys.push(key);
        }
        
        group.bench_with_input(
            BenchmarkId::from_parameter(size),
            size,
            |b, &size| {
                b.iter(|| {
                    for key in keys.iter().take((size as usize).min(keys.len())) {
                        let value = table.get(key).unwrap();
                        black_box(value);
                    }
                });
            },
        );
    }
    
    group.finish();
}

/// Бенчмарк операций DELETE
fn bench_delete_operations(c: &mut Criterion) {
    let mut group = c.benchmark_group("kv_delete");
    
    for size in [10, 100, 1000, 10000].iter() {
        group.bench_with_input(
            BenchmarkId::from_parameter(size),
            size,
            |b, &size| {
                b.iter(|| {
                    let store = KeyValueStore::new("bench".to_string());
                    store.create_table("default".to_string()).unwrap();
                    let table = store.get_table("default").unwrap();
                    let mut keys = Vec::new();
                    
                    // Вставляем ключи
                    for i in 0..size {
                        let key = format!("key{:08}", i);
                        table.set(key.clone(), KeyValue::String(format!("value_{}", i))).unwrap();
                        keys.push(key);
                    }
                    
                    // Удаляем ключи
                    for key in &keys {
                        table.delete(key).unwrap();
                    }
                    
                    black_box(store);
                });
            },
        );
    }
    
    group.finish();
}

/// Бенчмарк пакетных операций
fn bench_batch_operations(c: &mut Criterion) {
    let mut group = c.benchmark_group("kv_batch");
    
    for size in [10, 100, 1000, 10000].iter() {
        group.bench_with_input(
            BenchmarkId::from_parameter(size),
            size,
            |b, &size| {
                b.iter(|| {
                    let store = KeyValueStore::new("bench".to_string());
                    store.create_table("default".to_string()).unwrap();
                    let table = store.get_table("default").unwrap();
                    let mut items = Vec::new();
                    
                    for i in 0..size {
                        let key = format!("key{:08}", i);
                        items.push((key, KeyValue::String(format!("value_{}", i))));
                    }
                    
                    table.batch_set(items).unwrap();
                    black_box(store);
                });
            },
        );
    }
    
    group.finish();
}

/// Бенчмарк range запросов
fn bench_range_operations(c: &mut Criterion) {
    let mut group = c.benchmark_group("kv_range");
    
    for size in [100, 1000, 10000].iter() {
        // Подготовка данных
        let store = KeyValueStore::new("bench".to_string());
        store.create_table("default".to_string()).unwrap();
        let table = store.get_table("default").unwrap();
        for i in 0..*size {
            let key = format!("key{:08}", i);
            table.set(key, KeyValue::String(format!("value_{}", i))).unwrap();
        }
        
        group.bench_with_input(
            BenchmarkId::from_parameter(size),
            size,
            |b, _| {
                b.iter(|| {
                    let result = table.range(Some("key00000"), Some("key00050")).unwrap();
                    black_box(result);
                });
            },
        );
    }
    
    group.finish();
}

/// Бенчмарк TTL операций
fn bench_ttl_operations(c: &mut Criterion) {
    let mut group = c.benchmark_group("kv_ttl");
    
    for size in [10, 100, 1000].iter() {
        group.bench_with_input(
            BenchmarkId::from_parameter(size),
            size,
            |b, &size| {
                b.iter(|| {
                    let store = KeyValueStore::new("bench".to_string());
                    store.create_table("default".to_string()).unwrap();
                    let table = store.get_table("default").unwrap();
                    for i in 0..size {
                        let key = format!("key{:08}", i);
                        table.set_with_ttl(key, KeyValue::String(format!("value_{}", i)), 60).unwrap();
                    }
                    black_box(store);
                });
            },
        );
    }
    
    group.finish();
}

criterion_group!(
    benches,
    bench_set_operations,
    bench_get_operations,
    bench_delete_operations,
    bench_batch_operations,
    bench_range_operations,
    bench_ttl_operations
);
criterion_main!(benches);

