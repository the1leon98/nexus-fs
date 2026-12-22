//! The business logic of NEXUS FS.
//!
//! The single entry point is [`Core::handle`]. Its modules cover dispatching, roots, files,
//! operations, safety, permissions, approvals, audit, projects, tags, settings, AI orchestration,
//! events, and path locks.
//!
//! [`Core::start`] opens the database in the folder given by [`CoreConfig`]. The core needs a
//! running Tokio runtime.

#![cfg_attr(test, allow(clippy::unwrap_used))]

// The crash tests of S5-07 use deliberate abort points. A release build must never contain them;
// `scripts/check.ps1` proves that this guard and the feature check work.
#[cfg(all(feature = "fault-injection", not(debug_assertions)))]
compile_error!("the fault-injection feature must not be enabled in a release build");

mod ai;
mod approvals;
mod audit;
mod base64;
pub mod config;
pub mod context;
mod dispatcher;
mod error;
mod events;
mod files;
mod index;
pub mod ops;
mod permissions;
mod projects;
mod rate_limit;
mod recovery;
mod roots;
mod search;
mod settings;
mod tags;
mod ui;

pub use approvals::{Clock, SystemClock, TestClock};
pub use config::CoreConfig;
pub use context::{ClientInfo, Principal, RequestContext};
pub use nexus_ai::{KeyringStore, MemorySecretStore, SecretError, SecretStore, memory_store};
pub use nexus_protocol::{
    Event, IndexStatusInfo, NexusError, RecoveryStatusInfo, Request, Response, SessionId,
    SnapshotStatusInfo, StatusInfo, SystemStatusParams,
};
use tokio::sync::broadcast;

use std::sync::Arc;
use std::time::{Duration, Instant};

use nexus_db::repo::scans;
use nexus_db::{Db, DbError};
use nexus_protocol::protocol_version_string;

use crate::audit::now_ms;
use crate::error::{blocking, db_error};

/// Error message when the data folder or database lies at a redirected location (BUG-014).
pub const DATA_LOCATION_MISMATCH_MESSAGE: &str =
    "The NEXUS data folder or database is not at the expected location";

/// Checks that the data folder and an existing `database\nexus.db` lie at the expected place.
///
/// The check opens the folder and the existing database through handles, so a redirected folder
/// (for example from a packaged app) is refused before the database is opened or created.
///
/// # Errors
/// Returns `INTERNAL` with [`DATA_LOCATION_MISMATCH_MESSAGE`] when a handle resolves elsewhere,
/// and an error when the folder path is invalid or cannot be inspected.
pub fn check_data_location(config: &CoreConfig) -> Result<(), NexusError> {
    check_data_location_with(config, true)
}

fn check_data_location_with(config: &CoreConfig, create_missing: bool) -> Result<(), NexusError> {
    let path = config.location_path()?;
    let located =
        nexus_filesystem::verify_folder_location(&path, Some(r"database\nexus.db"), create_missing)
            .map_err(|error| {
                NexusError::new(
                    nexus_protocol::ErrorCode::Internal,
                    format!("The NEXUS data folder could not be checked: {error}"),
                )
            })?;
    if located {
        Ok(())
    } else {
        tracing::error!(
            reason = "data_location_mismatch",
            "the NEXUS data folder or database is not at the expected location"
        );
        Err(NexusError::new(
            nexus_protocol::ErrorCode::Internal,
            DATA_LOCATION_MISMATCH_MESSAGE,
        ))
    }
}
use crate::events::EventBus;
use crate::index::IndexService;
use crate::ops::{ExecuteOptions, Operations, SnapshotPolicy, SnapshotStore};
use crate::roots::ProtectedFolders;

/// A deliberate crash point for the recovery tests (S5-07). Only available with the
/// `fault-injection` feature, which a release build rejects at compile time.
#[cfg(feature = "fault-injection")]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    /// Stop after the `pending` commit and before the file system action (REC-01).
    AfterPending,
    /// Stop after the file system action and its recorded `post_*`, before `done` (REC-02).
    BeforeDone,
    /// Stop inside `write_atomic` after the temp file was written (REC-03).
    InWriteAtomic,
}

/// The NEXUS FS core.
///
/// The core owns the business logic and is shared by desktop, CLI, MCP, and tests. It is created
/// once per process and reached through `handle`.
#[derive(Debug)]
pub struct Core {
    config: CoreConfig,
    started_at: Instant,
    db: Db,
    protected: ProtectedFolders,
    events: EventBus,
    index: IndexService,
    operations: Operations,
    snapshots: SnapshotStore,
    retention: Option<tokio::task::AbortHandle>,
    approval_task: Option<tokio::task::AbortHandle>,
    clock: Arc<dyn Clock>,
    pending_payloads: approvals::PendingStore,
    secrets: Arc<dyn SecretStore>,
    ai: Arc<ai::AiState>,
    rate_limiter: rate_limit::RateLimiter,
    recovery: Option<RecoveryStatusInfo>,
    readonly: bool,
    #[cfg(feature = "fault-injection")]
    injection: std::sync::Mutex<Option<Fault>>,
}

impl Core {
    /// Opens the database, creating or migrating it if necessary.
    ///
    /// # Errors
    /// Returns `SCHEMA_TOO_NEW` for a database of a newer version, and other errors if the data
    /// folder or the database cannot be used.
    pub async fn start(
        config: CoreConfig,
        secrets: Arc<dyn SecretStore>,
    ) -> Result<Self, NexusError> {
        Self::start_with_clock(
            config,
            secrets,
            Arc::new(SystemClock),
            approvals::APPROVAL_CHECK_INTERVAL,
        )
        .await
    }

    /// Starts the core with an injectable clock and approval check interval (tests, S6-05).
    ///
    /// Production code calls [`Core::start`]; tests advance a [`TestClock`] instead of waiting
    /// 24 hours or one minute.
    ///
    /// # Errors
    /// Same as [`Core::start`].
    #[doc(hidden)]
    pub async fn start_with_clock(
        config: CoreConfig,
        secrets: Arc<dyn SecretStore>,
        clock: Arc<dyn Clock>,
        approval_check_interval: Duration,
    ) -> Result<Self, NexusError> {
        let config = config.without_verbatim_prefix();
        check_data_location(&config)?;
        let recovered_at = now_ms();
        let (db, corrupt, restored_from) = open_database(&config).await?;
        db.migrate(config.backup_dir(), nexus_filesystem::natural_sort_key)
            .await
            .map_err(db_error)?;
        if corrupt {
            recovery::record_database_recovery(&db, restored_from.as_deref(), recovered_at).await?;
        }
        let data_dir = config.data_dir.clone();
        let protected = blocking(move || ProtectedFolders::detect(&data_dir)).await?;
        let events = EventBus::new();
        let index = IndexService::new(db.clone(), events.clone());
        let snapshots = SnapshotStore::open(&config.data_dir, SnapshotPolicy::default()).await?;
        let pending_payloads = approvals::PendingStore::new(&config.data_dir)?;
        // The recovery runs before the core answers its first request: no new operation can start
        // while a pending item is being classified.
        let mut report = recovery::recover(&db, &snapshots).await?;
        report.database_corrupt = corrupt;
        report.database_restored = restored_from.is_some();
        if let Err(error) = db.daily_backup(config.backup_dir(), recovered_at).await {
            tracing::warn!(?error, "the daily database backup failed");
        }
        let recovery_info = recovery_status(&report, recovered_at);
        let retention = spawn_snapshot_retention(db.clone(), snapshots.clone());
        let mut core = Self {
            config,
            started_at: Instant::now(),
            db,
            protected,
            events,
            index,
            operations: Operations::new(),
            snapshots,
            retention: Some(retention),
            approval_task: None,
            clock,
            pending_payloads,
            secrets,
            ai: Arc::new(ai::AiState::new()),
            rate_limiter: rate_limit::RateLimiter::default(),
            recovery: recovery_info,
            readonly: false,
            #[cfg(feature = "fault-injection")]
            injection: std::sync::Mutex::new(None),
        };
        approvals::expire_overdue(&core).await?;
        core.approval_task = Some(approvals::spawn_expiry_task(
            core.db.clone(),
            Arc::clone(&core.clock),
            core.pending_payloads.clone(),
            core.events.clone(),
            approval_check_interval,
        ));
        core.index.spawn();
        Ok(core)
    }

    /// Opens an existing database strictly read-only (S5-09).
    ///
    /// Nothing is created, migrated, repaired or backed up. No indexer, watcher or snapshot
    /// retention starts, and every changing method answers `PERMISSION_DENIED`. This allows the
    /// CLI to read the same database while the desktop app keeps it open (WAL).
    ///
    /// # Errors
    /// Returns `NOT_FOUND` when the database does not exist yet, and other errors if it cannot be
    /// opened.
    pub async fn open_readonly(
        config: CoreConfig,
        secrets: Arc<dyn SecretStore>,
    ) -> Result<Self, NexusError> {
        let config = config.without_verbatim_prefix();
        check_data_location_with(&config, false)?;
        let path = config.database_path();
        let db = Db::open_readonly(&path).await.map_err(|error| {
            if matches!(error, DbError::ReadOnlyMissing(_)) {
                NexusError::new(
                    nexus_protocol::ErrorCode::NotFound,
                    "The NEXUS database does not exist yet; start the application once",
                )
            } else {
                db_error(error)
            }
        })?;
        let data_dir = config.data_dir.clone();
        let protected = blocking(move || ProtectedFolders::detect(&data_dir)).await?;
        let events = EventBus::new();
        let index = IndexService::new(db.clone(), events.clone());
        let snapshots = SnapshotStore::read_only(&config.data_dir, SnapshotPolicy::default())?;
        let pending_payloads = approvals::PendingStore::new(&config.data_dir)?;
        Ok(Self {
            config,
            started_at: Instant::now(),
            db,
            protected,
            events,
            index,
            operations: Operations::new(),
            snapshots,
            retention: None,
            approval_task: None,
            clock: Arc::new(SystemClock),
            pending_payloads,
            secrets,
            ai: Arc::new(ai::AiState::new()),
            rate_limiter: rate_limit::RateLimiter::default(),
            recovery: None,
            readonly: true,
            #[cfg(feature = "fault-injection")]
            injection: std::sync::Mutex::new(None),
        })
    }

    /// Whether this core only reads the database (S5-09).
    #[must_use]
    pub const fn is_readonly(&self) -> bool {
        self.readonly
    }

    /// Options for the write pipeline. In a normal build they are empty; the `fault-injection`
    /// feature takes the crash point that a test armed with `Core::inject_fault`.
    pub(crate) fn execute_options(&self) -> ExecuteOptions {
        #[cfg(feature = "fault-injection")]
        {
            let mut options = ExecuteOptions::new();
            match self.injection.lock().ok().and_then(|mut slot| slot.take()) {
                Some(Fault::AfterPending) => options.abort_after_pending = Some(0),
                Some(Fault::BeforeDone) => options.abort_before_done = Some(0),
                Some(Fault::InWriteAtomic) => options.write_crash = true,
                None => {}
            }
            options
        }
        #[cfg(not(feature = "fault-injection"))]
        {
            ExecuteOptions::new()
        }
    }

    /// Arms one crash point for the next changing operation (S5-07 tests only).
    #[cfg(feature = "fault-injection")]
    pub fn inject_fault(&self, fault: Fault) {
        if let Ok(mut slot) = self.injection.lock() {
            *slot = Some(fault);
        }
    }

    /// Handles one protocol request for the given caller context.
    ///
    /// This is the only entry point clients use; it never depends on the transport.
    ///
    /// # Errors
    /// Returns the error that the client receives (API.md 4).
    pub async fn handle(
        &self,
        context: &RequestContext,
        request: Request,
    ) -> Result<Response, NexusError> {
        dispatcher::dispatch(self, context, request).await
    }

    /// Builds the `system.status` result.
    async fn status(&self) -> Result<StatusInfo, NexusError> {
        let uptime_ms = u64::try_from(self.started_at.elapsed().as_millis()).unwrap_or(u64::MAX);
        let (roots_online, roots_total) = roots::count(self).await?;
        let last_finished_at = {
            let mut conn = self.db.read().await.map_err(db_error)?;
            scans::last_finished_at(&mut conn).await.map_err(db_error)?
        };
        let snapshots = self
            .snapshots
            .usage(&self.db)
            .await
            .ok()
            .map(|(count, used_bytes)| SnapshotStatusInfo {
                count,
                used_bytes,
                limit_bytes: self.snapshots.policy().total_bytes,
            });
        Ok(StatusInfo {
            server_version: self.config.server_version.clone(),
            protocol_version: protocol_version_string(),
            uptime_ms,
            roots_online,
            roots_total,
            index: self.index.status(last_finished_at),
            snapshots,
            recovery: self.recovery.clone(),
        })
    }

    /// Subscribes to server events such as `index.progress` (ARCHITECTURE.md 3.2).
    ///
    /// Events that are sent before this call are not replayed.
    #[must_use]
    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    /// Returns the configuration this core was started with.
    #[must_use]
    pub fn config(&self) -> &CoreConfig {
        &self.config
    }

    /// Stops all background tasks and closes the database. Later requests fail.
    pub async fn shutdown(&self) {
        if let Some(retention) = &self.retention {
            retention.abort();
        }
        if let Some(task) = &self.approval_task {
            task.abort();
        }
        self.index.shutdown().await;
        self.db.close().await;
    }
}

/// Opens the database and repairs it if `PRAGMA quick_check` or the open itself reports damage.
///
/// Returns the database, whether it was damaged, and the backup that replaced it (if any).
async fn open_database(
    config: &CoreConfig,
) -> Result<(Db, bool, Option<std::path::PathBuf>), NexusError> {
    let path = config.database_path();
    let db = match Db::open(&path).await {
        Ok(db) => db,
        Err(error) if error.is_corrupt() => {
            return restore_database(config).await;
        }
        Err(error) => return Err(db_error(error)),
    };
    match db.quick_check().await {
        Ok(()) => Ok((db, false, None)),
        Err(DbError::Corrupt(_)) => {
            db.close().await;
            restore_database(config).await
        }
        Err(error) => Err(db_error(error)),
    }
}

/// Moves a damaged database aside and restores the newest valid copy (REC-04).
async fn restore_database(
    config: &CoreConfig,
) -> Result<(Db, bool, Option<std::path::PathBuf>), NexusError> {
    let path = config.database_path();
    let restored = nexus_db::recover_database(&path, &config.backup_dir(), now_ms())
        .await
        .map_err(db_error)?;
    tracing::warn!(
        restored = restored.is_some(),
        "the database was damaged; a backup was restored or a new database is created"
    );
    let db = Db::open(&path).await.map_err(db_error)?;
    Ok((db, true, restored))
}

/// Builds the `system.status` recovery notice, or `None` when nothing happened.
fn recovery_status(
    report: &recovery::RecoveryReport,
    recovered_at: i64,
) -> Option<RecoveryStatusInfo> {
    let activity = report.operations > 0
        || report.database_corrupt
        || report.temp_files_removed > 0
        || report.snapshots_purged > 0
        || report.snapshots_missing > 0
        || report.snapshots_orphaned > 0;
    activity.then_some(RecoveryStatusInfo {
        recovered_at,
        operations: report.operations,
        items_done: report.items_done,
        items_failed: report.items_failed,
        temp_files_removed: report.temp_files_removed,
        snapshots_purged: report.snapshots_purged,
        snapshots_missing: report.snapshots_missing,
        snapshots_orphaned: report.snapshots_orphaned,
        database_restored: report.database_restored,
    })
}

fn spawn_snapshot_retention(db: Db, snapshots: SnapshotStore) -> tokio::task::AbortHandle {
    let handle = tokio::spawn(async move {
        let mut interval = tokio::time::interval(std::time::Duration::from_secs(3600));
        loop {
            interval.tick().await;
            if let Err(error) = snapshots.run_retention(&db).await {
                tracing::warn!(?error, "snapshot retention failed");
            }
        }
    });
    handle.abort_handle()
}
