//! Shared helpers. Every test works in its own temporary directory.

#![allow(dead_code)] // Each test binary uses a different subset.

use nexus_db::Db;
use nexus_db::repo::entries::{self, EntryKind, IndexState, NewEntry};
use nexus_db::repo::roots::{RootKind, RootStatus, StorageRoot};
use nexus_db::repo::volumes::{FsType, Volume};
use nexus_protocol::{FileId, RootId};
use sqlx::SqliteConnection;
use tempfile::TempDir;

pub const VOLUME_ID: &str = r"\\?\Volume{00000000-0000-0000-0000-000000000001}\";

pub async fn migrated_db() -> (TempDir, Db) {
    let dir = tempfile::tempdir().unwrap();
    let db = Db::open(dir.path().join("database").join("nexus.db"))
        .await
        .unwrap();
    db.migrate(dir.path().join("backups"), test_sort_key)
        .await
        .unwrap();
    (dir, db)
}

/// Stand-in for `nexus_filesystem::natural_sort_key`. The tests here start from an empty database,
/// so the backfill of `Db::migrate` never calls it; the exact order is tested in `nexus-filesystem`
/// and through `files.list`.
pub fn test_sort_key(name: &str) -> String {
    name.to_uppercase()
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

/// A valid index entry for tests. The name is the last segment of `rel_path`.
pub fn entry(root_id: RootId, parent_id: Option<i64>, rel_path: &str, kind: EntryKind) -> NewEntry {
    let name = rel_path.rsplit('\\').next().unwrap_or_default().to_owned();
    let ext = if kind == EntryKind::File {
        name.rsplit_once('.')
            .map(|(_, extension)| extension.to_lowercase())
    } else {
        None
    };
    NewEntry {
        uid: FileId::new(),
        root_id,
        parent_id,
        name: name.clone(),
        name_key: name.to_uppercase(),
        rel_path: rel_path.to_owned(),
        rel_path_key: rel_path.to_uppercase(),
        kind,
        ext,
        size: (kind == EntryKind::File).then_some(0),
        created_at: 1_000,
        modified_at: 1_000,
        attributes: 0,
        link_count: 1,
        fs_file_id: None,
        reparse_tag: None,
        reparse_target: None,
        dir_case_sensitive: false,
        content_hash: None,
        hash_mtime: None,
        index_state: IndexState::Ok,
        index_error: None,
        scan_generation: 1,
        indexed_at: 2_000,
        sort_key: test_sort_key(&name),
    }
}

/// Inserts one entry and returns its internal identifier.
pub async fn insert_entry(conn: &mut SqliteConnection, entry: &NewEntry) -> i64 {
    entries::upsert_batch(conn, std::slice::from_ref(entry))
        .await
        .unwrap();
    entries::get_by_rel_path(conn, entry.root_id, &entry.rel_path_key)
        .await
        .unwrap()
        .expect("entry was inserted")
        .entry_id
}
