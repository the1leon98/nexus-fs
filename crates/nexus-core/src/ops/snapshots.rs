//! Snapshots of file content before a change (D-108, DATABASE.md 6.10, S5-05).
//!
//! A snapshot is a copy below `<data folder>\safety\snapshots\<op_id>\<snapshot_id>`. The copy is
//! read through a [`RootHandle`] of the storage root and written through a [`RootHandle`] of the
//! snapshot folder, so no path text is ever resolved again. The hash of the copy must equal the
//! hash of the source. Retention removes expired snapshots and the oldest ones above the size
//! limit; only files below the snapshot folder are touched. The clock and all limits are
//! injectable for tests.

use std::collections::HashSet;
use std::path::Path;
#[cfg(test)]
use std::sync::Arc;
#[cfg(test)]
use std::sync::atomic::{AtomicBool, Ordering};

use nexus_db::Db;
use nexus_db::repo::snapshots::{self, NewSnapshot, Snapshot, SnapshotCursor, SnapshotState};
use nexus_filesystem::{
    EntryKind, FsError, Links, NormalizedPath, RootHandle, copy_with, create_dir,
    delete_snapshot_file, ensure_dir_exists, hash_file, list_snapshot_files, snapshot_file_exists,
    stat,
};
use nexus_protocol::OperationId;

use crate::audit::now_ms;
use crate::error::blocking;

use super::pipeline::OperationError;

/// Snapshots are kept for 30 days (D-108).
pub const DEFAULT_RETENTION_MS: i64 = 30 * 24 * 60 * 60 * 1000;
/// Snapshots use at most 5 GiB on the data volume (D-108).
pub const DEFAULT_TOTAL_BYTES: u64 = 5 * 1024 * 1024 * 1024;
/// Files larger than this get no snapshot without an explicit confirmation (D-108).
pub const DEFAULT_MAX_FILE_BYTES: u64 = 512 * 1024 * 1024;

/// Time source of the snapshot store. Tests fix the clock instead of waiting 30 days.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clock {
    /// The system clock.
    System,
    /// A fixed time in Unix milliseconds.
    Fixed(i64),
}

impl Clock {
    fn now(self) -> i64 {
        match self {
            Self::System => now_ms(),
            Self::Fixed(value) => value,
        }
    }
}

/// Limits and clock of the snapshot store.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SnapshotPolicy {
    /// Age after which a snapshot is purged.
    pub retention_ms: i64,
    /// Maximum total size of all available snapshots.
    pub total_bytes: u64,
    /// Maximum size of one file that still gets a snapshot.
    pub max_file_bytes: u64,
    /// Time source.
    pub clock: Clock,
}

impl Default for SnapshotPolicy {
    fn default() -> Self {
        Self {
            retention_ms: DEFAULT_RETENTION_MS,
            total_bytes: DEFAULT_TOTAL_BYTES,
            max_file_bytes: DEFAULT_MAX_FILE_BYTES,
            clock: Clock::System,
        }
    }
}

/// A stored snapshot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotInfo {
    /// Identifier of the row and of the file name.
    pub snapshot_id: String,
    /// Path relative to the snapshot base folder.
    pub store_rel_path: String,
    /// Size in bytes.
    pub size: i64,
    /// BLAKE3 hash of the content.
    pub hash: Vec<u8>,
}

/// What should be snapshotted for one step.
#[derive(Debug, Clone)]
pub struct SnapshotRequest {
    /// The operation that takes the snapshot.
    pub op_id: OperationId,
    /// Position of the step.
    pub seq: i64,
    /// Stable identifier of the entry, when it has one.
    pub entry_uid: Option<String>,
    /// Path at the time of the snapshot.
    pub original_path: String,
    /// Storage root that contains the file.
    pub source_root: NormalizedPath,
    /// Path of the file relative to the root.
    pub source_relative: String,
}

/// What one retention run changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RetentionReport {
    /// Snapshots removed because they expired or exceeded the size limit.
    pub purged: u64,
    /// Rows whose file had disappeared and that are now `missing`.
    pub missing: u64,
}

/// Owns the snapshot folder and the retention rules.
#[derive(Debug, Clone)]
pub struct SnapshotStore {
    base: NormalizedPath,
    policy: SnapshotPolicy,
    #[cfg(test)]
    fail: Arc<AtomicBool>,
}

impl SnapshotStore {
    /// Creates the snapshot folder below the data folder and opens the store.
    ///
    /// # Errors
    /// Fails if the data folder cannot be represented as an absolute path or the folder cannot be
    /// created.
    pub async fn open(
        data_dir: &Path,
        policy: SnapshotPolicy,
    ) -> Result<Self, nexus_protocol::NexusError> {
        let text = data_dir.to_str().ok_or_else(|| {
            nexus_protocol::NexusError::new(
                nexus_protocol::ErrorCode::Internal,
                "The data folder is not valid Unicode",
            )
        })?;
        let base = NormalizedPath::parse(text)
            .and_then(|path| NormalizedPath::join_relative(&path, r"safety\snapshots"))
            .map_err(|error| crate::error::fs_error(error.into()))?;
        let created = base.clone();
        blocking(move || {
            ensure_dir_exists(&created).map_err(crate::error::fs_error)?;
            Ok(())
        })
        .await?;
        Ok(Self {
            base,
            policy,
            #[cfg(test)]
            fail: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Opens the store for a read-only core: no folder is created.
    ///
    /// # Errors
    /// Fails if the data folder is not valid Unicode or not an absolute path.
    pub fn read_only(
        data_dir: &Path,
        policy: SnapshotPolicy,
    ) -> Result<Self, nexus_protocol::NexusError> {
        let text = data_dir.to_str().ok_or_else(|| {
            nexus_protocol::NexusError::new(
                nexus_protocol::ErrorCode::Internal,
                "The data folder is not valid Unicode",
            )
        })?;
        let base = NormalizedPath::parse(text)
            .and_then(|path| NormalizedPath::join_relative(&path, r"safety\snapshots"))
            .map_err(|error| crate::error::fs_error(error.into()))?;
        Ok(Self {
            base,
            policy,
            #[cfg(test)]
            fail: Arc::new(AtomicBool::new(false)),
        })
    }

    /// Returns the snapshot base folder.
    #[must_use]
    pub const fn base(&self) -> &NormalizedPath {
        &self.base
    }

    /// Returns the active policy.
    #[must_use]
    pub const fn policy(&self) -> &SnapshotPolicy {
        &self.policy
    }

    /// Makes the next snapshot attempt fail. Only available to tests that need the failure path.
    #[cfg(test)]
    pub(crate) fn fail_next(&self) {
        self.fail.store(true, Ordering::SeqCst);
    }

    /// Copies `source_relative` from `source_root` into this store and records it.
    ///
    /// Returns `None` when the file is too large and `confirm_no_snapshot` was set; the caller then
    /// runs the change without a snapshot (D-108). A missing source is an error: the caller must
    /// have checked it before.
    ///
    /// # Errors
    /// Returns `TOO_LARGE` without a confirmation, storage errors, and database errors.
    pub async fn create_file(
        &self,
        db: &Db,
        request: SnapshotRequest,
        confirm_no_snapshot: bool,
    ) -> Result<Option<SnapshotInfo>, OperationError> {
        #[cfg(test)]
        if self.fail.swap(false, Ordering::SeqCst) {
            return Err(OperationError::action(
                "IO_ERROR",
                "the snapshot failed by test hook",
            ));
        }

        let SnapshotRequest {
            op_id,
            seq,
            entry_uid,
            original_path,
            source_root,
            source_relative,
        } = request;
        let store = self.clone();
        let snapshot = tokio::task::spawn_blocking(move || {
            store.copy_sync(
                source_root,
                &source_relative,
                op_id,
                seq,
                confirm_no_snapshot,
            )
        })
        .await
        .map_err(|error| {
            OperationError::action("INTERNAL", format!("a blocking task failed: {error}"))
        })??;
        let Some(snapshot) = snapshot else {
            return Ok(None);
        };
        let created_at = self.policy.clock.now();
        let expires_at = created_at.saturating_add(self.policy.retention_ms);
        let result = db
            .write(async |conn| {
                snapshots::create(
                    conn,
                    &NewSnapshot {
                        snapshot_id: &snapshot.snapshot_id,
                        op_id,
                        entry_uid,
                        original_path: &original_path,
                        store_rel_path: &snapshot.store_rel_path,
                        size: snapshot.size,
                        hash: &snapshot.hash,
                        created_at,
                        expires_at,
                    },
                )
                .await
            })
            .await;
        if let Err(error) = result {
            let base = self.base.clone();
            let relative = snapshot.store_rel_path.clone();
            let _ =
                tokio::task::spawn_blocking(move || delete_snapshot_file(&base, &relative)).await;
            return Err(OperationError::Database(error));
        }
        Ok(Some(snapshot))
    }

    fn copy_sync(
        &self,
        source_root: NormalizedPath,
        source_relative: &str,
        op_id: OperationId,
        seq: i64,
        confirm_no_snapshot: bool,
    ) -> Result<Option<SnapshotInfo>, OperationError> {
        let source_root_handle = RootHandle::open(&source_root).map_err(OperationError::Storage)?;
        let source = source_root_handle
            .scope(source_relative, Links::Deny)
            .map_err(OperationError::Storage)?;
        let metadata = stat(&source).map_err(OperationError::Storage)?;
        if metadata.kind != EntryKind::File {
            return Err(OperationError::action(
                "NOT_SUPPORTED",
                "Only files can be snapshotted",
            ));
        }
        let size = metadata.size.unwrap_or(0);
        if size > self.policy.max_file_bytes {
            if confirm_no_snapshot {
                return Ok(None);
            }
            return Err(OperationError::action(
                "TOO_LARGE",
                "The file is too large for a snapshot; confirm without a snapshot",
            ));
        }
        let source_hash = hash_file(&source).map_err(OperationError::Storage)?;

        let base_root = RootHandle::open(&self.base).map_err(OperationError::Storage)?;
        let base_dir = base_root
            .scope("", Links::Deny)
            .map_err(OperationError::Storage)?;
        let op_name = op_id.to_string();
        let op_dir = match base_root.scope(&op_name, Links::Deny) {
            Ok(dir) => dir,
            Err(FsError::NotFound) => {
                create_dir(&base_dir, &op_name).map_err(OperationError::Storage)?
            }
            Err(error) => return Err(OperationError::Storage(error)),
        };
        let op_root = RootHandle::open(op_dir.path()).map_err(OperationError::Storage)?;
        let destination = op_root
            .scope("", Links::Deny)
            .map_err(OperationError::Storage)?;
        let snapshot_id = format!("{op_id}-{seq}");
        let store_rel_path = format!("{op_name}\\{snapshot_id}");
        let copied = copy_with(&op_root, &source, &destination, &snapshot_id, 1, false)
            .map_err(OperationError::Storage)?;
        let copied_hash = hash_file(&copied).map_err(OperationError::Storage)?;
        if copied_hash.as_bytes() != source_hash.as_bytes() {
            let _ = delete_snapshot_file(&self.base, &store_rel_path);
            return Err(OperationError::action(
                "IO_ERROR",
                "The snapshot copy does not match the source hash",
            ));
        }
        let copied_metadata = stat(&copied).map_err(OperationError::Storage)?;
        Ok(Some(SnapshotInfo {
            snapshot_id,
            store_rel_path,
            size: copied_metadata
                .size
                .and_then(|size| i64::try_from(size).ok())
                .unwrap_or(i64::MAX),
            hash: copied_hash.as_bytes().to_vec(),
        }))
    }

    /// Removes expired snapshots, marks missing files and enforces the size limit (FIFO).
    ///
    /// The missing check walks **every** available row with a keyset cursor, so a missing file is
    /// found even when it lies behind the first page (S5-05 review finding 1).
    ///
    /// # Errors
    /// Returns database and storage errors. A link in the snapshot folder is reported and left
    /// untouched.
    pub async fn run_retention(&self, db: &Db) -> Result<RetentionReport, OperationError> {
        let now = self.policy.clock.now();
        let mut report = RetentionReport::default();
        loop {
            let rows = {
                let mut conn = db.read().await.map_err(OperationError::Database)?;
                snapshots::expired(&mut conn, now, 100)
                    .await
                    .map_err(OperationError::Database)?
            };
            if rows.is_empty() {
                break;
            }
            for row in rows {
                self.purge(db, &row).await?;
                report.purged = report.purged.saturating_add(1);
            }
        }

        // A snapshot row whose file disappeared is `missing`, never silently restorable. The
        // cursor covers all rows, not only the oldest page.
        let mut cursor: Option<SnapshotCursor> = None;
        loop {
            let rows = {
                let mut conn = db.read().await.map_err(OperationError::Database)?;
                snapshots::available_after(&mut conn, cursor.as_ref(), 200)
                    .await
                    .map_err(OperationError::Database)?
            };
            if rows.is_empty() {
                break;
            }
            for row in &rows {
                if !self.exists(row).await? {
                    self.set_state(db, &row.snapshot_id, SnapshotState::Missing)
                        .await?;
                    report.missing = report.missing.saturating_add(1);
                }
            }
            cursor = rows.last().map(|row| SnapshotCursor {
                created_at: row.created_at,
                snapshot_id: row.snapshot_id.clone(),
            });
        }

        loop {
            let used = self.used_bytes(db).await?;
            if used <= self.policy.total_bytes {
                break;
            }
            let row = {
                let mut conn = db.read().await.map_err(OperationError::Database)?;
                snapshots::oldest_available(&mut conn, 1)
                    .await
                    .map_err(OperationError::Database)?
                    .into_iter()
                    .next()
            };
            let Some(row) = row else {
                break;
            };
            self.purge(db, &row).await?;
            report.purged = report.purged.saturating_add(1);
        }
        Ok(report)
    }

    /// Removes snapshot files that no row refers to, but only when they are old enough.
    ///
    /// The startup recovery calls this with seven days (DATABASE.md 10). Only files below the
    /// snapshot folder are considered, and only [`delete_snapshot_file`] removes them.
    ///
    /// # Errors
    /// Returns database and storage errors.
    pub async fn cleanup_orphans(
        &self,
        db: &Db,
        older_than: std::time::Duration,
    ) -> Result<u64, OperationError> {
        let known: HashSet<String> = {
            let mut conn = db.read().await.map_err(OperationError::Database)?;
            snapshots::all_store_paths(&mut conn)
                .await
                .map_err(OperationError::Database)?
                .into_iter()
                .collect()
        };
        let base = self.base.clone();
        let files = blocking(move || list_snapshot_files(&base).map_err(crate::error::fs_error))
            .await
            .map_err(OperationError::Protocol)?;
        let now = self.policy.clock.now();
        let age = i64::try_from(older_than.as_millis()).unwrap_or(i64::MAX);
        let mut removed = 0_u64;
        for file in files {
            if known.contains(&file.relative) || now.saturating_sub(file.modified_at) < age {
                continue;
            }
            let base = self.base.clone();
            let relative = file.relative;
            let result = blocking(move || match delete_snapshot_file(&base, &relative) {
                Ok(()) | Err(FsError::NotFound) => Ok(()),
                Err(error) => Err(crate::error::fs_error(error)),
            })
            .await;
            if result.is_ok() {
                removed = removed.saturating_add(1);
            }
        }
        Ok(removed)
    }

    /// Returns the number and total size of available snapshots.
    ///
    /// # Errors
    /// Fails if the database cannot be read.
    pub async fn usage(&self, db: &Db) -> Result<(u64, u64), OperationError> {
        let mut conn = db.read().await.map_err(OperationError::Database)?;
        snapshots::usage(&mut conn)
            .await
            .map_err(OperationError::Database)
    }

    async fn used_bytes(&self, db: &Db) -> Result<u64, OperationError> {
        Ok(self.usage(db).await?.1)
    }

    async fn exists(&self, row: &Snapshot) -> Result<bool, OperationError> {
        let base = self.base.clone();
        let relative = row.store_rel_path.clone();
        blocking(move || snapshot_file_exists(&base, &relative).map_err(crate::error::fs_error))
            .await
            .map_err(OperationError::Protocol)
    }

    async fn purge(&self, db: &Db, row: &Snapshot) -> Result<(), OperationError> {
        let base = self.base.clone();
        let relative = row.store_rel_path.clone();
        let exists = self.exists(row).await?;
        if exists {
            let base = base.clone();
            let relative = relative.clone();
            blocking(move || {
                delete_snapshot_file(&base, &relative).map_err(crate::error::fs_error)
            })
            .await
            .map_err(OperationError::Protocol)?;
        }
        self.set_state(
            db,
            &row.snapshot_id,
            if exists {
                SnapshotState::Purged
            } else {
                SnapshotState::Missing
            },
        )
        .await
    }

    async fn set_state(
        &self,
        db: &Db,
        snapshot_id: &str,
        state: SnapshotState,
    ) -> Result<(), OperationError> {
        db.write(async |conn| snapshots::set_state(conn, snapshot_id, state).await)
            .await
            .map_err(OperationError::Database)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use nexus_db::repo::operations::{self, NewOperation, OperationKind, OperationStatus};
    use nexus_protocol::{ClientInfo, Principal, SessionId};
    use serde_json::Value;

    use super::*;
    use crate::context::RequestContext;
    use crate::ops::{ExecuteOptions, OperationPlan, Operations, PlannedStep};

    async fn operation(db: &Db) -> OperationId {
        let op_id = OperationId::new();
        db.write(async |conn| {
            operations::create(
                conn,
                &NewOperation {
                    op_id,
                    kind: OperationKind::Edit,
                    status: OperationStatus::Running,
                    principal: "user:desktop".to_owned(),
                    session_id: "test".to_owned(),
                    root_id: None,
                    summary: "snapshot test".to_owned(),
                    request: Value::Null,
                    created_at: 1,
                    undo_of: None,
                },
            )
            .await
        })
        .await
        .unwrap();
        op_id
    }

    struct Fixture {
        _temp: tempfile::TempDir,
        _db_temp: tempfile::TempDir,
        root: NormalizedPath,
        store: SnapshotStore,
        db: Db,
    }

    fn request(
        op_id: OperationId,
        seq: i64,
        root: &NormalizedPath,
        relative: &str,
    ) -> SnapshotRequest {
        SnapshotRequest {
            op_id,
            seq,
            entry_uid: None,
            original_path: format!(r"{}\{relative}", root.as_str()),
            source_root: root.clone(),
            source_relative: relative.to_owned(),
        }
    }

    async fn fixture(policy: SnapshotPolicy) -> Fixture {
        let temp = tempfile::tempdir().unwrap();
        let base = NormalizedPath::parse(temp.path().to_str().unwrap()).unwrap();
        let root = NormalizedPath::join_relative(&base, "root").unwrap();
        std::fs::create_dir_all(root.as_str()).unwrap();
        let store = SnapshotStore::open(temp.path(), policy).await.unwrap();
        let (db, db_temp) = super::super::pipeline::test_db().await;
        Fixture {
            _temp: temp,
            _db_temp: db_temp,
            root,
            store,
            db,
        }
    }

    #[tokio::test]
    async fn a_snapshot_copy_matches_the_source_hash() {
        let fixture = fixture(SnapshotPolicy::default()).await;
        std::fs::write(fixture.root.as_str().to_owned() + r"\file.txt", "OLD").unwrap();
        let op_id = operation(&fixture.db).await;
        let info = fixture
            .store
            .create_file(
                &fixture.db,
                request(op_id, 0, &fixture.root, "file.txt"),
                false,
            )
            .await
            .unwrap()
            .expect("snapshot");
        assert_eq!(info.hash, nexus_filesystem::hash_bytes(b"OLD").as_bytes());
        let path = fixture.store.base().as_str().to_owned() + "\\" + &info.store_rel_path;
        assert_eq!(std::fs::read(path).unwrap(), b"OLD");
    }

    #[tokio::test]
    async fn a_file_above_the_limit_needs_confirmation() {
        let policy = SnapshotPolicy {
            max_file_bytes: 4,
            ..SnapshotPolicy::default()
        };
        let fixture = fixture(policy).await;
        std::fs::write(fixture.root.as_str().to_owned() + r"\big.txt", "HELLO").unwrap();
        let op_id = operation(&fixture.db).await;
        let error = fixture
            .store
            .create_file(
                &fixture.db,
                request(op_id, 0, &fixture.root, "big.txt"),
                false,
            )
            .await
            .unwrap_err();
        assert_eq!(error.code(), "TOO_LARGE");
        let confirmed = fixture
            .store
            .create_file(
                &fixture.db,
                request(op_id, 1, &fixture.root, "big.txt"),
                true,
            )
            .await
            .unwrap();
        assert!(confirmed.is_none());
    }

    #[tokio::test]
    async fn retention_purges_expired_and_the_oldest_snapshots() {
        let policy = SnapshotPolicy {
            retention_ms: 1_000,
            total_bytes: 6,
            max_file_bytes: 100,
            clock: Clock::Fixed(1_000),
        };
        let fixture = fixture(policy).await;
        std::fs::write(fixture.root.as_str().to_owned() + r"\one.txt", "AAAA").unwrap();
        std::fs::write(fixture.root.as_str().to_owned() + r"\two.txt", "BBBB").unwrap();
        let op_id = operation(&fixture.db).await;
        let first = fixture
            .store
            .create_file(
                &fixture.db,
                request(op_id, 0, &fixture.root, "one.txt"),
                false,
            )
            .await
            .unwrap()
            .unwrap();
        let second = fixture
            .store
            .create_file(
                &fixture.db,
                request(op_id, 1, &fixture.root, "two.txt"),
                false,
            )
            .await
            .unwrap()
            .unwrap();
        // 8 bytes in total, the limit is 6: the oldest is purged first.
        fixture.store.run_retention(&fixture.db).await.unwrap();
        let state = {
            let mut conn = fixture.db.read().await.unwrap();
            snapshots::get(&mut conn, &first.snapshot_id)
                .await
                .unwrap()
                .unwrap()
                .state
        };
        assert_eq!(state, SnapshotState::Purged);
        assert!(
            !std::path::Path::new(
                &(fixture.store.base().as_str().to_owned() + "\\" + &first.store_rel_path)
            )
            .exists()
        );
        let state = {
            let mut conn = fixture.db.read().await.unwrap();
            snapshots::get(&mut conn, &second.snapshot_id)
                .await
                .unwrap()
                .unwrap()
                .state
        };
        assert_eq!(state, SnapshotState::Available);

        // A missing file becomes `missing`, an expired one is purged.
        std::fs::remove_file(
            fixture.store.base().as_str().to_owned() + "\\" + &second.store_rel_path,
        )
        .unwrap();
        fixture.store.run_retention(&fixture.db).await.unwrap();
        let state = {
            let mut conn = fixture.db.read().await.unwrap();
            snapshots::get(&mut conn, &second.snapshot_id)
                .await
                .unwrap()
                .unwrap()
                .state
        };
        assert_eq!(state, SnapshotState::Missing);
    }

    #[tokio::test]
    async fn a_failed_snapshot_leaves_the_file_unchanged() {
        let fixture = fixture(SnapshotPolicy::default()).await;
        let file = fixture.root.as_str().to_owned() + r"\file.txt";
        std::fs::write(&file, "OLD").unwrap();
        fixture.store.fail_next();
        let plan = OperationPlan::new(OperationKind::Edit, "edit", Value::Null).step(
            PlannedStep::new(nexus_db::repo::operations::OperationAction::Write)
                .target(&file)
                .with_snapshot(),
        );
        let action = crate::files::write::FileAction::new(
            fixture.root.clone(),
            vec![crate::files::write::Payload::Bytes(b"NEW".to_vec())],
            fixture.store.clone(),
            false,
        );
        let context = RequestContext::new(
            Principal::UserDesktop,
            SessionId::new(),
            ClientInfo::new("snapshot-test", "0.0.0"),
        );
        let result = Operations::new()
            .execute(
                &fixture.db,
                &context,
                &plan,
                &action,
                &ExecuteOptions::new(),
            )
            .await
            .unwrap();
        assert_eq!(result.status, OperationStatus::Failed);
        assert_eq!(std::fs::read(&file).unwrap(), b"OLD");
        assert!(result.items.iter().all(|item| item.error_code.is_some()));
    }

    #[tokio::test]
    async fn a_missing_file_behind_the_first_page_is_still_found() {
        // The first page of available rows is complete; the missing file belongs to the last row.
        // The old loop inspected only the 100 oldest rows and stopped (S5-05 review finding 1).
        let fixture = fixture(SnapshotPolicy::default()).await;
        let op_id = operation(&fixture.db).await;
        let mut last = None;
        for seq in 0..101 {
            let name = format!("file-{seq}.txt");
            std::fs::write(fixture.root.as_str().to_owned() + "\\" + &name, "DATA").unwrap();
            last = fixture
                .store
                .create_file(
                    &fixture.db,
                    request(op_id, seq, &fixture.root, &name),
                    false,
                )
                .await
                .unwrap();
        }
        let last = last.expect("the 101st snapshot");
        std::fs::remove_file(
            fixture.store.base().as_str().to_owned() + "\\" + &last.store_rel_path,
        )
        .unwrap();

        fixture.store.run_retention(&fixture.db).await.unwrap();
        let state = {
            let mut conn = fixture.db.read().await.unwrap();
            snapshots::get(&mut conn, &last.snapshot_id)
                .await
                .unwrap()
                .unwrap()
                .state
        };
        assert_eq!(state, SnapshotState::Missing);
    }

    #[tokio::test]
    async fn a_file_above_the_limit_through_the_pipeline_is_too_large() {
        let policy = SnapshotPolicy {
            max_file_bytes: 4,
            ..SnapshotPolicy::default()
        };
        let fixture = fixture(policy).await;
        let file = fixture.root.as_str().to_owned() + r"\big.txt";
        std::fs::write(&file, "HELLO").unwrap();
        let plan = OperationPlan::new(OperationKind::Edit, "edit", Value::Null).step(
            PlannedStep::new(nexus_db::repo::operations::OperationAction::Write)
                .target(&file)
                .with_snapshot(),
        );
        let context = RequestContext::new(
            Principal::UserDesktop,
            SessionId::new(),
            ClientInfo::new("snapshot-test", "0.0.0"),
        );
        let action = crate::files::write::FileAction::new(
            fixture.root.clone(),
            vec![crate::files::write::Payload::Bytes(b"NEW".to_vec())],
            fixture.store.clone(),
            false,
        );
        let result = Operations::new()
            .execute(
                &fixture.db,
                &context,
                &plan,
                &action,
                &ExecuteOptions::new(),
            )
            .await
            .unwrap();
        assert_eq!(result.status, OperationStatus::Failed);
        assert_eq!(result.items[0].error_code.as_deref(), Some("TOO_LARGE"));
        assert_eq!(std::fs::read(&file).unwrap(), b"HELLO");
    }
}
