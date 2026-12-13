//! Watcher events and their processing (S3-04).

#![allow(clippy::unwrap_used)]

mod common;

use std::fs;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

use common::Fixture;
use nexus_filesystem::FsEvent;
use nexus_index::Indexer;

const TIMEOUT: Duration = Duration::from_secs(2);

async fn scan(fixture: &Fixture) -> Indexer {
    let indexer = Indexer::new(fixture.db.clone());
    indexer
        .scan_root(
            &fixture.root,
            1,
            |_| {},
            std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)),
        )
        .await
        .unwrap();
    indexer
}

/// Waits for the next batch, applies it, and returns the summary of the changes.
async fn apply_next(
    indexer: &Indexer,
    fixture: &Fixture,
    events: &Receiver<FsEvent>,
    generation: i64,
) -> Option<nexus_index::EventSummary> {
    let Ok(first) = events.recv_timeout(TIMEOUT) else {
        return None;
    };
    let mut batch = vec![first];
    while let Ok(event) = events.try_recv() {
        batch.push(event);
    }
    Some(
        indexer
            .apply_events(&fixture.root, &batch, generation)
            .await
            .unwrap(),
    )
}

#[tokio::test]
async fn create_modify_rename_and_delete_arrive_within_two_seconds() {
    let fixture = common::create(true).await;
    fs::create_dir(fixture.dir.join("dir")).unwrap();
    let indexer = scan(&fixture).await;
    let (_watcher, events) = indexer.watch_root(&fixture.root).await.unwrap();

    // Create.
    fs::write(fixture.dir.join(r"dir\new.txt"), "v1").unwrap();
    let started = Instant::now();
    let mut generation = 2;
    loop {
        if common::entry(&fixture, r"dir\new.txt").await.is_some() {
            break;
        }
        assert!(
            started.elapsed() < TIMEOUT,
            "the new file did not reach the index in time"
        );
        assert!(
            apply_next(&indexer, &fixture, &events, generation)
                .await
                .is_some()
        );
        generation += 1;
    }

    // Modify.
    fs::write(fixture.dir.join(r"dir\new.txt"), "changed content").unwrap();
    let started = Instant::now();
    loop {
        let size = common::entry(&fixture, r"dir\new.txt")
            .await
            .and_then(|entry| entry.entry.size);
        if size == Some(15) {
            break;
        }
        assert!(
            started.elapsed() < TIMEOUT,
            "the changed size did not reach the index in time"
        );
        assert!(
            apply_next(&indexer, &fixture, &events, generation)
                .await
                .is_some()
        );
        generation += 1;
    }

    // Rename.
    fs::rename(
        fixture.dir.join(r"dir\new.txt"),
        fixture.dir.join(r"dir\renamed.txt"),
    )
    .unwrap();
    let started = Instant::now();
    loop {
        if common::entry(&fixture, r"dir\renamed.txt").await.is_some()
            && common::entry(&fixture, r"dir\new.txt").await.is_none()
        {
            break;
        }
        assert!(
            started.elapsed() < TIMEOUT,
            "the rename did not reach the index in time"
        );
        assert!(
            apply_next(&indexer, &fixture, &events, generation)
                .await
                .is_some()
        );
        generation += 1;
    }

    // Delete. The deletion is deferred first and happens when the grace period is applied (D-140).
    fs::remove_file(fixture.dir.join(r"dir\renamed.txt")).unwrap();
    let started = Instant::now();
    let pending = loop {
        assert!(
            started.elapsed() < TIMEOUT,
            "the deletion did not reach the index in time"
        );
        let Some(summary) = apply_next(&indexer, &fixture, &events, generation).await else {
            panic!("no event for the deleted file arrived");
        };
        generation += 1;
        if !summary.pending_deletes.is_empty() {
            break summary.pending_deletes;
        }
    };
    indexer
        .apply_pending_deletes(&fixture.root, &pending, generation)
        .await
        .unwrap();
    assert!(common::entry(&fixture, r"dir\renamed.txt").await.is_none());

    fixture.close().await;
}

/// A concrete event changes exactly one entry, even when its folder cannot be listed (D-137).
#[tokio::test]
async fn a_changed_file_is_one_entry_change_without_a_folder_comparison() {
    let fixture = common::create(true).await;
    fs::create_dir(fixture.dir.join("many")).unwrap();
    for index in 0..1_000 {
        fs::write(
            fixture
                .dir
                .join("many")
                .join(format!("file_{index:04}.txt")),
            [],
        )
        .unwrap();
    }
    let indexer = scan(&fixture).await;

    // The folder can no longer be listed. A folder comparison would mark it stale and would not
    // index the new file; the single-entry path reads exactly the path from the event.
    let denied = common::deny_read(&fixture.dir.join("many"));
    fs::write(fixture.dir.join(r"many\new.txt"), "v1").unwrap();
    let summary = indexer
        .apply_events(
            &fixture.root,
            &[FsEvent::Created(r"many\new.txt".to_owned())],
            2,
        )
        .await
        .unwrap();
    assert_eq!(
        (
            summary.inserted,
            summary.updated,
            summary.moved,
            summary.deleted,
            summary.full_reconcile
        ),
        (1, 0, 0, 0, false)
    );
    assert_eq!(summary.folders, ["many"]);
    let created = common::entry(&fixture, r"many\new.txt")
        .await
        .expect("the new file is indexed");
    assert_eq!(
        common::entry(&fixture, "many")
            .await
            .expect("the folder is indexed")
            .entry
            .index_state,
        nexus_db::repo::entries::IndexState::Ok,
        "the folder was not compared"
    );
    drop(denied);

    // Rename: the file keeps its identity, again as a single entry.
    fs::rename(
        fixture.dir.join(r"many\new.txt"),
        fixture.dir.join(r"many\renamed.txt"),
    )
    .unwrap();
    let summary = indexer
        .apply_events(
            &fixture.root,
            &[FsEvent::Renamed {
                from: r"many\new.txt".to_owned(),
                to: r"many\renamed.txt".to_owned(),
            }],
            3,
        )
        .await
        .unwrap();
    assert_eq!(
        (
            summary.inserted,
            summary.updated,
            summary.moved,
            summary.deleted
        ),
        (0, 0, 1, 0)
    );
    assert_eq!(
        common::entry(&fixture, r"many\renamed.txt")
            .await
            .expect("the renamed file is indexed")
            .entry
            .uid,
        created.entry.uid,
        "the move kept the identity"
    );

    // Delete. The deletion is deferred first and happens when the grace period is applied (D-140).
    fs::remove_file(fixture.dir.join(r"many\renamed.txt")).unwrap();
    let summary = indexer
        .apply_events(
            &fixture.root,
            &[FsEvent::Removed(r"many\renamed.txt".to_owned())],
            4,
        )
        .await
        .unwrap();
    assert_eq!(
        (
            summary.inserted,
            summary.updated,
            summary.moved,
            summary.deleted
        ),
        (0, 0, 0, 0)
    );
    assert_eq!(summary.pending_deletes, [r"many\renamed.txt".to_owned()]);
    let pending = indexer
        .apply_pending_deletes(&fixture.root, &summary.pending_deletes, 5)
        .await
        .unwrap();
    assert_eq!(pending.deleted, 1);
    assert_eq!(pending.folders, ["many"]);
    assert!(common::entry(&fixture, r"many\renamed.txt").await.is_none());

    fixture.close().await;
}

/// Events can lie: a removal for a file that still exists must not delete anything.
#[tokio::test]
async fn a_removal_for_an_existing_file_keeps_the_entry() {
    let fixture = common::create(true).await;
    fs::create_dir(fixture.dir.join("dir")).unwrap();
    fs::write(fixture.dir.join(r"dir\still-here.txt"), "text").unwrap();
    let indexer = scan(&fixture).await;

    let summary = indexer
        .apply_events(
            &fixture.root,
            &[FsEvent::Removed(r"dir\still-here.txt".to_owned())],
            2,
        )
        .await
        .unwrap();
    assert_eq!(
        (
            summary.inserted,
            summary.updated,
            summary.moved,
            summary.deleted
        ),
        (0, 0, 0, 0)
    );
    assert!(
        common::entry(&fixture, r"dir\still-here.txt")
            .await
            .is_some(),
        "the entry stays because the file exists"
    );

    fixture.close().await;
}

/// A removal of a file that is really gone removes exactly that entry.
#[tokio::test]
async fn a_removal_of_a_missing_file_deletes_the_entry() {
    let fixture = common::create(true).await;
    fs::create_dir(fixture.dir.join("dir")).unwrap();
    fs::write(fixture.dir.join(r"dir\gone.txt"), "text").unwrap();
    let indexer = scan(&fixture).await;

    // The deletion is deferred first and happens when the grace period is applied (D-140).
    fs::remove_file(fixture.dir.join(r"dir\gone.txt")).unwrap();
    let summary = indexer
        .apply_events(
            &fixture.root,
            &[FsEvent::Removed(r"dir\gone.txt".to_owned())],
            2,
        )
        .await
        .unwrap();
    assert_eq!(
        (
            summary.inserted,
            summary.updated,
            summary.moved,
            summary.deleted
        ),
        (0, 0, 0, 0)
    );
    assert_eq!(summary.pending_deletes, [r"dir\gone.txt".to_owned()]);
    let pending = indexer
        .apply_pending_deletes(&fixture.root, &summary.pending_deletes, 3)
        .await
        .unwrap();
    assert_eq!(pending.deleted, 1);
    assert!(common::entry(&fixture, r"dir\gone.txt").await.is_none());

    fixture.close().await;
}

/// Labels a file with a tag, a colour and a pin and returns its `uid` (D-140 regression).
async fn label_entry(fixture: &common::Fixture, rel_path: &str) -> nexus_protocol::FileId {
    let entry = common::entry(fixture, rel_path)
        .await
        .expect("the file is indexed");
    fixture
        .db
        .write(async |conn| {
            let tag_id = nexus_db::repo::tags::create(conn, "Work", "work", None, 1).await?;
            nexus_db::repo::tags::assign(conn, entry.entry_id, &tag_id, "test", 1).await?;
            nexus_db::repo::ui::set_color(
                conn,
                entry.entry_id,
                nexus_db::repo::ui::AppearanceColor::Green,
                1,
            )
            .await?;
            nexus_db::repo::ui::pin(
                conn,
                entry.entry_id,
                nexus_db::repo::ui::PinPlacement::Both,
                1,
            )
            .await?;
            Ok(())
        })
        .await
        .unwrap();
    entry.entry.uid
}

/// Creates the tag that [`label_with_tag`] assigns, so several entries share one tag.
async fn create_label_tag(fixture: &common::Fixture) -> String {
    fixture
        .db
        .write(async |conn| nexus_db::repo::tags::create(conn, "Work", "work", None, 1).await)
        .await
        .unwrap()
}

/// Labels one entry with the prepared tag, a colour and a pin; returns its `uid`.
async fn label_with_tag(
    fixture: &common::Fixture,
    rel_path: &str,
    tag_id: &str,
) -> nexus_protocol::FileId {
    let entry = common::entry(fixture, rel_path)
        .await
        .expect("the entry is indexed");
    fixture
        .db
        .write(async |conn| {
            nexus_db::repo::tags::assign(conn, entry.entry_id, tag_id, "test", 1).await?;
            nexus_db::repo::ui::set_color(
                conn,
                entry.entry_id,
                nexus_db::repo::ui::AppearanceColor::Green,
                1,
            )
            .await?;
            nexus_db::repo::ui::pin(
                conn,
                entry.entry_id,
                nexus_db::repo::ui::PinPlacement::Both,
                1,
            )
            .await?;
            Ok(())
        })
        .await
        .unwrap();
    entry.entry.uid
}

/// Asserts that the entry at `rel_path` still carries the `uid`, the tag, the colour and the pin.
async fn assert_identity(fixture: &common::Fixture, rel_path: &str, uid: nexus_protocol::FileId) {
    let entry = common::entry(fixture, rel_path)
        .await
        .expect("the entry exists");
    assert_eq!(entry.entry.uid, uid, "the entry keeps its uid");
    let mut conn = fixture.db.read().await.unwrap();
    let tags = nexus_db::repo::tags::of_entry(&mut conn, entry.entry_id)
        .await
        .unwrap();
    assert_eq!(tags.len(), 1, "the tag is still assigned");
    assert_eq!(tags[0].name, "Work");
    assert_eq!(
        nexus_db::repo::ui::color(&mut conn, entry.entry_id)
            .await
            .unwrap(),
        Some(nexus_db::repo::ui::AppearanceColor::Green),
        "the colour is still set"
    );
    assert!(
        nexus_db::repo::ui::pins(&mut conn, None)
            .await
            .unwrap()
            .contains(&entry.entry_id),
        "the entry is still pinned"
    );
}

/// A rename reported in two separate batches keeps `uid`, tag, colour and pin (D-140).
#[tokio::test]
async fn a_rename_in_separate_batches_keeps_tags_colour_and_pin() {
    let fixture = common::create(true).await;
    fs::create_dir(fixture.dir.join("dir")).unwrap();
    fs::write(fixture.dir.join(r"dir\a.txt"), "text").unwrap();
    let indexer = scan(&fixture).await;
    let uid = label_entry(&fixture, r"dir\a.txt").await;

    fs::rename(
        fixture.dir.join(r"dir\a.txt"),
        fixture.dir.join(r"dir\b.txt"),
    )
    .unwrap();

    // Batch 1 names only the old path. Its deletion must wait instead of happening at once.
    let first = indexer
        .apply_events(
            &fixture.root,
            &[FsEvent::Modified(r"dir\a.txt".to_owned())],
            2,
        )
        .await
        .unwrap();
    assert_eq!(
        first.deleted, 0,
        "a missing file with a stable file ID is not deleted at once"
    );
    assert_eq!(first.pending_deletes, [r"dir\a.txt".to_owned()]);
    assert_identity(&fixture, r"dir\a.txt", uid).await;

    // Batch 2 names only the new path. It must find the old entry by its file ID.
    let second = indexer
        .apply_events(
            &fixture.root,
            &[FsEvent::Created(r"dir\b.txt".to_owned())],
            3,
        )
        .await
        .unwrap();
    assert_eq!(second.moved, 1);
    assert_identity(&fixture, r"dir\b.txt", uid).await;

    // The deferred check of the old path must not delete the moved entry.
    let pending = indexer
        .apply_pending_deletes(&fixture.root, &first.pending_deletes, 4)
        .await
        .unwrap();
    assert_eq!(pending.deleted, 0);
    assert_identity(&fixture, r"dir\b.txt", uid).await;

    fixture.close().await;
}

/// A move into another folder reported in two separate batches keeps the identity (D-140).
#[tokio::test]
async fn a_move_in_separate_batches_keeps_tags_colour_and_pin() {
    let fixture = common::create(true).await;
    fs::create_dir(fixture.dir.join("dir")).unwrap();
    fs::create_dir(fixture.dir.join("other")).unwrap();
    fs::write(fixture.dir.join(r"dir\a.txt"), "text").unwrap();
    let indexer = scan(&fixture).await;
    let uid = label_entry(&fixture, r"dir\a.txt").await;

    fs::rename(
        fixture.dir.join(r"dir\a.txt"),
        fixture.dir.join(r"other\b.txt"),
    )
    .unwrap();

    let first = indexer
        .apply_events(
            &fixture.root,
            &[FsEvent::Modified(r"dir\a.txt".to_owned())],
            2,
        )
        .await
        .unwrap();
    assert_eq!(first.deleted, 0);
    assert_eq!(first.pending_deletes, [r"dir\a.txt".to_owned()]);

    let second = indexer
        .apply_events(
            &fixture.root,
            &[FsEvent::Created(r"other\b.txt".to_owned())],
            3,
        )
        .await
        .unwrap();
    assert_eq!(second.moved, 1);
    assert_identity(&fixture, r"other\b.txt", uid).await;
    assert!(common::entry(&fixture, r"dir\a.txt").await.is_none());

    let pending = indexer
        .apply_pending_deletes(&fixture.root, &first.pending_deletes, 4)
        .await
        .unwrap();
    assert_eq!(pending.deleted, 0);
    assert_identity(&fixture, r"other\b.txt", uid).await;

    fixture.close().await;
}

/// A folder moved into another parent in two separate batches keeps its whole subtree (D-140).
#[tokio::test]
async fn a_folder_move_in_separate_batches_keeps_tags_colour_and_pin() {
    let fixture = common::create(true).await;
    fs::create_dir_all(fixture.dir.join(r"dir\sub")).unwrap();
    fs::create_dir(fixture.dir.join("other")).unwrap();
    fs::write(fixture.dir.join(r"dir\sub\a.txt"), "text").unwrap();
    let indexer = scan(&fixture).await;
    let tag_id = create_label_tag(&fixture).await;
    let folder_uid = label_with_tag(&fixture, "dir", &tag_id).await;
    let sub_uid = label_with_tag(&fixture, r"dir\sub", &tag_id).await;
    let file_uid = label_with_tag(&fixture, r"dir\sub\a.txt", &tag_id).await;

    fs::rename(fixture.dir.join("dir"), fixture.dir.join(r"other\dir")).unwrap();

    // Batch 1 names only the old folder path. Its deletion must wait for the grace period.
    let first = indexer
        .apply_events(&fixture.root, &[FsEvent::Modified("dir".to_owned())], 2)
        .await
        .unwrap();
    assert_eq!(
        first.deleted, 0,
        "a missing folder with a stable file ID is not deleted at once"
    );
    assert_eq!(first.pending_deletes, ["dir".to_owned()]);
    assert_identity(&fixture, "dir", folder_uid).await;
    assert_identity(&fixture, r"dir\sub", sub_uid).await;
    assert_identity(&fixture, r"dir\sub\a.txt", file_uid).await;

    // Batch 2 names only the new folder path. The subtree must move with its file ID.
    let second = indexer
        .apply_events(
            &fixture.root,
            &[FsEvent::Created(r"other\dir".to_owned())],
            3,
        )
        .await
        .unwrap();
    assert_eq!(second.moved, 1);
    assert!(common::entry(&fixture, "dir").await.is_none());
    assert_identity(&fixture, r"other\dir", folder_uid).await;
    assert_identity(&fixture, r"other\dir\sub", sub_uid).await;
    assert_identity(&fixture, r"other\dir\sub\a.txt", file_uid).await;

    // The deferred check of the old path must not delete the moved folder.
    let pending = indexer
        .apply_pending_deletes(&fixture.root, &first.pending_deletes, 4)
        .await
        .unwrap();
    assert_eq!(pending.deleted, 0);
    assert_identity(&fixture, r"other\dir", folder_uid).await;
    assert_identity(&fixture, r"other\dir\sub", sub_uid).await;
    assert_identity(&fixture, r"other\dir\sub\a.txt", file_uid).await;

    fixture.close().await;
}

/// A folder that really disappeared is deleted with its subtree after the grace period (D-140).
#[tokio::test]
async fn a_real_folder_delete_is_removed_by_the_deferred_check() {
    let fixture = common::create(true).await;
    fs::create_dir_all(fixture.dir.join(r"gone\sub")).unwrap();
    fs::write(fixture.dir.join(r"gone\sub\b.txt"), "text").unwrap();
    let indexer = scan(&fixture).await;
    let uid = label_entry(&fixture, "gone").await;

    fs::remove_dir_all(fixture.dir.join("gone")).unwrap();
    let events = indexer
        .apply_events(&fixture.root, &[FsEvent::Removed("gone".to_owned())], 2)
        .await
        .unwrap();
    assert_eq!(events.deleted, 0, "the deletion waits for the grace period");
    assert_eq!(events.pending_deletes, ["gone".to_owned()]);
    assert_identity(&fixture, "gone", uid).await;

    let pending = indexer
        .apply_pending_deletes(&fixture.root, &events.pending_deletes, 3)
        .await
        .unwrap();
    assert_eq!(pending.deleted, 1);
    assert!(common::entry(&fixture, "gone").await.is_none());
    assert!(common::entry(&fixture, r"gone\sub").await.is_none());
    assert!(common::entry(&fixture, r"gone\sub\b.txt").await.is_none());

    fixture.close().await;
}

/// A file that really disappeared is deleted when the deferred check runs (D-140).
#[tokio::test]
async fn a_real_delete_is_removed_by_the_deferred_check() {
    let fixture = common::create(true).await;
    fs::create_dir(fixture.dir.join("dir")).unwrap();
    fs::write(fixture.dir.join(r"dir\gone.txt"), "text").unwrap();
    let indexer = scan(&fixture).await;

    fs::remove_file(fixture.dir.join(r"dir\gone.txt")).unwrap();
    let events = indexer
        .apply_events(
            &fixture.root,
            &[FsEvent::Removed(r"dir\gone.txt".to_owned())],
            2,
        )
        .await
        .unwrap();
    assert_eq!(events.deleted, 0, "the deletion waits for the grace period");
    assert_eq!(events.pending_deletes, [r"dir\gone.txt".to_owned()]);
    assert!(
        common::entry(&fixture, r"dir\gone.txt").await.is_some(),
        "the entry is still there during the grace period"
    );

    let pending = indexer
        .apply_pending_deletes(&fixture.root, &events.pending_deletes, 3)
        .await
        .unwrap();
    assert_eq!(pending.deleted, 1);
    assert_eq!(pending.folders, ["dir"]);
    assert!(common::entry(&fixture, r"dir\gone.txt").await.is_none());

    fixture.close().await;
}

/// Without stable file IDs nothing can be matched later, so the entry is deleted at once (D-140).
#[tokio::test]
async fn a_file_without_a_stable_id_is_deleted_at_once() {
    let fixture = common::create(false).await;
    fs::create_dir(fixture.dir.join("dir")).unwrap();
    fs::write(fixture.dir.join(r"dir\gone.txt"), "text").unwrap();
    let indexer = scan(&fixture).await;

    fs::remove_file(fixture.dir.join(r"dir\gone.txt")).unwrap();
    let events = indexer
        .apply_events(
            &fixture.root,
            &[FsEvent::Removed(r"dir\gone.txt".to_owned())],
            2,
        )
        .await
        .unwrap();
    assert_eq!(
        (events.deleted, events.pending_deletes.len()),
        (1, 0),
        "an entry without a stable ID keeps the immediate deletion"
    );
    assert!(common::entry(&fixture, r"dir\gone.txt").await.is_none());

    fixture.close().await;
}

/// 10,000 files in one burst. The platform buffer overflows, so the events alone are not reliable;
/// the overflow notice must make the comparison complete.
#[tokio::test]
async fn a_burst_of_ten_thousand_files_ends_with_a_complete_index() {
    let fixture = common::create(true).await;
    let indexer = scan(&fixture).await;
    let (_watcher, events) = indexer.watch_root(&fixture.root).await.unwrap();

    let started = Instant::now();
    common::build_tree(&fixture.dir, 500, 10_000);
    let created = started.elapsed();
    eprintln!(
        "watcher load test: 10000 files created in {:.2} s",
        created.as_secs_f64()
    );

    // Collect the burst until the watcher is quiet for one second.
    let mut batch = Vec::new();
    while let Ok(event) = events.recv_timeout(Duration::from_secs(1)) {
        batch.push(event);
    }
    eprintln!("watcher load test: {} events received", batch.len());
    // Windows reports a buffer overflow under this load; model it even if none arrived here.
    batch.push(FsEvent::Overflow { dir: String::new() });

    let summary = indexer
        .apply_events(&fixture.root, &batch, 2)
        .await
        .unwrap();
    assert!(
        summary.full_reconcile,
        "an overflow compares the whole root"
    );

    let expected = common::walk(&fixture.dir);
    let indexed = common::indexed_map(&fixture).await;
    assert_eq!(
        indexed, expected,
        "the index must match the disk completely"
    );

    fixture.close().await;
}

/// A move of 100 files names 200 paths but only two folders. Comparing those folders is cheap;
/// comparing the whole root makes the watcher follow-up cost as much as the storage area (BUG-005).
#[tokio::test]
async fn a_move_burst_is_compared_per_folder_not_per_root() {
    let fixture = common::create(true).await;
    for folder in ["from", "to"] {
        fs::create_dir_all(fixture.dir.join(folder)).unwrap();
    }
    for index in 0..60 {
        fs::write(fixture.dir.join(format!(r"from\move-{index:03}.txt")), b"x").unwrap();
    }
    fs::write(fixture.dir.join(r"to\stay.txt"), b"stay").unwrap();
    let indexer = scan(&fixture).await;
    let moved_uid = common::entry(&fixture, r"from\move-000.txt")
        .await
        .unwrap()
        .entry
        .uid;

    let mut batch = Vec::new();
    for index in 0..60 {
        let name = format!("move-{index:03}.txt");
        fs::rename(
            fixture.dir.join("from").join(&name),
            fixture.dir.join("to").join(&name),
        )
        .unwrap();
        batch.push(FsEvent::Removed(format!(r"from\{name}")));
        batch.push(FsEvent::Created(format!(r"to\{name}")));
    }

    let summary = indexer
        .apply_events(&fixture.root, &batch, 2)
        .await
        .unwrap();

    assert!(
        !summary.full_reconcile,
        "two affected folders must not cause a whole-root comparison"
    );
    assert!(
        summary.content_reconcile,
        "a compared folder may hold changed content, so the content run is told"
    );
    assert_eq!(common::entry(&fixture, r"from\move-000.txt").await, None);
    let moved = common::entry(&fixture, r"to\move-000.txt").await.unwrap();
    assert_eq!(
        moved.entry.uid, moved_uid,
        "the move keeps the file identity"
    );

    fixture.close().await;
}

/// A burst over more folders than the limit still compares the whole root, because comparing every
/// single folder would read the storage area folder by folder.
#[tokio::test]
async fn a_burst_across_many_folders_still_compares_the_whole_root() {
    let fixture = common::create(true).await;
    for index in 0..120 {
        let folder = fixture.dir.join(format!("f{index:03}"));
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("file.txt"), b"x").unwrap();
    }
    let indexer = scan(&fixture).await;

    let mut batch = Vec::new();
    for index in 0..120 {
        let rel_path = format!(r"f{index:03}\file.txt");
        fs::remove_file(fixture.dir.join(&rel_path)).unwrap();
        batch.push(FsEvent::Removed(rel_path));
    }

    let summary = indexer
        .apply_events(&fixture.root, &batch, 2)
        .await
        .unwrap();

    assert!(
        summary.full_reconcile,
        "120 folders exceed the folder limit"
    );
    let indexed = common::indexed_map(&fixture).await;
    assert!(
        indexed.keys().all(|path| !path.ends_with("file.txt")),
        "the removed files are gone: {indexed:?}"
    );

    fixture.close().await;
}
