//! Бенчмарки производительности комбинированных запросов

use criterion::{black_box, criterion_group, criterion_main, Criterion, BenchmarkId};
use stalkdb_api::rest::RestApiState;
use stalkdb_api::router::{QueryRouter, Query, QueryType};
use stalkdb_relational::Database;
use stalkdb_keyvalue::{KeyValueStore, KeyValue};
use std::sync::Arc;
use tokio::runtime::Runtime;

/// Настройка тестового окружения с данными
fn setup_test_environment() -> QueryRouter {
    let rt = Runtime::new().unwrap();
    let relational_db = Arc::new(Database::new("test_relational".to_string()));
    let keyvalue_store = Arc::new(KeyValueStore::new("test_keyvalue".to_string()));
    
    // Создаём реляционную таблицу
    rt.block_on(async {
        let router = QueryRouter::new(RestApiState::with_stores(
            relational_db.clone(),
            keyvalue_store.clone(),
        ));
        
        // Создаём таблицу users
        router.route(Query {
            query_type: QueryType::Relational,
            content: "CREATE TABLE users (id INT, name STRING, email STRING)".to_string(),
        }).await.unwrap();
        
        // Вставляем данные
        for i in 1..=100 {
            router.route(Query {
                query_type: QueryType::Relational,
                content: format!("INSERT INTO users (id, name, email) VALUES ({}, 'User{}', 'user{}@example.com')", i, i, i),
            }).await.unwrap();
        }
        
        // Создаём key-value таблицу
        keyvalue_store.create_table("user_settings".to_string()).unwrap();
        let kv_table = keyvalue_store.get_table("user_settings").unwrap();
        
        // Вставляем key-value данные
        for i in 1..=100 {
            let key = format!("user_{}", i);
            let value = KeyValue::String(r#"{"theme": "dark", "lang": "en"}"#.to_string());
            rt.block_on(async {
                kv_table.set(key, value).unwrap();
            });
        }
        
        router
    })
}

/// Бенчмарк: SQL запросы с полнотекстовым поиском (MATCH)
fn bench_sql_with_fulltext(c: &mut Criterion) {
    let mut group = c.benchmark_group("sql_with_fulltext");
    
    let router = setup_test_environment();
    let rt = Runtime::new().unwrap();
    
    // Бенчмарк простого MATCH запроса
    group.bench_function("simple_match", |b| {
        b.iter(|| {
            let query = Query {
                query_type: QueryType::Relational,
                content: "SELECT * FROM products WHERE MATCH(description, 'rust database')".to_string(),
            };
            let result = rt.block_on(async {
                router.route(query).await
            });
            let _ = black_box(result);
        });
    });
    
    // Бенчмарк MATCH с JOIN
    group.bench_function("match_with_join", |b| {
        b.iter(|| {
            let query = Query {
                query_type: QueryType::Relational,
                content: "SELECT u.*, p.description FROM users u JOIN products p ON u.id = p.user_id WHERE MATCH(p.description, 'rust')".to_string(),
            };
            let result = rt.block_on(async {
                router.route(query).await
            });
            let _ = black_box(result);
        });
    });
    
    group.finish();
}

/// Бенчмарк: SQL запросы с Key-Value таблицами (KV_TABLE)
fn bench_sql_with_keyvalue(c: &mut Criterion) {
    let mut group = c.benchmark_group("sql_with_keyvalue");
    
    let router = setup_test_environment();
    let rt = Runtime::new().unwrap();
    
    // Бенчмарк простого KV_TABLE запроса
    group.bench_function("simple_kv_table", |b| {
        b.iter(|| {
            let query = Query {
                query_type: QueryType::Relational,
                content: "SELECT * FROM KV_TABLE('user_settings')".to_string(),
            };
            let result = rt.block_on(async {
                router.route(query).await
            });
            let _ = black_box(result);
        });
    });
    
    // Бенчмарк KV_TABLE с JOIN
    group.bench_function("kv_table_with_join", |b| {
        b.iter(|| {
            let query = Query {
                query_type: QueryType::Relational,
                content: "SELECT u.*, kv.value FROM users u JOIN KV_TABLE('user_settings') AS kv ON u.id = kv.key".to_string(),
            };
            let result = rt.block_on(async {
                router.route(query).await
            });
            let _ = black_box(result);
        });
    });
    
    // Бенчмарк KV_TABLE с WHERE условиями
    group.bench_function("kv_table_with_where", |b| {
        b.iter(|| {
            let query = Query {
                query_type: QueryType::Relational,
                content: "SELECT * FROM KV_TABLE('user_settings') WHERE key LIKE 'user_1%'".to_string(),
            };
            let result = rt.block_on(async {
                router.route(query).await
            });
            let _ = black_box(result);
        });
    });
    
    group.finish();
}

/// Бенчмарк: Комбинированные запросы (MATCH + KV_TABLE + JOIN)
fn bench_combined_queries(c: &mut Criterion) {
    let mut group = c.benchmark_group("combined_queries");
    
    let router = setup_test_environment();
    let rt = Runtime::new().unwrap();
    
    // Бенчмарк сложного комбинированного запроса
    group.bench_function("complex_combined", |b| {
        b.iter(|| {
            let query = Query {
                query_type: QueryType::Relational,
                content: "SELECT u.id, u.name, p.description, kv.value FROM users u JOIN products p ON u.id = p.user_id JOIN KV_TABLE('user_settings') AS kv ON u.id = kv.key WHERE MATCH(p.description, 'rust')".to_string(),
            };
            let result = rt.block_on(async {
                router.route(query).await
            });
            let _ = black_box(result);
        });
    });
    
    // Бенчмарк комбинированного запроса с агрегацией
    group.bench_function("combined_with_aggregation", |b| {
        b.iter(|| {
            let query = Query {
                query_type: QueryType::Relational,
                content: "SELECT COUNT(*), kv.value FROM users u JOIN KV_TABLE('user_settings') AS kv ON u.id = kv.key WHERE MATCH(u.email, 'example') GROUP BY kv.value".to_string(),
            };
            let result = rt.block_on(async {
                router.route(query).await
            });
            let _ = black_box(result);
        });
    });
    
    group.finish();
}

/// Бенчмарк: Производительность при различных размерах данных
fn bench_combined_scaling(c: &mut Criterion) {
    let mut group = c.benchmark_group("combined_scaling");
    
    for size in [10, 50, 100, 500].iter() {
        let rt = Runtime::new().unwrap();
        let relational_db = Arc::new(Database::new("test_scaling".to_string()));
        let keyvalue_store = Arc::new(KeyValueStore::new("test_scaling".to_string()));
        let router = QueryRouter::new(RestApiState::with_stores(
            relational_db.clone(),
            keyvalue_store.clone(),
        ));
        
        // Подготовка данных
        rt.block_on(async {
            router.route(Query {
                query_type: QueryType::Relational,
                content: "CREATE TABLE items (id INT, name STRING, description STRING)".to_string(),
            }).await.unwrap();
            
            for i in 1..=*size {
                router.route(Query {
                    query_type: QueryType::Relational,
                    content: format!("INSERT INTO items (id, name, description) VALUES ({}, 'Item{}', 'Description with keywords rust database')", i, i),
                }).await.unwrap();
            }
        });
        
        group.bench_with_input(
            BenchmarkId::from_parameter(size),
            size,
            |b, _| {
                b.iter(|| {
                    let query = Query {
                        query_type: QueryType::Relational,
                        content: "SELECT * FROM items WHERE MATCH(description, 'rust')".to_string(),
                    };
                    let result = rt.block_on(async {
                        router.route(query).await
                    });
                    let _ = black_box(result);
                });
            },
        );
    }
    
    group.finish();
}

criterion_group!(
    benches,
    bench_sql_with_fulltext,
    bench_sql_with_keyvalue,
    bench_combined_queries,
    bench_combined_scaling
);
criterion_main!(benches);

