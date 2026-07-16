//! Тестовые сценарии для нагрузочного тестирования

use std::time::Duration;

/// Конфигурация тестового сценария
#[derive(Debug, Clone)]
pub struct LoadTestScenario {
    pub name: String,
    pub duration: Duration,
    pub concurrent_users: usize,
    pub ramp_up_time: Duration,
    pub scenario_type: ScenarioType,
}

/// Тип сценария
#[derive(Debug, Clone)]
pub enum ScenarioType {
    /// Постоянная нагрузка
    ConstantLoad {
        requests_per_second: usize,
    },
    /// Постепенное увеличение нагрузки
    RampUp {
        start_rps: usize,
        end_rps: usize,
    },
    /// Спайк нагрузки
    Spike {
        spike_rps: usize,
        spike_duration: Duration,
    },
    /// Ступенчатая нагрузка
    StepLoad {
        steps: Vec<(Duration, usize)>, // (duration, rps)
    },
}

/// Предустановленные сценарии
impl LoadTestScenario {
    /// Сценарий: легкая нагрузка
    pub fn light_load() -> Self {
        Self {
            name: "Light Load".to_string(),
            duration: Duration::from_secs(60),
            concurrent_users: 10,
            ramp_up_time: Duration::from_secs(10),
            scenario_type: ScenarioType::ConstantLoad {
                requests_per_second: 10,
            },
        }
    }

    /// Сценарий: средняя нагрузка
    pub fn medium_load() -> Self {
        Self {
            name: "Medium Load".to_string(),
            duration: Duration::from_secs(300),
            concurrent_users: 50,
            ramp_up_time: Duration::from_secs(30),
            scenario_type: ScenarioType::ConstantLoad {
                requests_per_second: 50,
            },
        }
    }

    /// Сценарий: высокая нагрузка
    pub fn heavy_load() -> Self {
        Self {
            name: "Heavy Load".to_string(),
            duration: Duration::from_secs(600),
            concurrent_users: 100,
            ramp_up_time: Duration::from_secs(60),
            scenario_type: ScenarioType::ConstantLoad {
                requests_per_second: 100,
            },
        }
    }

    /// Сценарий: постепенное увеличение
    pub fn ramp_up() -> Self {
        Self {
            name: "Ramp Up".to_string(),
            duration: Duration::from_secs(600),
            concurrent_users: 200,
            ramp_up_time: Duration::from_secs(300),
            scenario_type: ScenarioType::RampUp {
                start_rps: 10,
                end_rps: 200,
            },
        }
    }

    /// Сценарий: спайк нагрузки
    pub fn spike() -> Self {
        Self {
            name: "Spike Load".to_string(),
            duration: Duration::from_secs(300),
            concurrent_users: 500,
            ramp_up_time: Duration::from_secs(10),
            scenario_type: ScenarioType::Spike {
                spike_rps: 500,
                spike_duration: Duration::from_secs(30),
            },
        }
    }

    /// Сценарий: стресс-тест
    pub fn stress_test() -> Self {
        Self {
            name: "Stress Test".to_string(),
            duration: Duration::from_secs(1800), // 30 минут
            concurrent_users: 1000,
            ramp_up_time: Duration::from_secs(300),
            scenario_type: ScenarioType::StepLoad {
                steps: vec![
                    (Duration::from_secs(300), 100),
                    (Duration::from_secs(300), 500),
                    (Duration::from_secs(300), 1000),
                    (Duration::from_secs(300), 500),
                    (Duration::from_secs(300), 100),
                ],
            },
        }
    }
}

/// Операция для тестирования
#[derive(Debug, Clone)]
pub enum TestOperation {
    /// INSERT операция
    Insert {
        table: String,
        batch_size: usize,
    },
    /// SELECT операция
    Select {
        table: String,
        filter: bool,
    },
    /// UPDATE операция
    Update {
        table: String,
    },
    /// DELETE операция
    Delete {
        table: String,
    },
    /// Key-Value GET
    KeyValueGet,
    /// Key-Value SET
    KeyValueSet,
    /// Полнотекстовый поиск
    FullTextSearch {
        query: String,
    },
}

/// Конфигурация операций для сценария
#[derive(Debug, Clone)]
pub struct OperationConfig {
    pub operations: Vec<(TestOperation, f64)>, // (operation, weight)
}

impl OperationConfig {
    /// Создать конфигурацию с равномерным распределением операций
    pub fn uniform(operations: Vec<TestOperation>) -> Self {
        let weight = 1.0 / operations.len() as f64;
        Self {
            operations: operations.into_iter().map(|op| (op, weight)).collect(),
        }
    }

    /// Создать конфигурацию для чтения (80% read, 20% write)
    pub fn read_heavy() -> Self {
        Self {
            operations: vec![
                (TestOperation::Select { table: "users".to_string(), filter: true }, 0.8),
                (TestOperation::Insert { table: "users".to_string(), batch_size: 1 }, 0.2),
            ],
        }
    }

    /// Создать конфигурацию для записи (80% write, 20% read)
    pub fn write_heavy() -> Self {
        Self {
            operations: vec![
                (TestOperation::Insert { table: "users".to_string(), batch_size: 10 }, 0.8),
                (TestOperation::Select { table: "users".to_string(), filter: false }, 0.2),
            ],
        }
    }

    /// Создать конфигурацию для смешанной нагрузки
    pub fn mixed() -> Self {
        Self {
            operations: vec![
                (TestOperation::Select { table: "users".to_string(), filter: true }, 0.4),
                (TestOperation::Insert { table: "users".to_string(), batch_size: 5 }, 0.3),
                (TestOperation::Update { table: "users".to_string() }, 0.2),
                (TestOperation::Delete { table: "users".to_string() }, 0.1),
            ],
        }
    }
}

