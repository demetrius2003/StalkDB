//! Конфигурация StalkDB

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Arc;

/// Конфигурация базы данных
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DatabaseConfig {
    /// Путь к директории данных
    pub data_dir: PathBuf,

    /// Максимальный размер WAL файла (в байтах)
    pub max_wal_size: u64,

    /// Интервал создания checkpoint (в секундах)
    pub checkpoint_interval: u64,

    /// Максимальное количество соединений
    pub max_connections: u32,

    /// Включить логирование
    pub enable_logging: bool,

    /// Уровень логирования
    pub log_level: String,

    /// Конфигурация storage
    pub storage: StorageConfig,

    /// Конфигурация транзакций
    pub transactions: TransactionConfig,

    /// Конфигурация безопасности
    pub security: SecurityConfig,

    /// Конфигурация сети
    pub network: NetworkConfig,
}

/// Конфигурация storage
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StorageConfig {
    pub wal_enabled: bool,
    pub wal_path: PathBuf,
    pub snapshot_enabled: bool,
    pub snapshot_path: PathBuf,
    pub max_snapshots: usize,
}

/// Конфигурация транзакций
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TransactionConfig {
    pub default_isolation: String, // "read_committed", "repeatable_read", etc.
    pub max_transactions: usize,
    pub mvcc_enabled: bool,
}

/// Конфигурация безопасности
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SecurityConfig {
    pub auth_enabled: bool,
    pub jwt_secret: String,
    pub jwt_expiration_seconds: i64,
    pub encryption_enabled: bool,
    pub encryption_key: Option<String>,
}

/// Конфигурация сети
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NetworkConfig {
    pub rest_enabled: bool,
    pub rest_host: String,
    pub rest_port: u16,
    pub grpc_enabled: bool,
    pub grpc_host: String,
    pub grpc_port: u16,
    /// TLS конфигурация
    pub tls: Option<TlsConfig>,
}

/// Конфигурация TLS
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TlsConfig {
    /// Включить TLS
    pub enabled: bool,
    /// Путь к файлу сертификата (PEM формат)
    pub cert_file: Option<PathBuf>,
    /// Путь к файлу приватного ключа (PEM формат)
    pub key_file: Option<PathBuf>,
    /// Путь к файлу цепочки сертификатов (опционально)
    pub chain_file: Option<PathBuf>,
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            data_dir: PathBuf::from("./data"),
            max_wal_size: 100 * 1024 * 1024, // 100 MB
            checkpoint_interval: 300,        // 5 минут
            max_connections: 100,
            enable_logging: true,
            log_level: "info".to_string(),
            storage: StorageConfig::default(),
            transactions: TransactionConfig::default(),
            security: SecurityConfig::default(),
            network: NetworkConfig::default(),
        }
    }
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            wal_enabled: true,
            wal_path: PathBuf::from("./data/wal"),
            snapshot_enabled: true,
            snapshot_path: PathBuf::from("./data/snapshots"),
            max_snapshots: 10,
        }
    }
}

impl Default for TransactionConfig {
    fn default() -> Self {
        Self {
            default_isolation: "read_committed".to_string(),
            max_transactions: 1000,
            mvcc_enabled: true,
        }
    }
}

impl Default for SecurityConfig {
    fn default() -> Self {
        Self {
            auth_enabled: true,
            jwt_secret: "change-this-secret-in-production".to_string(),
            jwt_expiration_seconds: 3600, // 1 час
            encryption_enabled: false,
            encryption_key: None,
        }
    }
}

impl Default for NetworkConfig {
    fn default() -> Self {
        Self {
            rest_enabled: true,
            rest_host: "127.0.0.1".to_string(),
            rest_port: 8080,
            grpc_enabled: true,
            grpc_host: "127.0.0.1".to_string(),
            grpc_port: 9090,
            tls: None, // TLS выключен по умолчанию
        }
    }
}

/// Ошибки загрузки конфигурации
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    #[error("IO error: {0}")]
    Io(#[from] std::io::Error),
    #[error("TOML parse error: {0}")]
    Toml(#[from] toml::de::Error),
    #[error("YAML parse error: {0}")]
    Yaml(#[from] serde_yaml::Error),
    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("Config error: {0}")]
    Config(#[from] config::ConfigError),
    #[error("Validation error: {0}")]
    Validation(String),
}

/// Загрузить конфигурацию из файла
pub fn load_from_file<P: AsRef<std::path::Path>>(path: P) -> Result<DatabaseConfig, ConfigError> {
    let path = path.as_ref();
    let content = std::fs::read_to_string(path)?;
    
    let config = match path.extension().and_then(|s| s.to_str()) {
        Some("toml") => {
            toml::from_str(&content)?
        }
        Some("yaml") | Some("yml") => {
            serde_yaml::from_str(&content)?
        }
        Some("json") => {
            serde_json::from_str(&content)?
        }
        _ => {
            // Пробуем определить формат по содержимому
            if content.trim_start().starts_with('{') {
                serde_json::from_str(&content)?
            } else if content.trim_start().starts_with("---") || content.contains(':') {
                serde_yaml::from_str(&content)?
            } else {
                toml::from_str(&content)?
            }
        }
    };
    
    validate_config(&config)?;
    Ok(config)
}

/// Загрузить конфигурацию с поддержкой переменных окружения
pub fn load_with_env() -> Result<DatabaseConfig, ConfigError> {
    use std::env;
    
    // Начинаем с дефолтной конфигурации
    let mut config = DatabaseConfig::default();
    
    // Загружаем из файла, если указан путь
    if let Ok(config_path) = env::var("STALKDB_CONFIG") {
        config = load_from_file(&config_path)?;
    } else {
        // Пробуем стандартные пути
        let default_paths = [
            "./stalkdb.toml",
            "./stalkdb.yaml",
            "./stalkdb.yml",
            "./stalkdb.json",
            "./config/stalkdb.toml",
            "./config/stalkdb.yaml",
        ];
        
        for path in &default_paths {
            if std::path::Path::new(path).exists() {
                config = load_from_file(path)?;
                break;
            }
        }
    }
    
    // Переопределяем значения из переменных окружения
    apply_env_overrides(&mut config);
    
    validate_config(&config)?;
    Ok(config)
}

/// Применить переопределения из переменных окружения
fn apply_env_overrides(config: &mut DatabaseConfig) {
    use std::env;
    
    // Общие настройки
    if let Ok(val) = env::var("STALKDB_DATA_DIR") {
        config.data_dir = PathBuf::from(val);
    }
    if let Ok(val) = env::var("STALKDB_MAX_WAL_SIZE") {
        if let Ok(size) = val.parse::<u64>() {
            config.max_wal_size = size;
        }
    }
    if let Ok(val) = env::var("STALKDB_CHECKPOINT_INTERVAL") {
        if let Ok(interval) = val.parse::<u64>() {
            config.checkpoint_interval = interval;
        }
    }
    if let Ok(val) = env::var("STALKDB_MAX_CONNECTIONS") {
        if let Ok(max) = val.parse::<u32>() {
            config.max_connections = max;
        }
    }
    if let Ok(val) = env::var("STALKDB_LOG_LEVEL") {
        config.log_level = val;
    }
    if let Ok(val) = env::var("STALKDB_ENABLE_LOGGING") {
        config.enable_logging = val.parse().unwrap_or(true);
    }
    
    // Storage
    if let Ok(val) = env::var("STALKDB_WAL_ENABLED") {
        config.storage.wal_enabled = val.parse().unwrap_or(true);
    }
    if let Ok(val) = env::var("STALKDB_WAL_PATH") {
        config.storage.wal_path = PathBuf::from(val);
    }
    if let Ok(val) = env::var("STALKDB_SNAPSHOT_ENABLED") {
        config.storage.snapshot_enabled = val.parse().unwrap_or(true);
    }
    if let Ok(val) = env::var("STALKDB_SNAPSHOT_PATH") {
        config.storage.snapshot_path = PathBuf::from(val);
    }
    if let Ok(val) = env::var("STALKDB_MAX_SNAPSHOTS") {
        if let Ok(max) = val.parse::<usize>() {
            config.storage.max_snapshots = max;
        }
    }
    
    // Transactions
    if let Ok(val) = env::var("STALKDB_DEFAULT_ISOLATION") {
        config.transactions.default_isolation = val;
    }
    if let Ok(val) = env::var("STALKDB_MAX_TRANSACTIONS") {
        if let Ok(max) = val.parse::<usize>() {
            config.transactions.max_transactions = max;
        }
    }
    if let Ok(val) = env::var("STALKDB_MVCC_ENABLED") {
        config.transactions.mvcc_enabled = val.parse().unwrap_or(true);
    }
    
    // Security
    if let Ok(val) = env::var("STALKDB_AUTH_ENABLED") {
        config.security.auth_enabled = val.parse().unwrap_or(true);
    }
    if let Ok(val) = env::var("STALKDB_JWT_SECRET") {
        config.security.jwt_secret = val;
    }
    if let Ok(val) = env::var("STALKDB_JWT_EXPIRATION") {
        if let Ok(exp) = val.parse::<i64>() {
            config.security.jwt_expiration_seconds = exp;
        }
    }
    if let Ok(val) = env::var("STALKDB_ENCRYPTION_ENABLED") {
        config.security.encryption_enabled = val.parse().unwrap_or(false);
    }
    if let Ok(val) = env::var("STALKDB_ENCRYPTION_KEY") {
        config.security.encryption_key = Some(val);
    }
    
    // Network
    if let Ok(val) = env::var("STALKDB_REST_ENABLED") {
        config.network.rest_enabled = val.parse().unwrap_or(true);
    }
    if let Ok(val) = env::var("STALKDB_REST_HOST") {
        config.network.rest_host = val;
    }
    if let Ok(val) = env::var("STALKDB_REST_PORT") {
        if let Ok(port) = val.parse::<u16>() {
            config.network.rest_port = port;
        }
    }
    if let Ok(val) = env::var("STALKDB_GRPC_ENABLED") {
        config.network.grpc_enabled = val.parse().unwrap_or(true);
    }
    if let Ok(val) = env::var("STALKDB_GRPC_HOST") {
        config.network.grpc_host = val;
    }
    if let Ok(val) = env::var("STALKDB_GRPC_PORT") {
        if let Ok(port) = val.parse::<u16>() {
            config.network.grpc_port = port;
        }
    }

    // TLS (REST) — env overrides file config
    let tls_env_set = env::var("STALKDB_TLS_ENABLED").is_ok()
        || env::var("STALKDB_TLS_CERT_FILE").is_ok()
        || env::var("STALKDB_TLS_KEY_FILE").is_ok()
        || env::var("STALKDB_TLS_CHAIN_FILE").is_ok();

    if tls_env_set && config.network.tls.is_none() {
        config.network.tls = Some(TlsConfig::default());
    }

    if let Some(tls) = config.network.tls.as_mut() {
        if let Ok(val) = env::var("STALKDB_TLS_ENABLED") {
            tls.enabled = val.parse().unwrap_or(false);
        }
        if let Ok(val) = env::var("STALKDB_TLS_CERT_FILE") {
            tls.cert_file = Some(PathBuf::from(val));
        }
        if let Ok(val) = env::var("STALKDB_TLS_KEY_FILE") {
            tls.key_file = Some(PathBuf::from(val));
        }
        if let Ok(val) = env::var("STALKDB_TLS_CHAIN_FILE") {
            tls.chain_file = Some(PathBuf::from(val));
        }
    }
}

/// Валидация конфигурации
pub fn validate_config(config: &DatabaseConfig) -> Result<(), ConfigError> {
    // Проверка обязательных полей
    if config.max_connections == 0 {
        return Err(ConfigError::Validation("max_connections must be greater than 0".to_string()));
    }
    
    if config.max_wal_size == 0 {
        return Err(ConfigError::Validation("max_wal_size must be greater than 0".to_string()));
    }
    
    if config.checkpoint_interval == 0 {
        return Err(ConfigError::Validation("checkpoint_interval must be greater than 0".to_string()));
    }
    
    // Проверка изоляции транзакций
    let valid_isolation = ["read_uncommitted", "read_committed", "repeatable_read", "serializable"];
    if !valid_isolation.contains(&config.transactions.default_isolation.as_str()) {
        return Err(ConfigError::Validation(format!(
            "Invalid isolation level: {}. Must be one of: {:?}",
            config.transactions.default_isolation, valid_isolation
        )));
    }
    
    // Проверка уровней логирования
    let valid_log_levels = ["trace", "debug", "info", "warn", "error"];
    if !valid_log_levels.contains(&config.log_level.to_lowercase().as_str()) {
        return Err(ConfigError::Validation(format!(
            "Invalid log level: {}. Must be one of: {:?}",
            config.log_level, valid_log_levels
        )));
    }
    
    // Проверка портов
    if config.network.rest_port == 0 {
        return Err(ConfigError::Validation("rest_port must be greater than 0".to_string()));
    }
    
    if config.network.grpc_port == 0 {
        return Err(ConfigError::Validation("grpc_port must be greater than 0".to_string()));
    }
    
    // Проверка безопасности
    if config.security.auth_enabled && config.security.jwt_secret.is_empty() {
        return Err(ConfigError::Validation("jwt_secret must be set when auth is enabled".to_string()));
    }
    
    if config.security.encryption_enabled && config.security.encryption_key.is_none() {
        return Err(ConfigError::Validation("encryption_key must be set when encryption is enabled".to_string()));
    }

    if let Some(tls) = &config.network.tls {
        if tls.enabled {
            let cert_file = tls.cert_file.as_ref().ok_or_else(|| {
                ConfigError::Validation(
                    "network.tls.cert_file must be set when TLS is enabled".to_string(),
                )
            })?;
            let key_file = tls.key_file.as_ref().ok_or_else(|| {
                ConfigError::Validation(
                    "network.tls.key_file must be set when TLS is enabled".to_string(),
                )
            })?;
            if !cert_file.exists() {
                return Err(ConfigError::Validation(format!(
                    "TLS certificate file not found: {}",
                    cert_file.display()
                )));
            }
            if !key_file.exists() {
                return Err(ConfigError::Validation(format!(
                    "TLS private key file not found: {}",
                    key_file.display()
                )));
            }
            if let Some(chain_file) = &tls.chain_file {
                if !chain_file.exists() {
                    return Err(ConfigError::Validation(format!(
                        "TLS certificate chain file not found: {}",
                        chain_file.display()
                    )));
                }
            }
        }
    }
    
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    
    #[test]
    fn test_load_from_toml() {
        let toml_content = r#"
data_dir = "./test_data"
max_wal_size = 50000000
checkpoint_interval = 600
max_connections = 200
enable_logging = true
log_level = "debug"

[storage]
wal_enabled = true
wal_path = "./test_data/wal"
snapshot_enabled = true
snapshot_path = "./test_data/snapshots"
max_snapshots = 5

[transactions]
default_isolation = "repeatable_read"
max_transactions = 2000
mvcc_enabled = true

[security]
auth_enabled = false
jwt_secret = "test-secret"
jwt_expiration_seconds = 7200
encryption_enabled = false

[network]
rest_enabled = true
rest_host = "0.0.0.0"
rest_port = 8081
grpc_enabled = true
grpc_host = "0.0.0.0"
grpc_port = 9091
"#;
        
        let temp_file = std::env::temp_dir().join("test_config.toml");
        fs::write(&temp_file, toml_content).unwrap();
        
        let config = load_from_file(&temp_file).unwrap();
        assert_eq!(config.max_connections, 200);
        assert_eq!(config.log_level, "debug");
        assert_eq!(config.network.rest_port, 8081);
        
        fs::remove_file(&temp_file).ok();
    }
    
    #[test]
    fn test_load_from_json() {
        let json_content = r#"{
  "data_dir": "./test_data",
  "max_wal_size": 50000000,
  "checkpoint_interval": 600,
  "max_connections": 200,
  "enable_logging": true,
  "log_level": "info",
  "storage": {
    "wal_enabled": true,
    "wal_path": "./test_data/wal",
    "snapshot_enabled": true,
    "snapshot_path": "./test_data/snapshots",
    "max_snapshots": 5
  },
  "transactions": {
    "default_isolation": "read_committed",
    "max_transactions": 1000,
    "mvcc_enabled": true
  },
  "security": {
    "auth_enabled": false,
    "jwt_secret": "test-secret",
    "jwt_expiration_seconds": 3600,
    "encryption_enabled": false,
    "encryption_key": null
  },
  "network": {
    "rest_enabled": true,
    "rest_host": "127.0.0.1",
    "rest_port": 8080,
    "grpc_enabled": true,
    "grpc_host": "127.0.0.1",
    "grpc_port": 9090
  }
}"#;
        
        let temp_file = std::env::temp_dir().join("test_config.json");
        fs::write(&temp_file, json_content).unwrap();
        
        let config = load_from_file(&temp_file).unwrap();
        assert_eq!(config.max_connections, 200);
        assert_eq!(config.log_level, "info");
        
        fs::remove_file(&temp_file).ok();
    }
    
    #[test]
    fn test_validate_config() {
        let mut config = DatabaseConfig::default();
        assert!(validate_config(&config).is_ok());
        
        // Невалидный уровень изоляции
        config.transactions.default_isolation = "invalid".to_string();
        assert!(validate_config(&config).is_err());
        
        // Невалидный уровень логирования
        config.transactions.default_isolation = "read_committed".to_string();
        config.log_level = "invalid".to_string();
        assert!(validate_config(&config).is_err());
        
        // Нулевой порт
        config.log_level = "info".to_string();
        config.network.rest_port = 0;
        assert!(validate_config(&config).is_err());
    }
    
    #[test]
    fn test_env_overrides() {
        use std::env;
        
        env::set_var("STALKDB_LOG_LEVEL", "debug");
        env::set_var("STALKDB_REST_PORT", "8888");
        env::set_var("STALKDB_MAX_CONNECTIONS", "500");
        
        let mut config = DatabaseConfig::default();
        apply_env_overrides(&mut config);
        
        assert_eq!(config.log_level, "debug");
        assert_eq!(config.network.rest_port, 8888);
        assert_eq!(config.max_connections, 500);
        
        env::remove_var("STALKDB_LOG_LEVEL");
        env::remove_var("STALKDB_REST_PORT");
        env::remove_var("STALKDB_MAX_CONNECTIONS");
    }

    #[test]
    fn test_validate_tls_requires_cert_and_key_paths() {
        let mut config = DatabaseConfig::default();
        config.network.tls = Some(TlsConfig {
            enabled: true,
            cert_file: None,
            key_file: None,
            chain_file: None,
        });
        assert!(validate_config(&config).is_err());

        let dir = std::env::temp_dir().join("stalkdb_tls_validate_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cert = dir.join("server.crt");
        let key = dir.join("server.key");
        std::fs::write(&cert, b"dummy").unwrap();
        std::fs::write(&key, b"dummy").unwrap();

        config.network.tls = Some(TlsConfig {
            enabled: true,
            cert_file: Some(cert),
            key_file: Some(key),
            chain_file: None,
        });
        assert!(validate_config(&config).is_ok());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_tls_env_overrides() {
        use std::env;

        let dir = std::env::temp_dir().join("stalkdb_tls_env_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let cert = dir.join("cert.pem");
        let key = dir.join("key.pem");
        std::fs::write(&cert, b"cert").unwrap();
        std::fs::write(&key, b"key").unwrap();

        env::set_var("STALKDB_TLS_ENABLED", "true");
        env::set_var("STALKDB_TLS_CERT_FILE", cert.to_string_lossy().to_string());
        env::set_var("STALKDB_TLS_KEY_FILE", key.to_string_lossy().to_string());

        let mut config = DatabaseConfig::default();
        apply_env_overrides(&mut config);
        assert!(config.network.tls.as_ref().unwrap().enabled);
        assert!(validate_config(&config).is_ok());

        env::remove_var("STALKDB_TLS_ENABLED");
        env::remove_var("STALKDB_TLS_CERT_FILE");
        env::remove_var("STALKDB_TLS_KEY_FILE");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Менеджер конфигурации с поддержкой hot reload
pub struct ConfigManager {
    config: Arc<tokio::sync::RwLock<DatabaseConfig>>,
    config_path: PathBuf,
    reload_handle: Option<tokio::task::JoinHandle<()>>,
}

impl ConfigManager {
    /// Создать новый менеджер конфигурации
    pub fn new(config_path: PathBuf) -> Result<Self, ConfigError> {
        let config = load_from_file(&config_path)?;
        let config = Arc::new(tokio::sync::RwLock::new(config));
        
        Ok(Self {
            config,
            config_path,
            reload_handle: None,
        })
    }

    /// Загрузить конфигурацию из файла или переменных окружения
    pub fn from_env() -> Result<Self, ConfigError> {
        use std::env;
        
        let config_path = if let Ok(path) = env::var("STALKDB_CONFIG") {
            PathBuf::from(path)
        } else {
            // Пробуем стандартные пути
            let default_paths = [
                PathBuf::from("./stalkdb.toml"),
                PathBuf::from("./stalkdb.yaml"),
                PathBuf::from("./stalkdb.yml"),
                PathBuf::from("./stalkdb.json"),
                PathBuf::from("./config/stalkdb.toml"),
                PathBuf::from("./config/stalkdb.yaml"),
            ];
            
            default_paths.iter()
                .find(|p| p.exists())
                .cloned()
                .unwrap_or_else(|| PathBuf::from("./stalkdb.toml"))
        };
        
        let config = if config_path.exists() {
            load_with_env()?
        } else {
            DatabaseConfig::default()
        };
        
        let config = Arc::new(tokio::sync::RwLock::new(config));
        
        Ok(Self {
            config,
            config_path,
            reload_handle: None,
        })
    }

    /// Получить текущую конфигурацию
    pub async fn get_config(&self) -> DatabaseConfig {
        self.config.read().await.clone()
    }

    /// Обновить конфигурацию
    pub async fn reload(&self) -> Result<(), ConfigError> {
        let new_config = if self.config_path.exists() {
            load_from_file(&self.config_path)?
        } else {
            load_with_env()?
        };
        
        *self.config.write().await = new_config;
        Ok(())
    }

    /// Запустить автоматический hot reload
    pub fn start_hot_reload(&mut self) -> Result<(), ConfigError> {
        use notify::{Watcher, RecommendedWatcher, RecursiveMode, Event, EventKind};
        use tokio::sync::mpsc;
        
        if self.reload_handle.is_some() {
            return Ok(()); // Уже запущен
        }
        
        let config = Arc::clone(&self.config);
        let config_path = self.config_path.clone();
        
        let (tx, mut rx) = mpsc::channel(100);
        
        // Создаём watcher для отслеживания изменений файла
        let mut watcher: RecommendedWatcher = Watcher::new(
            move |result: Result<Event, notify::Error>| {
                if let Ok(event) = result {
                    if matches!(event.kind, EventKind::Modify(_)) {
                        let _ = tx.try_send(event);
                    }
                }
            },
            notify::Config::default()
        ).map_err(|e| ConfigError::Io(std::io::Error::other(format!("Failed to create file watcher: {}", e)
        )))?;
        
        // Начинаем отслеживать файл конфигурации
        watcher.watch(&config_path, RecursiveMode::NonRecursive)
            .map_err(|e| ConfigError::Io(std::io::Error::other(format!("Failed to watch config file: {}", e)
            )))?;
        
        // Запускаем задачу для обработки изменений
        let handle = tokio::spawn(async move {
            let _watcher = watcher; // Держим watcher в scope
            let mut debounce_timer = tokio::time::Instant::now();
            const DEBOUNCE_DURATION: std::time::Duration = std::time::Duration::from_millis(500);
            
            loop {
                tokio::select! {
                    _ = tokio::time::sleep(std::time::Duration::from_secs(1)) => {
                        // Проверяем изменения каждую секунду
                    }
                    Some(_event) = rx.recv() => {
                        // Дебаунсим изменения файла
                        if debounce_timer.elapsed() > DEBOUNCE_DURATION {
                            debounce_timer = tokio::time::Instant::now();
                            
                            // Даём файлу время на запись
                            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
                            
                            // Перезагружаем конфигурацию
                            match load_from_file(&config_path) {
                                Ok(new_config) => {
                                    match validate_config(&new_config) {
                                        Ok(_) => {
                                            *config.write().await = new_config;
                                            tracing::info!("Configuration reloaded from {}", config_path.display());
                                        }
                                        Err(e) => {
                                            tracing::warn!("Failed to reload config: invalid configuration: {}", e);
                                        }
                                    }
                                }
                                Err(e) => {
                                    tracing::warn!("Failed to reload config: {}", e);
                                }
                            }
                        }
                    }
                }
            }
        });
        
        self.reload_handle = Some(handle);
        Ok(())
    }

    /// Остановить hot reload
    pub fn stop_hot_reload(&mut self) {
        if let Some(handle) = self.reload_handle.take() {
            handle.abort();
        }
    }
}

impl Drop for ConfigManager {
    fn drop(&mut self) {
        self.stop_hot_reload();
    }
}

#[cfg(test)]
mod config_manager_tests {
    use super::*;
    use std::fs;
    
    #[tokio::test]
    async fn test_config_manager_reload() {
        let temp_file = std::env::temp_dir().join("test_hot_reload.toml");
        
        let initial_config = r#"
data_dir = "./test_data"
max_wal_size = 50000000
checkpoint_interval = 600
max_connections = 200
enable_logging = true
log_level = "info"

[storage]
wal_enabled = true
wal_path = "./test_data/wal"
snapshot_enabled = true
snapshot_path = "./test_data/snapshots"
max_snapshots = 5

[transactions]
default_isolation = "read_committed"
max_transactions = 1000
mvcc_enabled = true

[security]
auth_enabled = false
jwt_secret = "test-secret"
jwt_expiration_seconds = 3600
encryption_enabled = false

[network]
rest_enabled = true
rest_host = "127.0.0.1"
rest_port = 8080
grpc_enabled = true
grpc_host = "127.0.0.1"
grpc_port = 9090
"#;
        
        fs::write(&temp_file, initial_config).unwrap();
        
        let manager = ConfigManager::new(temp_file.clone()).unwrap();
        let config1 = manager.get_config().await;
        assert_eq!(config1.max_connections, 200);
        
        // Изменяем конфигурацию
        let updated_config = initial_config.replace("max_connections = 200", "max_connections = 300");
        fs::write(&temp_file, updated_config).unwrap();
        
        // Перезагружаем вручную
        manager.reload().await.unwrap();
        let config2 = manager.get_config().await;
        assert_eq!(config2.max_connections, 300);
        
        fs::remove_file(&temp_file).ok();
    }
}

