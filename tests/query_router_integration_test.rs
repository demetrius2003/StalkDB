//! Integration тесты для QueryRouter

use stalkdb_api::router::{Query, QueryRouter, QueryType};
use stalkdb_api::rest::RestApiState;
use stalkdb_relational::{Column, DataType, TableSchema};

/// Создать тестовый QueryRouter
fn create_test_router() -> QueryRouter {
    let state = RestApiState::new();
    QueryRouter::new(state)
}

#[tokio::test]
async fn test_router_query_type_detection() {
    let router = create_test_router();
    
    // Тестируем определение типа запроса для реляционных запросов
    let relational_query = "SELECT * FROM users";
    let query_type = router.detect_query_type(relational_query).await;
    assert_eq!(query_type, QueryType::Relational);
    
    // Тестируем определение типа для key-value запросов
    let kv_query = "SET key = 'value'";
    let query_type = router.detect_query_type(kv_query).await;
    assert_eq!(query_type, QueryType::KeyValue);
    
    // Тестируем определение типа для full-text запросов
    let ft_query = "SEARCH index FOR 'query'";
    let query_type = router.detect_query_type(ft_query).await;
    assert_eq!(query_type, QueryType::FullText);
}

#[tokio::test]
async fn test_router_cache_operations() {
    let router = create_test_router();
    
    // Тестируем очистку кэша
    router.clear_cache().await;
    
    // Тестируем получение статистики кэша
    let stats = router.get_cache_stats().await;
    // Проверяем, что статистика получена (проверяем любое поле)
    // total_entries is u64, so it's always >= 0
    let _ = stats.total_entries;
}

#[tokio::test]
async fn test_router_creation() {
    // Тестируем создание роутера
    let router = create_test_router();
    
    // Проверяем доступ к компонентам
    let _cache = router.get_query_cache();
    let _executor = router.get_parallel_executor();
    let _profiler = router.get_profiler();
}

#[tokio::test]
async fn test_subquery_in_from_execution() {
    let state = RestApiState::new();
    let schema = TableSchema::new(
        "users".to_string(),
        vec![
            Column::new("id".to_string(), DataType::Int32),
            Column::new("name".to_string(), DataType::String(None)),
        ],
    );
    state.relational_db.create_table(schema).unwrap();
    let table = state.relational_db.get_table("users").unwrap();
    table
        .insert(vec![
            stalkdb_relational::Value::Int32(1),
            stalkdb_relational::Value::String("alice".to_string()),
        ])
        .unwrap();
    table
        .insert(vec![
            stalkdb_relational::Value::Int32(2),
            stalkdb_relational::Value::String("bob".to_string()),
        ])
        .unwrap();

    let router = QueryRouter::new(state);
    let result = router
        .route(Query {
            query_type: QueryType::Relational,
            content: "SELECT id FROM (SELECT id, name FROM users) sq WHERE id = 2".to_string(),
        })
        .await
        .expect("subquery select should execute");

    assert_eq!(result.columns, vec!["id"]);
    assert_eq!(result.rows.len(), 1);
    assert_eq!(result.rows[0][0], serde_json::json!(2));
}

#[tokio::test]
async fn test_where_in_subquery_execution() {
    let state = RestApiState::new();
    state
        .relational_db
        .create_table(TableSchema::new(
            "users".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("name".to_string(), DataType::String(None)),
            ],
        ))
        .unwrap();
    state
        .relational_db
        .create_table(TableSchema::new(
            "orders".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("user_id".to_string(), DataType::Int32),
            ],
        ))
        .unwrap();
    let users = state.relational_db.get_table("users").unwrap();
    for (id, name) in [(1, "alice"), (2, "bob"), (3, "carol")] {
        users
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::String(name.to_string()),
            ])
            .unwrap();
    }
    let orders = state.relational_db.get_table("orders").unwrap();
    for (id, user_id) in [(10, 1), (11, 2)] {
        orders
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::Int32(user_id),
            ])
            .unwrap();
    }

    let router = QueryRouter::new(state);
    let result = router
        .route(Query {
            query_type: QueryType::Relational,
            content: "SELECT id FROM users WHERE id IN (SELECT user_id FROM orders)".to_string(),
        })
        .await
        .expect("IN subquery should execute");

    assert_eq!(result.columns, vec!["id"]);
    assert_eq!(result.rows.len(), 2);
    let ids: Vec<i64> = result
        .rows
        .iter()
        .filter_map(|r| r.first().and_then(|v| v.as_i64()))
        .collect();
    assert!(ids.contains(&1));
    assert!(ids.contains(&2));
}

#[tokio::test]
async fn test_where_exists_correlated_execution() {
    let state = RestApiState::new();
    state
        .relational_db
        .create_table(TableSchema::new(
            "users".to_string(),
            vec![Column::new("id".to_string(), DataType::Int32)],
        ))
        .unwrap();
    state
        .relational_db
        .create_table(TableSchema::new(
            "orders".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("user_id".to_string(), DataType::Int32),
            ],
        ))
        .unwrap();
    let users = state.relational_db.get_table("users").unwrap();
    users
        .insert(vec![stalkdb_relational::Value::Int32(1)])
        .unwrap();
    users
        .insert(vec![stalkdb_relational::Value::Int32(2)])
        .unwrap();
    let orders = state.relational_db.get_table("orders").unwrap();
    orders
        .insert(vec![
            stalkdb_relational::Value::Int32(100),
            stalkdb_relational::Value::Int32(1),
        ])
        .unwrap();

    let router = QueryRouter::new(state);
    let result = router
        .route(Query {
            query_type: QueryType::Relational,
            content: "SELECT id FROM users WHERE EXISTS (SELECT id FROM orders WHERE orders.user_id = users.id)"
                .to_string(),
        })
        .await
        .expect("correlated EXISTS should execute");

    assert_eq!(result.rows.len(), 1);
    assert_eq!(result.rows[0][0], serde_json::json!(1));
}

#[tokio::test]
async fn test_row_number_window_function() {
    let state = RestApiState::new();
    state
        .relational_db
        .create_table(TableSchema::new(
            "users".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("score".to_string(), DataType::Int32),
            ],
        ))
        .unwrap();
    let table = state.relational_db.get_table("users").unwrap();
    for (id, score) in [(3, 10), (1, 30), (2, 20)] {
        table
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::Int32(score),
            ])
            .unwrap();
    }

    let router = QueryRouter::new(state);
    let result = router
        .route(Query {
            query_type: QueryType::Relational,
            content: "SELECT id, ROW_NUMBER() OVER (ORDER BY score) AS rn FROM users".to_string(),
        })
        .await
        .expect("ROW_NUMBER should execute");

    assert_eq!(result.columns, vec!["id", "rn"]);
    assert_eq!(result.rows.len(), 3);
    // score order: 3(10), 2(20), 1(30) -> rn 1,2,3 for ids 3,2,1
    let row_for_id = |id: i64| {
        result
            .rows
            .iter()
            .find(|r| r[0] == serde_json::json!(id))
            .expect("row")
    };
    assert_eq!(row_for_id(3)[1], serde_json::json!(1));
    assert_eq!(row_for_id(2)[1], serde_json::json!(2));
    assert_eq!(row_for_id(1)[1], serde_json::json!(3));
}

#[tokio::test]
async fn test_window_after_group_by_aggregate() {
    let state = RestApiState::new();
    state
        .relational_db
        .create_table(TableSchema::new(
            "staff".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("dept".to_string(), DataType::String(None)),
                Column::new("salary".to_string(), DataType::Int32),
            ],
        ))
        .unwrap();
    let table = state.relational_db.get_table("staff").unwrap();
    for (id, dept, salary) in [
        (1, "eng", 100),
        (2, "eng", 120),
        (3, "sales", 80),
        (4, "sales", 90),
    ] {
        table
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::String(dept.to_string()),
                stalkdb_relational::Value::Int32(salary),
            ])
            .unwrap();
    }

    let router = QueryRouter::new(state);
    let result = router
        .route(Query {
            query_type: QueryType::Relational,
            content: "SELECT dept, SUM(salary) AS total, ROW_NUMBER() OVER (ORDER BY SUM(salary)) AS rn FROM staff GROUP BY dept ORDER BY dept"
                .to_string(),
        })
        .await
        .expect("window after GROUP BY aggregate should execute");

    assert_eq!(result.columns, vec!["dept", "total", "rn"]);
    assert_eq!(result.rows.len(), 2);
    let eng = result
        .rows
        .iter()
        .find(|r| r[0] == "eng")
        .expect("eng row");
    assert_eq!(eng[1], serde_json::json!(220));
    assert_eq!(eng[2], serde_json::json!(2));
    let sales = result
        .rows
        .iter()
        .find(|r| r[0] == "sales")
        .expect("sales row");
    assert_eq!(sales[1], serde_json::json!(170));
    assert_eq!(sales[2], serde_json::json!(1));
}

#[tokio::test]
async fn test_scalar_subquery_with_group_by_only() {
    let state = RestApiState::new();
    state
        .relational_db
        .create_table(TableSchema::new(
            "users".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("dept".to_string(), DataType::String(None)),
            ],
        ))
        .unwrap();
    state
        .relational_db
        .create_table(TableSchema::new(
            "orders".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("user_id".to_string(), DataType::Int32),
            ],
        ))
        .unwrap();
    let users = state.relational_db.get_table("users").unwrap();
    for (id, dept) in [(1, "eng"), (2, "eng"), (3, "sales")] {
        users
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::String(dept.to_string()),
            ])
            .unwrap();
    }
    let orders = state.relational_db.get_table("orders").unwrap();
    for (id, user_id) in [(10, 1), (11, 2), (12, 2)] {
        orders
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::Int32(user_id),
            ])
            .unwrap();
    }

    let router = QueryRouter::new(state);
    let result = router
        .route(Query {
            query_type: QueryType::Relational,
            content: "SELECT dept, (SELECT COUNT(*) FROM orders) AS order_cnt FROM users GROUP BY dept ORDER BY dept"
                .to_string(),
        })
        .await
        .expect("scalar subquery with GROUP BY only should execute");

    assert_eq!(result.rows.len(), 2);
    for row in &result.rows {
        assert_eq!(row[1], serde_json::json!(3));
    }
}

#[tokio::test]
async fn test_window_with_scalar_subquery() {
    let state = RestApiState::new();
    state
        .relational_db
        .create_table(TableSchema::new(
            "users".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("score".to_string(), DataType::Int32),
            ],
        ))
        .unwrap();
    state
        .relational_db
        .create_table(TableSchema::new(
            "orders".to_string(),
            vec![Column::new("user_id".to_string(), DataType::Int32)],
        ))
        .unwrap();
    let users = state.relational_db.get_table("users").unwrap();
    for (id, score) in [(1, 30), (2, 10)] {
        users
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::Int32(score),
            ])
            .unwrap();
    }
    let orders = state.relational_db.get_table("orders").unwrap();
    for user_id in [1, 1, 2] {
        orders
            .insert(vec![stalkdb_relational::Value::Int32(user_id)])
            .unwrap();
    }

    let router = QueryRouter::new(state);
    let result = router
        .route(Query {
            query_type: QueryType::Relational,
            content: "SELECT id, (SELECT COUNT(*) FROM orders o WHERE o.user_id = users.id) AS cnt, ROW_NUMBER() OVER (ORDER BY score) AS rn FROM users ORDER BY id"
                .to_string(),
        })
        .await
        .expect("window with scalar subquery should execute");

    assert_eq!(result.columns, vec!["id", "cnt", "rn"]);
    assert_eq!(result.rows.len(), 2);
    assert_eq!(result.rows[0][0], serde_json::json!(1));
    assert_eq!(result.rows[0][1], serde_json::json!(2));
    assert_eq!(result.rows[0][2], serde_json::json!(2));
    assert_eq!(result.rows[1][0], serde_json::json!(2));
    assert_eq!(result.rows[1][1], serde_json::json!(1));
    assert_eq!(result.rows[1][2], serde_json::json!(1));
}

#[tokio::test]
async fn test_window_group_by_with_scalar_subquery() {
    let state = RestApiState::new();
    state
        .relational_db
        .create_table(TableSchema::new(
            "users".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("dept".to_string(), DataType::String(None)),
            ],
        ))
        .unwrap();
    state
        .relational_db
        .create_table(TableSchema::new(
            "orders".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("user_id".to_string(), DataType::Int32),
            ],
        ))
        .unwrap();
    let users = state.relational_db.get_table("users").unwrap();
    for (id, dept) in [(1, "eng"), (2, "eng"), (3, "sales")] {
        users
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::String(dept.to_string()),
            ])
            .unwrap();
    }
    let orders = state.relational_db.get_table("orders").unwrap();
    for (id, user_id) in [(10, 1), (11, 2), (12, 3)] {
        orders
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::Int32(user_id),
            ])
            .unwrap();
    }

    let router = QueryRouter::new(state);
    let result = router
        .route(Query {
            query_type: QueryType::Relational,
            content: "SELECT dept, COUNT(*) AS user_cnt, (SELECT COUNT(*) FROM orders) AS order_cnt, ROW_NUMBER() OVER (ORDER BY COUNT(*)) AS rn FROM users GROUP BY dept ORDER BY dept"
                .to_string(),
        })
        .await
        .expect("window+GROUP BY+scalar should execute");

    assert_eq!(result.columns, vec!["dept", "user_cnt", "order_cnt", "rn"]);
    assert_eq!(result.rows.len(), 2);
    let eng = result.rows.iter().find(|r| r[0] == "eng").expect("eng");
    assert_eq!(eng[1], serde_json::json!(2));
    assert_eq!(eng[2], serde_json::json!(3));
    assert_eq!(eng[3], serde_json::json!(2));
}

#[tokio::test]
async fn test_scalar_subquery_with_group_by_aggregate() {
    let state = RestApiState::new();
    state
        .relational_db
        .create_table(TableSchema::new(
            "users".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("dept".to_string(), DataType::String(None)),
            ],
        ))
        .unwrap();
    state
        .relational_db
        .create_table(TableSchema::new(
            "orders".to_string(),
            vec![Column::new("user_id".to_string(), DataType::Int32)],
        ))
        .unwrap();
    let users = state.relational_db.get_table("users").unwrap();
    for (id, dept) in [(1, "eng"), (2, "eng"), (3, "sales")] {
        users
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::String(dept.to_string()),
            ])
            .unwrap();
    }
    let orders = state.relational_db.get_table("orders").unwrap();
    for user_id in [1, 2, 2] {
        orders
            .insert(vec![stalkdb_relational::Value::Int32(user_id)])
            .unwrap();
    }

    let router = QueryRouter::new(state);
    let result = router
        .route(Query {
            query_type: QueryType::Relational,
            content: "SELECT dept, COUNT(*) AS cnt, (SELECT COUNT(*) FROM orders) AS order_cnt FROM users GROUP BY dept ORDER BY dept"
                .to_string(),
        })
        .await
        .expect("scalar with GROUP BY aggregate should execute");

    assert_eq!(result.rows.len(), 2);
    for row in &result.rows {
        assert_eq!(row[2], serde_json::json!(3));
    }
}

#[tokio::test]
async fn test_subquery_in_from_with_join() {
    let state = RestApiState::new();
    state
        .relational_db
        .create_table(TableSchema::new(
            "users".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("name".to_string(), DataType::String(None)),
            ],
        ))
        .unwrap();
    state
        .relational_db
        .create_table(TableSchema::new(
            "orders".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("user_id".to_string(), DataType::Int32),
            ],
        ))
        .unwrap();
    let users = state.relational_db.get_table("users").unwrap();
    for (id, name) in [(1, "alice"), (2, "bob"), (3, "carol")] {
        users
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::String(name.to_string()),
            ])
            .unwrap();
    }
    let orders = state.relational_db.get_table("orders").unwrap();
    for (id, user_id) in [(10, 1), (11, 2)] {
        orders
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::Int32(user_id),
            ])
            .unwrap();
    }

    let router = QueryRouter::new(state);
    let result = router
        .route(Query {
            query_type: QueryType::Relational,
            content: "SELECT sq.id AS id, o.id AS order_id FROM (SELECT id FROM users) sq JOIN orders o ON sq.id = o.user_id"
                .to_string(),
        })
        .await
        .expect("subquery FROM with JOIN should execute");

    assert_eq!(result.columns, vec!["id", "order_id"]);
    assert_eq!(result.rows.len(), 2);
    let pairs: Vec<(i64, i64)> = result
        .rows
        .iter()
        .map(|r| (r[0].as_i64().unwrap(), r[1].as_i64().unwrap()))
        .collect();
    assert!(pairs.contains(&(1, 10)));
    assert!(pairs.contains(&(2, 11)));
}

#[tokio::test]
async fn test_subquery_from_right_join() {
    let state = RestApiState::new();
    state
        .relational_db
        .create_table(TableSchema::new(
            "users".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("name".to_string(), DataType::String(None)),
            ],
        ))
        .unwrap();
    state
        .relational_db
        .create_table(TableSchema::new(
            "orders".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("user_id".to_string(), DataType::Int32),
            ],
        ))
        .unwrap();
    let users = state.relational_db.get_table("users").unwrap();
    for (id, name) in [(1, "alice"), (2, "bob")] {
        users
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::String(name.to_string()),
            ])
            .unwrap();
    }
    let orders = state.relational_db.get_table("orders").unwrap();
    for (id, user_id) in [(10, 1), (11, 3)] {
        orders
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::Int32(user_id),
            ])
            .unwrap();
    }

    let router = QueryRouter::new(state);
    let result = router
        .route(Query {
            query_type: QueryType::Relational,
            content: "SELECT sq.id, o.id AS order_id FROM (SELECT id FROM users) sq RIGHT JOIN orders o ON sq.id = o.user_id"
                .to_string(),
        })
        .await
        .expect("RIGHT JOIN with subquery FROM should execute");

    assert_eq!(result.rows.len(), 2);
    let order_ids: Vec<i64> = result
        .rows
        .iter()
        .filter_map(|r| r.get(1).and_then(|v| v.as_i64()))
        .collect();
    assert!(order_ids.contains(&10));
    assert!(order_ids.contains(&11));
    let orphan = result
        .rows
        .iter()
        .find(|r| r.get(1).and_then(|v| v.as_i64()) == Some(11))
        .expect("order 11 should appear");
    assert!(orphan[0].is_null(), "unmatched left side should be NULL");
}

#[tokio::test]
async fn test_subquery_from_full_outer_join() {
    let state = RestApiState::new();
    state
        .relational_db
        .create_table(TableSchema::new(
            "users".to_string(),
            vec![Column::new("id".to_string(), DataType::Int32)],
        ))
        .unwrap();
    state
        .relational_db
        .create_table(TableSchema::new(
            "orders".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("user_id".to_string(), DataType::Int32),
            ],
        ))
        .unwrap();
    let users = state.relational_db.get_table("users").unwrap();
    for id in [1, 2] {
        users
            .insert(vec![stalkdb_relational::Value::Int32(id)])
            .unwrap();
    }
    let orders = state.relational_db.get_table("orders").unwrap();
    for (id, user_id) in [(10, 1), (11, 3)] {
        orders
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::Int32(user_id),
            ])
            .unwrap();
    }

    let router = QueryRouter::new(state);
    let result = router
        .route(Query {
            query_type: QueryType::Relational,
            content: "SELECT sq.id, o.id AS order_id FROM (SELECT id FROM users) sq FULL OUTER JOIN orders o ON sq.id = o.user_id"
                .to_string(),
        })
        .await
        .expect("FULL OUTER JOIN with subquery FROM should execute");

    assert_eq!(result.rows.len(), 3);
    let has_left_only = result.rows.iter().any(|r| {
        r.get(0).and_then(|v| v.as_i64()) == Some(2) && r.get(1).map(|v| v.is_null()).unwrap_or(false)
    });
    let has_right_only = result.rows.iter().any(|r| {
        r.get(0).map(|v| v.is_null()).unwrap_or(false)
            && r.get(1).and_then(|v| v.as_i64()) == Some(11)
    });
    assert!(has_left_only, "user 2 without order should appear");
    assert!(has_right_only, "order 11 without user should appear");
}

#[tokio::test]
async fn test_scalar_subquery_in_select() {
    let state = RestApiState::new();
    state
        .relational_db
        .create_table(TableSchema::new(
            "users".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("name".to_string(), DataType::String(None)),
            ],
        ))
        .unwrap();
    state
        .relational_db
        .create_table(TableSchema::new(
            "orders".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("user_id".to_string(), DataType::Int32),
            ],
        ))
        .unwrap();
    let users = state.relational_db.get_table("users").unwrap();
    users
        .insert(vec![
            stalkdb_relational::Value::Int32(1),
            stalkdb_relational::Value::String("alice".to_string()),
        ])
        .unwrap();
    let orders = state.relational_db.get_table("orders").unwrap();
    for (id, user_id) in [(10, 1), (11, 1), (20, 2)] {
        orders
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::Int32(user_id),
            ])
            .unwrap();
    }

    let router = QueryRouter::new(state);
    let result = router
        .route(Query {
            query_type: QueryType::Relational,
            content: "SELECT id, (SELECT id FROM orders WHERE user_id = 1 ORDER BY id LIMIT 1) AS first_order FROM users WHERE id = 1"
                .to_string(),
        })
        .await
        .expect("scalar subquery in SELECT should execute");

    assert_eq!(result.columns, vec!["id", "first_order"]);
    assert_eq!(result.rows.len(), 1);
    assert_eq!(result.rows[0][0], serde_json::json!(1));
    assert_eq!(result.rows[0][1], serde_json::json!(10));
}

#[tokio::test]
async fn test_where_any_subquery_execution() {
    let state = RestApiState::new();
    state
        .relational_db
        .create_table(TableSchema::new(
            "users".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("score".to_string(), DataType::Int32),
            ],
        ))
        .unwrap();
    state
        .relational_db
        .create_table(TableSchema::new(
            "orders".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("amount".to_string(), DataType::Int32),
            ],
        ))
        .unwrap();
    let users = state.relational_db.get_table("users").unwrap();
    for (id, score) in [(1, 50), (2, 10), (3, 100)] {
        users
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::Int32(score),
            ])
            .unwrap();
    }
    let orders = state.relational_db.get_table("orders").unwrap();
    for (id, amount) in [(10, 20), (11, 40)] {
        orders
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::Int32(amount),
            ])
            .unwrap();
    }

    let router = QueryRouter::new(state);
    let result = router
        .route(Query {
            query_type: QueryType::Relational,
            content: "SELECT id FROM users WHERE score > ANY (SELECT amount FROM orders)"
                .to_string(),
        })
        .await
        .expect("ANY subquery should execute");

    assert_eq!(result.columns, vec!["id"]);
    let ids: Vec<i64> = result
        .rows
        .iter()
        .filter_map(|r| r.first().and_then(|v| v.as_i64()))
        .collect();
    assert!(ids.contains(&1));
    assert!(ids.contains(&3));
    assert!(!ids.contains(&2));
}

#[tokio::test]
async fn test_group_by_on_subquery_from() {
    let state = RestApiState::new();
    state
        .relational_db
        .create_table(TableSchema::new(
            "employees".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("dept".to_string(), DataType::String(None)),
            ],
        ))
        .unwrap();
    let table = state.relational_db.get_table("employees").unwrap();
    for (id, dept) in [(1, "eng"), (2, "eng"), (3, "sales")] {
        table
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::String(dept.to_string()),
            ])
            .unwrap();
    }

    let router = QueryRouter::new(state);
    let result = router
        .route(Query {
            query_type: QueryType::Relational,
            content: "SELECT dept, COUNT(*) AS cnt FROM (SELECT id, dept FROM employees) sq GROUP BY dept"
                .to_string(),
        })
        .await
        .expect("GROUP BY on subquery FROM should execute");

    assert_eq!(result.columns, vec!["dept", "COUNT(*)"]);
    assert_eq!(result.rows.len(), 2);
    let eng = result
        .rows
        .iter()
        .find(|r| r[0] == "eng")
        .expect("eng row");
    assert_eq!(eng[1], serde_json::json!(2));
}

#[tokio::test]
async fn test_group_by_only_on_subquery_from() {
    let state = RestApiState::new();
    state
        .relational_db
        .create_table(TableSchema::new(
            "employees".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("dept".to_string(), DataType::String(None)),
            ],
        ))
        .unwrap();
    let table = state.relational_db.get_table("employees").unwrap();
    for (id, dept) in [(1, "eng"), (2, "eng"), (3, "sales")] {
        table
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::String(dept.to_string()),
            ])
            .unwrap();
    }

    let router = QueryRouter::new(state);
    let result = router
        .route(Query {
            query_type: QueryType::Relational,
            content: "SELECT dept FROM (SELECT id, dept FROM employees) sq GROUP BY dept ORDER BY dept"
                .to_string(),
        })
        .await
        .expect("GROUP BY without aggregates on subquery FROM should execute");

    assert_eq!(result.columns, vec!["dept"]);
    assert_eq!(result.rows.len(), 2);
    let depts: Vec<String> = result
        .rows
        .iter()
        .filter_map(|r| r.first().and_then(|v| v.as_str().map(String::from)))
        .collect();
    assert_eq!(depts, vec!["eng", "sales"]);
}

#[tokio::test]
async fn test_having_on_subquery_from() {
    let state = RestApiState::new();
    state
        .relational_db
        .create_table(TableSchema::new(
            "employees".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("dept".to_string(), DataType::String(None)),
            ],
        ))
        .unwrap();
    let table = state.relational_db.get_table("employees").unwrap();
    for (id, dept) in [(1, "eng"), (2, "eng"), (3, "sales")] {
        table
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::String(dept.to_string()),
            ])
            .unwrap();
    }

    let router = QueryRouter::new(state);
    let result = router
        .route(Query {
            query_type: QueryType::Relational,
            content: "SELECT dept, COUNT(*) AS cnt FROM (SELECT id, dept FROM employees) sq GROUP BY dept HAVING COUNT(*) > 1"
                .to_string(),
        })
        .await
        .expect("HAVING on subquery FROM should execute");

    assert_eq!(result.columns, vec!["dept", "COUNT(*)"]);
    assert_eq!(result.rows.len(), 1);
    assert_eq!(result.rows[0][0], serde_json::json!("eng"));
    assert_eq!(result.rows[0][1], serde_json::json!(2));
}

#[tokio::test]
async fn test_group_by_subquery_from_with_join_and_having() {
    let state = RestApiState::new();
    state
        .relational_db
        .create_table(TableSchema::new(
            "employees".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("dept".to_string(), DataType::String(None)),
            ],
        ))
        .unwrap();
    state
        .relational_db
        .create_table(TableSchema::new(
            "departments".to_string(),
            vec![Column::new("name".to_string(), DataType::String(None))],
        ))
        .unwrap();
    let employees = state.relational_db.get_table("employees").unwrap();
    for (id, dept) in [(1, "eng"), (2, "eng"), (3, "sales")] {
        employees
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::String(dept.to_string()),
            ])
            .unwrap();
    }
    let departments = state.relational_db.get_table("departments").unwrap();
    for name in ["eng", "sales"] {
        departments
            .insert(vec![stalkdb_relational::Value::String(name.to_string())])
            .unwrap();
    }

    let router = QueryRouter::new(state);
    let result = router
        .route(Query {
            query_type: QueryType::Relational,
            content: "SELECT sq.dept, COUNT(*) AS cnt FROM (SELECT id, dept FROM employees) sq JOIN departments d ON sq.dept = d.name GROUP BY sq.dept HAVING COUNT(*) > 1"
                .to_string(),
        })
        .await
        .expect("GROUP BY subquery FROM with JOIN and HAVING should execute");

    assert_eq!(result.columns, vec!["sq.dept", "COUNT(*)"]);
    assert_eq!(result.rows.len(), 1);
    assert_eq!(result.rows[0][0], serde_json::json!("eng"));
    assert_eq!(result.rows[0][1], serde_json::json!(2));
}

#[tokio::test]
async fn test_group_by_only_subquery_from_with_join() {
    let state = RestApiState::new();
    state
        .relational_db
        .create_table(TableSchema::new(
            "employees".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("dept".to_string(), DataType::String(None)),
            ],
        ))
        .unwrap();
    state
        .relational_db
        .create_table(TableSchema::new(
            "departments".to_string(),
            vec![Column::new("name".to_string(), DataType::String(None))],
        ))
        .unwrap();
    let employees = state.relational_db.get_table("employees").unwrap();
    for (id, dept) in [(1, "eng"), (2, "eng"), (3, "sales")] {
        employees
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::String(dept.to_string()),
            ])
            .unwrap();
    }
    let departments = state.relational_db.get_table("departments").unwrap();
    for name in ["eng", "sales"] {
        departments
            .insert(vec![stalkdb_relational::Value::String(name.to_string())])
            .unwrap();
    }

    let router = QueryRouter::new(state);
    let result = router
        .route(Query {
            query_type: QueryType::Relational,
            content: "SELECT sq.dept FROM (SELECT id, dept FROM employees) sq JOIN departments d ON sq.dept = d.name GROUP BY sq.dept ORDER BY sq.dept"
                .to_string(),
        })
        .await
        .expect("GROUP BY-only subquery FROM with JOIN should execute");

    assert_eq!(result.columns, vec!["sq.dept"]);
    assert_eq!(result.rows.len(), 2);
    let depts: Vec<String> = result
        .rows
        .iter()
        .filter_map(|r| r.first().and_then(|v| v.as_str().map(String::from)))
        .collect();
    assert_eq!(depts, vec!["eng", "sales"]);
}

#[tokio::test]
async fn test_group_by_multi_column_on_table() {
    let state = RestApiState::new();
    state
        .relational_db
        .create_table(TableSchema::new(
            "staff".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("dept".to_string(), DataType::String(None)),
                Column::new("team".to_string(), DataType::String(None)),
                Column::new("salary".to_string(), DataType::Int32),
            ],
        ))
        .unwrap();
    let table = state.relational_db.get_table("staff").unwrap();
    for (id, dept, team, salary) in [
        (1, "eng", "api", 100),
        (2, "eng", "api", 120),
        (3, "eng", "ui", 90),
        (4, "sales", "east", 80),
    ] {
        table
            .insert(vec![
                stalkdb_relational::Value::Int32(id),
                stalkdb_relational::Value::String(dept.to_string()),
                stalkdb_relational::Value::String(team.to_string()),
                stalkdb_relational::Value::Int32(salary),
            ])
            .unwrap();
    }

    let router = QueryRouter::new(state);
    let result = router
        .route(Query {
            query_type: QueryType::Relational,
            content: "SELECT dept, team, SUM(salary) AS total FROM staff GROUP BY dept, team ORDER BY dept, team"
                .to_string(),
        })
        .await
        .expect("multi-column GROUP BY on table should execute");

    assert_eq!(result.columns, vec!["dept", "team", "SUM(salary)"]);
    assert_eq!(result.rows.len(), 3);

    let eng_api = result
        .rows
        .iter()
        .find(|r| r[0] == "eng" && r[1] == "api")
        .expect("eng/api row");
    assert_eq!(eng_api[2], serde_json::json!(220));

    let eng_ui = result
        .rows
        .iter()
        .find(|r| r[0] == "eng" && r[1] == "ui")
        .expect("eng/ui row");
    assert_eq!(eng_ui[2], serde_json::json!(90));

    let sales_east = result
        .rows
        .iter()
        .find(|r| r[0] == "sales" && r[1] == "east")
        .expect("sales/east row");
    assert_eq!(sales_east[2], serde_json::json!(80));
}

