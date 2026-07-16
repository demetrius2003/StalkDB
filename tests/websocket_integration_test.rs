//! Integration тесты для WebSocket API

use stalkdb_api::rest::{create_router, RestApiState};
use stalkdb_api::websocket::{execute_websocket_query, WebSocketMessage, create_notification_channel};
use stalkdb_relational::{Column, DataType, TableSchema};
use axum::body::Body;
use axum::http::{Method, Request, StatusCode};
use futures_util::{SinkExt, StreamExt};
use tokio::net::TcpListener;
use tokio::time::{timeout, Duration};
use tokio_tungstenite::{connect_async, tungstenite::Message};
use tower::ServiceExt;

async fn start_ws_test_server(state: RestApiState) -> std::net::SocketAddr {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let app = create_router(state);
    tokio::spawn(async move {
        axum::serve(listener, app).await.unwrap();
    });
    tokio::time::sleep(Duration::from_millis(150)).await;
    addr
}

async fn ws_recv_text(
    stream: &mut (impl StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + Unpin),
) -> String {
    loop {
        let msg = stream
            .next()
            .await
            .expect("websocket stream ended")
            .expect("websocket error");
        if let Message::Text(text) = msg {
            return text;
        }
    }
}
#[tokio::test]
async fn test_websocket_notification_channel() {
    let channel = create_notification_channel();
    let mut receiver = channel.subscribe();
    
    // Отправляем уведомление
    let notification = WebSocketMessage::Notification {
        event: "insert".to_string(),
        table: "test_table".to_string(),
        data: serde_json::json!({"id": 1, "name": "test"}),
    };
    
    channel.send(notification.clone()).unwrap();
    
    // Получаем уведомление
    let received = timeout(Duration::from_secs(1), receiver.recv()).await;
    assert!(received.is_ok());
    
    let msg = received.unwrap().unwrap();
    match (msg, notification) {
        (WebSocketMessage::Notification { event: e1, table: t1, data: d1, .. },
         WebSocketMessage::Notification { event: e2, table: t2, data: d2, .. }) => {
            assert_eq!(e1, e2);
            assert_eq!(t1, t2);
            assert_eq!(d1, d2);
        }
        _ => panic!("Messages don't match"),
    }
}

#[tokio::test]
async fn test_websocket_message_serialization() {
    // Тест сериализации/десериализации сообщений
    let subscribe_msg = WebSocketMessage::Subscribe {
        table: "test_table".to_string(),
        model_type: "relational".to_string(),
    };
    
    let json = serde_json::to_string(&subscribe_msg).unwrap();
    let deserialized: WebSocketMessage = serde_json::from_str(&json).unwrap();
    
    match deserialized {
        WebSocketMessage::Subscribe { table, model_type } => {
            assert_eq!(table, "test_table");
            assert_eq!(model_type, "relational");
        }
        _ => panic!("Unexpected message type"),
    }
}

#[tokio::test]
async fn test_websocket_message_types() {
    // Тест различных типов сообщений
    let notification = WebSocketMessage::Notification {
        event: "insert".to_string(),
        table: "users".to_string(),
        data: serde_json::json!({"id": 1, "name": "test"}),
    };
    
    let json = serde_json::to_string(&notification).unwrap();
    assert!(json.contains("insert"));
    assert!(json.contains("users"));
    
    let query = WebSocketMessage::Query {
        query: "SELECT * FROM users".to_string(),
    };
    
    let json = serde_json::to_string(&query).unwrap();
    assert!(json.contains("SELECT"));
    
    let error = WebSocketMessage::Error {
        message: "Test error".to_string(),
    };
    
    let json = serde_json::to_string(&error).unwrap();
    assert!(json.contains("Test error"));
}

#[tokio::test]
async fn test_websocket_query_via_router_subquery() {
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

    let result = execute_websocket_query(
        &state,
        "SELECT id FROM (SELECT id, name FROM users) sq WHERE id = 2",
    )
    .await
    .expect("websocket query should route through QueryRouter");

    assert_eq!(result["columns"], serde_json::json!(["id"]));
    assert_eq!(result["rows"], serde_json::json!([[2]]));
}

#[tokio::test]
async fn test_websocket_e2e_connect_subscribe_query_notification() {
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
    let table = state.relational_db.get_table("users").unwrap();
    table
        .insert(vec![
            stalkdb_relational::Value::Int32(1),
            stalkdb_relational::Value::String("alice".to_string()),
        ])
        .unwrap();

    let state_for_rest = state.clone();
    let addr = start_ws_test_server(state).await;
    let url = format!("ws://{}/ws", addr);
    let (ws_stream, _) = connect_async(&url).await.expect("websocket connect");
    let (mut write, mut read) = ws_stream.split();

    write
        .send(Message::Text(
            serde_json::to_string(&WebSocketMessage::Subscribe {
                table: "users".to_string(),
                model_type: "relational".to_string(),
            })
            .unwrap(),
        ))
        .await
        .unwrap();

    let subscribed: WebSocketMessage = serde_json::from_str(&ws_recv_text(&mut read).await).unwrap();
    match subscribed {
        WebSocketMessage::Notification { event, table, .. } => {
            assert_eq!(event, "subscribed");
            assert_eq!(table, "users");
        }
        other => panic!("expected subscribed ack, got {:?}", other),
    }

    write
        .send(Message::Text(
            serde_json::to_string(&WebSocketMessage::Query {
                query: "SELECT id, name FROM users".to_string(),
            })
            .unwrap(),
        ))
        .await
        .unwrap();

    let query_resp: WebSocketMessage =
        serde_json::from_str(&ws_recv_text(&mut read).await).unwrap();
    match query_resp {
        WebSocketMessage::QueryResponse { data } => {
            assert_eq!(data["columns"], serde_json::json!(["id", "name"]));
            assert_eq!(data["rows"].as_array().unwrap().len(), 1);
        }
        other => panic!("expected QueryResponse, got {:?}", other),
    }

    let insert_body = serde_json::json!([{"id": 2, "name": "bob"}]);
    let app = create_router(state_for_rest);
    let rest_resp = app
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/v1/tables/users/rows")
                .header("content-type", "application/json")
                .body(Body::from(serde_json::to_string(&insert_body).unwrap()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(rest_resp.status(), StatusCode::OK);

    let push: WebSocketMessage = timeout(Duration::from_secs(2), async {
        serde_json::from_str(&ws_recv_text(&mut read).await).unwrap()
    })
    .await
    .expect("timed out waiting for insert notification");
    match push {
        WebSocketMessage::Notification { event, table, .. } => {
            assert_eq!(event, "insert");
            assert_eq!(table, "users");
        }
        other => panic!("expected insert notification, got {:?}", other),
    }
}

