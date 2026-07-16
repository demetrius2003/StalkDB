#![no_main]

use libfuzzer_sys::fuzz_target;
use stalkdb_fulltext::boolean_query::parse;
use stalkdb_fulltext::index::FullTextIndex;

fuzz_target!(|data: &[u8]| {
    // Преобразуем байты в строку для парсинга поискового запроса
    if let Ok(query_string) = std::str::from_utf8(data) {
        // Пытаемся распарсить булевый запрос
        // Игнорируем ошибки - мы просто хотим проверить, что парсер не падает с паникой
        let _ = parse(query_string);
    }
});

