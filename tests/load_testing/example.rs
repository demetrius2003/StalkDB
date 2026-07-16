//! Пример использования нагрузочного тестирования

use crate::load_testing::*;

#[tokio::main]
async fn main() {
    // Пример 1: Легкая нагрузка
    println!("=== Example 1: Light Load Test ===");
    let light_scenario = LoadTestScenario::light_load();
    let light_config = OperationConfig::read_heavy();
    let light_runner = LoadTestRunner::new(light_scenario, light_config);
    let metrics = light_runner.run().await;
    metrics.print();
    println!("\n");

    // Пример 2: Средняя нагрузка с mixed операциями
    println!("=== Example 2: Medium Load Test ===");
    let medium_scenario = LoadTestScenario::medium_load();
    let medium_config = OperationConfig::mixed();
    let medium_runner = LoadTestRunner::new(medium_scenario, medium_config);
    let metrics = medium_runner.run().await;
    metrics.print();
    println!("\n");

    // Пример 3: Запуск полного набора тестов
    println!("=== Example 3: Full Test Suite ===");
    LoadTestSuite::run_suite().await;
}

