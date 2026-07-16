//! Бенчмарки производительности для HArray

use criterion::{black_box, criterion_group, criterion_main, Criterion, BenchmarkId};
use stalkdb_fulltext::harray::{HArray, string_to_u32_array};
use std::collections::HashMap;

/// Бенчмарк вставки ключей
fn bench_insert(c: &mut Criterion) {
    let mut group = c.benchmark_group("harray_insert");
    
    for size in [10, 100, 1000, 10000].iter() {
        group.bench_with_input(
            BenchmarkId::from_parameter(size),
            size,
            |b, &size| {
                b.iter(|| {
                    let mut harray = HArray::new(4096);
                    for i in 0..size {
                        let key = format!("key{:08}", i);
                        let key_arr = string_to_u32_array(&key);
                        harray.insert(&key_arr, i).unwrap();
                    }
                    black_box(harray);
                });
            },
        );
    }
    
    group.finish();
}

/// Бенчмарк получения ключей
fn bench_get(c: &mut Criterion) {
    let mut group = c.benchmark_group("harray_get");
    
    for size in [10, 100, 1000, 10000].iter() {
        // Подготовка данных
        let mut harray = HArray::new(4096);
        let mut keys = Vec::new();
        for i in 0..*size {
            let key = format!("key{:08}", i);
            let key_arr = string_to_u32_array(&key);
            harray.insert(&key_arr, i).unwrap();
            keys.push(key_arr);
        }
        
        group.bench_with_input(
            BenchmarkId::from_parameter(size),
            size,
            |b, &size| {
                b.iter(|| {
                    for key in keys.iter().take((size as usize).min(keys.len())) {
                        let value = harray.get_value_by_key(key);
                        black_box(value);
                    }
                });
            },
        );
    }
    
    group.finish();
}

/// Бенчмарк удаления ключей
fn bench_delete(c: &mut Criterion) {
    let mut group = c.benchmark_group("harray_delete");
    
    for size in [10, 100, 1000, 10000].iter() {
        group.bench_with_input(
            BenchmarkId::from_parameter(size),
            size,
            |b, &size| {
                // Подготовка данных для каждой итерации
                b.iter(|| {
                    let mut harray = HArray::new(4096);
                    let mut keys = Vec::new();
                    
                    // Вставляем ключи
                    for i in 0..size {
                        let key = format!("key{:08}", i);
                        let key_arr = string_to_u32_array(&key);
                        harray.insert(&key_arr, i).unwrap();
                        keys.push(key_arr);
                    }
                    
                    // Удаляем ключи
                    for key in &keys {
                        harray.del_value_by_key(key).unwrap();
                    }
                    
                    black_box(harray);
                });
            },
        );
    }
    
    group.finish();
}

/// Бенчмарк range запросов
fn bench_range(c: &mut Criterion) {
    let mut group = c.benchmark_group("harray_range");
    
    for size in [100, 1000, 10000].iter() {
        // Подготовка данных
        let mut harray = HArray::new(4096);
        for i in 0..*size {
            let key = format!("key{:08}", i);
            let key_arr = string_to_u32_array(&key);
            harray.insert(&key_arr, i).unwrap();
        }
        
        let min_key = string_to_u32_array("key00000");
        let max_key = string_to_u32_array("key00050");
        
        group.bench_with_input(
            BenchmarkId::from_parameter(size),
            size,
            |b, _| {
                b.iter(|| {
                    let result = harray.get_keys_and_values_by_range(&min_key, &max_key);
                    black_box(result);
                });
            },
        );
    }
    
    group.finish();
}

/// Бенчмарк сканирования
fn bench_scan(c: &mut Criterion) {
    let mut group = c.benchmark_group("harray_scan");
    
    for size in [100, 1000, 10000].iter() {
        // Подготовка данных
        let mut harray = HArray::new(4096);
        for i in 0..*size {
            let key = format!("key{:08}", i);
            let key_arr = string_to_u32_array(&key);
            harray.insert(&key_arr, i).unwrap();
        }
        
        group.bench_with_input(
            BenchmarkId::from_parameter(size),
            size,
            |b, _| {
                b.iter(|| {
                    let mut count = 0;
                    harray.scan_keys_and_values(|_key, _value| {
                        count += 1;
                        true
                    });
                    black_box(count);
                });
            },
        );
    }
    
    group.finish();
}

/// Бенчмарк оптимизаций
fn bench_optimizations(c: &mut Criterion) {
    let mut group = c.benchmark_group("harray_optimizations");
    
    for size in [100, 1000, 10000].iter() {
        // Подготовка данных
        let mut harray = HArray::new(4096);
        for i in 0..*size {
            let key = format!("key{:08}", i);
            let key_arr = string_to_u32_array(&key);
            harray.insert(&key_arr, i).unwrap();
        }
        
        group.bench_with_input(
            BenchmarkId::new("optimize_prefix_compression", size),
            size,
            |b, _| {
                b.iter(|| {
                    let mut harray_clone = harray.clone();
                    harray_clone.optimize_prefix_compression().unwrap();
                    black_box(harray_clone);
                });
            },
        );
        
        group.bench_with_input(
            BenchmarkId::new("memory_management", size),
            size,
            |b, _| {
                b.iter(|| {
                    let mut harray_clone = harray.clone();
                    harray_clone.memory_management().unwrap();
                    black_box(harray_clone);
                });
            },
        );
        
        group.bench_with_input(
            BenchmarkId::new("shrink", size),
            size,
            |b, _| {
                b.iter(|| {
                    let mut harray_clone = harray.clone();
                    harray_clone.shrink().unwrap();
                    black_box(harray_clone);
                });
            },
        );
        
        group.bench_with_input(
            BenchmarkId::new("rebuild", size),
            size,
            |b, _| {
                b.iter(|| {
                    let mut harray_clone = harray.clone();
                    harray_clone.rebuild().unwrap();
                    black_box(harray_clone);
                });
            },
        );
    }
    
    group.finish();
}

/// Сравнение с HashMap для вставки
fn bench_vs_hashmap_insert(c: &mut Criterion) {
    let mut group = c.benchmark_group("harray_vs_hashmap_insert");
    
    for size in [10, 100, 1000, 10000].iter() {
        // HArray
        group.bench_with_input(
            BenchmarkId::new("HArray", size),
            size,
            |b, &size| {
                b.iter(|| {
                    let mut harray = HArray::new(4096);
                    for i in 0..size {
                        let key = format!("key{:08}", i);
                        let key_arr = string_to_u32_array(&key);
                        harray.insert(&key_arr, i).unwrap();
                    }
                    black_box(harray);
                });
            },
        );
        
        // HashMap
        group.bench_with_input(
            BenchmarkId::new("HashMap", size),
            size,
            |b, &size| {
                b.iter(|| {
                    let mut map = HashMap::new();
                    for i in 0..size {
                        let key = format!("key{:08}", i);
                        map.insert(key, i);
                    }
                    black_box(map);
                });
            },
        );
    }
    
    group.finish();
}

/// Сравнение с HashMap для получения
fn bench_vs_hashmap_get(c: &mut Criterion) {
    let mut group = c.benchmark_group("harray_vs_hashmap_get");
    
    for size in [10, 100, 1000, 10000].iter() {
        // Подготовка HArray
        let mut harray = HArray::new(4096);
        let mut harray_keys = Vec::new();
        for i in 0..*size {
            let key = format!("key{:08}", i);
            let key_arr = string_to_u32_array(&key);
            harray.insert(&key_arr, i).unwrap();
            harray_keys.push(key_arr);
        }
        
        // Подготовка HashMap
        let mut map = HashMap::new();
        let mut map_keys = Vec::new();
        for i in 0..*size {
            let key = format!("key{:08}", i);
            map.insert(key.clone(), i);
            map_keys.push(key);
        }
        
        // HArray
        group.bench_with_input(
            BenchmarkId::new("HArray", size),
            size,
            |b, &size| {
                b.iter(|| {
                    for key in harray_keys.iter().take((size as usize).min(harray_keys.len())) {
                        let value = harray.get_value_by_key(key);
                        black_box(value);
                    }
                });
            },
        );
        
        // HashMap
        group.bench_with_input(
            BenchmarkId::new("HashMap", size),
            size,
            |b, &size| {
                b.iter(|| {
                    for key in map_keys.iter().take((size as usize).min(map_keys.len())) {
                        let value = map.get(key);
                        black_box(value);
                    }
                });
            },
        );
    }
    
    group.finish();
}

criterion_group!(
    benches,
    bench_insert,
    bench_get,
    bench_delete,
    bench_range,
    bench_scan,
    bench_optimizations,
    bench_vs_hashmap_insert,
    bench_vs_hashmap_get
);
criterion_main!(benches);

