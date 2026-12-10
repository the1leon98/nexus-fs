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

/// Waits for the next batch, applies it, and returns whether something arrived.
async fn apply_next(
    indexer: &Indexer,
    fixture: &Fixture,
    events: &Receiver<FsEvent>,
    generation: i64,
) -> bool {
    let Ok(first) = events.recv_timeout(TIMEOUT) else {
        return false;
    };
    let mut batch = vec![first];
    while let Ok(event) = events.try_recv() {
        batch.push(event);
    }
    indexer
        .apply_events(&fixture.root, &batch, generation)
        .await
        .unwrap();
    true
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
        assert!(apply_next(&indexer, &fixture, &events, generation).await);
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
        assert!(apply_next(&indexer, &fixture, &events, generation).await);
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
        assert!(apply_next(&indexer, &fixture, &events, generation).await);
        generation += 1;
    }

    // Delete.
    fs::remove_file(fixture.dir.join(r"dir\renamed.txt")).unwrap();
    let started = Instant::now();
    loop {
        if common::entry(&fixture, r"dir\renamed.txt").await.is_none() {
            break;
        }
        assert!(
            started.elapsed() < TIMEOUT,
            "the deletion did not reach the index in time"
        );
        assert!(apply_next(&indexer, &fixture, &events, generation).await);
        generation += 1;
    }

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

    // Delete.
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
        (0, 0, 0, 1)
    );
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
        (0, 0, 0, 1)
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
