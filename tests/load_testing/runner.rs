//! Runner для выполнения нагрузочных тестов

use crate::load_testing::{LoadTestScenario, TestOperation, OperationConfig, MetricsCollector, PerformanceMetrics, DataGenerator};
use std::time::{Duration, Instant};
use std::sync::Arc;
use tokio::time::sleep;
use rand::Rng;

/// Runner для нагрузочного тестирования
pub struct LoadTestRunner {
    scenario: LoadTestScenario,
    operation_config: OperationConfig,
    metrics: Arc<MetricsCollector>,
    data_generator: Arc<tokio::sync::Mutex<DataGenerator>>,
}

impl LoadTestRunner {
    /// Создать новый runner
    pub fn new(scenario: LoadTestScenario, operation_config: OperationConfig) -> Self {
        Self {
            scenario,
            operation_config,
            metrics: Arc::new(MetricsCollector::new()),
            data_generator: Arc::new(tokio::sync::Mutex::new(DataGenerator::new())),
        }
    }

    /// Запустить нагрузочный тест
    pub async fn run(&self) -> PerformanceMetrics {
        let start_time = Instant::now();
        let end_time = start_time + self.scenario.duration;

        // Запускаем concurrent пользователей
        let mut handles = Vec::new();
        
        for user_id in 0..self.scenario.concurrent_users {
            let metrics = Arc::clone(&self.metrics);
            let operation_config = self.operation_config.clone();
            let data_generator = Arc::clone(&self.data_generator);
            let scenario = self.scenario.clone();

            let handle = tokio::spawn(async move {
                // Ramp-up период
                if user_id > 0 {
                    let delay = (self.scenario.ramp_up_time.as_millis() as u64 / self.scenario.concurrent_users as u64) * user_id as u64;
                    sleep(Duration::from_millis(delay)).await;
                }

                // Выполняем операции до окончания теста
                while Instant::now() < end_time {
                    let operation = Self::select_operation(&operation_config);
                    let op_start = Instant::now();
                    
                    // Симулируем выполнение операции
                    let success = Self::execute_operation(operation, &data_generator).await;
                    
                    let latency = op_start.elapsed();
                    metrics.record_request(latency, success);
                    
                    // Задержка между запросами в зависимости от типа сценария
                    let delay = Self::calculate_delay(&scenario);
                    sleep(delay).await;
                }
            });

            handles.push(handle);
        }

        // Ждём завершения всех пользователей
        for handle in handles {
            handle.await.unwrap();
        }

        self.metrics.get_metrics()
    }

    /// Выбрать операцию на основе весов
    fn select_operation(operation_config: &OperationConfig) -> TestOperation {
        let mut rng = rand::thread_rng();
        let random = rng.gen::<f64>();

        let mut cumulative = 0.0;
        for (operation, weight) in &operation_config.operations {
            cumulative += weight;
            if random <= cumulative {
                return operation.clone();
            }
        }

        // Fallback на первую операцию
        operation_config.operations.first()
            .map(|(op, _)| op.clone())
            .unwrap_or_else(|| TestOperation::Select { table: "users".to_string(), filter: false })
    }

    /// Выполнить операцию (симуляция)
    async fn execute_operation(
        operation: TestOperation,
        data_generator: &Arc<tokio::sync::Mutex<DataGenerator>>,
    ) -> bool {
        // Симулируем выполнение операции с небольшой задержкой
        match operation {
            TestOperation::Insert { .. } => {
                sleep(Duration::from_millis(10)).await;
                true
            }
            TestOperation::Select { .. } => {
                sleep(Duration::from_millis(5)).await;
                true
            }
            TestOperation::Update { .. } => {
                sleep(Duration::from_millis(8)).await;
                true
            }
            TestOperation::Delete { .. } => {
                sleep(Duration::from_millis(7)).await;
                true
            }
            TestOperation::KeyValueGet => {
                sleep(Duration::from_millis(3)).await;
                true
            }
            TestOperation::KeyValueSet => {
                sleep(Duration::from_millis(5)).await;
                true
            }
            TestOperation::FullTextSearch { .. } => {
                sleep(Duration::from_millis(15)).await;
                true
            }
        }
    }

    /// Вычислить задержку между запросами
    fn calculate_delay(scenario: &LoadTestScenario) -> Duration {
        match &scenario.scenario_type {
            crate::load_testing::ScenarioType::ConstantLoad { requests_per_second } => {
                Duration::from_secs_f64(1.0 / *requests_per_second as f64)
            }
            crate::load_testing::ScenarioType::RampUp { start_rps, end_rps } => {
                // Упрощённая версия - используем среднее значение
                let avg_rps = (*start_rps + *end_rps) / 2;
                Duration::from_secs_f64(1.0 / avg_rps as f64)
            }
            crate::load_testing::ScenarioType::Spike { spike_rps, .. } => {
                Duration::from_secs_f64(1.0 / *spike_rps as f64)
            }
            crate::load_testing::ScenarioType::StepLoad { steps } => {
                // Используем среднее значение из всех шагов
                let avg_rps = steps.iter().map(|(_, rps)| *rps).sum::<usize>() / steps.len().max(1);
                Duration::from_secs_f64(1.0 / avg_rps as f64)
            }
        }
    }
}

/// Утилита для запуска нагрузочных тестов
pub struct LoadTestSuite;

impl LoadTestSuite {
    /// Запустить набор предустановленных тестов
    pub async fn run_suite() {
        println!("Starting Load Test Suite...\n");

        // Легкая нагрузка
        let light_scenario = LoadTestScenario::light_load();
        let light_config = OperationConfig::read_heavy();
        let light_runner = LoadTestRunner::new(light_scenario, light_config);
        println!("Running: {}", light_runner.scenario.name);
        let light_metrics = light_runner.run().await;
        light_metrics.print();
        println!("\n");

        // Средняя нагрузка
        let medium_scenario = LoadTestScenario::medium_load();
        let medium_config = OperationConfig::mixed();
        let medium_runner = LoadTestRunner::new(medium_scenario, medium_config);
        println!("Running: {}", medium_runner.scenario.name);
        let medium_metrics = medium_runner.run().await;
        medium_metrics.print();
        println!("\n");
    }
}

