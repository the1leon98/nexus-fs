//! The business logic of NEXUS FS.
//!
//! The single entry point is [`Core::handle`]. Its modules cover dispatching, roots, files,
//! operations, safety, permissions, approvals, audit, projects, tags, settings, AI orchestration,
//! events, and path locks.
//!
//! [`Core::start`] opens the database in the folder given by [`CoreConfig`]. The core needs a
//! running Tokio runtime.

#![cfg_attr(test, allow(clippy::unwrap_used))]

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
mod roots;
mod search;
mod settings;
mod tags;
mod ui;

pub use config::CoreConfig;
pub use context::{ClientInfo, Principal, RequestContext};
pub use nexus_protocol::{
    Event, IndexStatusInfo, NexusError, Request, Response, SessionId, SnapshotStatusInfo,
    StatusInfo, SystemStatusParams,
};
use tokio::sync::broadcast;

use std::time::Instant;

use nexus_db::Db;
use nexus_db::repo::scans;
use nexus_protocol::protocol_version_string;

use crate::error::{blocking, db_error};
use crate::events::EventBus;
use crate::index::IndexService;
use crate::ops::{Operations, SnapshotPolicy, SnapshotStore};
use crate::roots::ProtectedFolders;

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
    retention: tokio::task::AbortHandle,
}

impl Core {
    /// Opens the database, creating or migrating it if necessary.
    ///
    /// # Errors
    /// Returns `SCHEMA_TOO_NEW` for a database of a newer version, and other errors if the data
    /// folder or the database cannot be used.
    pub async fn start(config: CoreConfig) -> Result<Self, NexusError> {
        let db = Db::open(config.database_path()).await.map_err(db_error)?;
        db.migrate(config.backup_dir(), nexus_filesystem::natural_sort_key)
            .await
            .map_err(db_error)?;
        let data_dir = config.data_dir.clone();
        let protected = blocking(move || ProtectedFolders::detect(&data_dir)).await?;
        let events = EventBus::new();
        let index = IndexService::new(db.clone(), events.clone());
        let snapshots = SnapshotStore::open(&config.data_dir, SnapshotPolicy::default()).await?;
        let retention = spawn_snapshot_retention(db.clone(), snapshots.clone());
        let core = Self {
            config,
            started_at: Instant::now(),
            db,
            protected,
            events,
            index,
            operations: Operations::new(),
            snapshots,
            retention,
        };
        core.index.spawn();
        Ok(core)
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
        self.retention.abort();
        self.index.shutdown().await;
        self.db.close().await;
    }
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
