//! PRAGMAs of DATABASE.md 2 and the SQLite features required by later sprints.

#![allow(clippy::unwrap_used)]

mod common;

use nexus_db::{DbError, SqliteConnection};

async fn pragma_int(conn: &mut SqliteConnection, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql).fetch_one(conn).await.unwrap()
}

async fn assert_common(conn: &mut SqliteConnection) {
    assert_eq!(pragma_int(conn, "PRAGMA foreign_keys").await, 1);
    assert_eq!(pragma_int(conn, "PRAGMA busy_timeout").await, 5000);
    assert_eq!(pragma_int(conn, "PRAGMA temp_store").await, 2);
    let mode: String = sqlx::query_scalar("PRAGMA journal_mode")
        .fetch_one(conn)
        .await
        .unwrap();
    assert_eq!(mode, "wal");
}

#[tokio::test]
async fn writer_uses_the_documented_pragmas() {
    let (dir, db) = common::migrated_db().await;
    db.write(async |conn| {
        assert_common(conn).await;
        assert_eq!(pragma_int(conn, "PRAGMA synchronous").await, 2);
        assert_eq!(pragma_int(conn, "PRAGMA wal_autocheckpoint").await, 1000);
        assert_eq!(pragma_int(conn, "PRAGMA query_only").await, 0);
        Ok(())
    })
    .await
    .unwrap();

    common::close(dir, db).await;
}

#[tokio::test]
async fn every_reader_uses_the_documented_pragmas() {
    let (dir, db) = common::migrated_db().await;
    // Holding all four at once forces the pool to open each connection.
    let mut readers = Vec::new();
    for _ in 0..4 {
        readers.push(db.read().await.unwrap());
    }
    for conn in &mut readers {
        assert_common(conn).await;
        assert_eq!(pragma_int(conn, "PRAGMA query_only").await, 1);
    }

    drop(readers);
    common::close(dir, db).await;
}

#[tokio::test]
async fn readers_cannot_write() {
    let (dir, db) = common::migrated_db().await;
    let mut conn = db.read().await.unwrap();
    let error = nexus_db::repo::volumes::insert(&mut conn, &common::volume())
        .await
        .unwrap_err();
    assert!(matches!(error, DbError::Sqlx(_)));
    assert!(error.to_string().contains("readonly"), "{error}");

    drop(conn);
    common::close(dir, db).await;
}

#[tokio::test]
async fn bundled_sqlite_supports_the_planned_full_text_search() {
    let (dir, db) = common::migrated_db().await;
    let version = db.sqlite_version().await.unwrap();
    println!("sqlite_version = {version}");
    let parts: Vec<u32> = version.split('.').map(|p| p.parse().unwrap()).collect();
    assert!((parts[0], parts[1]) >= (3, 43), "SQLite {version}");

    db.write(async |conn| {
        for sql in [
            "CREATE VIRTUAL TABLE t1 USING fts5(x, tokenize='trigram')",
            "CREATE VIRTUAL TABLE t2 USING fts5(x, tokenize='trigram remove_diacritics 1')",
            "CREATE VIRTUAL TABLE t3 USING fts5(x, content='', contentless_delete=1, \
             tokenize='unicode61 remove_diacritics 2')",
            "INSERT INTO t2 (rowid, x) VALUES (1, 'Übersicht.txt')",
            "INSERT INTO t3 (rowid, x) VALUES (7, 'hello world')",
        ] {
            sqlx::query(sql).execute(&mut *conn).await?;
        }
        assert_eq!(
            pragma_int(conn, "SELECT count(*) FROM t2 WHERE t2 MATCH 'ubers'").await,
            1
        );
        let hits = "SELECT count(*) FROM t3 WHERE t3 MATCH 'world'";
        assert_eq!(pragma_int(conn, hits).await, 1);
        sqlx::query("DELETE FROM t3 WHERE rowid = 7")
            .execute(&mut *conn)
            .await?;
        assert_eq!(pragma_int(conn, hits).await, 0);
        Ok(())
    })
    .await
    .unwrap();

    common::close(dir, db).await;
}
