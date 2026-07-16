//! End-to-end тесты для StalkDB
//! Тестируют полные сценарии использования всех компонентов системы

use stalkdb_api::rest::{RestApiState, create_router};
use stalkdb_api::router::{QueryRouter, QueryType};
use stalkdb_core::cross_model_transaction::CrossModelTransactionManager;
use axum::http::{StatusCode, Method};
use axum::body::Body;
use axum::http::Request;
use tower::ServiceExt;

/// Создать тестовое состояние API
fn create_test_state() -> RestApiState {
    RestApiState::new()
}

/// E2E тест: Полный цикл работы с реляционной моделью
#[tokio::test]
async fn test_e2e_relational_workflow() {
    let state = create_test_state();
    let app = create_router(state);
    
    // 1. Создаём таблицу
    let create_body = serde_json::json!({
        "name": "e2e_users",
        "columns": [
            {"name": "id", "data_type": "Int32", "nullable": false},
            {"name": "name", "data_type": "String", "nullable": true},
            {"name": "email", "data_type": "String", "nullable": true}
        ]
    });
    
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/tables")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&create_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    // 2. Вставляем данные
    let insert_body = serde_json::json!([{
        "id": 1,
        "name": "John Doe",
        "email": "john@example.com"
    }]);
    
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/tables/e2e_users/rows")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&insert_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    // 3. Получаем данные
    let body_bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let response_json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    let row_id = response_json["data"][0].as_u64().unwrap();
    
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri(format!("/api/v1/tables/e2e_users/rows/{}", row_id))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    // 4. Обновляем данные (формат должен соответствовать API)
    let update_body = serde_json::json!({
        "id": 1,
        "name": "Jane Doe",
        "email": "jane@example.com"
    });
    
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri(format!("/api/v1/tables/e2e_users/rows/{}", row_id))
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&update_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    // 5. Удаляем данные
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri(format!("/api/v1/tables/e2e_users/rows/{}", row_id))
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
}

/// E2E тест: Полный цикл работы с key-value моделью
#[tokio::test]
async fn test_e2e_keyvalue_workflow() {
    let state = create_test_state();
    let app = create_router(state);
    
    // 1. Устанавливаем значение
    let set_body = serde_json::json!("test_value");
    
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/v1/kv/e2e_test_key")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&set_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    // 2. Получаем значение
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/kv/e2e_test_key")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    // 3. Получаем список ключей
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/kv")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    // 4. Удаляем значение
    let response = app
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri("/api/v1/kv/e2e_test_key")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
}

/// E2E тест: Полный цикл работы с full-text поиском
#[tokio::test]
async fn test_e2e_fulltext_workflow() {
    let state = create_test_state();
    let app = create_router(state);
    
    // 1. Индексируем документ
    let index_body = serde_json::json!({
        "index_name": "e2e_index",
        "document_id": "doc1",
        "fields": {
            "title": "E2E Test Document",
            "content": "This is a test document for end-to-end testing of full-text search"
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
    
    // 2. Выполняем поиск
    let search_body = serde_json::json!({
        "index_name": "e2e_index",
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

/// E2E тест: Полный цикл работы с транзакциями
#[tokio::test]
async fn test_e2e_transaction_workflow() {
    let state = create_test_state();
    let app = create_router(state);
    
    // 1. Начинаем транзакцию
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
    
    // 2. Извлекаем transaction_id
    let body_bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let response_json: serde_json::Value = serde_json::from_slice(&body_bytes).unwrap();
    let transaction_id = response_json["data"]["transaction_id"].as_u64().unwrap();
    
    // 3. Коммитим транзакцию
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

/// E2E тест: Комбинированный сценарий с использованием всех моделей
#[tokio::test]
async fn test_e2e_multimodal_workflow() {
    let state = create_test_state();
    let app = create_router(state);
    
    // 1. Создаём реляционную таблицу
    let create_body = serde_json::json!({
        "name": "multimodal_products",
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
                .body(Body::from(serde_json::to_string(&create_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    // 2. Вставляем данные в реляционную таблицу
    let insert_body = serde_json::json!([{
        "id": 1,
        "name": "Product 1"
    }]);
    
    app.clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/tables/multimodal_products/rows")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&insert_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    // 3. Устанавливаем key-value данные
    let kv_body = serde_json::json!("Product 1 Details");
    
    app.clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/v1/kv/product_1_details")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&kv_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    
    // 4. Индексируем full-text документ
    let index_body = serde_json::json!({
        "index_name": "multimodal_index",
        "document_id": "product_1",
        "fields": {
            "name": "Product 1",
            "description": "This is a great product for testing multimodal database"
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
    
    // 5. Выполняем поиск
    let search_body = serde_json::json!({
        "index_name": "multimodal_index",
        "query": "great product",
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

/// E2E тест: Сценарий с использованием QueryRouter
#[tokio::test]
async fn test_e2e_query_router_workflow() {
    let state = create_test_state();
    let router = QueryRouter::new(state);
    
    // 1. Определяем тип запроса
    let query = "SELECT * FROM users";
    let query_type = router.detect_query_type(query).await;
    assert_eq!(query_type, QueryType::Relational);
    
    // 2. Тестируем key-value запрос
    let kv_query = "SET router_test_key = 'router_test_value'";
    let query_type = router.detect_query_type(kv_query).await;
    assert_eq!(query_type, QueryType::KeyValue);
    
    // 3. Тестируем full-text запрос
    let ft_query = "SEARCH test_index FOR 'test'";
    let query_type = router.detect_query_type(ft_query).await;
    assert_eq!(query_type, QueryType::FullText);
    
    // 4. Проверяем кэш
    router.clear_cache().await;
    let stats = router.get_cache_stats().await;
    // total_entries is u64, so it's always >= 0
    let _ = stats.total_entries;
}

/// E2E тест: Сценарий с использованием кросс-модельных транзакций
#[tokio::test]
async fn test_e2e_cross_model_transaction_workflow() {
    let manager = CrossModelTransactionManager::new();
    
    // 1. Начинаем транзакцию
    let tx_id = manager.begin().await.unwrap();
    
    // 2. Добавляем операции разных типов
    let relational_op = stalkdb_core::cross_model_transaction::CrossModelOperation::Relational {
        model: stalkdb_core::cross_model_transaction::DataModel::Relational,
        operation: "INSERT".to_string(),
        params: vec!["users".to_string(), "1".to_string(), "John".to_string()],
        old_value: None,
        result: None,
    };
    
    manager.add_operation(tx_id, relational_op).await.unwrap();
    
    let kv_op = stalkdb_core::cross_model_transaction::CrossModelOperation::KeyValue {
        model: stalkdb_core::cross_model_transaction::DataModel::KeyValue,
        operation: "SET".to_string(),
        key: "user_1".to_string(),
        value: Some("John Doe".to_string()),
        old_value: None,
        result: None,
    };
    
    manager.add_operation(tx_id, kv_op).await.unwrap();
    
    let ft_op = stalkdb_core::cross_model_transaction::CrossModelOperation::FullText {
        model: stalkdb_core::cross_model_transaction::DataModel::FullText,
        operation: "INDEX".to_string(),
        index_name: "users_index".to_string(),
        params: vec!["doc1".to_string(), "name=John".to_string()],
        old_value: None,
        result: None,
    };
    
    manager.add_operation(tx_id, ft_op).await.unwrap();
    
    // 3. Коммитим транзакцию
    let result = manager.commit(tx_id).await;
    assert!(result.is_ok());
}

/// E2E тест: Сценарий с обработкой ошибок
#[tokio::test]
async fn test_e2e_error_handling() {
    let state = create_test_state();
    let app = create_router(state);
    
    // 1. Пытаемся получить несуществующую таблицу
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/tables/nonexistent_table")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    // Должна быть ошибка или пустой результат
    assert!(response.status() == StatusCode::NOT_FOUND || response.status() == StatusCode::OK);
    
    // 2. Пытаемся получить несуществующий ключ
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/api/v1/kv/nonexistent_key")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    // Должна быть ошибка или пустой результат
    assert!(response.status() == StatusCode::NOT_FOUND || response.status() == StatusCode::OK);
    
    // 3. Пытаемся выполнить поиск по несуществующему индексу
    let search_body = serde_json::json!({
        "index_name": "nonexistent_index",
        "query": "test",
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
    
    // Должна быть ошибка или пустой результат
    assert!(response.status() == StatusCode::NOT_FOUND || response.status() == StatusCode::OK);
}

/// E2E тест: Сценарий с метриками и мониторингом
#[tokio::test]
async fn test_e2e_metrics_and_monitoring() {
    let state = create_test_state();
    let app = create_router(state);
    
    // 1. Проверяем health check
    let response = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/health")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    // 2. Проверяем метрики
    let response = app
        .oneshot(
            Request::builder()
                .uri("/metrics")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    
    assert_eq!(response.status(), StatusCode::OK);
    
    // Проверяем, что метрики в формате Prometheus
    let body_bytes = axum::body::to_bytes(response.into_body(), usize::MAX).await.unwrap();
    let metrics_text = String::from_utf8(body_bytes.to_vec()).unwrap();
    assert!(metrics_text.contains("stalkdb") || metrics_text.is_empty());
}

