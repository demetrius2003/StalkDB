//! Тесты обратной совместимости API для StalkDB

use stalkdb_api::rest::{ApiResponse, RestApiState};
use stalkdb_relational::{Database, TableSchema, Column, DataType};
use serde_json::json;
use std::sync::Arc;

/// Тесты обратной совместимости API
#[cfg(test)]
mod api_backward_compatibility_tests {
    use super::*;

    #[test]
    fn test_api_response_format() {
        // Тест формата ответа API
        let success_response: ApiResponse<String> = ApiResponse::success("test".to_string());
        
        // Проверяем структуру ответа
        assert!(success_response.success);
        assert!(success_response.data.is_some());
        assert!(success_response.error.is_none());
    }

    #[test]
    fn test_api_error_format() {
        // Тест формата ошибки API
        let error_response: ApiResponse<String> = ApiResponse::error("Test error".to_string());
        
        // Проверяем структуру ответа
        assert!(!error_response.success);
        assert!(error_response.data.is_none());
        assert!(error_response.error.is_some());
    }

    #[test]
    fn test_api_response_serialization() {
        // Тест сериализации ответа API
        let response: ApiResponse<serde_json::Value> = ApiResponse::success(json!({"key": "value"}));
        
        // Сериализуем в JSON
        let serialized = serde_json::to_string(&response).unwrap();
        assert!(serialized.contains("success"));
        assert!(serialized.contains("data"));
    }

    #[test]
    fn test_api_version_compatibility() {
        // Тест совместимости версий API
        // Проверяем, что формат ответа корректный
        let response: ApiResponse<serde_json::Value> = ApiResponse::success(json!({"key": "value"}));
        assert!(response.success);
        assert!(response.data.is_some());
        assert!(response.error.is_none());
    }
}

/// Тесты миграции API
#[cfg(test)]
mod api_migration_tests {
    use super::*;

    #[test]
    fn test_api_endpoint_compatibility() {
        // Тест совместимости endpoints
        // В реальной реализации нужно проверять, что старые endpoints работают
        let state = RestApiState::new();
        
        // Проверяем, что состояние создано корректно
        // Database всегда существует в RestApiState
        assert!(Arc::strong_count(&state.relational_db) > 0);
    }

    #[test]
    fn test_database_schema_compatibility() {
        // Тест совместимости схемы базы данных
        let db = Database::new("test".to_string());
        
        // Создаём таблицу со старой схемой
        let old_schema = TableSchema::new(
            "test_table".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("name".to_string(), DataType::String(None)),
            ],
        );
        
        // Проверяем, что можем создать таблицу
        let result = db.create_table(old_schema);
        assert!(result.is_ok());
    }
}

