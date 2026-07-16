//! Бенчмарки производительности для кэша запросов

use criterion::{criterion_group, criterion_main, Criterion, BenchmarkId};
use stalkdb_api::query_cache::{QueryCache, CacheStrategy};
use stalkdb_api::router::QueryResult;
use serde_json::Value;

fn sample_result(id: i64) -> QueryResult {
    QueryResult {
        rows: vec![vec![
            Value::Number(id.into()),
            Value::String(format!("User{}", id)),
        ]],
        columns: vec!["id".to_string(), "name".to_string()],
    }
}

/// Бенчмарк операций кэша
fn bench_cache_operations(c: &mut Criterion) {
    let mut group = c.benchmark_group("cache_operations");

    let cache = QueryCache::with_ttl(1000, CacheStrategy::LRU, 3600);

    group.bench_function("insert", |b| {
        let query = "SELECT * FROM users WHERE id = 1";
        b.iter(|| {
            tokio::runtime::Runtime::new().unwrap().block_on(
                cache.put(query, sample_result(1)),
            );
        });
    });

    let query = "SELECT * FROM users WHERE id = 1";
    tokio::runtime::Runtime::new().unwrap().block_on(
        cache.put(query, sample_result(1)),
    );

    group.bench_function("get_hit", |b| {
        b.iter(|| {
            let _ = tokio::runtime::Runtime::new().unwrap().block_on(cache.get(query));
        });
    });

    group.bench_function("get_miss", |b| {
        b.iter(|| {
            let _ = tokio::runtime::Runtime::new().unwrap().block_on(
                cache.get("SELECT * FROM nonexistent WHERE id = 999"),
            );
        });
    });

    group.finish();
}

/// Бенчмарк производительности кэша при различных размерах
fn bench_cache_sizes(c: &mut Criterion) {
    let mut group = c.benchmark_group("cache_sizes");

    for size in [10, 100, 1000, 10000].iter() {
        let cache = QueryCache::with_ttl(*size, CacheStrategy::LRU, 3600);

        for i in 0..*size {
            let query = format!("SELECT * FROM users WHERE id = {}", i);
            tokio::runtime::Runtime::new().unwrap().block_on(
                cache.put(&query, sample_result(i as i64)),
            );
        }

        group.bench_with_input(
            BenchmarkId::from_parameter(size),
            size,
            |b, &size| {
                b.iter(|| {
                    let query = format!("SELECT * FROM users WHERE id = {}", size / 2);
                    let _ = tokio::runtime::Runtime::new().unwrap().block_on(cache.get(&query));
                });
            },
        );
    }

    group.finish();
}

/// Бенчмарк различных стратегий кэширования
fn bench_cache_strategies(c: &mut Criterion) {
    let mut group = c.benchmark_group("cache_strategies");

    for strategy in [CacheStrategy::LRU, CacheStrategy::LFU].iter() {
        let cache = QueryCache::with_ttl(1000, *strategy, 3600);

        for i in 0..100 {
            let query = format!("SELECT * FROM users WHERE id = {}", i);
            tokio::runtime::Runtime::new().unwrap().block_on(
                cache.put(&query, sample_result(i as i64)),
            );
        }

        group.bench_function(
            match strategy {
                CacheStrategy::LRU => "LRU",
                CacheStrategy::LFU => "LFU",
            },
            |b| {
                b.iter(|| {
                    let _ = tokio::runtime::Runtime::new().unwrap().block_on(
                        cache.get("SELECT * FROM users WHERE id = 50"),
                    );
                });
            },
        );
    }

    group.finish();
}

criterion_group!(
    benches,
    bench_cache_operations,
    bench_cache_sizes,
    bench_cache_strategies
);
criterion_main!(benches);
