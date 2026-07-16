#![no_main]

use libfuzzer_sys::fuzz_target;
use stalkdb_core::cross_model_transaction::{
    CrossModelOperation, CrossModelTransactionManager, DataModel,
};

fn lossy_slice(data: &[u8], start: usize, len: usize) -> String {
    if start >= data.len() {
        return String::new();
    }
    let end = (start + len).min(data.len());
    String::from_utf8_lossy(&data[start..end]).to_string()
}

fuzz_target!(|data: &[u8]| {
    if data.is_empty() {
        return;
    }

    let kind = data[0] % 3;
    let idx = data.get(1).copied().unwrap_or(0) as usize;
    let op_name = lossy_slice(data, 2, data.len().saturating_sub(2));
    let secondary = lossy_slice(data, data.len() / 3, data.len().saturating_sub(data.len() / 3));

    let operation = match kind {
        0 => CrossModelOperation::Relational {
            model: DataModel::Relational,
            operation: op_name,
            params: if secondary.is_empty() {
                vec![]
            } else {
                vec![secondary]
            },
            old_value: None,
            result: None,
        },
        1 => CrossModelOperation::KeyValue {
            model: DataModel::KeyValue,
            operation: if op_name.is_empty() {
                "GET".to_string()
            } else {
                op_name
            },
            key: secondary,
            value: None,
            old_value: None,
            result: None,
        },
        _ => CrossModelOperation::FullText {
            model: DataModel::FullText,
            operation: if op_name.is_empty() {
                "SEARCH".to_string()
            } else {
                op_name
            },
            index_name: secondary,
            params: vec![],
            old_value: None,
            result: None,
        },
    };

    let _ = CrossModelTransactionManager::validate_operation(&operation, idx);
});
