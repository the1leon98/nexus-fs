//! Table `scan_runs`: history of full scans, reconciliations and subtree scans.

use nexus_protocol::RootId;
use serde_json::Value;
use sqlx::sqlite::SqliteRow;
use sqlx::{FromRow, Row, SqliteConnection};
use uuid::Uuid;

use super::{json_column, parse_uuid};
use crate::error::Result;

/// Why a scan ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(rename_all = "snake_case")]
pub enum ScanKind {
    /// Complete first indexing of a root.
    Full,
    /// Comparison of a root or folder with the index.
    Reconcile,
    /// Re-reading of a single subtree.
    Subtree,
}

/// State of a scan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(rename_all = "snake_case")]
pub enum ScanStatus {
    /// The scan is still running.
    Running,
    /// The scan completed.
    Succeeded,
    /// The scan stopped with an error.
    Failed,
    /// The scan was cancelled.
    Cancelled,
}

/// A row of `scan_runs`.
#[derive(Debug, Clone, PartialEq)]
pub struct ScanRun {
    /// Identifier, a lowercase UUID.
    pub scan_id: String,
    /// The scanned root.
    pub root_id: RootId,
    /// Index generation that this scan writes.
    pub generation: i64,
    /// Why the scan ran.
    pub kind: ScanKind,
    /// Current state.
    pub status: ScanStatus,
    /// Start time.
    pub started_at: Option<i64>,
    /// End time.
    pub finished_at: Option<i64>,
    /// Counters, for example the number of indexed files.
    pub stats: Option<Value>,
}

impl<'r> FromRow<'r, SqliteRow> for ScanRun {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        Ok(Self {
            scan_id: row.try_get("scan_id")?,
            root_id: RootId::from_uuid(parse_uuid("root_id", row.try_get("root_id")?)?),
            generation: row.try_get("generation")?,
            kind: row.try_get("kind")?,
            status: row.try_get("status")?,
            started_at: row.try_get("started_at")?,
            finished_at: row.try_get("finished_at")?,
            stats: json_column(row, "stats_json")?,
        })
    }
}

/// Starts a scan in state `running` and returns its new identifier.
///
/// # Errors
/// Fails if the root does not exist or the statement cannot be executed.
pub async fn start(
    conn: &mut SqliteConnection,
    root_id: RootId,
    generation: i64,
    kind: ScanKind,
    started_at: i64,
) -> Result<String> {
    let scan_id = Uuid::now_v7().to_string();
    sqlx::query(
        "INSERT INTO scan_runs (scan_id, root_id, generation, kind, status, started_at) \
         VALUES (?1, ?2, ?3, ?4, 'running', ?5)",
    )
    .bind(&scan_id)
    .bind(root_id.to_string())
    .bind(generation)
    .bind(kind)
    .bind(started_at)
    .execute(conn)
    .await?;
    Ok(scan_id)
}

/// Finishes a scan with `status`, `finished_at` and optional counters.
///
/// Returns `false` if no scan with this identifier exists.
///
/// # Errors
/// Fails if a constraint is violated or the statement cannot be executed.
pub async fn finish(
    conn: &mut SqliteConnection,
    scan_id: &str,
    status: ScanStatus,
    finished_at: i64,
    stats: Option<&Value>,
) -> Result<bool> {
    let result = sqlx::query(
        "UPDATE scan_runs SET status = ?2, finished_at = ?3, stats_json = ?4 WHERE scan_id = ?1",
    )
    .bind(scan_id)
    .bind(status)
    .bind(finished_at)
    .bind(stats.map(Value::to_string))
    .execute(conn)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Returns one scan.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn get(conn: &mut SqliteConnection, scan_id: &str) -> Result<Option<ScanRun>> {
    Ok(sqlx::query_as("SELECT * FROM scan_runs WHERE scan_id = ?1")
        .bind(scan_id)
        .fetch_optional(conn)
        .await?)
}

/// Returns the time at which the last successful run over all roots finished.
///
/// `system.status` shows this time after a restart, before any run has finished again.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn last_finished_at(conn: &mut SqliteConnection) -> Result<Option<i64>> {
    Ok(sqlx::query_scalar(
        "SELECT max(finished_at) FROM scan_runs \
         WHERE status = 'succeeded' AND finished_at IS NOT NULL",
    )
    .fetch_one(conn)
    .await?)
}

/// Returns the time at which the last successful scan of a root finished.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn last_succeeded_at(
    conn: &mut SqliteConnection,
    root_id: RootId,
) -> Result<Option<i64>> {
    Ok(sqlx::query_scalar(
        "SELECT max(finished_at) FROM scan_runs \
         WHERE root_id = ?1 AND status = 'succeeded' AND finished_at IS NOT NULL",
    )
    .bind(root_id.to_string())
    .fetch_one(conn)
    .await?)
}
