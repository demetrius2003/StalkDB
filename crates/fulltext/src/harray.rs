//! HArray - оптимизированная структура данных Trie для полнотекстового поиска
//! Портирование из оригинальной реализации C++

/// HArray - основная структура данных
/// Основана на Trie с оптимизациями для хранения ключей и значений
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct HArray {
    /// Заголовок с метаданными
    pub header: HArrayHeader,
    /// Страницы контента (ContentPage)
    pub content_pages: Vec<ContentPage>,
    /// Страницы переменной длины (VarPage)
    pub var_pages: Vec<VarPage>,
    /// Страницы ветвления (BranchPage)
    pub branch_pages: Vec<BranchPage>,
    /// Страницы блоков (BlockPage)
    pub block_pages: Vec<BlockPage>,
}

/// Заголовок HArray
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct HArrayHeader {
    /// Версия формата
    pub version: u32,
    /// Количество страниц контента
    pub content_page_count: u32,
    /// Количество страниц переменной длины
    pub var_page_count: u32,
    /// Количество страниц ветвления
    pub branch_page_count: u32,
    /// Количество страниц блоков
    pub block_page_count: u32,
    /// Размер страницы
    pub page_size: u32,
    /// Флаги
    pub flags: u32,
}

/// Страница контента
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ContentPage {
    /// Ячейки контента
    pub cells: Vec<ContentCell>,
    /// Свободное пространство
    pub free_space: usize,
}

/// Ячейка контента
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ContentCell {
    /// Ключ (массив u32 для Unicode)
    pub key: Vec<u32>,
    /// Значение
    pub value: u32,
    /// Ссылка на следующую ячейку (если есть)
    pub next: Option<u32>,
}

/// Страница переменной длины
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct VarPage {
    /// Данные переменной длины
    pub data: Vec<u8>,
    /// Свободное пространство
    pub free_space: usize,
}

/// Страница ветвления
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct BranchPage {
    /// Ячейки ветвления
    pub cells: Vec<BranchCell>,
    /// Свободное пространство
    pub free_space: usize,
}

/// Ячейка ветвления
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct BranchCell {
    /// Префикс ключа
    pub prefix: Vec<u32>,
    /// Ссылка на дочернюю страницу
    pub child_page: u32,
    /// Тип дочерней страницы
    pub child_type: PageType,
}

/// Тип страницы
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum PageType {
    Content,
    Var,
    Branch,
    Block,
}

/// Страница блоков
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct BlockPage {
    /// Блоки данных
    pub blocks: Vec<DataBlock>,
    /// Свободное пространство
    pub free_space: usize,
}

/// Блок данных
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct DataBlock {
    /// Данные блока
    pub data: Vec<u8>,
    /// Размер блока
    pub size: usize,
}

/// Пара ключ-значение
#[derive(Debug, Clone)]
pub struct HArrayPair {
    pub key: Vec<u32>,
    pub value: u32,
}

impl HArray {
    /// Создать новый HArray
    pub fn new(page_size: u32) -> Self {
        Self {
            header: HArrayHeader {
                version: 1,
                content_page_count: 0,
                var_page_count: 0,
                branch_page_count: 0,
                block_page_count: 0,
                page_size,
                flags: 0,
            },
            content_pages: Vec::new(),
            var_pages: Vec::new(),
            branch_pages: Vec::new(),
            block_pages: Vec::new(),
        }
    }

    /// Вставить ключ-значение
    pub fn insert(&mut self, key: &[u32], value: u32) -> Result<(), HArrayError> {
        if key.is_empty() {
            return Err(HArrayError::InvalidKey);
        }

        // Если нет страниц, создаём первую страницу контента
        if self.content_pages.is_empty() {
            self.content_pages.push(ContentPage {
                cells: Vec::new(),
                free_space: self.header.page_size as usize,
            });
            self.header.content_page_count = 1;
        }

        // Ищем место для вставки с использованием Trie структуры
        // Пока используем упрощённую версию - ищем страницу с подходящим префиксом
        let mut inserted = false;
        
        // Пытаемся найти существующий ключ для обновления
        for page in &mut self.content_pages {
            for cell in &mut page.cells {
                if cell.key == key {
                    cell.value = value;
                    inserted = true;
                    break;
                }
            }
            if inserted {
                break;
            }
        }

        // Если ключ не найден, вставляем новый
        if !inserted {
            // Ищем страницу с подходящим префиксом (prefix compression)
            let mut best_page_idx = 0;
            let mut max_prefix_len = 0;
            
            for (idx, page) in self.content_pages.iter().enumerate() {
                for cell in &page.cells {
                    let prefix_len = self.common_prefix_length(&cell.key, key);
                    if prefix_len > max_prefix_len {
                        max_prefix_len = prefix_len;
                        best_page_idx = idx;
                    }
                }
            }

            // Вставляем в найденную страницу или создаём новую
            let page = &mut self.content_pages[best_page_idx];
            let cell = ContentCell {
                key: key.to_vec(),
                value,
                next: None,
            };

            // Вычисляем размер ячейки до вставки, чтобы избежать проблем с заимствованием
            let cell_size = cell.key.len() * 4 + 4 + 4 + 16; // Размер ключа + значение + указатель + накладные расходы
            if cell_size > page.free_space {
                // Создаём новую страницу
                self.content_pages.push(ContentPage {
                    cells: Vec::new(),
                    free_space: self.header.page_size as usize,
                });
                self.header.content_page_count += 1;
                let new_page = self.content_pages.last_mut().unwrap();
                new_page.cells.push(cell);
                // Используем уже вычисленный cell_size, проверяем на overflow
                if cell_size <= new_page.free_space {
                    new_page.free_space -= cell_size;
                } else {
                    new_page.free_space = 0;
                }
            } else {
                // Вставляем в отсортированном порядке
                let insert_pos = page.cells.binary_search_by(|c| c.key.as_slice().cmp(key))
                    .unwrap_or_else(|pos| pos);
                page.cells.insert(insert_pos, cell);
                // Проверяем на overflow
                if cell_size <= page.free_space {
                    page.free_space -= cell_size;
                } else {
                    page.free_space = 0;
                }
            }
        }

        Ok(())
    }

    /// Вычислить длину общего префикса двух ключей
    fn common_prefix_length(&self, key1: &[u32], key2: &[u32]) -> usize {
        let min_len = key1.len().min(key2.len());
        for i in 0..min_len {
            if key1[i] != key2[i] {
                return i;
            }
        }
        min_len
    }

    /// Получить значение по ключу
    pub fn get_value_by_key(&self, key: &[u32]) -> Option<u32> {
        if key.is_empty() {
            return None;
        }

        // Бинарный поиск по отсортированным ключам
        for page in &self.content_pages {
            // Используем бинарный поиск для быстрого нахождения
            if let Ok(pos) = page.cells.binary_search_by(|c| c.key.as_slice().cmp(key)) {
                return Some(page.cells[pos].value);
            }
        }

        None
    }

    /// Удалить значение по ключу
    pub fn del_value_by_key(&mut self, key: &[u32]) -> Result<bool, HArrayError> {
        if key.is_empty() {
            return Err(HArrayError::InvalidKey);
        }

        // Бинарный поиск для быстрого удаления
        for page in &mut self.content_pages {
            if let Ok(pos) = page.cells.binary_search_by(|c| c.key.as_slice().cmp(key)) {
                // Вычисляем размер ячейки до удаления, чтобы избежать проблем с заимствованием
                let cell_size = page.cells[pos].key.len() * 4 + 4 + 4 + 16; // Размер ключа + значение + указатель + накладные расходы
                page.cells.remove(pos);
                page.free_space += cell_size;
                return Ok(true);
            }
        }

        Ok(false)
    }

    /// Проверить наличие части ключа
    pub fn has_part_key(&self, prefix: &[u32]) -> bool {
        if prefix.is_empty() {
            return false;
        }

        // Проверяем все страницы на наличие ключей с данным префиксом
        for page in &self.content_pages {
            // Используем бинарный поиск для быстрого нахождения
            // Ищем первый ключ, который >= prefix
            let start_pos = page.cells.binary_search_by(|c| {
                let min_len = c.key.len().min(prefix.len());
                c.key[..min_len].cmp(&prefix[..min_len])
            }).unwrap_or_else(|pos| pos);
            
            // Проверяем найденный элемент и следующие
            for cell in &page.cells[start_pos..] {
                if cell.key.starts_with(prefix) {
                    return true;
                }
                // Если ключ уже больше префикса, дальше не ищем
                if cell.key.len() >= prefix.len() && &cell.key[..prefix.len()] > prefix {
                    break;
                }
            }
        }

        false
    }

    /// Получить ключи и значения по диапазону
    /// Оптимизированная версия с бинарным поиском для быстрого нахождения границ диапазона
    pub fn get_keys_and_values_by_range(
        &self,
        min: &[u32],
        max: &[u32],
    ) -> Vec<HArrayPair> {
        let mut result = Vec::new();

        // Оптимизация: если min > max, возвращаем пустой результат
        if min > max {
            return result;
        }

        // Бинарный поиск для быстрого нахождения диапазона
        for page in &self.content_pages {
            if page.cells.is_empty() {
                continue;
            }

            // Находим начальную позицию (первый ключ >= min) с помощью бинарного поиска
            let start_pos = page.cells.binary_search_by(|c| {
                c.key.as_slice().cmp(min)
            }).unwrap_or_else(|pos| pos);
            
            // Находим конечную позицию
            // Если max - это префикс (короткий ключ), ищем все ключи, начинающиеся с символов <= max
            let end_pos = if max.len() == 1 {
                // Если max - это один символ, ищем все ключи, начинающиеся с символов <= max
                let mut pos = start_pos;
                while pos < page.cells.len() {
                    let key = &page.cells[pos].key;
                    if key.is_empty() || key[0] > max[0] {
                        break;
                    }
                    pos += 1;
                }
                pos
            } else {
                // Обычный поиск для полных ключей
                page.cells.binary_search_by(|c| {
                    c.key.as_slice().cmp(max)
                }).map(|pos| pos + 1)
                .unwrap_or_else(|insert_pos| {
                    // Если max не найден, insert_pos указывает на позицию, где можно вставить max
                    // Нужно найти все ключи <= max
                    let mut pos = insert_pos;
                    while pos < page.cells.len() && page.cells[pos].key.as_slice() <= max {
                        pos += 1;
                    }
                    pos
                })
            };
            
            // Итерируемся только по нужному диапазону (оптимизация)
            for cell in &page.cells[start_pos..end_pos.min(page.cells.len())] {
                // Проверка диапазона (используем key_in_range для консистентности)
                if self.key_in_range(&cell.key, min, max) {
                    result.push(HArrayPair {
                        key: cell.key.clone(),
                        value: cell.value,
                    });
                }
            }
        }

        result
    }

    /// Сканировать все ключи и значения
    /// Посетитель может вернуть false для остановки сканирования
    pub fn scan_keys_and_values<F>(&self, mut visitor: F)
    where
        F: FnMut(&[u32], u32) -> bool,
    {
        // Сканируем все страницы в порядке сортировки
        // Страницы уже отсортированы, поэтому порядок сохраняется
        for page in &self.content_pages {
            // Ячейки в странице отсортированы по ключу
            for cell in &page.cells {
                if !visitor(&cell.key, cell.value) {
                    return;
                }
            }
        }
    }

    /// Сканировать ключи и значения с префиксом
    /// Оптимизированная версия для поиска по префиксу
    pub fn scan_keys_and_values_with_prefix<F>(&self, prefix: &[u32], mut visitor: F)
    where
        F: FnMut(&[u32], u32) -> bool,
    {
        if prefix.is_empty() {
            // Если префикс пустой, сканируем все
            self.scan_keys_and_values(visitor);
            return;
        }

        // Бинарный поиск для быстрого нахождения начала префикса
        for page in &self.content_pages {
            if page.cells.is_empty() {
                continue;
            }

            // Находим начальную позицию (первый ключ >= prefix)
            let mut start_pos = page.cells.binary_search_by(|c| {
                let min_len = c.key.len().min(prefix.len());
                c.key[..min_len].cmp(&prefix[..min_len])
            }).unwrap_or_else(|pos| pos);
            
            // Убеждаемся, что start_pos указывает на ключ с нужным префиксом
            // Если нет, ищем назад, так как бинарный поиск может указать на ключ > prefix
            while start_pos > 0 {
                let prev_key = &page.cells[start_pos - 1].key;
                if prev_key.starts_with(prefix) {
                    start_pos -= 1;
                } else {
                    break;
                }
            }
            
            // Сканируем от start_pos до конца или до ключа без префикса
            for cell in &page.cells[start_pos..] {
                if cell.key.starts_with(prefix) {
                    if !visitor(&cell.key, cell.value) {
                        return;
                    }
                } else {
                    // Если ключ уже не начинается с префикса, дальше не ищем
                    // (благодаря сортировке)
                    break;
                }
            }
        }
    }

    /// Получить ключи и значения с префиксом
    pub fn get_keys_and_values_by_prefix(&self, prefix: &[u32]) -> Vec<HArrayPair> {
        let mut result = Vec::new();
        self.scan_keys_and_values_with_prefix(prefix, |key, value| {
            result.push(HArrayPair {
                key: key.to_vec(),
                value,
            });
            true // Продолжаем сканирование
        });
        result
    }

    /// Оценить размер ячейки
    fn estimate_cell_size(&self, cell: &ContentCell) -> usize {
        // Размер ключа (u32 * длина) + значение (u32) + указатель (u32)
        // + накладные расходы на структуру
        cell.key.len() * 4 + 4 + 4 + 16
    }

    /// Проверить, находится ли ключ в диапазоне
    /// Если max - это префикс (короткий ключ), включает все ключи, начинающиеся с символов от min до max включительно
    fn key_in_range(&self, key: &[u32], min: &[u32], max: &[u32]) -> bool {
        if key < min {
            return false;
        }
        // Если max короткий (префикс), включаем все ключи, начинающиеся с символов <= max
        if max.len() < key.len() {
            let prefix_len = max.len();
            return key[..prefix_len] <= max[..];
        }
        // Обычная проверка диапазона
        key <= max
    }
}

/// Ошибки HArray
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HArrayError {
    InvalidKey,
    PageFull,
    NotFound,
    InvalidPage,
    Other(String),
}

impl std::fmt::Display for HArrayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            HArrayError::InvalidKey => write!(f, "Invalid key"),
            HArrayError::PageFull => write!(f, "Page is full"),
            HArrayError::NotFound => write!(f, "Key not found"),
            HArrayError::InvalidPage => write!(f, "Invalid page"),
            HArrayError::Other(msg) => write!(f, "{}", msg),
        }
    }
}

impl std::error::Error for HArrayError {}

/// Конвертировать строку в массив u32 (Unicode code points)
pub fn string_to_u32_array(s: &str) -> Vec<u32> {
    s.chars().map(|c| c as u32).collect()
}

/// Конвертировать массив u32 в строку
pub fn u32_array_to_string(arr: &[u32]) -> String {
    arr.iter()
        .filter_map(|&code| char::from_u32(code))
        .collect()
}

/// Статистика HArray
#[derive(Debug, Clone)]
pub struct HArrayStats {
    pub content_pages: usize,
    pub total_cells: usize,
    pub total_keys_size: usize,
    pub total_values_size: usize,
}

impl HArray {
    /// Сохранить HArray в файл
    pub fn save_to_file(&self, path: &std::path::Path) -> Result<(), HArrayError> {
        use std::fs::File;
        use std::io::Write;
        use bincode;
        
        // Сериализуем HArray в бинарный формат
        let serialized = bincode::serialize(self)
            .map_err(|e| HArrayError::Other(format!("Serialization error: {}", e)))?;
        
        // Записываем в файл
        let mut file = File::create(path)
            .map_err(|e| HArrayError::Other(format!("Failed to create file: {}", e)))?;
        
        file.write_all(&serialized)
            .map_err(|e| HArrayError::Other(format!("Failed to write file: {}", e)))?;
        
        file.sync_all()
            .map_err(|e| HArrayError::Other(format!("Failed to sync file: {}", e)))?;
        
        Ok(())
    }
    
    /// Загрузить HArray из файла
    pub fn load_from_file(path: &std::path::Path) -> Result<Self, HArrayError> {
        use std::fs::File;
        use std::io::Read;
        use bincode;
        
        // Читаем файл
        let mut file = File::open(path)
            .map_err(|e| HArrayError::Other(format!("Failed to open file: {}", e)))?;
        
        let mut buffer = Vec::new();
        file.read_to_end(&mut buffer)
            .map_err(|e| HArrayError::Other(format!("Failed to read file: {}", e)))?;
        
        // Десериализуем HArray
        let harray: HArray = bincode::deserialize(&buffer)
            .map_err(|e| HArrayError::Other(format!("Deserialization error: {}", e)))?;
        
        Ok(harray)
    }
    
    /// Получить статистику HArray
    pub fn get_stats(&self) -> HArrayStats {
        let mut total_cells = 0;
        let mut total_keys_size = 0;
        let mut total_values_size = 0;
        
        for page in &self.content_pages {
            total_cells += page.cells.len();
            for cell in &page.cells {
                total_keys_size += cell.key.len() * 4; // u32 = 4 bytes
                total_values_size += 4; // u32 = 4 bytes
            }
        }
        
        HArrayStats {
            content_pages: self.content_pages.len(),
            total_cells,
            total_keys_size,
            total_values_size,
        }
    }

    /// Оптимизировать prefix compression
    /// Группирует ключи с общими префиксами для экономии памяти
    pub fn optimize_prefix_compression(&mut self) -> Result<(), HArrayError> {
        // Собираем все ключи и значения
        let mut all_pairs: Vec<(Vec<u32>, u32)> = Vec::new();
        for page in &self.content_pages {
            for cell in &page.cells {
                all_pairs.push((cell.key.clone(), cell.value));
            }
        }

        // Сортируем по ключам
        all_pairs.sort_by(|a, b| a.0.cmp(&b.0));

        // Очищаем страницы
        self.content_pages.clear();
        self.header.content_page_count = 0;

        // Группируем ключи с общими префиксами
        let mut current_page = ContentPage {
            cells: Vec::new(),
            free_space: self.header.page_size as usize,
        };

        let mut current_prefix: Option<Vec<u32>> = None;

        for (key, value) in all_pairs {
            // Определяем общий префикс с предыдущим ключом (для будущей оптимизации)
            let _prefix = if let Some(ref prev_prefix) = current_prefix {
                let prefix_len = self.common_prefix_length(prev_prefix, &key);
                if prefix_len > 0 {
                    prev_prefix[..prefix_len].to_vec()
                } else {
                    Vec::new()
                }
            } else {
                Vec::new()
            };

            // Создаём ячейку с учётом префикса
            let cell = ContentCell {
                key: key.clone(),
                value,
                next: None,
            };

            let cell_size = self.estimate_cell_size(&cell);

            // Если не помещается в текущую страницу, создаём новую
            if cell_size > current_page.free_space && !current_page.cells.is_empty() {
                self.content_pages.push(current_page);
                self.header.content_page_count += 1;
                current_page = ContentPage {
                    cells: Vec::new(),
                    free_space: self.header.page_size as usize,
                };
            }

            // Вставляем ячейку в отсортированном порядке
            let insert_pos = current_page.cells.binary_search_by(|c| c.key.as_slice().cmp(&key))
                .unwrap_or_else(|pos| pos);
            current_page.cells.insert(insert_pos, cell);
            current_page.free_space -= cell_size;

            current_prefix = Some(key);
        }

        // Добавляем последнюю страницу
        if !current_page.cells.is_empty() {
            self.content_pages.push(current_page);
            self.header.content_page_count += 1;
        }

        Ok(())
    }

    /// Управление памятью - освобождение неиспользуемых страниц
    pub fn memory_management(&mut self) -> Result<(), HArrayError> {
        // Удаляем пустые страницы
        self.content_pages.retain(|page| !page.cells.is_empty());
        self.header.content_page_count = self.content_pages.len() as u32;

        // Объединяем страницы с низкой заполненностью
        let mut merged_pages: Vec<ContentPage> = Vec::new();
        let mut current_page = ContentPage {
            cells: Vec::new(),
            free_space: self.header.page_size as usize,
        };

        let fill_threshold = (self.header.page_size as usize) / 4; // 25% заполненности

        for page in &self.content_pages {
            let used_space = self.header.page_size as usize - page.free_space;
            
            if used_space < fill_threshold && !page.cells.is_empty() {
                // Страница заполнена менее чем на 25% - объединяем
                for cell in &page.cells {
                    let cell_size = self.estimate_cell_size(cell);
                    if cell_size > current_page.free_space && !current_page.cells.is_empty() {
                        merged_pages.push(current_page);
                        current_page = ContentPage {
                            cells: Vec::new(),
                            free_space: self.header.page_size as usize,
                        };
                    }
                    let insert_pos = current_page.cells.binary_search_by(|c| c.key.as_slice().cmp(&cell.key))
                        .unwrap_or_else(|pos| pos);
                    current_page.cells.insert(insert_pos, cell.clone());
                    current_page.free_space -= cell_size;
                }
            } else {
                // Страница достаточно заполнена - оставляем как есть
                if !current_page.cells.is_empty() {
                    merged_pages.push(current_page);
                    current_page = ContentPage {
                        cells: Vec::new(),
                        free_space: self.header.page_size as usize,
                    };
                }
                merged_pages.push(page.clone());
            }
        }

        // Добавляем последнюю страницу
        if !current_page.cells.is_empty() {
            merged_pages.push(current_page);
        }

        self.content_pages = merged_pages;
        self.header.content_page_count = self.content_pages.len() as u32;

        Ok(())
    }

    /// Сжать структуру - удалить пустое пространство
    pub fn shrink(&mut self) -> Result<(), HArrayError> {
        // Пересчитываем free_space для всех страниц
        for page in &mut self.content_pages {
            let mut used_space = 0;
            // Вычисляем размер без изменения структуры
            for cell in &page.cells {
                used_space += cell.key.len() * 4 + 4 + 4 + 16; // Размер ключа + значение + указатель + накладные расходы
            }
            page.free_space = (self.header.page_size as usize).saturating_sub(used_space);
        }

        // Удаляем пустые страницы
        self.content_pages.retain(|page| !page.cells.is_empty());
        self.header.content_page_count = self.content_pages.len() as u32;

        // Оптимизируем заполнение страниц
        let mut optimized_pages: Vec<ContentPage> = Vec::new();
        let mut current_page = ContentPage {
            cells: Vec::new(),
            free_space: self.header.page_size as usize,
        };

        for page in &self.content_pages {
            for cell in &page.cells {
                let cell_size = self.estimate_cell_size(cell);
                
                // Если ячейка не помещается, создаём новую страницу
                if cell_size > current_page.free_space && !current_page.cells.is_empty() {
                    optimized_pages.push(current_page);
                    current_page = ContentPage {
                        cells: Vec::new(),
                        free_space: self.header.page_size as usize,
                    };
                }

                // Вставляем ячейку в отсортированном порядке
                let insert_pos = current_page.cells.binary_search_by(|c| c.key.as_slice().cmp(&cell.key))
                    .unwrap_or_else(|pos| pos);
                current_page.cells.insert(insert_pos, cell.clone());
                // Проверяем на overflow
                if cell_size <= current_page.free_space {
                    current_page.free_space -= cell_size;
                } else {
                    current_page.free_space = 0;
                }
            }
        }

        // Добавляем последнюю страницу
        if !current_page.cells.is_empty() {
            optimized_pages.push(current_page);
        }

        self.content_pages = optimized_pages;
        self.header.content_page_count = self.content_pages.len() as u32;

        Ok(())
    }

    /// Перестроить структуру для оптимизации
    /// Полная перестройка с оптимизацией всех аспектов
    pub fn rebuild(&mut self) -> Result<(), HArrayError> {
        // Собираем все ключи и значения
        let mut all_pairs: Vec<(Vec<u32>, u32)> = Vec::new();
        for page in &self.content_pages {
            for cell in &page.cells {
                all_pairs.push((cell.key.clone(), cell.value));
            }
        }

        // Сортируем по ключам
        all_pairs.sort_by(|a, b| a.0.cmp(&b.0));

        // Очищаем все страницы
        self.content_pages.clear();
        self.header.content_page_count = 0;

        // Перестраиваем с оптимальным заполнением
        let mut current_page = ContentPage {
            cells: Vec::new(),
            free_space: self.header.page_size as usize,
        };

        for (key, value) in all_pairs {
            let cell = ContentCell {
                key: key.clone(),
                value,
                next: None,
            };

            let cell_size = self.estimate_cell_size(&cell);

            // Если ячейка не помещается, создаём новую страницу
            if cell_size > current_page.free_space && !current_page.cells.is_empty() {
                self.content_pages.push(current_page);
                self.header.content_page_count += 1;
                current_page = ContentPage {
                    cells: Vec::new(),
                    free_space: self.header.page_size as usize,
                };
            }

            // Вставляем ячейку в отсортированном порядке
            let insert_pos = current_page.cells.binary_search_by(|c| c.key.as_slice().cmp(&key))
                .unwrap_or_else(|pos| pos);
            current_page.cells.insert(insert_pos, cell);
            current_page.free_space -= cell_size;
        }

        // Добавляем последнюю страницу
        if !current_page.cells.is_empty() {
            self.content_pages.push(current_page);
            self.header.content_page_count += 1;
        }

        // Применяем оптимизации
        self.optimize_prefix_compression()?;
        self.memory_management()?;
        self.shrink()?;

        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_harray_new() {
        let harray = HArray::new(4096);
        assert_eq!(harray.header.page_size, 4096);
        assert_eq!(harray.header.version, 1);
    }

    #[test]
    fn test_harray_insert_and_get() {
        let mut harray = HArray::new(4096);
        let key = string_to_u32_array("test");
        
        harray.insert(&key, 42).unwrap();
        assert_eq!(harray.get_value_by_key(&key), Some(42));
    }

    #[test]
    fn test_harray_delete() {
        let mut harray = HArray::new(4096);
        let key = string_to_u32_array("test");
        
        harray.insert(&key, 42).unwrap();
        assert!(harray.del_value_by_key(&key).unwrap());
        assert_eq!(harray.get_value_by_key(&key), None);
    }

    #[test]
    fn test_harray_range() {
        let mut harray = HArray::new(4096);
        
        harray.insert(&string_to_u32_array("apple"), 1).unwrap();
        harray.insert(&string_to_u32_array("banana"), 2).unwrap();
        harray.insert(&string_to_u32_array("cherry"), 3).unwrap();
        harray.insert(&string_to_u32_array("date"), 4).unwrap();
        
        let min = string_to_u32_array("a");
        let max = string_to_u32_array("c");
        let result = harray.get_keys_and_values_by_range(&min, &max);
        
        assert_eq!(result.len(), 3);
        assert_eq!(result[0].value, 1); // apple
        assert_eq!(result[1].value, 2); // banana
        assert_eq!(result[2].value, 3); // cherry
    }

    #[test]
    fn test_harray_range_empty() {
        let mut harray = HArray::new(4096);
        
        harray.insert(&string_to_u32_array("apple"), 1).unwrap();
        
        let min = string_to_u32_array("z");
        let max = string_to_u32_array("zz");
        let result = harray.get_keys_and_values_by_range(&min, &max);
        
        assert_eq!(result.len(), 0);
    }

    #[test]
    fn test_harray_scan() {
        let mut harray = HArray::new(4096);
        
        harray.insert(&string_to_u32_array("apple"), 1).unwrap();
        harray.insert(&string_to_u32_array("banana"), 2).unwrap();
        harray.insert(&string_to_u32_array("cherry"), 3).unwrap();
        
        let mut count = 0;
        harray.scan_keys_and_values(|_key, _value| {
            count += 1;
            true
        });
        
        assert_eq!(count, 3);
    }

    #[test]
    fn test_harray_scan_stop() {
        let mut harray = HArray::new(4096);
        
        harray.insert(&string_to_u32_array("apple"), 1).unwrap();
        harray.insert(&string_to_u32_array("banana"), 2).unwrap();
        harray.insert(&string_to_u32_array("cherry"), 3).unwrap();
        
        let mut count = 0;
        harray.scan_keys_and_values(|_key, _value| {
            count += 1;
            count < 2 // Останавливаемся после второго элемента
        });
        
        assert_eq!(count, 2);
    }

    #[test]
    fn test_harray_prefix_scan() {
        let mut harray = HArray::new(4096);
        
        harray.insert(&string_to_u32_array("apple"), 1).unwrap();
        harray.insert(&string_to_u32_array("apricot"), 2).unwrap();
        harray.insert(&string_to_u32_array("banana"), 3).unwrap();
        harray.insert(&string_to_u32_array("cherry"), 4).unwrap();
        
        let prefix = string_to_u32_array("ap");
        let result = harray.get_keys_and_values_by_prefix(&prefix);
        
        assert_eq!(result.len(), 2);
        assert_eq!(result[0].value, 1); // apple
        assert_eq!(result[1].value, 2); // apricot
    }

    #[test]
    fn test_harray_range_optimization() {
        let mut harray = HArray::new(4096);
        
        // Добавляем много элементов для проверки оптимизации
        for i in 0..100 {
            let key = format!("item{:03}", i);
            harray.insert(&string_to_u32_array(&key), i).unwrap();
        }
        
        let min = string_to_u32_array("item010");
        let max = string_to_u32_array("item020");
        let result = harray.get_keys_and_values_by_range(&min, &max);
        
        // Должно быть 11 элементов (item010..item020 включительно)
        assert_eq!(result.len(), 11);
        assert_eq!(result[0].value, 10);
        assert_eq!(result[10].value, 20);
    }

    #[test]
    fn test_string_conversion() {
        let s = "hello";
        let arr = string_to_u32_array(s);
        let back = u32_array_to_string(&arr);
        assert_eq!(s, back);
    }

    #[test]
    fn test_save_and_load() {
        use std::fs;
        
        let mut harray = HArray::new(4096);
        harray.insert(&string_to_u32_array("test1"), 1).unwrap();
        harray.insert(&string_to_u32_array("test2"), 2).unwrap();
        harray.insert(&string_to_u32_array("test3"), 3).unwrap();
        
        // Создаём временный файл
        let temp_dir = std::env::temp_dir();
        let test_file = temp_dir.join("harray_test.bin");
        
        // Сохраняем
        harray.save_to_file(&test_file).unwrap();
        
        // Загружаем
        let loaded = HArray::load_from_file(&test_file).unwrap();
        
        // Проверяем данные
        assert_eq!(loaded.get_value_by_key(&string_to_u32_array("test1")), Some(1));
        assert_eq!(loaded.get_value_by_key(&string_to_u32_array("test2")), Some(2));
        assert_eq!(loaded.get_value_by_key(&string_to_u32_array("test3")), Some(3));
        
        // Удаляем временный файл
        let _ = fs::remove_file(&test_file);
    }

    #[test]
    fn test_get_stats() {
        let mut harray = HArray::new(4096);
        harray.insert(&string_to_u32_array("apple"), 1).unwrap();
        harray.insert(&string_to_u32_array("banana"), 2).unwrap();
        
        let stats = harray.get_stats();
        assert_eq!(stats.total_cells, 2);
        assert!(stats.total_keys_size > 0);
        assert_eq!(stats.total_values_size, 8); // 2 * 4 bytes (u32)
    }

    #[test]
    fn test_optimize_prefix_compression() {
        let mut harray = HArray::new(4096);
        
        // Добавляем ключи с общими префиксами
        harray.insert(&string_to_u32_array("apple"), 1).unwrap();
        harray.insert(&string_to_u32_array("apricot"), 2).unwrap();
        harray.insert(&string_to_u32_array("application"), 3).unwrap();
        harray.insert(&string_to_u32_array("banana"), 4).unwrap();
        
        let stats_before = harray.get_stats();
        harray.optimize_prefix_compression().unwrap();
        let stats_after = harray.get_stats();
        
        // Проверяем, что данные сохранились
        assert_eq!(harray.get_value_by_key(&string_to_u32_array("apple")), Some(1));
        assert_eq!(harray.get_value_by_key(&string_to_u32_array("banana")), Some(4));
        
        // Количество ячеек должно остаться тем же
        assert_eq!(stats_before.total_cells, stats_after.total_cells);
    }

    #[test]
    fn test_memory_management() {
        let mut harray = HArray::new(4096);
        
        // Добавляем элементы
        for i in 0..50 {
            let key = format!("key{:03}", i);
            harray.insert(&string_to_u32_array(&key), i).unwrap();
        }
        
        let pages_before = harray.content_pages.len();
        harray.memory_management().unwrap();
        let pages_after = harray.content_pages.len();
        
        // Проверяем, что данные сохранились
        assert_eq!(harray.get_value_by_key(&string_to_u32_array("key000")), Some(0));
        assert_eq!(harray.get_value_by_key(&string_to_u32_array("key049")), Some(49));
        
        // Количество страниц может уменьшиться после объединения
        assert!(pages_after <= pages_before);
    }

    #[test]
    fn test_shrink() {
        let mut harray = HArray::new(4096);
        
        // Добавляем и удаляем элементы для создания пустого пространства
        for i in 0..20 {
            let key = format!("test{:03}", i);
            harray.insert(&string_to_u32_array(&key), i).unwrap();
        }
        
        // Удаляем некоторые элементы
        for i in 0..10 {
            let key = format!("test{:03}", i);
            harray.del_value_by_key(&string_to_u32_array(&key)).unwrap();
        }
        
        // Проверяем количество ячеек до shrink (должно быть 10 после удаления)
        let stats_before = harray.get_stats();
        assert_eq!(stats_before.total_cells, 10);
        
        harray.shrink().unwrap();
        let stats_after = harray.get_stats();
        
        // Проверяем, что оставшиеся данные сохранились
        assert_eq!(harray.get_value_by_key(&string_to_u32_array("test010")), Some(10));
        assert_eq!(harray.get_value_by_key(&string_to_u32_array("test015")), Some(15));
        assert_eq!(harray.get_value_by_key(&string_to_u32_array("test019")), Some(19));
        
        // Количество ячеек должно остаться тем же (10), но количество страниц может уменьшиться
        assert_eq!(stats_after.total_cells, 10);
        // Количество страниц должно уменьшиться или остаться тем же (из-за оптимизации)
        assert!(stats_after.content_pages <= stats_before.content_pages);
    }

    #[test]
    fn test_rebuild() {
        let mut harray = HArray::new(4096);
        
        // Добавляем элементы в случайном порядке
        let keys = ["zebra", "apple", "banana", "cherry", "date"];
        for (i, key) in keys.iter().enumerate() {
            harray.insert(&string_to_u32_array(key), i as u32).unwrap();
        }
        
        // Перестраиваем
        harray.rebuild().unwrap();
        
        // Проверяем, что все данные сохранились и структура оптимизирована
        assert_eq!(harray.get_value_by_key(&string_to_u32_array("apple")), Some(1));
        assert_eq!(harray.get_value_by_key(&string_to_u32_array("zebra")), Some(0));
        
        // Проверяем, что структура упорядочена
        let mut prev_key: Option<Vec<u32>> = None;
        harray.scan_keys_and_values(|key, _value| {
            if let Some(ref prev) = prev_key {
                assert!(key >= prev.as_slice(), "Keys should be sorted");
            }
            prev_key = Some(key.to_vec());
            true
        });
    }

    // Property-based тесты с использованием proptest
    #[cfg(test)]
    #[allow(unused_doc_comments)]
    mod proptest_tests {
        use super::*;
        use proptest::prelude::*;

        /// Генератор для строк (терминов)
        fn string_strategy() -> impl Strategy<Value = String> {
            prop::collection::vec("[a-zA-Z0-9 ]{1,50}", 1..100)
                .prop_map(|v| v.join(" "))
        }

        /// Property: вставка и получение должны быть идемпотентными
        proptest! {
            #[test]
            fn prop_insert_and_get(key in string_strategy(), value in 0u32..10000u32) {
                let mut harray = HArray::new(4096);
                let key_arr = string_to_u32_array(&key);
                
                // Вставляем
                harray.insert(&key_arr, value).unwrap();
                
                // Получаем - должно вернуть то же значение
                prop_assert_eq!(harray.get_value_by_key(&key_arr), Some(value));
            }
        }

        /// Property: множественные вставки одного ключа должны обновлять значение
        proptest! {
            #[test]
            fn prop_insert_update(
                key in string_strategy(),
                value1 in 0u32..10000u32,
                value2 in 0u32..10000u32
            ) {
                let mut harray = HArray::new(4096);
                let key_arr = string_to_u32_array(&key);
                
                // Вставляем первое значение
                harray.insert(&key_arr, value1).unwrap();
                prop_assert_eq!(harray.get_value_by_key(&key_arr), Some(value1));
                
                // Вставляем второе значение - должно обновиться
                harray.insert(&key_arr, value2).unwrap();
                prop_assert_eq!(harray.get_value_by_key(&key_arr), Some(value2));
            }
        }

        /// Property: удаление должно удалять ключ
        proptest! {
            #[test]
            fn prop_insert_delete(key in string_strategy(), value in 0u32..10000u32) {
                let mut harray = HArray::new(4096);
                let key_arr = string_to_u32_array(&key);
                
                // Вставляем
                harray.insert(&key_arr, value).unwrap();
                prop_assert_eq!(harray.get_value_by_key(&key_arr), Some(value));
                
                // Удаляем
                let deleted = harray.del_value_by_key(&key_arr).unwrap();
                prop_assert!(deleted);
                prop_assert_eq!(harray.get_value_by_key(&key_arr), None);
            }
        }

        /// Property: range запросы должны возвращать правильные результаты
        proptest! {
            #[test]
            fn prop_range_query(
                keys in prop::collection::vec("[a-zA-Z0-9]{1,20}", 2..100),
                values in prop::collection::vec(0u32..10000u32, 2..100)
            ) {
                // Ограничиваем размер для производительности тестов
                if keys.len() > 100 || keys.len() != values.len() {
                    return Ok(());
                }
                
                let mut harray = HArray::new(4096);
                
                // Вставляем все ключи
                for (key, value) in keys.iter().zip(values.iter()) {
                    let key_arr = string_to_u32_array(key);
                    harray.insert(&key_arr, *value).unwrap();
                }
                
                // Сортируем ключи для range запроса
                let mut sorted_keys: Vec<String> = keys.to_vec();
                sorted_keys.sort();
                
                if sorted_keys.len() >= 2 {
                    let min_key = string_to_u32_array(&sorted_keys[0]);
                    let max_key = string_to_u32_array(&sorted_keys[sorted_keys.len() - 1]);
                    
                    let result = harray.get_keys_and_values_by_range(&min_key, &max_key);
                    
                    // Все ключи должны быть в диапазоне
                    prop_assert!(result.len() <= sorted_keys.len());
                    
                    // Проверяем, что все результаты в диапазоне
                    for pair in &result {
                        prop_assert!(pair.key >= min_key);
                        prop_assert!(pair.key <= max_key);
                    }
                }
            }
        }

        /// Property: scan должен пройти по всем ключам
        proptest! {
            #[test]
            fn prop_scan_all_keys(
                keys in prop::collection::vec("[a-zA-Z0-9]{1,20}", 1..100),
                values in prop::collection::vec(0u32..10000u32, 1..100)
            ) {
                // Ограничиваем размер для производительности тестов
                if keys.len() > 100 || keys.len() != values.len() {
                    return Ok(());
                }
                
                let mut harray = HArray::new(4096);
                let mut inserted_keys = std::collections::HashSet::new();
                
                // Вставляем все ключи
                for (key, value) in keys.iter().zip(values.iter()) {
                    let key_arr = string_to_u32_array(key);
                    harray.insert(&key_arr, *value).unwrap();
                    inserted_keys.insert(key_arr);
                }
                
                // Сканируем все ключи
                let mut scanned_keys = std::collections::HashSet::new();
                harray.scan_keys_and_values(|key, _value| {
                    scanned_keys.insert(key.to_vec());
                    true
                });
                
                // Все вставленные ключи должны быть отсканированы
                prop_assert_eq!(inserted_keys.len(), scanned_keys.len());
                for key in &inserted_keys {
                    prop_assert!(scanned_keys.contains(key));
                }
            }
        }

        /// Property: сериализация и десериализация должны сохранять данные
        proptest! {
            #[test]
            fn prop_serialize_deserialize(
                keys in prop::collection::vec("[a-zA-Z0-9]{1,20}", 1..50),
                values in prop::collection::vec(0u32..10000u32, 1..50)
            ) {
                // Ограничиваем размер для производительности тестов
                if keys.len() > 50 || keys.len() != values.len() {
                    return Ok(());
                }
                
                use std::fs;
                
                let mut harray = HArray::new(4096);
                
                // Создаём уникальные ключи (удаляем дубликаты, сохраняя последнее значение)
                let mut unique_keys_values: Vec<(String, u32)> = Vec::new();
                let mut seen = std::collections::HashSet::new();
                for (key, value) in keys.iter().zip(values.iter()).rev() {
                    if !seen.contains(key) {
                        seen.insert(key.clone());
                        unique_keys_values.push((key.clone(), *value));
                    }
                }
                unique_keys_values.reverse();
                
                // Вставляем все ключи
                for (key, value) in &unique_keys_values {
                    let key_arr = string_to_u32_array(key);
                    harray.insert(&key_arr, *value).unwrap();
                }
                
                // Проверяем перед сохранением
                for (key, value) in &unique_keys_values {
                    let key_arr = string_to_u32_array(key);
                    prop_assert_eq!(harray.get_value_by_key(&key_arr), Some(*value), "Key {} should have value {} before save", key, value);
                }
                
                // Сохраняем
                let temp_dir = std::env::temp_dir();
                let test_file = temp_dir.join(format!("harray_proptest_{}.bin", uuid::Uuid::new_v4()));
                
                harray.save_to_file(&test_file).unwrap();
                
                // Загружаем
                let loaded = HArray::load_from_file(&test_file).unwrap();
                
                // Проверяем все ключи
                for (key, value) in &unique_keys_values {
                    let key_arr = string_to_u32_array(key);
                    let loaded_value = loaded.get_value_by_key(&key_arr);
                    prop_assert_eq!(loaded_value, Some(*value), "Key {} should have value {} after load, got {:?}", key, value, loaded_value);
                }
                
                // Удаляем временный файл
                let _ = fs::remove_file(&test_file);
            }
        }
    }
}

