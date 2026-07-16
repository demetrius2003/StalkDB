//! gRPC сервисы для StalkDB

use tonic::{Request, Response, Status};
use std::sync::Arc;
use tokio_stream::wrappers::ReceiverStream;

use crate::grpc::GrpcState;
use crate::router::{Query, QueryRouter};
use crate::filter_util::parse_table_filter;
use crate::generated::stalkdb;
use crate::generated::stalkdb::{
    CreateTableRequest, CreateTableResponse, ListTablesRequest, ListTablesResponse,
    GetTableRequest, GetTableResponse, DropTableRequest, DropTableResponse,
    InsertRowRequest, InsertRowResponse, GetRowRequest, GetRowResponse,
    UpdateRowRequest, UpdateRowResponse, DeleteRowRequest, DeleteRowResponse,
    QueryRowsRequest, QueryRowsResponse, SqlRequest, SqlResponse, RowData,
    SetRequest, SetResponse, GetRequest, GetResponse, DeleteRequest, DeleteResponse,
    BatchRequest, BatchResponse, BatchResult,
    RangeRequest, RangeResponse,
    IndexDocumentRequest, IndexDocumentResponse, SearchRequest, SearchResponse,
    SearchResult, DeleteDocumentRequest, DeleteDocumentResponse,
    Value, ColumnDefinition,
};
use crate::generated::stalkdb::relational_service_server::RelationalService;
use crate::generated::stalkdb::key_value_service_server::KeyValueService;
use crate::generated::stalkdb::full_text_service_server::FullTextService;
use crate::generated::stalkdb::transaction_service_server::TransactionService;
use crate::generated::stalkdb::{
    BeginTransactionRequest, BeginTransactionResponse,
    CommitTransactionRequest, CommitTransactionResponse,
    RollbackTransactionRequest, RollbackTransactionResponse,
    GetTransactionStatusRequest, GetTransactionStatusResponse,
    IsolationLevel as ProtoIsolationLevel, TransactionStatus as ProtoTransactionStatus,
};
use stalkdb_relational::{DataType, Value as RelValue};
use stalkdb_keyvalue::KeyValue;
use stalkdb_fulltext::{FullTextIndex, Document};
use stalkdb_core::transaction::{IsolationLevel, TransactionState};

/// Relational Service Implementation
pub struct RelationalServiceImpl {
    pub state: Arc<GrpcState>,
}

impl RelationalServiceImpl {
    pub fn new(state: GrpcState) -> Self {
        Self {
            state: Arc::new(state),
        }
    }
}

#[tonic::async_trait]
impl RelationalService for RelationalServiceImpl {
    async fn create_table(
        &self,
        request: Request<CreateTableRequest>,
    ) -> Result<Response<CreateTableResponse>, Status> {
        let req = request.into_inner();
        
        let mut columns = Vec::new();
        for col_def in req.columns {
            let data_type = string_to_data_type(&col_def.data_type)
                .map_err(|e| Status::invalid_argument(format!("Invalid data type: {}", e)))?;
            
            columns.push(stalkdb_relational::Column {
                name: col_def.name,
                data_type,
                nullable: col_def.nullable,
                default: None,
                primary_key: false,
                unique: false,
            });
        }
        
        let schema = stalkdb_relational::TableSchema::new(req.name.clone(), columns);
        match self.state.relational_db.create_table(schema) {
            Ok(_) => Ok(Response::new(CreateTableResponse {
                success: true,
                message: format!("Table '{}' created successfully", req.name),
            })),
            Err(e) => Err(Status::internal(format!("Failed to create table: {}", e))),
        }
    }

    async fn list_tables(
        &self,
        _request: Request<ListTablesRequest>,
    ) -> Result<Response<ListTablesResponse>, Status> {
        let tables = self.state.relational_db.list_tables()
            .map_err(|e| Status::internal(format!("Failed to list tables: {}", e)))?;
        Ok(Response::new(ListTablesResponse {
            tables,
        }))
    }

    async fn get_table(
        &self,
        request: Request<GetTableRequest>,
    ) -> Result<Response<GetTableResponse>, Status> {
        let req = request.into_inner();
        
        match self.state.relational_db.get_table(&req.name) {
            Ok(table) => {
                let schema = table.schema();
                let mut columns = Vec::new();
                
                for col in &schema.columns {
                    columns.push(ColumnDefinition {
                        name: col.name.clone(),
                        data_type: data_type_to_string(&col.data_type),
                        nullable: col.nullable,
                    });
                }
                
                let row_count = table.len()
                    .map_err(|e| Status::internal(format!("Failed to get row count: {}", e)))?;
                
                Ok(Response::new(GetTableResponse {
                    name: req.name,
                    columns,
                    row_count: row_count as i64,
                }))
            }
            Err(e) => Err(Status::not_found(format!("Table not found: {}", e))),
        }
    }

    async fn drop_table(
        &self,
        request: Request<DropTableRequest>,
    ) -> Result<Response<DropTableResponse>, Status> {
        let req = request.into_inner();
        
        match self.state.relational_db.drop_table(&req.name) {
            Ok(_) => Ok(Response::new(DropTableResponse {
                success: true,
                message: format!("Table '{}' dropped successfully", req.name),
            })),
            Err(e) => Err(Status::internal(format!("Failed to drop table: {}", e))),
        }
    }

    async fn insert_row(
        &self,
        request: Request<InsertRowRequest>,
    ) -> Result<Response<InsertRowResponse>, Status> {
        let req = request.into_inner();
        
        let mut values = Vec::new();
        for proto_value in req.values {
            match proto_to_relational_value(&proto_value) {
                Ok(val) => values.push(val),
                Err(e) => return Err(Status::invalid_argument(format!("Invalid value: {}", e))),
            }
        }
        
        match self.state.relational_db.get_table(&req.table_name) {
            Ok(table) => {
                match table.insert(values) {
                    Ok(row_id) => Ok(Response::new(InsertRowResponse {
                        success: true,
                        row_id: row_id as i64,
                        message: "Row inserted successfully".to_string(),
                    })),
                    Err(e) => Err(Status::internal(format!("Failed to insert row: {}", e))),
                }
            }
            Err(e) => Err(Status::not_found(format!("Table not found: {}", e))),
        }
    }

    async fn get_row(
        &self,
        request: Request<GetRowRequest>,
    ) -> Result<Response<GetRowResponse>, Status> {
        let req = request.into_inner();
        
        match self.state.relational_db.get_table(&req.table_name) {
            Ok(table) => {
                match table.get(req.row_id as u64) {
                    Ok(Some(row)) => {
                        let mut proto_values = Vec::new();
                        for value in &row.values {
                            proto_values.push(relational_value_to_proto(value));
                        }
                        
                        Ok(Response::new(GetRowResponse {
                            success: true,
                            values: proto_values,
                        }))
                    }
                    Ok(None) => Err(Status::not_found("Row not found")),
                    Err(e) => Err(Status::internal(format!("Failed to get row: {}", e))),
                }
            }
            Err(e) => Err(Status::not_found(format!("Table not found: {}", e))),
        }
    }

    async fn update_row(
        &self,
        request: Request<UpdateRowRequest>,
    ) -> Result<Response<UpdateRowResponse>, Status> {
        let req = request.into_inner();
        
        match self.state.relational_db.get_table(&req.table_name) {
            Ok(table) => {
                let schema = table.schema();
                let mut update_values = std::collections::HashMap::new();
                
                // Сопоставляем значения с колонками по порядку
                for (idx, proto_value) in req.values.iter().enumerate() {
                    if idx < schema.columns.len() {
                        let column_name = schema.columns[idx].name.clone();
                        match proto_to_relational_value(proto_value) {
                            Ok(val) => {
                                update_values.insert(column_name, val);
                            }
                            Err(e) => return Err(Status::invalid_argument(format!("Invalid value: {}", e))),
                        }
                    }
                }
                
                match table.update(req.row_id as u64, update_values) {
                    Ok(_) => Ok(Response::new(UpdateRowResponse {
                        success: true,
                        message: "Row updated successfully".to_string(),
                    })),
                    Err(e) => Err(Status::internal(format!("Failed to update row: {}", e))),
                }
            }
            Err(e) => Err(Status::not_found(format!("Table not found: {}", e))),
        }
    }

    async fn delete_row(
        &self,
        request: Request<DeleteRowRequest>,
    ) -> Result<Response<DeleteRowResponse>, Status> {
        let req = request.into_inner();
        
        match self.state.relational_db.get_table(&req.table_name) {
            Ok(table) => {
                match table.delete(req.row_id as u64) {
                    Ok(_) => Ok(Response::new(DeleteRowResponse {
                        success: true,
                        message: "Row deleted successfully".to_string(),
                    })),
                    Err(e) => Err(Status::internal(format!("Failed to delete row: {}", e))),
                }
            }
            Err(e) => Err(Status::not_found(format!("Table not found: {}", e))),
        }
    }

    type QueryRowsStream = ReceiverStream<Result<QueryRowsResponse, Status>>;

    async fn query_rows(
        &self,
        request: Request<QueryRowsRequest>,
    ) -> Result<Response<<RelationalServiceImpl as RelationalService>::QueryRowsStream>, Status> {
        let req = request.into_inner();

        match self.state.relational_db.get_table(&req.table_name) {
            Ok(table) => {
                let table = table.clone();
                let filter = parse_table_filter(
                    &req.table_name,
                    &req.filter,
                    table.schema().clone(),
                );
                let limit = if req.limit > 0 {
                    req.limit as usize
                } else {
                    usize::MAX
                };
                let offset = if req.offset > 0 {
                    req.offset as usize
                } else {
                    0
                };
                let (tx, rx) = tokio::sync::mpsc::channel(128);

                tokio::spawn(async move {
                    let rows = match table.select(filter.as_ref()) {
                        Ok(rows) => rows,
                        Err(e) => {
                            let _ = tx
                                .send(Err(Status::internal(format!("Failed to query rows: {}", e))))
                                .await;
                            return;
                        }
                    };

                    for row in rows.iter().skip(offset).take(limit) {
                        let proto_values: Vec<Value> = row
                            .values
                            .iter()
                            .map(relational_value_to_proto)
                            .collect();

                        if tx
                            .send(Ok(QueryRowsResponse {
                                values: proto_values,
                            }))
                            .await
                            .is_err()
                        {
                            break;
                        }
                    }
                });

                Ok(Response::new(ReceiverStream::new(rx)))
            }
            Err(e) => Err(Status::not_found(format!("Table not found: {}", e))),
        }
    }

    type ExecuteSQLStream = ReceiverStream<Result<SqlResponse, Status>>;

    async fn execute_sql(
        &self,
        request: Request<SqlRequest>,
    ) -> Result<Response<<RelationalServiceImpl as RelationalService>::ExecuteSQLStream>, Status> {
        let req = request.into_inner();
        let state = self.state.clone();
        let (tx, rx) = tokio::sync::mpsc::channel(128);

        tokio::spawn(async move {
            let router = QueryRouter::new(state.rest_state());
            let query_type = router.detect_query_type(&req.query).await;
            let query = Query {
                query_type,
                content: req.query,
            };

            match router.route(query).await {
                Ok(result) => {
                    let proto_rows: Vec<RowData> = result
                        .rows
                        .iter()
                        .map(|row| RowData {
                            values: row.iter().map(json_value_to_proto).collect(),
                        })
                        .collect();
                    let _ = tx
                        .send(Ok(SqlResponse {
                            rows: proto_rows,
                            has_more: false,
                        }))
                        .await;
                }
                Err(e) => {
                    let _ = tx.send(Err(Status::internal(e.to_string()))).await;
                }
            }
        });

        Ok(Response::new(ReceiverStream::new(rx)))
    }
}

/// Key-Value Service Implementation
pub struct KeyValueServiceImpl {
    pub state: Arc<GrpcState>,
}

impl KeyValueServiceImpl {
    pub fn new(state: GrpcState) -> Self {
        Self {
            state: Arc::new(state),
        }
    }
}

#[tonic::async_trait]
impl KeyValueService for KeyValueServiceImpl {
    async fn set(
        &self,
        request: Request<SetRequest>,
    ) -> Result<Response<SetResponse>, Status> {
        let req = request.into_inner();
        let table_name = if req.table.is_empty() { "default".to_string() } else { req.table };
        
        let table = match self.state.keyvalue_store.get_table(&table_name) {
            Ok(table) => table,
            Err(_) => {
                self.state
                    .keyvalue_store
                    .create_table(table_name.clone())
                    .map_err(|e| Status::internal(format!("Failed to create table: {}", e)))?;
                self.state
                    .keyvalue_store
                    .get_table(&table_name)
                    .map_err(|e| Status::not_found(format!("Table '{}' not found: {}", table_name, e)))?
            }
        };

        let kv_value = match &req.value {
            Some(value) => proto_to_keyvalue(value)
                .map_err(|e| Status::invalid_argument(format!("Invalid value: {}", e)))?,
            None => return Err(Status::invalid_argument("Value is required")),
        };

        let result = if req.ttl > 0 {
            table.set_with_ttl(req.key, kv_value, req.ttl as u64)
        } else {
            table.set(req.key, kv_value)
        };

        match result {
            Ok(_) => Ok(Response::new(SetResponse {
                success: true,
                message: "Value set successfully".to_string(),
            })),
            Err(e) => Err(Status::internal(format!("Failed to set value: {}", e))),
        }
    }

    async fn get(
        &self,
        request: Request<GetRequest>,
    ) -> Result<Response<GetResponse>, Status> {
        let req = request.into_inner();
        let table_name = if req.table.is_empty() { "default".to_string() } else { req.table };
        
        match self.state.keyvalue_store.get_table(&table_name) {
            Ok(table) => {
                match table.get(&req.key) {
                    Ok(Some(value)) => {
                        Ok(Response::new(GetResponse {
                            success: true,
                            value: Some(keyvalue_to_proto(&value)),
                        }))
                    }
                    Ok(None) => Ok(Response::new(GetResponse {
                        success: false,
                        value: None,
                    })),
                    Err(e) => Err(Status::internal(format!("Failed to get value: {}", e))),
                }
            }
            Err(_) => Err(Status::not_found(format!("Table '{}' not found", table_name))),
        }
    }

    async fn delete(
        &self,
        request: Request<DeleteRequest>,
    ) -> Result<Response<DeleteResponse>, Status> {
        let req = request.into_inner();
        let table_name = if req.table.is_empty() { "default".to_string() } else { req.table };
        
        match self.state.keyvalue_store.get_table(&table_name) {
            Ok(table) => {
                match table.delete(&req.key) {
                    Ok(_) => Ok(Response::new(DeleteResponse {
                        success: true,
                        message: "Value deleted successfully".to_string(),
                    })),
                    Err(e) => Err(Status::internal(format!("Failed to delete value: {}", e))),
                }
            }
            Err(_) => Err(Status::not_found(format!("Table '{}' not found", table_name))),
        }
    }

    async fn batch(
        &self,
        request: Request<BatchRequest>,
    ) -> Result<Response<BatchResponse>, Status> {
        let req = request.into_inner();
        let table_name = if req.table.is_empty() { "default".to_string() } else { req.table };
        
        match self.state.keyvalue_store.get_table(&table_name) {
            Ok(table) => {
                let mut results = Vec::new();
                
                for op in req.operations {
                    let result = match op.operation.as_str() {
                        "set" => {
                            if let Some(value) = &op.value {
                                let kv_value = proto_to_keyvalue(value)
                                    .map_err(|e| Status::invalid_argument(format!("Invalid value: {}", e)))?;
                                
                                match table.set(op.key.clone(), kv_value) {
                                    Ok(_) => BatchResult {
                                        success: true,
                                        key: op.key,
                                        value: Some(value.clone()),
                                        error: String::new(),
                                    },
                                    Err(e) => BatchResult {
                                        success: false,
                                        key: op.key,
                                        value: None,
                                        error: format!("{}", e),
                                    },
                                }
                            } else {
                                BatchResult {
                                    success: false,
                                    key: op.key,
                                    value: None,
                                    error: "Value is required for set operation".to_string(),
                                }
                            }
                        }
                        "get" => {
                            match table.get(&op.key) {
                                Ok(Some(value)) => BatchResult {
                                    success: true,
                                    key: op.key,
                                    value: Some(keyvalue_to_proto(&value)),
                                    error: String::new(),
                                },
                                Ok(None) => BatchResult {
                                    success: false,
                                    key: op.key,
                                    value: None,
                                    error: "Key not found".to_string(),
                                },
                                Err(e) => BatchResult {
                                    success: false,
                                    key: op.key,
                                    value: None,
                                    error: format!("{}", e),
                                },
                            }
                        }
                        "delete" => {
                            match table.delete(&op.key) {
                                Ok(_) => BatchResult {
                                    success: true,
                                    key: op.key,
                                    value: None,
                                    error: String::new(),
                                },
                                Err(e) => BatchResult {
                                    success: false,
                                    key: op.key,
                                    value: None,
                                    error: format!("{}", e),
                                },
                            }
                        }
                        _ => BatchResult {
                            success: false,
                            key: op.key,
                            value: None,
                            error: format!("Unknown operation: {}", op.operation),
                        },
                    };
                    
                    results.push(result);
                }
                
                Ok(Response::new(BatchResponse { results }))
            }
            Err(_) => Err(Status::not_found(format!("Table '{}' not found", table_name))),
        }
    }

    type RangeStream = ReceiverStream<Result<RangeResponse, Status>>;

    async fn range(
        &self,
        request: Request<RangeRequest>,
    ) -> Result<Response<<KeyValueServiceImpl as KeyValueService>::RangeStream>, Status> {
        let req = request.into_inner();
        let table_name = if req.table.is_empty() { "default".to_string() } else { req.table };
        
        match self.state.keyvalue_store.get_table(&table_name) {
            Ok(table) => {
                let (tx, rx) = tokio::sync::mpsc::channel(128);
                
                tokio::spawn(async move {
                    let start = if req.start.is_empty() { None } else { Some(req.start.as_str()) };
                    let end = if req.end.is_empty() { None } else { Some(req.end.as_str()) };
                    
                    match table.range(start, end) {
                        Ok(keys) => {
                            let limit = if req.limit > 0 { req.limit as usize } else { usize::MAX };
                            
                            for key in keys.into_iter().take(limit) {
                                if let Ok(Some(value)) = table.get(&key) {
                                    if tx.send(Ok(RangeResponse {
                                        key: key.clone(),
                                        value: Some(keyvalue_to_proto(&value)),
                                    })).await.is_err() {
                                        break;
                                    }
                                }
                            }
                        }
                        Err(_) => {
                            let _ = tx.send(Err(Status::internal("Failed to get range"))).await;
                        }
                    }
                });
                
                Ok(Response::new(ReceiverStream::new(rx)))
            }
            Err(_) => Err(Status::not_found(format!("Table '{}' not found", table_name))),
        }
    }
}

/// Full-Text Service Implementation
pub struct FullTextServiceImpl {
    pub state: Arc<GrpcState>,
}

impl FullTextServiceImpl {
    pub fn new(state: GrpcState) -> Self {
        Self {
            state: Arc::new(state),
        }
    }
}

#[tonic::async_trait]
impl FullTextService for FullTextServiceImpl {
    async fn index_document(
        &self,
        request: Request<IndexDocumentRequest>,
    ) -> Result<Response<IndexDocumentResponse>, Status> {
        let req = request.into_inner();
        
        let mut indexes = self.state.fulltext_indexes.write().await;
        
        let index = indexes.entry(req.index_name.clone())
            .or_insert_with(|| Arc::new(FullTextIndex::new(req.index_name.clone())));
        
        let mut doc = Document::new(req.document_id.clone());
        for (key, value) in req.fields {
            doc = doc.with_field(key, value);
        }

        for (key, value) in req.metadata {
            let json_value = serde_json::from_str(&value)
                .unwrap_or_else(|_| serde_json::Value::String(value));
            doc = doc.with_metadata(key, json_value);
        }

        index.index_document(doc)
            .map_err(|e| Status::internal(format!("Failed to index document: {}", e)))?;
        
        Ok(Response::new(IndexDocumentResponse {
            success: true,
            message: "Document indexed successfully".to_string(),
        }))
    }

    type SearchStream = ReceiverStream<Result<SearchResponse, Status>>;

    async fn search(
        &self,
        request: Request<SearchRequest>,
    ) -> Result<Response<<FullTextServiceImpl as FullTextService>::SearchStream>, Status> {
        let req = request.into_inner();
        
        let indexes = self.state.fulltext_indexes.read().await;
        
        match indexes.get(&req.index_name) {
            Some(index) => {
                let (tx, rx) = tokio::sync::mpsc::channel(128);
                let index_clone = Arc::clone(index);
                
                tokio::spawn(async move {
                    use stalkdb_fulltext::search::search;
                    use stalkdb_fulltext::SearchQuery;
                    
                    let query = SearchQuery::new(req.query.clone());
                    let offset = if req.offset > 0 {
                        req.offset as usize
                    } else {
                        0
                    };
                    let limit = if req.limit > 0 { req.limit as usize } else { 100 };

                    match search(&index_clone, &query) {
                        Ok(results) => {
                            let total = results.len();
                            let page: Vec<_> = results
                                .into_iter()
                                .skip(offset)
                                .take(limit)
                                .collect();
                            let has_more = offset + page.len() < total;

                            let proto_results: Vec<SearchResult> = page
                                .iter()
                                .map(|result| {
                                    let highlights = result
                                        .highlights
                                        .iter()
                                        .map(|h| h.to_string())
                                        .collect();
                                    SearchResult {
                                        document_id: result.document_id.clone(),
                                        score: result.score,
                                        highlights,
                                    }
                                })
                                .collect();

                            let _ = tx
                                .send(Ok(SearchResponse {
                                    results: proto_results,
                                    has_more,
                                }))
                                .await;
                        }
                        Err(e) => {
                            let _ = tx.send(Err(Status::internal(format!("Search failed: {}", e)))).await;
                        }
                    }
                });
                
                Ok(Response::new(ReceiverStream::new(rx)))
            }
            None => Err(Status::not_found(format!("Index '{}' not found", req.index_name))),
        }
    }

    async fn delete_document(
        &self,
        request: Request<DeleteDocumentRequest>,
    ) -> Result<Response<DeleteDocumentResponse>, Status> {
        let req = request.into_inner();
        
        let indexes = self.state.fulltext_indexes.read().await;
        
        match indexes.get(&req.index_name) {
            Some(index) => {
                match index.remove_document(&req.document_id) {
                    Ok(deleted) => {
                        if deleted {
                            Ok(Response::new(DeleteDocumentResponse {
                                success: true,
                                message: format!("Document '{}' deleted successfully", req.document_id),
                            }))
                        } else {
                            Ok(Response::new(DeleteDocumentResponse {
                                success: false,
                                message: format!("Document '{}' not found", req.document_id),
                            }))
                        }
                    }
                    Err(e) => Err(Status::internal(format!("Failed to delete document: {}", e))),
                }
            }
            None => Err(Status::not_found(format!("Index '{}' not found", req.index_name))),
        }
    }
}

/// Конвертировать JSON-значение из QueryRouter в proto Value
fn json_value_to_proto(value: &serde_json::Value) -> Value {
    let proto_value = match value {
        serde_json::Value::Null => stalkdb::value::Value::StringValue("null".to_string()),
        serde_json::Value::Bool(b) => stalkdb::value::Value::BoolValue(*b),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                if (i32::MIN as i64..=i32::MAX as i64).contains(&i) {
                    stalkdb::value::Value::Int32Value(i as i32)
                } else {
                    stalkdb::value::Value::Int64Value(i)
                }
            } else if let Some(f) = n.as_f64() {
                stalkdb::value::Value::Float64Value(f)
            } else {
                stalkdb::value::Value::StringValue(n.to_string())
            }
        }
        serde_json::Value::String(s) => stalkdb::value::Value::StringValue(s.clone()),
        serde_json::Value::Array(_) | serde_json::Value::Object(_) => {
            stalkdb::value::Value::JsonValue(value.to_string())
        }
    };

    Value {
        value: Some(proto_value),
    }
}

/// Конвертировать proto Value в Relational Value
fn proto_to_relational_value(proto: &Value) -> Result<RelValue, String> {
    match &proto.value {
        Some(value) => match value {
            stalkdb::value::Value::Int32Value(v) => Ok(RelValue::Int32(*v)),
            stalkdb::value::Value::Int64Value(v) => Ok(RelValue::Int64(*v)),
            stalkdb::value::Value::Float32Value(v) => Ok(RelValue::Float32(*v)),
            stalkdb::value::Value::Float64Value(v) => Ok(RelValue::Float64(*v)),
            stalkdb::value::Value::StringValue(v) => Ok(RelValue::String(v.clone())),
            stalkdb::value::Value::BlobValue(v) => Ok(RelValue::Blob(v.clone())),
            stalkdb::value::Value::BoolValue(v) => Ok(RelValue::Boolean(*v)),
            stalkdb::value::Value::DatetimeValue(v) => {
                // Конвертируем Unix timestamp в DateTime
                use chrono::{Utc, TimeZone};
                let dt = Utc.timestamp_opt(*v, 0)
                    .single()
                    .ok_or_else(|| "Invalid timestamp".to_string())?;
                Ok(RelValue::DateTime(dt))
            }
            stalkdb::value::Value::JsonValue(v) => {
                serde_json::from_str(v)
                    .map(RelValue::Json)
                    .map_err(|e| format!("Invalid JSON: {}", e))
            }
        },
        None => Err("Value is empty".to_string()),
    }
}

/// Конвертировать Relational Value в proto Value
fn relational_value_to_proto(value: &RelValue) -> Value {
    use stalkdb_relational::Value as RV;
    
    let proto_value = match value {
        RV::Int32(v) => stalkdb::value::Value::Int32Value(*v),
        RV::Int64(v) => stalkdb::value::Value::Int64Value(*v),
        RV::Float32(v) => stalkdb::value::Value::Float32Value(*v),
        RV::Float64(v) => stalkdb::value::Value::Float64Value(*v),
        RV::String(v) => stalkdb::value::Value::StringValue(v.clone()),
        RV::Blob(v) => stalkdb::value::Value::BlobValue(v.clone()),
        RV::Boolean(v) => stalkdb::value::Value::BoolValue(*v),
        RV::DateTime(v) => stalkdb::value::Value::DatetimeValue(v.timestamp()),
        RV::Date(v) => stalkdb::value::Value::StringValue(v.format("%Y-%m-%d").to_string()),
        RV::Time(v) => stalkdb::value::Value::StringValue(v.format("%H:%M:%S%.3f").to_string()),
        RV::Json(v) => stalkdb::value::Value::JsonValue(serde_json::to_string(v).unwrap_or_else(|_| "{}".to_string())),
        RV::Array(v) => {
            // Конвертируем массив в JSON строку
            stalkdb::value::Value::JsonValue(serde_json::to_string(v).unwrap_or_else(|_| "[]".to_string()))
        }
        RV::Null => {
            // Для NULL возвращаем пустое значение или специальный маркер
            stalkdb::value::Value::StringValue("null".to_string())
        }
    };
    
    Value {
        value: Some(proto_value),
    }
}

/// Конвертировать proto Value в KeyValue
fn proto_to_keyvalue(proto: &Value) -> Result<KeyValue, String> {
    match &proto.value {
        Some(value) => match value {
            stalkdb::value::Value::Int32Value(v) => Ok(KeyValue::Int(*v)),
            stalkdb::value::Value::Int64Value(v) => Ok(KeyValue::Int64(*v)),
            stalkdb::value::Value::Float32Value(v) => Ok(KeyValue::Float(*v as f64)),
            stalkdb::value::Value::Float64Value(v) => Ok(KeyValue::Float(*v)),
            stalkdb::value::Value::StringValue(v) => Ok(KeyValue::String(v.clone())),
            stalkdb::value::Value::BlobValue(v) => Ok(KeyValue::Blob(v.clone())),
            stalkdb::value::Value::BoolValue(_v) => {
                // KeyValue не поддерживает Boolean напрямую, конвертируем в String
                Ok(KeyValue::String("true".to_string()))
            }
            stalkdb::value::Value::DatetimeValue(v) => {
                use chrono::{Utc, TimeZone};
                let dt = Utc.timestamp_opt(*v, 0)
                    .single()
                    .ok_or_else(|| "Invalid timestamp".to_string())?;
                Ok(KeyValue::String(dt.to_rfc3339()))
            }
            stalkdb::value::Value::JsonValue(v) => {
                // KeyValue не поддерживает Json напрямую, конвертируем в String
                Ok(KeyValue::String(v.clone()))
            }
        },
        None => Err("Value is empty".to_string()),
    }
}

/// Конвертировать KeyValue в proto Value
fn keyvalue_to_proto(kv: &KeyValue) -> Value {
    let proto_value = match kv {
        KeyValue::Int(v) => stalkdb::value::Value::Int32Value(*v),
        KeyValue::Int64(v) => stalkdb::value::Value::Int64Value(*v),
        KeyValue::Float(v) => {
            // Конвертируем f64 в Float64Value
            stalkdb::value::Value::Float64Value(*v)
        }
        KeyValue::String(v) => stalkdb::value::Value::StringValue(v.clone()),
        KeyValue::Blob(v) => stalkdb::value::Value::BlobValue(v.clone()),
        KeyValue::List(_) => {
            // Конвертируем список в JSON строку
            stalkdb::value::Value::JsonValue(serde_json::to_string(kv).unwrap_or_else(|_| "[]".to_string()))
        }
        KeyValue::Map(_) => {
            // Конвертируем map в JSON строку
            stalkdb::value::Value::JsonValue(serde_json::to_string(kv).unwrap_or_else(|_| "{}".to_string()))
        }
        KeyValue::Null => stalkdb::value::Value::StringValue("null".to_string()),
    };
    
    Value {
        value: Some(proto_value),
    }
}

/// Конвертировать DataType в строку
fn data_type_to_string(data_type: &DataType) -> String {
    match data_type {
        DataType::Int32 => "INT32".to_string(),
        DataType::Int64 => "INT64".to_string(),
        DataType::Float32 => "FLOAT32".to_string(),
        DataType::Float64 => "FLOAT64".to_string(),
        DataType::String(_) => "STRING".to_string(),
        DataType::Text => "TEXT".to_string(),
        DataType::Blob => "BLOB".to_string(),
        DataType::DateTime => "DATETIME".to_string(),
        DataType::Date => "DATE".to_string(),
        DataType::Time => "TIME".to_string(),
        DataType::Boolean => "BOOLEAN".to_string(),
        DataType::Json => "JSON".to_string(),
        DataType::Array(_) => "ARRAY".to_string(),
    }
}

/// Конвертировать строку в DataType
#[allow(clippy::result_large_err)]
pub fn string_to_data_type(s: &str) -> Result<DataType, Status> {
    match s.to_uppercase().as_str() {
        "INT32" => Ok(DataType::Int32),
        "INT64" => Ok(DataType::Int64),
        "FLOAT32" => Ok(DataType::Float32),
        "FLOAT64" => Ok(DataType::Float64),
        "TEXT" => Ok(DataType::Text),
        "BLOB" => Ok(DataType::Blob),
        "DATETIME" => Ok(DataType::DateTime),
        "DATE" => Ok(DataType::Date),
        "TIME" => Ok(DataType::Time),
        "BOOLEAN" => Ok(DataType::Boolean),
        "JSON" => Ok(DataType::Json),
        _ => {
            if s.to_uppercase().starts_with("STRING") {
                Ok(DataType::String(None))
            } else {
                Err(Status::invalid_argument(format!("Unknown data type: {}", s)))
            }
        }
    }
}

/// Transaction Service Implementation
pub struct TransactionServiceImpl {
    pub state: Arc<GrpcState>,
}

impl TransactionServiceImpl {
    pub fn new(state: GrpcState) -> Self {
        Self {
            state: Arc::new(state),
        }
    }
}

#[tonic::async_trait]
impl TransactionService for TransactionServiceImpl {
    async fn begin_transaction(
        &self,
        request: Request<BeginTransactionRequest>,
    ) -> Result<Response<BeginTransactionResponse>, Status> {
        let req = request.into_inner();
        
        let isolation_level = proto_to_isolation_level(req.isolation_level());
        
        match self.state.transaction_manager.begin(isolation_level) {
            Ok(transaction_id) => Ok(Response::new(BeginTransactionResponse {
                success: true,
                transaction_id,
                message: format!("Transaction {} started", transaction_id),
            })),
            Err(e) => Err(Status::internal(format!("Failed to begin transaction: {}", e))),
        }
    }

    async fn commit_transaction(
        &self,
        request: Request<CommitTransactionRequest>,
    ) -> Result<Response<CommitTransactionResponse>, Status> {
        let req = request.into_inner();
        
        match self.state.transaction_manager.commit(req.transaction_id) {
            Ok(_) => Ok(Response::new(CommitTransactionResponse {
                success: true,
                message: format!("Transaction {} committed", req.transaction_id),
            })),
            Err(e) => Err(Status::internal(format!("Failed to commit transaction: {}", e))),
        }
    }

    async fn rollback_transaction(
        &self,
        request: Request<RollbackTransactionRequest>,
    ) -> Result<Response<RollbackTransactionResponse>, Status> {
        let req = request.into_inner();
        
        match self.state.transaction_manager.rollback(req.transaction_id) {
            Ok(_) => Ok(Response::new(RollbackTransactionResponse {
                success: true,
                message: format!("Transaction {} rolled back", req.transaction_id),
            })),
            Err(e) => Err(Status::internal(format!("Failed to rollback transaction: {}", e))),
        }
    }

    async fn get_transaction_status(
        &self,
        request: Request<GetTransactionStatusRequest>,
    ) -> Result<Response<GetTransactionStatusResponse>, Status> {
        let req = request.into_inner();
        
        match self.state.transaction_manager.get_transaction(req.transaction_id) {
            Ok(transaction) => {
                let status = transaction_state_to_proto(transaction.state());
                let isolation_level = isolation_level_to_proto(transaction.isolation_level());
                let start_time = transaction.start_time.timestamp();
                
                Ok(Response::new(GetTransactionStatusResponse {
                    success: true,
                    status: status as i32,
                    isolation_level: isolation_level as i32,
                    start_time,
                }))
            }
            Err(e) => Err(Status::not_found(format!("Transaction {} not found: {}", req.transaction_id, e))),
        }
    }
}

/// Конвертировать proto IsolationLevel в внутренний тип
fn proto_to_isolation_level(level: ProtoIsolationLevel) -> IsolationLevel {
    match level {
        ProtoIsolationLevel::ReadUncommitted => IsolationLevel::ReadUncommitted,
        ProtoIsolationLevel::ReadCommitted => IsolationLevel::ReadCommitted,
        ProtoIsolationLevel::RepeatableRead => IsolationLevel::RepeatableRead,
        ProtoIsolationLevel::Serializable => IsolationLevel::Serializable,
    }
}

/// Конвертировать внутренний IsolationLevel в proto
fn isolation_level_to_proto(level: IsolationLevel) -> ProtoIsolationLevel {
    match level {
        IsolationLevel::ReadUncommitted => ProtoIsolationLevel::ReadUncommitted,
        IsolationLevel::ReadCommitted => ProtoIsolationLevel::ReadCommitted,
        IsolationLevel::RepeatableRead => ProtoIsolationLevel::RepeatableRead,
        IsolationLevel::Serializable => ProtoIsolationLevel::Serializable,
    }
}

/// Конвертировать TransactionState в proto TransactionStatus
fn transaction_state_to_proto(state: TransactionState) -> ProtoTransactionStatus {
    match state {
        TransactionState::Active => ProtoTransactionStatus::Active,
        TransactionState::Committing => ProtoTransactionStatus::Committing,
        TransactionState::Committed => ProtoTransactionStatus::Committed,
        TransactionState::Aborting => ProtoTransactionStatus::Aborting,
        TransactionState::Aborted => ProtoTransactionStatus::Aborted,
    }
}
