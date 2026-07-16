# StalkDB Architecture Documentation

## Overview

StalkDB is a multimodal database system written in Rust, providing relational, key-value, and full-text search capabilities in a unified architecture.

## Table of Contents

1. [System Architecture](#system-architecture)
2. [Component Overview](#component-overview)
3. [Data Flow](#data-flow)
4. [Storage Layer](#storage-layer)
5. [Transaction Management](#transaction-management)
6. [Security Architecture](#security-architecture)
7. [Performance Considerations](#performance-considerations)

---

## System Architecture

### High-Level Architecture

```
┌─────────────────────────────────────────────────────────┐
│                    API Layer                             │
│  (REST, gRPC, Native Rust API)                          │
└─────────────────────────────────────────────────────────┘
                          │
                          ▼
┌─────────────────────────────────────────────────────────┐
│              Multimodal Engine Layer                      │
│  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐  │
│  │ Relational   │  │ Key-Value    │  │ Full-Text    │  │
│  │ Engine       │  │ Engine       │  │ Search       │  │
│  └──────────────┘  └──────────────┘  └──────────────┘  │
└─────────────────────────────────────────────────────────┘
                          │
                          ▼
┌─────────────────────────────────────────────────────────┐
│                    Core Layer                            │
│  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐  │
│  │ Transaction  │  │ Storage       │  │ Security     │  │
│  │ Manager      │  │ Manager      │  │ Manager      │  │
│  └──────────────┘  └──────────────┘  └──────────────┘  │
│  ┌──────────────┐  ┌──────────────┐  ┌──────────────┐  │
│  │ WAL          │  │ Snapshot      │  │ Error        │  │
│  │ Manager      │  │ Manager      │  │ Recovery     │  │
│  └──────────────┘  └──────────────┘  └──────────────┘  │
└─────────────────────────────────────────────────────────┘
                          │
                          ▼
┌─────────────────────────────────────────────────────────┐
│                    Storage Layer                         │
│  (File System, Memory, Network)                         │
└─────────────────────────────────────────────────────────┘
```

---

## Component Overview

### Core Components

#### 1. Storage Layer (`stalkdb-core::storage`)

- **Purpose:** Abstract storage interface
- **Implementations:**
  - `MemoryStorage`: In-memory storage
  - `FileStorage`: File-based storage
  - `NetworkStorage`: Network storage (future)

#### 2. Transaction Manager (`stalkdb-core::transaction`)

- **Purpose:** ACID transaction management
- **Features:**
  - Transaction isolation levels
  - MVCC (Multi-Version Concurrency Control)
  - Deadlock detection
  - Rollback support

#### 3. WAL Manager (`stalkdb-core::wal`)

- **Purpose:** Write-Ahead Logging for durability
- **Features:**
  - Append-only log
  - Checksum verification
  - Replay capability
  - Automatic rotation

#### 4. Snapshot Manager (`stalkdb-core::snapshot`)

- **Purpose:** Point-in-time snapshots
- **Features:**
  - Incremental snapshots
  - Snapshot restoration
  - Checksum verification

#### 5. Security Manager (`stalkdb-core::security`)

- **Purpose:** Authentication and authorization
- **Features:**
  - JWT tokens
  - RBAC (Role-Based Access Control)
  - Encryption
  - Audit logging

#### 6. Error Recovery (`stalkdb-core::error_recovery`)

- **Purpose:** Automatic error recovery
- **Features:**
  - Error classification
  - Automatic recovery
  - Error history
  - Statistics

#### 7. Data Integrity (`stalkdb-core::data_integrity`)

- **Purpose:** Data integrity verification
- **Features:**
  - Checksum algorithms (Simple, CRC32, SHA256)
  - File integrity checks
  - Repair from backup

### Engine Components

#### 1. Relational Engine (`stalkdb-relational`)

- **Purpose:** SQL-like relational database
- **Features:**
  - Tables and schemas
  - Indexes (Hash, B-Tree)
  - Query optimization
  - Joins (future)

#### 2. Key-Value Engine (`stalkdb-kv`)

- **Purpose:** High-performance key-value store
- **Features:**
  - Tables (namespaces)
  - Fast lookups
  - TTL support (future)

#### 3. Full-Text Search Engine (`stalkdb-fts`)

- **Purpose:** Full-text search capabilities
- **Features:**
  - Inverted index
  - Tokenization
  - Ranking algorithms
  - Phrase search

---

## Data Flow

### Write Operation Flow

```
1. API Request
   │
   ▼
2. Engine Layer (Relational/KV/FTS)
   │
   ▼
3. Transaction Manager
   │  ├─ Begin Transaction
   │  ├─ Lock Resources
   │  └─ Create Transaction Context
   │
   ▼
4. WAL Manager
   │  └─ Append to WAL
   │
   ▼
5. Storage Layer
   │  └─ Write Data
   │
   ▼
6. Commit Transaction
   │  ├─ Release Locks
   │  └─ Update Metadata
```

### Read Operation Flow

```
1. API Request
   │
   ▼
2. Engine Layer
   │  ├─ Check Cache
   │  └─ Build Query Plan
   │
   ▼
3. Index Manager (if applicable)
   │  └─ Use Index for Lookup
   │
   ▼
4. Storage Layer
   │  └─ Read Data
   │
   ▼
5. Return Results
```

---

## Storage Layer

### Storage Abstraction

```rust
pub trait Storage {
    fn set(&self, key: &str, value: &[u8]) -> Result<()>;
    fn get(&self, key: &str) -> Result<Option<Vec<u8>>>;
    fn delete(&self, key: &str) -> Result<()>;
    fn exists(&self, key: &str) -> Result<bool>;
}
```

### Storage Implementations

1. **MemoryStorage**: Fast, volatile storage
2. **FileStorage**: Persistent file-based storage
3. **NetworkStorage**: Distributed storage (future)

---

## Transaction Management

### ACID Properties

- **Atomicity**: All or nothing
- **Consistency**: Valid state transitions
- **Isolation**: Concurrent transactions don't interfere
- **Durability**: Committed changes persist

### Isolation Levels

1. **Read Uncommitted**: No isolation
2. **Read Committed**: Read committed data only
3. **Repeatable Read**: Consistent reads
4. **Serializable**: Full isolation

### MVCC (Multi-Version Concurrency Control)

- Multiple versions of data
- Read operations don't block writes
- Write operations create new versions
- Old versions cleaned up periodically

---

## Security Architecture

### Authentication Flow

```
1. Client Request with Credentials
   │
   ▼
2. Authentication Manager
   │  ├─ Verify Credentials
   │  └─ Generate JWT Token
   │
   ▼
3. Return Token to Client
```

### Authorization Flow

```
1. Client Request with Token
   │
   ▼
2. Authorization Manager
   │  ├─ Validate Token
   │  ├─ Check Permissions
   │  └─ Verify Role
   │
   ▼
3. Allow/Deny Request
```

### Encryption

- Data at rest: AES-256 encryption
- Data in transit: TLS 1.3
- Key management: Secure key storage

---

## Performance Considerations

### Optimization Strategies

1. **Indexing**: Fast lookups for frequently queried data
2. **Caching**: In-memory cache for hot data
3. **Connection Pooling**: Reuse connections
4. **Batch Operations**: Group multiple operations
5. **Async I/O**: Non-blocking operations

### Performance Metrics

- **Throughput**: Operations per second
- **Latency**: Response time (p50, p95, p99)
- **Memory Usage**: Peak and average
- **CPU Usage**: Utilization percentage

### Benchmarking

See `tests/performance/` for performance benchmarks and stress tests.

---

## Protocol Descriptions

### Internal Protocols

1. **WAL Format**: Binary format for write-ahead log
2. **Snapshot Format**: JSON format for snapshots
3. **Transaction Protocol**: Internal transaction coordination

### External Protocols

1. **REST API**: HTTP/JSON
2. **gRPC API**: Protocol Buffers
3. **Native Rust API**: Direct library calls

---

## Developer Guide

### Adding a New Engine

1. Implement the `Engine` trait
2. Register with the main database
3. Add API endpoints
4. Write tests

### Extending Storage

1. Implement the `Storage` trait
2. Add configuration options
3. Update storage manager
4. Add tests

### Contributing

See [CONTRIBUTING.md](../CONTRIBUTING.md) for guidelines.

---

## Diagrams

### Component Diagram

```
[API Layer]
    │
    ├─► [Relational Engine]
    │       │
    │       └─► [Core Layer]
    │
    ├─► [Key-Value Engine]
    │       │
    │       └─► [Core Layer]
    │
    └─► [Full-Text Search Engine]
            │
            └─► [Core Layer]
```

### Sequence Diagram (Write Operation)

```
Client → API → Engine → Transaction → WAL → Storage
         │      │         │            │       │
         │      │         │            │       └─► Write
         │      │         │            └─► Log
         │      │         └─► Lock
         │      └─► Validate
         └─► Response
```

---

## Future Enhancements

1. **Distributed Storage**: Network-based storage
2. **Replication**: Multi-node replication
3. **Sharding**: Horizontal scaling
4. **Query Optimization**: Advanced query planner
5. **Materialized Views**: Pre-computed views
