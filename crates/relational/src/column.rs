//! Столбцы и типы данных для реляционного движка

use serde::{Deserialize, Serialize};

/// Тип данных столбца
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum DataType {
    Int32,
    Int64,
    Float32,
    Float64,
    String(Option<usize>),  // max length, None = unlimited
    Text,
    Blob,
    DateTime,
    Date,
    Time,
    Boolean,
    Json,
    Array(Box<DataType>),
}

/// Столбец таблицы
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Column {
    pub name: String,
    pub data_type: DataType,
    pub nullable: bool,
    pub default: Option<Value>,
    pub unique: bool,
    pub primary_key: bool,
}

impl Column {
    pub fn new(name: String, data_type: DataType) -> Self {
        Self {
            name,
            data_type,
            nullable: true,
            default: None,
            unique: false,
            primary_key: false,
        }
    }

    pub fn with_nullable(mut self, nullable: bool) -> Self {
        self.nullable = nullable;
        self
    }

    pub fn with_default(mut self, default: Value) -> Self {
        self.default = Some(default);
        self
    }

    pub fn with_unique(mut self, unique: bool) -> Self {
        self.unique = unique;
        self
    }

    pub fn with_primary_key(mut self, primary_key: bool) -> Self {
        self.primary_key = primary_key;
        self
    }
}

use crate::row::Value;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_column_creation() {
        let column = Column::new("id".to_string(), DataType::Int32)
            .with_nullable(false)
            .with_primary_key(true);
        
        assert_eq!(column.name, "id");
        assert!(!column.nullable);
        assert!(column.primary_key);
    }
}

