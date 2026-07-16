# API Documentation

## Overview

StalkDB provides a comprehensive API for interacting with the multimodal database system. This document describes the available APIs and their usage.

## Table of Contents

1. [Core API](#core-api)
2. [Relational API](#relational-api)
3. [Key-Value API](#key-value-api)
4. [Full-Text Search API](#full-text-search-api)
5. [REST API](#rest-api)
6. [gRPC API](#grpc-api)

---

## Core API

### Error Handling

```rust
use stalkdb_core::error::{Result, StalkDBError};

// All operations return Result<T, StalkDBError>
let result: Result<String> = operation();
match result {
    Ok(value) => println!("Success: {}", value),
    Err(e) => println!("Error: {}", e),
}
```

### Configuration

```rust
use stalkdb_core::config::ConfigManager;

// Create configuration manager
let config = ConfigManager::new("config.toml")?;

// Get configuration value
let value: String = config.get("key")?;

// Set configuration value
config.set("key", "value")?;
```

### Storage

```rust
use stalkdb_core::storage::{Storage, MemoryStorage};

// Create storage
let storage = MemoryStorage::new();

// Set value
storage.set("key", "value")?;

// Get value
let value = storage.get("key")?;

// Delete value
storage.delete("key")?;
```

### WAL (Write-Ahead Logging)

```rust
use stalkdb_core::wal::WALManager;

// Create WAL manager
let wal = WALManager::new("wal.log")?;

// Append entry
wal.append(entry)?;

// Replay entries
wal.replay(|entry| {
    // Process entry
    Ok(())
})?;
```

### Snapshots

```rust
use stalkdb_core::snapshot::SnapshotManager;

// Create snapshot manager
let snapshot = SnapshotManager::new("snapshots/")?;

// Create snapshot
snapshot.create_snapshot(data)?;

// Restore from snapshot
let data = snapshot.restore_latest()?;
```

### Transactions

```rust
use stalkdb_core::transaction::{Transaction, TransactionManager};

// Create transaction manager
let tx_manager = TransactionManager::new();

// Start transaction
let tx = tx_manager.begin()?;

// Perform operations
tx.set("key", "value")?;
let value = tx.get("key")?;

// Commit transaction
tx.commit()?;
```

### Security

```rust
use stalkdb_core::security::{Authentication, Authorization};

// Authenticate user
let token = auth.authenticate("username", "password")?;

// Authorize operation
auth.authorize(&token, "operation")?;
```

### Error Recovery

```rust
use stalkdb_core::error_recovery::ErrorRecoveryManager;

// Create error recovery manager
let recovery = ErrorRecoveryManager::new(config)?;

// Handle error
recovery.handle_error(error, context)?;

// Attempt recovery
recovery.attempt_recovery(error_type)?;
```

### Data Integrity

```rust
use stalkdb_core::data_integrity::{DataIntegrityManager, ChecksumAlgorithm};

// Create integrity manager
let integrity = DataIntegrityManager::new(config)?;

// Check WAL integrity
let result = integrity.check_wal_integrity()?;

// Check snapshot integrity
let result = integrity.check_snapshot_integrity()?;
```

### Bug Tracking

```rust
use stalkdb_core::bug_tracking::{BugTracker, CreateBugRequest, BugSeverity, BugPriority, BugCategory};

// Create bug tracker
let tracker = BugTracker::new();

// Create bug
let bug_id = tracker.create_bug(CreateBugRequest {
    title: "Bug title".to_string(),
    description: "Bug description".to_string(),
    severity: BugSeverity::High,
    priority: BugPriority::P1,
    category: BugCategory::Functionality,
    component: "core".to_string(),
    reporter: "user".to_string(),
    tags: vec![],
    steps_to_reproduce: vec![],
    expected_behavior: "Expected".to_string(),
    actual_behavior: "Actual".to_string(),
    environment: None,
})?;

// Get bug
let bug = tracker.get_bug(&bug_id)?;

// Update bug
tracker.update_bug(&bug_id, BugUpdate {
    status: Some(BugStatus::Resolved),
    assignee: Some("developer".to_string()),
    priority: None,
    severity: None,
})?;
```

---

## Relational API

### Database Operations

```rust
use stalkdb_relational::Database;

// Create database
let db = Database::new("mydb")?;

// Create table
db.create_table("users", schema)?;

// Insert row
db.insert("users", row)?;

// Select rows
let rows = db.select("users", condition)?;

// Update rows
db.update("users", condition, updates)?;

// Delete rows
db.delete("users", condition)?;
```

### Indexing

```rust
use stalkdb_relational::index::{IndexManager, IndexType};

// Create index
db.create_index("users", "email", IndexType::Hash)?;

// Query with index
let rows = db.select_with_index("users", "email", "user@example.com")?;
```

---

## Key-Value API

### Basic Operations

```rust
use stalkdb_kv::KeyValueStore;

// Create store
let store = KeyValueStore::new("kv_store")?;

// Create table
let table = store.create_table("my_table")?;

// Set value
table.set("key", value)?;

// Get value
let value = table.get("key")?;

// Delete value
table.delete("key")?;
```

---

## Full-Text Search API

### Indexing and Search

```rust
use stalkdb_fts::FullTextSearch;

// Create FTS engine
let fts = FullTextSearch::new("fts_index")?;

// Index document
fts.index_document("doc_id", "content")?;

// Search
let results = fts.search("query", limit)?;

// Delete document
fts.delete_document("doc_id")?;
```

---

## REST API

### Endpoints

#### Database Operations

- `POST /api/v1/databases` - Create database
- `GET /api/v1/databases/{name}` - Get database
- `DELETE /api/v1/databases/{name}` - Delete database

#### Relational Operations

- `POST /api/v1/databases/{name}/tables` - Create table
- `GET /api/v1/databases/{name}/tables/{table}` - Get table
- `POST /api/v1/databases/{name}/tables/{table}/rows` - Insert row
- `GET /api/v1/databases/{name}/tables/{table}/rows` - Select rows
- `PUT /api/v1/databases/{name}/tables/{table}/rows` - Update rows
- `DELETE /api/v1/databases/{name}/tables/{table}/rows` - Delete rows

#### Key-Value Operations

- `PUT /api/v1/kv/{table}/{key}` - Set value
- `GET /api/v1/kv/{table}/{key}` - Get value
- `DELETE /api/v1/kv/{table}/{key}` - Delete value

#### Full-Text Search Operations

- `POST /api/v1/fts/index` - Index document
- `GET /api/v1/fts/search?q={query}` - Search documents
- `DELETE /api/v1/fts/{doc_id}` - Delete document

### Request/Response Format

All requests and responses use JSON format:

```json
{
  "status": "success",
  "data": { ... },
  "error": null
}
```

### Error Response

```json
{
  "status": "error",
  "data": null,
  "error": {
    "code": "ERROR_CODE",
    "message": "Error message",
    "details": { ... }
  }
}
```

---

## gRPC API

### Service Definitions

See `stalkdb/proto/stalkdb.proto` for complete service definitions.

### Example Usage

```rust
use stalkdb_grpc::StalkDBClient;

// Create client
let mut client = StalkDBClient::connect("http://localhost:50051").await?;

// Create database
let request = CreateDatabaseRequest {
    name: "mydb".to_string(),
};
let response = client.create_database(request).await?;
```

---

## Examples

See the `examples/` directory for complete working examples of each API.

---

## Version Information

Current API version: `v1.0.0`

For version history and migration guides, see [CHANGELOG.md](../CHANGELOG.md).

