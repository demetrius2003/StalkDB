//! WebSocket API для StalkDB

use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::response::Response;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::Arc;
use tokio::sync::broadcast;
use tracing::{error, info};

use crate::rest::RestApiState;
use crate::router::{Query, QueryRouter};

/// Сообщение WebSocket
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum WebSocketMessage {
    /// Подписка на изменения таблицы
    Subscribe {
        table: String,
        #[serde(rename = "model")]
        model_type: String, // "relational", "keyvalue", "fulltext"
    },
    /// Отписка от изменений
    Unsubscribe {
        table: String,
    },
    /// Запрос данных
    Query {
        query: String,
    },
    /// Уведомление об изменении
    Notification {
        event: String, // "insert", "update", "delete"
        table: String,
        data: serde_json::Value,
    },
    /// Ответ на запрос
    QueryResponse {
        data: serde_json::Value,
    },
    /// Ошибка
    Error {
        message: String,
    },
}

/// Канал для broadcast уведомлений
pub type NotificationChannel = broadcast::Sender<WebSocketMessage>;

/// Ключ подписки (модель + таблица/индекс)
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct SubscriptionKey {
    model_type: String,
    table: String,
}

/// Активные подписки одного WebSocket-соединения
#[derive(Default)]
struct SubscriptionSet {
    active: HashSet<SubscriptionKey>,
}

/// Создать канал уведомлений
pub fn create_notification_channel() -> NotificationChannel {
    broadcast::channel(1000).0
}

/// Обработчик WebSocket соединения
pub async fn websocket_handler(
    ws: WebSocketUpgrade,
    State(state): State<RestApiState>,
) -> Response {
    ws.on_upgrade(|socket| handle_socket(socket, state))
}

/// Выполнить SQL/комбинированный запрос через `QueryRouter` (REST/gRPC parity).
pub async fn execute_websocket_query(
    state: &RestApiState,
    query: &str,
) -> Result<serde_json::Value, String> {
    let router = match &state.query_router {
        Some(r) => Arc::clone(r),
        None => Arc::new(QueryRouter::new(state.clone())),
    };

    let query_type = router.detect_query_type(query).await;
    let result = router
        .route(Query {
            query_type,
            content: query.to_string(),
        })
        .await
        .map_err(|e| e.to_string())?;

    Ok(serde_json::json!({
        "rows": result.rows,
        "columns": result.columns,
    }))
}

/// Обработка WebSocket соединения
async fn handle_socket(socket: WebSocket, state: RestApiState) {
    let (mut sender, mut receiver) = socket.split();

    let (local_tx, mut local_rx) = broadcast::channel::<WebSocketMessage>(1000);
    let subscriptions = Arc::new(tokio::sync::RwLock::new(SubscriptionSet::default()));
    let subs_for_send = Arc::clone(&subscriptions);
    let mut global_rx = state.ws_notifications.as_ref().map(|c| c.subscribe());

    let send_task = tokio::spawn(async move {
        loop {
            tokio::select! {
                msg = local_rx.recv() => {
                    match msg {
                        Ok(m) => {
                            let json_msg = serde_json::to_string(&m).unwrap_or_else(|_| "{}".to_string());
                            if sender.send(Message::Text(json_msg)).await.is_err() {
                                break;
                            }
                        }
                        Err(broadcast::error::RecvError::Closed) => break,
                        Err(broadcast::error::RecvError::Lagged(_)) => {}
                    }
                }
                msg = async {
                    match global_rx.as_mut() {
                        Some(rx) => rx.recv().await,
                        None => std::future::pending().await,
                    }
                } => {
                    match msg {
                        Ok(msg) => {
                            if let WebSocketMessage::Notification { ref table, ref data, .. } = msg {
                                let model = data
                                    .get("model")
                                    .and_then(|v| v.as_str())
                                    .unwrap_or("relational");
                                let key = SubscriptionKey {
                                    model_type: model.to_string(),
                                    table: table.clone(),
                                };
                                let subs = subs_for_send.read().await;
                                if subs.active.contains(&key) {
                                    let json_msg = serde_json::to_string(&msg)
                                        .unwrap_or_else(|_| "{}".to_string());
                                    if sender.send(Message::Text(json_msg)).await.is_err() {
                                        break;
                                    }
                                }
                            }
                        }
                        Err(broadcast::error::RecvError::Closed) => break,
                        Err(broadcast::error::RecvError::Lagged(_)) => {}
                    }
                }
            }
        }
    });

    while let Some(Ok(msg)) = receiver.next().await {
        match msg {
            Message::Text(text) => {
                if let Err(e) =
                    handle_message(&text, &state, &local_tx, &subscriptions).await
                {
                    error!("Error handling WebSocket message: {}", e);
                    let error_msg = WebSocketMessage::Error {
                        message: e.to_string(),
                    };
                    let _ = local_tx.send(error_msg);
                }
            }
            Message::Close(_) => {
                info!("WebSocket connection closed");
                break;
            }
            _ => {}
        }
    }

    send_task.abort();
}

/// Обработать входящее сообщение
async fn handle_message(
    text: &str,
    state: &RestApiState,
    tx: &NotificationChannel,
    subscriptions: &Arc<tokio::sync::RwLock<SubscriptionSet>>,
) -> Result<(), Box<dyn std::error::Error>> {
    let msg: WebSocketMessage = serde_json::from_str(text)?;

    match msg {
        WebSocketMessage::Subscribe { table, model_type } => {
            info!("WebSocket subscription: {} to {}", model_type, table);
            subscriptions.write().await.active.insert(SubscriptionKey {
                model_type: model_type.clone(),
                table: table.clone(),
            });
            let response = WebSocketMessage::Notification {
                event: "subscribed".to_string(),
                table,
                data: serde_json::json!({
                    "status": "ok",
                    "model": model_type,
                }),
            };
            tx.send(response)?;
        }
        WebSocketMessage::Unsubscribe { table } => {
            info!("WebSocket unsubscription: {}", table);
            subscriptions
                .write()
                .await
                .active
                .retain(|key| key.table != table);
            let response = WebSocketMessage::Notification {
                event: "unsubscribed".to_string(),
                table,
                data: serde_json::json!({"status": "ok"}),
            };
            tx.send(response)?;
        }
        WebSocketMessage::Query { query } => {
            match execute_websocket_query(state, &query).await {
                Ok(data) => {
                    let response = WebSocketMessage::QueryResponse { data };
                    tx.send(response)?;
                }
                Err(message) => {
                    tx.send(WebSocketMessage::Error { message })?;
                }
            }
        }
        _ => {
            return Err("Unsupported message type".into());
        }
    }

    Ok(())
}

/// Отправить уведомление об изменении (глобальный broadcast)
pub fn broadcast_data_change(
    channel: &NotificationChannel,
    event: &str,
    table: &str,
    model_type: &str,
    payload: serde_json::Value,
) {
    let data = serde_json::json!({
        "model": model_type,
        "payload": payload,
    });
    let _ = channel.send(WebSocketMessage::Notification {
        event: event.to_string(),
        table: table.to_string(),
        data,
    });
}

/// Отправить уведомление об изменении
pub async fn send_notification(
    channel: &NotificationChannel,
    event: &str,
    table: &str,
    data: serde_json::Value,
) -> Result<(), Box<dyn std::error::Error>> {
    let msg = WebSocketMessage::Notification {
        event: event.to_string(),
        table: table.to_string(),
        data,
    };

    channel.send(msg)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalkdb_keyvalue::KeyValueStore;
    use stalkdb_relational::{Column, DataType, Database, TableSchema, Value};
    use tokio::sync::RwLock;

    #[test]
    fn test_websocket_message_serialization() {
        let msg = WebSocketMessage::Subscribe {
            table: "test_table".to_string(),
            model_type: "relational".to_string(),
        };

        let json = serde_json::to_string(&msg).unwrap();
        assert!(json.contains("test_table"));
        assert!(json.contains("relational"));
    }

    #[tokio::test]
    async fn test_notification_channel() {
        let (tx, mut rx) = broadcast::channel::<WebSocketMessage>(10);

        let msg = WebSocketMessage::Notification {
            event: "insert".to_string(),
            table: "test".to_string(),
            data: serde_json::json!({"id": 1}),
        };

        tx.send(msg.clone()).unwrap();

        let received = rx.recv().await.unwrap();
        match (received, msg) {
            (
                WebSocketMessage::Notification {
                    event: e1,
                    table: t1,
                    ..
                },
                WebSocketMessage::Notification {
                    event: e2,
                    table: t2,
                    ..
                },
            ) => {
                assert_eq!(e1, e2);
                assert_eq!(t1, t2);
            }
            _ => panic!("Messages don't match"),
        }
    }

    #[tokio::test]
    async fn test_execute_websocket_query_select() {
        let db = Arc::new(Database::new("ws_test".to_string()));
        let schema = TableSchema::new(
            "users".to_string(),
            vec![
                Column::new("id".to_string(), DataType::Int32),
                Column::new("name".to_string(), DataType::String(None)),
            ],
        );
        db.create_table(schema).unwrap();
        let table = db.get_table("users").unwrap();
        table
            .insert(vec![Value::Int32(1), Value::String("Alice".to_string())])
            .unwrap();

        let state = RestApiState::with_stores(
            db,
            Arc::new(KeyValueStore::new("ws_test".to_string())),
        );

        let data = execute_websocket_query(&state, "SELECT id, name FROM users")
            .await
            .unwrap();
        let rows = data["rows"].as_array().unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(data["columns"], serde_json::json!(["id", "name"]));
    }

    #[tokio::test]
    async fn test_handle_message_query_and_subscribe() {
        let db = Arc::new(Database::new("ws_msg_test".to_string()));
        let state = RestApiState::with_stores(
            db,
            Arc::new(KeyValueStore::new("ws_msg_test".to_string())),
        );
        let (tx, mut rx) = broadcast::channel::<WebSocketMessage>(8);
        let subs = Arc::new(tokio::sync::RwLock::new(SubscriptionSet::default()));

        let subscribe_json = r#"{"type":"Subscribe","table":"users","model":"relational"}"#;
        handle_message(subscribe_json, &state, &tx, &subs)
            .await
            .unwrap();
        match rx.recv().await.unwrap() {
            WebSocketMessage::Notification { event, .. } => assert_eq!(event, "subscribed"),
            _ => panic!("expected subscribed notification"),
        }
        assert_eq!(subs.read().await.active.len(), 1);

        let schema = TableSchema::new(
            "t".to_string(),
            vec![Column::new("id".to_string(), DataType::Int32)],
        );
        state.relational_db.create_table(schema).unwrap();
        state
            .relational_db
            .get_table("t")
            .unwrap()
            .insert(vec![Value::Int32(42)])
            .unwrap();

        let query_json = r#"{"type":"Query","query":"SELECT id FROM t"}"#;
        handle_message(query_json, &state, &tx, &subs)
            .await
            .unwrap();
        match rx.recv().await.unwrap() {
            WebSocketMessage::QueryResponse { data } => {
                assert_eq!(data["rows"].as_array().unwrap().len(), 1);
            }
            other => panic!("expected QueryResponse, got {:?}", other),
        }
    }

    #[tokio::test]
    async fn test_broadcast_data_change_to_subscriber() {
        let db = Arc::new(Database::new("ws_push_test".to_string()));
        let channel = create_notification_channel();
        let state = RestApiState {
            relational_db: db,
            keyvalue_store: Arc::new(KeyValueStore::new("ws_push_test".to_string())),
            fulltext_indexes: Arc::new(RwLock::new(std::collections::HashMap::new())),
            transaction_manager: Arc::new(stalkdb_core::transaction::TransactionManager::new()),
            health_manager: Arc::new(stalkdb_core::health::HealthManager::new("test".to_string())),
            metrics: Arc::new(stalkdb_core::logging::Metrics::new()),
            query_router: None,
            ws_notifications: Some(channel.clone()),
        };

        let (local_tx, mut local_rx) = broadcast::channel::<WebSocketMessage>(8);
        let subs = Arc::new(tokio::sync::RwLock::new(SubscriptionSet::default()));
        let mut global_rx = channel.subscribe();

        handle_message(
            r#"{"type":"Subscribe","table":"users","model":"relational"}"#,
            &state,
            &local_tx,
            &subs,
        )
        .await
        .unwrap();
        let _ = local_rx.recv().await;

        broadcast_data_change(
            &channel,
            "insert",
            "users",
            "relational",
            serde_json::json!({"affected_rows": 1}),
        );

        match global_rx.recv().await.unwrap() {
            WebSocketMessage::Notification { event, table, .. } => {
                assert_eq!(event, "insert");
                assert_eq!(table, "users");
            }
            other => panic!("expected insert notification, got {:?}", other),
        }
    }
}
