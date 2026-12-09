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
use nexus_filesystem::{Links, PathKey};
use nexus_protocol::RootId;

use crate::Indexer;
use crate::error::Result;
use crate::scan::{
    BATCH_SIZE, EntryMeta, ScanProgress, ScannedFolder, collect_tree, find_folder_id, meta_for,
    now_ms, open_root, read_folder,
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

    async fn delete_entry(&self, entry_id: i64) -> Result<bool> {
        Ok(self
            .db
            .write(async |conn| entries::delete(conn, entry_id).await)
            .await?)
    }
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
