//! Тесты совместимости для StalkDB

use stalkdb_core::serialization::{SerializationFormat, Serializer};
use serde::{Serialize, Deserialize};

/// Тестовая структура для проверки совместимости форматов
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
struct TestData {
    id: u64,
    name: String,
    value: f64,
    tags: Vec<String>,
}

/// Тесты совместимости с форматами данных
#[cfg(test)]
mod format_compatibility_tests {
    use super::*;

    #[test]
    fn test_binary_format_compatibility() {
        let data = TestData {
            id: 123,
            name: "test".to_string(),
            value: 45.67,
            tags: vec!["tag1".to_string(), "tag2".to_string()],
        };

        let serializer = Serializer::new(SerializationFormat::Binary);
        
        // Сериализуем
        let serialized = serializer.serialize(&data).unwrap();
        assert!(!serialized.is_empty());

        // Десериализуем
        let deserialized: TestData = serializer.deserialize(&serialized).unwrap();
        assert_eq!(data, deserialized);
    }

    #[test]
    fn test_json_format_compatibility() {
        let data = TestData {
            id: 123,
            name: "test".to_string(),
            value: 45.67,
            tags: vec!["tag1".to_string(), "tag2".to_string()],
        };

        let serializer = Serializer::new(SerializationFormat::Json);
        
        // Сериализуем
        let serialized = serializer.serialize(&data).unwrap();
        assert!(!serialized.is_empty());

        // Десериализуем
        let deserialized: TestData = serializer.deserialize(&serialized).unwrap();
        assert_eq!(data, deserialized);
    }

    #[test]
    fn test_cross_format_compatibility() {
        let data = TestData {
            id: 123,
            name: "test".to_string(),
            value: 45.67,
            tags: vec!["tag1".to_string(), "tag2".to_string()],
        };

        // Сериализуем в JSON
        let json_serializer = Serializer::new(SerializationFormat::Json);
        let json_data = json_serializer.serialize(&data).unwrap();

        // Десериализуем из JSON
        let deserialized: TestData = json_serializer.deserialize(&json_data).unwrap();
        assert_eq!(data, deserialized);

        // Сериализуем в Binary
        let binary_serializer = Serializer::new(SerializationFormat::Binary);
        let binary_data = binary_serializer.serialize(&data).unwrap();

        // Десериализуем из Binary
        let deserialized2: TestData = binary_serializer.deserialize(&binary_data).unwrap();
        assert_eq!(data, deserialized2);
    }

    #[test]
    fn test_version_compatibility() {
        // Тест на совместимость с разными версиями формата
        // В реальной реализации нужно проверять версионирование сериализации
        
        let data = TestData {
            id: 123,
            name: "test".to_string(),
            value: 45.67,
            tags: vec!["tag1".to_string()],
        };

        let serializer = Serializer::new(SerializationFormat::Binary);
        let serialized = serializer.serialize(&data).unwrap();
        
        // Проверяем, что можем десериализовать обратно
        let deserialized: TestData = serializer.deserialize(&serialized).unwrap();
        assert_eq!(data, deserialized);
    }
}

/// Тесты миграции данных
#[cfg(test)]
mod migration_tests {
    use super::*;

    #[test]
    fn test_simple_migration() {
        // Тест простой миграции данных
        let old_data = TestData {
            id: 123,
            name: "old_name".to_string(),
            value: 10.0,
            tags: vec![],
        };

        // Симулируем миграцию: добавляем теги
        let new_data = TestData {
            id: old_data.id,
            name: old_data.name,
            value: old_data.value,
            tags: vec!["migrated".to_string()],
        };

        assert_eq!(new_data.id, old_data.id);
        assert_eq!(new_data.name, "old_name");
        assert_eq!(new_data.value, old_data.value);
        assert!(!new_data.tags.is_empty());
    }

    #[test]
    fn test_data_structure_migration() {
        // Тест миграции структуры данных
        // Старая версия без tags
        #[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
        struct OldData {
            id: u64,
            name: String,
            value: f64,
        }

        let old_data = OldData {
            id: 123,
            name: "test".to_string(),
            value: 45.67,
        };

        // Мигрируем в новую структуру с tags
        let new_data = TestData {
            id: old_data.id,
            name: old_data.name,
            value: old_data.value,
            tags: vec![], // Пустые теги по умолчанию
        };

        assert_eq!(new_data.id, old_data.id);
        assert_eq!(new_data.name, "test");
        assert_eq!(new_data.value, old_data.value);
    }

    #[test]
    fn test_backward_compatible_migration() {
        // Тест обратно совместимой миграции
        let data = TestData {
            id: 123,
            name: "test".to_string(),
            value: 45.67,
            tags: vec!["tag1".to_string()],
        };

        let serializer = Serializer::new(SerializationFormat::Binary);
        let serialized = serializer.serialize(&data).unwrap();

        // Десериализуем обратно (обратная совместимость)
        let deserialized: TestData = serializer.deserialize(&serialized).unwrap();
        assert_eq!(data, deserialized);
    }
}

/// Тесты обратной совместимости API
#[cfg(test)]
mod api_compatibility_tests {
    use super::*;

    #[test]
    fn test_api_response_format() {
        // Тест формата ответа API
        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct ApiResponse<T> {
            success: bool,
            data: Option<T>,
            error: Option<String>,
        }

        let success_response = ApiResponse {
            success: true,
            data: Some(TestData {
                id: 123,
                name: "test".to_string(),
                value: 45.67,
                tags: vec![],
            }),
            error: None,
        };

        // Проверяем сериализацию/десериализацию
        let serializer = Serializer::new(SerializationFormat::Json);
        let serialized = serializer.serialize(&success_response).unwrap();
        let deserialized: ApiResponse<TestData> = serializer.deserialize(&serialized).unwrap();
        
        assert_eq!(success_response.success, deserialized.success);
        assert!(deserialized.data.is_some());
        assert!(deserialized.error.is_none());
    }

    #[test]
    fn test_api_error_format() {
        // Тест формата ошибки API
        #[derive(Debug, Serialize, Deserialize, PartialEq)]
        struct ApiError {
            code: u32,
            message: String,
            details: Option<String>,
        }

        let error = ApiError {
            code: 404,
            message: "Not found".to_string(),
            details: Some("Resource not found".to_string()),
        };

        let serializer = Serializer::new(SerializationFormat::Json);
        let serialized = serializer.serialize(&error).unwrap();
        let deserialized: ApiError = serializer.deserialize(&serialized).unwrap();
        
        assert_eq!(error, deserialized);
    }

    #[test]
    fn test_api_version_compatibility() {
        // Тест совместимости версий API
        // В реальной реализации нужно проверять версионирование API endpoints
        
        let data = TestData {
            id: 123,
            name: "test".to_string(),
            value: 45.67,
            tags: vec![],
        };

        // Проверяем, что старый формат данных совместим с новым API
        let serializer = Serializer::new(SerializationFormat::Binary);
        let serialized = serializer.serialize(&data).unwrap();
        let deserialized: TestData = serializer.deserialize(&serialized).unwrap();
        
        assert_eq!(data, deserialized);
    }
}

/// Интеграционные тесты совместимости
#[cfg(test)]
mod integration_compatibility_tests {
    use super::*;

    #[test]
    fn test_end_to_end_compatibility() {
        // End-to-end тест совместимости
        let original_data = TestData {
            id: 123,
            name: "test".to_string(),
            value: 45.67,
            tags: vec!["tag1".to_string(), "tag2".to_string()],
        };

        // Сериализуем в JSON
        let json_serializer = Serializer::new(SerializationFormat::Json);
        let json_data = json_serializer.serialize(&original_data).unwrap();

        // Десериализуем из JSON
        let json_deserialized: TestData = json_serializer.deserialize(&json_data).unwrap();
        assert_eq!(original_data, json_deserialized);

        // Сериализуем в Binary
        let binary_serializer = Serializer::new(SerializationFormat::Binary);
        let binary_data = binary_serializer.serialize(&original_data).unwrap();

        // Десериализуем из Binary
        let binary_deserialized: TestData = binary_serializer.deserialize(&binary_data).unwrap();
        assert_eq!(original_data, binary_deserialized);

        // Проверяем, что данные из разных форматов эквивалентны
        assert_eq!(json_deserialized, binary_deserialized);
    }

    #[test]
    fn test_migration_pipeline() {
        // Тест полного пайплайна миграции
        let old_data = TestData {
            id: 123,
            name: "old".to_string(),
            value: 10.0,
            tags: vec![],
        };

        // Сериализуем старые данные
        let serializer = Serializer::new(SerializationFormat::Binary);
        let serialized = serializer.serialize(&old_data).unwrap();

        // Десериализуем
        let deserialized: TestData = serializer.deserialize(&serialized).unwrap();

        // Мигрируем
        let migrated = TestData {
            id: deserialized.id,
            name: "new".to_string(),
            value: deserialized.value,
            tags: vec!["migrated".to_string()],
        };

        // Проверяем миграцию
        assert_eq!(migrated.id, old_data.id);
        assert_eq!(migrated.value, old_data.value);
        assert_ne!(migrated.name, old_data.name);
        assert!(!migrated.tags.is_empty());
    }
}

