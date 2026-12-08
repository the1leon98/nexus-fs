//! Shared helpers. Every test works in its own temporary directory.

#![allow(dead_code)] // Each test binary uses a different subset.

use nexus_db::Db;
use nexus_db::repo::roots::{RootKind, RootStatus, StorageRoot};
use nexus_db::repo::volumes::{FsType, Volume};
use nexus_protocol::RootId;
use tempfile::TempDir;

pub const VOLUME_ID: &str = r"\\?\Volume{00000000-0000-0000-0000-000000000001}\";

pub async fn migrated_db() -> (TempDir, Db) {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(dir.path().join("database").join("nexus.db"))
        .await
        .unwrap();
    db.migrate(dir.path().join("backups")).await.unwrap();
    (dir, db)
}

/// Deletes the folder of a test. This only works once all its databases are closed.
pub async fn close(dir: TempDir, db: Db) {
    db.close().await;
    dir.close().unwrap();
}

pub fn volume() -> Volume {
    Volume {
        volume_id: VOLUME_ID.to_owned(),
        serial: 0x1234_ABCD,
        fs_type: FsType::Ntfs,
        label: Some("Daten".to_owned()),
        last_mount_point: Some(r"D:\".to_owned()),
        supports_file_ids: true,
        is_removable: false,
        last_seen_at: 1_000,
    }
}

pub fn root(rel_path: &str) -> StorageRoot {
    StorageRoot {
        root_id: RootId::new(),
        kind: RootKind::Native,
        display_name: "Projekte".to_owned(),
        volume_id: VOLUME_ID.to_owned(),
        rel_path: rel_path.to_owned(),
        rel_path_key: rel_path.to_uppercase(),
        status: RootStatus::Online,
        follow_reparse_points: false,
        index_content: true,
        ai_cloud_allowed: false,
        last_full_scan_at: None,
        created_at: 2_000,
        updated_at: 2_000,
    }
}

pub fn now_ms() -> i64 {
    let elapsed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    i64::try_from(elapsed.as_millis()).unwrap()
}
