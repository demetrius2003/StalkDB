#![no_main]

use libfuzzer_sys::fuzz_target;
use stalkdb_core::serialization::{Serializer, SerializationFormat};

// Простая структура для тестирования сериализации
#[derive(serde::Serialize, serde::Deserialize)]
struct TestData {
    id: u64,
    name: String,
    value: i32,
    data: Vec<u8>,
}

fuzz_target!(|data: &[u8]| {
    // Создаём тестовую структуру из входных данных
    let test_data = TestData {
        id: if data.len() > 0 { data[0] as u64 } else { 0 },
        name: String::from_utf8_lossy(data).to_string(),
        value: if data.len() > 1 { data[1] as i32 } else { 0 },
        data: data.to_vec(),
    };

    // Тестируем бинарную сериализацию
    let binary_serializer = Serializer::new(SerializationFormat::Binary);
    if let Ok(serialized) = binary_serializer.serialize(&test_data) {
        // Пытаемся десериализовать обратно
        let _ = binary_serializer.deserialize::<TestData>(&serialized);
    }

    // Тестируем JSON сериализацию
    let json_serializer = Serializer::new(SerializationFormat::Json);
    if let Ok(serialized) = json_serializer.serialize(&test_data) {
        // Пытаемся десериализовать обратно
        let _ = json_serializer.deserialize::<TestData>(&serialized);
    }
    
    // Также тестируем десериализацию произвольных байтов
    let binary_serializer = Serializer::new(SerializationFormat::Binary);
    let _ = binary_serializer.deserialize::<TestData>(data);
    
    let json_serializer = Serializer::new(SerializationFormat::Json);
    if let Ok(json_str) = std::str::from_utf8(data) {
        let _ = json_serializer.deserialize::<TestData>(json_str.as_bytes());
    }
});

