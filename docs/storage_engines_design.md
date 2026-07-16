# Проектирование движков хранения StalkDB

## Дата создания: 2024-12-05
## Статус: ✅ Проектирование завершено

---

## 1. Реляционный движок (TJ7-RS)

### 1.1. Архитектура

```
┌─────────────────────────────────────────┐
│      Relational Engine                   │
└──────────────┬──────────────────────────┘
               │
    ┌──────────┼──────────┐
    │          │          │
┌───▼───┐ ┌───▼───┐ ┌───▼──────┐
│Table  │ │Query  │ │Index     │
│Manager│ │Engine │ │Manager   │
└───┬───┘ └───┬───┘ └───┬──────┘
    │         │         │
    └─────────┼─────────┘
              │
    ┌─────────▼─────────┐
    │  Query Optimizer  │
    └───────────────────┘
```

### 1.2. Основные структуры

#### Database
```rust
pub struct Database {
    pub name: String,
    pub tables: Arc<RwLock<HashMap<String, Table>>>,
    pub schemas: Arc<RwLock<HashMap<String, Schema>>>,
    pub config: DatabaseConfig,
    pub transaction_manager: Arc<TransactionManager>,
}

impl Database {
    pub fn new(name: String, config: DatabaseConfig) -> Result<Self>;
    pub fn create_table(&self, schema: TableSchema) -> Result<()>;
    pub fn drop_table(&self, name: &str) -> Result<()>;
    pub fn get_table(&self, name: &str) -> Result<Arc<RwLock<Table>>>;
    pub fn execute_query(&self, query: Query) -> Result<QueryResult>;
}
```

#### Table
```rust
pub struct Table {
    pub name: String,
    pub schema: TableSchema,
    pub rows: Vec<Row>,
    pub indexes: HashMap<String, Index>,
    pub constraints: Vec<Constraint>,
    pub metadata: TableMetadata,
    pub storage: Arc<dyn Storage>,
}

pub struct TableSchema {
    pub name: String,
    pub columns: Vec<Column>,
    pub primary_key: Option<Vec<String>>,
    pub foreign_keys: Vec<ForeignKey>,
}

pub struct Column {
    pub name: String,
    pub data_type: DataType,
    pub nullable: bool,
    pub default: Option<Value>,
    pub unique: bool,
}

pub enum DataType {
    Int32,
    Int64,
    Float32,
    Float64,
    String(Option<usize>),  // max length, None = unlimited
    Text,
    Blob,
    DateTime,
    Date,
    Time,
    Boolean,
    Json,
    Array(Box<DataType>),
}
```

#### Row
```rust
pub struct Row {
    pub id: RowId,
    pub values: Vec<Value>,
    pub version: u64,  // Для MVCC
}

pub type RowId = u64;

pub enum Value {
    Null,
    Int32(i32),
    Int64(i64),
    Float32(f32),
    Float64(f64),
    String(String),
    Blob(Vec<u8>),
    DateTime(DateTime<Utc>),
    Date(NaiveDate),
    Time(NaiveTime),
    Boolean(bool),
    Json(serde_json::Value),
    Array(Vec<Value>),
}
```

### 1.3. Query Engine

#### Query AST
```rust
pub enum Query {
    Select(SelectQuery),
    Insert(InsertQuery),
    Update(UpdateQuery),
    Delete(DeleteQuery),
    CreateTable(CreateTableQuery),
    DropTable(DropTableQuery),
    CreateIndex(CreateIndexQuery),
    DropIndex(DropIndexQuery),
}

pub struct SelectQuery {
    pub columns: Vec<SelectColumn>,
    pub from: Vec<TableRef>,
    pub joins: Vec<Join>,
    pub where_clause: Option<Expression>,
    pub group_by: Vec<Expression>,
    pub having: Option<Expression>,
    pub order_by: Vec<OrderBy>,
    pub limit: Option<u64>,
    pub offset: Option<u64>,
}

pub enum SelectColumn {
    All,
    AllFromTable(String),
    Column(ColumnRef),
    Expression(Expression, Option<String>),  // expression, alias
}

pub enum Expression {
    Column(ColumnRef),
    Literal(Value),
    BinaryOp {
        left: Box<Expression>,
        op: BinaryOperator,
        right: Box<Expression>,
    },
    UnaryOp {
        op: UnaryOperator,
        expr: Box<Expression>,
    },
    FunctionCall {
        name: String,
        args: Vec<Expression>,
    },
    Subquery(Box<SelectQuery>),
    Case {
        condition: Box<Expression>,
        then: Box<Expression>,
        else_expr: Option<Box<Expression>>,
    },
}

pub enum BinaryOperator {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    Like,
    ILike,
    In,
    And,
    Or,
    Add,
    Sub,
    Mul,
    Div,
    Mod,
}
```

#### Query Executor
```rust
pub struct QueryExecutor {
    optimizer: QueryOptimizer,
    planner: QueryPlanner,
}

impl QueryExecutor {
    pub fn new() -> Self;
    pub fn execute(&self, query: Query, database: &Database) -> Result<QueryResult>;
    pub fn execute_select(&self, query: SelectQuery, database: &Database) -> Result<QueryResult>;
    pub fn execute_insert(&self, query: InsertQuery, database: &Database) -> Result<u64>;
    pub fn execute_update(&self, query: UpdateQuery, database: &Database) -> Result<u64>;
    pub fn execute_delete(&self, query: DeleteQuery, database: &Database) -> Result<u64>;
}
```

### 1.4. Index Manager

#### Index Types
```rust
pub enum IndexType {
    BTree,
    Hash,
    FullText,
}

pub trait Index: Send + Sync {
    fn insert(&mut self, key: &[u8], value: RowId) -> Result<()>;
    fn delete(&mut self, key: &[u8], value: RowId) -> Result<()>;
    fn lookup(&self, key: &[u8]) -> Result<Vec<RowId>>;
    fn range_scan(&self, min: &[u8], max: &[u8]) -> Result<Vec<RowId>>;
    fn size(&self) -> usize;
}

pub struct BTreeIndex {
    tree: BTreeMap<Vec<u8>, Vec<RowId>>,
    columns: Vec<String>,
}

pub struct HashIndex {
    map: HashMap<Vec<u8>, Vec<RowId>>,
    columns: Vec<String>,
}
```

---

## 2. Key-Value движок (LStor-RS)

### 2.1. Архитектура

```
┌─────────────────────────────────────────┐
│      Key-Value Engine                   │
└──────────────┬──────────────────────────┘
               │
    ┌──────────┼──────────┐
    │          │          │
┌───▼───┐ ┌───▼───┐ ┌───▼──────┐
│Table  │ │Index  │ │Cache     │
│Manager│ │Manager│ │Manager   │
└───┬───┘ └───┬───┘ └───┬──────┘
    │         │         │
    └─────────┼─────────┘
              │
    ┌─────────▼─────────┐
    │  TTL Manager      │
    └───────────────────┘
```

### 2.2. Основные структуры

#### KeyValueStore
```rust
pub struct KeyValueStore {
    pub name: String,
    pub tables: Arc<RwLock<HashMap<String, KeyValueTable>>>,
    pub config: KeyValueConfig,
}

pub struct KeyValueTable {
    pub name: String,
    pub data: HashMap<String, KeyValueEntry>,
    pub indexes: HashMap<String, Box<dyn Index>>,
    pub ttl_manager: TTLManager,
    pub cache: Option<LRUCache<String, LStorValue>>,
}

pub struct KeyValueEntry {
    pub key: String,
    pub value: LStorValue,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub expires_at: Option<DateTime<Utc>>,
    pub version: u64,
}

pub enum LStorValue {
    Int(i32),
    Int64(i64),
    Float(f64),
    String(String),
    Blob(Vec<u8>),
    List(Vec<LStorValue>),
    Map(HashMap<String, LStorValue>),
    Json(serde_json::Value),
}
```

### 2.3. Операции

```rust
impl KeyValueTable {
    pub fn new(name: String) -> Self;
    
    pub fn get(&self, key: &str) -> Result<Option<&LStorValue>>;
    pub fn set(&mut self, key: String, value: LStorValue) -> Result<()>;
    pub fn delete(&mut self, key: &str) -> Result<bool>;
    pub fn exists(&self, key: &str) -> bool;
    
    pub fn get_with_ttl(&mut self, key: &str, ttl: Duration) -> Result<Option<&LStorValue>>;
    
    pub fn batch_get(&self, keys: &[&str]) -> Result<HashMap<String, LStorValue>>;
    pub fn batch_set(&mut self, entries: HashMap<String, LStorValue>) -> Result<()>;
    pub fn batch_delete(&mut self, keys: &[&str]) -> Result<usize>;
    
    pub fn scan(&self, prefix: &str) -> Result<Vec<(String, LStorValue)>>;
    pub fn range_scan(&self, min: &str, max: &str) -> Result<Vec<(String, LStorValue)>>;
    
    pub fn create_index(&mut self, name: String, index_type: IndexType) -> Result<()>;
    pub fn drop_index(&mut self, name: &str) -> Result<()>;
}
```

### 2.4. TTL Manager

```rust
pub struct TTLManager {
    expirations: BTreeMap<DateTime<Utc>, Vec<String>>,
    key_expirations: HashMap<String, DateTime<Utc>>,
}

impl TTLManager {
    pub fn new() -> Self;
    pub fn set_ttl(&mut self, key: String, ttl: Duration) -> Result<()>;
    pub fn get_ttl(&self, key: &str) -> Option<Duration>;
    pub fn remove_ttl(&mut self, key: &str);
    pub fn cleanup_expired(&mut self) -> Vec<String>;
    pub fn next_expiration(&self) -> Option<DateTime<Utc>>;
}
```

---

## 3. Full-Text Search Engine (BH-RS)

### 3.1. Архитектура

```
┌─────────────────────────────────────────┐
│      Full-Text Search Engine            │
└──────────────┬──────────────────────────┘
               │
    ┌──────────┼──────────┐
    │          │          │
┌───▼───┐ ┌───▼───┐ ┌───▼──────┐
│Indexer│ │Searcher│ │Ranking   │
│       │ │        │ │Engine    │
└───┬───┘ └───┬───┘ └───┬──────┘
    │         │         │
    └─────────┼─────────┘
              │
    ┌─────────▼─────────┐
    │  HArray (Trie)    │
    │  + Inverted Index │
    └───────────────────┘
```

### 3.2. Основные структуры

#### FullTextIndex
```rust
pub struct FullTextIndex {
    pub name: String,
    pub harray: HArray,
    pub inverted_index: InvertedIndex,
    pub config: FullTextConfig,
}

pub struct InvertedIndex {
    // term -> list of (document_id, positions, frequency)
    index: HashMap<String, PostingList>,
    document_count: usize,
}

pub struct PostingList {
    postings: Vec<Posting>,
}

pub struct Posting {
    pub document_id: u64,
    pub positions: Vec<u32>,
    pub frequency: u32,
    pub field: Option<String>,
}
```

### 3.3. HArray (портированная структура)

```rust
pub struct HArray {
    header: Vec<u32>,
    content_pages: Vec<ContentPage>,
    var_pages: Vec<VarPage>,
    branch_pages: Vec<BranchPage>,
    block_pages: Vec<BlockPage>,
    comparator: Comparator,
}

pub enum Comparator {
    String,
    Int32,
    Float,
    UInt32,
}

impl HArray {
    pub fn new() -> Self;
    pub fn init(&mut self, header_base: u8);
    pub fn insert(&mut self, key: &[u32], value: u32) -> Result<()>;
    pub fn get_value_by_key(&self, key: &[u32]) -> Option<u32>;
    pub fn has_part_key(&self, key: &[u32]) -> bool;
    pub fn del_value_by_key(&mut self, key: &[u32]) -> Result<bool>;
    pub fn get_keys_and_values_by_range(
        &self,
        min: &[u32],
        max: &[u32],
    ) -> Vec<HArrayPair>;
    pub fn scan_keys_and_values<F>(&self, visitor: F)
    where
        F: FnMut(&[u32], u32) -> bool;
    pub fn save_to_file(&self, path: &Path) -> Result<()>;
    pub fn load_from_file(&mut self, path: &Path) -> Result<()>;
    pub fn rebuild(&mut self) -> Result<()>;
}
```

### 3.4. Indexer

```rust
pub struct Indexer {
    stemmer: Stemmer,
    tokenizer: Tokenizer,
    stop_words: HashSet<String>,
}

impl Indexer {
    pub fn new(language: Language) -> Self;
    pub fn index_document(
        &self,
        index: &mut FullTextIndex,
        document_id: u64,
        content: &str,
        fields: Option<HashMap<String, String>>,
    ) -> Result<()>;
    pub fn tokenize(&self, text: &str) -> Vec<Token>;
    pub fn stem(&self, word: &str) -> String;
    pub fn normalize(&self, word: &str) -> String;
}

pub struct Token {
    pub text: String,
    pub position: u32,
    pub field: Option<String>,
}
```

### 3.5. Searcher

```rust
pub struct Searcher {
    index: Arc<FullTextIndex>,
    ranker: Box<dyn Ranker>,
}

impl Searcher {
    pub fn new(index: Arc<FullTextIndex>) -> Self;
    pub fn search(&self, query: &SearchQuery) -> Result<SearchResults>;
    pub fn search_boolean(&self, query: &BooleanQuery) -> Result<SearchResults>;
    pub fn search_phrase(&self, query: &PhraseQuery) -> Result<SearchResults>;
}

pub struct SearchQuery {
    pub query: String,
    pub query_type: QueryType,
    pub limit: Option<usize>,
    pub offset: Option<usize>,
    pub fields: Option<Vec<String>>,
}

pub enum QueryType {
    Boolean,
    Phrase,
    Fuzzy,
    Wildcard,
}

pub struct SearchResults {
    pub total: usize,
    pub hits: Vec<SearchHit>,
    pub took: Duration,
}

pub struct SearchHit {
    pub document_id: u64,
    pub score: f64,
    pub highlights: Vec<Highlight>,
}
```

### 3.6. Ranking

```rust
pub trait Ranker: Send + Sync {
    fn rank(&self, query: &SearchQuery, postings: &[Posting]) -> Vec<ScoredDocument>;
}

pub struct TFIDFRanker {
    index: Arc<FullTextIndex>,
}

pub struct BM25Ranker {
    index: Arc<FullTextIndex>,
    k1: f64,
    b: f64,
}

impl Ranker for TFIDFRanker {
    fn rank(&self, query: &SearchQuery, postings: &[Posting]) -> Vec<ScoredDocument> {
        // TF-IDF ranking implementation
    }
}

impl Ranker for BM25Ranker {
    fn rank(&self, query: &SearchQuery, postings: &[Posting]) -> Vec<ScoredDocument> {
        // BM25 ranking implementation
    }
}
```

---

## 4. Интеграция движков

### 4.1. Query Router

```rust
pub struct QueryRouter {
    relational: Arc<RelationalEngine>,
    keyvalue: Arc<KeyValueEngine>,
    fulltext: Arc<FullTextEngine>,
}

impl QueryRouter {
    pub fn new(
        relational: Arc<RelationalEngine>,
        keyvalue: Arc<KeyValueEngine>,
        fulltext: Arc<FullTextEngine>,
    ) -> Self;
    
    pub fn route(&self, query: &Query) -> Result<QueryResult> {
        match query {
            Query::Select(q) => self.route_select(q),
            Query::KeyValue(q) => self.route_keyvalue(q),
            Query::FullText(q) => self.route_fulltext(q),
            Query::Combined(q) => self.route_combined(q),
        }
    }
}
```

### 4.2. Комбинированные запросы

```rust
pub struct CombinedQuery {
    pub relational: Option<SelectQuery>,
    pub keyvalue: Option<KeyValueQuery>,
    pub fulltext: Option<SearchQuery>,
    pub join_type: JoinType,
}

pub enum JoinType {
    Inner,
    Left,
    Right,
    Full,
}
```

---

## 5. Следующие шаги

1. ✅ Проектирование завершено
2. ⏳ Начать реализацию реляционного движка
3. ⏳ Начать реализацию key-value движка
4. ⏳ Начать портирование HArray
5. ⏳ Реализовать Query Router

---

**Последнее обновление:** 2024-12-05

