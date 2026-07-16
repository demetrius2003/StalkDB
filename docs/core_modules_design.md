# Проектирование Core модулей StalkDB

## Дата создания: 2024-12-05
## Статус: ✅ Проектирование завершено

---

## 1. Storage Layer

### 1.1. Архитектура

Storage Layer отвечает за персистентность данных и предоставляет единый интерфейс для всех движков хранения.

```
┌─────────────────────────────────────────┐
│         Storage Interface                │
│  (Trait для всех типов storage)         │
└──────────────┬──────────────────────────┘
               │
    ┌──────────┼──────────┐
    │          │          │
┌───▼───┐ ┌───▼───┐ ┌───▼──────┐
│Memory │ │ Disk  │ │ Hybrid   │
│Storage│ │Storage│ │ Storage  │
└───┬───┘ └───┬───┘ └───┬──────┘
    │         │         │
    └─────────┼─────────┘
              │
    ┌─────────▼─────────┐
    │   WAL Manager      │
    │  (Write-Ahead Log)│
    └─────────┬─────────┘
              │
    ┌─────────▼─────────┐
    │  Snapshot Manager │
    │  (Checkpoints)    │
    └───────────────────┘
```

### 1.2. Интерфейсы

#### Storage Trait
```rust
pub trait Storage: Send + Sync {
    /// Записать данные
    fn write(&mut self, key: &[u8], value: &[u8]) -> Result<()>;
    
    /// Прочитать данные
    fn read(&self, key: &[u8]) -> Result<Option<Vec<u8>>>;
    
    /// Удалить данные
    fn delete(&mut self, key: &[u8]) -> Result<()>;
    
    /// Проверить существование ключа
    fn exists(&self, key: &[u8]) -> Result<bool>;
    
    /// Получить размер значения
    fn size(&self, key: &[u8]) -> Result<Option<usize>>;
    
    /// Итератор по всем ключам
    fn iter(&self) -> Result<Box<dyn Iterator<Item = Result<Vec<u8>>>> + '_>;
    
    /// Синхронизация на диск (для in-memory storage)
    fn sync(&self) -> Result<()>;
}
```

#### Memory Storage
```rust
pub struct MemoryStorage {
    data: HashMap<Vec<u8>, Vec<u8>>,
    config: StorageConfig,
}

impl MemoryStorage {
    pub fn new(config: StorageConfig) -> Self;
    pub fn clear(&mut self);
    pub fn len(&self) -> usize;
    pub fn is_empty(&self) -> bool;
}
```

#### Disk Storage
```rust
pub struct DiskStorage {
    base_path: PathBuf,
    config: StorageConfig,
    cache: Option<LRUCache<Vec<u8>, Vec<u8>>>,
}

impl DiskStorage {
    pub fn new(base_path: impl AsRef<Path>, config: StorageConfig) -> Result<Self>;
    pub fn path_for_key(&self, key: &[u8]) -> PathBuf;
}
```

#### Hybrid Storage
```rust
pub struct HybridStorage {
    memory: MemoryStorage,
    disk: DiskStorage,
    config: HybridStorageConfig,
}

pub struct HybridStorageConfig {
    pub memory_limit: usize,
    pub eviction_policy: EvictionPolicy,
    pub sync_interval: Duration,
}

pub enum EvictionPolicy {
    LRU,
    LFU,
    FIFO,
}
```

### 1.3. WAL (Write-Ahead Logging)

#### Структура WAL записи
```rust
pub struct WALEntry {
    pub sequence: u64,
    pub timestamp: u64,
    pub operation: WALOperation,
    pub checksum: u32,
}

pub enum WALOperation {
    Write { key: Vec<u8>, value: Vec<u8> },
    Delete { key: Vec<u8> },
    Commit { transaction_id: u64 },
    Abort { transaction_id: u64 },
}
```

#### WAL Manager
```rust
pub struct WALManager {
    wal_file: File,
    current_sequence: u64,
    max_wal_size: u64,
    sync_mode: WALSyncMode,
}

pub enum WALSyncMode {
    Async,      // Не синхронизировать сразу
    Sync,       // Синхронизировать каждую запись
    Batch {     // Синхронизировать батчами
        size: usize,
        interval: Duration,
    },
}

impl WALManager {
    pub fn new(path: impl AsRef<Path>, config: WALConfig) -> Result<Self>;
    pub fn append(&mut self, entry: WALEntry) -> Result<()>;
    pub fn replay(&mut self, handler: impl FnMut(WALEntry) -> Result<()>) -> Result<()>;
    pub fn rotate(&mut self) -> Result<()>;
    pub fn truncate(&mut self, sequence: u64) -> Result<()>;
}
```

### 1.4. Snapshot Manager

#### Snapshot
```rust
pub struct Snapshot {
    pub id: u64,
    pub timestamp: DateTime<Utc>,
    pub sequence: u64,  // Последний WAL sequence
    pub data_path: PathBuf,
    pub metadata: SnapshotMetadata,
}

pub struct SnapshotMetadata {
    pub tables: Vec<String>,
    pub size: u64,
    pub checksum: u64,
}
```

#### Snapshot Manager
```rust
pub struct SnapshotManager {
    base_path: PathBuf,
    snapshots: Vec<Snapshot>,
    config: SnapshotConfig,
}

pub struct SnapshotConfig {
    pub max_snapshots: usize,
    pub compression: CompressionType,
    pub incremental: bool,
}

pub enum CompressionType {
    None,
    Gzip,
    Zstd { level: i32 },
    Lz4,
}

impl SnapshotManager {
    pub fn new(path: impl AsRef<Path>, config: SnapshotConfig) -> Result<Self>;
    pub fn create(&mut self, storage: &dyn Storage) -> Result<Snapshot>;
    pub fn restore(&self, snapshot_id: u64, storage: &mut dyn Storage) -> Result<()>;
    pub fn list(&self) -> Vec<&Snapshot>;
    pub fn delete(&mut self, snapshot_id: u64) -> Result<()>;
}
```

---

## 2. Transaction Manager

### 2.1. Архитектура

```
┌─────────────────────────────────────────┐
│      Transaction Manager                 │
│  (Управление транзакциями)              │
└──────────────┬──────────────────────────┘
               │
    ┌──────────┼──────────┐
    │          │          │
┌───▼───┐ ┌───▼───┐ ┌───▼──────┐
│ MVCC  │ │Lock   │ │Deadlock  │
│       │ │Manager│ │Detector  │
└───┬───┘ └───┬───┘ └───┬──────┘
    │         │         │
    └─────────┼─────────┘
              │
    ┌─────────▼─────────┐
    │  Transaction      │
    │  (State Machine)  │
    └───────────────────┘
```

### 2.2. Структуры данных

#### Transaction
```rust
pub struct Transaction {
    pub id: TransactionId,
    pub isolation_level: IsolationLevel,
    pub state: TransactionState,
    pub start_time: DateTime<Utc>,
    pub changes: Vec<Change>,
    pub read_set: HashSet<Vec<u8>>,
    pub write_set: HashSet<Vec<u8>>,
    pub locks: Vec<Lock>,
}

pub type TransactionId = u64;

pub enum TransactionState {
    Active,
    Committing,
    Committed,
    Aborting,
    Aborted,
}

pub enum Change {
    Write { key: Vec<u8>, value: Vec<u8>, old_value: Option<Vec<u8>> },
    Delete { key: Vec<u8>, old_value: Vec<u8> },
}
```

#### Isolation Levels
```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IsolationLevel {
    ReadUncommitted,
    ReadCommitted,
    RepeatableRead,
    Serializable,
}
```

### 2.3. MVCC (Multi-Version Concurrency Control)

#### Version
```rust
pub struct Version {
    pub transaction_id: TransactionId,
    pub timestamp: u64,
    pub data: Vec<u8>,
    pub next: Option<Box<Version>>,
}

pub struct MVCCStorage {
    versions: HashMap<Vec<u8>, Version>,
    active_transactions: HashMap<TransactionId, Transaction>,
}
```

#### MVCC Manager
```rust
pub struct MVCCManager {
    storage: Arc<RwLock<MVCCStorage>>,
    clock: AtomicU64,
}

impl MVCCManager {
    pub fn new() -> Self;
    pub fn begin_transaction(&self, isolation: IsolationLevel) -> TransactionId;
    pub fn read(&self, tx_id: TransactionId, key: &[u8]) -> Result<Option<Vec<u8>>>;
    pub fn write(&self, tx_id: TransactionId, key: &[u8], value: &[u8]) -> Result<()>;
    pub fn commit(&self, tx_id: TransactionId) -> Result<()>;
    pub fn abort(&self, tx_id: TransactionId) -> Result<()>;
    pub fn cleanup_old_versions(&self, before_timestamp: u64) -> Result<usize>;
}
```

### 2.4. Lock Manager

#### Lock
```rust
pub struct Lock {
    pub key: Vec<u8>,
    pub lock_type: LockType,
    pub transaction_id: TransactionId,
    pub granted: bool,
    pub waiters: VecDeque<TransactionId>,
}

pub enum LockType {
    Shared,     // Для чтения
    Exclusive,  // Для записи
}
```

#### Lock Manager
```rust
pub struct LockManager {
    locks: HashMap<Vec<u8>, Lock>,
    transaction_locks: HashMap<TransactionId, HashSet<Vec<u8>>>,
}

impl LockManager {
    pub fn new() -> Self;
    pub fn acquire(&mut self, tx_id: TransactionId, key: &[u8], lock_type: LockType) -> Result<()>;
    pub fn release(&mut self, tx_id: TransactionId, key: &[u8]) -> Result<()>;
    pub fn release_all(&mut self, tx_id: TransactionId) -> Result<()>;
    pub fn detect_deadlock(&self) -> Option<Vec<TransactionId>>;
}
```

### 2.5. Transaction Manager

```rust
pub struct TransactionManager {
    mvcc: Arc<MVCCManager>,
    lock_manager: Arc<RwLock<LockManager>>,
    active_transactions: Arc<RwLock<HashMap<TransactionId, Transaction>>>,
    next_id: AtomicU64,
}

impl TransactionManager {
    pub fn new() -> Self;
    
    pub fn begin(&self, isolation: IsolationLevel) -> Result<TransactionId>;
    
    pub fn commit(&self, tx_id: TransactionId) -> Result<()> {
        // 1. Проверить конфликты
        // 2. Записать в WAL
        // 3. Применить изменения
        // 4. Освободить блокировки
        // 5. Очистить транзакцию
    }
    
    pub fn rollback(&self, tx_id: TransactionId) -> Result<()> {
        // 1. Откатить изменения
        // 2. Освободить блокировки
        // 3. Очистить транзакцию
    }
    
    pub fn read(&self, tx_id: TransactionId, key: &[u8]) -> Result<Option<Vec<u8>>>;
    pub fn write(&self, tx_id: TransactionId, key: &[u8], value: &[u8]) -> Result<()>;
    pub fn delete(&self, tx_id: TransactionId, key: &[u8]) -> Result<()>;
}
```

---

## 3. Security Module

### 3.1. Архитектура

```
┌─────────────────────────────────────────┐
│         Security Module                  │
└──────────────┬──────────────────────────┘
               │
    ┌──────────┼──────────┐
    │          │          │
┌───▼───┐ ┌───▼───┐ ┌───▼──────┐
│Auth   │ │Authz  │ │Encryption│
│       │ │(RBAC) │ │          │
└───┬───┘ └───┬───┘ └───┬──────┘
    │         │         │
    └─────────┼─────────┘
              │
    ┌─────────▼─────────┐
    │   Audit Logger    │
    └───────────────────┘
```

### 3.2. Аутентификация

#### User
```rust
pub struct User {
    pub id: UserId,
    pub username: String,
    pub password_hash: String,
    pub email: Option<String>,
    pub created_at: DateTime<Utc>,
    pub last_login: Option<DateTime<Utc>>,
    pub active: bool,
}

pub type UserId = u64;
```

#### Authentication
```rust
pub struct Authentication {
    users: Arc<RwLock<HashMap<String, User>>>,
    sessions: Arc<RwLock<HashMap<String, Session>>>,
    config: AuthConfig,
}

pub struct Session {
    pub token: String,
    pub user_id: UserId,
    pub expires_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
}

impl Authentication {
    pub fn new(config: AuthConfig) -> Self;
    pub fn register(&self, username: String, password: String, email: Option<String>) -> Result<User>;
    pub fn login(&self, username: String, password: String) -> Result<Session>;
    pub fn logout(&self, token: &str) -> Result<()>;
    pub fn verify_token(&self, token: &str) -> Result<UserId>;
    pub fn refresh_token(&self, token: &str) -> Result<Session>;
}
```

#### JWT Support
```rust
pub struct JWTManager {
    secret: Vec<u8>,
    algorithm: Algorithm,
    expiration: Duration,
}

impl JWTManager {
    pub fn new(secret: &[u8], expiration: Duration) -> Self;
    pub fn generate(&self, user_id: UserId) -> Result<String>;
    pub fn verify(&self, token: &str) -> Result<Claims>;
}
```

### 3.3. Авторизация (RBAC)

#### Role
```rust
pub struct Role {
    pub id: RoleId,
    pub name: String,
    pub permissions: HashSet<Permission>,
}

pub type RoleId = u64;

pub enum Permission {
    // Database permissions
    CreateDatabase,
    DropDatabase,
    AlterDatabase,
    
    // Table permissions
    CreateTable,
    DropTable,
    AlterTable,
    SelectTable,
    InsertTable,
    UpdateTable,
    DeleteTable,
    
    // Index permissions
    CreateIndex,
    DropIndex,
    
    // Full-text permissions
    CreateIndex,
    SearchIndex,
    
    // Key-value permissions
    GetKey,
    SetKey,
    DeleteKey,
}
```

#### RBAC Manager
```rust
pub struct RBACManager {
    roles: Arc<RwLock<HashMap<RoleId, Role>>>,
    user_roles: Arc<RwLock<HashMap<UserId, HashSet<RoleId>>>>,
}

impl RBACManager {
    pub fn new() -> Self;
    pub fn create_role(&self, name: String, permissions: HashSet<Permission>) -> Result<RoleId>;
    pub fn assign_role(&self, user_id: UserId, role_id: RoleId) -> Result<()>;
    pub fn revoke_role(&self, user_id: UserId, role_id: RoleId) -> Result<()>;
    pub fn has_permission(&self, user_id: UserId, permission: Permission) -> bool;
    pub fn check_permission(&self, user_id: UserId, permission: Permission) -> Result<()>;
}
```

### 3.4. Шифрование

#### Encryption Manager
```rust
pub struct EncryptionManager {
    key: Vec<u8>,
    algorithm: EncryptionAlgorithm,
}

pub enum EncryptionAlgorithm {
    AES256GCM,
    ChaCha20Poly1305,
}

impl EncryptionManager {
    pub fn new(key: &[u8], algorithm: EncryptionAlgorithm) -> Self;
    pub fn encrypt(&self, data: &[u8]) -> Result<Vec<u8>>;
    pub fn decrypt(&self, encrypted: &[u8]) -> Result<Vec<u8>>;
    pub fn encrypt_at_rest(&self, data: &[u8]) -> Result<Vec<u8>>;
}
```

---

## 4. Configuration System

### 4.1. Структура конфигурации

```rust
pub struct DatabaseConfig {
    // Storage
    pub storage: StorageConfig,
    
    // Transactions
    pub transactions: TransactionConfig,
    
    // Security
    pub security: SecurityConfig,
    
    // Network
    pub network: NetworkConfig,
    
    // Logging
    pub logging: LoggingConfig,
    
    // Performance
    pub performance: PerformanceConfig,
}

pub struct StorageConfig {
    pub data_dir: PathBuf,
    pub wal_enabled: bool,
    pub wal_path: PathBuf,
    pub max_wal_size: u64,
    pub snapshot_enabled: bool,
    pub snapshot_path: PathBuf,
    pub max_snapshots: usize,
}

pub struct TransactionConfig {
    pub default_isolation: IsolationLevel,
    pub max_transactions: usize,
    pub deadlock_timeout: Duration,
    pub mvcc_enabled: bool,
}

pub struct SecurityConfig {
    pub auth_enabled: bool,
    pub jwt_secret: String,
    pub jwt_expiration: Duration,
    pub encryption_enabled: bool,
    pub encryption_key: Option<String>,
}

pub struct NetworkConfig {
    pub rest_enabled: bool,
    pub rest_host: String,
    pub rest_port: u16,
    pub grpc_enabled: bool,
    pub grpc_host: String,
    pub grpc_port: u16,
    pub websocket_enabled: bool,
    pub websocket_host: String,
    pub websocket_port: u16,
}

pub struct LoggingConfig {
    pub level: LogLevel,
    pub file: Option<PathBuf>,
    pub max_file_size: u64,
    pub max_files: usize,
}

pub struct PerformanceConfig {
    pub cache_size: usize,
    pub thread_pool_size: usize,
    pub max_connections: usize,
}
```

### 4.2. Configuration Manager

```rust
pub struct ConfigurationManager {
    config: Arc<RwLock<DatabaseConfig>>,
    config_path: PathBuf,
    watcher: Option<notify::RecommendedWatcher>,
}

impl ConfigurationManager {
    pub fn new(path: impl AsRef<Path>) -> Result<Self>;
    pub fn load(&mut self) -> Result<()>;
    pub fn save(&self) -> Result<()>;
    pub fn get(&self) -> Arc<RwLock<DatabaseConfig>>;
    pub fn watch(&mut self, callback: impl Fn(DatabaseConfig) + Send + Sync + 'static) -> Result<()>;
    pub fn reload(&mut self) -> Result<()>;
}
```

---

## 5. Logging & Monitoring

### 5.1. Logging

```rust
pub struct Logger {
    level: LogLevel,
    subscribers: Vec<Box<dyn LogSubscriber>>,
}

pub trait LogSubscriber: Send + Sync {
    fn log(&self, record: &LogRecord);
}

pub enum LogLevel {
    Trace,
    Debug,
    Info,
    Warn,
    Error,
}

pub struct LogRecord {
    pub level: LogLevel,
    pub message: String,
    pub timestamp: DateTime<Utc>,
    pub module: String,
    pub file: Option<String>,
    pub line: Option<u32>,
}
```

### 5.2. Metrics

```rust
pub struct Metrics {
    counters: HashMap<String, AtomicU64>,
    gauges: HashMap<String, AtomicU64>,
    histograms: HashMap<String, Histogram>,
}

pub struct Histogram {
    buckets: Vec<f64>,
    counts: Vec<AtomicU64>,
}

impl Metrics {
    pub fn new() -> Self;
    pub fn increment(&self, name: &str, value: u64);
    pub fn set_gauge(&self, name: &str, value: u64);
    pub fn record_histogram(&self, name: &str, value: f64);
    pub fn export_prometheus(&self) -> String;
}
```

---

## 6. Следующие шаги

1. ✅ Проектирование завершено
2. ⏳ Начать реализацию базовых структур
3. ⏳ Реализовать Memory Storage
4. ⏳ Реализовать WAL Manager
5. ⏳ Реализовать Transaction Manager

---

**Последнее обновление:** 2024-12-05

