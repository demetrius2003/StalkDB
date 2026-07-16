//! Нормализация и стемминг для Full-Text движка

use unicode_normalization::UnicodeNormalization;

/// Стоп-слова для русского и английского языков
pub static STOP_WORDS_RU: &[&str] = &[
    "и", "в", "во", "не", "что", "он", "на", "я", "с", "со", "как", "а", "то", "все", "она",
    "так", "его", "но", "да", "ты", "к", "у", "же", "вы", "за", "бы", "по", "только", "ее",
    "мне", "было", "вот", "от", "меня", "еще", "нет", "о", "из", "ему", "теперь", "когда",
    "даже", "ну", "вдруг", "ли", "если", "уже", "или", "ни", "быть", "был", "него", "до",
    "вас", "нибудь", "опять", "уж", "вам", "ведь", "там", "потом", "себя", "ничего", "ей",
    "может", "они", "тут", "где", "есть", "надо", "ней", "для", "мы", "тебя", "их", "чем",
    "была", "сам", "чтоб", "без", "будто", "чего", "раз", "тоже", "себе", "под", "будет",
    "ж", "тогда", "кто", "этот", "того", "потому", "этого", "какой", "совсем", "ним",
    "здесь", "этом", "один", "почти", "мой", "тем", "чтобы", "нее", "сейчас", "были", "куда",
    "зачем", "всех", "никогда", "можно", "при", "наконец", "два", "об", "другой", "хоть",
    "после", "над", "больше", "тот", "через", "эти", "нас", "про", "всего", "них", "какая",
    "много", "разве", "три", "эту", "моя", "впрочем", "хорошо", "свою", "этой", "перед",
    "иногда", "лучше", "чуть", "том", "нельзя", "такой", "им", "более", "всегда", "конечно",
    "всю", "между",
];

pub static STOP_WORDS_EN: &[&str] = &[
    "a", "an", "and", "are", "as", "at", "be", "by", "for", "from", "has", "he", "in", "is",
    "it", "its", "of", "on", "that", "the", "to", "was", "were", "will", "with", "the", "this",
    "but", "they", "have", "had", "what", "said", "each", "which", "their", "time", "if",
    "up", "out", "many", "then", "them", "these", "so", "some", "her", "would", "make", "like",
    "into", "him", "has", "two", "more", "very", "after", "words", "long", "about", "than",
    "first", "been", "call", "who", "oil", "sit", "now", "find", "down", "day", "did", "get",
    "come", "made", "may", "part",
];

/// Нормализация текста
pub fn normalize_text(text: &str) -> String {
    // Unicode нормализация (NFC)
    let normalized: String = text.nfc().collect();
    
    // Приведение к нижнему регистру
    normalized.to_lowercase()
}

/// Токенизация текста с нормализацией
pub fn tokenize(text: &str) -> Vec<String> {
    normalize_text(text)
        .split_whitespace()
        .map(|s| {
            // Удаляем пунктуацию в начале и конце
            s.trim_matches(|c: char| !c.is_alphanumeric())
                .to_string()
        })
        .filter(|s| !s.is_empty())
        .collect()
}

/// Проверка, является ли слово стоп-словом
pub fn is_stop_word(word: &str, language: Language) -> bool {
    let stop_words = match language {
        Language::Russian => STOP_WORDS_RU,
        Language::English => STOP_WORDS_EN,
        Language::Both => {
            return STOP_WORDS_RU.contains(&word) || STOP_WORDS_EN.contains(&word);
        }
    };
    
    stop_words.contains(&word)
}

/// Язык для обработки
#[derive(Debug, Clone, Copy)]
pub enum Language {
    Russian,
    English,
    Both,
}

/// Простой стеммер (упрощённая версия)
pub fn stem(word: &str, language: Language) -> String {
    match language {
        Language::Russian => stem_russian(word),
        Language::English => stem_english(word),
        Language::Both => {
            // Пробуем оба языка
            let ru_stem = stem_russian(word);
            if ru_stem != word {
                return ru_stem;
            }
            stem_english(word)
        }
    }
}

/// Стемминг для русского языка (упрощённая версия)
fn stem_russian(word: &str) -> String {
    let word = word.to_lowercase();
    
    // Удаляем окончания (очень упрощённо)
    if word.len() > 6 && (word.ends_with("ами") || word.ends_with("ями")) {
        // Используем char-based slicing для безопасной работы с UTF-8
        let mut chars: Vec<char> = word.chars().collect();
        if chars.len() >= 3 {
            chars.truncate(chars.len() - 3);
            return chars.into_iter().collect();
        }
    }
    
    if word.len() > 5 {
        if word.ends_with("ов") || word.ends_with("ев") || word.ends_with("ин") {
            // Используем char-based slicing для безопасной работы с UTF-8
            let mut chars: Vec<char> = word.chars().collect();
            if chars.len() >= 2 {
                chars.truncate(chars.len() - 2);
                return chars.into_iter().collect();
            }
        }
        if word.ends_with("ой") || word.ends_with("ей") || word.ends_with("ый") {
            // Используем char-based slicing для безопасной работы с UTF-8
            let mut chars: Vec<char> = word.chars().collect();
            if chars.len() >= 2 {
                chars.truncate(chars.len() - 2);
                return chars.into_iter().collect();
            }
        }
    }
    
    if word.len() > 4 {
        if word.ends_with("ом") || word.ends_with("ем") || word.ends_with("ой") {
            // Используем char-based slicing для безопасной работы с UTF-8
            let mut chars: Vec<char> = word.chars().collect();
            if chars.len() >= 2 {
                chars.truncate(chars.len() - 2);
                return chars.into_iter().collect();
            }
        }
        if word.ends_with("ах") || word.ends_with("ях") || word.ends_with("ах") {
            // Используем char-based slicing для безопасной работы с UTF-8
            let mut chars: Vec<char> = word.chars().collect();
            if chars.len() >= 2 {
                chars.truncate(chars.len() - 2);
                return chars.into_iter().collect();
            }
        }
    }
    
    if word.len() > 3 {
        if word.ends_with("а") || word.ends_with("о") || word.ends_with("е") || word.ends_with("и") {
            // Используем char-based slicing для безопасной работы с UTF-8
            let mut chars: Vec<char> = word.chars().collect();
            if !chars.is_empty() {
                chars.pop();
                return chars.into_iter().collect();
            }
        }
        if word.ends_with("ы") || word.ends_with("у") || word.ends_with("ю") {
            // Используем char-based slicing для безопасной работы с UTF-8
            let mut chars: Vec<char> = word.chars().collect();
            if !chars.is_empty() {
                chars.pop();
                return chars.into_iter().collect();
            }
        }
    }
    
    word
}

/// Стемминг для английского языка (упрощённая версия - Porter stemmer)
fn stem_english(word: &str) -> String {
    let word = word.to_lowercase();
    
    if word.len() <= 2 {
        return word;
    }
    
    // Удаляем окончания (упрощённая версия Porter stemmer)
    if word.ends_with("sses") {
        return word[..word.len() - 2].to_string();
    }
    if word.ends_with("ies") {
        return format!("{}y", &word[..word.len() - 3]);
    }
    if word.ends_with("ss") {
        return word;
    }
    if word.ends_with("s") && word.len() > 3 {
        return word[..word.len() - 1].to_string();
    }
    
    if word.ends_with("eed") {
        return word[..word.len() - 1].to_string();
    }
    if word.ends_with("ed") && word.len() > 4 {
        return word[..word.len() - 2].to_string();
    }
    if word.ends_with("ing") && word.len() > 5 {
        return word[..word.len() - 3].to_string();
    }
    
    if word.ends_with("ly") && word.len() > 4 {
        return word[..word.len() - 2].to_string();
    }
    if word.ends_with("er") && word.len() > 4 {
        return word[..word.len() - 2].to_string();
    }
    if word.ends_with("est") && word.len() > 5 {
        return word[..word.len() - 3].to_string();
    }
    
    word
}

/// Токенизация с фильтрацией стоп-слов и стеммингом
pub fn tokenize_and_stem(text: &str, language: Language, filter_stop_words: bool) -> Vec<String> {
    tokenize(text)
        .into_iter()
        .filter(|word| {
            if filter_stop_words {
                !is_stop_word(word, language)
            } else {
                true
            }
        })
        .map(|word| stem(&word, language))
        .filter(|word| !word.is_empty())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_normalize_text() {
        let text = "Привет, МИР!";
        let normalized = normalize_text(text);
        assert_eq!(normalized, "привет, мир!");
    }

    #[test]
    fn test_tokenize() {
        let text = "Hello, World!";
        let tokens = tokenize(text);
        assert_eq!(tokens, vec!["hello", "world"]);
    }

    #[test]
    fn test_is_stop_word() {
        assert!(is_stop_word("и", Language::Russian));
        assert!(is_stop_word("the", Language::English));
        assert!(!is_stop_word("привет", Language::Russian));
    }

    #[test]
    fn test_stem_russian() {
        assert_eq!(stem("книги", Language::Russian), "книг");
        assert_eq!(stem("столы", Language::Russian), "стол");
    }

    #[test]
    fn test_stem_english() {
        assert_eq!(stem("running", Language::English), "runn");
        assert_eq!(stem("books", Language::English), "book");
    }

    #[test]
    fn test_tokenize_and_stem() {
        let text = "Привет, мир!";
        let tokens = tokenize_and_stem(text, Language::Russian, true);
        assert!(!tokens.is_empty());
    }
}

