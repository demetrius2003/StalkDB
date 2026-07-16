//! Integration: snapshot baseline + WAL replay восстанавливают storage после «сбоя»

use stalkdb_core::error_recovery::ErrorRecoveryManager;
use stalkdb_core::snapshot::{SnapshotConfig, SnapshotManager};
use stalkdb_core::storage::{MemoryStorage, Storage};
use stalkdb_core::wal::{WALConfig, WALEntry, WALManager, WALOperation};
use std::sync::{Arc, Mutex};

#[test]
fn test_snapshot_plus_wal_recovery() {
    let temp = std::env::temp_dir().join("stalkdb_recovery_integration");
    let _ = std::fs::remove_dir_all(&temp);
    std::fs::create_dir_all(&temp).unwrap();

    let mut storage = MemoryStorage::new();
    storage.write(b"baseline", b"from_snapshot").unwrap();

    let mut snap_mgr = SnapshotManager::new(&temp, SnapshotConfig::default()).unwrap();
    snap_mgr.create(&storage, 1, None).unwrap();

    // Симулируем потерю in-memory состояния после snapshot
    storage.clear_all().unwrap();
    assert!(storage.read(b"baseline").unwrap().is_none());

    let wal_path = temp.join("recovery.wal");
    let mut wal = WALManager::new(&wal_path, WALConfig::default()).unwrap();
    wal.append(WALEntry::new(
        1,
        WALOperation::Write {
            key: b"wal_key".to_vec(),
            value: b"wal_value".to_vec(),
        },
    ))
    .unwrap();

    let recovery = ErrorRecoveryManager::new(
        100,
        Some(Arc::new(Mutex::new(wal))),
        Some(Arc::new(snap_mgr)),
    );

    assert!(recovery.recover_storage(&mut storage).unwrap());
    assert_eq!(
        storage.read(b"baseline").unwrap(),
        Some(b"from_snapshot".to_vec())
    );
    assert_eq!(
        storage.read(b"wal_key").unwrap(),
        Some(b"wal_value".to_vec())
    );

    let _ = std::fs::remove_dir_all(&temp);
}
