//! Общие утилиты для StalkDB

use crate::error::{Result, StalkDBError};
use std::hash::{Hash, Hasher};
use std::collections::hash_map::DefaultHasher;

/// Вычислить хеш для данных
pub fn hash(data: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    data.hash(&mut hasher);
    hasher.finish()
}

/// Вычислить хеш строки
pub fn hash_string(s: &str) -> u64 {
    hash(s.as_bytes())
}

/// Проверить валидность имени таблицы/ключа
pub fn validate_name(name: &str) -> Result<()> {
    if name.is_empty() {
        return Err(StalkDBError::InvalidArgument("Name cannot be empty".to_string()));
    }
    
    if name.len() > 255 {
        return Err(StalkDBError::InvalidArgument(
            "Name cannot be longer than 255 characters".to_string()
        ));
    }
    
    // Проверяем допустимые символы (буквы, цифры, подчёркивание, дефис)
    if !name.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-') {
        return Err(StalkDBError::InvalidArgument(
            "Name can only contain alphanumeric characters, underscore and hyphen".to_string()
        ));
    }
    
    // Не может начинаться с цифры
    if name.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
        return Err(StalkDBError::InvalidArgument(
            "Name cannot start with a digit".to_string()
        ));
    }
    
    Ok(())
}

/// Экранировать строку для использования в запросах
pub fn escape_string(s: &str) -> String {
    s.replace("'", "''").replace("\\", "\\\\")
}

/// Утилиты для работы с байтами
pub mod bytes {
    use super::*;
    
    /// Сравнить два байтовых массива
    pub fn compare(a: &[u8], b: &[u8]) -> std::cmp::Ordering {
        a.cmp(b)
    }
    
    /// Найти общий префикс двух байтовых массивов
    pub fn common_prefix(a: &[u8], b: &[u8]) -> usize {
        let min_len = a.len().min(b.len());
        for i in 0..min_len {
            if a[i] != b[i] {
                return i;
            }
        }
        min_len
    }
    
    /// Конвертировать байты в hex строку
    pub fn to_hex(data: &[u8]) -> String {
        data.iter()
            .map(|b| format!("{:02x}", b))
            .collect()
    }
    
    /// Конвертировать hex строку в байты
    pub fn from_hex(hex: &str) -> Result<Vec<u8>> {
        if !hex.len().is_multiple_of(2) {
            return Err(StalkDBError::InvalidArgument(
                "Hex string must have even length".to_string()
            ));
        }
        
        (0..hex.len())
            .step_by(2)
            .map(|i| {
                u8::from_str_radix(&hex[i..i + 2], 16)
                    .map_err(|e| StalkDBError::InvalidArgument(
                        format!("Invalid hex string: {}", e)
                    ))
            })
            .collect()
    }
}

/// Утилиты для работы со временем
pub mod time {
    use chrono::{DateTime, Utc};
    
    /// Получить текущий timestamp в миллисекундах
    pub fn current_timestamp_ms() -> u64 {
        Utc::now().timestamp_millis() as u64
    }
    
    /// Получить текущий timestamp в секундах
    pub fn current_timestamp() -> u64 {
        Utc::now().timestamp() as u64
    }
    
    /// Конвертировать timestamp в DateTime
    pub fn timestamp_to_datetime(timestamp: u64) -> DateTime<Utc> {
        DateTime::from_timestamp(timestamp as i64 / 1000, 0).unwrap_or_default()
    }
}

/// Утилиты для работы с путями
pub mod path {
    use std::path::{Path, PathBuf};
    
    /// Нормализовать путь
    pub fn normalize(path: &Path) -> PathBuf {
        path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
    }
    
    /// Безопасно объединить пути
    pub fn join(base: &Path, parts: &[&str]) -> PathBuf {
        let mut result = base.to_path_buf();
        for part in parts {
            result.push(part);
        }
        result
    }
}

/// Утилиты для валидации данных
pub mod validation {
    use super::*;
    
    /// Проверить что значение не пустое
    pub fn not_empty<T: AsRef<str>>(value: T, field_name: &str) -> Result<()> {
        if value.as_ref().is_empty() {
            Err(StalkDBError::InvalidArgument(
                format!("{} cannot be empty", field_name)
            ))
        } else {
            Ok(())
        }
    }
    
    /// Проверить длину строки
    pub fn length_range<T: AsRef<str>>(
        value: T,
        min: usize,
        max: usize,
        field_name: &str,
    ) -> Result<()> {
        let len = value.as_ref().len();
        if len < min || len > max {
            Err(StalkDBError::InvalidArgument(
                format!("{} length must be between {} and {}", field_name, min, max)
            ))
        } else {
            Ok(())
        }
    }
    
    /// Проверить что число в диапазоне
    pub fn number_range(value: i64, min: i64, max: i64, field_name: &str) -> Result<()> {
        if value < min || value > max {
            Err(StalkDBError::InvalidArgument(
                format!("{} must be between {} and {}", field_name, min, max)
            ))
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_hash() {
        let hash1 = hash(b"test");
        let hash2 = hash(b"test");
        assert_eq!(hash1, hash2);
        
        let hash3 = hash(b"test2");
        assert_ne!(hash1, hash3);
    }

    #[test]
    fn test_validate_name() {
        assert!(validate_name("valid_name").is_ok());
        assert!(validate_name("valid-name").is_ok());
        assert!(validate_name("valid123").is_ok());
        
        assert!(validate_name("").is_err());
        assert!(validate_name("123invalid").is_err());
        assert!(validate_name("invalid name").is_err());
    }

    #[test]
    fn test_bytes_common_prefix() {
        assert_eq!(bytes::common_prefix(b"abc", b"abd"), 2);
        assert_eq!(bytes::common_prefix(b"abc", b"abc"), 3);
        assert_eq!(bytes::common_prefix(b"abc", b"xyz"), 0);
    }

    #[test]
    fn test_bytes_hex() {
        let data = b"hello";
        let hex = bytes::to_hex(data);
        let decoded = bytes::from_hex(&hex).unwrap();
        assert_eq!(decoded, data);
    }

    #[test]
    fn test_validation() {
        assert!(validation::not_empty("test", "field").is_ok());
        assert!(validation::not_empty("", "field").is_err());
        
        assert!(validation::length_range("test", 1, 10, "field").is_ok());
        assert!(validation::length_range("", 1, 10, "field").is_err());
        
        assert!(validation::number_range(5, 1, 10, "field").is_ok());
        assert!(validation::number_range(15, 1, 10, "field").is_err());
    }
}

