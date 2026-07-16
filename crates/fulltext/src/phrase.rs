//! Фразовый поиск для Full-Text движка

use crate::index::{FullTextIndex, Posting};
use crate::error::Result;
use crate::normalize::tokenize_and_stem;

/// Поиск фразы в документах
pub fn search_phrase(
    index: &FullTextIndex,
    phrase: &str,
) -> Result<Vec<(String, Vec<u32>)>> {
    // Токенизация фразы
    let terms = tokenize_and_stem(phrase, index.language, index.filter_stop_words);
    
    if terms.is_empty() {
        return Ok(vec![]);
    }
    
    // Получаем постинги для каждого термина
    let mut term_postings: Vec<Vec<Posting>> = Vec::new();
    
    for term in &terms {
        let postings = index.get_postings(term)?;
        term_postings.push(postings);
    }
    
    if term_postings.is_empty() {
        return Ok(vec![]);
    }
    
    // Находим документы, содержащие все термины
    let mut document_positions: HashMap<String, Vec<Vec<u32>>> = HashMap::new();
    
    for (term_idx, postings) in term_postings.iter().enumerate() {
        for posting in postings {
            let doc_id = &posting.document_id;
            
            if term_idx == 0 {
                // Для первого термина сохраняем все позиции
                document_positions.insert(doc_id.clone(), vec![posting.positions.clone()]);
            } else {
                // Для последующих терминов проверяем, есть ли документ
                if let Some(positions_list) = document_positions.get_mut(doc_id) {
                    // Добавляем позиции этого термина
                    positions_list.push(posting.positions.clone());
                } else {
                    // Документ не содержит предыдущие термины, пропускаем
                    continue;
                }
            }
        }
    }
    
    // Фильтруем документы, где термины идут подряд
    let mut results: Vec<(String, Vec<u32>)> = Vec::new();
    
    for (doc_id, positions_list) in document_positions {
        if positions_list.len() != terms.len() {
            continue; // Документ не содержит все термины
        }
        
        // Проверяем, есть ли последовательные позиции
        let phrase_positions = find_phrase_positions(&positions_list);
        
        if !phrase_positions.is_empty() {
            results.push((doc_id, phrase_positions));
        }
    }
    
    Ok(results)
}

/// Поиск позиций фразы (термины идут подряд)
fn find_phrase_positions(positions_list: &[Vec<u32>]) -> Vec<u32> {
    if positions_list.is_empty() {
        return vec![];
    }
    
    if positions_list.len() == 1 {
        return positions_list[0].clone();
    }
    
    let mut phrase_positions = Vec::new();
    
    // Для каждого положения первого термина проверяем, есть ли последующие
    for &first_pos in &positions_list[0] {
        let mut found = true;
        
        for (term_idx, term_positions) in positions_list.iter().enumerate().skip(1) {
            let expected_pos = first_pos + term_idx as u32;
            
            if !term_positions.contains(&expected_pos) {
                found = false;
                break;
            }
        }
        
        if found {
            phrase_positions.push(first_pos);
        }
    }
    
    phrase_positions
}

/// Proximity поиск (термины в пределах N позиций)
pub fn search_proximity(
    index: &FullTextIndex,
    terms: &[String],
    max_distance: u32,
) -> Result<Vec<(String, Vec<u32>)>> {
    if terms.is_empty() {
        return Ok(vec![]);
    }
    
    // Получаем постинги для каждого термина
    let mut term_postings: Vec<Vec<Posting>> = Vec::new();
    
    for term in terms {
        let postings = index.get_postings(term)?;
        term_postings.push(postings);
    }
    
    if term_postings.is_empty() {
        return Ok(vec![]);
    }
    
    // Находим документы с близкими позициями
    let mut results: Vec<(String, Vec<u32>)> = Vec::new();
    let mut document_positions: HashMap<String, Vec<Vec<u32>>> = HashMap::new();
    
    for (term_idx, postings) in term_postings.iter().enumerate() {
        for posting in postings {
            let doc_id = &posting.document_id;
            
            if term_idx == 0 {
                document_positions.insert(doc_id.clone(), vec![posting.positions.clone()]);
            } else if let Some(positions_list) = document_positions.get_mut(doc_id) {
                positions_list.push(posting.positions.clone());
            }
        }
    }
    
    // Проверяем proximity для каждого документа
    for (doc_id, positions_list) in document_positions {
        if positions_list.len() != terms.len() {
            continue;
        }
        
        let proximity_positions = find_proximity_positions(&positions_list, max_distance);
        
        if !proximity_positions.is_empty() {
            results.push((doc_id, proximity_positions));
        }
    }
    
    Ok(results)
}

/// Поиск позиций с учётом proximity
fn find_proximity_positions(positions_list: &[Vec<u32>], max_distance: u32) -> Vec<u32> {
    if positions_list.is_empty() {
        return vec![];
    }
    
    if positions_list.len() == 1 {
        return positions_list[0].clone();
    }
    
    let mut proximity_positions = Vec::new();
    
    // Для каждой позиции первого термина проверяем близость других
    for &first_pos in &positions_list[0] {
        let mut all_close = true;
        
        for term_positions in positions_list.iter().skip(1) {
            let mut found_close = false;
            
            for &term_pos in term_positions {
                let distance = term_pos.abs_diff(first_pos);
                
                if distance <= max_distance {
                    found_close = true;
                    break;
                }
            }
            
            if !found_close {
                all_close = false;
                break;
            }
        }
        
        if all_close {
            proximity_positions.push(first_pos);
        }
    }
    
    proximity_positions
}

use std::collections::HashMap;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_find_phrase_positions() {
        let positions_list = vec![
            vec![1, 5, 10],
            vec![2, 6, 11],
            vec![3, 7, 12],
        ];
        
        let phrase_positions = find_phrase_positions(&positions_list);
        assert_eq!(phrase_positions, vec![1, 5, 10]);
    }

    #[test]
    fn test_find_proximity_positions() {
        let positions_list = vec![
            vec![1, 10],
            vec![3, 12],
        ];
        
        let proximity_positions = find_proximity_positions(&positions_list, 3);
        assert!(proximity_positions.contains(&1));
    }
}

