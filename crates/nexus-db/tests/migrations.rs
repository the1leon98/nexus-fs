//! Migration of an empty database, upgrade from version 1 and protection against newer schemas.

#![allow(clippy::unwrap_used)]

mod common;

use std::path::Path;

use nexus_db::{Db, DbError};
use sqlx::SqlitePool;
use sqlx::migrate::Migrator;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions, SqliteSynchronous};

#[tokio::test]
async fn empty_database_gets_all_strict_tables() {
    let (dir, db) = common::migrated_db().await;
    let mut conn = db.read().await.unwrap();
    let tables: Vec<(String, i64)> = sqlx::query_as(
        "SELECT name, strict FROM pragma_table_list \
         WHERE schema = 'main' AND type = 'table' \
         AND name NOT LIKE 'sqlite\\_%' ESCAPE '\\' AND name <> '_sqlx_migrations' ORDER BY name",
    )
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    let expected = [
        "audit_events",
        "content_index",
        "file_entries",
        "scan_runs",
        "settings",
        "storage_roots",
        "volumes",
    ];
    assert_eq!(tables, expected.map(|name| (name.to_owned(), 1)));
    assert_eq!(db.schema_version().await.unwrap(), 2);
    // Nothing to protect in a new database.
    assert!(!dir.path().join("backups").exists());

    drop(conn);
    common::close(dir, db).await;
}

#[tokio::test]
async fn indexes_exist() {
    let (dir, db) = common::migrated_db().await;
    let mut conn = db.read().await.unwrap();
    let names: Vec<String> = sqlx::query_scalar(
        "SELECT name FROM sqlite_master WHERE type = 'index' AND name LIKE 'idx%' ORDER BY name",
    )
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    assert_eq!(
        names,
        [
            "idx_audit_events_principal_ts",
            "idx_audit_events_ts",
            "idx_file_entries_parent_name",
            "idx_file_entries_root_ext",
            "idx_file_entries_root_file_id",
            "idx_file_entries_root_modified",
            "idx_file_entries_root_rel_path",
            "idx_file_entries_root_size",
        ]
    );

    drop(conn);
    common::close(dir, db).await;
}

#[tokio::test]
async fn migrating_twice_and_reopening_changes_nothing() {
    let (dir, db) = common::migrated_db().await;
    let backups = dir.path().join("backups");
    db.migrate(&backups).await.unwrap();
    db.close().await;

    let db = Db::open(dir.path().join("database").join("nexus.db"))
        .await
        .unwrap();
    db.migrate(&backups).await.unwrap();
    assert_eq!(db.schema_version().await.unwrap(), 2);
    assert!(!backups.exists());

    common::close(dir, db).await;
}

#[tokio::test]
async fn newer_schema_is_rejected_without_changes() {
    let (dir, db) = common::migrated_db().await;
    db.write(async |conn| {
        sqlx::query(
            "INSERT INTO _sqlx_migrations (version, description, success, checksum, execution_time) \
             VALUES (9999, 'future', 1, x'00', 0)",
        )
        .execute(conn)
        .await?;
        Ok(())
    })
    .await
    .unwrap();

    let backups = dir.path().join("backups");
    let error = db.migrate(&backups).await.unwrap_err();
    assert!(
        matches!(
            error,
            DbError::SchemaTooNew {
                found: 9999,
                supported: 2
            }
        ),
        "{error:?}"
    );
    assert_eq!(db.schema_version().await.unwrap(), 9999);
    assert!(!backups.exists());

    common::close(dir, db).await;
}

#[tokio::test]
async fn version_one_database_is_backed_up_before_migrating() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("database").join("nexus.db");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();

    // A migrator with only 0001 writes the same history row as the real migrator.
    let migrations = tempfile::tempdir().unwrap();
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("migrations")
            .join("0001_init.sql"),
        migrations.path().join("0001_init.sql"),
    )
    .unwrap();
    let migrator = Migrator::new(migrations.path()).await.unwrap();

    let pool = SqlitePoolOptions::new()
        .max_connections(1)
        .connect_with(
            SqliteConnectOptions::new()
                .filename(&path)
                .create_if_missing(true)
                .foreign_keys(true)
                .journal_mode(SqliteJournalMode::Wal)
                .synchronous(SqliteSynchronous::Full),
        )
        .await
        .unwrap();
    migrator.run(&pool).await.unwrap();
    seed_root(&pool).await;
    pool.close().await;
    migrations.close().unwrap();

    let backups = dir.path().join("backups");
    let db = Db::open(&path).await.unwrap();
    db.migrate(&backups).await.unwrap();
    assert_eq!(db.schema_version().await.unwrap(), 2);

    let backup = backups.join("pre-migration-2.db");
    assert!(backup.exists(), "missing pre-migration backup");
    let copy = Db::open(&backup).await.unwrap();
    assert_eq!(copy.schema_version().await.unwrap(), 1);
    let mut conn = copy.read().await.unwrap();
    assert_eq!(root_count(&mut conn).await, 1);
    drop(conn);
    copy.close().await;

    let mut conn = db.read().await.unwrap();
    assert_eq!(root_count(&mut conn).await, 1);
    drop(conn);
    common::close(dir, db).await;
}

async fn seed_root(pool: &SqlitePool) {
    sqlx::query(
        "INSERT INTO volumes (volume_id, serial, fs_type, label, last_mount_point, \
         supports_file_ids, is_removable, last_seen_at) \
         VALUES (?1, 1, 'NTFS', NULL, NULL, 1, 0, 1)",
    )
    .bind(common::VOLUME_ID)
    .execute(pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO storage_roots (root_id, kind, display_name, volume_id, rel_path, \
         rel_path_key, status, created_at, updated_at) \
         VALUES (?1, 'native', 'Projects', ?2, 'Projects', 'PROJECTS', 'online', 1, 1)",
    )
    .bind("0190a0b0-0000-7000-8000-000000000001")
    .bind(common::VOLUME_ID)
    .execute(pool)
    .await
    .unwrap();
}

async fn root_count(conn: &mut nexus_db::SqliteConnection) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM storage_roots")
        .fetch_one(conn)
        .await
        .unwrap()
}
