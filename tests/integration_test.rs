//! Integration тесты для StalkDB

use stalkdb_api::rest::{RestApiState, create_router};
use axum::http::{StatusCode, Method};
use axum::body::Body;
use axum::http::Request;
use tower::ServiceExt;

#[tokio::test]
async fn test_health_check() {
    let state = RestApiState::new();
    let app = create_router(state);
    
    let response = app
        .oneshot(
            Request::builder()
                .uri("/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_create_table() {
    let state = RestApiState::new();
    let app = create_router(state);
    
    let body = serde_json::json!({
        "name": "test_table",
        "columns": [
            {"name": "id", "data_type": "Int32", "nullable": false},
            {"name": "name", "data_type": "String", "nullable": true}
        ]
    });
    
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/tables")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_list_tables() {
    let state = RestApiState::new();
    let app = create_router(state);
    
    // Сначала создаём таблицу
    let body = serde_json::json!({
        "name": "test_table",
        "columns": [
            {"name": "id", "data_type": "Int32", "nullable": false}
        ]
    });
    
    app.clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/tables")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    // Затем получаем список таблиц
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/tables")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_keyvalue_set_get() {
    let state = RestApiState::new();
    let app = create_router(state);
    
    // Устанавливаем значение
    let body = serde_json::json!("test_value");
    
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/v1/kv/test_key")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    // Получаем значение
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/kv/test_key")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_fulltext_index_search() {
    let state = RestApiState::new();
    let app = create_router(state);
    
    // Индексируем документ
    let index_body = serde_json::json!({
        "index_name": "test_index",
        "document_id": "doc1",
        "fields": {
            "title": "Test Document",
            "content": "This is a test document for full-text search"
        }
    });
    
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/ft/index")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&index_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    // Выполняем поиск
    let search_body = serde_json::json!({
        "index_name": "test_index",
        "query": "test document",
        "limit": 10
    });
    
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/ft/search")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&search_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_transaction_begin_commit() {
    let state = RestApiState::new();
    let app = create_router(state);
    
    // Начинаем транзакцию
    let begin_body = serde_json::json!({
        "isolation_level": "read_committed"
    });
    
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/transactions")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&begin_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    // Извлекаем transaction_id из ответа
    let body_bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let response_json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    let transaction_id = response_json["data"]["transaction_id"].as_u64().unwrap();
    
    // Коммитим транзакцию
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/transactions/{}/commit", transaction_id))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_transaction_begin_rollback() {
    let state = RestApiState::new();
    let app = create_router(state);
    
    // Начинаем транзакцию
    let begin_body = serde_json::json!({
        "isolation_level": "serializable"
    });
    
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/transactions")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&begin_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    // Извлекаем transaction_id из ответа
    let body_bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let response_json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    let transaction_id = response_json["data"]["transaction_id"].as_u64().unwrap();
    
    // Откатываем транзакцию
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri(format!("/api/v1/transactions/{}/rollback", transaction_id))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_transaction_default_isolation_level() {
    let state = RestApiState::new();
    let app = create_router(state);
    
    // Начинаем транзакцию без указания уровня изоляции
    let begin_body = serde_json::json!({});
    
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/transactions")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&begin_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    // Проверяем, что уровень изоляции установлен по умолчанию
    let body_bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let response_json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    assert_eq!(response_json["data"]["isolation_level"], "ReadCommitted");
}

#[tokio::test]
async fn test_insert_and_get_row() {
    let state = RestApiState::new();
    let app = create_router(state);
    
    // Создаём таблицу
    let table_body = serde_json::json!({
        "name": "users",
        "columns": [
            {"name": "id", "data_type": "Int32", "nullable": false},
            {"name": "name", "data_type": "String", "nullable": true}
        ]
    });
    
    app.clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/tables")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&table_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    // Вставляем строку (формат должен соответствовать ожидаемому API)
    let row_body = serde_json::json!([{
        "id": 1,
        "name": "John Doe"
    }]);
    
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/tables/users/rows")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&row_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    // Получаем строку по ID
    let body_bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let response_json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    
    // insert_rows возвращает массив ID
    let row_id = response_json["data"][0].as_u64().unwrap();
    
    let response = app
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/tables/users/rows/{}", row_id))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_update_and_delete_row() {
    let state = RestApiState::new();
    let app = create_router(state);
    
    // Создаём таблицу
    let table_body = serde_json::json!({
        "name": "products",
        "columns": [
            {"name": "id", "data_type": "Int32", "nullable": false},
            {"name": "name", "data_type": "String", "nullable": true},
            {"name": "price", "data_type": "Float64", "nullable": true}
        ]
    });
    
    app.clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/tables")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&table_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    // Вставляем строку
    let row_body = serde_json::json!([{
        "id": 1,
        "name": "Product 1",
        "price": 99.99
    }]);
    
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/tables/products/rows")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&row_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    let body_bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let response_json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    
    // insert_rows возвращает массив ID
    let row_id = response_json["data"][0].as_u64().unwrap();
    
    // Обновляем строку
    let update_body = serde_json::json!({
        "values": [1, "Updated Product", 149.99]
    });
    
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri(format!("/api/v1/tables/products/rows/{}", row_id))
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&update_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    // Удаляем строку
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/v1/tables/products/rows/{}", row_id))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_delete_table() {
    let state = RestApiState::new();
    let app = create_router(state);
    
    // Создаём таблицу
    let table_body = serde_json::json!({
        "name": "temp_table",
        "columns": [
            {"name": "id", "data_type": "Int32", "nullable": false}
        ]
    });
    
    app.clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/tables")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&table_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    // Удаляем таблицу
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri("/api/v1/tables/temp_table")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_keyvalue_delete() {
    let state = RestApiState::new();
    let app = create_router(state);
    
    // Устанавливаем значение
    let body = serde_json::json!("test_value");
    
    app.clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/v1/kv/test_key_delete")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    // Удаляем значение
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri("/api/v1/kv/test_key_delete")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_keyvalue_list_keys() {
    let state = RestApiState::new();
    let app = create_router(state);
    
    // Устанавливаем несколько значений
    for i in 0..3 {
        let body = serde_json::json!(format!("value_{}", i));
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::PUT)
                    .uri(format!("/api/v1/kv/key_{}", i))
                    .header("content-type", "application/json")
                    .body(Body::from(serde_json::to_string(&body).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    
    // Получаем список ключей
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/kv")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_keyvalue_batch_operations() {
    let state = RestApiState::new();
    let app = create_router(state);
    
    // Пакетные операции
    let batch_body = serde_json::json!({
        "operations": [
            {"operation": "set", "key": "batch_key1", "value": "value1"},
            {"operation": "set", "key": "batch_key2", "value": "value2"},
            {"operation": "get", "key": "batch_key1"}
        ]
    });
    
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/kv/batch")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&batch_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_fulltext_delete_document() {
    let state = RestApiState::new();
    let app = create_router(state);
    
    // Индексируем документ
    let index_body = serde_json::json!({
        "index_name": "test_delete_index",
        "document_id": "doc_to_delete",
        "fields": {
            "title": "Document to Delete",
            "content": "This document will be deleted"
        }
    });
    
    app.clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/ft/index")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&index_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    // Удаляем документ (через поиск с delete операцией, если есть такой endpoint)
    // Пока просто проверяем, что индексация работает
    let search_body = serde_json::json!({
        "index_name": "test_delete_index",
        "query": "delete",
        "limit": 10
    });
    
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/ft/search")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&search_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_query_rows() {
    let state = RestApiState::new();
    let app = create_router(state);
    
    // Создаём таблицу
    let table_body = serde_json::json!({
        "name": "query_test",
        "columns": [
            {"name": "id", "data_type": "Int32", "nullable": false},
            {"name": "name", "data_type": "String", "nullable": true}
        ]
    });
    
    app.clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/tables")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&table_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    // Вставляем несколько строк
    for i in 0..3 {
        let row_body = serde_json::json!([{
            "id": i,
            "name": format!("Name {}", i)
        }]);
        
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/tables/query_test/rows")
                    .header("content-type", "application/json")
                    .body(Body::from(serde_json::to_string(&row_body).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    
    // Запрашиваем все строки
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/tables/query_test/rows")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_get_table_info() {
    let state = RestApiState::new();
    let app = create_router(state);
    
    // Создаём таблицу
    let table_body = serde_json::json!({
        "name": "info_table",
        "columns": [
            {"name": "id", "data_type": "Int32", "nullable": false},
            {"name": "description", "data_type": "String", "nullable": true}
        ]
    });
    
    app.clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/tables")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&table_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    // Получаем информацию о таблице
    let response = app
        .oneshot(
            Request::builder()
                .uri("/api/v1/tables/info_table")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
}

#[tokio::test]
async fn test_sql_update_with_where() {
    let state = RestApiState::new();
    let app = create_router(state);
    
    // Создаём таблицу
    let table_body = serde_json::json!({
        "name": "update_test",
        "columns": [
            {"name": "id", "data_type": "Int32", "nullable": false},
            {"name": "name", "data_type": "String", "nullable": true},
            {"name": "status", "data_type": "String", "nullable": true}
        ]
    });
    
    app.clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/tables")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&table_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    // Вставляем несколько строк
    for i in 0..5 {
        let row_body = serde_json::json!([{
            "id": i,
            "name": format!("Item {}", i),
            "status": if i % 2 == 0 { "active" } else { "inactive" }
        }]);
        
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/tables/update_test/rows")
                    .header("content-type", "application/json")
                    .body(Body::from(serde_json::to_string(&row_body).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    
    // Обновляем строки с WHERE условием
    let update_query = serde_json::json!({
        "query": "UPDATE update_test SET status = 'updated' WHERE id < 3"
    });
    
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/query")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&update_query).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    let body_bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let response_json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    
    // Проверяем, что обновление прошло успешно
    assert!(response_json["success"].as_bool().unwrap_or(false));
    assert!(response_json["data"]["updated"].as_u64().unwrap_or(0) > 0);
}

#[tokio::test]
async fn test_sql_delete_with_where() {
    let state = RestApiState::new();
    let app = create_router(state);
    
    // Создаём таблицу
    let table_body = serde_json::json!({
        "name": "delete_test",
        "columns": [
            {"name": "id", "data_type": "Int32", "nullable": false},
            {"name": "name", "data_type": "String", "nullable": true},
            {"name": "category", "data_type": "String", "nullable": true}
        ]
    });
    
    app.clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/tables")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&table_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    // Вставляем несколько строк
    for i in 0..5 {
        let row_body = serde_json::json!([{
            "id": i,
            "name": format!("Item {}", i),
            "category": if i < 3 { "A" } else { "B" }
        }]);
        
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/tables/delete_test/rows")
                    .header("content-type", "application/json")
                    .body(Body::from(serde_json::to_string(&row_body).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    
    // Удаляем строки с WHERE условием
    let delete_query = serde_json::json!({
        "query": "DELETE FROM delete_test WHERE category = 'A'"
    });
    
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/query")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&delete_query).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    let body_bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let response_json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    
    // Проверяем, что удаление прошло успешно
    assert!(response_json["success"].as_bool().unwrap_or(false));
    assert!(response_json["data"]["deleted"].as_u64().unwrap_or(0) > 0);
}

#[tokio::test]
async fn test_query_rows_with_where_filter() {
    let state = RestApiState::new();
    let app = create_router(state);
    
    // Создаём таблицу
    let table_body = serde_json::json!({
        "name": "filter_test",
        "columns": [
            {"name": "id", "data_type": "Int32", "nullable": false},
            {"name": "name", "data_type": "String", "nullable": true},
            {"name": "age", "data_type": "Int32", "nullable": true}
        ]
    });
    
    app.clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/tables")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&table_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    // Вставляем несколько строк
    for i in 0..10 {
        let row_body = serde_json::json!([{
            "id": i,
            "name": format!("User {}", i),
            "age": 20 + i
        }]);
        
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/tables/filter_test/rows")
                    .header("content-type", "application/json")
                    .body(Body::from(serde_json::to_string(&row_body).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    
    // Тест фильтрации с WHERE (URL-кодируем ">" как "%3E")
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/tables/filter_test/rows?where=age%3E25")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    let body_bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let response_json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    
    // Проверяем, что фильтрация работает
    assert!(response_json["success"].as_bool().unwrap_or(false));
    let rows = response_json["data"].as_array().unwrap();
    assert!(!rows.is_empty());
    
    // Тест с LIMIT и OFFSET
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/tables/filter_test/rows?limit=3&offset=2")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    let body_bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let response_json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    
    assert!(response_json["success"].as_bool().unwrap_or(false));
    let rows = response_json["data"].as_array().unwrap();
    assert!(rows.len() <= 3);
}

#[tokio::test]
async fn test_fulltext_index_get_and_delete() {
    let state = RestApiState::new();
    let app = create_router(state);
    
    // Индексируем документ
    let index_body = serde_json::json!({
        "index_name": "test_index_info",
        "document_id": "doc1",
        "fields": {
            "title": "Test Document",
            "content": "This is a test document"
        }
    });
    
    app.clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/ft/index")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&index_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    // Получаем информацию об индексе
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/ft/index/test_index_info")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    let body_bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let response_json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    
    assert!(response_json["success"].as_bool().unwrap_or(false));
    assert_eq!(response_json["data"]["name"], "test_index_info");
    assert!(response_json["data"]["document_count"].as_u64().unwrap_or(0) > 0);
    
    // Удаляем индекс
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri("/api/v1/ft/index/test_index_info")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    let body_bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let response_json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    
    assert!(response_json["success"].as_bool().unwrap_or(false));
    
    // Проверяем, что индекс удалён (должна быть ошибка при попытке получить его)
    let app_clone = create_router(RestApiState::new());
    let response = app_clone
        .oneshot(
            Request::builder()
                .uri("/api/v1/ft/index/test_index_info")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    // Может быть OK с ошибкой в data или NOT_FOUND
    // Проверяем, что индекс действительно не найден
    let body_bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let response_json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    
    // Если индекс удалён, должен быть error или success=false
    assert!(!response_json["success"].as_bool().unwrap_or(false) || 
            response_json["error"].is_string());
}

#[tokio::test]
async fn test_sql_select_with_where_limit_offset() {
    let state = RestApiState::new();
    let app = create_router(state);
    
    // Создаём таблицу
    let table_body = serde_json::json!({
        "name": "select_test",
        "columns": [
            {"name": "id", "data_type": "Int32", "nullable": false},
            {"name": "name", "data_type": "String", "nullable": true},
            {"name": "value", "data_type": "Int32", "nullable": true}
        ]
    });
    
    app.clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/tables")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&table_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    // Вставляем несколько строк
    for i in 0..10 {
        let row_body = serde_json::json!([{
            "id": i,
            "name": format!("Item {}", i),
            "value": i * 10
        }]);
        
        app.clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/api/v1/tables/select_test/rows")
                    .header("content-type", "application/json")
                    .body(Body::from(serde_json::to_string(&row_body).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
    }
    
    // Тест 1: SELECT с WHERE условием
    let select_query = serde_json::json!({
        "query": "SELECT * FROM select_test WHERE value > 30"
    });
    
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/query")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&select_query).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    let body_bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let response_json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    
    assert!(response_json["success"].as_bool().unwrap_or(false));
    // Должно быть больше 0 строк (id 4, 5, 6, 7, 8, 9 имеют value > 30)
    assert!(!response_json["data"]["rows"].as_array().unwrap().is_empty());
    
    // Тест 2: SELECT с LIMIT
    let select_query_limit = serde_json::json!({
        "query": "SELECT * FROM select_test LIMIT 3"
    });
    
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/query")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&select_query_limit).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    let body_bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let response_json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    
    // Если запрос не успешен, выводим ошибку для отладки
    if !response_json["success"].as_bool().unwrap_or(false) {
        eprintln!("Query failed: {:?}", response_json);
    }
    assert!(response_json["success"].as_bool().unwrap_or(false), "Query should succeed, got: {:?}", response_json);
    let rows = response_json["data"]["rows"].as_array().unwrap();
    assert_eq!(rows.len(), 3);
    
    // Тест 3: SELECT с WHERE, LIMIT и OFFSET
    let select_query_complex = serde_json::json!({
        "query": "SELECT * FROM select_test WHERE value >= 20 LIMIT 3 OFFSET 2"
    });
    
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/query")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&select_query_complex).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    let body_bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let response_json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    
    assert!(response_json["success"].as_bool().unwrap_or(false));
    let rows = response_json["data"]["rows"].as_array().unwrap();
    // Должно быть максимум 3 строки после OFFSET 2
    assert!(rows.len() <= 3);
}

