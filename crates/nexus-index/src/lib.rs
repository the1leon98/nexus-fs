//! Indexing and search for NEXUS FS.
//!
//! This crate builds the initial scan, reconciles changes, processes watcher events, detects
//! stale and moved entries, extracts text for content search, and runs name and content
//! queries against the index.
//!
//! [`Indexer::scan_root`] indexes every folder and file of a storage root. [`Indexer::reconcile_root`]
//! compares a whole root with the index after changes that happened while NEXUS was not running,
//! and [`Indexer::reconcile_dir`] does the same for a single folder. The index is never the source
//! of truth (DATABASE.md 11): files are always read from disk, and entries are only removed after
//! their parent folder was read completely.

#![cfg_attr(test, allow(clippy::unwrap_used))]

mod content;
mod error;
mod events;
mod reconcile;
mod scan;

use nexus_db::Db;

pub use content::{ContentSummary, DEFAULT_MAX_BYTES, EXTRACTOR, MAX_MAX_BYTES};
pub use error::{IndexError, Result};
pub use events::EventSummary;
pub use reconcile::ReconcileSummary;
pub use scan::{ScanProgress, ScanSummary};

/// Indexes storage roots into the database.
///
/// The indexer holds a [`Db`] clone; the database is the only state between runs. Blocking file
/// system calls run in `spawn_blocking`, and every write uses batches of at most 1000 entries.
#[derive(Debug, Clone)]
pub struct Indexer {
    db: Db,
}

impl Indexer {
    /// Creates an indexer that writes to `db`.
    #[must_use]
    pub const fn new(db: Db) -> Self {
        Self { db }
    }

    /// Returns the database the indexer writes to.
    #[must_use]
    pub const fn db(&self) -> &Db {
        &self.db
    }
}
