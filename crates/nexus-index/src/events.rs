//! Processing of watcher events: re-read what changed (S3-04, D-137).
//!
//! Events are hints, not facts (DATABASE.md 11). An event with a concrete path never changes an
//! entry on its own: the path is read again and compared with the index. A file or link is compared
//! as that single entry; folders, unreadable folders, lost events ([`FsEvent::Overflow`]) or a burst
//! over many paths lead to one comparison of the folder or of the whole root.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::Receiver;

use nexus_db::repo::entries::{self, EntryKind};
use nexus_db::repo::roots::StorageRoot;
use nexus_filesystem::{FsError, FsEvent, PathKey, Watcher};

use crate::reconcile::{EntryInspection, EntryOutcome, parent_of};
use crate::scan::open_root;
use crate::{IndexError, Indexer, Result};

/// More paths than this in one burst are cheaper to compare as a whole root.
///
/// ASSUMPTION: the value is a heuristic; correctness does not depend on it, only speed.
const MAX_WATCH_PATHS: usize = 100;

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
    /// Paths whose deletion waits for the grace period (D-140). Feed them to
    /// [`Indexer::apply_pending_deletes`] after the grace period.
    pub pending_deletes: Vec<String>,
    /// Folders that could not be read completely.
    pub errors: u64,
    /// Files whose content changed, relative to the root, so only those need a new content run.
    pub files: Vec<String>,
    /// Whether a whole folder was compared, so the content of unknown files may have changed.
    pub content_reconcile: bool,
}

impl EventSummary {
    fn count(&mut self, summary: &crate::ReconcileSummary) {
        self.inserted += summary.inserted;
        self.updated += summary.updated;
        self.moved += summary.moved;
        self.deleted += summary.deleted;
        self.errors += summary.errors;
        self.pending_deletes
            .extend(summary.pending_deletes.iter().cloned());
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

    /// Compares the paths or folders that the events point at with the index.
    ///
    /// Lost events or more than [`MAX_WATCH_PATHS`] affected paths cause one comparison of the
    /// whole root. Paths that need it (folders, unreadable or unknown parents) are compared as
    /// their folder.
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

        let paths = affected_paths(events);
        // A burst of many paths is cheaper to compare as folders. One operation on 100 entries
        // (a move) names 200 paths but only two folders; comparing those folders costs as much as
        // the operation itself, comparing the whole root costs as much as the storage area
        // (BUG-005). Only a burst across many folders still needs the whole root.
        let parents: BTreeSet<String> = paths.iter().map(|path| parent_of(path)).collect();
        let mut bulk = false;
        if paths.len() > MAX_WATCH_PATHS {
            if parents.len() > MAX_WATCH_PATHS {
                return self.reconcile_whole_root(root, generation).await;
            }
            bulk = true;
        }

        let context = Arc::new(open_root(&self.db, root).await?);
        let supports_file_ids = context.supports_file_ids;
        let mut summary = EventSummary::default();
        let mut folders = BTreeSet::new();
        let mut fallback: BTreeSet<String> = if bulk { parents } else { BTreeSet::new() };

        // Read every path first, then apply the existing entries before the missing ones: a rename
        // must find the old entry by its file ID before the old path is deleted. A bulk of paths is
        // compared per folder instead, so no single path has to be read.
        let mut inspected = Vec::with_capacity(paths.len());
        for path in if bulk {
            Vec::new()
        } else {
            paths.into_iter().collect()
        } {
            let inspection = self.inspect_path(&context, &path).await?;
            let rank = match &inspection {
                EntryInspection::Entry(_) => 0,
                EntryInspection::Missing => 1,
                EntryInspection::NeedsFolder(_) => 2,
            };
            inspected.push((rank, path, inspection));
        }
        inspected.sort_by(|left, right| left.0.cmp(&right.0).then_with(|| left.1.cmp(&right.1)));
        for (_, path, inspection) in inspected {
            let is_file = matches!(
                &inspection,
                EntryInspection::Entry(meta) if meta.kind == EntryKind::File
            );
            let mut changed = crate::ReconcileSummary::default();
            match self
                .apply_entry(
                    root.root_id,
                    &path,
                    inspection,
                    generation,
                    supports_file_ids,
                    &mut changed,
                )
                .await?
            {
                EntryOutcome::Unchanged => {}
                EntryOutcome::Changed => {
                    summary.count(&changed);
                    folders.insert(parent_of(&path));
                    if is_file {
                        summary.files.push(path);
                    }
                }
                EntryOutcome::NeedsFolder(folder) => {
                    fallback.insert(folder);
                }
                EntryOutcome::DeferredDelete => {
                    summary.pending_deletes.push(path);
                }
            }
        }

        // Folders are compared shallow first, so a parent is in the index before its child folder.
        let mut ordered: Vec<String> = fallback.into_iter().collect();
        ordered.sort_by_key(|path| (path.matches('\\').count(), path.clone()));
        for folder in ordered {
            match self.reconcile_dir(root, &folder, generation).await {
                Ok(changed) => {
                    summary.count(&changed);
                    if changed.inserted + changed.updated + changed.moved + changed.deleted > 0 {
                        folders.insert(folder);
                        // The files of a compared folder are not named individually.
                        summary.content_reconcile = true;
                    }
                }
                // The folder vanished before it could be read. Its parent is in this batch too.
                Err(IndexError::FolderUnknown(_)) | Err(IndexError::Fs(FsError::NotFound)) => {}
                Err(error) => return Err(error),
            }
        }
        summary.folders = folders.into_iter().collect();
        Ok(summary)
    }

    /// Applies the deletions that were deferred in [`Indexer::apply_events`] (D-140).
    ///
    /// Every path is read again. A path that is still missing loses its entry only now; a path
    /// that exists again (for example the new name of an unfinished rename) is compared normally;
    /// an entry that was already moved away is left alone.
    ///
    /// # Errors
    /// Fails if the root is not available or the database reports an error.
    pub async fn apply_pending_deletes(
        &self,
        root: &StorageRoot,
        paths: &[String],
        generation: i64,
    ) -> Result<EventSummary> {
        let context = Arc::new(open_root(&self.db, root).await?);
        let supports_file_ids = context.supports_file_ids;
        let mut summary = EventSummary::default();
        let mut folders = BTreeSet::new();
        let mut fallback = BTreeSet::new();

        for path in paths {
            let path = trim(path);
            match self.inspect_path(&context, &path).await? {
                EntryInspection::Missing => {
                    let key = PathKey::of(&path);
                    let mut conn = self.db.read().await?;
                    let existing =
                        entries::get_by_rel_path(&mut conn, root.root_id, key.as_str()).await?;
                    drop(conn);
                    let Some(existing) = existing else {
                        // The entry was moved in the meantime or is already gone.
                        continue;
                    };
                    if existing.entry.kind == EntryKind::Dir {
                        if supports_file_ids && existing.entry.fs_file_id.is_some() {
                            // A missing folder with a stable file ID may have moved into another
                            // parent; delete it only after the grace period (D-140).
                            if self.delete_entry(existing.entry_id).await? {
                                summary.deleted += 1;
                                folders.insert(parent_of(&path));
                            }
                            continue;
                        }
                        // Folders without a stable ID are still handled by the comparison of
                        // their parent (D-140).
                        fallback.insert(parent_of(&path));
                        continue;
                    }
                    if self.delete_entry(existing.entry_id).await? {
                        summary.deleted += 1;
                        folders.insert(parent_of(&path));
                    }
                }
                inspection @ EntryInspection::Entry(_) => {
                    let is_file = matches!(
                        &inspection,
                        EntryInspection::Entry(meta) if meta.kind == EntryKind::File
                    );
                    let mut changed = crate::ReconcileSummary::default();
                    match self
                        .apply_entry(
                            root.root_id,
                            &path,
                            inspection,
                            generation,
                            supports_file_ids,
                            &mut changed,
                        )
                        .await?
                    {
                        EntryOutcome::Unchanged => {}
                        EntryOutcome::Changed => {
                            summary.count(&changed);
                            folders.insert(parent_of(&path));
                            if is_file {
                                summary.files.push(path.clone());
                            }
                        }
                        EntryOutcome::NeedsFolder(folder) => {
                            fallback.insert(folder);
                        }
                        EntryOutcome::DeferredDelete => {}
                    }
                }
                EntryInspection::NeedsFolder(folder) => {
                    fallback.insert(folder);
                }
            }
        }

        // Folders are compared shallow first, so a parent is in the index before its child folder.
        let mut ordered: Vec<String> = fallback.into_iter().collect();
        ordered.sort_by_key(|path| (path.matches('\\').count(), path.clone()));
        for folder in ordered {
            match self.reconcile_dir(root, &folder, generation).await {
                Ok(changed) => {
                    summary.count(&changed);
                    if changed.inserted + changed.updated + changed.moved + changed.deleted > 0 {
                        folders.insert(folder);
                        summary.content_reconcile = true;
                    }
                }
                Err(IndexError::FolderUnknown(_)) | Err(IndexError::Fs(FsError::NotFound)) => {}
                Err(error) => return Err(error),
            }
        }
        summary.folders = folders.into_iter().collect();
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
            content_reconcile: true,
            ..EventSummary::default()
        };
        summary.count(&changed);
        if !summary.is_empty() {
            summary.folders.push(String::new());
        }
        Ok(summary)
    }
}

/// Paths that the events name, without duplicates and without separators at the ends.
fn affected_paths(events: &[FsEvent]) -> BTreeSet<String> {
    let mut paths = BTreeSet::new();
    for event in events {
        match event {
            FsEvent::Created(path) | FsEvent::Modified(path) | FsEvent::Removed(path) => {
                paths.insert(trim(path));
            }
            FsEvent::Renamed { from, to } => {
                paths.insert(trim(from));
                paths.insert(trim(to));
            }
            FsEvent::Overflow { dir } => {
                paths.insert(trim(dir));
            }
        }
    }
    paths
}

fn trim(path: &str) -> String {
    path.trim_matches('\\').to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_of_the_events_are_collected_once() {
        let events = [
            FsEvent::Created(r"a\b\c.txt".to_owned()),
            FsEvent::Modified(r"a\b\c.txt".to_owned()),
            FsEvent::Modified(r"a\b\d.txt".to_owned()),
            FsEvent::Removed("x.txt".to_owned()),
            FsEvent::Renamed {
                from: r"a\b\c.txt".to_owned(),
                to: r"e\f\c.txt".to_owned(),
            },
            FsEvent::Created(r"\g\\".to_owned()),
        ];
        assert_eq!(
            affected_paths(&events).into_iter().collect::<Vec<_>>(),
            [
                r"a\b\c.txt".to_owned(),
                r"a\b\d.txt".to_owned(),
                "e\\f\\c.txt".to_owned(),
                "g".to_owned(),
                "x.txt".to_owned(),
            ]
        );
    }
}
