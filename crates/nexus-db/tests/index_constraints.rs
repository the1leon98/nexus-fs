//! Negative tests for every CHECK, UNIQUE and FOREIGN KEY rule of migration 0002.

#![allow(clippy::unwrap_used)]

mod common;

use nexus_db::repo::entries::EntryKind;
use nexus_db::repo::roots;
use nexus_db::repo::scans::{self, ScanKind};
use nexus_db::repo::volumes;
use nexus_db::{Db, SqliteConnection};
use nexus_protocol::RootId;
use tempfile::TempDir;

const CHECK: &str = "CHECK constraint failed";
const UNIQUE: &str = "UNIQUE constraint failed";
const FOREIGN_KEY: &str = "FOREIGN KEY constraint failed";
const NOT_NULL: &str = "NOT NULL constraint failed";

/// One volume, one root, three entries (root folder and two files) and one scan run.
async fn seeded() -> (TempDir, Db, RootId) {
    let (dir, db) = common::migrated_db().await;
    let root_id = db
        .write(async |conn| {
            volumes::insert(conn, &common::volume()).await?;
            let root = common::root("Projects");
            roots::insert(conn, &root).await?;

            let folder = common::entry(root.root_id, None, "", EntryKind::Dir);
            let folder_id = common::insert_entry(&mut *conn, &folder).await;
            let first = common::entry(root.root_id, Some(folder_id), "first.txt", EntryKind::File);
            let first_id = common::insert_entry(&mut *conn, &first).await;
            let second =
                common::entry(root.root_id, Some(folder_id), "second.txt", EntryKind::File);
            common::insert_entry(&mut *conn, &second).await;

            sqlx::query(
                "INSERT INTO content_index (entry_id, indexed_hash, extractor, char_count, \
                 truncated, indexed_at) VALUES (?1, zeroblob(32), 'plaintext-v1', 0, 0, 1)",
            )
            .bind(first_id)
            .execute(&mut *conn)
            .await?;

            scans::start(conn, root.root_id, 1, ScanKind::Full, 1).await?;
            Ok(root.root_id)
        })
        .await
        .unwrap();
    (dir, db, root_id)
}

async fn run(conn: &mut SqliteConnection, sql: &'static str) -> Result<(), String> {
    sqlx::query(sql)
        .execute(conn)
        .await
        .map(|_| ())
        .map_err(|error| error.to_string())
}

async fn assert_rejected(db: &Db, cases: &[(&'static str, &str)]) {
    for &(sql, expected) in cases {
        let outcome = db
            .write(async |conn| Ok(run(conn, sql).await))
            .await
            .unwrap();
        let message = outcome.expect_err(sql);
        assert!(message.contains(expected), "{sql}\n  -> {message}");
    }
}

#[tokio::test]
async fn file_entries_rules() {
    let (dir, db, _root_id) = seeded().await;
    assert_rejected(
        &db,
        &[
            ("UPDATE file_entries SET kind = 'stream'", CHECK),
            ("UPDATE file_entries SET size = -1", CHECK),
            ("UPDATE file_entries SET kind = 'file', size = NULL", CHECK),
            ("UPDATE file_entries SET rel_path = 'broken\\'", CHECK),
            ("UPDATE file_entries SET fs_file_id = zeroblob(7)", CHECK),
            ("UPDATE file_entries SET fs_file_id = zeroblob(17)", CHECK),
            ("UPDATE file_entries SET dir_case_sensitive = 2", CHECK),
            ("UPDATE file_entries SET index_state = 'unknown'", CHECK),
            ("UPDATE file_entries SET content_hash = zeroblob(31)", CHECK),
            (
                "UPDATE file_entries SET content_hash = zeroblob(32), hash_mtime = NULL",
                CHECK,
            ),
            ("UPDATE file_entries SET uid = NULL", NOT_NULL),
            ("UPDATE file_entries SET root_id = 'missing'", FOREIGN_KEY),
            ("UPDATE file_entries SET parent_id = 999999", FOREIGN_KEY),
            (
                "UPDATE file_entries SET uid = \
                 (SELECT uid FROM file_entries ORDER BY entry_id LIMIT 1)",
                UNIQUE,
            ),
            ("UPDATE file_entries SET rel_path_key = 'FIRST.TXT'", UNIQUE),
            ("UPDATE file_entries SET name_key = 'FIRST.TXT'", UNIQUE),
        ],
    )
    .await;

    common::close(dir, db).await;
}

#[tokio::test]
async fn content_index_rules() {
    let (dir, db, _root_id) = seeded().await;
    assert_rejected(
        &db,
        &[
            (
                "UPDATE content_index SET indexed_hash = zeroblob(31)",
                CHECK,
            ),
            ("UPDATE content_index SET char_count = -1", CHECK),
            ("UPDATE content_index SET truncated = 2", CHECK),
            ("UPDATE content_index SET entry_id = 999999", FOREIGN_KEY),
            (
                "INSERT INTO content_index SELECT * FROM content_index",
                UNIQUE,
            ),
            (
                "INSERT INTO content_index (entry_id, indexed_hash, extractor, char_count, \
                 truncated, indexed_at) VALUES (999999, zeroblob(32), 'x', 0, 0, 1)",
                FOREIGN_KEY,
            ),
        ],
    )
    .await;

    common::close(dir, db).await;
}

#[tokio::test]
async fn scan_runs_rules() {
    let (dir, db, _root_id) = seeded().await;
    assert_rejected(
        &db,
        &[
            (
                "INSERT INTO scan_runs (scan_id, root_id, generation, kind, status) \
                 SELECT 'invalid-kind', root_id, 1, 'incremental', 'running' FROM storage_roots",
                CHECK,
            ),
            (
                "INSERT INTO scan_runs (scan_id, root_id, generation, kind, status) \
                 SELECT 'invalid-status', root_id, 1, 'full', 'paused' FROM storage_roots",
                CHECK,
            ),
            (
                "INSERT INTO scan_runs (scan_id, root_id, generation, kind, status, stats_json) \
                 SELECT 'invalid-json', root_id, 1, 'full', 'running', '{broken' FROM storage_roots",
                CHECK,
            ),
            (
                "INSERT INTO scan_runs (scan_id, root_id, generation, kind, status) \
                 VALUES ('missing-root', 'missing', 1, 'full', 'running')",
                FOREIGN_KEY,
            ),
            (
                "INSERT INTO scan_runs (scan_id, root_id, generation, kind, status) \
                 SELECT 'missing-generation', root_id, NULL, 'full', 'running' FROM storage_roots",
                NOT_NULL,
            ),
            ("INSERT INTO scan_runs SELECT * FROM scan_runs", UNIQUE),
        ],
    )
    .await;

    common::close(dir, db).await;
}

#[tokio::test]
async fn removing_a_root_cascades_to_its_entries_and_scans() {
    let (dir, db, root_id) = seeded().await;
    let deleted = db
        .write(async |conn| roots::delete(conn, root_id).await)
        .await
        .unwrap();
    assert!(deleted);

    let mut conn = db.read().await.unwrap();
    for (table, sql) in [
        ("file_entries", "SELECT count(*) FROM file_entries"),
        ("content_index", "SELECT count(*) FROM content_index"),
        ("scan_runs", "SELECT count(*) FROM scan_runs"),
    ] {
        let count: i64 = sqlx::query_scalar(sql).fetch_one(&mut *conn).await.unwrap();
        assert_eq!(count, 0, "{table} still has rows");
    }

    drop(conn);
    common::close(dir, db).await;
}
