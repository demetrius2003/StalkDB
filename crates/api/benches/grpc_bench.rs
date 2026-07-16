//! Бенчмарки производительности для gRPC сервисов

use criterion::{black_box, criterion_group, criterion_main, Criterion};
use stalkdb_api::generated::stalkdb::full_text_service_server::FullTextService;
use stalkdb_api::generated::stalkdb::key_value_service_server::KeyValueService;
use stalkdb_api::generated::stalkdb::relational_service_server::RelationalService;
use stalkdb_api::generated::stalkdb::value::Value as ProtoValueKind;
use stalkdb_api::grpc::GrpcState;
use stalkdb_api::grpc::services::{FullTextServiceImpl, KeyValueServiceImpl, RelationalServiceImpl};
use stalkdb_keyvalue::KeyValueStore;
use stalkdb_relational::Database;
use std::sync::Arc;
use tonic::Request;

/// Бенчмарк gRPC запросов к реляционному сервису
fn bench_grpc_relational(c: &mut Criterion) {
    let mut group = c.benchmark_group("grpc_relational");

    let relational_db = Arc::new(Database::new("test".to_string()));
    let keyvalue_store = Arc::new(KeyValueStore::new("test".to_string()));
    let state = GrpcState::new(relational_db, keyvalue_store);
    let service = RelationalServiceImpl::new(state);

    group.bench_function("list_tables", |b| {
        b.iter(|| {
            use stalkdb_api::generated::stalkdb::ListTablesRequest;
            let request = Request::new(ListTablesRequest {});
            let result = tokio::runtime::Runtime::new().unwrap().block_on(
                RelationalService::list_tables(&service, request),
            );
            let _ = black_box(result);
        });
    });

    group.bench_function("query_rows", |b| {
        b.iter(|| {
            use stalkdb_api::generated::stalkdb::QueryRowsRequest;
            let request = Request::new(QueryRowsRequest {
                table_name: "test".to_string(),
                filter: String::new(),
                limit: 100,
                offset: 0,
            });
            let result = tokio::runtime::Runtime::new().unwrap().block_on(
                RelationalService::query_rows(&service, request),
            );
            let _ = black_box(result);
        });
    });

    group.finish();
}

/// Бенчмарк gRPC запросов к key-value сервису
fn bench_grpc_keyvalue(c: &mut Criterion) {
    let mut group = c.benchmark_group("grpc_keyvalue");

    let relational_db = Arc::new(Database::new("test".to_string()));
    let keyvalue_store = Arc::new(KeyValueStore::new("test".to_string()));
    let state = GrpcState::new(relational_db, keyvalue_store);
    let service = KeyValueServiceImpl::new(state);

    tokio::runtime::Runtime::new().unwrap().block_on(async {
        let store = &service.state.keyvalue_store;
        let _ = store.create_table("default".to_string());
    });

    group.bench_function("get", |b| {
        b.iter(|| {
            use stalkdb_api::generated::stalkdb::GetRequest;
            let request = Request::new(GetRequest {
                key: "test_key".to_string(),
                table: "default".to_string(),
            });
            let result = tokio::runtime::Runtime::new().unwrap().block_on(
                KeyValueService::get(&service, request),
            );
            let _ = black_box(result);
        });
    });

    group.bench_function("set", |b| {
        b.iter(|| {
            use stalkdb_api::generated::stalkdb::{SetRequest, Value as ProtoValue};
            let request = Request::new(SetRequest {
                key: "test_key".to_string(),
                value: Some(ProtoValue {
                    value: Some(ProtoValueKind::Int32Value(42)),
                }),
                table: "default".to_string(),
                ttl: 0,
            });
            let result = tokio::runtime::Runtime::new().unwrap().block_on(
                KeyValueService::set(&service, request),
            );
            let _ = black_box(result);
        });
    });

    group.finish();
}

/// Бенчмарк gRPC запросов к full-text сервису
fn bench_grpc_fulltext(c: &mut Criterion) {
    let mut group = c.benchmark_group("grpc_fulltext");

    let relational_db = Arc::new(Database::new("test".to_string()));
    let keyvalue_store = Arc::new(KeyValueStore::new("test".to_string()));
    let state = GrpcState::new(relational_db, keyvalue_store);
    let service = FullTextServiceImpl::new(state);

    group.bench_function("search", |b| {
        b.iter(|| {
            use stalkdb_api::generated::stalkdb::SearchRequest;
            let request = Request::new(SearchRequest {
                index_name: "test_index".to_string(),
                query: "test query".to_string(),
                limit: 10,
                offset: 0,
            });
            let result = tokio::runtime::Runtime::new().unwrap().block_on(
                FullTextService::search(&service, request),
            );
            let _ = black_box(result);
        });
    });

    group.finish();
}

criterion_group!(
    benches,
    bench_grpc_relational,
    bench_grpc_keyvalue,
    bench_grpc_fulltext
);
criterion_main!(benches);
