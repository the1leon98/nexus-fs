//! Reconciliation and move detection (S3-03).

#![allow(clippy::unwrap_used)]

mod common;

use common::Fixture;
use nexus_db::repo::entries::IndexState;
use nexus_db::repo::scans::{self, ScanKind, ScanStatus};
use nexus_index::{Indexer, ReconcileSummary};
use nexus_protocol::FileId;
use std::fs;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

async fn scan(fixture: &Fixture, generation: i64) -> nexus_index::ScanSummary {
    Indexer::new(fixture.db.clone())
        .scan_root(
            &fixture.root,
            generation,
            |_| {},
            Arc::new(AtomicBool::new(false)),
        )
        .await
        .unwrap()
}

async fn reconcile(fixture: &Fixture, generation: i64) -> ReconcileSummary {
    Indexer::new(fixture.db.clone())
        .reconcile_root(
            &fixture.root,
            generation,
            |_| {},
            Arc::new(AtomicBool::new(false)),
        )
        .await
        .unwrap()
}

async fn uid(fixture: &Fixture, rel_path: &str) -> Option<FileId> {
    common::entry(fixture, rel_path)
        .await
        .map(|entry| entry.entry.uid)
}

async fn setup() -> Fixture {
    let fixture = common::create(true).await;
    for folder in ["alpha", r"folder\sub", "beta"] {
        fs::create_dir_all(fixture.dir.join(folder)).unwrap();
    }
    fs::write(fixture.dir.join(r"alpha\report.txt"), "v1").unwrap();
    fs::write(fixture.dir.join(r"alpha\notes.txt"), "notes").unwrap();
    fs::write(fixture.dir.join(r"beta\other.txt"), "other").unwrap();
    fs::write(fixture.dir.join(r"folder\doc.txt"), "doc").unwrap();
    fs::write(fixture.dir.join(r"folder\sub\deep.txt"), "deep").unwrap();
    scan(&fixture, 1).await;
    fixture
}

#[tokio::test]
async fn renames_moves_atomic_saves_deletes_and_new_files_keep_the_right_uid() {
    let fixture = setup().await;
    let before = common::uid_map(&fixture).await;

    // Rename in the same folder.
    fs::rename(
        fixture.dir.join(r"alpha\notes.txt"),
        fixture.dir.join(r"alpha\notes-renamed.txt"),
    )
    .unwrap();
    let summary = reconcile(&fixture, 2).await;
    assert_eq!(summary.moved, 1);
    assert_eq!(
        uid(&fixture, r"alpha\notes-renamed.txt").await,
        Some(before[r"alpha\notes.txt"].0)
    );
    assert!(uid(&fixture, r"alpha\notes.txt").await.is_none());

    // Move into another folder.
    fs::rename(
        fixture.dir.join(r"beta\other.txt"),
        fixture.dir.join(r"alpha\other.txt"),
    )
    .unwrap();
    let summary = reconcile(&fixture, 3).await;
    assert_eq!(summary.moved, 1);
    assert_eq!(
        uid(&fixture, r"alpha\other.txt").await,
        Some(before[r"beta\other.txt"].0)
    );

    // Move a folder with its whole subtree.
    fs::rename(fixture.dir.join("folder"), fixture.dir.join("moved")).unwrap();
    let summary = reconcile(&fixture, 4).await;
    assert_eq!(summary.moved, 1);
    for (old, new) in [
        ("folder", "moved"),
        (r"folder\doc.txt", r"moved\doc.txt"),
        (r"folder\sub", r"moved\sub"),
        (r"folder\sub\deep.txt", r"moved\sub\deep.txt"),
    ] {
        assert_eq!(
            uid(&fixture, new).await,
            Some(before[old].0),
            "{old} -> {new}"
        );
    }

    // Atomic save: a new file ID at the same path keeps the entry.
    let report = fixture.dir.join(r"alpha\report.txt");
    let file_id_before = common::entry(&fixture, r"alpha\report.txt")
        .await
        .unwrap()
        .entry
        .fs_file_id;
    let temporary = fixture.dir.join(r"alpha\report.tmp");
    fs::write(&temporary, "v2").unwrap();
    fs::rename(&temporary, &report).unwrap();
    let summary = reconcile(&fixture, 5).await;
    assert!(summary.updated >= 1, "the file changed");
    let saved = common::entry(&fixture, r"alpha\report.txt").await.unwrap();
    assert_eq!(saved.entry.uid, before[r"alpha\report.txt"].0);
    assert_eq!(saved.entry.size, Some(2));
    assert_ne!(saved.entry.fs_file_id, file_id_before);

    // Delete.
    fs::remove_file(fixture.dir.join(r"alpha\notes-renamed.txt")).unwrap();
    let summary = reconcile(&fixture, 6).await;
    assert_eq!(summary.deleted, 1);
    assert!(uid(&fixture, r"alpha\notes-renamed.txt").await.is_none());

    // New file.
    fs::write(fixture.dir.join(r"alpha\new.txt"), "new").unwrap();
    let summary = reconcile(&fixture, 7).await;
    assert_eq!(summary.inserted, 1);
    let new_uid = uid(&fixture, r"alpha\new.txt").await.expect("new file");
    assert!(
        before.values().all(|(uid, _)| *uid != new_uid),
        "a new file gets a new uid"
    );

    fixture.close().await;
}

#[tokio::test]
async fn without_file_ids_a_rename_creates_a_new_uid() {
    let fixture = common::create(false).await;
    fs::write(fixture.dir.join("a.txt"), "a").unwrap();
    scan(&fixture, 1).await;
    let old = uid(&fixture, "a.txt").await.unwrap();

    fs::rename(fixture.dir.join("a.txt"), fixture.dir.join("b.txt")).unwrap();
    let summary = reconcile(&fixture, 2).await;
    assert_eq!(summary.inserted, 1);
    assert_eq!(summary.deleted, 1);
    assert!(uid(&fixture, "a.txt").await.is_none());
    assert_ne!(uid(&fixture, "b.txt").await, Some(old));

    fixture.close().await;
}

#[tokio::test]
async fn a_read_error_deletes_nothing_in_that_folder() {
    let fixture = common::create(true).await;
    let locked = fixture.dir.join("locked");
    fs::create_dir(&locked).unwrap();
    fs::write(locked.join("inner.txt"), "inner").unwrap();
    fs::write(fixture.dir.join("other.txt"), "other").unwrap();
    scan(&fixture, 1).await;
    let inner = uid(&fixture, r"locked\inner.txt").await;

    let denied = common::deny_read(&locked);
    let summary = reconcile(&fixture, 2).await;
    assert_eq!(summary.deleted, 0);
    assert_eq!(summary.errors, 1);
    let folder = common::entry(&fixture, "locked").await.unwrap();
    assert_eq!(folder.entry.index_state, IndexState::Stale);
    assert_eq!(uid(&fixture, r"locked\inner.txt").await, inner);

    drop(denied);
    fixture.close().await;
}

#[tokio::test]
async fn a_reconciliation_without_changes_writes_no_rows() {
    let fixture = common::create(true).await;
    common::build_tree(&fixture.dir, 500, 10_000);
    scan(&fixture, 1).await;

    fixture
        .db
        .write(async |conn| {
            sqlx::query("CREATE TABLE write_probe (n INTEGER NOT NULL)")
                .execute(&mut *conn)
                .await?;
            sqlx::query("INSERT INTO write_probe VALUES (0)")
                .execute(&mut *conn)
                .await?;
            for statement in [
                "CREATE TRIGGER probe_insert AFTER INSERT ON file_entries \
                 BEGIN UPDATE write_probe SET n = n + 1; END",
                "CREATE TRIGGER probe_update AFTER UPDATE ON file_entries \
                 BEGIN UPDATE write_probe SET n = n + 1; END",
                "CREATE TRIGGER probe_delete AFTER DELETE ON file_entries \
                 BEGIN UPDATE write_probe SET n = n + 1; END",
            ] {
                sqlx::query(statement).execute(&mut *conn).await?;
            }
            Ok(())
        })
        .await
        .unwrap();

    let started = Instant::now();
    let summary = reconcile(&fixture, 2).await;
    let elapsed = started.elapsed();
    eprintln!(
        "reconciliation of 10000 unchanged files: {:.2} s",
        elapsed.as_secs_f64()
    );

    assert!(!summary.cancelled);
    assert_eq!(summary.inserted, 0);
    assert_eq!(summary.updated, 0);
    assert_eq!(summary.moved, 0);
    assert_eq!(summary.deleted, 0);
    assert_eq!(summary.errors, 0);

    let mut conn = fixture.db.read().await.unwrap();
    let writes: i64 = sqlx::query_scalar("SELECT n FROM write_probe")
        .fetch_one(&mut *conn)
        .await
        .unwrap();
    let run = scans::get(&mut conn, summary.scan_id.as_deref().unwrap())
        .await
        .unwrap()
        .unwrap();
    drop(conn);
    assert_eq!(writes, 0, "an unchanged reconciliation must not write rows");
    assert_eq!(run.kind, ScanKind::Reconcile);
    assert_eq!(run.status, ScanStatus::Succeeded);

    fixture.close().await;
}

/// Reconcile only asks for a whole root here; the per-folder entry point is used by the watcher.
#[tokio::test]
async fn a_single_folder_can_be_reconciled() {
    let fixture = common::create(true).await;
    fs::create_dir(fixture.dir.join("dir")).unwrap();
    fs::write(fixture.dir.join(r"dir\a.txt"), "a").unwrap();
    scan(&fixture, 1).await;
    let old = uid(&fixture, r"dir\a.txt").await.unwrap();

    fs::rename(
        fixture.dir.join(r"dir\a.txt"),
        fixture.dir.join(r"dir\b.txt"),
    )
    .unwrap();
    let summary = Indexer::new(fixture.db.clone())
        .reconcile_dir(&fixture.root, "dir", 2)
        .await
        .unwrap();
    assert_eq!(summary.moved, 1);
    assert_eq!(uid(&fixture, r"dir\b.txt").await, Some(old));

    fixture.close().await;
}

/// Nachtrag from the S3-03 review: two entries exchange their names in one folder.
///
/// The comparison must not abort with a UNIQUE violation. A path stays the identity of its entry
/// (DATABASE.md 5), so both `uid`s stay where they are and only the file IDs and sizes change.
#[tokio::test]
async fn two_entries_can_exchange_their_names_in_one_folder() {
    let fixture = common::create(true).await;
    let dir = fixture.dir.join("dir");
    fs::create_dir(&dir).unwrap();
    fs::write(dir.join("a.txt"), "content of a").unwrap();
    fs::write(dir.join("b.txt"), "content of b!").unwrap();
    scan(&fixture, 1).await;

    let a = common::entry(&fixture, r"dir\a.txt").await.unwrap();
    let b = common::entry(&fixture, r"dir\b.txt").await.unwrap();

    // Swap the names through a temporary name, as a user or an exchange tool would.
    fs::rename(dir.join("a.txt"), dir.join("swap.tmp")).unwrap();
    fs::rename(dir.join("b.txt"), dir.join("a.txt")).unwrap();
    fs::rename(dir.join("swap.tmp"), dir.join("b.txt")).unwrap();

    let summary = reconcile(&fixture, 2).await;
    assert_eq!(summary.errors, 0);
    assert_eq!(summary.inserted, 0);
    assert_eq!(summary.deleted, 0);

    let a_after = common::entry(&fixture, r"dir\a.txt").await.unwrap();
    let b_after = common::entry(&fixture, r"dir\b.txt").await.unwrap();
    assert_eq!(a_after.entry.uid, a.entry.uid);
    assert_eq!(b_after.entry.uid, b.entry.uid);
    // Only the files behind the two paths changed.
    assert_ne!(a_after.entry.fs_file_id, a.entry.fs_file_id);
    assert_ne!(b_after.entry.fs_file_id, b.entry.fs_file_id);
    assert_eq!(a_after.entry.size, b.entry.size);
    assert_eq!(b_after.entry.size, a.entry.size);

    fixture.close().await;
}

#[tokio::test]
async fn a_folder_deleted_while_the_app_was_closed_leaves_the_index() {
    let fixture = setup().await;
    fs::remove_dir_all(fixture.dir.join(r"folder\sub")).unwrap();

    // The start-up comparison reads every folder in one pass; nothing may stay pending (D-140).
    let summary = reconcile(&fixture, 2).await;
    assert!(summary.pending_deletes.is_empty());
    assert!(common::entry(&fixture, r"folder\sub").await.is_none());
    assert!(
        common::entry(&fixture, r"folder\sub\deep.txt")
            .await
            .is_none()
    );
    fixture.close().await;
}

#[tokio::test]
async fn a_folder_moved_while_the_app_was_closed_keeps_its_uid() {
    let fixture = setup().await;
    let before = uid(&fixture, r"folder\sub").await.unwrap();
    let deep = uid(&fixture, r"folder\sub\deep.txt").await.unwrap();
    fs::rename(
        fixture.dir.join(r"folder\sub"),
        fixture.dir.join(r"beta\sub"),
    )
    .unwrap();

    let summary = reconcile(&fixture, 2).await;
    assert!(summary.pending_deletes.is_empty());
    assert_eq!(uid(&fixture, r"beta\sub").await, Some(before));
    assert_eq!(uid(&fixture, r"beta\sub\deep.txt").await, Some(deep));
    assert!(common::entry(&fixture, r"folder\sub").await.is_none());
    fixture.close().await;
}
