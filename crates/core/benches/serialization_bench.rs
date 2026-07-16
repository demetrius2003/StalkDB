//! Бенчмарки производительности для сериализации

use criterion::{black_box, criterion_group, criterion_main, Criterion, BenchmarkId};
use stalkdb_core::serialization::{SerializationFormat, Serializer};
use serde::{Serialize, Deserialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TestData {
    id: u64,
    name: String,
    value: i32,
    data: Vec<u8>,
}

/// Генерация тестовых данных
fn generate_test_data(size: usize) -> Vec<TestData> {
    (0..size)
        .map(|i| TestData {
            id: i as u64,
            name: format!("name_{}", i),
            value: i as i32,
            data: vec![i as u8; 100],
        })
        .collect()
}

/// Бенчмарк сериализации в различные форматы
fn bench_serialization_formats(c: &mut Criterion) {
    let mut group = c.benchmark_group("serialization_formats");
    
    let data = generate_test_data(1000);
    
    // Бинарная сериализация (bincode)
    let binary_serializer = Serializer::new(SerializationFormat::Binary);
    group.bench_function("bincode", |b| {
        b.iter(|| {
            let serialized = binary_serializer.serialize(&data).unwrap();
            black_box(serialized);
        });
    });
    
    // JSON сериализация
    let json_serializer = Serializer::new(SerializationFormat::Json);
    group.bench_function("json", |b| {
        b.iter(|| {
            let serialized = json_serializer.serialize(&data).unwrap();
            black_box(serialized);
        });
    });
    
    group.finish();
}

/// Бенчмарк десериализации из различных форматов
fn bench_deserialization_formats(c: &mut Criterion) {
    let mut group = c.benchmark_group("deserialization_formats");
    
    let data = generate_test_data(1000);
    
    // Подготовка сериализованных данных
    let binary_serializer = Serializer::new(SerializationFormat::Binary);
    let json_serializer = Serializer::new(SerializationFormat::Json);
    let binary_data = binary_serializer.serialize(&data).unwrap();
    let json_data = json_serializer.serialize(&data).unwrap();
    
    // Бинарная десериализация
    group.bench_function("bincode", |b| {
        b.iter(|| {
            let deserialized: Vec<TestData> = binary_serializer.deserialize(&binary_data).unwrap();
            black_box(deserialized);
        });
    });
    
    // JSON десериализация
    group.bench_function("json", |b| {
        b.iter(|| {
            let deserialized: Vec<TestData> = json_serializer.deserialize(&json_data).unwrap();
            black_box(deserialized);
        });
    });
    
    group.finish();
}

/// Бенчмарк сериализации с сжатием
fn bench_serialization_with_compression(c: &mut Criterion) {
    let mut group = c.benchmark_group("serialization_compression");
    
    let data = generate_test_data(1000);
    
    // Без сжатия
    let binary_serializer = Serializer::new(SerializationFormat::Binary);
    group.bench_function("no_compression", |b| {
        b.iter(|| {
            let serialized = binary_serializer.serialize(&data).unwrap();
            black_box(serialized);
        });
    });
    
    // С zstd сжатием
    let zstd_serializer = Serializer::new(SerializationFormat::BinaryZstd);
    group.bench_function("zstd", |b| {
        b.iter(|| {
            let serialized = zstd_serializer.serialize(&data).unwrap();
            black_box(serialized);
        });
    });
    
    group.finish();
}

/// Бенчмарк сериализации различных размеров данных
fn bench_serialization_sizes(c: &mut Criterion) {
    let mut group = c.benchmark_group("serialization_sizes");
    
    for size in [10, 100, 1000, 10000].iter() {
        let data = generate_test_data(*size);
        
        group.bench_with_input(
            BenchmarkId::from_parameter(size),
            size,
            |b, _| {
                let serializer = Serializer::new(SerializationFormat::Binary);
                b.iter(|| {
                    let serialized = serializer.serialize(&data).unwrap();
                    black_box(serialized);
                });
            },
        );
    }
    
    group.finish();
}

criterion_group!(
    benches,
    bench_serialization_formats,
    bench_deserialization_formats,
    bench_serialization_with_compression,
    bench_serialization_sizes
);
criterion_main!(benches);

