//! The change watcher on a real NTFS folder (S3-04).

#![allow(clippy::unwrap_used)]

use std::fs;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};

use nexus_filesystem::{FsEvent, NormalizedPath, RootHandle, Watcher, canonical_dir};
use tempfile::TempDir;

struct Setup {
    root: RootHandle,
    dir: std::path::PathBuf,
    // Last, so the handle is closed before the folder is deleted.
    _temp: TempDir,
}

fn setup() -> Setup {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("root");
    fs::create_dir_all(dir.join("folder")).unwrap();
    let path = NormalizedPath::parse(dir.to_str().unwrap()).unwrap();
    let path = canonical_dir(&path).unwrap();
    Setup {
        root: RootHandle::open(&path).unwrap(),
        dir,
        _temp: temp,
    }
}

/// Waits until `matches` accepted an event or the deadline passed.
fn wait_for(
    events: &std::sync::mpsc::Receiver<FsEvent>,
    timeout: Duration,
    mut matches: impl FnMut(&FsEvent) -> bool,
) -> Option<FsEvent> {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        match events.recv_timeout(Duration::from_millis(100)) {
            Ok(event) => {
                if matches(&event) {
                    return Some(event);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return None,
        }
    }
    None
}

#[test]
fn changes_below_the_root_are_reported_relative_to_it() {
    let setup = setup();
    let (watcher, events) = Watcher::start(&setup.root).unwrap();

    // Create.
    fs::write(setup.dir.join(r"folder\a.txt"), "v1").unwrap();
    let created = wait_for(
        &events,
        Duration::from_secs(3),
        |event| matches!(event, FsEvent::Created(path) if path.eq_ignore_ascii_case(r"folder\a.txt")),
    );
    assert!(created.is_some(), "no create event for folder\\a.txt");

    // Rename.
    fs::rename(
        setup.dir.join(r"folder\a.txt"),
        setup.dir.join(r"folder\b.txt"),
    )
    .unwrap();
    let renamed = wait_for(&events, Duration::from_secs(3), |event| match event {
        FsEvent::Renamed { from, to } => {
            from.eq_ignore_ascii_case(r"folder\a.txt") && to.eq_ignore_ascii_case(r"folder\b.txt")
        }
        FsEvent::Created(path) | FsEvent::Modified(path) | FsEvent::Removed(path) => {
            path.eq_ignore_ascii_case(r"folder\b.txt")
        }
        FsEvent::Overflow { .. } => false,
    });
    assert!(renamed.is_some(), "no event for the renamed file");

    // Delete.
    fs::remove_file(setup.dir.join(r"folder\b.txt")).unwrap();
    let removed = wait_for(
        &events,
        Duration::from_secs(3),
        |event| matches!(event, FsEvent::Removed(path) if path.eq_ignore_ascii_case(r"folder\b.txt")),
    );
    assert!(removed.is_some(), "no remove event for folder\\b.txt");

    watcher.stop();
    // The relay thread ended, so the sender of the channel is gone.
    assert!(matches!(
        events.recv_timeout(Duration::from_secs(2)),
        Err(RecvTimeoutError::Disconnected)
    ));
}
