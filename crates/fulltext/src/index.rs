//! Индексы для Full-Text движка

use crate::document::Document;
use crate::error::{Result, FullTextError};
use crate::normalize::{Language, tokenize_and_stem};
use crate::harray::{HArray, string_to_u32_array};
use std::collections::HashMap;
use std::sync::{Arc, RwLock};

/// Инвертированный индекс (term -> document_ids)
/// Используется для обратной совместимости и fallback
type InvertedIndex = HashMap<String, Vec<Posting>>;

/// Постинг (запись в инвертированном индексе)
#[derive(Debug, Clone)]
pub struct Posting {
    pub document_id: String,
    pub term_frequency: u32,
    pub positions: Vec<u32>, // Позиции слова в документе
}

/// Full-Text индекс
pub struct FullTextIndex {
    pub name: String,
    pub documents: Arc<RwLock<HashMap<String, Document>>>, // document_id -> Document
    pub inverted_index: Arc<RwLock<InvertedIndex>>, // term -> postings (для обратной совместимости)
    /// HArray для быстрого поиска терминов (term -> posting_list_id)
    pub harray_index: Arc<RwLock<HArray>>, // term (Vec<u32>) -> posting_list_id (u32)
    /// Хранилище постингов (posting_list_id -> Vec<Posting>)
    pub postings_store: Arc<RwLock<HashMap<u32, Vec<Posting>>>>, // posting_list_id -> postings
    /// Счётчик для генерации уникальных ID списков постингов
    posting_list_id_counter: Arc<std::sync::atomic::AtomicU32>,
    pub document_count: Arc<std::sync::atomic::AtomicU64>,
    pub language: Language,
    pub filter_stop_words: bool,
    /// Использовать HArray для индексации (по умолчанию true)
    pub use_harray: bool,
}

impl FullTextIndex {
    pub fn new(name: String) -> Self {
        Self {
            name,
            documents: Arc::new(RwLock::new(HashMap::new())),
            inverted_index: Arc::new(RwLock::new(HashMap::new())),
            harray_index: Arc::new(RwLock::new(HArray::new(4096))),
            postings_store: Arc::new(RwLock::new(HashMap::new())),
            posting_list_id_counter: Arc::new(std::sync::atomic::AtomicU32::new(1)),
            document_count: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            language: Language::Both,
            filter_stop_words: true,
            use_harray: true,
        }
    }

    pub fn with_language(name: String, language: Language) -> Self {
        Self {
            name,
            documents: Arc::new(RwLock::new(HashMap::new())),
            inverted_index: Arc::new(RwLock::new(HashMap::new())),
            harray_index: Arc::new(RwLock::new(HArray::new(4096))),
            postings_store: Arc::new(RwLock::new(HashMap::new())),
            posting_list_id_counter: Arc::new(std::sync::atomic::AtomicU32::new(1)),
            document_count: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            language,
            filter_stop_words: true,
            use_harray: true,
        }
    }

    pub fn with_options(name: String, language: Language, filter_stop_words: bool) -> Self {
        Self {
            name,
            documents: Arc::new(RwLock::new(HashMap::new())),
            inverted_index: Arc::new(RwLock::new(HashMap::new())),
            harray_index: Arc::new(RwLock::new(HArray::new(4096))),
            postings_store: Arc::new(RwLock::new(HashMap::new())),
            posting_list_id_counter: Arc::new(std::sync::atomic::AtomicU32::new(1)),
            document_count: Arc::new(std::sync::atomic::AtomicU64::new(0)),
            language,
            filter_stop_words,
            use_harray: true,
        }
    }

    /// Получить следующий уникальный ID для списка постингов
    fn next_posting_list_id(&self) -> u32 {
        self.posting_list_id_counter.fetch_add(1, std::sync::atomic::Ordering::SeqCst)
    }

    /// Индексировать документ
    pub fn index_document(&self, document: Document) -> Result<()> {
        // Токенизация и нормализация текста с стеммингом
        let text = document.get_text_content();
        let terms = tokenize_and_stem(&text, self.language, self.filter_stop_words);
        
        let mut documents = self.documents.write()
            .map_err(|_| FullTextError::Storage("Failed to acquire write lock".to_string()))?;
        let mut inverted_index = self.inverted_index.write()
            .map_err(|_| FullTextError::Storage("Failed to acquire write lock".to_string()))?;
        
        // Удаляем старый индекс для этого документа
        if documents.contains_key(&document.id) {
            Self::remove_document_from_index(&mut inverted_index, &document.id);
            if self.use_harray {
                Self::remove_document_from_harray_index(
                    &mut *self.harray_index.write()
                        .map_err(|_| FullTextError::Storage("Failed to acquire write lock".to_string()))?,
                    &mut *self.postings_store.write()
                        .map_err(|_| FullTextError::Storage("Failed to acquire write lock".to_string()))?,
                    &document.id
                )?;
            }
        }
        
        // Сохраняем document.id до перемещения document
        let document_id = document.id.clone();
        
        // Добавляем документ
        documents.insert(document_id.clone(), document);
        
        if self.use_harray {
            // Используем HArray для индексации
            let mut harray = self.harray_index.write()
                .map_err(|_| FullTextError::Storage("Failed to acquire write lock".to_string()))?;
            let mut postings_store = self.postings_store.write()
                .map_err(|_| FullTextError::Storage("Failed to acquire write lock".to_string()))?;
            
            // Группируем термины по позициям для создания постингов
            let mut term_postings: HashMap<String, Vec<u32>> = HashMap::new();
            for (position, term) in terms.iter().enumerate() {
                term_postings.entry(term.clone()).or_default().push(position as u32);
            }
            
            // Обновляем HArray индекс и хранилище постингов
            for (term, positions) in term_postings {
                let term_key = string_to_u32_array(&term);
                
                // Получаем или создаём posting_list_id
                let posting_list_id = if let Some(existing_id) = harray.get_value_by_key(&term_key) {
                    existing_id
                } else {
                    let new_id = self.next_posting_list_id();
                    harray.insert(&term_key, new_id)
                        .map_err(|e| FullTextError::Storage(format!("HArray insert error: {}", e)))?;
                    new_id
                };
                
                // Получаем или создаём список постингов
                let postings = postings_store.entry(posting_list_id)
                    .or_insert_with(Vec::new);
                
                // Ищем существующий постинг для этого документа
                if let Some(existing) = postings.iter_mut().find(|p| p.document_id == document_id) {
                    existing.term_frequency += positions.len() as u32;
                    existing.positions.extend(positions);
                } else {
                    postings.push(Posting {
                        document_id: document_id.clone(),
                        term_frequency: positions.len() as u32,
                        positions,
                    });
                }
            }
        } else {
            // Используем старый HashMap индекс (для обратной совместимости)
            for (position, term) in terms.iter().enumerate() {
                let posting = inverted_index
                    .entry(term.clone())
                    .or_insert_with(Vec::new);
                
                // Ищем существующий постинг для этого документа
                if let Some(existing) = posting.iter_mut().find(|p| p.document_id == document_id) {
                    existing.term_frequency += 1;
                    existing.positions.push(position as u32);
                } else {
                    posting.push(Posting {
                        document_id: document_id.clone(),
                        term_frequency: 1,
                        positions: vec![position as u32],
                    });
                }
            }
        }
        
        self.document_count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        
        Ok(())
    }

    /// Удалить документ из HArray индекса
    fn remove_document_from_harray_index(
        harray: &mut HArray,
        postings_store: &mut HashMap<u32, Vec<Posting>>,
        document_id: &str
    ) -> Result<()> {
        // Сканируем все термины в HArray
        let mut terms_to_remove: Vec<Vec<u32>> = Vec::new();
        
        harray.scan_keys_and_values(|term_key, posting_list_id| {
            if let Some(postings) = postings_store.get_mut(&posting_list_id) {
                // Удаляем постинги для этого документа
                postings.retain(|p| p.document_id != document_id);
                
                // Если список постингов пуст, помечаем термин для удаления
                if postings.is_empty() {
                    terms_to_remove.push(term_key.to_vec());
                }
            }
            true
        });
        
        // Удаляем термины с пустыми списками постингов
        for term_key in terms_to_remove {
            if let Some(posting_list_id) = harray.get_value_by_key(&term_key) {
                harray.del_value_by_key(&term_key)
                    .map_err(|e| FullTextError::Storage(format!("HArray delete error: {}", e)))?;
                postings_store.remove(&posting_list_id);
            }
        }
        
        Ok(())
    }

    /// Удалить документ из индекса
    pub fn remove_document(&self, document_id: &str) -> Result<bool> {
        let mut documents = self.documents.write()
            .map_err(|_| FullTextError::Storage("Failed to acquire write lock".to_string()))?;
        let mut inverted_index = self.inverted_index.write()
            .map_err(|_| FullTextError::Storage("Failed to acquire write lock".to_string()))?;
        
        if documents.remove(document_id).is_some() {
            Self::remove_document_from_index(&mut inverted_index, document_id);
            if self.use_harray {
                let mut harray = self.harray_index.write()
                    .map_err(|_| FullTextError::Storage("Failed to acquire write lock".to_string()))?;
                let mut postings_store = self.postings_store.write()
                    .map_err(|_| FullTextError::Storage("Failed to acquire write lock".to_string()))?;
                Self::remove_document_from_harray_index(&mut harray, &mut postings_store, document_id)?;
            }
            self.document_count.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            Ok(true)
        } else {
            Ok(false)
        }
    }

    /// Получить документ
    pub fn get_document(&self, document_id: &str) -> Result<Option<Document>> {
        let documents = self.documents.read()
            .map_err(|_| FullTextError::Storage("Failed to acquire read lock".to_string()))?;
        
        Ok(documents.get(document_id).cloned())
    }

    /// Количество документов
    pub fn document_count(&self) -> u64 {
        self.document_count.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Длина документа в токенах (после нормализации/стемминга), как при индексации.
    pub fn document_token_length(&self, document_id: &str) -> Result<f64> {
        let documents = self
            .documents
            .read()
            .map_err(|_| FullTextError::Storage("Failed to acquire read lock".to_string()))?;
        let Some(doc) = documents.get(document_id) else {
            return Ok(0.0);
        };
        let terms = tokenize_and_stem(
            &doc.get_text_content(),
            self.language,
            self.filter_stop_words,
        );
        Ok(terms.len() as f64)
    }

    /// Средняя длина документа в токенах (для BM25).
    pub fn average_document_length(&self) -> Result<f64> {
        let documents = self
            .documents
            .read()
            .map_err(|_| FullTextError::Storage("Failed to acquire read lock".to_string()))?;
        if documents.is_empty() {
            return Ok(0.0);
        }
        let total: usize = documents
            .values()
            .map(|doc| {
                tokenize_and_stem(
                    &doc.get_text_content(),
                    self.language,
                    self.filter_stop_words,
                )
                .len()
            })
            .sum();
        Ok(total as f64 / documents.len() as f64)
    }

    /// Получить все ID документов в индексе
    pub fn get_all_document_ids(&self) -> Result<std::collections::HashSet<String>> {
        let documents = self.documents.read()
            .map_err(|_| FullTextError::Storage("Failed to acquire read lock".to_string()))?;
        Ok(documents.keys().cloned().collect())
    }

    /// Экспортировать все документы (для snapshot).
    pub fn export_documents(&self) -> Result<Vec<Document>> {
        let documents = self.documents.read()
            .map_err(|_| FullTextError::Storage("Failed to acquire read lock".to_string()))?;
        Ok(documents.values().cloned().collect())
    }

    /// Перестроить инвертированный индекс из сохранённых документов.
    pub fn rebuild_index(&self) -> Result<()> {
        let docs = self.export_documents()?;

        {
            let mut documents = self.documents.write()
                .map_err(|_| FullTextError::Storage("Failed to acquire write lock".to_string()))?;
            documents.clear();
            let mut inverted_index = self.inverted_index.write()
                .map_err(|_| FullTextError::Storage("Failed to acquire write lock".to_string()))?;
            inverted_index.clear();
            if self.use_harray {
                let mut harray = self.harray_index.write()
                    .map_err(|_| FullTextError::Storage("Failed to acquire write lock".to_string()))?;
                *harray = HArray::new(4096);
                let mut postings_store = self.postings_store.write()
                    .map_err(|_| FullTextError::Storage("Failed to acquire write lock".to_string()))?;
                postings_store.clear();
            }
            self.posting_list_id_counter
                .store(1, std::sync::atomic::Ordering::SeqCst);
            self.document_count
                .store(0, std::sync::atomic::Ordering::SeqCst);
        }

        for doc in docs {
            self.index_document(doc)?;
        }
        Ok(())
    }

    /// Получить постинги для термина
    pub fn get_postings(&self, term: &str) -> Result<Vec<Posting>> {
        if self.use_harray {
            // Используем HArray для быстрого поиска
            let harray = self.harray_index.read()
                .map_err(|_| FullTextError::Storage("Failed to acquire read lock".to_string()))?;
            let postings_store = self.postings_store.read()
                .map_err(|_| FullTextError::Storage("Failed to acquire read lock".to_string()))?;
            
            let term_key = string_to_u32_array(term);
            if let Some(posting_list_id) = harray.get_value_by_key(&term_key) {
                Ok(postings_store.get(&posting_list_id).cloned().unwrap_or_default())
            } else {
                Ok(Vec::new())
            }
        } else {
            // Используем старый HashMap индекс
            let inverted_index = self.inverted_index.read()
                .map_err(|_| FullTextError::Storage("Failed to acquire read lock".to_string()))?;
            
            Ok(inverted_index.get(term).cloned().unwrap_or_default())
        }
    }


    /// Удалить документ из инвертированного индекса
    fn remove_document_from_index(inverted_index: &mut InvertedIndex, document_id: &str) {
        inverted_index.values_mut().for_each(|postings| {
            postings.retain(|p| p.document_id != document_id);
        });
        inverted_index.retain(|_, postings| !postings.is_empty());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_index_document() {
        let index = FullTextIndex::new("test".to_string());
        let doc = Document::new("doc1".to_string())
            .with_field("content".to_string(), "hello world".to_string());
        
        index.index_document(doc).unwrap();
        assert_eq!(index.document_count(), 1);
    }

    #[test]
    fn test_get_postings() {
        let index = FullTextIndex::new("test".to_string());
        let doc = Document::new("doc1".to_string())
            .with_field("content".to_string(), "hello world".to_string());
        
        index.index_document(doc).unwrap();
        
        let postings = index.get_postings("hello").unwrap();
        assert_eq!(postings.len(), 1);
        assert_eq!(postings[0].document_id, "doc1");
    }

    #[test]
    fn test_rebuild_index() {
        let index = FullTextIndex::new("test".to_string());
        let doc = Document::new("doc1".to_string())
            .with_field("content".to_string(), "hello rebuild".to_string());
        index.index_document(doc).unwrap();
        index.rebuild_index().unwrap();
        assert_eq!(index.document_count(), 1);
        let postings = index.get_postings("hello").unwrap();
        assert_eq!(postings.len(), 1);
    }

    #[test]
    fn test_harray_integration() {
        let index = FullTextIndex::new("test".to_string());
        assert!(index.use_harray); // По умолчанию HArray включен
        
        let doc = Document::new("doc1".to_string())
            .with_field("content".to_string(), "test document for harray integration".to_string());
        
        index.index_document(doc).unwrap();
        
        // Проверяем, что постинги доступны через HArray
        let postings = index.get_postings("test").unwrap();
        assert_eq!(postings.len(), 1);
        assert_eq!(postings[0].document_id, "doc1");
        
        // Проверяем, что HArray содержит термин через get_postings
        // (косвенная проверка работы HArray)
        let postings_check = index.get_postings("test").unwrap();
        assert!(!postings_check.is_empty());
    }

    #[test]
    fn test_harray_indexing_multiple_terms() {
        let index = FullTextIndex::new("test".to_string());
        
        let doc = Document::new("doc1".to_string())
            .with_field("content".to_string(), "apple banana cherry".to_string());
        
        index.index_document(doc).unwrap();
        
        // Проверяем все термины
        let apple_postings = index.get_postings("apple").unwrap();
        let banana_postings = index.get_postings("banana").unwrap();
        let cherry_postings = index.get_postings("cherry").unwrap();
        
        assert_eq!(apple_postings.len(), 1);
        assert_eq!(banana_postings.len(), 1);
        assert_eq!(cherry_postings.len(), 1);
        
        // Проверяем HArray через get_postings (косвенная проверка)
        // Если HArray работает, постинги должны быть доступны
        assert!(!apple_postings.is_empty());
        assert!(!banana_postings.is_empty());
        assert!(!cherry_postings.is_empty());
    }

    #[test]
    fn test_harray_remove_document() {
        let index = FullTextIndex::new("test".to_string());
        
        let doc1 = Document::new("doc1".to_string())
            .with_field("content".to_string(), "test document one".to_string());
        let doc2 = Document::new("doc2".to_string())
            .with_field("content".to_string(), "test document two".to_string());
        
        index.index_document(doc1).unwrap();
        index.index_document(doc2).unwrap();
        
        // Удаляем doc1
        index.remove_document("doc1").unwrap();
        
        // Проверяем, что doc1 удалён, а doc2 остался
        let postings = index.get_postings("test").unwrap();
        assert_eq!(postings.len(), 1);
        assert_eq!(postings[0].document_id, "doc2");
        
        // Проверяем, что документ удалён
        assert!(index.get_document("doc1").unwrap().is_none());
        assert!(index.get_document("doc2").unwrap().is_some());
    }
}

