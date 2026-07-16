//! Парсинг и выполнение булевых запросов для Full-Text поиска
//! 
//! Поддерживает операторы:
//! - AND (по умолчанию между терминами)
//! - OR
//! - NOT
//! 
//! Примеры запросов:
//! - "hello world" -> hello AND world
//! - "hello OR world" -> hello OR world
//! - "hello NOT world" -> hello AND NOT world
//! - "hello AND (world OR test)" -> hello AND (world OR test)

use crate::error::Result;
use std::collections::HashSet;

/// AST узла булевого запроса
#[derive(Debug, Clone, PartialEq)]
pub enum BooleanQueryNode {
    /// Термин (слово для поиска)
    Term(String),
    /// AND операция
    And(Box<BooleanQueryNode>, Box<BooleanQueryNode>),
    /// OR операция
    Or(Box<BooleanQueryNode>, Box<BooleanQueryNode>),
    /// NOT операция
    Not(Box<BooleanQueryNode>),
}

impl BooleanQueryNode {
    /// Получить все термины из запроса (для подсветки)
    pub fn get_terms(&self) -> Vec<String> {
        match self {
            BooleanQueryNode::Term(term) => vec![term.clone()],
            BooleanQueryNode::And(left, right) => {
                let mut terms = left.get_terms();
                terms.extend(right.get_terms());
                terms
            }
            BooleanQueryNode::Or(left, right) => {
                let mut terms = left.get_terms();
                terms.extend(right.get_terms());
                terms
            }
            BooleanQueryNode::Not(child) => child.get_terms(),
        }
    }
}

/// Результат выполнения булевого запроса
#[derive(Debug, Clone)]
pub struct BooleanQueryResult {
    /// ID документов, которые соответствуют запросу
    pub document_ids: HashSet<String>,
}

impl BooleanQueryResult {
    pub fn new(document_ids: HashSet<String>) -> Self {
        Self { document_ids }
    }

    pub fn empty() -> Self {
        Self {
            document_ids: HashSet::new(),
        }
    }

    pub fn single(document_id: String) -> Self {
        let mut set = HashSet::new();
        set.insert(document_id);
        Self { document_ids: set }
    }

    /// AND операция над результатами
    pub fn and(self, other: Self) -> Self {
        Self {
            document_ids: self.document_ids
                .intersection(&other.document_ids)
                .cloned()
                .collect(),
        }
    }

    /// OR операция над результатами
    pub fn or(self, other: Self) -> Self {
        Self {
            document_ids: self.document_ids
                .union(&other.document_ids)
                .cloned()
                .collect(),
        }
    }

    /// NOT операция (требует всех документов для вычисления)
    pub fn not(self, all_documents: &HashSet<String>) -> Self {
        Self {
            document_ids: all_documents
                .difference(&self.document_ids)
                .cloned()
                .collect(),
        }
    }
}

/// Парсер булевых запросов
pub struct BooleanQueryParser;

impl BooleanQueryParser {
    /// Парсить строку запроса в AST
    /// 
    /// Грамматика:
    /// - Термины могут быть разделены пробелами (по умолчанию AND)
    /// - Операторы: AND, OR, NOT (регистр-независимые)
    /// - Скобки для группировки: (expression)
    /// 
    /// Примеры:
    /// - "hello world" -> AND(Term("hello"), Term("world"))
    /// - "hello OR world" -> OR(Term("hello"), Term("world"))
    /// - "hello NOT world" -> AND(Term("hello"), NOT(Term("world")))
    /// - "hello AND world OR test" -> OR(AND(Term("hello"), Term("world")), Term("test"))
    /// - "(hello OR world) AND test" -> AND(OR(Term("hello"), Term("world")), Term("test"))
    pub fn parse(query: &str) -> Result<BooleanQueryNode> {
        let query = query.trim();
        if query.is_empty() {
            return Err(crate::error::FullTextError::InvalidQuery(
                "Empty query".to_string()
            ));
        }

        // Проверяем, есть ли скобки
        let has_parentheses = query.contains('(') || query.contains(')');
        
        // Проверяем, есть ли явные операторы (с учетом скобок)
        let has_or = Self::has_operator_ignoring_parentheses(query, "OR");
        let has_and = Self::has_operator_ignoring_parentheses(query, "AND");
        let has_not_middle = Self::has_operator_ignoring_parentheses(query, "NOT"); // NOT в середине
        let has_not_start = query.trim().to_uppercase().starts_with("NOT "); // NOT в начале

        // Если нет операторов и скобок, разбиваем по пробелам как AND
        if !has_parentheses && !has_or && !has_and && !has_not_middle && !has_not_start {
            return Self::parse_implicit_and(query);
        }

        // Парсим с учетом операторов и скобок (приоритет: скобки > NOT > AND > OR)
        Self::parse_or(query)
    }

    /// Парсить OR операторы (низший приоритет)
    fn parse_or(query: &str) -> Result<BooleanQueryNode> {
        let query = query.trim();
        
        // Проверяем, вся ли строка в скобках на верхнем уровне
        if let Some(expr) = Self::parse_parentheses(query)? {
            return Ok(expr);
        }
        
        let parts: Vec<&str> = Self::split_by_operator_ignoring_parentheses(query, "OR", true);
        
        if parts.len() == 1 {
            return Self::parse_and(parts[0]);
        }

        let mut result = Self::parse_and(parts[0])?;
        for part in parts.iter().skip(1) {
            let right = Self::parse_and(part.trim())?;
            result = BooleanQueryNode::Or(Box::new(result), Box::new(right));
        }

        Ok(result)
    }

    /// Парсить AND операторы (средний приоритет)
    fn parse_and(query: &str) -> Result<BooleanQueryNode> {
        let query = query.trim();
        
        // Проверяем, вся ли строка в скобках на верхнем уровне
        if let Some(expr) = Self::parse_parentheses(query)? {
            return Ok(expr);
        }
        
        // Проверяем наличие явного AND
        let has_and = Self::has_operator_ignoring_parentheses(query, "AND");
        let has_not = Self::has_operator_ignoring_parentheses(query, "NOT");
        
        if has_and {
            // Если есть явный AND, разделяем по нему
            let parts: Vec<&str> = Self::split_by_operator_ignoring_parentheses(query, "AND", true);
            
            let mut result = Self::parse_not(parts[0])?;
            for part in parts.iter().skip(1) {
                let right = Self::parse_not(part.trim())?;
                result = BooleanQueryNode::And(Box::new(result), Box::new(right));
            }
            
            Ok(result)
        } else if has_not {
            // Если есть NOT в середине (без явного AND), обрабатываем как AND(term, NOT(term))
            let parts: Vec<&str> = Self::split_by_operator_ignoring_parentheses(query, "NOT", true);
            
            if parts.len() == 1 {
                return Self::parse_not(parts[0]);
            }
            
            let mut result = Self::parse_not(parts[0].trim())?;
            for part in parts.iter().skip(1) {
                let inner = Self::parse_not(part.trim())?;
                let not_expr = match inner {
                    BooleanQueryNode::Not(_) => inner,
                    other => BooleanQueryNode::Not(Box::new(other)),
                };
                result = BooleanQueryNode::And(Box::new(result), Box::new(not_expr));
            }
            
            Ok(result)
        } else {
            // Нет операторов, парсим как NOT или термин
            Self::parse_not(query)
        }
    }

    /// Парсить NOT операторы (высший приоритет)
    fn parse_not(query: &str) -> Result<BooleanQueryNode> {
        let query = query.trim();
        
        // Проверяем, вся ли строка в скобках на верхнем уровне
        if let Some(expr) = Self::parse_parentheses(query)? {
            return Ok(expr);
        }
        
        // Если строка начинается со скобки, но parse_parentheses вернул None,
        // это означает, что скобки не охватывают всю строку.
        // В этом случае нужно извлечь содержимое скобок и продолжить парсинг
        if query.starts_with('(') {
            // Находим соответствующую закрывающую скобку
            let char_indices: Vec<(usize, char)> = query.char_indices().collect();
            let mut depth = 0;
            let mut end_char_idx = None;
            
            for (char_idx, (_, ch)) in char_indices.iter().enumerate() {
                match ch {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            end_char_idx = Some(char_idx);
                            break;
                        }
                    }
                    _ => {}
                }
            }
            
            if let Some(end_char_idx) = end_char_idx {
                // Извлекаем содержимое скобок
                let (start_byte, _) = char_indices[0];
                let (end_byte, _) = char_indices[end_char_idx];
                let inner = query[start_byte + 1..end_byte].trim();
                
                if !inner.is_empty() {
                    // Парсим содержимое скобок
                    let inner_expr = Self::parse_or(inner)?;
                    
                    // Проверяем, есть ли что-то после скобок
                    if end_char_idx + 1 < char_indices.len() {
                        // Есть что-то после скобок - это не должно происходить при правильном разделении
                        // Но на всякий случай обрабатываем как термин
                        return Self::parse_term(query);
                    }
                    
                    return Ok(inner_expr);
                }
            }
        }
        
        // Проверяем наличие NOT в начале (только на границе символов UTF-8)
        if let Some(rest) = Self::strip_not_prefix(query) {
            // Рекурсивно парсим выражение после NOT
            let child = if rest.starts_with('(') {
                // Если после NOT идут скобки, парсим их содержимое
                if let Some(expr) = Self::parse_parentheses(rest)? {
                    expr
                } else {
                    // Скобки не охватывают всю строку, парсим как обычное выражение
                    Self::parse_or(rest)?
                }
            } else {
                Self::parse_or(rest)?
            };
            return Ok(BooleanQueryNode::Not(Box::new(child)));
        }

        Self::parse_term(query)
    }

    /// Срез `NOT ` только если префикс ASCII и индекс на границе символа.
    fn strip_not_prefix(query: &str) -> Option<&str> {
        let rest = query.trim_start();
        const NOT_PREFIX: &str = "NOT ";
        if rest.len() >= NOT_PREFIX.len()
            && rest.is_char_boundary(NOT_PREFIX.len())
            && rest[..NOT_PREFIX.len()].eq_ignore_ascii_case(NOT_PREFIX)
        {
            Some(rest[NOT_PREFIX.len()..].trim_start())
        } else {
            None
        }
    }

    /// Парсить термин (слово или фразу в кавычках)
    fn parse_term(query: &str) -> Result<BooleanQueryNode> {
        let query = query.trim();
        
        // Если пусто, возвращаем ошибку
        if query.is_empty() {
            return Err(crate::error::FullTextError::InvalidQuery(
                "Empty term".to_string()
            ));
        }

        // Убираем кавычки, если есть
        let term = if query.starts_with('"') && query.ends_with('"') && query.len() > 1 {
            &query[1..query.len() - 1]
        } else {
            query
        };

        // Обрабатываем как один термин (можно расширить для фраз)
        Ok(BooleanQueryNode::Term(term.trim().to_string()))
    }

    /// Парсить скобки на верхнем уровне выражения
    /// Возвращает Some если вся строка в скобках, None если нет скобок на верхнем уровне
    fn parse_parentheses(query: &str) -> Result<Option<BooleanQueryNode>> {
        let query = query.trim();
        
        // Проверяем, начинается ли с открывающей скобки
        if !query.starts_with('(') {
            return Ok(None);
        }
        
        // Находим соответствующую закрывающую скобку используя char_indices для правильной работы с UTF-8
        let char_indices: Vec<(usize, char)> = query.char_indices().collect();
        let mut depth = 0;
        let mut end_char_idx = None;
        
        for (char_idx, (_, ch)) in char_indices.iter().enumerate() {
            match ch {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end_char_idx = Some(char_idx);
                        break;
                    }
                }
                _ => {}
            }
        }
        
        let end_char_idx = match end_char_idx {
            Some(idx) => idx,
            None => return Err(crate::error::FullTextError::InvalidQuery(
                "Unmatched opening parenthesis".to_string()
            )),
        };
        
        // Извлекаем содержимое скобок (используя байтовые позиции)
        let (start_byte, _) = char_indices[0]; // позиция '('
        let (end_byte, _) = char_indices[end_char_idx]; // позиция ')'
        let inner = query[start_byte + 1..end_byte].trim();
        
        if inner.is_empty() {
            return Err(crate::error::FullTextError::InvalidQuery(
                "Empty parentheses".to_string()
            ));
        }
        
        // Проверяем, вся ли строка в скобках
        if end_char_idx + 1 < char_indices.len() {
            // Есть символы после закрывающей скобки
            return Ok(None);
        }
        
        // Рекурсивно парсим содержимое скобок
        let inner_expr = Self::parse_or(inner)?;
        Ok(Some(inner_expr))
    }

    /// Проверить наличие оператора, игнорируя скобки
    fn has_operator_ignoring_parentheses(text: &str, operator: &str) -> bool {
        Self::split_by_operator_ignoring_parentheses(text, operator, true).len() > 1
    }

    /// Разделить строку по оператору, игнорируя содержимое скобок
    fn split_by_operator_ignoring_parentheses<'a>(text: &'a str, operator: &str, case_insensitive: bool) -> Vec<&'a str> {
        // Если нет скобок, используем простую функцию разделения
        if !text.contains('(') && !text.contains(')') {
            return Self::split_by_operator(text, operator, case_insensitive)
                .into_iter()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect();
        }
        
        // Для случаев со скобками используем сложную логику
        let char_indices: Vec<(usize, char)> = text.char_indices().collect();
        let mut result = Vec::new();
        let mut depth = 0;
        let mut start_char_idx = 0;
        let operator_chars: Vec<char> = operator.chars().collect();
        let operator_len = operator_chars.len();
        
        let mut i = 0;
        while i < char_indices.len() {
            let (_, ch) = char_indices[i];
            
            match ch {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {
                    if depth == 0 && i + operator_len <= char_indices.len() {
                        // Проверяем совпадение оператора
                        let mut matches = true;
                        for j in 0..operator_len {
                            let (_, text_char) = char_indices[i + j];
                            let op_char = operator_chars[j];
                            
                            if case_insensitive {
                                if !text_char.eq_ignore_ascii_case(&op_char) {
                                    matches = false;
                                    break;
                                }
                            } else if text_char != op_char {
                                matches = false;
                                break;
                            }
                        }
                        
                        if matches {
                            // Проверяем границы слова
                            let before_ok = i == 0 || {
                                let (_, prev_ch) = char_indices[i - 1];
                                prev_ch.is_whitespace()
                            };
                            let after_ok = i + operator_len >= char_indices.len() || {
                                let (_, next_ch) = char_indices[i + operator_len];
                                next_ch.is_whitespace()
                            };
                            
                            if before_ok && after_ok {
                                // Извлекаем часть до оператора
                                let (start_byte, _) = char_indices[start_char_idx];
                                let (end_byte, _) = char_indices[i];
                                let part = text[start_byte..end_byte].trim();
                                if !part.is_empty() {
                                    result.push(part);
                                }
                                // Пропускаем оператор
                                start_char_idx = i + operator_len;
                                i += operator_len;
                                continue;
                            }
                        }
                    }
                }
            }
            i += 1;
        }
        
        // Добавляем последнюю часть
        if start_char_idx < char_indices.len() {
            let (start_byte, _) = char_indices[start_char_idx];
            let part = text[start_byte..].trim();
            if !part.is_empty() {
                result.push(part);
            }
        }
        
        // Если результат пустой, возвращаем всю строку
        if result.is_empty() {
            vec![text.trim()]
        } else {
            result
        }
    }

    /// Разделить строку по оператору, учитывая регистр-независимое сравнение
    fn split_by_operator<'a>(text: &'a str, operator: &str, case_insensitive: bool) -> Vec<&'a str> {
        // Используем char_indices для правильной работы с UTF-8 и проверки границ слова
        let char_indices: Vec<(usize, char)> = text.char_indices().collect();
        let mut result = Vec::new();
        let mut start_char_idx = 0;
        let operator_chars: Vec<char> = operator.chars().collect();
        let operator_len = operator_chars.len();
        
        let mut i = 0;
        while i < char_indices.len() {
            if i + operator_len <= char_indices.len() {
                // Проверяем совпадение оператора
                let mut matches = true;
                for j in 0..operator_len {
                    let (_, text_char) = char_indices[i + j];
                    let op_char = operator_chars[j];
                    
                    if case_insensitive {
                        if !text_char.eq_ignore_ascii_case(&op_char) {
                            matches = false;
                            break;
                        }
                    } else if text_char != op_char {
                        matches = false;
                        break;
                    }
                }
                
                if matches {
                    // Проверяем границы слова
                    let before_ok = i == 0 || {
                        let (_, prev_ch) = char_indices[i - 1];
                        prev_ch.is_whitespace()
                    };
                    let after_ok = i + operator_len >= char_indices.len() || {
                        let (_, next_ch) = char_indices[i + operator_len];
                        next_ch.is_whitespace()
                    };
                    
                    if before_ok && after_ok {
                        // Извлекаем часть до оператора
                        let (start_byte, _) = char_indices[start_char_idx];
                        let (end_byte, _) = char_indices[i];
                        let part = text[start_byte..end_byte].trim();
                        if !part.is_empty() {
                            result.push(part);
                        }
                        // Пропускаем оператор
                        start_char_idx = i + operator_len;
                        i += operator_len;
                        continue;
                    }
                }
            }
            i += 1;
        }
        
        // Добавляем последнюю часть
        if start_char_idx < char_indices.len() {
            let (start_byte, _) = char_indices[start_char_idx];
            let part = text[start_byte..].trim();
            if !part.is_empty() {
                result.push(part);
            }
        }
        
        // Если результат пустой, возвращаем всю строку
        if result.is_empty() {
            vec![text.trim()]
        } else {
            result
        }
    }

    /// Упростить запрос: если нет операторов, разбить по пробелам как AND
    fn parse_implicit_and(query: &str) -> Result<BooleanQueryNode> {
        let parts: Vec<&str> = query.split_whitespace().collect();
        
        if parts.is_empty() {
            return Err(crate::error::FullTextError::InvalidQuery(
                "Empty query".to_string()
            ));
        }

        if parts.len() == 1 {
            return Ok(BooleanQueryNode::Term(parts[0].to_string()));
        }

        let mut result = BooleanQueryNode::Term(parts[0].to_string());
        for part in parts.iter().skip(1) {
            result = BooleanQueryNode::And(
                Box::new(result),
                Box::new(BooleanQueryNode::Term(part.to_string()))
            );
        }

        Ok(result)
    }
}

/// Выполнить булевой запрос над индексом
pub fn execute_boolean_query(
    query: &BooleanQueryNode,
    index: &crate::index::FullTextIndex,
) -> Result<BooleanQueryResult> {
    match query {
        BooleanQueryNode::Term(term) => {
            let terms = crate::normalize::tokenize_and_stem(
                term,
                index.language,
                index.filter_stop_words,
            );
            let mut document_ids = HashSet::new();
            for normalized in terms {
                let postings = index.get_postings(&normalized)?;
                for posting in postings {
                    document_ids.insert(posting.document_id);
                }
            }
            Ok(BooleanQueryResult::new(document_ids))
        }
        BooleanQueryNode::And(left, right) => {
            let left_result = execute_boolean_query(left, index)?;
            let right_result = execute_boolean_query(right, index)?;
            Ok(left_result.and(right_result))
        }
        BooleanQueryNode::Or(left, right) => {
            let left_result = execute_boolean_query(left, index)?;
            let right_result = execute_boolean_query(right, index)?;
            Ok(left_result.or(right_result))
        }
        BooleanQueryNode::Not(child) => {
            // Для NOT нужно получить все документы в индексе
            let all_documents = index.get_all_document_ids()?;
            let child_result = execute_boolean_query(child, index)?;
            Ok(child_result.not(&all_documents))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_unicode_input_does_not_panic() {
        assert!(BooleanQueryParser::parse("!𐀀(").is_ok() || BooleanQueryParser::parse("!𐀀(").is_err());
    }

    #[test]
    fn test_parse_single_term() {
        let result = BooleanQueryParser::parse("hello").unwrap();
        assert_eq!(result, BooleanQueryNode::Term("hello".to_string()));
    }

    #[test]
    fn test_parse_implicit_and() {
        let result = BooleanQueryParser::parse("hello world").unwrap();
        match result {
            BooleanQueryNode::And(left, right) => {
                assert_eq!(*left, BooleanQueryNode::Term("hello".to_string()));
                assert_eq!(*right, BooleanQueryNode::Term("world".to_string()));
            }
            _ => panic!("Expected AND node"),
        }
    }

    #[test]
    fn test_parse_explicit_and() {
        let result = BooleanQueryParser::parse("hello AND world").unwrap();
        match result {
            BooleanQueryNode::And(left, right) => {
                assert_eq!(*left, BooleanQueryNode::Term("hello".to_string()));
                assert_eq!(*right, BooleanQueryNode::Term("world".to_string()));
            }
            _ => panic!("Expected AND node"),
        }
    }

    #[test]
    fn test_parse_or() {
        let result = BooleanQueryParser::parse("hello OR world").unwrap();
        match result {
            BooleanQueryNode::Or(left, right) => {
                assert_eq!(*left, BooleanQueryNode::Term("hello".to_string()));
                assert_eq!(*right, BooleanQueryNode::Term("world".to_string()));
            }
            _ => panic!("Expected OR node"),
        }
    }

    #[test]
    fn test_parse_not() {
        let result = BooleanQueryParser::parse("NOT hello").unwrap();
        match result {
            BooleanQueryNode::Not(child) => {
                assert_eq!(*child, BooleanQueryNode::Term("hello".to_string()));
            }
            _ => panic!("Expected NOT node"),
        }
    }

    #[test]
    fn test_parse_and_not() {
        let result = BooleanQueryParser::parse("hello NOT world").unwrap();
        match result {
            BooleanQueryNode::And(left, right) => {
                assert_eq!(*left, BooleanQueryNode::Term("hello".to_string()));
                match *right {
                    BooleanQueryNode::Not(child) => {
                        assert_eq!(*child, BooleanQueryNode::Term("world".to_string()));
                    }
                    _ => panic!("Expected NOT node"),
                }
            }
            _ => panic!("Expected AND node"),
        }
    }

    #[test]
    fn test_parse_complex() {
        let result = BooleanQueryParser::parse("hello AND world OR test").unwrap();
        match result {
            BooleanQueryNode::Or(left, right) => {
                match *left {
                    BooleanQueryNode::And(_, _) => {}
                    _ => panic!("Expected AND node"),
                }
                assert_eq!(*right, BooleanQueryNode::Term("test".to_string()));
            }
            _ => panic!("Expected OR node"),
        }
    }

    #[test]
    fn test_case_insensitive() {
        let result1 = BooleanQueryParser::parse("hello AND world").unwrap();
        let result2 = BooleanQueryParser::parse("hello and world").unwrap();
        assert_eq!(result1, result2);
    }

    #[test]
    fn test_get_terms() {
        let query = BooleanQueryParser::parse("hello AND world").unwrap();
        let terms = query.get_terms();
        assert!(terms.contains(&"hello".to_string()));
        assert!(terms.contains(&"world".to_string()));
    }

    #[test]
    fn test_not_get_terms() {
        let query = BooleanQueryParser::parse("NOT hello").unwrap();
        let terms = query.get_terms();
        assert!(terms.contains(&"hello".to_string()));
    }

    #[test]
    fn test_and_not_get_terms() {
        let query = BooleanQueryParser::parse("hello NOT world").unwrap();
        let terms = query.get_terms();
        assert!(terms.contains(&"hello".to_string()));
        assert!(terms.contains(&"world".to_string()));
    }

    #[test]
    fn test_parentheses_simple() {
        let query = BooleanQueryParser::parse("(hello)").unwrap();
        assert_eq!(query, BooleanQueryNode::Term("hello".to_string()));
    }

    #[test]
    fn test_parentheses_with_or() {
        let query = BooleanQueryParser::parse("(hello OR world)").unwrap();
        match query {
            BooleanQueryNode::Or(left, right) => {
                assert_eq!(*left, BooleanQueryNode::Term("hello".to_string()));
                assert_eq!(*right, BooleanQueryNode::Term("world".to_string()));
            }
            _ => panic!("Expected OR node"),
        }
    }

    #[test]
    fn test_parentheses_with_and() {
        let query = BooleanQueryParser::parse("(hello AND world)").unwrap();
        match query {
            BooleanQueryNode::And(left, right) => {
                assert_eq!(*left, BooleanQueryNode::Term("hello".to_string()));
                assert_eq!(*right, BooleanQueryNode::Term("world".to_string()));
            }
            _ => panic!("Expected AND node"),
        }
    }

    #[test]
    fn test_parentheses_change_priority() {
        // Без скобок: hello OR world AND test = hello OR (world AND test)
        // Со скобками: (hello OR world) AND test = (hello OR world) AND test
        let query = BooleanQueryParser::parse("(hello OR world) AND test").unwrap();
        match query {
            BooleanQueryNode::And(left, right) => {
                match *left {
                    BooleanQueryNode::Or(left_or, right_or) => {
                        assert_eq!(*left_or, BooleanQueryNode::Term("hello".to_string()));
                        assert_eq!(*right_or, BooleanQueryNode::Term("world".to_string()));
                    }
                    _ => panic!("Expected OR node inside AND"),
                }
                assert_eq!(*right, BooleanQueryNode::Term("test".to_string()));
            }
            _ => panic!("Expected AND node"),
        }
    }

    #[test]
    fn test_nested_parentheses() {
        let query = BooleanQueryParser::parse("((hello OR world) AND test)").unwrap();
        match query {
            BooleanQueryNode::And(left, right) => {
                match *left {
                    BooleanQueryNode::Or(left_or, right_or) => {
                        assert_eq!(*left_or, BooleanQueryNode::Term("hello".to_string()));
                        assert_eq!(*right_or, BooleanQueryNode::Term("world".to_string()));
                    }
                    _ => panic!("Expected OR node inside AND"),
                }
                assert_eq!(*right, BooleanQueryNode::Term("test".to_string()));
            }
            _ => panic!("Expected AND node"),
        }
    }

    #[test]
    fn test_parentheses_with_not() {
        let query = BooleanQueryParser::parse("NOT (hello OR world)").unwrap();
        match query {
            BooleanQueryNode::Not(child) => {
                match *child {
                    BooleanQueryNode::Or(left, right) => {
                        assert_eq!(*left, BooleanQueryNode::Term("hello".to_string()));
                        assert_eq!(*right, BooleanQueryNode::Term("world".to_string()));
                    }
                    _ => panic!("Expected OR node inside NOT"),
                }
            }
            _ => panic!("Expected NOT node"),
        }
    }

    #[test]
    fn test_complex_with_parentheses() {
        let query = BooleanQueryParser::parse("hello AND (world OR test)").unwrap();
        match query {
            BooleanQueryNode::And(left, right) => {
                assert_eq!(*left, BooleanQueryNode::Term("hello".to_string()));
                match *right {
                    BooleanQueryNode::Or(left_or, right_or) => {
                        assert_eq!(*left_or, BooleanQueryNode::Term("world".to_string()));
                        assert_eq!(*right_or, BooleanQueryNode::Term("test".to_string()));
                    }
                    _ => panic!("Expected OR node"),
                }
            }
            _ => panic!("Expected AND node"),
        }
    }

    #[test]
    fn test_split_by_operator_simple() {
        // Тест для отладки split_by_operator_ignoring_parentheses
        // Используем публичный метод parse для проверки
        let result = BooleanQueryParser::parse("hello AND world").unwrap();
        match result {
            BooleanQueryNode::And(left, right) => {
                assert_eq!(*left, BooleanQueryNode::Term("hello".to_string()));
                assert_eq!(*right, BooleanQueryNode::Term("world".to_string()));
            }
            _ => panic!("Expected AND node, got {:?}", result),
        }
    }

    #[test]
    fn test_parentheses_complex_nested() {
        // Тест для вложенных скобок
        let query = BooleanQueryParser::parse("(hello AND (world OR test))").unwrap();
        match query {
            BooleanQueryNode::And(left, right) => {
                assert_eq!(*left, BooleanQueryNode::Term("hello".to_string()));
                match *right {
                    BooleanQueryNode::Or(left_or, right_or) => {
                        assert_eq!(*left_or, BooleanQueryNode::Term("world".to_string()));
                        assert_eq!(*right_or, BooleanQueryNode::Term("test".to_string()));
                    }
                    _ => panic!("Expected OR node inside AND"),
                }
            }
            _ => panic!("Expected AND node"),
        }
    }

    #[test]
    fn test_parentheses_with_operators() {
        // Тест: скобки изменяют приоритет операторов
        // "hello OR world AND test" = "hello OR (world AND test)"
        // "(hello OR world) AND test" = "(hello OR world) AND test"
        let query1 = BooleanQueryParser::parse("hello OR world AND test").unwrap();
        let query2 = BooleanQueryParser::parse("(hello OR world) AND test").unwrap();
        
        // Эти запросы должны быть разными
        assert_ne!(query1, query2);
        
        // Проверяем структуру query2
        match query2 {
            BooleanQueryNode::And(left, right) => {
                match *left {
                    BooleanQueryNode::Or(left_or, right_or) => {
                        assert_eq!(*left_or, BooleanQueryNode::Term("hello".to_string()));
                        assert_eq!(*right_or, BooleanQueryNode::Term("world".to_string()));
                    }
                    _ => panic!("Expected OR node inside AND"),
                }
                assert_eq!(*right, BooleanQueryNode::Term("test".to_string()));
            }
            _ => panic!("Expected AND node"),
        }
    }
}

#[cfg(test)]
mod integration_tests {
    use super::*;
    use crate::index::FullTextIndex;
    use crate::document::Document;

    #[test]
    fn test_not_operator_execution() {
        let index = FullTextIndex::new("test_index".to_string());
        
        // Создаём документы
        let doc1 = Document::new("doc1".to_string())
            .with_field("content".to_string(), "hello world".to_string());
        index.index_document(doc1).unwrap();
        
        let doc2 = Document::new("doc2".to_string())
            .with_field("content".to_string(), "hello test".to_string());
        index.index_document(doc2).unwrap();
        
        let doc3 = Document::new("doc3".to_string())
            .with_field("content".to_string(), "world test".to_string());
        index.index_document(doc3).unwrap();
        
        // Тест: NOT world -> должен найти doc2 (не содержит world)
        let query = BooleanQueryParser::parse("NOT world").unwrap();
        let result = execute_boolean_query(&query, &index).unwrap();
        
        assert!(result.document_ids.contains("doc2"));
        assert!(!result.document_ids.contains("doc1"));
        assert!(!result.document_ids.contains("doc3"));
    }

    #[test]
    fn test_and_not_operator_execution() {
        let index = FullTextIndex::new("test_index".to_string());
        
        // Создаём документы
        let doc1 = Document::new("doc1".to_string())
            .with_field("content".to_string(), "hello world".to_string());
        index.index_document(doc1).unwrap();
        
        let doc2 = Document::new("doc2".to_string())
            .with_field("content".to_string(), "hello test".to_string());
        index.index_document(doc2).unwrap();
        
        let doc3 = Document::new("doc3".to_string())
            .with_field("content".to_string(), "world test".to_string());
        index.index_document(doc3).unwrap();
        
        // Тест: hello NOT world -> должен найти doc2 (содержит hello, но не world)
        let query = BooleanQueryParser::parse("hello NOT world").unwrap();
        let result = execute_boolean_query(&query, &index).unwrap();
        
        assert!(result.document_ids.contains("doc2"));
        assert!(!result.document_ids.contains("doc1"));
        assert!(!result.document_ids.contains("doc3"));
    }

    #[test]
    fn test_or_not_operator_execution() {
        let index = FullTextIndex::new("test_index".to_string());
        
        // Создаём документы
        let doc1 = Document::new("doc1".to_string())
            .with_field("content".to_string(), "hello world".to_string());
        index.index_document(doc1).unwrap();
        
        let doc2 = Document::new("doc2".to_string())
            .with_field("content".to_string(), "hello test".to_string());
        index.index_document(doc2).unwrap();
        
        let doc3 = Document::new("doc3".to_string())
            .with_field("content".to_string(), "world test".to_string());
        index.index_document(doc3).unwrap();
        
        // Тест: hello OR NOT world -> должен найти doc1 и doc2 (hello) и doc2 (NOT world)
        let query = BooleanQueryParser::parse("hello OR NOT world").unwrap();
        let result = execute_boolean_query(&query, &index).unwrap();
        
        assert!(result.document_ids.contains("doc1"));
        assert!(result.document_ids.contains("doc2"));
        assert!(!result.document_ids.contains("doc3")); // содержит world, но не hello
    }
}

