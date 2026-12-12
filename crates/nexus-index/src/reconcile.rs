//! Reconciliation: compare a root or a single folder with the index and keep identities.
//!
//! The rules are those of DATABASE.md 5: a child first matches by `rel_path_key`, then by
//! `(root_id, fs_file_id)` on volumes with stable file IDs, and is new otherwise. Entries are only
//! deleted after their parent folder was read completely. Unchanged rows are not written at all, so
//! a reconciliation without changes performs zero writes on `file_entries`.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use nexus_db::Db;
use nexus_db::repo::entries::{self, EntrySort, FileEntry, NewEntry, SortOrder};
use nexus_db::repo::roots::StorageRoot;
use nexus_db::repo::scans::{self, ScanKind, ScanStatus};
use nexus_filesystem::{FsError, Links, PathKey, read_dir};
use nexus_protocol::RootId;

use crate::Indexer;
use crate::error::{IndexError, Result};
use crate::scan::{
    BATCH_SIZE, EntryMeta, RootContext, ScanProgress, ScannedFolder, collect_subtree, collect_tree,
    find_folder_id, meta_for, now_ms, open_root, read_folder,
};

/// Result of a reconciliation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReconcileSummary {
    /// Identifier of the `scan_runs` row; `None` for [`Indexer::reconcile_dir`].
    pub scan_id: Option<String>,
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
    /// Missing folders with a stable file ID whose deletion waits for the grace period (D-140).
    pub pending_deletes: Vec<String>,
    /// Names that are not valid Unicode and were not indexed.
    pub skipped_names: u64,
    /// Whether the reconciliation stopped because the caller asked for it.
    pub cancelled: bool,
}

impl Indexer {
    /// Compares a whole root with the index and writes only the differences.
    ///
    /// Used after a restart (DATABASE.md 10) and after a watcher overflow. The run is recorded as
    /// `scan_runs.kind = 'reconcile'`.
    ///
    /// # Errors
    /// Fails if the root or its volume is not available. Unreadable folders become `stale` and keep
    /// their entries.
    pub async fn reconcile_root<P>(
        &self,
        root: &StorageRoot,
        generation: i64,
        mut progress: P,
        cancel: Arc<AtomicBool>,
    ) -> Result<ReconcileSummary>
    where
        P: FnMut(ScanProgress),
    {
        let context = open_root(&self.db, root).await?;
        let supports_file_ids = context.supports_file_ids;
        let scan_id = self
            .db
            .write(async |conn| {
                scans::start(
                    conn,
                    root.root_id,
                    generation,
                    ScanKind::Reconcile,
                    now_ms(),
                )
                .await
            })
            .await?;
        let (folders, cancelled) = collect_tree(context, Arc::clone(&cancel)).await?;
        let mut summary = ReconcileSummary {
            scan_id: Some(scan_id.clone()),
            ..ReconcileSummary::default()
        };
        let status = if cancelled {
            summary.cancelled = true;
            ScanStatus::Cancelled
        } else {
            match self
                .apply_tree(
                    root.root_id,
                    generation,
                    supports_file_ids,
                    &folders,
                    &mut summary,
                    &mut progress,
                )
                .await
            {
                Ok(()) => ScanStatus::Succeeded,
                Err(error) => {
                    let stats = summary_json(&summary);
                    let _ = self
                        .db
                        .write(async |conn| {
                            scans::finish(
                                conn,
                                &scan_id,
                                ScanStatus::Failed,
                                now_ms(),
                                Some(&stats),
                            )
                            .await
                        })
                        .await;
                    return Err(error);
                }
            }
        };
        let stats = summary_json(&summary);
        self.db
            .write(async |conn| scans::finish(conn, &scan_id, status, now_ms(), Some(&stats)).await)
            .await?;
        Ok(summary)
    }

    /// Compares one folder with the index.
    ///
    /// Called for the folder that a watcher event points at. Only the direct children are compared;
    /// a folder that moved away is not deleted here when its file ID still exists somewhere in the
    /// root.
    ///
    /// # Errors
    /// Fails if the folder is not in the index or cannot be opened. An unreadable folder becomes
    /// `stale` and keeps its entries.
    pub async fn reconcile_dir(
        &self,
        root: &StorageRoot,
        rel_path: &str,
        generation: i64,
    ) -> Result<ReconcileSummary> {
        let context = open_root(&self.db, root).await?;
        let supports_file_ids = context.supports_file_ids;
        let rel_path = rel_path.trim_matches('\\').to_owned();
        let folder = tokio::task::spawn_blocking(move || {
            scan_one_folder(&context.handle, &rel_path, supports_file_ids)
        })
        .await??;

        let mut summary = ReconcileSummary::default();
        let mut seen = HashSet::new();
        let mut loaded = HashMap::new();
        self.reconcile_folder(
            root.root_id,
            generation,
            supports_file_ids,
            &folder,
            &mut seen,
            &mut loaded,
            true,
            &mut summary,
        )
        .await?;
        Ok(summary)
    }

    /// Compares one folder and its whole subtree with the index (S5-10).
    ///
    /// Used after NEXUS copied a folder: every folder of the copy is read once, so `files.list`
    /// shows the copied content immediately and does not wait for the watcher (D-137).
    ///
    /// # Errors
    /// Fails if the root is not available or the database reports an error. Unreadable folders
    /// become `stale` and keep their entries.
    pub async fn reconcile_subtree(
        &self,
        root: &StorageRoot,
        rel_path: &str,
        generation: i64,
    ) -> Result<ReconcileSummary> {
        let context = open_root(&self.db, root).await?;
        let supports_file_ids = context.supports_file_ids;
        let rel_path = rel_path.trim_matches('\\').to_owned();
        let cancel = Arc::new(AtomicBool::new(false));
        let (folders, cancelled) = collect_subtree(context, rel_path, cancel).await?;
        let mut summary = ReconcileSummary {
            cancelled,
            ..ReconcileSummary::default()
        };
        let mut progress = |_progress: ScanProgress| {};
        self.apply_tree(
            root.root_id,
            generation,
            supports_file_ids,
            &folders,
            &mut summary,
            &mut progress,
        )
        .await?;
        Ok(summary)
    }

    async fn apply_tree<P>(
        &self,
        root_id: RootId,
        generation: i64,
        supports_file_ids: bool,
        folders: &[ScannedFolder],
        summary: &mut ReconcileSummary,
        progress: &mut P,
    ) -> Result<()>
    where
        P: FnMut(ScanProgress),
    {
        let mut seen = HashSet::new();
        let mut loaded: HashMap<i64, FileEntry> = HashMap::new();
        let mut files_done = 0_u64;
        for (index, folder) in folders.iter().enumerate() {
            self.reconcile_folder(
                root_id,
                generation,
                supports_file_ids,
                folder,
                &mut seen,
                &mut loaded,
                false,
                summary,
            )
            .await?;
            let folders_done = u64::try_from(index).unwrap_or(u64::MAX) + 1;
            files_done += u64::try_from(
                folder
                    .children
                    .iter()
                    .filter(|child| child.kind == entries::EntryKind::File)
                    .count(),
            )
            .unwrap_or(u64::MAX);
            progress(ScanProgress {
                folders: folders_done,
                files: files_done,
            });
        }
        for entry_id in loaded.keys().filter(|id| !seen.contains(id)) {
            if self.delete_entry(*entry_id).await? {
                summary.deleted += 1;
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    async fn reconcile_folder(
        &self,
        root_id: RootId,
        generation: i64,
        supports_file_ids: bool,
        folder: &ScannedFolder,
        seen: &mut HashSet<i64>,
        loaded: &mut HashMap<i64, FileEntry>,
        delete_now: bool,
        summary: &mut ReconcileSummary,
    ) -> Result<()> {
        let indexed_at = now_ms();
        let folder_id = if folder.entry.rel_path.is_empty() {
            self.ensure_root(root_id, generation, folder, indexed_at, summary)
                .await?
        } else {
            find_folder_id(&self.db, root_id, &folder.entry.rel_path_key).await?
        };
        if folder.read_error.is_some() {
            let code = folder.read_error.as_deref().unwrap_or("IO_ERROR");
            self.mark_stale(root_id, &folder.entry.rel_path_key, code, indexed_at)
                .await?;
            summary.errors += 1;
            summary.skipped_names += folder.skipped_names;
            return Ok(());
        }

        let existing = load_children(&self.db, folder_id).await?;
        let mut by_path: HashMap<String, FileEntry> = existing
            .into_iter()
            .map(|entry| {
                loaded.insert(entry.entry_id, entry.clone());
                (entry.entry.rel_path_key.clone(), entry)
            })
            .collect();

        let mut upserts = Vec::new();
        let mut moves = Vec::new();
        for child in &folder.children {
            if let Some(entry) = by_path.remove(&child.rel_path_key) {
                seen.insert(entry.entry_id);
                if !child.matches(&entry.entry, Some(folder_id)) {
                    let mut update =
                        child.new_entry(root_id, Some(folder_id), generation, indexed_at);
                    update.uid = entry.entry.uid;
                    upserts.push(update);
                    summary.updated += 1;
                }
                continue;
            }
            if let Some(moved) = self
                .find_moved(root_id, supports_file_ids, child, seen)
                .await?
            {
                // The old path must not be matched or deleted a second time in this folder.
                by_path.remove(&moved.entry.rel_path_key);
                let mut moved_entry =
                    child.new_entry(root_id, Some(folder_id), generation, indexed_at);
                moved_entry.uid = moved.entry.uid;
                moves.push((moved.entry, moved_entry));
                seen.insert(moved.entry_id);
                summary.moved += 1;
                continue;
            }
            upserts.push(child.new_entry(root_id, Some(folder_id), generation, indexed_at));
            summary.inserted += 1;
        }
        self.apply_folder_changes(root_id, &moves, &upserts).await?;

        if delete_now {
            for entry in by_path.into_values() {
                if seen.contains(&entry.entry_id) {
                    continue;
                }
                // A missing folder with a stable file ID may be the old location of a folder that
                // moves into this one in a later watcher batch (D-140). It is deleted only after
                // the grace period, like a single file.
                if entry.entry.kind == entries::EntryKind::Dir
                    && supports_file_ids
                    && entry.entry.fs_file_id.is_some()
                {
                    summary.pending_deletes.push(entry.entry.rel_path.clone());
                    continue;
                }
                if self
                    .still_exists_elsewhere(root_id, supports_file_ids, &entry)
                    .await?
                {
                    continue;
                }
                if self.delete_entry(entry.entry_id).await? {
                    summary.deleted += 1;
                }
            }
        }
        summary.skipped_names += folder.skipped_names;
        Ok(())
    }

    /// Creates the root folder entry or updates it when its metadata changed.
    async fn ensure_root(
        &self,
        root_id: RootId,
        generation: i64,
        folder: &ScannedFolder,
        indexed_at: i64,
        summary: &mut ReconcileSummary,
    ) -> Result<i64> {
        let mut conn = self.db.read().await?;
        let existing = entries::get_by_rel_path(&mut conn, root_id, "").await?;
        drop(conn);
        if let Some(existing) = existing {
            if folder.entry.matches(&existing.entry, None) {
                return Ok(existing.entry_id);
            }
            let mut update = folder
                .entry
                .new_entry(root_id, None, generation, indexed_at);
            update.uid = existing.entry.uid;
            self.db
                .write(async |conn| {
                    entries::upsert_batch(conn, std::slice::from_ref(&update)).await
                })
                .await?;
            summary.updated += 1;
            return Ok(existing.entry_id);
        }
        let root_entry = folder
            .entry
            .new_entry(root_id, None, generation, indexed_at);
        self.db
            .write(async |conn| {
                entries::upsert_batch(conn, std::slice::from_ref(&root_entry)).await
            })
            .await?;
        summary.inserted += 1;
        find_folder_id(&self.db, root_id, "").await
    }

    /// Looks for the entry of `child` at another path by its file ID.
    async fn find_moved(
        &self,
        root_id: RootId,
        supports_file_ids: bool,
        child: &EntryMeta,
        seen: &HashSet<i64>,
    ) -> Result<Option<FileEntry>> {
        if !supports_file_ids {
            return Ok(None);
        }
        let Some(file_id) = child.fs_file_id.as_deref() else {
            return Ok(None);
        };
        let mut conn = self.db.read().await?;
        let found = entries::get_by_file_id(&mut conn, root_id, file_id).await?;
        drop(conn);
        Ok(found.filter(|entry| {
            !seen.contains(&entry.entry_id) && entry.entry.rel_path_key != child.rel_path_key
        }))
    }

    /// Moves renamed entries in one transaction, then writes the changed and new rows of one folder
    /// in batches.
    ///
    /// All moved rows are first relocated to a unique temporary path. Two entries of the same
    /// folder can exchange their names in a single comparison; moving one directly onto the path of
    /// the other would violate the unique constraint on `(root_id, rel_path_key)`.
    async fn apply_folder_changes(
        &self,
        root_id: RootId,
        moves: &[(NewEntry, NewEntry)],
        upserts: &[NewEntry],
    ) -> Result<()> {
        if !moves.is_empty() {
            self.move_entries(root_id, moves).await?;
        }
        for chunk in upserts.chunks(entries::MAX_BATCH_SIZE) {
            self.db
                .write(async |conn| entries::upsert_batch(conn, chunk).await)
                .await?;
        }
        Ok(())
    }

    /// Moves the stored rows of renamed entries to their new paths in one transaction.
    async fn move_entries(&self, root_id: RootId, moves: &[(NewEntry, NewEntry)]) -> Result<()> {
        self.db
            .write(async |conn| {
                let mut staged = Vec::with_capacity(moves.len());
                for (index, (old, _)) in moves.iter().enumerate() {
                    let temp = format!("~nexus-reconcile-{index}-{}", old.uid);
                    let temp_key = PathKey::of(&temp).as_str().to_owned();
                    entries::move_subtree(
                        conn,
                        root_id,
                        &old.rel_path,
                        &old.rel_path_key,
                        &temp,
                        &temp_key,
                    )
                    .await?;
                    staged.push((temp, temp_key));
                }
                for ((_, new), (temp, temp_key)) in moves.iter().zip(&staged) {
                    entries::move_subtree(
                        conn,
                        root_id,
                        temp,
                        temp_key,
                        &new.rel_path,
                        &new.rel_path_key,
                    )
                    .await?;
                }
                let moved: Vec<NewEntry> = moves.iter().map(|(_, new)| new.clone()).collect();
                entries::upsert_batches(conn, &moved).await
            })
            .await?;
        Ok(())
    }

    /// Whether an entry that disappeared from this folder still exists at another path.
    async fn still_exists_elsewhere(
        &self,
        root_id: RootId,
        supports_file_ids: bool,
        entry: &FileEntry,
    ) -> Result<bool> {
        if !supports_file_ids {
            return Ok(false);
        }
        let Some(file_id) = entry.entry.fs_file_id.as_deref() else {
            return Ok(false);
        };
        let mut conn = self.db.read().await?;
        let found = entries::get_by_file_id(&mut conn, root_id, file_id).await?;
        drop(conn);
        Ok(found.is_some_and(|found| found.entry.rel_path_key != entry.entry.rel_path_key))
    }

    pub(crate) async fn delete_entry(&self, entry_id: i64) -> Result<bool> {
        Ok(self
            .db
            .write(async |conn| entries::delete(conn, entry_id).await)
            .await?)
    }
}

/// What comparing one concrete path did (D-137).
pub(crate) enum EntryOutcome {
    /// The index already described the entry.
    Unchanged,
    /// The index was changed for exactly this entry.
    Changed,
    /// The path needs the comparison of a whole folder, for example because it is a folder.
    NeedsFolder(String),
    /// A missing file with a stable file ID; its deletion waits for the grace period (D-140).
    DeferredDelete,
}

/// What one path looks like on disk (D-137).
pub(crate) enum EntryInspection {
    /// The file or link exists with these values.
    Entry(Box<EntryMeta>),
    /// The path does not exist and the parent folder could be listed.
    Missing,
    /// The path needs a whole folder comparison.
    NeedsFolder(String),
}

impl Indexer {
    /// Reads one concrete path without reading its folder.
    ///
    /// # Errors
    /// Fails if the blocking task panicked or was cancelled.
    pub(crate) async fn inspect_path(
        &self,
        context: &Arc<RootContext>,
        rel_path: &str,
    ) -> Result<EntryInspection> {
        let rel_path = rel_path.trim_matches('\\');
        if rel_path.is_empty() {
            return Ok(EntryInspection::NeedsFolder(String::new()));
        }
        let parent = parent_of(rel_path);
        let name = file_name(rel_path);
        let inspect = Arc::clone(context);
        let path_copy = rel_path.to_owned();
        let inspection = tokio::task::spawn_blocking(move || {
            inspect_entry(&inspect, &path_copy, &parent, &name)
        })
        .await?;
        Ok(inspection)
    }

    /// Applies the comparison of one path that [`Indexer::inspect_path`] read.
    ///
    /// This is the fast path for watcher events (D-137): a file or link is written on its own, a
    /// folder and every error fall back to the comparison of the folder. A missing entry is
    /// deleted only when the parent folder could be listed; an event that lies about a removal
    /// therefore keeps the entry.
    ///
    /// # Errors
    /// Fails if the database reports an error. File system problems become
    /// [`EntryOutcome::NeedsFolder`].
    pub(crate) async fn apply_entry(
        &self,
        root_id: RootId,
        rel_path: &str,
        inspection: EntryInspection,
        generation: i64,
        supports_file_ids: bool,
        summary: &mut ReconcileSummary,
    ) -> Result<EntryOutcome> {
        let rel_path = rel_path.trim_matches('\\');
        let parent = parent_of(rel_path);
        match inspection {
            EntryInspection::NeedsFolder(folder) => Ok(EntryOutcome::NeedsFolder(folder)),
            EntryInspection::Missing => {
                let key = PathKey::of(rel_path);
                let mut conn = self.db.read().await?;
                let existing = entries::get_by_rel_path(&mut conn, root_id, key.as_str()).await?;
                drop(conn);
                let Some(existing) = existing else {
                    return Ok(EntryOutcome::Unchanged);
                };
                // A missing entry with a stable file ID may be the old name of a rename or of a
                // folder move whose new path arrives in a later batch (D-140). Both files and
                // folders are deleted only after the grace period; a folder without a stable ID
                // still needs the comparison of its parent.
                if supports_file_ids && existing.entry.fs_file_id.is_some() {
                    return Ok(EntryOutcome::DeferredDelete);
                }
                if existing.entry.kind == entries::EntryKind::Dir {
                    return Ok(EntryOutcome::NeedsFolder(parent));
                }
                if self.delete_entry(existing.entry_id).await? {
                    summary.deleted += 1;
                }
                Ok(EntryOutcome::Changed)
            }
            EntryInspection::Entry(meta) => {
                if meta.kind == entries::EntryKind::Dir {
                    // A folder that is already indexed is compared itself; only a new folder needs
                    // its parent, so that the parent adds the entry (D-137).
                    let key = PathKey::of(rel_path);
                    let mut conn = self.db.read().await?;
                    let known = entries::get_by_rel_path(&mut conn, root_id, key.as_str())
                        .await?
                        .is_some_and(|known| known.entry.kind == entries::EntryKind::Dir);
                    drop(conn);
                    return Ok(EntryOutcome::NeedsFolder(if known {
                        rel_path.to_owned()
                    } else {
                        parent
                    }));
                }
                let parent_key = PathKey::of(&parent);
                let parent_id = match find_folder_id(&self.db, root_id, parent_key.as_str()).await {
                    Ok(parent_id) => parent_id,
                    Err(IndexError::FolderUnknown(_)) => {
                        return Ok(EntryOutcome::NeedsFolder(parent));
                    }
                    Err(error) => return Err(error),
                };
                let key = PathKey::of(rel_path);
                let mut conn = self.db.read().await?;
                let existing = entries::get_by_rel_path(&mut conn, root_id, key.as_str()).await?;
                drop(conn);
                let indexed_at = now_ms();
                if let Some(existing) = existing {
                    if meta.matches(&existing.entry, Some(parent_id)) {
                        return Ok(EntryOutcome::Unchanged);
                    }
                    let mut update =
                        meta.new_entry(root_id, Some(parent_id), generation, indexed_at);
                    update.uid = existing.entry.uid;
                    self.db
                        .write(async |conn| {
                            entries::upsert_batch(conn, std::slice::from_ref(&update)).await
                        })
                        .await?;
                    summary.updated += 1;
                    return Ok(EntryOutcome::Changed);
                }
                let mut new = meta.new_entry(root_id, Some(parent_id), generation, indexed_at);
                if let Some(moved) = self
                    .find_moved(root_id, supports_file_ids, &meta, &HashSet::new())
                    .await?
                {
                    new.uid = moved.entry.uid;
                    self.move_entries(root_id, &[(moved.entry, new)]).await?;
                    summary.moved += 1;
                } else {
                    self.db
                        .write(async |conn| {
                            entries::upsert_batch(conn, std::slice::from_ref(&new)).await
                        })
                        .await?;
                    summary.inserted += 1;
                }
                Ok(EntryOutcome::Changed)
            }
        }
    }
}

/// Reads one path without following links.
fn inspect_entry(
    context: &RootContext,
    rel_path: &str,
    parent_rel: &str,
    name: &str,
) -> EntryInspection {
    let handle = &context.handle;
    let parent = match handle.scope(parent_rel, Links::Deny) {
        Ok(parent) => parent,
        Err(FsError::NotFound) if !parent_rel.is_empty() => {
            return EntryInspection::NeedsFolder(parent_of(parent_rel));
        }
        Err(_) => return EntryInspection::NeedsFolder(parent_rel.to_owned()),
    };
    match handle.child(&parent, name) {
        Ok(child) => match meta_for(&child, rel_path, name, context.supports_file_ids) {
            Ok(meta) => EntryInspection::Entry(Box::new(meta)),
            Err(_) => EntryInspection::NeedsFolder(parent_rel.to_owned()),
        },
        // Deleting needs a readable parent folder (D-137). It is checked only here: listing a
        // large folder for every event would cost far more than the event itself.
        Err(FsError::NotFound) if read_dir(&parent).is_ok() => EntryInspection::Missing,
        Err(_) => EntryInspection::NeedsFolder(parent_rel.to_owned()),
    }
}

/// The folder above `rel_path`; empty for entries directly below the root.
pub(crate) fn parent_of(rel_path: &str) -> String {
    rel_path
        .rsplit_once('\\')
        .map_or_else(String::new, |(parent, _)| parent.to_owned())
}

/// The last segment of `rel_path`.
fn file_name(rel_path: &str) -> String {
    rel_path
        .rsplit_once('\\')
        .map_or_else(|| rel_path.to_owned(), |(_, name)| name.to_owned())
}

/// Reads a single folder without descending into it.
fn scan_one_folder(
    root: &nexus_filesystem::RootHandle,
    rel_path: &str,
    supports_file_ids: bool,
) -> std::result::Result<ScannedFolder, nexus_filesystem::FsError> {
    let scope = root.scope(rel_path, Links::Deny)?;
    let name = rel_path.rsplit('\\').next().unwrap_or_default();
    let meta = meta_for(&scope, rel_path, name, supports_file_ids)?;
    let cancel = AtomicBool::new(false);
    let listing = read_folder(root, &scope, &meta, supports_file_ids, &cancel);
    Ok(ScannedFolder {
        entry: meta,
        children: listing.children,
        read_error: listing.read_error,
        skipped_names: listing.skipped_names,
    })
}

async fn load_children(db: &Db, parent_id: i64) -> Result<Vec<FileEntry>> {
    let mut conn = db.read().await?;
    let mut children = Vec::new();
    loop {
        let offset = u32::try_from(children.len()).unwrap_or(u32::MAX);
        let page = entries::children(
            &mut conn,
            parent_id,
            EntrySort::Name,
            SortOrder::Asc,
            offset,
            u32::try_from(BATCH_SIZE).unwrap_or(u32::MAX),
        )
        .await?;
        let count = page.len();
        children.extend(page);
        if count < BATCH_SIZE {
            break;
        }
    }
    Ok(children)
}

fn summary_json(summary: &ReconcileSummary) -> serde_json::Value {
    serde_json::json!({
        "inserted": summary.inserted,
        "updated": summary.updated,
        "moved": summary.moved,
        "deleted": summary.deleted,
        "errors": summary.errors,
        "skipped_names": summary.skipped_names,
        "cancelled": summary.cancelled,
    })
}
