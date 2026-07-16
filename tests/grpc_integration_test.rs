//! Integration тесты для gRPC API StalkDB

use stalkdb_api::grpc::{GrpcState, create_grpc_server};
use stalkdb_relational::Database;
use stalkdb_keyvalue::KeyValueStore;
use stalkdb_api::generated::stalkdb::{
    relational_service_client::RelationalServiceClient,
    key_value_service_client::KeyValueServiceClient,
    full_text_service_client::FullTextServiceClient,
    CreateTableRequest, ColumnDefinition, ListTablesRequest,
    InsertRowRequest, GetRowRequest, Value as ProtoValue,
    QueryRowsRequest, SqlRequest,
    SetRequest, GetRequest, DeleteRequest,
    IndexDocumentRequest, SearchRequest, DeleteDocumentRequest,
    value::Value as ProtoValueType,
};
use std::sync::Arc;
use tokio::net::TcpListener;
use std::net::SocketAddr;

/// Создать тестовый gRPC сервер
async fn create_test_grpc_server() -> (SocketAddr, tokio::task::JoinHandle<Result<(), Box<dyn std::error::Error + Send + Sync>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);

    let state = GrpcState::new(
        Arc::new(Database::new("test".to_string())),
        Arc::new(KeyValueStore::new("test".to_string())),
    );
    
    let server_handle = tokio::spawn(async move {
        create_grpc_server(state, addr).await
    });
    
    // Даём серверу время запуститься
    tokio::time::sleep(tokio::time::Duration::from_millis(300)).await;
    
    (addr, server_handle)
}

#[tokio::test]
async fn test_grpc_create_table() {
    let (addr, _server_handle) = create_test_grpc_server().await;
    
    let mut client = RelationalServiceClient::connect(format!("http://{}", addr))
        .await
        .unwrap();
    
    let request = tonic::Request::new(CreateTableRequest {
        name: "test_table".to_string(),
        columns: vec![
            ColumnDefinition {
                name: "id".to_string(),
                data_type: "Int32".to_string(),
                nullable: false,
            },
            ColumnDefinition {
                name: "name".to_string(),
                data_type: "String".to_string(),
                nullable: true,
            },
        ],
    });
    
    let response = client.create_table(request).await.unwrap();
    assert!(response.into_inner().success);
}

#[tokio::test]
async fn test_grpc_list_tables() {
    let (addr, _server_handle) = create_test_grpc_server().await;
    
    let mut client = RelationalServiceClient::connect(format!("http://{}", addr))
        .await
        .unwrap();
    
    // Сначала создаём таблицу
    let create_request = tonic::Request::new(CreateTableRequest {
        name: "test_table".to_string(),
        columns: vec![
            ColumnDefinition {
                name: "id".to_string(),
                data_type: "Int32".to_string(),
                nullable: false,
            },
        ],
    });
    
    client.create_table(create_request).await.unwrap();
    
    // Затем получаем список таблиц
    let list_request = tonic::Request::new(ListTablesRequest {});
    let response = client.list_tables(list_request).await.unwrap();
    let tables = response.into_inner().tables;
    
    assert!(tables.contains(&"test_table".to_string()));
}

#[tokio::test]
async fn test_grpc_insert_get_row() {
    let (addr, _server_handle) = create_test_grpc_server().await;
    
    let mut client = RelationalServiceClient::connect(format!("http://{}", addr))
        .await
        .unwrap();
    
    // Создаём таблицу
    let create_request = tonic::Request::new(CreateTableRequest {
        name: "users".to_string(),
        columns: vec![
            ColumnDefinition {
                name: "id".to_string(),
                data_type: "Int32".to_string(),
                nullable: false,
            },
            ColumnDefinition {
                name: "name".to_string(),
                data_type: "String".to_string(),
                nullable: true,
            },
        ],
    });
    
    client.create_table(create_request).await.unwrap();
    
    // Вставляем строку
    let insert_request = tonic::Request::new(InsertRowRequest {
        table_name: "users".to_string(),
        values: vec![
            ProtoValue {
                value: Some(ProtoValueType::Int32Value(1)),
            },
            ProtoValue {
                value: Some(ProtoValueType::StringValue("Alice".to_string())),
            },
        ],
    });
    
    let insert_response = client.insert_row(insert_request).await.unwrap();
    let row_id = insert_response.into_inner().row_id;
    
    // Получаем строку
    let get_request = tonic::Request::new(GetRowRequest {
        table_name: "users".to_string(),
        row_id,
    });
    
    let get_response = client.get_row(get_request).await.unwrap();
    let response = get_response.into_inner();
    
    assert!(response.success);
    assert_eq!(response.values.len(), 2);
}

#[tokio::test]
async fn test_grpc_query_rows_with_filter() {
    let (addr, _server_handle) = create_test_grpc_server().await;

    let mut client = RelationalServiceClient::connect(format!("http://{}", addr))
        .await
        .unwrap();

    client
        .create_table(tonic::Request::new(CreateTableRequest {
            name: "items".to_string(),
            columns: vec![
                ColumnDefinition {
                    name: "id".to_string(),
                    data_type: "Int32".to_string(),
                    nullable: false,
                },
                ColumnDefinition {
                    name: "name".to_string(),
                    data_type: "String".to_string(),
                    nullable: true,
                },
            ],
        }))
        .await
        .unwrap();

    for (id, name) in [(1, "alpha"), (2, "beta"), (3, "gamma")] {
        client
            .insert_row(tonic::Request::new(InsertRowRequest {
                table_name: "items".to_string(),
                values: vec![
                    ProtoValue {
                        value: Some(ProtoValueType::Int32Value(id)),
                    },
                    ProtoValue {
                        value: Some(ProtoValueType::StringValue(name.to_string())),
                    },
                ],
            }))
            .await
            .unwrap();
    }

    let mut stream = client
        .query_rows(tonic::Request::new(QueryRowsRequest {
            table_name: "items".to_string(),
            filter: "id = 2".to_string(),
            limit: 0,
            offset: 0,
        }))
        .await
        .unwrap()
        .into_inner();

    let row = stream.message().await.unwrap().unwrap();
    assert_eq!(row.values.len(), 2);
    assert!(matches!(
        row.values[0].value,
        Some(ProtoValueType::Int32Value(2))
    ));
}

#[tokio::test]
async fn test_grpc_keyvalue_set_get() {
    let (addr, _server_handle) = create_test_grpc_server().await;
    
    let mut client = KeyValueServiceClient::connect(format!("http://{}", addr))
        .await
        .unwrap();
    
    // Устанавливаем значение
    let set_request = tonic::Request::new(SetRequest {
        table: "default".to_string(),
        key: "test_key".to_string(),
        value: Some(ProtoValue {
            value: Some(ProtoValueType::StringValue("test_value".to_string())),
        }),
        ttl: 0,
    });
    
    let set_response = client.set(set_request).await.unwrap();
    assert!(set_response.into_inner().success);
    
    // Получаем значение
    let get_request = tonic::Request::new(GetRequest {
        table: "default".to_string(),
        key: "test_key".to_string(),
    });
    
    let get_response = client.get(get_request).await.unwrap();
    let response = get_response.into_inner();
    
    assert!(response.success);
    assert!(response.value.is_some());
}

#[tokio::test]
async fn test_grpc_keyvalue_delete() {
    let (addr, _server_handle) = create_test_grpc_server().await;
    
    let mut client = KeyValueServiceClient::connect(format!("http://{}", addr))
        .await
        .unwrap();
    
    // Устанавливаем значение
    let set_request = tonic::Request::new(SetRequest {
        table: "default".to_string(),
        key: "delete_key".to_string(),
        value: Some(ProtoValue {
            value: Some(ProtoValueType::StringValue("to_delete".to_string())),
        }),
        ttl: 0,
    });
    
    client.set(set_request).await.unwrap();
    
    // Удаляем значение
    let delete_request = tonic::Request::new(DeleteRequest {
        table: "default".to_string(),
        key: "delete_key".to_string(),
    });
    
    let delete_response = client.delete(delete_request).await.unwrap();
    assert!(delete_response.into_inner().success);
    
    // Проверяем, что значение удалено
    let get_request = tonic::Request::new(GetRequest {
        table: "default".to_string(),
        key: "delete_key".to_string(),
    });
    
    let get_response = client.get(get_request).await.unwrap();
    assert!(!get_response.into_inner().success);
}

#[tokio::test]
async fn test_grpc_fulltext_index_search() {
    let (addr, _server_handle) = create_test_grpc_server().await;
    
    let mut client = FullTextServiceClient::connect(format!("http://{}", addr))
        .await
        .unwrap();
    
    // Индексируем документ
    let index_request = tonic::Request::new(IndexDocumentRequest {
        index_name: "test_index".to_string(),
        document_id: "doc1".to_string(),
        fields: vec![
            ("title".to_string(), "Test Document".to_string()),
            ("content".to_string(), "This is a test document for full-text search".to_string()),
        ].into_iter().collect(),
        metadata: std::collections::HashMap::new(),
    });
    
    let index_response = client.index_document(index_request).await.unwrap();
    assert!(index_response.into_inner().success);
    
    // Выполняем поиск
    let search_request = tonic::Request::new(SearchRequest {
        index_name: "test_index".to_string(),
        query: "test document".to_string(),
        limit: 10,
        offset: 0,
    });
    
    let mut stream = client.search(search_request).await.unwrap().into_inner();
    
    // Получаем первый результат из стрима
    let first_result = stream.message().await.unwrap();
    assert!(first_result.is_some());
}

#[tokio::test]
async fn test_grpc_fulltext_search_pagination() {
    let (addr, _server_handle) = create_test_grpc_server().await;

    let mut client = FullTextServiceClient::connect(format!("http://{}", addr))
        .await
        .unwrap();

    for i in 1..=3 {
        let index_request = tonic::Request::new(IndexDocumentRequest {
            index_name: "page_index".to_string(),
            document_id: format!("doc{}", i),
            fields: vec![
                ("title".to_string(), format!("Document {}", i)),
                ("content".to_string(), "pagination test content".to_string()),
            ]
            .into_iter()
            .collect(),
            metadata: std::collections::HashMap::new(),
        });
        client.index_document(index_request).await.unwrap();
    }

    let search_request = tonic::Request::new(SearchRequest {
        index_name: "page_index".to_string(),
        query: "pagination".to_string(),
        limit: 1,
        offset: 0,
    });

    let mut stream = client.search(search_request).await.unwrap().into_inner();
    let page = stream.message().await.unwrap().unwrap();
    assert_eq!(page.results.len(), 1);
    assert!(page.has_more);

    let search_request = tonic::Request::new(SearchRequest {
        index_name: "page_index".to_string(),
        query: "pagination".to_string(),
        limit: 10,
        offset: 2,
    });
    let mut stream = client.search(search_request).await.unwrap().into_inner();
    let page = stream.message().await.unwrap().unwrap();
    assert_eq!(page.results.len(), 1);
    assert!(!page.has_more);
}

#[tokio::test]
async fn test_grpc_fulltext_delete_document() {
    let (addr, _server_handle) = create_test_grpc_server().await;
    
    let mut client = FullTextServiceClient::connect(format!("http://{}", addr))
        .await
        .unwrap();
    
    // Индексируем документ
    let index_request = tonic::Request::new(IndexDocumentRequest {
        index_name: "test_index".to_string(),
        document_id: "doc_to_delete".to_string(),
        fields: vec![
            ("content".to_string(), "Document to delete".to_string()),
        ].into_iter().collect(),
        metadata: std::collections::HashMap::new(),
    });
    
    client.index_document(index_request).await.unwrap();
    
    // Удаляем документ
    let delete_request = tonic::Request::new(DeleteDocumentRequest {
        index_name: "test_index".to_string(),
        document_id: "doc_to_delete".to_string(),
    });
    
    let delete_response = client.delete_document(delete_request).await.unwrap();
    assert!(delete_response.into_inner().success);
}

#[tokio::test]
async fn test_grpc_index_document_metadata() {
    let state = GrpcState::new(
        Arc::new(Database::new("test".to_string())),
        Arc::new(KeyValueStore::new("test".to_string())),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    drop(listener);

    let server_handle = tokio::spawn({
        let state = state.clone();
        async move { create_grpc_server(state, addr).await }
    });
    tokio::time::sleep(tokio::time::Duration::from_millis(300)).await;

    let mut client = FullTextServiceClient::connect(format!("http://{}", addr))
        .await
        .unwrap();

    let index_request = tonic::Request::new(IndexDocumentRequest {
        index_name: "meta_index".to_string(),
        document_id: "doc_meta".to_string(),
        fields: vec![("content".to_string(), "metadata grpc test".to_string())]
            .into_iter()
            .collect(),
        metadata: vec![
            ("author".to_string(), "Alice".to_string()),
            ("tags".to_string(), r#"["rust","db"]"#.to_string()),
        ]
        .into_iter()
        .collect(),
    });
    let index_response = client.index_document(index_request).await.unwrap();
    assert!(index_response.into_inner().success);

    let indexes = state.fulltext_indexes.read().await;
    let index = indexes.get("meta_index").expect("index should exist");
    let doc = index
        .get_document("doc_meta")
        .expect("get_document should succeed")
        .expect("document should be indexed");
    assert_eq!(
        doc.metadata.get("author"),
        Some(&serde_json::json!("Alice"))
    );
    assert_eq!(
        doc.metadata.get("tags"),
        Some(&serde_json::json!(["rust", "db"]))
    );

    drop(server_handle);
}

#[tokio::test]
async fn test_grpc_execute_sql_subquery_in_from() {
    let (addr, _server_handle) = create_test_grpc_server().await;

    let mut client = RelationalServiceClient::connect(format!("http://{}", addr))
        .await
        .unwrap();

    client
        .create_table(tonic::Request::new(CreateTableRequest {
            name: "users".to_string(),
            columns: vec![
                ColumnDefinition {
                    name: "id".to_string(),
                    data_type: "Int32".to_string(),
                    nullable: false,
                },
                ColumnDefinition {
                    name: "name".to_string(),
                    data_type: "String".to_string(),
                    nullable: true,
                },
            ],
        }))
        .await
        .unwrap();

    for (id, name) in [(1, "alice"), (2, "bob")] {
        client
            .insert_row(tonic::Request::new(InsertRowRequest {
                table_name: "users".to_string(),
                values: vec![
                    ProtoValue {
                        value: Some(ProtoValueType::Int32Value(id)),
                    },
                    ProtoValue {
                        value: Some(ProtoValueType::StringValue(name.to_string())),
                    },
                ],
            }))
            .await
            .unwrap();
    }

    let mut stream = client
        .execute_sql(tonic::Request::new(SqlRequest {
            query: "SELECT id FROM (SELECT id, name FROM users) sq WHERE id = 2".to_string(),
        }))
        .await
        .unwrap()
        .into_inner();

    let response = stream.message().await.unwrap().unwrap();
    assert_eq!(response.rows.len(), 1);
    assert!(matches!(
        response.rows[0].values[0].value,
        Some(ProtoValueType::Int32Value(2))
    ));
    assert!(!response.has_more);
}

