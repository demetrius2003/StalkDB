//! Поиск для Full-Text движка

use crate::index::FullTextIndex;
use crate::error::Result;
use crate::normalize::{Language, tokenize_and_stem};
use crate::highlight::highlight_document;
use crate::boolean_query::{BooleanQueryParser, execute_boolean_query};
use std::collections::HashMap;

/// Параметры Okapi BM25
const BM25_K1: f64 = 1.2;
const BM25_B: f64 = 0.75;

/// Результат поиска
#[derive(Debug, Clone)]
pub struct SearchResult {
    pub document_id: String,
    pub score: f64,
    pub highlights: Vec<String>,
}

/// Запрос поиска
#[derive(Debug, Clone)]
pub struct SearchQuery {
    pub query: String,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
}

impl SearchQuery {
    pub fn new(query: String) -> Self {
        Self {
            query,
            limit: None,
            offset: None,
        }
    }

    pub fn with_limit(mut self, limit: usize) -> Self {
        self.limit = Some(limit);
        self
    }

    pub fn with_offset(mut self, offset: usize) -> Self {
        self.offset = Some(offset);
        self
    }
}

/// Выполнить поиск
pub fn search(index: &FullTextIndex, query: &SearchQuery) -> Result<Vec<SearchResult>> {
    // Парсим булевой запрос
    let boolean_query = BooleanQueryParser::parse(&query.query)?;

    // Выполняем булевой запрос
    let boolean_result = execute_boolean_query(&boolean_query, index)?;

    // Получаем нормализованные термины для подсветки и BM25
    let terms: Vec<String> = boolean_query
        .get_terms()
        .into_iter()
        .flat_map(|term| tokenize_and_stem(&term, index.language, index.filter_stop_words))
        .collect();

    if boolean_result.document_ids.is_empty() {
        return Ok(vec![]);
    }

    let n = index.document_count() as f64;
    let avgdl = index.average_document_length()?;

    let mut document_scores: HashMap<String, f64> = HashMap::new();
    let mut doc_lengths: HashMap<String, f64> = HashMap::new();

    for term in &terms {
        let postings = index.get_postings(term)?;
        let df = postings.len() as f64;
        let idf = bm25_idf(n, df);

        for posting in postings {
            if !boolean_result.document_ids.contains(&posting.document_id) {
                continue;
            }

            let doc_len = if let Some(len) = doc_lengths.get(&posting.document_id) {
                *len
            } else {
                let len = index.document_token_length(&posting.document_id)?;
                doc_lengths.insert(posting.document_id.clone(), len);
                len
            };

            let tf = posting.term_frequency as f64;
            let term_score = bm25_term_score(tf, idf, doc_len, avgdl);

            *document_scores
                .entry(posting.document_id)
                .or_insert(0.0) += term_score;
        }
    }

    // Документы из булевого запроса без постингов (редкий случай)
    for document_id in &boolean_result.document_ids {
        document_scores.entry(document_id.clone()).or_insert(0.0);
    }

    let mut results: Vec<SearchResult> = Vec::new();

    for document_id in boolean_result.document_ids {
        let score = document_scores.get(&document_id).copied().unwrap_or(0.0);

        let document = match index.get_document(&document_id)? {
            Some(doc) => doc,
            None => continue,
        };

        let highlights: Vec<String> = highlight_document(&document, &terms, 50)
            .into_iter()
            .flat_map(|(_, field_highlights)| field_highlights)
            .collect();

        results.push(SearchResult {
            document_id,
            score,
            highlights,
        });
    }

    results.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap_or(std::cmp::Ordering::Equal));

    let offset = query.offset.unwrap_or(0);
    let limit = query.limit.unwrap_or(usize::MAX);

    Ok(results.into_iter().skip(offset).take(limit).collect())
}

/// IDF для Okapi BM25
fn bm25_idf(n: f64, df: f64) -> f64 {
    if df <= 0.0 || n <= 0.0 {
        return 0.0;
    }
    ((n - df + 0.5) / (df + 0.5) + 1.0).ln()
}

/// Вклад одного термина в BM25 score документа
fn bm25_term_score(tf: f64, idf: f64, doc_len: f64, avgdl: f64) -> f64 {
    if tf <= 0.0 || idf <= 0.0 {
        return 0.0;
    }
    if avgdl <= 0.0 {
        return tf * idf;
    }
    let norm = 1.0 - BM25_B + BM25_B * (doc_len / avgdl);
    idf * (tf * (BM25_K1 + 1.0)) / (tf + BM25_K1 * norm)
}

/// Токенизация запроса с стеммингом
#[allow(dead_code)]
fn tokenize_query_with_stemming(query: &str, language: Language, filter_stop_words: bool) -> Vec<String> {
    tokenize_and_stem(query, language, filter_stop_words)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::Document;

    #[test]
    fn test_search_query() {
        let query = SearchQuery::new("hello world".to_string())
            .with_limit(10)
            .with_offset(0);

        assert_eq!(query.query, "hello world");
        assert_eq!(query.limit, Some(10));
    }

    #[test]
    fn test_tokenize_query() {
        use crate::normalize::tokenize;
        let terms = tokenize("Hello World!");
        assert_eq!(terms.len(), 2);
        assert!(terms.contains(&"hello".to_string()));
        assert!(terms.contains(&"world".to_string()));
    }

    #[test]
    fn test_bm25_idf_rare_term_scores_higher() {
        let rare = bm25_idf(100.0, 2.0);
        let common = bm25_idf(100.0, 50.0);
        assert!(rare > common);
    }

    #[test]
    fn test_bm25_ranks_more_term_occurrences_higher() {
        let index = FullTextIndex::new("bm25_test".to_string());
        index
            .index_document(
                Document::new("doc1".to_string())
                    .with_field("content".to_string(), "rust rust rust programming".to_string()),
            )
            .unwrap();
        index
            .index_document(
                Document::new("doc2".to_string())
                    .with_field("content".to_string(), "rust programming".to_string()),
            )
            .unwrap();

        let results = search(&index, &SearchQuery::new("rust".to_string())).unwrap();
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].document_id, "doc1");
        assert!(results[0].score > results[1].score);
        assert!(results[0].score > 0.0);
    }
}
