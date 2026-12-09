//! Full-text triggers of migration 0002: file names and file contents.

#![allow(clippy::unwrap_used)]

mod common;

use nexus_db::repo::entries::EntryKind;
use nexus_db::repo::roots;
use nexus_db::repo::volumes;
use nexus_db::{Db, SqliteConnection};
use nexus_protocol::RootId;
use tempfile::TempDir;

async fn seeded_file() -> (TempDir, Db, RootId, i64) {
    let (dir, db) = common::migrated_db().await;
    let (root_id, entry_id) = db
        .write(async |conn| {
            volumes::insert(&mut *conn, &common::volume()).await?;
            let root = common::root("Projects");
            roots::insert(&mut *conn, &root).await?;
            let folder = common::entry(root.root_id, None, "", EntryKind::Dir);
            let folder_id = common::insert_entry(&mut *conn, &folder).await;
            let file = common::entry(root.root_id, Some(folder_id), "Alpha.txt", EntryKind::File);
            let entry_id = common::insert_entry(&mut *conn, &file).await;
            common::insert_entry(
                &mut *conn,
                &common::entry(root.root_id, Some(folder_id), "Other.txt", EntryKind::File),
            )
            .await;
            sqlx::query("INSERT INTO file_content_fts (rowid, body) VALUES (?1, 'hello world')")
                .bind(entry_id)
                .execute(&mut *conn)
                .await?;
            Ok((root.root_id, entry_id))
        })
        .await
        .unwrap();
    (dir, db, root_id, entry_id)
}

async fn name_matches(conn: &mut SqliteConnection, term: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM file_name_fts WHERE file_name_fts MATCH ?1")
        .bind(term)
        .fetch_one(conn)
        .await
        .unwrap()
}

async fn content_matches(conn: &mut SqliteConnection, term: &str) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM file_content_fts WHERE file_content_fts MATCH ?1")
        .bind(term)
        .fetch_one(conn)
        .await
        .unwrap()
}

#[tokio::test]
async fn renaming_updates_the_name_index_and_deleting_clears_both_indexes() {
    let (dir, db, _root_id, entry_id) = seeded_file().await;
    db.write(async |conn| {
        assert_eq!(name_matches(&mut *conn, "Alpha").await, 1);
        assert_eq!(name_matches(&mut *conn, "Other").await, 1);
        assert_eq!(content_matches(&mut *conn, "world").await, 1);

        sqlx::query("UPDATE file_entries SET name = 'Beta.txt' WHERE entry_id = ?1")
            .bind(entry_id)
            .execute(&mut *conn)
            .await?;
        assert_eq!(name_matches(&mut *conn, "Alpha").await, 0);
        assert_eq!(name_matches(&mut *conn, "Beta").await, 1);

        sqlx::query("DELETE FROM file_entries WHERE entry_id = ?1")
            .bind(entry_id)
            .execute(&mut *conn)
            .await?;
        assert_eq!(name_matches(&mut *conn, "Beta").await, 0);
        assert_eq!(content_matches(&mut *conn, "world").await, 0);
        assert_eq!(name_matches(&mut *conn, "Other").await, 1);
        Ok(())
    })
    .await
    .unwrap();

    common::close(dir, db).await;
}

#[tokio::test]
async fn cascading_a_root_delete_clears_both_indexes() {
    let (dir, db, root_id, _entry_id) = seeded_file().await;
    db.write(async |conn| {
        assert!(roots::delete(&mut *conn, root_id).await?);
        assert_eq!(name_matches(&mut *conn, "Alpha").await, 0);
        assert_eq!(name_matches(&mut *conn, "Other").await, 0);
        assert_eq!(content_matches(&mut *conn, "world").await, 0);
        Ok(())
    })
    .await
    .unwrap();

    common::close(dir, db).await;
}
