//! Документы для Full-Text движка

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Документ для индексации
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Document {
    pub id: String,
    pub fields: HashMap<String, String>,
    pub metadata: HashMap<String, serde_json::Value>,
}

impl Document {
    pub fn new(id: String) -> Self {
        Self {
            id,
            fields: HashMap::new(),
            metadata: HashMap::new(),
        }
    }

    pub fn with_field(mut self, name: String, value: String) -> Self {
        self.fields.insert(name, value);
        self
    }

    pub fn with_metadata(mut self, key: String, value: serde_json::Value) -> Self {
        self.metadata.insert(key, value);
        self
    }

    /// Получить все текстовые поля для индексации
    pub fn get_text_content(&self) -> String {
        self.fields.values().map(|s| s.as_str()).collect::<Vec<_>>().join(" ")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_document_creation() {
        let doc = Document::new("doc1".to_string())
            .with_field("title".to_string(), "Test Title".to_string())
            .with_field("content".to_string(), "Test Content".to_string());
        
        assert_eq!(doc.id, "doc1");
        assert_eq!(doc.fields.len(), 2);
    }

    #[test]
    fn test_get_text_content() {
        let doc = Document::new("doc1".to_string())
            .with_field("title".to_string(), "Test".to_string())
            .with_field("content".to_string(), "Content".to_string());
        
        let text = doc.get_text_content();
        assert!(text.contains("Test"));
        assert!(text.contains("Content"));
    }
}

