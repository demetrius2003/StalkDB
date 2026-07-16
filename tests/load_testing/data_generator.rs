//! Генератор тестовых данных для нагрузочного тестирования

use std::collections::HashMap;
use rand::Rng;
use serde_json::Value;

/// Генератор тестовых данных
pub struct DataGenerator {
    rng: rand::rngs::ThreadRng,
}

impl DataGenerator {
    /// Создать новый генератор данных
    pub fn new() -> Self {
        Self {
            rng: rand::thread_rng(),
        }
    }

    /// Сгенерировать случайное целое число
    pub fn random_int(&mut self, min: i64, max: i64) -> i64 {
        self.rng.gen_range(min..=max)
    }

    /// Сгенерировать случайную строку
    pub fn random_string(&mut self, length: usize) -> String {
        const CHARSET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789";
        (0..length)
            .map(|_| {
                let idx = self.rng.gen_range(0..CHARSET.len());
                CHARSET[idx] as char
            })
            .collect()
    }

    /// Сгенерировать случайное имя
    pub fn random_name(&mut self) -> String {
        let names = vec![
            "Alice", "Bob", "Charlie", "David", "Eve", "Frank", "Grace", "Henry",
            "Ivy", "Jack", "Kate", "Liam", "Mia", "Noah", "Olivia", "Paul",
        ];
        let idx = self.rng.gen_range(0..names.len());
        format!("{}{}", names[idx], self.rng.gen_range(1000..9999))
    }

    /// Сгенерировать случайный email
    pub fn random_email(&mut self) -> String {
        format!("user{}@example.com", self.rng.gen_range(1000..999999))
    }

    /// Сгенерировать данные для реляционной таблицы
    pub fn generate_relational_row(&mut self, table_name: &str) -> HashMap<String, Value> {
        let mut row = HashMap::new();
        
        match table_name {
            "users" => {
                row.insert("id".to_string(), Value::Number(self.random_int(1, 1000000).into()));
                row.insert("name".to_string(), Value::String(self.random_name()));
                row.insert("email".to_string(), Value::String(self.random_email()));
                row.insert("age".to_string(), Value::Number(self.rng.gen_range(18..100).into()));
            }
            "products" => {
                row.insert("id".to_string(), Value::Number(self.random_int(1, 100000).into()));
                row.insert("name".to_string(), Value::String(format!("Product_{}", self.random_string(8))));
                row.insert("price".to_string(), Value::Number((self.rng.gen_range(100..10000) as f64 / 100.0).into()));
                row.insert("stock".to_string(), Value::Number(self.rng.gen_range(0..1000).into()));
            }
            _ => {
                // Генерируем общие данные
                row.insert("id".to_string(), Value::Number(self.random_int(1, 1000000).into()));
                row.insert("data".to_string(), Value::String(self.random_string(50)));
            }
        }
        
        row
    }

    /// Сгенерировать данные для key-value хранилища
    pub fn generate_keyvalue_pair(&mut self) -> (String, String) {
        let key = format!("key_{}", self.random_string(10));
        let value = self.random_string(100);
        (key, value)
    }

    /// Сгенерировать документ для полнотекстового поиска
    pub fn generate_fulltext_document(&mut self, doc_id: u64) -> HashMap<String, String> {
        let mut doc = HashMap::new();
        doc.insert("id".to_string(), doc_id.to_string());
        doc.insert("title".to_string(), format!("Document Title {}", self.random_string(20)));
        doc.insert("content".to_string(), self.random_string(500));
        doc.insert("author".to_string(), self.random_name());
        doc
    }

    /// Сгенерировать пакет данных
    pub fn generate_batch(&mut self, count: usize, table_name: &str) -> Vec<HashMap<String, Value>> {
        (0..count)
            .map(|_| self.generate_relational_row(table_name))
            .collect()
    }
}

impl Default for DataGenerator {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_data_generator() {
        let mut gen = DataGenerator::new();
        
        let int = gen.random_int(1, 100);
        assert!(int >= 1 && int <= 100);
        
        let string = gen.random_string(10);
        assert_eq!(string.len(), 10);
        
        let row = gen.generate_relational_row("users");
        assert!(row.contains_key("id"));
        assert!(row.contains_key("name"));
    }
}

