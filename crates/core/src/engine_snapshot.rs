//! Формат multimodal snapshot (движки сериализуются в JSON-блоки в `stalkdb-api`).

use serde::{Deserialize, Serialize};

/// Версия формата `engines.json` внутри snapshot-директории.
pub const MULTIMODAL_SNAPSHOT_VERSION: u32 = 1;

/// Имя файла с состоянием движков рядом с `data` (KV storage snapshot).
pub const ENGINES_SNAPSHOT_FILE: &str = "engines.json";

/// Обёртка для relational / keyvalue / fulltext JSON payloads.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MultimodalSnapshotEnvelope {
    pub version: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relational_json: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub keyvalue_json: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fulltext_json: Option<String>,
}

impl MultimodalSnapshotEnvelope {
    pub fn empty() -> Self {
        Self {
            version: MULTIMODAL_SNAPSHOT_VERSION,
            relational_json: None,
            keyvalue_json: None,
            fulltext_json: None,
        }
    }
}
