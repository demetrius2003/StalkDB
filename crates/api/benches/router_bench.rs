//! Бенчмарки производительности для QueryRouter

use criterion::{black_box, criterion_group, criterion_main, Criterion};
use stalkdb_api::router::QueryRouter;
use stalkdb_api::rest::RestApiState;

/// Бенчмарк определения типа запроса
fn bench_query_type_detection(c: &mut Criterion) {
    let mut group = c.benchmark_group("router_query_type");
    
    let state = RestApiState::new();
    let router = QueryRouter::new(state);
    
    let queries = vec![
        "SELECT * FROM users",
        "INSERT INTO users (id, name) VALUES (1, 'test')",
        "UPDATE users SET name = 'new' WHERE id = 1",
        "DELETE FROM users WHERE id = 1",
        "SET key1 = 'value1'",
        "GET key1",
        "SEARCH 'query' IN index1",
    ];
    
    for query in queries {
        group.bench_function(query, |b| {
            b.iter(|| {
                let result = tokio::runtime::Runtime::new().unwrap().block_on(
                    router.detect_query_type(query)
                );
                black_box(result);
            });
        });
    }
    
    group.finish();
}

/// Бенчмарк маршрутизации SQL запросов
fn bench_sql_routing(c: &mut Criterion) {
    let mut group = c.benchmark_group("router_sql");
    
    let state = RestApiState::new();
    let router = QueryRouter::new(state);
    
    let queries = vec![
        "SELECT * FROM users",
        "SELECT * FROM users WHERE id = 1",
        "SELECT * FROM users WHERE id = 1 AND name = 'test'",
        "SELECT COUNT(*) FROM users GROUP BY status",
        "SELECT * FROM users u JOIN orders o ON u.id = o.user_id",
    ];
    
    for query in queries {
        let query_str = query.to_string();
        group.bench_function(query, |b| {
            b.iter(|| {
                // Просто измеряем определение типа запроса
                let result = tokio::runtime::Runtime::new().unwrap().block_on(
                    router.detect_query_type(&query_str)
                );
                black_box(result);
            });
        });
    }
    
    group.finish();
}

/// Бенчмарк кэширования запросов
fn bench_query_cache(c: &mut Criterion) {
    let mut group = c.benchmark_group("router_cache");
    
    let state = RestApiState::new();
    let router = QueryRouter::new(state).with_cache_size(1000).with_cache_ttl(60);
    
    let query = "SELECT * FROM users WHERE id = 1";
    
    // Первый вызов (кэш пуст)
    group.bench_function("cache_miss", |b| {
        b.iter(|| {
            let _ = tokio::runtime::Runtime::new().unwrap().block_on(
                router.detect_query_type(query)
            );
        });
    });
    
    // Второй вызов (из кэша)
    let _ = tokio::runtime::Runtime::new().unwrap().block_on(
        router.detect_query_type(query)
    );
    
    group.bench_function("cache_hit", |b| {
        b.iter(|| {
            let _ = tokio::runtime::Runtime::new().unwrap().block_on(
                router.detect_query_type(query)
            );
        });
    });
    
    group.finish();
}

criterion_group!(
    benches,
    bench_query_type_detection,
    bench_sql_routing,
    bench_query_cache
);
criterion_main!(benches);

