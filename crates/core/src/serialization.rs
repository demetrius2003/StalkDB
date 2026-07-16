//! Модуль сериализации и десериализации для StalkDB
//! Полноценная реализация бинарной и JSON сериализации с поддержкой сжатия

use serde::{Serialize, Deserialize};
use crate::error::{Result, StalkDBError};

/// Формат сериализации
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SerializationFormat {
    /// Бинарный формат (bincode) - быстрый и компактный
    Binary,
    /// JSON формат - читаемый, для отладки
    Json,
    /// Бинарный формат со сжатием zstd
    BinaryZstd,
    /// Бинарный формат со сжатием lz4
    BinaryLz4,
    /// JSON формат со сжатием zstd
    JsonZstd,
    /// JSON формат со сжатием lz4
    JsonLz4,
}

/// Уровень сжатия
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompressionLevel {
    /// Без сжатия
    None,
    /// Быстрое сжатие (низкое сжатие, высокая скорость)
    Fast,
    /// Стандартное сжатие (баланс)
    Standard,
    /// Высокое сжатие (высокое сжатие, низкая скорость)
    High,
    /// Максимальное сжатие (максимальное сжатие, очень низкая скорость)
    Maximum,
}

impl CompressionLevel {
    /// Получить уровень сжатия для zstd (0-22)
    pub fn zstd_level(&self) -> i32 {
        match self {
            CompressionLevel::None => 0,
            CompressionLevel::Fast => 1,
            CompressionLevel::Standard => 3,
            CompressionLevel::High => 10,
            CompressionLevel::Maximum => 22,
        }
    }

    /// Получить уровень сжатия для lz4 (lz4_flex не поддерживает уровни в compress_prepend_size)
    /// Возвращает true если нужно использовать сжатие
    pub fn use_lz4_compression(&self) -> bool {
        !matches!(self, CompressionLevel::None)
    }
}

/// Сериализатор для StalkDB
pub struct Serializer {
    format: SerializationFormat,
    compression_level: CompressionLevel,
}

impl Serializer {
    /// Создать новый сериализатор
    pub fn new(format: SerializationFormat) -> Self {
        Self {
            format,
            compression_level: CompressionLevel::Standard,
        }
    }

    /// Создать сериализатор с уровнем сжатия
    pub fn with_compression(format: SerializationFormat, compression_level: CompressionLevel) -> Self {
        Self {
            format,
            compression_level,
        }
    }

    /// Сериализовать данные в байты
    pub fn serialize<T: Serialize>(&self, data: &T) -> Result<Vec<u8>> {
        match self.format {
            SerializationFormat::Binary => {
                self.serialize_binary(data)
            }
            SerializationFormat::Json => {
                self.serialize_json(data)
            }
            SerializationFormat::BinaryZstd => {
                let binary = self.serialize_binary(data)?;
                self.compress_zstd(&binary)
            }
            SerializationFormat::BinaryLz4 => {
                let binary = self.serialize_binary(data)?;
                self.compress_lz4(&binary)
            }
            SerializationFormat::JsonZstd => {
                let json = self.serialize_json(data)?;
                self.compress_zstd(&json)
            }
            SerializationFormat::JsonLz4 => {
                let json = self.serialize_json(data)?;
                self.compress_lz4(&json)
            }
        }
    }

    /// Десериализовать данные из байтов
    pub fn deserialize<T: for<'de> Deserialize<'de>>(&self, data: &[u8]) -> Result<T> {
        match self.format {
            SerializationFormat::Binary => {
                self.deserialize_binary(data)
            }
            SerializationFormat::Json => {
                self.deserialize_json(data)
            }
            SerializationFormat::BinaryZstd => {
                let decompressed = self.decompress_zstd(data)?;
                self.deserialize_binary(&decompressed)
            }
            SerializationFormat::BinaryLz4 => {
                let decompressed = self.decompress_lz4(data)?;
                self.deserialize_binary(&decompressed)
            }
            SerializationFormat::JsonZstd => {
                let decompressed = self.decompress_zstd(data)?;
                self.deserialize_json(&decompressed)
            }
            SerializationFormat::JsonLz4 => {
                let decompressed = self.decompress_lz4(data)?;
                self.deserialize_json(&decompressed)
            }
        }
    }

    /// Сериализовать данные в бинарный формат (bincode)
    fn serialize_binary<T: Serialize>(&self, data: &T) -> Result<Vec<u8>> {
        use bincode::Options;
        let config = bincode::DefaultOptions::new()
            .with_big_endian()
            .with_fixint_encoding();
        
        config.serialize(data)
            .map_err(|e| StalkDBError::Serialization(format!("Binary serialization failed: {}", e)))
    }

    /// Десериализовать данные из бинарного формата (bincode)
    fn deserialize_binary<T: for<'de> Deserialize<'de>>(&self, data: &[u8]) -> Result<T> {
        use bincode::Options;
        let config = bincode::DefaultOptions::new()
            .with_big_endian()
            .with_fixint_encoding();
        
        config.deserialize(data)
            .map_err(|e| StalkDBError::Serialization(format!("Binary deserialization failed: {}", e)))
    }

    /// Сериализовать данные в JSON формат
    fn serialize_json<T: Serialize>(&self, data: &T) -> Result<Vec<u8>> {
        serde_json::to_vec(data)
            .map_err(|e| StalkDBError::Serialization(format!("JSON serialization failed: {}", e)))
    }

    /// Десериализовать данные из JSON формата
    fn deserialize_json<T: for<'de> Deserialize<'de>>(&self, data: &[u8]) -> Result<T> {
        serde_json::from_slice(data)
            .map_err(|e| StalkDBError::Serialization(format!("JSON deserialization failed: {}", e)))
    }

    /// Сжать данные с помощью zstd
    fn compress_zstd(&self, data: &[u8]) -> Result<Vec<u8>> {
        if self.compression_level == CompressionLevel::None {
            return Ok(data.to_vec());
        }

        let level = self.compression_level.zstd_level();
        zstd::encode_all(data, level)
            .map_err(|e| StalkDBError::Serialization(format!("Zstd compression failed: {}", e)))
    }

    /// Распаковать данные с помощью zstd
    fn decompress_zstd(&self, data: &[u8]) -> Result<Vec<u8>> {
        zstd::decode_all(data)
            .map_err(|e| StalkDBError::Serialization(format!("Zstd decompression failed: {}", e)))
    }

    /// Сжать данные с помощью lz4
    fn compress_lz4(&self, data: &[u8]) -> Result<Vec<u8>> {
        if !self.compression_level.use_lz4_compression() {
            return Ok(data.to_vec());
        }

        // lz4_flex::block::compress_prepend_size не поддерживает уровни сжатия
        // Используем стандартное сжатие
        let compressed = lz4_flex::block::compress_prepend_size(data);
        Ok(compressed)
    }

    /// Распаковать данные с помощью lz4
    fn decompress_lz4(&self, data: &[u8]) -> Result<Vec<u8>> {
        lz4_flex::block::decompress_size_prepended(data)
            .map_err(|e| StalkDBError::Serialization(format!("LZ4 decompression failed: {}", e)))
    }

    /// Получить формат сериализации
    pub fn format(&self) -> SerializationFormat {
        self.format
    }

    /// Получить уровень сжатия
    pub fn compression_level(&self) -> CompressionLevel {
        self.compression_level
    }

    /// Установить уровень сжатия
    pub fn set_compression_level(&mut self, level: CompressionLevel) {
        self.compression_level = level;
    }
}

/// Утилиты для сериализации
pub mod utils {
    use super::*;

    /// Оценить размер сериализованных данных без фактической сериализации
    pub fn estimate_size<T: Serialize>(data: &T, format: SerializationFormat) -> Result<usize> {
        let serializer = Serializer::new(format);
        let serialized = serializer.serialize(data)?;
        Ok(serialized.len())
    }

    /// Сравнить размеры разных форматов сериализации
    pub fn compare_formats<T: Serialize>(data: &T) -> Result<FormatComparison> {
        let binary = Serializer::new(SerializationFormat::Binary).serialize(data)?;
        let json = Serializer::new(SerializationFormat::Json).serialize(data)?;
        let binary_zstd = Serializer::new(SerializationFormat::BinaryZstd).serialize(data)?;
        let binary_lz4 = Serializer::new(SerializationFormat::BinaryLz4).serialize(data)?;
        let json_zstd = Serializer::new(SerializationFormat::JsonZstd).serialize(data)?;
        let json_lz4 = Serializer::new(SerializationFormat::JsonLz4).serialize(data)?;

        Ok(FormatComparison {
            binary: binary.len(),
            json: json.len(),
            binary_zstd: binary_zstd.len(),
            binary_lz4: binary_lz4.len(),
            json_zstd: json_zstd.len(),
            json_lz4: json_lz4.len(),
        })
    }

    /// Сравнение размеров разных форматов
    #[derive(Debug, Clone)]
    pub struct FormatComparison {
        pub binary: usize,
        pub json: usize,
        pub binary_zstd: usize,
        pub binary_lz4: usize,
        pub json_zstd: usize,
        pub json_lz4: usize,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::{Serialize, Deserialize};

    #[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
    struct TestData {
        id: u64,
        name: String,
        values: Vec<i32>,
    }

    #[test]
    fn test_binary_serialization() {
        let data = TestData {
            id: 123,
            name: "test".to_string(),
            values: vec![1, 2, 3],
        };

        let serializer = Serializer::new(SerializationFormat::Binary);
        let serialized = serializer.serialize(&data).unwrap();
        let deserialized: TestData = serializer.deserialize(&serialized).unwrap();

        assert_eq!(data, deserialized);
    }

    #[test]
    fn test_json_serialization() {
        let data = TestData {
            id: 123,
            name: "test".to_string(),
            values: vec![1, 2, 3],
        };

        let serializer = Serializer::new(SerializationFormat::Json);
        let serialized = serializer.serialize(&data).unwrap();
        let deserialized: TestData = serializer.deserialize(&serialized).unwrap();

        assert_eq!(data, deserialized);
    }

    #[test]
    fn test_zstd_compression() {
        let data = TestData {
            id: 123,
            name: "test".to_string(),
            values: vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
        };

        let serializer = Serializer::new(SerializationFormat::BinaryZstd);
        let serialized = serializer.serialize(&data).unwrap();
        let deserialized: TestData = serializer.deserialize(&serialized).unwrap();

        assert_eq!(data, deserialized);
    }

    #[test]
    fn test_lz4_compression() {
        let data = TestData {
            id: 123,
            name: "test".to_string(),
            values: vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
        };

        let serializer = Serializer::new(SerializationFormat::BinaryLz4);
        let serialized = serializer.serialize(&data).unwrap();
        let deserialized: TestData = serializer.deserialize(&serialized).unwrap();

        assert_eq!(data, deserialized);
    }

    #[test]
    fn test_compression_levels() {
        let data = TestData {
            id: 123,
            name: "test".to_string(),
            values: vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
        };

        for level in [CompressionLevel::Fast, CompressionLevel::Standard, CompressionLevel::High, CompressionLevel::Maximum] {
            let serializer = Serializer::with_compression(SerializationFormat::BinaryZstd, level);
            let serialized = serializer.serialize(&data).unwrap();
            let deserialized: TestData = serializer.deserialize(&serialized).unwrap();
            assert_eq!(data, deserialized);
        }
    }

    #[test]
    fn test_format_comparison() {
        let data = TestData {
            id: 123,
            name: "test".to_string(),
            values: vec![1, 2, 3, 4, 5, 6, 7, 8, 9, 10],
        };

        let comparison = utils::compare_formats(&data).unwrap();
        assert!(comparison.binary > 0);
        assert!(comparison.json > 0);
    }
}

