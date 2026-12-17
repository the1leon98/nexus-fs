//! Migration of an empty database, upgrade from version 1 and protection against newer schemas.

#![allow(clippy::unwrap_used)]

mod common;

type AuditRow = (
    i64,
    i64,
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
);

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
        "agent_profiles",
        "ai_providers",
        "approvals",
        "audit_events",
        "content_index",
        "entry_appearance",
        "file_entries",
        "file_tags",
        "operation_items",
        "operations",
        "permission_grants",
        "pinned_entries",
        "project_files",
        "projects",
        "recent_entries",
        "scan_runs",
        "settings",
        "snapshots",
        "storage_roots",
        "tags",
        "volumes",
    ];
    assert_eq!(tables, expected.map(|name| (name.to_owned(), 1)));
    assert_eq!(db.schema_version().await.unwrap(), 6);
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
            "idx_file_entries_parent_kind_ext",
            "idx_file_entries_parent_modified_sort",
            "idx_file_entries_parent_name",
            "idx_file_entries_parent_size_sort",
            "idx_file_entries_parent_sort",
            "idx_file_entries_root_ext",
            "idx_file_entries_root_file_id",
            "idx_file_entries_root_modified",
            "idx_file_entries_root_rel_path",
            "idx_file_entries_root_size",
            "idx_file_tags_tag",
            "idx_operation_items_status",
            "idx_operations_created_at",
            "idx_operations_principal_created",
            "idx_operations_status",
            "idx_pinned_entries_position",
            "idx_project_files_entry",
            "idx_recent_entries_opened",
            "idx_snapshots_expires_at",
            "idx_snapshots_op",
        ]
    );

    drop(conn);
    common::close(dir, db).await;
}

#[tokio::test]
async fn migrating_twice_and_reopening_changes_nothing() {
    let (dir, db) = common::migrated_db().await;
    let backups = dir.path().join("backups");
    db.migrate(&backups, common::test_sort_key).await.unwrap();
    db.close().await;

    let db = Db::open(dir.path().join("database").join("nexus.db"))
        .await
        .unwrap();
    db.migrate(&backups, common::test_sort_key).await.unwrap();
    assert_eq!(db.schema_version().await.unwrap(), 6);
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
    let error = db
        .migrate(&backups, common::test_sort_key)
        .await
        .unwrap_err();
    assert!(
        matches!(
            error,
            DbError::SchemaTooNew {
                found: 9999,
                supported: 6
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
    db.migrate(&backups, common::test_sort_key).await.unwrap();
    assert_eq!(db.schema_version().await.unwrap(), 6);

    let backup = backups.join("pre-migration-6.db");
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

#[tokio::test]
async fn version_two_database_with_entries_gets_sort_keys_after_a_backup() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("database").join("nexus.db");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();

    // Only the migrations up to 0002: this is the state before the sort key existed.
    let migrations = tempfile::tempdir().unwrap();
    for name in ["0001_init.sql", "0002_index.sql"] {
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("migrations")
                .join(name),
            migrations.path().join(name),
        )
        .unwrap();
    }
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
    sqlx::query(
        "INSERT INTO file_entries (uid, root_id, parent_id, name, name_key, rel_path, \
         rel_path_key, kind, ext, size, created_at, modified_at, attributes, link_count, \
         index_state, scan_generation, indexed_at) \
         VALUES ('0190a0b0-0000-7000-8000-000000000010', '0190a0b0-0000-7000-8000-000000000001', \
         NULL, '', '', '', '', 'dir', NULL, NULL, 1, 1, 0, 1, 'ok', 1, 1)",
    )
    .execute(&pool)
    .await
    .unwrap();
    let parent: i64 = sqlx::query_scalar("SELECT entry_id FROM file_entries")
        .fetch_one(&pool)
        .await
        .unwrap();
    for (uid, name) in [
        ("0190a0b0-0000-7000-8000-000000000011", "010.txt"),
        ("0190a0b0-0000-7000-8000-000000000012", "10.txt"),
    ] {
        sqlx::query(
            "INSERT INTO file_entries (uid, root_id, parent_id, name, name_key, rel_path, \
             rel_path_key, kind, ext, size, created_at, modified_at, attributes, link_count, \
             index_state, scan_generation, indexed_at) \
             VALUES (?1, '0190a0b0-0000-7000-8000-000000000001', ?2, ?3, ?3, ?3, ?3, 'file', \
             'txt', 0, 1, 1, 0, 1, 'ok', 1, 1)",
        )
        .bind(uid)
        .bind(parent)
        .bind(name)
        .execute(&pool)
        .await
        .unwrap();
    }
    pool.close().await;
    migrations.close().unwrap();

    let backups = dir.path().join("backups");
    let db = Db::open(&path).await.unwrap();
    db.migrate(&backups, |name| format!("KEY:{name}"))
        .await
        .unwrap();
    assert_eq!(db.schema_version().await.unwrap(), 6);
    assert!(
        backups.join("pre-migration-6.db").exists(),
        "missing pre-migration backup"
    );

    let mut conn = db.read().await.unwrap();
    let rows: Vec<(String, String)> = sqlx::query_as("SELECT name, sort_key FROM file_entries")
        .fetch_all(&mut *conn)
        .await
        .unwrap();
    assert_eq!(
        rows,
        [
            (String::new(), "KEY:".to_owned()),
            ("010.txt".to_owned(), "KEY:010.txt".to_owned()),
            ("10.txt".to_owned(), "KEY:10.txt".to_owned()),
        ]
    );
    drop(conn);

    // An interrupted backfill (crash after migration 3) leaves empty keys behind. The next start
    // must finish the job although the schema is already at the newest version.
    db.write(async |conn| {
        sqlx::query("UPDATE file_entries SET sort_key = '' WHERE name = '10.txt'")
            .execute(&mut *conn)
            .await?;
        Ok(())
    })
    .await
    .unwrap();
    db.close().await;
    let db = Db::open(&path).await.unwrap();
    db.migrate(&backups, |name| format!("KEY:{name}"))
        .await
        .unwrap();
    let mut conn = db.read().await.unwrap();
    let empty: i64 = sqlx::query_scalar("SELECT count(*) FROM file_entries WHERE sort_key = ''")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(empty, 0, "the interrupted backfill was not finished");
    drop(conn);
    common::close(dir, db).await;
}

#[tokio::test]
async fn version_three_audit_events_survive_the_rebuild_to_version_four() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("database").join("nexus.db");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();

    // The state before 0004: the audit table has no foreign key and no tag/UI event types.
    let migrations = tempfile::tempdir().unwrap();
    for name in ["0001_init.sql", "0002_index.sql", "0003_tags_ui.sql"] {
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("migrations")
                .join(name),
            migrations.path().join(name),
        )
        .unwrap();
    }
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
    let expected = [
        (
            1_i64,
            1_000_i64,
            "user:desktop",
            "settings_changed",
            None,
            "a.b",
        ),
        (2, 2_000, "user:cli", "root_changed", None, "D:\\Projects"),
        (
            3,
            3_000,
            "user:desktop",
            "permission_denied",
            None,
            "D:\\Windows",
        ),
    ];
    for (event_id, ts, principal, event_type, op_id, target) in expected {
        sqlx::query(
            "INSERT INTO audit_events (event_id, ts, principal, event_type, op_id, target, \
             details_json) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
        )
        .bind(event_id)
        .bind(ts)
        .bind(principal)
        .bind(event_type)
        .bind(op_id)
        .bind(target)
        .bind(r#"{"kept":true}"#)
        .execute(&pool)
        .await
        .unwrap();
    }
    pool.close().await;
    migrations.close().unwrap();

    let backups = dir.path().join("backups");
    let db = Db::open(&path).await.unwrap();
    db.migrate(&backups, common::test_sort_key).await.unwrap();
    assert_eq!(db.schema_version().await.unwrap(), 6);

    let mut conn = db.read().await.unwrap();
    let rows: Vec<AuditRow> = sqlx::query_as(
        "SELECT event_id, ts, principal, event_type, op_id, target, details_json \
             FROM audit_events ORDER BY event_id",
    )
    .fetch_all(&mut *conn)
    .await
    .unwrap();
    let expected: Vec<_> = expected
        .into_iter()
        .map(|(event_id, ts, principal, event_type, op_id, target)| {
            (
                event_id,
                ts,
                principal.to_owned(),
                event_type.to_owned(),
                op_id.map(str::to_owned),
                Some(target.to_owned()),
                Some(r#"{"kept":true}"#.to_owned()),
            )
        })
        .collect();
    assert_eq!(rows, expected, "every audit entry is preserved");
    drop(conn);

    // The rebuilt table knows the new event types. `op_id` has no foreign key (DATABASE.md 6.14):
    // an entry may name an operation that was purged later, and the append-only log never changes.
    db.write(async |conn| {
        sqlx::query(
            "INSERT INTO audit_events (ts, principal, event_type, target) \
             VALUES (4, 'user:desktop', 'tags_changed', 'tag-1'), \
                    (5, 'user:desktop', 'ui_changed', 'entry-1')",
        )
        .execute(&mut *conn)
        .await?;
        Ok(())
    })
    .await
    .unwrap();
    db.write(async |conn| {
        sqlx::query(
            "INSERT INTO audit_events (ts, principal, event_type, op_id) \
             VALUES (6, 'user:desktop', 'op_executed', '0190a0b0-0000-7000-8000-000000000099')",
        )
        .execute(&mut *conn)
        .await?;
        Ok(())
    })
    .await
    .unwrap();

    // Both append-only triggers survived the rebuild.
    let update = db
        .write(async |conn| {
            sqlx::query("UPDATE audit_events SET principal = 'user:cli' WHERE event_id = 1")
                .execute(&mut *conn)
                .await?;
            Ok(())
        })
        .await
        .unwrap_err();
    assert!(matches!(update, DbError::Sqlx(_)), "{update:?}");

    let mut conn = db.read().await.unwrap();
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_events")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(
        count, 6,
        "three kept rows, two new event types and one entry for a purged operation; the rejected update changed nothing"
    );
    drop(conn);
    common::close(dir, db).await;
}

#[tokio::test]
async fn version_four_database_with_data_is_upgraded_to_version_five() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("database").join("nexus.db");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();

    // Only the migrations up to 0004: this is the state before the agents tables existed.
    let migrations = tempfile::tempdir().unwrap();
    for name in [
        "0001_init.sql",
        "0002_index.sql",
        "0003_tags_ui.sql",
        "0004_operations.sql",
    ] {
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("migrations")
                .join(name),
            migrations.path().join(name),
        )
        .unwrap();
    }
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
    sqlx::query("INSERT INTO settings (key, value_json, updated_at) VALUES ('user.display_name', '\"Ada\"', 7)")
        .execute(&pool)
        .await
        .unwrap();
    sqlx::query(
        "INSERT INTO audit_events (ts, principal, event_type, target) \
         VALUES (3000, 'user:desktop', 'root_changed', 'D:\\Projects')",
    )
    .execute(&pool)
    .await
    .unwrap();
    pool.close().await;
    migrations.close().unwrap();

    let backups = dir.path().join("backups");
    let db = Db::open(&path).await.unwrap();
    db.migrate(&backups, common::test_sort_key).await.unwrap();
    assert_eq!(db.schema_version().await.unwrap(), 6);

    let backup = backups.join("pre-migration-6.db");
    assert!(backup.exists(), "missing pre-migration backup");
    let copy = Db::open(&backup).await.unwrap();
    assert_eq!(copy.schema_version().await.unwrap(), 4);
    copy.close().await;

    let mut conn = db.read().await.unwrap();
    assert_eq!(root_count(&mut conn).await, 1);
    let audit_count: i64 = sqlx::query_scalar("SELECT count(*) FROM audit_events")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(audit_count, 1, "existing audit events survive the upgrade");
    for table in [
        "agent_profiles",
        "permission_grants",
        "approvals",
        "ai_providers",
    ] {
        let count: i64 =
            sqlx::query_scalar(sqlx::AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
                .fetch_one(&mut *conn)
                .await
                .unwrap();
        assert_eq!(count, 0, "{table} starts empty");
    }
    drop(conn);
    common::close(dir, db).await;
}

#[tokio::test]
async fn version_five_database_is_upgraded_to_version_six_with_provider_url_check() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("database").join("nexus.db");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();

    // Only the migrations up to 0005: this is the state before the AI providers table existed.
    let migrations = tempfile::tempdir().unwrap();
    for name in [
        "0001_init.sql",
        "0002_index.sql",
        "0003_tags_ui.sql",
        "0004_operations.sql",
        "0005_agents.sql",
    ] {
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("migrations")
                .join(name),
            migrations.path().join(name),
        )
        .unwrap();
    }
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
    db.migrate(&backups, common::test_sort_key).await.unwrap();
    assert_eq!(db.schema_version().await.unwrap(), 6);

    let backup = backups.join("pre-migration-6.db");
    assert!(backup.exists(), "missing pre-migration backup");
    let copy = Db::open(&backup).await.unwrap();
    assert_eq!(copy.schema_version().await.unwrap(), 5);
    copy.close().await;

    // The table has no column for a key itself, only the reference to the credential store.
    let mut conn = db.read().await.unwrap();
    let columns: Vec<String> =
        sqlx::query_scalar("SELECT name FROM pragma_table_info('ai_providers')")
            .fetch_all(&mut *conn)
            .await
            .unwrap();
    assert!(columns.contains(&"secret_ref".to_owned()));
    assert!(
        !columns
            .iter()
            .any(|name| name == "secret" || name == "api_key")
    );
    drop(conn);

    db.write(async |conn| {
        sqlx::query(
            "INSERT INTO ai_providers (provider_id, kind, display_name, base_url, default_model, \
             locality, allow_file_content, enabled, created_at, updated_at) \
             VALUES ('local-ollama', 'openai_compatible', 'Ollama', 'http://127.0.0.1:11434', \
             'llama3', 'local', 0, 1, 1, 1), \
             ('cloud-one', 'openai_compatible', 'Cloud', 'https://api.example.com', \
             'model-a', 'cloud', 0, 1, 2, 2)",
        )
        .execute(conn)
        .await?;
        Ok(())
    })
    .await
    .unwrap();

    let rejected = db
        .write(async |conn| {
            sqlx::query(
                "INSERT INTO ai_providers (provider_id, kind, display_name, base_url, default_model, \
                 locality, created_at, updated_at) \
                 VALUES ('bad', 'openai_compatible', 'Bad', 'http://example.com', 'm', 'cloud', 3, 3)",
            )
            .execute(conn)
            .await?;
            Ok(())
        })
        .await;
    assert!(
        rejected.is_err(),
        "http://example.com must be rejected by the CHECK"
    );

    let mut conn = db.read().await.unwrap();
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM ai_providers")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    assert_eq!(count, 2);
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
