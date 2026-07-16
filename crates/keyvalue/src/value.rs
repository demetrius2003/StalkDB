//! Значения для Key-Value движка

use serde::{Deserialize, Serialize};
use chrono::{DateTime, Utc};

/// Значение в Key-Value хранилище
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum KeyValue {
    Int(i32),
    Int64(i64),
    Float(f64),
    String(String),
    Blob(Vec<u8>),
    List(Vec<KeyValue>),
    Map(std::collections::HashMap<String, KeyValue>),
    Null,
}

impl KeyValue {
    /// Получить тип значения
    pub fn type_name(&self) -> &'static str {
        match self {
            KeyValue::Int(_) => "Int",
            KeyValue::Int64(_) => "Int64",
            KeyValue::Float(_) => "Float",
            KeyValue::String(_) => "String",
            KeyValue::Blob(_) => "Blob",
            KeyValue::List(_) => "List",
            KeyValue::Map(_) => "Map",
            KeyValue::Null => "Null",
        }
    }

    /// Конвертировать в JSON
    pub fn to_json(&self) -> serde_json::Value {
        match self {
            KeyValue::Int(v) => serde_json::Value::Number((*v).into()),
            KeyValue::Int64(v) => serde_json::Value::Number((*v).into()),
            KeyValue::Float(v) => serde_json::Value::Number(
                serde_json::Number::from_f64(*v).unwrap_or(serde_json::Number::from(0))
            ),
            KeyValue::String(v) => serde_json::Value::String(v.clone()),
            KeyValue::Blob(v) => serde_json::Value::String(
                v.iter().map(|b| format!("{:02x}", b)).collect()
            ),
            KeyValue::List(v) => serde_json::Value::Array(
                v.iter().map(|item| item.to_json()).collect()
            ),
            KeyValue::Map(v) => {
                let mut map = serde_json::Map::new();
                for (k, val) in v {
                    map.insert(k.clone(), val.to_json());
                }
                serde_json::Value::Object(map)
            }
            KeyValue::Null => serde_json::Value::Null,
        }
    }

    /// Конвертировать из JSON
    pub fn from_json(json: serde_json::Value) -> Result<Self, String> {
        match json {
            serde_json::Value::Null => Ok(KeyValue::Null),
            serde_json::Value::Bool(_) => Err("Boolean not supported in KeyValue".to_string()),
            serde_json::Value::Number(n) => {
                if let Some(i) = n.as_i64() {
                    if i >= i32::MIN as i64 && i <= i32::MAX as i64 {
                        Ok(KeyValue::Int(i as i32))
                    } else {
                        Ok(KeyValue::Int64(i))
                    }
                } else if let Some(f) = n.as_f64() {
                    Ok(KeyValue::Float(f))
                } else {
                    Err("Invalid number".to_string())
                }
            }
            serde_json::Value::String(s) => {
                // Попробуем определить, это hex строка (blob) или обычная строка
                if s.len() % 2 == 0 && s.chars().all(|c| c.is_ascii_hexdigit()) {
                    // Возможно это hex-encoded blob
                    Ok(KeyValue::String(s))
                } else {
                    Ok(KeyValue::String(s))
                }
            }
            serde_json::Value::Array(arr) => {
                let items: Result<Vec<KeyValue>, String> = arr.into_iter()
                    .map(KeyValue::from_json)
                    .collect();
                Ok(KeyValue::List(items?))
            }
            serde_json::Value::Object(map) => {
                let mut kv_map = std::collections::HashMap::new();
                for (k, v) in map {
                    kv_map.insert(k, KeyValue::from_json(v)?);
                }
                Ok(KeyValue::Map(kv_map))
            }
        }
    }
}

/// Запись в Key-Value хранилище с метаданными
#[derive(Debug, Clone)]
pub struct KeyValueEntry {
    pub key: String,
    pub value: KeyValue,
    pub ttl: Option<DateTime<Utc>>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

impl KeyValueEntry {
    pub fn new(key: String, value: KeyValue) -> Self {
        let now = Utc::now();
        Self {
            key,
            value,
            ttl: None,
            created_at: now,
            updated_at: now,
        }
    }

    pub fn with_ttl(mut self, ttl: DateTime<Utc>) -> Self {
        self.ttl = Some(ttl);
        self
    }

    /// Проверить, истёк ли TTL
    pub fn is_expired(&self) -> bool {
        if let Some(ttl) = self.ttl {
            Utc::now() > ttl
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_keyvalue_to_json() {
        let kv = KeyValue::String("test".to_string());
        let json = kv.to_json();
        assert_eq!(json, serde_json::Value::String("test".to_string()));
    }

    #[test]
    fn test_keyvalue_from_json() {
        let json = serde_json::Value::String("test".to_string());
        let kv = KeyValue::from_json(json).unwrap();
        assert_eq!(kv, KeyValue::String("test".to_string()));
    }

    #[test]
    fn test_entry_expired() {
        let mut entry = KeyValueEntry::new("key".to_string(), KeyValue::String("value".to_string()));
        entry.ttl = Some(Utc::now() - chrono::Duration::seconds(1));
        assert!(entry.is_expired());
    }
}

