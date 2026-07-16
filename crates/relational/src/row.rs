//! Строки и значения для реляционного движка

use serde::{Deserialize, Serialize};
use chrono::{DateTime, Utc, NaiveDate, NaiveTime};
use std::hash::{Hash, Hasher};
use std::cmp::Ordering;

/// ID строки
pub type RowId = u64;

/// Значение в ячейке таблицы
#[derive(Debug, Clone, Serialize, Deserialize)]
pub enum Value {
    Null,
    Int32(i32),
    Int64(i64),
    Float32(f32),
    Float64(f64),
    String(String),
    Blob(Vec<u8>),
    DateTime(DateTime<Utc>),
    Date(NaiveDate),
    Time(NaiveTime),
    Boolean(bool),
    Json(serde_json::Value),
    Array(Vec<Value>),
}

impl Value {
    /// Получить тип значения
    pub fn type_name(&self) -> &'static str {
        match self {
            Value::Null => "Null",
            Value::Int32(_) => "Int32",
            Value::Int64(_) => "Int64",
            Value::Float32(_) => "Float32",
            Value::Float64(_) => "Float64",
            Value::String(_) => "String",
            Value::Blob(_) => "Blob",
            Value::DateTime(_) => "DateTime",
            Value::Date(_) => "Date",
            Value::Time(_) => "Time",
            Value::Boolean(_) => "Boolean",
            Value::Json(_) => "Json",
            Value::Array(_) => "Array",
        }
    }

    /// Конвертировать в JSON значение
    pub fn to_json(&self) -> serde_json::Value {
        match self {
            Value::Null => serde_json::Value::Null,
            Value::Int32(v) => serde_json::Value::Number((*v).into()),
            Value::Int64(v) => serde_json::Value::Number((*v).into()),
            Value::Float32(v) => serde_json::Value::Number(
                serde_json::Number::from_f64(*v as f64).unwrap_or(serde_json::Number::from(0))
            ),
            Value::Float64(v) => serde_json::Value::Number(
                serde_json::Number::from_f64(*v).unwrap_or(serde_json::Number::from(0))
            ),
            Value::String(v) => serde_json::Value::String(v.clone()),
            Value::Blob(v) => {
                // Используем hex кодирование вместо base64 (проще, без дополнительных зависимостей)
                serde_json::Value::String(
                    v.iter().map(|b| format!("{:02x}", b)).collect()
                )
            },
            Value::DateTime(v) => serde_json::Value::String(v.to_rfc3339()),
            Value::Date(v) => serde_json::Value::String(v.to_string()),
            Value::Time(v) => serde_json::Value::String(v.to_string()),
            Value::Boolean(v) => serde_json::Value::Bool(*v),
            Value::Json(v) => v.clone(),
            Value::Array(v) => serde_json::Value::Array(
                v.iter().map(|val| val.to_json()).collect()
            ),
        }
    }
}

// Реализация PartialEq для Value
impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::Null, Value::Null) => true,
            (Value::Int32(a), Value::Int32(b)) => a == b,
            (Value::Int64(a), Value::Int64(b)) => a == b,
            (Value::Float32(a), Value::Float32(b)) => a.to_bits() == b.to_bits(),
            (Value::Float64(a), Value::Float64(b)) => a.to_bits() == b.to_bits(),
            (Value::String(a), Value::String(b)) => a == b,
            (Value::Blob(a), Value::Blob(b)) => a == b,
            (Value::DateTime(a), Value::DateTime(b)) => a == b,
            (Value::Date(a), Value::Date(b)) => a == b,
            (Value::Time(a), Value::Time(b)) => a == b,
            (Value::Boolean(a), Value::Boolean(b)) => a == b,
            (Value::Json(a), Value::Json(b)) => a == b,
            (Value::Array(a), Value::Array(b)) => a == b,
            _ => false,
        }
    }
}

// Реализация Eq для Value
impl Eq for Value {}

// Реализация Hash для Value
impl Hash for Value {
    fn hash<H: Hasher>(&self, state: &mut H) {
        match self {
            Value::Null => state.write_u8(0),
            Value::Int32(v) => state.write_i32(*v),
            Value::Int64(v) => state.write_i64(*v),
            Value::Float32(v) => state.write_u32(v.to_bits()),
            Value::Float64(v) => state.write_u64(v.to_bits()),
            Value::String(v) => {
                state.write_u8(1);
                state.write(v.as_bytes());
            },
            Value::Blob(v) => {
                state.write_u8(2);
                state.write(v);
            },
            Value::DateTime(v) => state.write_i64(v.timestamp()),
            Value::Date(v) => {
                state.write_u8(3);
                // Используем формат даты для хэширования
                let date_str = v.format("%Y-%m-%d").to_string();
                state.write(date_str.as_bytes());
            },
            Value::Time(v) => {
                state.write_u8(4);
                // Используем формат времени для хэширования
                let time_str = v.format("%H:%M:%S%.f").to_string();
                state.write(time_str.as_bytes());
            },
            Value::Boolean(v) => state.write_u8(if *v { 1 } else { 0 }),
            Value::Json(v) => {
                // Хэшируем JSON через строковое представление
                state.write_u8(5);
                let json_str = serde_json::to_string(v).unwrap_or_default();
                state.write(json_str.as_bytes());
            },
            Value::Array(v) => {
                state.write_u8(6);
                for val in v {
                    val.hash(state);
                }
            },
        }
    }
}

// Реализация PartialOrd для Value
#[allow(clippy::non_canonical_partial_ord_impl)]
impl PartialOrd for Value {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        match (self, other) {
            (Value::Null, Value::Null) => Some(Ordering::Equal),
            (Value::Null, _) => Some(Ordering::Less),
            (_, Value::Null) => Some(Ordering::Greater),
            (Value::Int32(a), Value::Int32(b)) => a.partial_cmp(b),
            (Value::Int64(a), Value::Int64(b)) => a.partial_cmp(b),
            (Value::Float32(a), Value::Float32(b)) => a.partial_cmp(b),
            (Value::Float64(a), Value::Float64(b)) => a.partial_cmp(b),
            (Value::String(a), Value::String(b)) => a.partial_cmp(b),
            (Value::Blob(a), Value::Blob(b)) => a.partial_cmp(b),
            (Value::DateTime(a), Value::DateTime(b)) => a.partial_cmp(b),
            (Value::Date(a), Value::Date(b)) => a.partial_cmp(b),
            (Value::Time(a), Value::Time(b)) => a.partial_cmp(b),
            (Value::Boolean(a), Value::Boolean(b)) => a.partial_cmp(b),
            (Value::Json(a), Value::Json(b)) => {
                // Сравниваем JSON через строковое представление
                let a_str = serde_json::to_string(a).unwrap_or_default();
                let b_str = serde_json::to_string(b).unwrap_or_default();
                a_str.partial_cmp(&b_str)
            },
            (Value::Array(a), Value::Array(b)) => {
                // Сравниваем массивы поэлементно
                for (a_val, b_val) in a.iter().zip(b.iter()) {
                    if let Some(ord) = a_val.partial_cmp(b_val) {
                        if ord != Ordering::Equal {
                            return Some(ord);
                        }
                    } else {
                        return None;
                    }
                }
                a.len().partial_cmp(&b.len())
            },
            _ => None, // Разные типы не сравнимы
        }
    }
}

// Реализация Ord для Value (требуется для BTreeMap)
// Используем PartialOrd, но с обработкой None как Equal
impl Ord for Value {
    fn cmp(&self, other: &Self) -> Ordering {
        self.partial_cmp(other).unwrap_or(Ordering::Equal)
    }
}

/// Строка таблицы
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Row {
    pub id: RowId,
    pub values: Vec<Value>,
    pub version: u64,  // Для MVCC
}

impl Row {
    pub fn new(id: RowId, values: Vec<Value>) -> Self {
        Self {
            id,
            values,
            version: 0,
        }
    }

    pub fn with_version(mut self, version: u64) -> Self {
        self.version = version;
        self
    }

    /// Получить значение по индексу столбца
    pub fn get(&self, index: usize) -> Option<&Value> {
        self.values.get(index)
    }

    /// Установить значение по индексу столбца
    pub fn set(&mut self, index: usize, value: Value) -> Result<(), String> {
        if index >= self.values.len() {
            return Err(format!("Column index {} out of bounds", index));
        }
        self.values[index] = value;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_row_creation() {
        let row = Row::new(1, vec![
            Value::Int32(42),
            Value::String("test".to_string()),
        ]);
        
        assert_eq!(row.id, 1);
        assert_eq!(row.values.len(), 2);
    }

    #[test]
    fn test_value_to_json() {
        let value = Value::String("test".to_string());
        let json = value.to_json();
        assert_eq!(json, serde_json::Value::String("test".to_string()));
    }
}

