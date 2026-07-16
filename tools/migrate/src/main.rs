//! Инструмент миграции данных в StalkDB

use anyhow::{Context, Result};
use clap::{Parser, Subcommand};
use stalkdb_relational::column::{Column, DataType};
use stalkdb_relational::database::Database;
use stalkdb_relational::row::Value;
use stalkdb_fulltext::{Document, FullTextIndex};
use stalkdb_keyvalue::{KeyValue, KeyValueStore};
use stalkdb_relational::table::TableSchema;
use std::path::{Path, PathBuf};

#[derive(Parser)]
#[command(name = "stalkdb-migrate")]
#[command(about = "Инструмент для миграции данных в StalkDB")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Миграция из TJ7
    FromTj7 {
        #[arg(short, long)]
        database: PathBuf,
        #[arg(short, long)]
        output: String,
        #[arg(long)]
        schema_only: bool,
    },
    /// Миграция из LStor
    FromLstor {
        #[arg(short, long)]
        store: PathBuf,
        #[arg(short, long)]
        output: String,
    },
    /// Миграция из BH
    FromBh {
        #[arg(short, long)]
        index: PathBuf,
        #[arg(short, long)]
        output: String,
    },
    /// Миграция из CSV
    FromCsv {
        #[arg(short, long)]
        file: PathBuf,
        #[arg(short, long)]
        table: String,
        #[arg(short, long)]
        database: String,
    },
    /// Миграция из JSON
    FromJson {
        #[arg(short, long)]
        file: PathBuf,
        #[arg(short, long)]
        table: String,
        #[arg(short, long)]
        database: String,
    },
}

fn migrate_from_csv(file: &Path, table: &str, db: &Database) -> Result<usize> {
    let mut reader = csv::Reader::from_path(file)
        .with_context(|| format!("Failed to open CSV file {:?}", file))?;
    let headers: Vec<String> = reader
        .headers()
        .context("CSV file has no header row")?
        .iter()
        .map(|h| h.to_string())
        .collect();

    if headers.is_empty() {
        anyhow::bail!("CSV header row is empty");
    }

    if !db.table_exists(table) {
        let schema = TableSchema::new(
            table.to_string(),
            headers
                .iter()
                .map(|name| Column::new(name.clone(), DataType::String(None)))
                .collect(),
        );
        db.create_table(schema)
            .map_err(|e| anyhow::anyhow!("Failed to create table: {}", e))?;
    }

    let relational_table = db
        .get_table(table)
        .map_err(|e| anyhow::anyhow!("Failed to open table: {}", e))?;

    let mut imported = 0usize;
    for record in reader.records() {
        let record = record.context("Failed to read CSV record")?;
        let values: Vec<Value> = record
            .iter()
            .map(|cell| Value::String(cell.to_string()))
            .collect();
        relational_table
            .insert(values)
            .map_err(|e| anyhow::anyhow!("Insert failed at row {}: {}", imported + 1, e))?;
        imported += 1;
    }

    Ok(imported)
}

fn migrate_from_csv_cli(file: &Path, table: &str, database: &str) -> Result<()> {
    let db = Database::new(database.to_string());
    let imported = migrate_from_csv(file, table, &db)?;
    println!(
        "Imported {} row(s) from {:?} into table '{}' (database '{}')",
        imported, file, table, database
    );
    Ok(())
}

fn json_value_to_relational(value: &serde_json::Value) -> Value {
    match value {
        serde_json::Value::Null => Value::Null,
        serde_json::Value::Bool(b) => Value::Boolean(*b),
        serde_json::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                if i >= i32::MIN as i64 && i <= i32::MAX as i64 {
                    Value::Int32(i as i32)
                } else {
                    Value::Int64(i)
                }
            } else if let Some(f) = n.as_f64() {
                Value::Float64(f)
            } else {
                Value::String(n.to_string())
            }
        }
        serde_json::Value::String(s) => Value::String(s.clone()),
        other => Value::Json(other.clone()),
    }
}

fn migrate_from_json(file: &Path, table: &str, db: &Database) -> Result<usize> {
    let content =
        std::fs::read_to_string(file).with_context(|| format!("Failed to read {:?}", file))?;
    let parsed: serde_json::Value =
        serde_json::from_str(&content).context("Invalid JSON in input file")?;

    let rows = match parsed {
        serde_json::Value::Array(items) => items,
        serde_json::Value::Object(map) => {
            if let Some(items) = map.get("rows").and_then(|v| v.as_array()) {
                items.clone()
            } else {
                vec![serde_json::Value::Object(map)]
            }
        }
        other => anyhow::bail!("Expected JSON array or object with 'rows', got {}", other),
    };

    if rows.is_empty() {
        return Ok(0);
    }

    let first_obj = rows[0]
        .as_object()
        .context("JSON rows must be objects with column keys")?;
    let columns: Vec<String> = first_obj.keys().cloned().collect();

    if !db.table_exists(table) {
        let schema = TableSchema::new(
            table.to_string(),
            columns
                .iter()
                .map(|name| Column::new(name.clone(), DataType::String(None)))
                .collect(),
        );
        db.create_table(schema)
            .map_err(|e| anyhow::anyhow!("Failed to create table: {}", e))?;
    }

    let relational_table = db
        .get_table(table)
        .map_err(|e| anyhow::anyhow!("Failed to open table: {}", e))?;

    let mut imported = 0usize;
    for row in rows {
        let obj = row
            .as_object()
            .context("Each JSON row must be an object")?;
        let values: Vec<Value> = columns
            .iter()
            .map(|col| {
                obj.get(col)
                    .map(json_value_to_relational)
                    .unwrap_or(Value::Null)
            })
            .collect();
        relational_table
            .insert(values)
            .map_err(|e| anyhow::anyhow!("Insert failed at row {}: {}", imported + 1, e))?;
        imported += 1;
    }

    Ok(imported)
}

fn migrate_from_json_cli(file: &Path, table: &str, database: &str) -> Result<()> {
    let db = Database::new(database.to_string());
    let imported = migrate_from_json(file, table, &db)?;
    if imported == 0 {
        println!("No rows to import from {:?}", file);
    } else {
        println!(
            "Imported {} row(s) from {:?} into table '{}' (database '{}')",
            imported, file, table, database
        );
    }
    Ok(())
}

fn parse_tj7_datatype(type_name: &str) -> DataType {
    match type_name.to_uppercase().as_str() {
        "INTEGER" | "INT" | "INT32" => DataType::Int32,
        "INT64" | "BIGINT" => DataType::Int64,
        "REAL" | "FLOAT" | "FLOAT64" | "DOUBLE" => DataType::Float64,
        "FLOAT32" => DataType::Float32,
        "TEXT" | "VARCHAR" | "STRING" => DataType::Text,
        "BLOB" | "BYTES" => DataType::Blob,
        "BOOLEAN" | "BOOL" => DataType::Boolean,
        "DATETIME" | "TIMESTAMP" => DataType::DateTime,
        "DATE" => DataType::Date,
        "TIME" => DataType::Time,
        "JSON" => DataType::Json,
        _ => DataType::String(None),
    }
}

fn resolve_json_export(path: &Path, default_name: &str) -> Result<PathBuf> {
    if path.is_file() {
        return Ok(path.to_path_buf());
    }
    let candidate = path.join(default_name);
    if candidate.is_file() {
        return Ok(candidate);
    }
    anyhow::bail!(
        "Expected JSON export file or directory containing {}, got {:?}",
        default_name,
        path
    );
}

fn read_json_export(path: &Path) -> Result<serde_json::Value> {
    let content =
        std::fs::read_to_string(path).with_context(|| format!("Failed to read {:?}", path))?;
    serde_json::from_str(&content).context("Invalid JSON in export file")
}

/// TJ7 JSON export: `{ "tables": [{ "name", "columns": [{name,type}], "rows": [...] }] }`
fn migrate_from_tj7(export_path: &Path, db: &Database, schema_only: bool) -> Result<usize> {
    let export_file = resolve_json_export(export_path, "tj7_export.json")?;
    let parsed = read_json_export(&export_file)?;
    let tables = parsed
        .get("tables")
        .and_then(|v| v.as_array())
        .context("TJ7 export must contain a 'tables' array (use tj7_export --format json)")?;

    let mut imported = 0usize;

    for table_def in tables {
        let obj = table_def
            .as_object()
            .context("Each TJ7 table entry must be a JSON object")?;
        let table_name = obj
            .get("name")
            .and_then(|v| v.as_str())
            .context("TJ7 table missing 'name'")?;

        let columns: Vec<(String, DataType)> = if let Some(cols) = obj.get("columns").and_then(|v| v.as_array()) {
            cols.iter()
                .map(|col| {
                    let col_obj = col
                        .as_object()
                        .context("TJ7 column must be an object with name/type")?;
                    let name = col_obj
                        .get("name")
                        .and_then(|v| v.as_str())
                        .context("TJ7 column missing 'name'")?
                        .to_string();
                    let dtype = col_obj
                        .get("type")
                        .and_then(|v| v.as_str())
                        .map(parse_tj7_datatype)
                        .unwrap_or(DataType::String(None));
                    Ok((name, dtype))
                })
                .collect::<Result<Vec<_>>>()?
        } else {
            anyhow::bail!("TJ7 table '{}' missing 'columns'", table_name);
        };

        if !db.table_exists(table_name) {
            let schema = TableSchema::new(
                table_name.to_string(),
                columns
                    .iter()
                    .map(|(name, dtype)| Column::new(name.clone(), dtype.clone()))
                    .collect(),
            );
            db.create_table(schema)
                .map_err(|e| anyhow::anyhow!("Failed to create table '{}': {}", table_name, e))?;
        }

        if schema_only {
            continue;
        }

        let column_names: Vec<String> = columns.iter().map(|(n, _)| n.clone()).collect();
        let relational_table = db
            .get_table(table_name)
            .map_err(|e| anyhow::anyhow!("Failed to open table '{}': {}", table_name, e))?;

        if let Some(rows) = obj.get("rows").and_then(|v| v.as_array()) {
            for row in rows {
                let values = if let Some(arr) = row.as_array() {
                    arr.iter()
                        .map(json_value_to_relational)
                        .collect::<Vec<_>>()
                } else if let Some(row_obj) = row.as_object() {
                    column_names
                        .iter()
                        .map(|col| {
                            row_obj
                                .get(col)
                                .map(json_value_to_relational)
                                .unwrap_or(Value::Null)
                        })
                        .collect()
                } else {
                    anyhow::bail!("TJ7 row must be object or array");
                };
                relational_table.insert(values).map_err(|e| {
                    anyhow::anyhow!(
                        "Insert failed in table '{}' row {}: {}",
                        table_name,
                        imported + 1,
                        e
                    )
                })?;
                imported += 1;
            }
        }
    }

    Ok(imported)
}

fn json_to_kv_value(value: &serde_json::Value) -> Result<KeyValue> {
    KeyValue::from_json(value.clone()).map_err(|e| anyhow::anyhow!("Invalid KV value: {}", e))
}

/// LStor JSON export: object map or `{ "table": "...", "entries": { key: value } }`
fn migrate_from_lstor(export_path: &Path, store: &KeyValueStore, table_override: Option<&str>) -> Result<usize> {
    let export_file = resolve_json_export(export_path, "lstor_export.json")?;
    let parsed = read_json_export(&export_file)?;

    let (table_name, entries) = match parsed {
        serde_json::Value::Object(map) => {
            if let Some(entries) = map.get("entries").and_then(|v| v.as_object()) {
                let table = table_override
                    .map(str::to_string)
                    .or_else(|| map.get("table").and_then(|v| v.as_str()).map(str::to_string))
                    .unwrap_or_else(|| "data".to_string());
                (table, entries.clone())
            } else {
                (
                    table_override.unwrap_or("data").to_string(),
                    map,
                )
            }
        }
        other => anyhow::bail!("LStor export must be a JSON object, got {}", other),
    };

    if store.get_table(&table_name).is_err() {
        store
            .create_table(table_name.clone())
            .map_err(|e| anyhow::anyhow!("Failed to create KV table: {}", e))?;
    }
    let table = store
        .get_table(&table_name)
        .map_err(|e| anyhow::anyhow!("Failed to open KV table: {}", e))?;

    let mut imported = 0usize;
    for (key, value) in entries {
        table
            .set(key, json_to_kv_value(&value)?)
            .map_err(|e| anyhow::anyhow!("Failed to set key: {}", e))?;
        imported += 1;
    }

    Ok(imported)
}

/// BH JSON export: `{ "documents": [{ "id", "content" | "fields": {...} }] }` or id -> text map
fn migrate_from_bh(export_path: &Path, output_index: &str) -> Result<usize> {
    let export_file = resolve_json_export(export_path, "bh_export.json")?;
    let parsed = read_json_export(&export_file)?;

    let index = FullTextIndex::new(output_index.to_string());
    let mut imported = 0usize;

    let documents: Vec<(String, serde_json::Value)> = if let Some(docs) = parsed.get("documents").and_then(|v| v.as_array()) {
        docs.iter()
            .map(|doc| {
                let obj = doc
                    .as_object()
                    .context("BH document must be a JSON object")?;
                let id = obj
                    .get("id")
                    .and_then(|v| v.as_str())
                    .context("BH document missing 'id'")?
                    .to_string();
                Ok((id, serde_json::Value::Object(obj.clone())))
            })
            .collect::<Result<Vec<_>>>()?
    } else if let Some(map) = parsed.as_object() {
        if map.contains_key("documents") {
            Vec::new()
        } else {
            map.iter()
                .map(|(id, content)| (id.clone(), content.clone()))
                .collect()
        }
    } else {
        anyhow::bail!("BH export must contain 'documents' array or id->content map");
    };

    for (id, doc_value) in documents {
        let mut document = Document::new(id);
        if let Some(obj) = doc_value.as_object() {
            if let Some(fields) = obj.get("fields").and_then(|v| v.as_object()) {
                for (name, value) in fields {
                    document = document.with_field(name.clone(), value_to_string(value));
                }
            } else if let Some(content) = obj.get("content").and_then(|v| v.as_str()) {
                document = document.with_field("content".to_string(), content.to_string());
            } else {
                for (name, value) in obj {
                    if name == "id" {
                        continue;
                    }
                    document = document.with_field(name.clone(), value_to_string(value));
                }
            }
        } else if let Some(text) = doc_value.as_str() {
            document = document.with_field("content".to_string(), text.to_string());
        } else {
            document = document.with_field("content".to_string(), doc_value.to_string());
        }

        index
            .index_document(document)
            .map_err(|e| anyhow::anyhow!("Failed to index document: {}", e))?;
        imported += 1;
    }

    Ok(imported)
}

fn value_to_string(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn migrate_from_tj7_cli(database: &Path, output: &str, schema_only: bool) -> Result<()> {
    let db = Database::new(output.to_string());
    let imported = migrate_from_tj7(database, &db, schema_only)?;
    if schema_only {
        println!(
            "Imported TJ7 schema from {:?} into database '{}'",
            database, output
        );
    } else {
        println!(
            "Imported {} row(s) from TJ7 export {:?} into database '{}'",
            imported, database, output
        );
    }
    Ok(())
}

fn migrate_from_lstor_cli(store_path: &Path, output: &str) -> Result<()> {
    let store = KeyValueStore::new(output.to_string());
    let imported = migrate_from_lstor(store_path, &store, None)?;
    println!(
        "Imported {} key(s) from LStor export {:?} into store '{}'",
        imported, store_path, output
    );
    Ok(())
}

fn migrate_from_bh_cli(index: &Path, output: &str) -> Result<()> {
    let imported = migrate_from_bh(index, output)?;
    println!(
        "Imported {} document(s) from BH export {:?} into index '{}'",
        imported, index, output
    );
    Ok(())
}

fn main() {
    let cli = Cli::parse();

    let result = match &cli.command {
        Commands::FromTj7 {
            database,
            output,
            schema_only,
        } => migrate_from_tj7_cli(database, output, *schema_only),
        Commands::FromLstor { store, output } => migrate_from_lstor_cli(store, output),
        Commands::FromBh { index, output } => migrate_from_bh_cli(index, output),
        Commands::FromCsv {
            file,
            table,
            database,
        } => migrate_from_csv_cli(file, table, database),
        Commands::FromJson {
            file,
            table,
            database,
        } => migrate_from_json_cli(file, table, database),
    };

    if let Err(e) = result {
        eprintln!("Migration failed: {:#}", e);
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalkdb_relational::row::Value;
    use std::io::Write;

    #[test]
    fn test_migrate_from_csv() {
        let temp = std::env::temp_dir().join("stalkdb_migrate_csv_test");
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(&temp).unwrap();
        let csv_path = temp.join("data.csv");
        {
            let mut f = std::fs::File::create(&csv_path).unwrap();
            writeln!(f, "id,name").unwrap();
            writeln!(f, "1,Alice").unwrap();
            writeln!(f, "2,Bob").unwrap();
        }

        let db = Database::new("test_db".to_string());
        migrate_from_csv(&csv_path, "people", &db).unwrap();
        let table = db.get_table("people").unwrap();
        assert_eq!(table.select(None).unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(&temp);
    }

    #[test]
    fn test_migrate_from_json() {
        let temp = std::env::temp_dir().join("stalkdb_migrate_json_test");
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(&temp).unwrap();
        let json_path = temp.join("data.json");
        std::fs::write(
            &json_path,
            r#"[
                {"id": "1", "name": "Alice"},
                {"id": "2", "name": "Bob"}
            ]"#,
        )
        .unwrap();

        let db = Database::new("json_db".to_string());
        migrate_from_json(&json_path, "people", &db).unwrap();
        let table = db.get_table("people").unwrap();
        assert_eq!(table.select(None).unwrap().len(), 2);
        let row = &table.select(None).unwrap()[0];
        assert!(matches!(&row.values[1], Value::String(s) if s == "Alice"));
        let _ = std::fs::remove_dir_all(&temp);
    }

    #[test]
    fn test_migrate_from_tj7_json() {
        let temp = std::env::temp_dir().join("stalkdb_migrate_tj7_test");
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(&temp).unwrap();
        let json_path = temp.join("tj7_export.json");
        std::fs::write(
            &json_path,
            r#"{
                "tables": [{
                    "name": "users",
                    "columns": [
                        {"name": "id", "type": "INTEGER"},
                        {"name": "name", "type": "TEXT"}
                    ],
                    "rows": [
                        {"id": 1, "name": "Alice"},
                        {"id": 2, "name": "Bob"}
                    ]
                }]
            }"#,
        )
        .unwrap();

        let db = Database::new("tj7_db".to_string());
        let imported = migrate_from_tj7(&json_path, &db, false).unwrap();
        assert_eq!(imported, 2);
        assert!(db.table_exists("users"));
        let table = db.get_table("users").unwrap();
        assert_eq!(table.select(None).unwrap().len(), 2);
        let _ = std::fs::remove_dir_all(&temp);
    }

    #[test]
    fn test_migrate_from_lstor_json() {
        let temp = std::env::temp_dir().join("stalkdb_migrate_lstor_test");
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(&temp).unwrap();
        let json_path = temp.join("lstor_export.json");
        std::fs::write(
            &json_path,
            r#"{
                "table": "cache",
                "entries": {
                    "key1": "value1",
                    "key2": 42
                }
            }"#,
        )
        .unwrap();

        let store = KeyValueStore::new("lstor_store".to_string());
        let imported = migrate_from_lstor(&json_path, &store, None).unwrap();
        assert_eq!(imported, 2);
        let table = store.get_table("cache").unwrap();
        assert!(table.get("key1").unwrap().is_some());
        let _ = std::fs::remove_dir_all(&temp);
    }

    #[test]
    fn test_migrate_from_bh_json() {
        let temp = std::env::temp_dir().join("stalkdb_migrate_bh_test");
        let _ = std::fs::remove_dir_all(&temp);
        std::fs::create_dir_all(&temp).unwrap();
        let json_path = temp.join("bh_export.json");
        std::fs::write(
            &json_path,
            r#"{
                "documents": [
                    {"id": "doc1", "content": "hello world"},
                    {"id": "doc2", "fields": {"title": "Test", "body": "content"}}
                ]
            }"#,
        )
        .unwrap();

        let imported = migrate_from_bh(&json_path, "bh_index").unwrap();
        assert_eq!(imported, 2);
        let _ = std::fs::remove_dir_all(&temp);
    }
}
