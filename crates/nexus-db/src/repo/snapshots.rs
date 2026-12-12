//! Table `snapshots`: copies of file content before a change (DATABASE.md 6.10).
//!
//! Snapshots are the basis of `ops.undo`. A missing file behind a row becomes `missing`, a removed
//! file becomes `purged` after the retention period.

use nexus_protocol::OperationId;
use sqlx::sqlite::SqliteRow;
use sqlx::{FromRow, Row, SqliteConnection};

use super::parse_uuid;
use crate::error::Result;

/// Whether the stored copy can still be restored (DATABASE.md 6.10).
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(rename_all = "snake_case")]
pub enum SnapshotState {
    /// The copy exists.
    Available,
    /// The copy was removed by the retention job.
    Purged,
    /// The copy is gone although the row exists.
    Missing,
}

/// A new snapshot row.
#[derive(Debug, Clone)]
pub struct NewSnapshot<'a> {
    /// Identifier.
    pub snapshot_id: &'a str,
    /// The operation that created it.
    pub op_id: OperationId,
    /// Stable identifier of the entry, when it has one.
    pub entry_uid: Option<String>,
    /// Path at the time of the snapshot.
    pub original_path: &'a str,
    /// Path of the copy below the snapshot folder.
    pub store_rel_path: &'a str,
    /// Size in bytes.
    pub size: i64,
    /// Content hash.
    pub hash: &'a [u8],
    /// Creation time.
    pub created_at: i64,
    /// Time of the automatic removal.
    pub expires_at: i64,
}

/// A row of `snapshots`.
#[derive(Debug, Clone)]
pub struct Snapshot {
    /// Identifier.
    pub snapshot_id: String,
    /// The operation that created it.
    pub op_id: OperationId,
    /// Stable identifier of the entry.
    pub entry_uid: Option<String>,
    /// Path at the time of the snapshot.
    pub original_path: String,
    /// Path of the copy below the snapshot folder.
    pub store_rel_path: String,
    /// Size in bytes.
    pub size: i64,
    /// Content hash.
    pub hash: Vec<u8>,
    /// Whether the copy is available.
    pub state: SnapshotState,
    /// Creation time.
    pub created_at: i64,
    /// Time of the automatic removal.
    pub expires_at: i64,
}

impl<'r> FromRow<'r, SqliteRow> for Snapshot {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        Ok(Self {
            snapshot_id: row.try_get("snapshot_id")?,
            op_id: OperationId::from_uuid(parse_uuid("op_id", row.try_get("op_id")?)?),
            entry_uid: row.try_get("entry_uid")?,
            original_path: row.try_get("original_path")?,
            store_rel_path: row.try_get("store_rel_path")?,
            size: row.try_get("size")?,
            hash: row.try_get("hash")?,
            state: row.try_get("state")?,
            created_at: row.try_get("created_at")?,
            expires_at: row.try_get("expires_at")?,
        })
    }
}

/// Stores a snapshot with `state = 'available'`.
///
/// # Errors
/// Fails if the operation does not exist or a constraint is violated.
pub async fn create(conn: &mut SqliteConnection, snapshot: &NewSnapshot<'_>) -> Result<()> {
    sqlx::query(
        "INSERT INTO snapshots (snapshot_id, op_id, entry_uid, original_path, store_rel_path, \
         size, hash, state, created_at, expires_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, 'available', ?8, ?9)",
    )
    .bind(snapshot.snapshot_id)
    .bind(snapshot.op_id.to_string())
    .bind(&snapshot.entry_uid)
    .bind(snapshot.original_path)
    .bind(snapshot.store_rel_path)
    .bind(snapshot.size)
    .bind(snapshot.hash)
    .bind(snapshot.created_at)
    .bind(snapshot.expires_at)
    .execute(conn)
    .await?;
    Ok(())
}

/// Returns one snapshot.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn get(conn: &mut SqliteConnection, snapshot_id: &str) -> Result<Option<Snapshot>> {
    Ok(
        sqlx::query_as("SELECT * FROM snapshots WHERE snapshot_id = ?1")
            .bind(snapshot_id)
            .fetch_optional(conn)
            .await?,
    )
}

/// Returns the snapshots of one operation.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn of_operation(
    conn: &mut SqliteConnection,
    op_id: OperationId,
) -> Result<Vec<Snapshot>> {
    Ok(
        sqlx::query_as("SELECT * FROM snapshots WHERE op_id = ?1 ORDER BY created_at, snapshot_id")
            .bind(op_id.to_string())
            .fetch_all(conn)
            .await?,
    )
}

/// Marks a snapshot as `purged` or `missing`. Returns `false` if it does not exist.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn set_state(
    conn: &mut SqliteConnection,
    snapshot_id: &str,
    state: SnapshotState,
) -> Result<bool> {
    let result = sqlx::query("UPDATE snapshots SET state = ?2 WHERE snapshot_id = ?1")
        .bind(snapshot_id)
        .bind(state)
        .execute(conn)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Returns snapshots whose `expires_at` is at or before `now`, oldest first.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn expired(conn: &mut SqliteConnection, now: i64, limit: u32) -> Result<Vec<Snapshot>> {
    Ok(sqlx::query_as(
        "SELECT * FROM snapshots WHERE expires_at <= ?1 ORDER BY expires_at, snapshot_id LIMIT ?2",
    )
    .bind(now)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// Returns snapshots ordered by size, largest first, for a storage limit check.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn by_size(conn: &mut SqliteConnection, limit: u32) -> Result<Vec<Snapshot>> {
    Ok(sqlx::query_as(
        "SELECT * FROM snapshots ORDER BY size DESC, created_at, snapshot_id LIMIT ?1",
    )
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// Returns snapshots that are still available, oldest first (FIFO order for the size limit).
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn oldest_available(conn: &mut SqliteConnection, limit: u32) -> Result<Vec<Snapshot>> {
    Ok(sqlx::query_as(
        "SELECT * FROM snapshots WHERE state = 'available' \
         ORDER BY created_at, snapshot_id LIMIT ?1",
    )
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// Position of the last row of a page over all available snapshots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotCursor {
    /// Creation time of the last row.
    pub created_at: i64,
    /// Identifier of the last row.
    pub snapshot_id: String,
}

/// Returns available snapshots after `cursor`, oldest first.
///
/// The keyset cursor walks **all** rows, so a missing file is found even when it lies behind the
/// first page (S5-05 review finding 1).
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn available_after(
    conn: &mut SqliteConnection,
    cursor: Option<&SnapshotCursor>,
    limit: u32,
) -> Result<Vec<Snapshot>> {
    let (created_at, snapshot_id) = cursor.map_or((None, None), |cursor| {
        (Some(cursor.created_at), Some(cursor.snapshot_id.as_str()))
    });
    Ok(sqlx::query_as(
        "SELECT * FROM snapshots WHERE state = 'available' \
         AND (?1 IS NULL OR (created_at, snapshot_id) > (?1, ?2)) \
         ORDER BY created_at, snapshot_id LIMIT ?3",
    )
    .bind(created_at)
    .bind(snapshot_id)
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// Returns the `store_rel_path` of every snapshot row, whatever its state.
///
/// The startup recovery compares this list with the files in the snapshot folder to find orphaned
/// files (DATABASE.md 10).
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn all_store_paths(conn: &mut SqliteConnection) -> Result<Vec<String>> {
    Ok(sqlx::query_scalar("SELECT store_rel_path FROM snapshots")
        .fetch_all(conn)
        .await?)
}

/// Returns the number of available snapshots and their size in bytes.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn usage(conn: &mut SqliteConnection) -> Result<(u64, u64)> {
    let (count, size): (i64, i64) = sqlx::query_as(
        "SELECT count(*), coalesce(sum(size), 0) FROM snapshots WHERE state = 'available'",
    )
    .fetch_one(conn)
    .await?;
    Ok((
        u64::try_from(count).unwrap_or(0),
        u64::try_from(size).unwrap_or(0),
    ))
}
