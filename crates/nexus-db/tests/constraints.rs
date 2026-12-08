//! Negative tests for every CHECK, FOREIGN KEY, UNIQUE and trigger rule of migration 0001.

#![allow(clippy::unwrap_used)]

mod common;

use nexus_db::repo::{roots, volumes};
use nexus_db::{Db, SqliteConnection};
use tempfile::TempDir;

const CHECK: &str = "CHECK constraint failed";
const UNIQUE: &str = "UNIQUE constraint failed";
const FOREIGN_KEY: &str = "FOREIGN KEY constraint failed";
const NOT_NULL: &str = "NOT NULL constraint failed";
const TYPE: &str = "cannot store TEXT value in INTEGER column";

/// One volume, one root, one setting.
async fn seeded() -> (TempDir, Db) {
    let (dir, db) = common::migrated_db().await;
    db.write(async |conn| {
        volumes::insert(conn, &common::volume()).await?;
        roots::insert(conn, &common::root("Projects")).await?;
        sqlx::query("INSERT INTO settings VALUES ('a.b', '1', 1)")
            .execute(conn)
            .await?;
        Ok(())
    })
    .await
    .unwrap();
    (dir, db)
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
async fn volumes_rules() {
    let (dir, db) = seeded().await;
    assert_rejected(
        &db,
        &[
            ("UPDATE volumes SET fs_type = 'ext4'", CHECK),
            ("UPDATE volumes SET supports_file_ids = 2", CHECK),
            ("UPDATE volumes SET is_removable = 2", CHECK),
            ("UPDATE volumes SET serial = NULL", NOT_NULL),
            ("UPDATE volumes SET last_seen_at = 'today'", TYPE),
            ("INSERT INTO volumes SELECT * FROM volumes", UNIQUE),
            ("DELETE FROM volumes", FOREIGN_KEY),
        ],
    )
    .await;

    common::close(dir, db).await;
}

#[tokio::test]
async fn storage_roots_rules() {
    let (dir, db) = seeded().await;
    assert_rejected(
        &db,
        &[
            ("UPDATE storage_roots SET kind = 'cloud'", CHECK),
            ("UPDATE storage_roots SET display_name = ''", CHECK),
            (
                "UPDATE storage_roots SET display_name = printf('%.101c', 'x')",
                CHECK,
            ),
            ("UPDATE storage_roots SET status = 'lost'", CHECK),
            ("UPDATE storage_roots SET follow_reparse_points = 2", CHECK),
            ("UPDATE storage_roots SET index_content = 2", CHECK),
            ("UPDATE storage_roots SET ai_cloud_allowed = 2", CHECK),
            ("UPDATE storage_roots SET rel_path = NULL", NOT_NULL),
            ("UPDATE storage_roots SET volume_id = 'missing'", FOREIGN_KEY),
            ("INSERT INTO storage_roots SELECT * FROM storage_roots", UNIQUE),
            (
                "INSERT INTO storage_roots (root_id, kind, display_name, volume_id, rel_path, \
                 rel_path_key, status, created_at, updated_at) \
                 SELECT 'other-id', kind, display_name, volume_id, rel_path, rel_path_key, status, 1, 1 \
                 FROM storage_roots",
                "UNIQUE constraint failed: storage_roots.volume_id, storage_roots.rel_path_key",
            ),
        ],
    )
    .await;

    common::close(dir, db).await;
}

#[tokio::test]
async fn storage_roots_defaults_are_restrictive() {
    let (dir, db) = seeded().await;
    let flags: (i64, i64, i64) = db
        .write(async |conn| {
            sqlx::query(
                "INSERT INTO storage_roots (root_id, kind, display_name, volume_id, rel_path, \
                 rel_path_key, status, created_at, updated_at) \
                 SELECT 'defaults', 'native', printf('%.100c', 'x'), volume_id, 'B', 'B', 'online', 1, 1 \
                 FROM volumes",
            )
            .execute(&mut *conn)
            .await?;
            Ok(sqlx::query_as(
                "SELECT follow_reparse_points, index_content, ai_cloud_allowed \
                 FROM storage_roots WHERE root_id = 'defaults'",
            )
            .fetch_one(conn)
            .await?)
        })
        .await
        .unwrap();
    assert_eq!(flags, (0, 1, 0));

    common::close(dir, db).await;
}

#[tokio::test]
async fn settings_rules() {
    let (dir, db) = seeded().await;
    assert_rejected(
        &db,
        &[
            ("UPDATE settings SET value_json = '{broken'", CHECK),
            ("UPDATE settings SET value_json = NULL", NOT_NULL),
            ("INSERT INTO settings VALUES ('a.b', '2', 2)", UNIQUE),
        ],
    )
    .await;

    common::close(dir, db).await;
}

#[tokio::test]
async fn audit_events_rules() {
    let (dir, db) = seeded().await;
    let now = common::now_ms();
    db.write(async |conn| {
        sqlx::query("INSERT INTO audit_events (ts, principal, event_type) VALUES (?1, 'user:desktop', 'recovery')")
            .bind(now)
            .execute(conn)
            .await?;
        Ok(())
    })
    .await
    .unwrap();
    assert_rejected(
        &db,
        &[
            (
                "INSERT INTO audit_events (ts, principal, event_type) VALUES (1, 'user:desktop', 'other')",
                CHECK,
            ),
            (
                "INSERT INTO audit_events (ts, principal, event_type, details_json) \
                 VALUES (1, 'user:desktop', 'recovery', '{broken')",
                CHECK,
            ),
            (
                "INSERT INTO audit_events (ts, event_type) VALUES (1, 'recovery')",
                NOT_NULL,
            ),
            (
                "UPDATE audit_events SET principal = 'user:cli'",
                "audit_events is append-only",
            ),
            (
                "DELETE FROM audit_events",
                "audit_events younger than retention",
            ),
        ],
    )
    .await;

    common::close(dir, db).await;
}

#[tokio::test]
async fn expired_audit_events_can_be_deleted() {
    let (dir, db) = seeded().await;
    let expired = common::now_ms() - 91 * 86_400_000;
    let deleted = db
        .write(async |conn| {
            sqlx::query("INSERT INTO audit_events (ts, principal, event_type) VALUES (?1, 'user:desktop', 'recovery')")
                .bind(expired)
                .execute(&mut *conn)
                .await?;
            Ok(sqlx::query("DELETE FROM audit_events")
                .execute(conn)
                .await?
                .rows_affected())
        })
        .await
        .unwrap();
    assert_eq!(deleted, 1);

    common::close(dir, db).await;
}
