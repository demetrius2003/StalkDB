//! Подсветка найденного для Full-Text движка

use crate::document::Document;
use crate::normalize::tokenize;

/// Подсветка найденных терминов в тексте
pub fn highlight_text(
    text: &str,
    terms: &[String],
    max_context: usize,
) -> Vec<String> {
    if terms.is_empty() {
        return vec![];
    }
    
    let mut highlights = Vec::new();
    let text_lower = text.to_lowercase();
    let _tokens = tokenize(text); // Пока не используется, но может понадобиться для будущих улучшений
    
    // Находим позиции всех терминов
    let mut term_positions: Vec<(usize, usize)> = Vec::new(); // (start, end)
    
    for term in terms {
        let term_lower = term.to_lowercase();
        
        // Ищем все вхождения термина
        let mut start = 0;
        while let Some(pos) = text_lower[start..].find(&term_lower) {
            let absolute_pos = start + pos;
            let end = absolute_pos + term.len();
            term_positions.push((absolute_pos, end));
            start = end;
        }
    }
    
    // Сортируем позиции
    term_positions.sort_by_key(|(start, _)| *start);
    
    // Объединяем близкие позиции в контексты
    let mut contexts = Vec::new();
    let mut current_context_start = 0;
    let mut current_context_end = 0;
    
    for (start, end) in term_positions {
        if current_context_end == 0 {
            // Первая позиция
            current_context_start = start.saturating_sub(max_context);
            current_context_end = end + max_context;
        } else if start <= current_context_end + max_context {
            // Расширяем текущий контекст
            current_context_end = (end + max_context).min(text.len());
        } else {
            // Новый контекст
            contexts.push((current_context_start, current_context_end));
            current_context_start = start.saturating_sub(max_context);
            current_context_end = (end + max_context).min(text.len());
        }
    }
    
    // Добавляем последний контекст
    if current_context_end > 0 {
        contexts.push((current_context_start, current_context_end));
    }
    
    // Извлекаем и подсвечиваем контексты
    for (start, end) in contexts {
        // Проверяем границы перед slicing
        let start = start.min(text.len());
        let end = end.min(text.len());
        if start < end {
            let context = &text[start..end];
            let highlighted = highlight_terms_in_text(context, terms);
            highlights.push(highlighted);
        }
    }
    
    highlights
}

/// Подсветка терминов в тексте
fn highlight_terms_in_text(text: &str, terms: &[String]) -> String {
    let mut result = String::new();
    let text_lower = text.to_lowercase();
    let mut last_pos = 0;
    
    // Находим все вхождения терминов
    let mut matches: Vec<(usize, usize, &str)> = Vec::new(); // (start, end, term)
    
    for term in terms {
        let term_lower = term.to_lowercase();
        let mut start = 0;
        
        while let Some(pos) = text_lower[start..].find(&term_lower) {
            let absolute_pos = start + pos;
            let end = absolute_pos + term.len();
            matches.push((absolute_pos, end, term.as_str()));
            start = end;
        }
    }
    
    // Сортируем по позиции
    matches.sort_by_key(|(start, _, _)| *start);
    
    // Удаляем перекрывающиеся совпадения
    let mut non_overlapping: Vec<(usize, usize, &str)> = Vec::new();
    for (start, end, term) in matches {
        if non_overlapping.is_empty() || start >= non_overlapping.last().unwrap().1 {
            non_overlapping.push((start, end, term));
        }
    }
    
    // Строим результат с подсветкой
    for (start, end, _term) in non_overlapping {
        // Добавляем текст до совпадения
        if start > last_pos {
            result.push_str(&text[last_pos..start]);
        }
        
        // Добавляем подсвеченный термин
        result.push_str("<mark>");
        result.push_str(&text[start..end]);
        result.push_str("</mark>");
        
        last_pos = end;
    }
    
    // Добавляем оставшийся текст
    if last_pos < text.len() {
        result.push_str(&text[last_pos..]);
    }
    
    result
}

/// Подсветка найденного в документе
pub fn highlight_document(
    document: &Document,
    terms: &[String],
    max_context: usize,
) -> Vec<(String, Vec<String>)> {
    let mut highlights = Vec::new();
    
    // Подсвечиваем каждое поле документа
    for (field_name, field_value) in &document.fields {
        let field_highlights = highlight_text(field_value, terms, max_context);
        
        if !field_highlights.is_empty() {
            highlights.push((field_name.clone(), field_highlights));
        }
    }
    
    highlights
}

/// Извлечение контекста вокруг найденного
pub fn extract_context(
    text: &str,
    term: &str,
    context_size: usize,
) -> Vec<String> {
    let text_lower = text.to_lowercase();
    let term_lower = term.to_lowercase();
    let mut contexts = Vec::new();
    
    let mut start = 0;
    while let Some(pos) = text_lower[start..].find(&term_lower) {
        let absolute_pos = start + pos;
        let context_start = absolute_pos.saturating_sub(context_size);
        let context_end = (absolute_pos + term.len() + context_size).min(text.len());
        
        let context = &text[context_start..context_end];
        contexts.push(context.to_string());
        
        start = absolute_pos + term.len();
    }
    
    contexts
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_highlight_text() {
        let text = "This is a test document for testing purposes";
        let terms = vec!["test".to_string(), "document".to_string()];
        let highlights = highlight_text(text, &terms, 10);
        
        assert!(!highlights.is_empty());
        assert!(highlights[0].contains("<mark>"));
    }

    #[test]
    fn test_highlight_terms_in_text() {
        let text = "This is a test";
        let terms = vec!["test".to_string()];
        let highlighted = highlight_terms_in_text(text, &terms);
        
        assert!(highlighted.contains("<mark>test</mark>"));
    }

    #[test]
    fn test_extract_context() {
        let text = "This is a test document for testing";
        let contexts = extract_context(text, "test", 5);
        
        assert!(!contexts.is_empty());
        assert!(contexts[0].contains("test"));
    }
}

