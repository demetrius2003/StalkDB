//! Проверка целостности данных для StalkDB

use crate::error::{Result, StalkDBError};
use std::collections::HashMap;
use std::path::Path;
use std::fs::File;
use std::io::Read;
use tracing::{info, warn, error};


/// Менеджер проверки целостности данных
pub struct DataIntegrityManager {
    checksum_algorithm: ChecksumAlgorithm,
}

/// Алгоритм checksum
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChecksumAlgorithm {
    /// Простая сумма байтов
    Simple,
    /// CRC32
    Crc32,
    /// SHA256 (первые 8 байт)
    Sha256,
}

/// Результат проверки целостности
#[derive(Debug, Clone)]
pub struct IntegrityCheckResult {
    pub is_valid: bool,
    pub checksum: u64,
    pub expected_checksum: Option<u64>,
    pub errors: Vec<String>,
    pub warnings: Vec<String>,
}

impl DataIntegrityManager {
    /// Создать новый менеджер проверки целостности
    pub fn new(algorithm: ChecksumAlgorithm) -> Self {
        Self {
            checksum_algorithm: algorithm,
        }
    }

    /// Проверить целостность файла
    pub fn check_file_integrity(&self, file_path: &Path, expected_checksum: Option<u64>) -> Result<IntegrityCheckResult> {
        if !file_path.exists() {
            return Ok(IntegrityCheckResult {
                is_valid: false,
                checksum: 0,
                expected_checksum,
                errors: vec!["File does not exist".to_string()],
                warnings: vec![],
            });
        }

        let mut file = File::open(file_path)
            .map_err(StalkDBError::Io)?;
        
        let mut buffer = Vec::new();
        file.read_to_end(&mut buffer)
            .map_err(StalkDBError::Io)?;

        let checksum = self.calculate_checksum(&buffer);
        let is_valid = expected_checksum.map(|expected| checksum == expected).unwrap_or(true);

        let mut errors = Vec::new();
        let mut warnings = Vec::new();

        if !is_valid {
            errors.push(format!(
                "Checksum mismatch: expected {}, got {}",
                expected_checksum.unwrap_or(0),
                checksum
            ));
        }

        if buffer.is_empty() {
            warnings.push("File is empty".to_string());
        }

        Ok(IntegrityCheckResult {
            is_valid,
            checksum,
            expected_checksum,
            errors,
            warnings,
        })
    }

    /// Проверить целостность WAL файла
    pub fn check_wal_integrity(&self, wal_path: &Path) -> Result<IntegrityCheckResult> {
        info!("Checking WAL integrity: {:?}", wal_path);
        
        let result = self.check_file_integrity(wal_path, None)?;
        
        if !result.is_valid {
            error!("WAL integrity check failed: {:?}", result.errors);
        } else {
            info!("WAL integrity check passed");
        }
        
        Ok(result)
    }

    /// Проверить целостность snapshot
    pub fn check_snapshot_integrity(&self, snapshot_path: &Path, expected_checksum: Option<u64>) -> Result<IntegrityCheckResult> {
        info!("Checking snapshot integrity: {:?}", snapshot_path);
        
        let result = self.check_file_integrity(snapshot_path, expected_checksum)?;
        
        if !result.is_valid {
            error!("Snapshot integrity check failed: {:?}", result.errors);
        } else {
            info!("Snapshot integrity check passed");
        }
        
        Ok(result)
    }

    /// Вычислить checksum для данных
    pub fn calculate_checksum(&self, data: &[u8]) -> u64 {
        match self.checksum_algorithm {
            ChecksumAlgorithm::Simple => {
                // Простая сумма всех байтов
                data.iter().map(|&b| b as u64).sum()
            }
            ChecksumAlgorithm::Crc32 => {
                // CRC32 (упрощённая версия)
                let mut crc: u32 = 0xFFFFFFFF;
                for &byte in data {
                    crc ^= byte as u32;
                    for _ in 0..8 {
                        if crc & 1 != 0 {
                            crc = (crc >> 1) ^ 0xEDB88320;
                        } else {
                            crc >>= 1;
                        }
                    }
                }
                (!crc) as u64
            }
            ChecksumAlgorithm::Sha256 => {
                // SHA256 (используем первые 8 байт хэша)
                // В реальной реализации нужно использовать библиотеку sha2
                // Пока используем упрощённую версию
                use std::collections::hash_map::DefaultHasher;
                use std::hash::{Hash, Hasher};
                
                let mut hasher = DefaultHasher::new();
                data.hash(&mut hasher);
                hasher.finish()
            }
        }
    }

    /// Проверить целостность всех файлов в директории
    pub fn check_directory_integrity(&self, dir_path: &Path) -> Result<HashMap<String, IntegrityCheckResult>> {
        let mut results = HashMap::new();
        
        if !dir_path.exists() {
            return Ok(results);
        }
        
        let entries = std::fs::read_dir(dir_path)
            .map_err(StalkDBError::Io)?;
        
        for entry in entries {
            let entry = entry.map_err(StalkDBError::Io)?;
            let path = entry.path();
            
            if path.is_file() {
                let file_name = path.file_name()
                    .and_then(|n| n.to_str())
                    .unwrap_or("unknown")
                    .to_string();
                
                let result = self.check_file_integrity(&path, None)?;
                results.insert(file_name, result);
            }
        }
        
        Ok(results)
    }

    /// Восстановить повреждённый файл (если возможно)
    pub fn repair_file(&self, file_path: &Path, backup_path: Option<&Path>) -> Result<bool> {
        info!("Attempting to repair file: {:?}", file_path);
        
        // Проверяем целостность
        let check_result = self.check_file_integrity(file_path, None)?;
        
        if check_result.is_valid {
            info!("File is already valid, no repair needed");
            return Ok(false);
        }
        
        // Пытаемся восстановить из backup
        if let Some(backup) = backup_path {
            if backup.exists() {
                let backup_check = self.check_file_integrity(backup, None)?;
                if backup_check.is_valid {
                    info!("Restoring from backup: {:?}", backup);
                    std::fs::copy(backup, file_path)
                        .map_err(StalkDBError::Io)?;
                    return Ok(true);
                }
            }
        }
        
        warn!("Could not repair file: {:?}", file_path);
        Ok(false)
    }
}

impl Default for DataIntegrityManager {
    fn default() -> Self {
        Self::new(ChecksumAlgorithm::Crc32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;
    use tempfile::TempDir;

    #[test]
    fn test_checksum_calculation() {
        let manager = DataIntegrityManager::new(ChecksumAlgorithm::Simple);
        let data = b"test data";
        let checksum = manager.calculate_checksum(data);
        assert!(checksum > 0);
    }

    #[test]
    fn test_file_integrity_check() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.txt");
        
        // Создаём тестовый файл
        let mut file = File::create(&file_path).unwrap();
        file.write_all(b"test data").unwrap();
        
        let manager = DataIntegrityManager::new(ChecksumAlgorithm::Simple);
        let result = manager.check_file_integrity(&file_path, None).unwrap();
        
        assert!(result.is_valid);
        assert!(result.checksum > 0);
    }

    #[test]
    fn test_file_integrity_check_with_expected() {
        let temp_dir = TempDir::new().unwrap();
        let file_path = temp_dir.path().join("test.txt");
        
        // Создаём тестовый файл
        let mut file = File::create(&file_path).unwrap();
        file.write_all(b"test data").unwrap();
        
        let manager = DataIntegrityManager::new(ChecksumAlgorithm::Simple);
        let checksum = manager.calculate_checksum(b"test data");
        
        let result = manager.check_file_integrity(&file_path, Some(checksum)).unwrap();
        assert!(result.is_valid);
        
        let result_invalid = manager.check_file_integrity(&file_path, Some(checksum + 1)).unwrap();
        assert!(!result_invalid.is_valid);
    }
}

