//! The query plans of the statements a rename or move runs (BUG-005).
//!
//! A prefix comparison written as `substr(rel_path_key, 1, length(?)) = ?` cannot use
//! `idx_file_entries_root_rel_path`; SQLite reads every row of the root. A rename then costs time
//! that grows with the storage area instead of with the changed entries. These tests fail as soon
//! as one of the statements goes back to a full scan.

#![allow(clippy::unwrap_used)]

mod common;

use nexus_db::Db;
use nexus_db::repo::entries;
use sqlx::{AssertSqlSafe, Row};

/// The plan details of one statement, as SQLite prints them.
async fn plan(db: &Db, sql: &str) -> Vec<String> {
    let mut conn = db.read().await.unwrap();
    let rows = sqlx::query(AssertSqlSafe(format!("EXPLAIN QUERY PLAN {sql}")))
        .fetch_all(&mut *conn)
        .await
        .unwrap_or_else(|error| panic!("EXPLAIN failed for {sql}: {error}"));
    rows.iter()
        .map(|row| row.get::<String, _>("detail"))
        .collect()
}

fn assert_no_full_scan(sql: &str, details: &[String]) {
    assert!(
        details
            .iter()
            .all(|detail| !detail.contains("SCAN file_entries")),
        "the statement scans every entry: {sql}\n{details:#?}"
    );
}

/// The statement must reach its rows through `rel_path_key`, not through `root_id` alone: a plan
/// with only `root_id=?` still reads the whole storage area (BUG-005).
fn assert_uses_rel_path(sql: &str, details: &[String]) {
    assert!(
        details.iter().any(|detail| {
            detail.contains("rel_path_key")
                && (detail.contains("rel_path_key=?") || detail.contains("rel_path_key>"))
        }),
        "the statement walks every entry of the root instead of using the key: {sql}\n{details:#?}"
    );
}

#[tokio::test]
async fn the_statements_of_a_rename_use_an_index() {
    let (dir, db) = common::migrated_db().await;

    let mut plans = Vec::new();
    for sql in entries::move_subtree_plan_queries() {
        let details = plan(&db, sql).await;
        assert_no_full_scan(sql, &details);
        assert_uses_rel_path(sql, &details);
        plans.push((sql, details));
    }
    // The moved subtree itself is found by a range over the path keys.
    assert!(
        plans.iter().any(|(_, details)| details
            .iter()
            .any(|detail| detail.contains("rel_path_key>?") && detail.contains("rel_path_key<?"))),
        "no statement uses a path range: {plans:#?}"
    );

    // The lookups of one changed entry: by its path and by its file ID.
    for sql in [
        "SELECT * FROM file_entries WHERE root_id = 'root' AND rel_path_key = 'x'",
        "SELECT * FROM file_entries WHERE root_id = 'root' AND fs_file_id = 'x'",
        "SELECT * FROM file_entries WHERE entry_id = 1",
    ] {
        let details = plan(&db, sql).await;
        assert_no_full_scan(sql, &details);
    }

    common::close(dir, db).await;
}
