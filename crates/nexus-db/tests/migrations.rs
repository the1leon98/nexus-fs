//! Migration of an empty database and protection against newer schemas.

#![allow(clippy::unwrap_used)]

mod common;

use nexus_db::{Db, DbError};

#[tokio::test]
async fn empty_database_gets_exactly_the_four_strict_tables() {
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
    let expected = ["audit_events", "settings", "storage_roots", "volumes"];
    assert_eq!(tables, expected.map(|name| (name.to_owned(), 1)));
    assert_eq!(db.schema_version().await.unwrap(), 1);
    // Nothing to protect in a new database.
    assert!(!dir.path().join("backups").exists());

    drop(conn);
    common::close(dir, db).await;
}

#[tokio::test]
async fn audit_indexes_exist() {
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
        ["idx_audit_events_principal_ts", "idx_audit_events_ts"]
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
    assert_eq!(db.schema_version().await.unwrap(), 1);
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
                supported: 1
            }
        ),
        "{error:?}"
    );
    assert_eq!(db.schema_version().await.unwrap(), 9999);
    assert!(!backups.exists());

    common::close(dir, db).await;
}
