//! Processing of watcher events: re-read the folders that changed (S3-04).
//!
//! Events are hints, not facts (DATABASE.md 11). A single event never changes an entry; it only
//! names a folder that [`Indexer::reconcile_dir`] compares with the index. Lost events
//! ([`FsEvent::Overflow`]) or a burst over many folders lead to one comparison of the whole root.

use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Receiver;

use nexus_db::repo::roots::StorageRoot;
use nexus_filesystem::{FsError, FsEvent, Watcher};

use crate::scan::open_root;
use crate::{IndexError, Indexer, Result};

/// More folders than this in one burst are cheaper to compare as a whole root.
///
/// ASSUMPTION: the value is a heuristic; correctness does not depend on it, only speed.
const MAX_WATCH_DIRS: usize = 100;

/// What [`Indexer::apply_events`] changed.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EventSummary {
    /// Whether the whole root was compared instead of single folders.
    pub full_reconcile: bool,
    /// Folders whose content changed, relative to the root. Empty for the root itself.
    pub folders: Vec<String>,
    /// Entries that did not exist before.
    pub inserted: u64,
    /// Entries whose metadata changed at the same path.
    pub updated: u64,
    /// Entries that were recognized by their file ID at a new path.
    pub moved: u64,
    /// Entries that no longer exist.
    pub deleted: u64,
    /// Folders that could not be read completely.
    pub errors: u64,
}

impl EventSummary {
    fn count(&mut self, summary: &crate::ReconcileSummary) {
        self.inserted += summary.inserted;
        self.updated += summary.updated;
        self.moved += summary.moved;
        self.deleted += summary.deleted;
        self.errors += summary.errors;
    }

    fn is_empty(&self) -> bool {
        self.inserted + self.updated + self.moved + self.deleted == 0
    }
}

impl Indexer {
    /// Starts a watcher for `root`.
    ///
    /// The root is opened at its current mount point. The returned receiver is filled in batches
    /// (debounce 200 ms); feed the events to [`Indexer::apply_events`].
    ///
    /// # Errors
    /// Fails if the root or its volume is not available or the platform watcher cannot be created.
    pub async fn watch_root(&self, root: &StorageRoot) -> Result<(Watcher, Receiver<FsEvent>)> {
        let context = open_root(&self.db, root).await?;
        let handle = context.handle;
        let (watcher, receiver) =
            tokio::task::spawn_blocking(move || Watcher::start(&handle)).await??;
        Ok((watcher, receiver))
    }

    /// Compares the folders that the events point at with the index.
    ///
    /// Lost events or more than [`MAX_WATCH_DIRS`] affected folders cause one comparison of the
    /// whole root. Folders that disappeared in the meantime are skipped.
    ///
    /// # Errors
    /// Fails if the root is not available or the database reports an error.
    pub async fn apply_events(
        &self,
        root: &StorageRoot,
        events: &[FsEvent],
        generation: i64,
    ) -> Result<EventSummary> {
        if events
            .iter()
            .any(|event| matches!(event, FsEvent::Overflow { .. }))
        {
            return self.reconcile_whole_root(root, generation).await;
        }

        let mut folders = affected_folders(events);
        folders.sort_by_key(|path| (path.matches('\\').count(), path.clone()));
        if folders.len() > MAX_WATCH_DIRS {
            return self.reconcile_whole_root(root, generation).await;
        }

        let mut summary = EventSummary::default();
        for folder in folders {
            match self.reconcile_dir(root, &folder, generation).await {
                Ok(changed) => {
                    summary.count(&changed);
                    if changed.inserted + changed.updated + changed.moved + changed.deleted > 0 {
                        summary.folders.push(folder);
                    }
                }
                // The folder vanished before it could be read. Its parent is in this batch too.
                Err(IndexError::FolderUnknown(_)) | Err(IndexError::Fs(FsError::NotFound)) => {}
                Err(error) => return Err(error),
            }
        }
        Ok(summary)
    }

    async fn reconcile_whole_root(
        &self,
        root: &StorageRoot,
        generation: i64,
    ) -> Result<EventSummary> {
        let changed = self
            .reconcile_root(root, generation, |_| {}, Arc::new(AtomicBool::new(false)))
            .await?;
        let mut summary = EventSummary {
            full_reconcile: true,
            ..EventSummary::default()
        };
        summary.count(&changed);
        if !summary.is_empty() {
            summary.folders.push(String::new());
        }
        Ok(summary)
    }
}

/// Folders that contain the paths of the events, without duplicates.
fn affected_folders(events: &[FsEvent]) -> Vec<String> {
    let mut folders = std::collections::BTreeSet::new();
    for event in events {
        match event {
            FsEvent::Created(path) | FsEvent::Modified(path) | FsEvent::Removed(path) => {
                folders.insert(parent_of(path));
            }
            FsEvent::Renamed { from, to } => {
                folders.insert(parent_of(from));
                folders.insert(parent_of(to));
            }
            FsEvent::Overflow { dir } => {
                folders.insert(dir.clone());
            }
        }
    }
    folders.into_iter().collect()
}

/// The folder above `rel_path`; empty for entries directly below the root.
fn parent_of(rel_path: &str) -> String {
    rel_path
        .rsplit_once('\\')
        .map_or_else(String::new, |(parent, _)| parent.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_above_the_events_are_collected_once() {
        let events = [
            FsEvent::Created(r"a\b\c.txt".to_owned()),
            FsEvent::Modified(r"a\b\d.txt".to_owned()),
            FsEvent::Removed("x.txt".to_owned()),
            FsEvent::Renamed {
                from: r"a\b\c.txt".to_owned(),
                to: r"e\f\c.txt".to_owned(),
            },
        ];
        assert_eq!(
            affected_folders(&events),
            [String::new(), r"a\b".to_owned(), "e\\f".to_owned()]
        );
    }
}
