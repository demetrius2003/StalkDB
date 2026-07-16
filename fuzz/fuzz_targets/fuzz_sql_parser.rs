#![no_main]

use libfuzzer_sys::fuzz_target;
use stalkdb_api::sql::parse_sql;

fuzz_target!(|data: &[u8]| {
    // Преобразуем байты в строку для парсинга SQL
    if let Ok(sql_string) = std::str::from_utf8(data) {
        // Пытаемся распарсить SQL запрос
        // Игнорируем ошибки - мы просто хотим проверить, что парсер не падает с паникой
        let _ = parse_sql(sql_string);
    }
});

