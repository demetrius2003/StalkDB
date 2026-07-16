# StalkDB User Guide

> **Актуальные руководства (v1.0):** [QUICKSTART.md](../QUICKSTART.md) · [ADMIN_GUIDE.md](ADMIN_GUIDE.md) · [PROGRAMMER_GUIDE.md](PROGRAMMER_GUIDE.md)

## Table of Contents

1. [Installation](#installation)
2. [Quick Start](#quick-start)
3. [Configuration](#configuration)
4. [Basic Usage](#basic-usage)
5. [Advanced Features](#advanced-features)
6. [Troubleshooting](#troubleshooting)

---

## Installation

### Requirements

- Rust 1.70 or later
- Windows, Linux, or macOS

### Building from Source

```bash
# Clone the repository
git clone https://github.com/yourorg/stalkdb.git
cd stalkdb

# Build the project
cargo build --release

# Run tests
cargo test

# Install (optional)
cargo install --path .
```

### Using as a Library

Add to your `Cargo.toml`:

```toml
[dependencies]
stalkdb-core = { path = "StalkDB/crates/core" }
stalkdb-relational = { path = "StalkDB/crates/relational" }
stalkdb-kv = { path = "StalkDB/crates/kv" }
stalkdb-fts = { path = "StalkDB/crates/fts" }
```

---

## Quick Start

### Creating a Database

```rust
use stalkdb_relational::Database;

// Create a new database
let db = Database::new("mydb")?;
```

### Basic Operations

```rust
// Create a table
let schema = vec![
    Column::new("id", DataType::Integer),
    Column::new("name", DataType::String(Some(100))),
    Column::new("email", DataType::String(Some(255))),
];
db.create_table("users", schema)?;

// Insert a row
let row = Row::new(vec![
    Value::Integer(1),
    Value::String("John Doe".to_string()),
    Value::String("john@example.com".to_string()),
]);
db.insert("users", row)?;

// Query data
let rows = db.select("users", None)?;
for row in rows {
    println!("{:?}", row);
}
```

---

## Configuration

### Configuration File

Create a `config.toml` file:

```toml
[storage]
path = "./data"
wal_enabled = true
wal_path = "./wal"

[performance]
max_connections = 100
cache_size = 1024

[security]
auth_enabled = true
encryption_enabled = true
```

### Loading Configuration

```rust
use stalkdb_core::config::ConfigManager;

let config = ConfigManager::new("config.toml")?;
```

---

## Basic Usage

### Relational Database

```rust
use stalkdb_relational::Database;

let db = Database::new("mydb")?;

// Create table
db.create_table("products", schema)?;

// Insert data
db.insert("products", product_row)?;

// Query data
let products = db.select("products", Some(condition))?;

// Update data
db.update("products", condition, updates)?;

// Delete data
db.delete("products", condition)?;
```

### Key-Value Store

```rust
use stalkdb_kv::KeyValueStore;

let store = KeyValueStore::new("kv_store")?;
let table = store.create_table("cache")?;

// Set value
table.set("key", value)?;

// Get value
let value = table.get("key")?;

// Delete value
table.delete("key")?;
```

### Full-Text Search

```rust
use stalkdb_fts::FullTextSearch;

let fts = FullTextSearch::new("fts_index")?;

// Index document
fts.index_document("doc1", "This is a document")?;

// Search
let results = fts.search("document", 10)?;

// Delete document
fts.delete_document("doc1")?;
```

---

## Advanced Features

### Transactions

```rust
use stalkdb_core::transaction::TransactionManager;

let tx_manager = TransactionManager::new();
let tx = tx_manager.begin()?;

// Perform operations
tx.set("key1", "value1")?;
tx.set("key2", "value2")?;

// Commit or rollback
tx.commit()?;
// or
tx.rollback()?;
```

### Indexing

```rust
// Create index
db.create_index("users", "email", IndexType::Hash)?;

// Query with index
let user = db.select_with_index("users", "email", "user@example.com")?;
```

### Error Recovery

```rust
use stalkdb_core::error_recovery::ErrorRecoveryManager;

let recovery = ErrorRecoveryManager::new(config)?;

// Automatic error recovery is enabled by default
// Manual recovery if needed
recovery.attempt_recovery(ErrorType::DataCorruption)?;
```

### Data Integrity

```rust
use stalkdb_core::data_integrity::DataIntegrityManager;

let integrity = DataIntegrityManager::new(config)?;

// Check integrity
let result = integrity.check_wal_integrity()?;
if !result.is_valid {
    // Repair if needed
    integrity.repair_file_from_backup("wal.log")?;
}
```

---

## Troubleshooting

### Common Issues

#### Database Lock Error

**Problem:** `Error: Database is locked`

**Solution:** 
- Check if another process is using the database
- Wait for transactions to complete
- Restart the database if necessary

#### Out of Memory

**Problem:** `Error: Out of memory`

**Solution:**
- Reduce cache size in configuration
- Close unused connections
- Increase system memory

#### Corrupted Data

**Problem:** `Error: Data corruption detected`

**Solution:**
- Use data integrity checks
- Restore from backup
- Replay WAL if available

### Getting Help

- Check the [API Documentation](./api_documentation.md)
- Review [Architecture Documentation](./architecture.md)
- Open an issue on GitHub

---

## Best Practices

1. **Always use transactions** for multiple related operations
2. **Create indexes** for frequently queried columns
3. **Enable WAL** for data durability
4. **Regular backups** of your data
5. **Monitor performance** metrics
6. **Use connection pooling** for high-load scenarios

---

## Examples

See the `examples/` directory for complete working examples.

