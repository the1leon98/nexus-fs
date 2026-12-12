//! Full scans of a storage root: breadth-first traversal and batched writes.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use nexus_db::Db;
use nexus_db::repo::entries::{self, EntryKind, IndexState, NewEntry};
use nexus_db::repo::scans::{self, ScanKind, ScanStatus};
use nexus_db::repo::{roots, volumes};
use nexus_filesystem::{
    EntryKind as FsEntryKind, FsError, Links, NormalizedPath, PathKey, RootHandle, ScopedPath,
    natural_sort_key, read_dir, reparse_target, stat, volume_by_id,
};
use nexus_protocol::{FileId, RootId};
use tokio::sync::mpsc::Sender;

use crate::Indexer;
use crate::error::{IndexError, Result};

/// Maximum number of entries that one transaction writes (DATABASE.md 9).
pub(crate) const BATCH_SIZE: usize = 1000;
/// Buffered traversal messages between the blocking scanner and the writer.
const SCAN_BUFFER: usize = 16;

/// Counts while a scan runs.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ScanProgress {
    /// Folders that were written so far, including the root.
    pub folders: u64,
    /// Files that were written so far.
    pub files: u64,
}

/// Result of a full scan.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ScanSummary {
    /// Identifier of the `scan_runs` row.
    pub scan_id: String,
    /// Folders that were written, including the root.
    pub dirs: u64,
    /// Regular files that were written.
    pub files: u64,
    /// Symlinks, junctions and other reparse points that were written.
    pub links: u64,
    /// Folders that could not be read completely.
    pub errors: u64,
    /// Names that are not valid Unicode and were not indexed.
    pub skipped_names: u64,
    /// Whether the scan stopped because the caller asked for it.
    pub cancelled: bool,
}

/// Metadata of one folder or file, without database identifiers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EntryMeta {
    pub name: String,
    pub name_key: String,
    pub rel_path: String,
    pub rel_path_key: String,
    pub kind: EntryKind,
    pub ext: Option<String>,
    pub size: Option<i64>,
    pub created_at: i64,
    pub modified_at: i64,
    pub attributes: i64,
    pub link_count: i64,
    pub fs_file_id: Option<Vec<u8>>,
    pub reparse_tag: Option<i64>,
    pub reparse_target: Option<String>,
}

impl EntryMeta {
    pub(crate) fn new_entry(
        &self,
        root_id: RootId,
        parent_id: Option<i64>,
        generation: i64,
        indexed_at: i64,
    ) -> NewEntry {
        NewEntry {
            uid: FileId::new(),
            root_id,
            parent_id,
            name: self.name.clone(),
            name_key: self.name_key.clone(),
            rel_path: self.rel_path.clone(),
            rel_path_key: self.rel_path_key.clone(),
            kind: self.kind,
            ext: self.ext.clone(),
            size: self.size,
            created_at: self.created_at,
            modified_at: self.modified_at,
            attributes: self.attributes,
            link_count: self.link_count,
            fs_file_id: self.fs_file_id.clone(),
            reparse_tag: self.reparse_tag,
            reparse_target: self.reparse_target.clone(),
            dir_case_sensitive: false,
            content_hash: None,
            hash_mtime: None,
            index_state: IndexState::Ok,
            index_error: None,
            scan_generation: generation,
            indexed_at,
            sort_key: natural_sort_key(&self.name),
        }
    }

    /// Whether an existing row already describes exactly this entry.
    ///
    /// The identifier, the generation and the write time are ignored. `content_hash` and
    /// `hash_mtime` are ignored too: `upsert_batch` keeps them when `modified_at` is unchanged and
    /// clears them when it changed, so `modified_at` alone decides.
    pub(crate) fn matches(&self, existing: &NewEntry, parent_id: Option<i64>) -> bool {
        existing.parent_id == parent_id
            && existing.name == self.name
            && existing.name_key == self.name_key
            && existing.rel_path == self.rel_path
            && existing.rel_path_key == self.rel_path_key
            && existing.kind == self.kind
            && existing.ext == self.ext
            && existing.size == self.size
            && existing.created_at == self.created_at
            && existing.modified_at == self.modified_at
            && existing.attributes == self.attributes
            && existing.link_count == self.link_count
            && existing.fs_file_id == self.fs_file_id
            && existing.reparse_tag == self.reparse_tag
            && existing.reparse_target == self.reparse_target
            && !existing.dir_case_sensitive
            && existing.index_state == IndexState::Ok
            && existing.index_error.is_none()
    }
}

/// One folder with its direct children, as read from disk.
#[derive(Debug)]
pub(crate) struct ScannedFolder {
    pub entry: EntryMeta,
    pub children: Vec<EntryMeta>,
    pub read_error: Option<String>,
    pub skipped_names: u64,
}

/// Messages from the blocking scanner to the asynchronous writer.
pub(crate) enum ScanMessage {
    Folder(Box<ScannedFolder>),
    Cancelled,
    Done,
}

/// The parts of a root that a scan needs.
pub(crate) struct RootContext {
    pub handle: RootHandle,
    pub supports_file_ids: bool,
}

/// Opens the root folder.
///
/// The mount point is determined from the volume as it is attached **now**: the stored
/// `last_mount_point` can be outdated after a drive letter changed, and another volume may use that
/// letter in the meantime. File-ID support comes from the database row.
pub(crate) async fn open_root(db: &Db, root: &roots::StorageRoot) -> Result<RootContext> {
    let mut conn = db.read().await?;
    let volume = volumes::get(&mut conn, &root.volume_id).await?;
    drop(conn);
    let volume = volume.ok_or_else(|| IndexError::VolumeUnavailable(root.volume_id.clone()))?;
    let volume_id = root.volume_id.clone();
    let rel_path = root.rel_path.clone();
    let root_id = root.root_id.to_string();
    let handle = tokio::task::spawn_blocking(move || {
        let info = volume_by_id(&volume_id)
            .map_err(|_| IndexError::VolumeUnavailable(volume_id.clone()))?;
        // Drive letters are preferred over folders, as in the core.
        let mount = info
            .mount_points
            .iter()
            .min_by_key(|mount| mount.len())
            .ok_or(IndexError::NoMountPoint(root_id))?;
        Ok::<_, IndexError>(RootHandle::open(&root_path(mount, &rel_path)?)?)
    })
    .await??;
    Ok(RootContext {
        handle,
        supports_file_ids: volume.supports_file_ids,
    })
}

fn root_path(mount: &str, rel_path: &str) -> Result<NormalizedPath> {
    let mount = mount.trim_end_matches('\\');
    let rel_path = rel_path.trim_matches('\\');
    let text = if rel_path.is_empty() {
        format!("{mount}\\")
    } else {
        format!("{mount}\\{rel_path}")
    };
    Ok(NormalizedPath::parse(&text).map_err(FsError::from)?)
}

/// Reads one folder's direct children. Links are returned as entries and never entered.
pub(crate) struct FolderListing {
    pub children: Vec<EntryMeta>,
    pub dirs: Vec<(EntryMeta, ScopedPath)>,
    pub read_error: Option<String>,
    pub skipped_names: u64,
    pub cancelled: bool,
}

pub(crate) fn read_folder(
    root: &RootHandle,
    folder: &ScopedPath,
    folder_meta: &EntryMeta,
    supports_file_ids: bool,
    cancel: &AtomicBool,
) -> FolderListing {
    let mut listing = FolderListing {
        children: Vec::new(),
        dirs: Vec::new(),
        read_error: None,
        skipped_names: 0,
        cancelled: false,
    };
    let entries = match read_dir(folder) {
        Ok(entries) => entries,
        Err(error) => {
            listing.read_error = Some(IndexError::code(&error));
            return listing;
        }
    };
    for item in entries {
        if cancel.load(Ordering::Relaxed) {
            listing.cancelled = true;
            break;
        }
        match item {
            Ok(raw) => {
                let child = match root.child(folder, &raw.name) {
                    Ok(child) => child,
                    Err(error) => {
                        listing.read_error = Some(IndexError::code(&error));
                        break;
                    }
                };
                let rel_path = join_rel_path(&folder_meta.rel_path, &raw.name);
                let meta = match meta_for(&child, &rel_path, &raw.name, supports_file_ids) {
                    Ok(meta) => meta,
                    Err(error) => {
                        listing.read_error = Some(IndexError::code(&error));
                        break;
                    }
                };
                if meta.kind == EntryKind::Dir {
                    listing.dirs.push((meta.clone(), child));
                }
                listing.children.push(meta);
            }
            Err(FsError::NameNotUnicode) => listing.skipped_names += 1,
            Err(error) => {
                listing.read_error = Some(IndexError::code(&error));
                break;
            }
        }
    }
    if listing.read_error.is_some() {
        // The folder was not read completely (DATABASE.md 11): keep the old children untouched.
        listing.children.clear();
        listing.dirs.clear();
    }
    listing
}

/// Walks the tree breadth-first starting at `folder` and sends one message per folder.
pub(crate) fn traverse_from(
    root: &RootHandle,
    folder: ScopedPath,
    folder_meta: EntryMeta,
    supports_file_ids: bool,
    cancel: &AtomicBool,
    sender: &Sender<ScanMessage>,
) {
    let mut queue = VecDeque::from([(folder_meta, folder)]);
    while let Some((meta, handle)) = queue.pop_front() {
        if cancel.load(Ordering::Relaxed) {
            let _ = sender.blocking_send(ScanMessage::Cancelled);
            return;
        }
        let listing = read_folder(root, &handle, &meta, supports_file_ids, cancel);
        if listing.cancelled {
            let _ = sender.blocking_send(ScanMessage::Cancelled);
            return;
        }
        queue.extend(listing.dirs);
        let message = ScanMessage::Folder(Box::new(ScannedFolder {
            entry: meta,
            children: listing.children,
            read_error: listing.read_error,
            skipped_names: listing.skipped_names,
        }));
        if sender.blocking_send(message).is_err() {
            return;
        }
    }
    let _ = sender.blocking_send(ScanMessage::Done);
}

fn traverse(
    root: RootHandle,
    supports_file_ids: bool,
    cancel: &AtomicBool,
    sender: &Sender<ScanMessage>,
) {
    let scope = root.scope("", Links::Deny);
    let meta = scope
        .as_ref()
        .ok()
        .and_then(|scope| meta_for(scope, "", "", supports_file_ids).ok());
    let (Some(scope), Some(meta)) = (scope.ok(), meta) else {
        let _ = sender.blocking_send(ScanMessage::Cancelled);
        return;
    };
    traverse_from(&root, scope, meta, supports_file_ids, cancel, sender);
}

pub(crate) fn meta_for(
    path: &ScopedPath,
    rel_path: &str,
    name: &str,
    supports_file_ids: bool,
) -> std::result::Result<EntryMeta, FsError> {
    let metadata = stat(path)?;
    let kind = map_kind(metadata.kind);
    let is_link = matches!(
        metadata.kind,
        FsEntryKind::Symlink | FsEntryKind::Junction | FsEntryKind::ReparseOther
    );
    let target = if is_link { reparse_target(path)? } else { None };
    Ok(EntryMeta {
        name: name.to_owned(),
        name_key: PathKey::of(name).as_str().to_owned(),
        rel_path: rel_path.to_owned(),
        rel_path_key: PathKey::of(rel_path).as_str().to_owned(),
        kind,
        // Folders have no extension; files and links carry theirs so that filtering and the kind
        // sort can happen in SQL (D-137).
        ext: (kind != EntryKind::Dir).then(|| extension(name)).flatten(),
        size: (kind == EntryKind::File).then(|| {
            metadata
                .size
                .map_or(i64::MAX, |size| i64::try_from(size).unwrap_or(i64::MAX))
        }),
        created_at: metadata.created_at,
        modified_at: metadata.modified_at,
        attributes: i64::from(metadata.attributes),
        link_count: i64::from(metadata.link_count),
        fs_file_id: if supports_file_ids {
            metadata.fs_file_id.map(|id| id.to_vec())
        } else {
            None
        },
        reparse_tag: metadata.reparse_tag.map(i64::from),
        reparse_target: target,
    })
}

pub(crate) fn map_kind(kind: FsEntryKind) -> EntryKind {
    match kind {
        FsEntryKind::File => EntryKind::File,
        FsEntryKind::Dir => EntryKind::Dir,
        FsEntryKind::Symlink => EntryKind::Symlink,
        FsEntryKind::Junction => EntryKind::Junction,
        FsEntryKind::ReparseOther => EntryKind::ReparseOther,
    }
}

/// Extension without the dot, lower case, `None` for names such as `.gitignore` and `archive.`.
fn extension(name: &str) -> Option<String> {
    let (stem, extension) = name.rsplit_once('.')?;
    if extension.is_empty() {
        return None;
    }
    // `.gitignore` has no extension; `.config.json` has `json`.
    if stem.is_empty() && !extension.contains('.') {
        return None;
    }
    Some(extension.to_lowercase())
}

fn join_rel_path(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_owned()
    } else {
        format!("{parent}\\{name}")
    }
}

pub(crate) fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| {
            i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX)
        })
}

fn scan_stats(summary: &ScanSummary) -> serde_json::Value {
    serde_json::json!({
        "folders": summary.dirs,
        "files": summary.files,
        "links": summary.links,
        "errors": summary.errors,
        "skipped_names": summary.skipped_names,
        "cancelled": summary.cancelled,
    })
}

impl Indexer {
    /// Indexes every folder and file below `root`.
    ///
    /// Folders are read breadth-first. Each folder's children are written with `generation` in
    /// batches of at most 1000 entries; afterwards the children of an older generation are deleted.
    /// `progress` is called after each folder. Setting `cancel` stops the scan after the folder that
    /// is being read, leaves the index consistent and records `cancelled`.
    ///
    /// # Errors
    /// Fails if the root or its volume is not available. A folder that cannot be read does not fail
    /// the scan; it becomes `stale` instead (DATABASE.md 11).
    pub async fn scan_root<P>(
        &self,
        root: &roots::StorageRoot,
        generation: i64,
        mut progress: P,
        cancel: Arc<AtomicBool>,
    ) -> Result<ScanSummary>
    where
        P: FnMut(ScanProgress),
    {
        let context = open_root(&self.db, root).await?;
        let scan_id = self
            .db
            .write(async |conn| {
                scans::start(conn, root.root_id, generation, ScanKind::Full, now_ms()).await
            })
            .await?;
        let (sender, mut receiver) = tokio::sync::mpsc::channel(SCAN_BUFFER);
        let thread_cancel = Arc::clone(&cancel);
        let task = tokio::task::spawn_blocking(move || {
            traverse(
                context.handle,
                context.supports_file_ids,
                &thread_cancel,
                &sender,
            );
        });

        let mut summary = ScanSummary {
            scan_id: scan_id.clone(),
            ..ScanSummary::default()
        };
        let mut failure = None;
        while let Some(message) = receiver.recv().await {
            match message {
                ScanMessage::Folder(folder) => {
                    match self.apply_folder(root.root_id, generation, &folder).await {
                        Ok(()) => {
                            summary.add_folder(&folder);
                            progress(ScanProgress {
                                folders: summary.dirs,
                                files: summary.files,
                            });
                        }
                        Err(error) => {
                            failure = Some(error);
                            cancel.store(true, Ordering::Relaxed);
                            break;
                        }
                    }
                }
                ScanMessage::Cancelled => {
                    summary.cancelled = true;
                    break;
                }
                ScanMessage::Done => break,
            }
        }
        drop(receiver);
        if let Err(error) = task.await
            && failure.is_none()
        {
            failure = Some(error.into());
        }

        let status = match (&failure, summary.cancelled) {
            (Some(_), _) => ScanStatus::Failed,
            (None, true) => ScanStatus::Cancelled,
            (None, false) => ScanStatus::Succeeded,
        };
        let stats = scan_stats(&summary);
        let finished = self
            .db
            .write(async |conn| scans::finish(conn, &scan_id, status, now_ms(), Some(&stats)).await)
            .await;
        if let Some(error) = failure {
            return Err(error);
        }
        finished?;
        Ok(summary)
    }

    /// Writes one scanned folder.
    async fn apply_folder(
        &self,
        root_id: RootId,
        generation: i64,
        folder: &ScannedFolder,
    ) -> Result<()> {
        let indexed_at = now_ms();
        let parent_id = self
            .folder_id(root_id, generation, &folder.entry, indexed_at)
            .await?;
        if let Some(code) = &folder.read_error {
            self.mark_stale(root_id, &folder.entry.rel_path_key, code, indexed_at)
                .await?;
            return Ok(());
        }

        for chunk in folder.children.chunks(BATCH_SIZE) {
            let batch: Vec<NewEntry> = chunk
                .iter()
                .map(|child| child.new_entry(root_id, Some(parent_id), generation, indexed_at))
                .collect();
            self.db
                .write(async |conn| entries::upsert_batch(conn, &batch).await)
                .await?;
        }
        self.db
            .write(async |conn| entries::delete_older_generation(conn, parent_id, generation).await)
            .await?;
        Ok(())
    }

    /// Returns the `entry_id` of a folder and creates the entry of the root folder if needed.
    async fn folder_id(
        &self,
        root_id: RootId,
        generation: i64,
        entry: &EntryMeta,
        indexed_at: i64,
    ) -> Result<i64> {
        if entry.rel_path.is_empty() {
            let root_entry = entry.new_entry(root_id, None, generation, indexed_at);
            self.db
                .write(async |conn| {
                    entries::upsert_batch(conn, std::slice::from_ref(&root_entry)).await
                })
                .await?;
        }
        let mut conn = self.db.read().await?;
        let found = entries::get_by_rel_path(&mut conn, root_id, &entry.rel_path_key).await?;
        drop(conn);
        found
            .map(|found| found.entry_id)
            .ok_or_else(|| IndexError::FolderUnknown(entry.rel_path.clone()))
    }

    /// Marks a folder whose contents could not be read completely.
    pub(crate) async fn mark_stale(
        &self,
        root_id: RootId,
        rel_path_key: &str,
        code: &str,
        indexed_at: i64,
    ) -> Result<()> {
        let mut conn = self.db.read().await?;
        let existing = entries::get_by_rel_path(&mut conn, root_id, rel_path_key).await?;
        drop(conn);
        let Some(existing) = existing else {
            return Ok(());
        };
        let mut entry = existing.entry;
        entry.index_state = IndexState::Stale;
        entry.index_error = Some(code.to_owned());
        entry.indexed_at = indexed_at;
        self.db
            .write(async |conn| entries::upsert_batch(conn, std::slice::from_ref(&entry)).await)
            .await?;
        Ok(())
    }
}

/// Reads all folders below `root` into memory. Used by the reconciliation, which needs the whole
/// tree before it decides what moved and what disappeared.
pub(crate) async fn collect_tree(
    context: RootContext,
    cancel: Arc<AtomicBool>,
) -> Result<(Vec<ScannedFolder>, bool)> {
    let (sender, mut receiver) = tokio::sync::mpsc::channel(SCAN_BUFFER);
    let thread_cancel = Arc::clone(&cancel);
    let task = tokio::task::spawn_blocking(move || {
        traverse(
            context.handle,
            context.supports_file_ids,
            &thread_cancel,
            &sender,
        );
    });
    let mut folders = Vec::new();
    let mut cancelled = false;
    while let Some(message) = receiver.recv().await {
        match message {
            ScanMessage::Folder(folder) => folders.push(*folder),
            ScanMessage::Cancelled => {
                cancelled = true;
                break;
            }
            ScanMessage::Done => break,
        }
    }
    drop(receiver);
    task.await?;
    Ok((folders, cancelled))
}

/// Reads one folder and every folder below it into memory.
///
/// Used after NEXUS itself copied a folder tree: the copied folder and its whole content are
/// indexed at once, so opening any of them does not wait for the watcher (S5-10).
pub(crate) async fn collect_subtree(
    context: RootContext,
    rel_path: String,
    cancel: Arc<AtomicBool>,
) -> Result<(Vec<ScannedFolder>, bool)> {
    let (sender, mut receiver) = tokio::sync::mpsc::channel(SCAN_BUFFER);
    let supports_file_ids = context.supports_file_ids;
    let thread_cancel = Arc::clone(&cancel);
    let task = tokio::task::spawn_blocking(move || -> std::result::Result<(), FsError> {
        let handle = context.handle;
        let scope = handle.scope(&rel_path, Links::Deny)?;
        let name = rel_path.rsplit('\\').next().unwrap_or(&rel_path);
        let meta = meta_for(&scope, &rel_path, name, supports_file_ids)?;
        traverse_from(
            &handle,
            scope,
            meta,
            supports_file_ids,
            &thread_cancel,
            &sender,
        );
        Ok(())
    });
    let mut folders = Vec::new();
    let mut cancelled = false;
    while let Some(message) = receiver.recv().await {
        match message {
            ScanMessage::Folder(folder) => folders.push(*folder),
            ScanMessage::Cancelled => {
                cancelled = true;
                break;
            }
            ScanMessage::Done => break,
        }
    }
    drop(receiver);
    task.await??;
    Ok((folders, cancelled))
}

impl ScanSummary {
    /// Adds one scanned folder to the counters.
    pub(crate) fn add_folder(&mut self, folder: &ScannedFolder) {
        self.dirs += 1;
        let files = folder
            .children
            .iter()
            .filter(|child| child.kind == EntryKind::File)
            .count();
        let dirs = folder
            .children
            .iter()
            .filter(|child| child.kind == EntryKind::Dir)
            .count();
        let files = u64::try_from(files).unwrap_or(u64::MAX);
        let dirs = u64::try_from(dirs).unwrap_or(u64::MAX);
        self.files += files;
        self.links += u64::try_from(folder.children.len()).unwrap_or(u64::MAX) - files - dirs;
        self.errors += u64::from(folder.read_error.is_some());
        self.skipped_names += folder.skipped_names;
    }
}

/// Reads the folder entry of `rel_path` or fails.
pub(crate) async fn find_folder_id(db: &Db, root_id: RootId, rel_path_key: &str) -> Result<i64> {
    let mut conn = db.read().await?;
    let found = entries::get_by_rel_path(&mut conn, root_id, rel_path_key).await?;
    drop(conn);
    found
        .map(|found| found.entry_id)
        .ok_or_else(|| IndexError::FolderUnknown(rel_path_key.to_owned()))
}
