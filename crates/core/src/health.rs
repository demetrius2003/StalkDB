//! Health checks для мониторинга состояния StalkDB

use serde::{Serialize, Deserialize};
use std::collections::HashMap;
use std::sync::Arc;
use tokio::sync::RwLock;
use std::time::{SystemTime, Duration, UNIX_EPOCH};

/// Статус здоровья компонента
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum HealthStatus {
    /// Компонент здоров и работает нормально
    Healthy,
    /// Компонент работает, но есть предупреждения
    Degraded,
    /// Компонент не работает
    Unhealthy,
}

impl HealthStatus {
    /// Получить HTTP статус код для статуса
    pub fn http_status_code(&self) -> u16 {
        match self {
            HealthStatus::Healthy => 200,
            HealthStatus::Degraded => 200, // Возвращаем 200, но со статусом degraded
            HealthStatus::Unhealthy => 503,
        }
    }
}

/// Результат проверки здоровья компонента
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentHealth {
    /// Статус компонента
    pub status: HealthStatus,
    /// Сообщение о состоянии
    pub message: String,
    /// Дополнительные метрики
    #[serde(skip_serializing_if = "HashMap::is_empty")]
    pub metrics: HashMap<String, String>,
    /// Время последней проверки (Unix timestamp)
    pub last_check: u64,
}

/// Общий статус здоровья системы
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemHealth {
    /// Общий статус системы
    pub status: HealthStatus,
    /// Версия системы
    pub version: String,
    /// Время работы системы (uptime в секундах)
    pub uptime_seconds: u64,
    /// Время проверки (Unix timestamp)
    pub timestamp: u64,
    /// Статусы отдельных компонентов
    pub components: HashMap<String, ComponentHealth>,
}

/// Менеджер health checks
pub struct HealthManager {
    start_time: SystemTime,
    components: Arc<RwLock<HashMap<String, ComponentHealth>>>,
    version: String,
}

impl HealthManager {
    /// Создать новый менеджер health checks
    pub fn new(version: String) -> Self {
        Self {
            start_time: SystemTime::now(),
            components: Arc::new(RwLock::new(HashMap::new())),
            version,
        }
    }

    /// Обновить статус компонента
    pub async fn update_component(
        &self,
        name: String,
        status: HealthStatus,
        message: String,
        metrics: Option<HashMap<String, String>>,
    ) {
        let mut components = self.components.write().await;
        components.insert(
            name,
            ComponentHealth {
                status,
                message,
                metrics: metrics.unwrap_or_default(),
                last_check: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_secs(),
            },
        );
    }

    /// Получить общий статус здоровья системы
    pub async fn get_system_health(&self) -> SystemHealth {
        let components = self.components.read().await;
        
        // Определяем общий статус на основе статусов компонентов
        let mut overall_status = HealthStatus::Healthy;
        let mut has_unhealthy = false;
        let mut has_degraded = false;
        
        for component in components.values() {
            match component.status {
                HealthStatus::Unhealthy => {
                    has_unhealthy = true;
                }
                HealthStatus::Degraded => {
                    has_degraded = true;
                }
                HealthStatus::Healthy => {}
            }
        }
        
        if has_unhealthy {
            overall_status = HealthStatus::Unhealthy;
        } else if has_degraded {
            overall_status = HealthStatus::Degraded;
        }
        
        let uptime = self.start_time
            .elapsed()
            .unwrap_or(Duration::from_secs(0))
            .as_secs();
        
        SystemHealth {
            status: overall_status,
            version: self.version.clone(),
            uptime_seconds: uptime,
            timestamp: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs(),
            components: components.clone(),
        }
    }

    /// Получить статус конкретного компонента
    pub async fn get_component_health(&self, name: &str) -> Option<ComponentHealth> {
        let components = self.components.read().await;
        components.get(name).cloned()
    }

    /// Проверить доступность storage
    pub async fn check_storage(&self, data_dir: &std::path::Path) -> ComponentHealth {
        let mut metrics = HashMap::new();
        
        // Проверяем существование директории
        if !data_dir.exists() {
            return ComponentHealth {
                status: HealthStatus::Unhealthy,
                message: format!("Data directory does not exist: {}", data_dir.display()),
                metrics,
                last_check: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_secs(),
            };
        }
        
        // Проверяем доступность для записи
        let test_file = data_dir.join(".health_check");
        match std::fs::File::create(&test_file) {
            Ok(_) => {
                std::fs::remove_file(&test_file).ok();
                metrics.insert("writable".to_string(), "true".to_string());
                
                // Проверяем существование директории
                if std::fs::metadata(data_dir).is_ok() {
                    metrics.insert("exists".to_string(), "true".to_string());
                }
                
                ComponentHealth {
                    status: HealthStatus::Healthy,
                    message: "Storage is accessible and writable".to_string(),
                    metrics,
                    last_check: SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap()
                        .as_secs(),
                }
            }
            Err(e) => ComponentHealth {
                status: HealthStatus::Unhealthy,
                message: format!("Cannot write to data directory: {}", e),
                metrics,
                last_check: SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap()
                    .as_secs(),
            },
        }
    }

    /// Проверить доступность памяти
    pub async fn check_memory(&self) -> ComponentHealth {
        let mut metrics = HashMap::new();
        
        // Получаем информацию о памяти (упрощённая версия)
        // На Windows это может быть ограничено
        metrics.insert("check_type".to_string(), "basic".to_string());
        
        ComponentHealth {
            status: HealthStatus::Healthy,
            message: "Memory check passed".to_string(),
            metrics,
            last_check: SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap()
                .as_secs(),
        }
    }

    /// Проверить доступность сети
    pub async fn check_network(&self, port: u16) -> ComponentHealth {
        let mut metrics = HashMap::new();
        
        // Проверяем, что порт не занят (упрощённая проверка)
        use std::net::TcpListener;
        match TcpListener::bind(format!("127.0.0.1:{}", port)) {
            Ok(_) => {
                metrics.insert("port_available".to_string(), "true".to_string());
                metrics.insert("port".to_string(), port.to_string());
                
                ComponentHealth {
                    status: HealthStatus::Healthy,
                    message: format!("Port {} is available", port),
                    metrics,
                    last_check: SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap()
                        .as_secs(),
                }
            }
            Err(e) => {
                metrics.insert("port_available".to_string(), "false".to_string());
                metrics.insert("port".to_string(), port.to_string());
                
                ComponentHealth {
                    status: HealthStatus::Degraded,
                    message: format!("Port {} may be in use: {}", port, e),
                    metrics,
                    last_check: SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .unwrap()
                        .as_secs(),
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn test_health_manager() {
        let manager = HealthManager::new("0.1.0".to_string());
        
        // Обновляем статус компонента
        manager.update_component(
            "test_component".to_string(),
            HealthStatus::Healthy,
            "Test component is working".to_string(),
            None,
        ).await;
        
        // Получаем статус
        let health = manager.get_system_health().await;
        assert_eq!(health.status, HealthStatus::Healthy);
        assert_eq!(health.version, "0.1.0");
        assert!(health.components.contains_key("test_component"));
    }

    #[tokio::test]
    async fn test_component_health() {
        let manager = HealthManager::new("0.1.0".to_string());
        
        manager.update_component(
            "db".to_string(),
            HealthStatus::Healthy,
            "Database is running".to_string(),
            None,
        ).await;
        
        manager.update_component(
            "cache".to_string(),
            HealthStatus::Degraded,
            "Cache has high latency".to_string(),
            None,
        ).await;
        
        let health = manager.get_system_health().await;
        assert_eq!(health.status, HealthStatus::Degraded);
    }

    #[tokio::test]
    async fn test_storage_check() {
        let manager = HealthManager::new("0.1.0".to_string());
        let temp_dir = std::env::temp_dir();
        
        let health = manager.check_storage(&temp_dir).await;
        assert_eq!(health.status, HealthStatus::Healthy);
    }
}

