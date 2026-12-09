//! Full scans (S3-02).

#![allow(clippy::unwrap_used)]

mod common;

use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Instant;

use common::Fixture;
use nexus_db::repo::entries::{EntryKind, IndexState};
use nexus_db::repo::scans::{self, ScanStatus};
use nexus_db::repo::volumes;
use nexus_index::{Indexer, ScanProgress};

fn no_cancel() -> Arc<AtomicBool> {
    Arc::new(AtomicBool::new(false))
}

async fn scan(fixture: &Fixture, generation: i64) -> nexus_index::ScanSummary {
    Indexer::new(fixture.db.clone())
        .scan_root(&fixture.root, generation, |_| {}, no_cancel())
        .await
        .unwrap()
}

#[tokio::test]
async fn generated_tree_is_completely_indexed_and_a_second_scan_keeps_the_uids() {
    let fixture = common::create(true).await;
    common::build_tree(&fixture.dir, 500, 10_000);

    let indexer = Indexer::new(fixture.db.clone());
    let started = Instant::now();
    let summary = indexer
        .scan_root(&fixture.root, 1, |_| {}, no_cancel())
        .await
        .unwrap();
    let elapsed = started.elapsed();
    eprintln!(
        "scan of 10000 files in 500 folders: {:.2} s",
        elapsed.as_secs_f64()
    );

    assert!(!summary.cancelled);
    assert_eq!(summary.files, 10_000);
    assert_eq!(summary.dirs, 501, "500 folders plus the root");
    assert_eq!(summary.links, 0);
    assert_eq!(summary.errors, 0);
    assert_eq!(summary.skipped_names, 0);

    let expected = common::walk(&fixture.dir);
    let indexed = common::indexed_map(&fixture).await;
    assert_eq!(indexed.len(), expected.len());
    for (rel_path, (is_dir, size)) in &expected {
        let (found_dir, found_size) = indexed
            .get(rel_path)
            .unwrap_or_else(|| panic!("{rel_path} is not indexed"));
        assert_eq!(*found_dir, *is_dir, "{rel_path}");
        if !is_dir {
            assert_eq!(*found_size, *size, "{rel_path}");
        }
    }

    let mut conn = fixture.db.read().await.unwrap();
    let run = scans::get(&mut conn, &summary.scan_id)
        .await
        .unwrap()
        .expect("the scan run was written");
    drop(conn);
    assert_eq!(run.status, ScanStatus::Succeeded);
    assert_eq!(run.generation, 1);

    let before = common::uid_map(&fixture).await;
    let second = scan(&fixture, 2).await;
    assert_eq!(second.files, 10_000);
    let after = common::uid_map(&fixture).await;
    assert_eq!(before, after, "a scan without changes must keep every uid");
    assert_eq!(after.len(), expected.len());

    fixture.close().await;
}

#[tokio::test]
async fn a_junction_is_indexed_but_not_entered() {
    let fixture = common::create(true).await;
    let target = fixture.dir.join("target");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("inside.txt"), "x").unwrap();
    let link = fixture.dir.join("link");
    common::junction(&link, &target);

    scan(&fixture, 1).await;

    let entries = common::all_entries(&fixture).await;
    let junction = entries
        .iter()
        .find(|entry| entry.entry.rel_path == "link")
        .expect("the junction is indexed");
    assert_eq!(junction.entry.kind, EntryKind::Junction);
    assert!(
        junction
            .entry
            .reparse_target
            .as_deref()
            .is_some_and(|target| target.ends_with(r"\target")),
        "{:?}",
        junction.entry.reparse_target
    );
    assert!(
        entries
            .iter()
            .all(|entry| !entry.entry.rel_path.starts_with("link\\")),
        "the junction target must not be indexed through the link"
    );
    assert!(
        entries
            .iter()
            .any(|entry| entry.entry.rel_path == r"target\inside.txt")
    );

    fixture.close().await;
}

#[tokio::test]
async fn an_unreadable_folder_is_stale_and_the_rest_stays_complete() {
    let fixture = common::create(true).await;
    let locked = fixture.dir.join("locked");
    fs::create_dir(&locked).unwrap();
    fs::write(locked.join("inner.txt"), "inner").unwrap();
    fs::write(fixture.dir.join("other.txt"), "other").unwrap();

    scan(&fixture, 1).await;
    let before = common::uid_map(&fixture).await;

    let denied = common::deny_read(&locked);
    let second = scan(&fixture, 2).await;
    assert_eq!(second.errors, 1);

    let folder = common::entry(&fixture, "locked").await.unwrap();
    assert_eq!(folder.entry.index_state, IndexState::Stale);
    assert!(folder.entry.index_error.is_some());
    let inner = common::entry(&fixture, r"locked\inner.txt")
        .await
        .expect("children of an unreadable folder are kept");
    assert_eq!(inner.entry.uid, before[r"locked\inner.txt"].0);
    assert!(
        common::entry(&fixture, "other.txt").await.is_some(),
        "the rest of the root is still indexed"
    );

    drop(denied);
    fixture.close().await;
}

#[tokio::test]
async fn cancelling_keeps_the_index_consistent_and_can_be_repeated() {
    let fixture = common::create(true).await;
    common::build_tree(&fixture.dir, 10, 100);

    let cancel = Arc::new(AtomicBool::new(false));
    let trigger = Arc::clone(&cancel);
    let summary = Indexer::new(fixture.db.clone())
        .scan_root(
            &fixture.root,
            1,
            move |progress: ScanProgress| {
                if progress.files >= 10 {
                    trigger.store(true, Ordering::Relaxed);
                }
            },
            cancel,
        )
        .await
        .unwrap();

    assert!(summary.cancelled);
    let mut conn = fixture.db.read().await.unwrap();
    let run = scans::get(&mut conn, &summary.scan_id)
        .await
        .unwrap()
        .unwrap();
    drop(conn);
    assert_eq!(run.status, ScanStatus::Cancelled);

    let entries = common::all_entries(&fixture).await;
    let root_entry_id = common::entry(&fixture, "").await.unwrap().entry_id;
    let mut ids: std::collections::HashSet<i64> =
        entries.iter().map(|entry| entry.entry_id).collect();
    ids.insert(root_entry_id);
    for entry in &entries {
        if let Some(parent) = entry.entry.parent_id {
            assert!(
                ids.contains(&parent),
                "{} has no parent row",
                entry.entry.rel_path
            );
        }
    }

    let full = scan(&fixture, 2).await;
    assert!(!full.cancelled);
    assert_eq!(full.files, 100);
    assert_eq!(common::indexed_map(&fixture).await.len(), 110);

    fixture.close().await;
}

#[tokio::test]
async fn the_current_drive_letter_is_used_instead_of_the_stored_one() {
    let fixture = common::create(true).await;
    fs::write(fixture.dir.join("here.txt"), "x").unwrap();
    // The stored letter is outdated, as after re-plugging a removable drive.
    fixture
        .db
        .write(async |conn| {
            let mut volume = volumes::get(conn, &fixture.root.volume_id).await?.unwrap();
            volume.last_mount_point = Some(r"Q:\".to_owned());
            volumes::update(conn, &volume).await
        })
        .await
        .unwrap();

    let summary = scan(&fixture, 1).await;
    assert_eq!(summary.files, 1);
    assert!(common::entry(&fixture, "HERE.TXT").await.is_some());

    // A volume that is not attached is reported instead of scanning whatever has its old letter.
    let mut missing = fixture.root.clone();
    missing.volume_id = r"\\?\Volume{00000000-0000-0000-0000-000000000000}\".to_owned();
    let error = Indexer::new(fixture.db.clone())
        .scan_root(&missing, 2, |_| {}, no_cancel())
        .await
        .unwrap_err();
    assert!(
        matches!(error, nexus_index::IndexError::VolumeUnavailable(_)),
        "{error:?}"
    );
    fixture.close().await;
}
