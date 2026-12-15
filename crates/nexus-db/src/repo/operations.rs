//! Tables `operations` and `operation_items`: write-ahead log of file operations
//! (DATABASE.md 6.8 and 6.9).
//!
//! An operation is created first, then every step is stored with `status = 'pending'` and its
//! `pre_*` values before the file system changes. Only after the change succeeds does the step
//! become `done` with its `post_*` values.

use nexus_protocol::{FileId, OperationId, RootId};
use serde_json::Value;
use sqlx::sqlite::SqliteRow;
use sqlx::{FromRow, Row, SqliteConnection};

use super::{json_column, parse_uuid};
use crate::error::{DbError, Result};

/// What an operation does (DATABASE.md 6.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(rename_all = "snake_case")]
pub enum OperationKind {
    /// A new file.
    CreateFile,
    /// A new folder.
    CreateDir,
    /// New content for an existing file.
    Edit,
    /// A new or changed file whose history is not kept.
    Write,
    /// A new name in the same folder.
    Rename,
    /// A new folder.
    Move,
    /// A copy.
    Copy,
    /// A move into the recycle bin.
    Delete,
    /// The reversal of an earlier operation.
    Undo,
}

/// Lifecycle of an operation (DATABASE.md 6.8).
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(rename_all = "snake_case")]
pub enum OperationStatus {
    /// A dry run that was never executed.
    Previewed,
    /// Waits for a human decision.
    PendingApproval,
    /// Approved, not started yet.
    Approved,
    /// The first step is being executed.
    Running,
    /// Every step succeeded.
    Succeeded,
    /// The operation failed before any step was completed.
    Failed,
    /// Some steps succeeded and some failed.
    PartiallyFailed,
    /// A human rejected the operation.
    Rejected,
    /// The approval expired.
    Expired,
    /// A later operation reversed this one.
    Undone,
}

impl OperationStatus {
    /// Whether `to` is one of the transitions that DATABASE.md 6.8 allows.
    #[must_use]
    pub const fn allows(self, to: Self) -> bool {
        matches!(
            (self, to),
            (
                Self::PendingApproval,
                Self::Approved | Self::Rejected | Self::Expired
            ) | (Self::Approved, Self::Running)
                | (
                    Self::Running,
                    Self::Succeeded | Self::Failed | Self::PartiallyFailed
                )
                | (Self::Succeeded, Self::Undone)
        )
    }

    /// Whether an operation in this status is finished and has a `finished_at` value.
    #[must_use]
    pub const fn is_final(self) -> bool {
        matches!(
            self,
            Self::Previewed
                | Self::Succeeded
                | Self::Failed
                | Self::PartiallyFailed
                | Self::Rejected
                | Self::Expired
                | Self::Undone
        )
    }
}

/// One step of an operation (DATABASE.md 6.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(rename_all = "snake_case")]
pub enum OperationAction {
    /// Create a folder.
    Mkdir,
    /// Create a file.
    Create,
    /// Write new content.
    Write,
    /// Rename in the same folder.
    Rename,
    /// Move to another folder.
    Move,
    /// Copy.
    Copy,
    /// Move into the recycle bin.
    Recycle,
}

/// Status of one step (DATABASE.md 6.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(rename_all = "snake_case")]
pub enum ItemStatus {
    /// Written before the file system change.
    Pending,
    /// The step succeeded.
    Done,
    /// The step failed.
    Failed,
    /// The step was reversed.
    RolledBack,
    /// The step was not needed.
    Skipped,
}

/// A new operation, before it is stored.
#[derive(Debug, Clone)]
pub struct NewOperation {
    /// Identifier of the operation.
    pub op_id: OperationId,
    /// What the operation does.
    pub kind: OperationKind,
    /// Initial status. `running` for an operation that starts at once, `pending_approval` for one
    /// that needs a decision.
    pub status: OperationStatus,
    /// Caller, for example `user:desktop`.
    pub principal: String,
    /// Session that started the operation.
    pub session_id: String,
    /// Storage root the operation works in, if any.
    pub root_id: Option<RootId>,
    /// Human-readable summary, for example "3 files to D:\Archive".
    pub summary: String,
    /// Parameters without any file content.
    pub request: Value,
    /// Creation time in Unix milliseconds.
    pub created_at: i64,
    /// The operation that this one reverses, for `kind = 'undo'`.
    pub undo_of: Option<OperationId>,
}

/// A row of `operations`.
#[derive(Debug, Clone)]
pub struct Operation {
    /// Identifier.
    pub op_id: OperationId,
    /// What the operation does.
    pub kind: OperationKind,
    /// Current status.
    pub status: OperationStatus,
    /// Caller.
    pub principal: String,
    /// Session.
    pub session_id: String,
    /// Storage root.
    pub root_id: Option<RootId>,
    /// Human-readable summary.
    pub summary: String,
    /// Parameters without file content.
    pub request: Value,
    /// Result, once the operation finished.
    pub result: Option<Value>,
    /// Error code of a failed operation.
    pub error_code: Option<String>,
    /// The operation this one reverses.
    pub undo_of: Option<OperationId>,
    /// The operation that reversed this one.
    pub undone_by: Option<OperationId>,
    /// Creation time.
    pub created_at: i64,
    /// Start time.
    pub started_at: Option<i64>,
    /// End time.
    pub finished_at: Option<i64>,
}

fn optional_id<T>(
    row: &SqliteRow,
    column: &str,
    wrap: impl FnOnce(uuid::Uuid) -> T,
) -> sqlx::Result<Option<T>> {
    row.try_get::<Option<&str>, _>(column)?
        .map(|text| parse_uuid(column, text).map(wrap))
        .transpose()
}

impl<'r> FromRow<'r, SqliteRow> for Operation {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        Ok(Self {
            op_id: OperationId::from_uuid(parse_uuid("op_id", row.try_get("op_id")?)?),
            kind: row.try_get("kind")?,
            status: row.try_get("status")?,
            principal: row.try_get("principal")?,
            session_id: row.try_get("session_id")?,
            root_id: optional_id(row, "root_id", RootId::from_uuid)?,
            summary: row.try_get("summary")?,
            request: json_column(row, "request_json")?.unwrap_or(Value::Null),
            result: json_column(row, "result_json")?,
            error_code: row.try_get("error_code")?,
            undo_of: optional_id(row, "undo_of", OperationId::from_uuid)?,
            undone_by: optional_id(row, "undone_by", OperationId::from_uuid)?,
            created_at: row.try_get("created_at")?,
            started_at: row.try_get("started_at")?,
            finished_at: row.try_get("finished_at")?,
        })
    }
}

/// Stores a new operation.
///
/// # Errors
/// Fails if an identifier already exists or a constraint is violated.
pub async fn create(conn: &mut SqliteConnection, operation: &NewOperation) -> Result<()> {
    sqlx::query(
        "INSERT INTO operations (op_id, kind, status, principal, session_id, root_id, summary, \
         request_json, created_at, started_at, undo_of) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
    )
    .bind(operation.op_id.to_string())
    .bind(operation.kind)
    .bind(operation.status)
    .bind(&operation.principal)
    .bind(&operation.session_id)
    .bind(operation.root_id.map(|id| id.to_string()))
    .bind(&operation.summary)
    .bind(operation.request.to_string())
    .bind(operation.created_at)
    .bind((operation.status == OperationStatus::Running).then_some(operation.created_at))
    .bind(operation.undo_of.map(|id| id.to_string()))
    .execute(conn)
    .await?;
    Ok(())
}

/// Records which later operation reversed this one.
///
/// The caller moves the row to `undone` with [`transition`] in the same transaction.
///
/// # Errors
/// Fails if the operation does not exist or the statement cannot be executed.
pub async fn set_undone_by(
    conn: &mut SqliteConnection,
    op_id: OperationId,
    undo_op_id: OperationId,
) -> Result<()> {
    sqlx::query("UPDATE operations SET undone_by = ?2 WHERE op_id = ?1")
        .bind(op_id.to_string())
        .bind(undo_op_id.to_string())
        .execute(conn)
        .await?;
    Ok(())
}

/// Returns one operation.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn get(conn: &mut SqliteConnection, op_id: OperationId) -> Result<Option<Operation>> {
    Ok(sqlx::query_as("SELECT * FROM operations WHERE op_id = ?1")
        .bind(op_id.to_string())
        .fetch_optional(conn)
        .await?)
}

/// Returns every operation that a crash left in `running`, oldest first.
///
/// The startup recovery checks their pending items (DATABASE.md 10).
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn running(conn: &mut SqliteConnection) -> Result<Vec<Operation>> {
    Ok(sqlx::query_as(
        "SELECT * FROM operations WHERE status = 'running' ORDER BY created_at, op_id",
    )
    .fetch_all(conn)
    .await?)
}

/// Returns operations that an interruption left unfinished: `approved` and `running`.
///
/// `pending_approval` is deliberately not included: it waits for a human and recovery leaves it
/// untouched (S6-05). Oldest first.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn interrupted(conn: &mut SqliteConnection) -> Result<Vec<Operation>> {
    Ok(sqlx::query_as(
        "SELECT * FROM operations WHERE status IN ('approved', 'running') \
         ORDER BY created_at, op_id",
    )
    .fetch_all(conn)
    .await?)
}

/// Moves an operation along the transitions of DATABASE.md 6.8.
///
/// Sets `started_at` when the operation starts and `finished_at` when it ends.
///
/// # Errors
/// Returns [`DbError::InvalidTransition`] when `DATABASE.md` 6.8 forbids the change, and fails if
/// the operation does not exist.
pub async fn transition(
    conn: &mut SqliteConnection,
    op_id: OperationId,
    to: OperationStatus,
    at: i64,
) -> Result<Operation> {
    let current = get(conn, op_id)
        .await?
        .ok_or_else(|| sqlx::Error::RowNotFound)?;
    if !current.status.allows(to) {
        return Err(DbError::InvalidTransition {
            from: format!("{:?}", current.status),
            to: format!("{to:?}"),
        });
    }
    sqlx::query(
        "UPDATE operations SET status = ?2, \
         started_at = CASE WHEN ?3 = 1 THEN coalesce(started_at, ?4) ELSE started_at END, \
         finished_at = CASE WHEN ?5 = 1 THEN ?4 ELSE finished_at END \
         WHERE op_id = ?1",
    )
    .bind(op_id.to_string())
    .bind(to)
    .bind(i64::from(to == OperationStatus::Running))
    .bind(at)
    .bind(i64::from(to.is_final()))
    .execute(&mut *conn)
    .await?;
    get(conn, op_id)
        .await?
        .ok_or_else(|| sqlx::Error::RowNotFound.into())
}

/// Values that finish an operation.
#[derive(Debug, Clone)]
pub struct OperationCompletion<'a> {
    /// `succeeded`, `failed` or `partially_failed`.
    pub status: OperationStatus,
    /// Result returned to the caller.
    pub result: Option<serde_json::Value>,
    /// Stable error code of a failed operation.
    pub error_code: Option<&'a str>,
}

/// Finishes a running operation in one statement.
///
/// The same transitions as [`transition`] apply, plus `result_json` and `error_code` are stored
/// together with `finished_at`.
///
/// # Errors
/// Returns [`DbError::InvalidTransition`] when the change is not allowed, and fails if the
/// operation does not exist.
pub async fn finish(
    conn: &mut SqliteConnection,
    op_id: OperationId,
    completion: &OperationCompletion<'_>,
    at: i64,
) -> Result<Operation> {
    let current = get(conn, op_id)
        .await?
        .ok_or_else(|| sqlx::Error::RowNotFound)?;
    if !current.status.allows(completion.status) {
        return Err(DbError::InvalidTransition {
            from: format!("{:?}", current.status),
            to: format!("{:?}", completion.status),
        });
    }
    sqlx::query(
        "UPDATE operations SET status = ?2, result_json = ?3, error_code = ?4, finished_at = ?5 \
         WHERE op_id = ?1",
    )
    .bind(op_id.to_string())
    .bind(completion.status)
    .bind(completion.result.as_ref().map(serde_json::Value::to_string))
    .bind(completion.error_code)
    .bind(at)
    .execute(&mut *conn)
    .await?;
    get(conn, op_id)
        .await?
        .ok_or_else(|| sqlx::Error::RowNotFound.into())
}

/// Restricts a list of operations.
#[derive(Debug, Clone, Default)]
pub struct OperationFilter<'a> {
    /// Only operations in this status.
    pub status: Option<OperationStatus>,
    /// Only operations of this caller.
    pub principal: Option<&'a str>,
    /// Only operations created at or after this time.
    pub created_after: Option<i64>,
    /// Only operations created at or before this time.
    pub created_before: Option<i64>,
}

/// Position of the last operation of a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OperationCursor {
    /// Creation time of the last row.
    pub created_at: i64,
    /// Identifier of the last row.
    pub op_id: OperationId,
}

/// Returns operations newest first, at most `limit`.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn list(
    conn: &mut SqliteConnection,
    filter: &OperationFilter<'_>,
    after: Option<&OperationCursor>,
    limit: u32,
) -> Result<Vec<Operation>> {
    let mut sql = String::from("SELECT * FROM operations WHERE 1 = 1");
    let mut binds = Vec::new();
    let cursor_id;
    if let Some(status) = filter.status {
        sql.push_str(" AND status = ?");
        binds.push(Bind::Status(status));
    }
    if let Some(principal) = filter.principal {
        sql.push_str(" AND principal = ?");
        binds.push(Bind::Text(principal));
    }
    if let Some(created_after) = filter.created_after {
        sql.push_str(" AND created_at >= ?");
        binds.push(Bind::Integer(created_after));
    }
    if let Some(created_before) = filter.created_before {
        sql.push_str(" AND created_at <= ?");
        binds.push(Bind::Integer(created_before));
    }
    if let Some(cursor) = after {
        sql.push_str(" AND (created_at, op_id) < (?, ?)");
        cursor_id = cursor.op_id.to_string();
        binds.push(Bind::Integer(cursor.created_at));
        binds.push(Bind::Text(&cursor_id));
    }
    sql.push_str(" ORDER BY created_at DESC, op_id DESC LIMIT ?");
    binds.push(Bind::Integer(i64::from(limit)));
    let mut query = sqlx::query_as::<_, Operation>(sqlx::AssertSqlSafe(sql));
    for bind in binds {
        query = match bind {
            Bind::Status(status) => query.bind(status),
            Bind::Text(text) => query.bind(text.to_owned()),
            Bind::Integer(value) => query.bind(value),
        };
    }
    Ok(query.fetch_all(conn).await?)
}

/// A new step of an operation, written before the file system change.
#[derive(Debug, Clone)]
pub struct NewOperationItem<'a> {
    /// The operation.
    pub op_id: OperationId,
    /// Position inside the operation, starting at 0.
    pub seq: i64,
    /// What the step does.
    pub action: OperationAction,
    /// Stable identifier of the entry, when it has one.
    pub entry_uid: Option<FileId>,
    /// Source path at the time of the operation.
    pub src_path: Option<&'a str>,
    /// Target path.
    pub dst_path: Option<&'a str>,
    /// Hash before the change.
    pub pre_hash: Option<&'a [u8]>,
    /// Size before the change.
    pub pre_size: Option<i64>,
    /// Modification time before the change.
    pub pre_mtime: Option<i64>,
    /// Snapshot that allows an undo.
    pub snapshot_id: Option<&'a str>,
}

/// A row of `operation_items`.
#[derive(Debug, Clone)]
pub struct OperationItem {
    /// Internal identifier.
    pub item_id: i64,
    /// The operation.
    pub op_id: OperationId,
    /// Position.
    pub seq: i64,
    /// What the step does.
    pub action: OperationAction,
    /// Stable identifier of the entry.
    pub entry_uid: Option<FileId>,
    /// Source path.
    pub src_path: Option<String>,
    /// Target path.
    pub dst_path: Option<String>,
    /// Hash before the change.
    pub pre_hash: Option<Vec<u8>>,
    /// Hash after the change.
    pub post_hash: Option<Vec<u8>>,
    /// Size before the change.
    pub pre_size: Option<i64>,
    /// Size after the change.
    pub post_size: Option<i64>,
    /// Modification time before the change.
    pub pre_mtime: Option<i64>,
    /// Modification time after the change.
    pub post_mtime: Option<i64>,
    /// Snapshot of the old content.
    pub snapshot_id: Option<String>,
    /// Status of the step.
    pub status: ItemStatus,
    /// Error code of a failed step.
    pub error_code: Option<String>,
}

impl<'r> FromRow<'r, SqliteRow> for OperationItem {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        Ok(Self {
            item_id: row.try_get("item_id")?,
            op_id: OperationId::from_uuid(parse_uuid("op_id", row.try_get("op_id")?)?),
            seq: row.try_get("seq")?,
            action: row.try_get("action")?,
            entry_uid: optional_id(row, "entry_uid", FileId::from_uuid)?,
            src_path: row.try_get("src_path")?,
            dst_path: row.try_get("dst_path")?,
            pre_hash: row.try_get("pre_hash")?,
            post_hash: row.try_get("post_hash")?,
            pre_size: row.try_get("pre_size")?,
            post_size: row.try_get("post_size")?,
            pre_mtime: row.try_get("pre_mtime")?,
            post_mtime: row.try_get("post_mtime")?,
            snapshot_id: row.try_get("snapshot_id")?,
            status: row.try_get("status")?,
            error_code: row.try_get("error_code")?,
        })
    }
}

/// Adds a step with `status = 'pending'`; returns its internal identifier.
///
/// # Errors
/// Fails if the operation does not exist, the sequence number is taken, or a constraint is
/// violated.
pub async fn add_item(conn: &mut SqliteConnection, item: &NewOperationItem<'_>) -> Result<i64> {
    let result = sqlx::query(
        "INSERT INTO operation_items (op_id, seq, action, entry_uid, src_path, dst_path, \
         pre_hash, pre_size, pre_mtime, snapshot_id, status) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, 'pending')",
    )
    .bind(item.op_id.to_string())
    .bind(item.seq)
    .bind(item.action)
    .bind(item.entry_uid.map(|id| id.to_string()))
    .bind(item.src_path)
    .bind(item.dst_path)
    .bind(item.pre_hash)
    .bind(item.pre_size)
    .bind(item.pre_mtime)
    .bind(item.snapshot_id)
    .execute(conn)
    .await?;
    Ok(result.last_insert_rowid())
}

/// Values that finish a step.
#[derive(Debug, Clone)]
pub struct ItemCompletion<'a> {
    /// `done`, `failed`, `rolled_back` or `skipped`.
    pub status: ItemStatus,
    /// Hash after the change.
    pub post_hash: Option<&'a [u8]>,
    /// Size after the change.
    pub post_size: Option<i64>,
    /// Modification time after the change.
    pub post_mtime: Option<i64>,
    /// Error code for a failed step.
    pub error_code: Option<&'a str>,
}

/// Finishes a step. Returns `false` if no step has this identifier.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn finish_item(
    conn: &mut SqliteConnection,
    item_id: i64,
    completion: &ItemCompletion<'_>,
) -> Result<bool> {
    let result = sqlx::query(
        "UPDATE operation_items SET status = ?2, post_hash = ?3, post_size = ?4, \
         post_mtime = ?5, error_code = ?6 WHERE item_id = ?1",
    )
    .bind(item_id)
    .bind(completion.status)
    .bind(completion.post_hash)
    .bind(completion.post_size)
    .bind(completion.post_mtime)
    .bind(completion.error_code)
    .execute(conn)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Stores the snapshot identifier of a step that was created after the item row (S6-05).
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn set_snapshot(
    conn: &mut SqliteConnection,
    item_id: i64,
    snapshot_id: Option<&str>,
) -> Result<bool> {
    let result = sqlx::query("UPDATE operation_items SET snapshot_id = ?2 WHERE item_id = ?1")
        .bind(item_id)
        .bind(snapshot_id)
        .execute(conn)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Stores the observed state after the file system action while the item is still `pending`.
///
/// A crash between this write and the `done` transition leaves a row whose `post_*` values are
/// known; the startup recovery uses them to recognise that the action did run (REC-02,
/// DATABASE.md 10). Returns `false` if no step has this identifier.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn record_post(
    conn: &mut SqliteConnection,
    item_id: i64,
    post_hash: Option<&[u8]>,
    post_size: Option<i64>,
    post_mtime: Option<i64>,
) -> Result<bool> {
    let result = sqlx::query(
        "UPDATE operation_items SET post_hash = ?2, post_size = ?3, post_mtime = ?4 \
         WHERE item_id = ?1",
    )
    .bind(item_id)
    .bind(post_hash)
    .bind(post_size)
    .bind(post_mtime)
    .execute(conn)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Returns the steps of an operation in their stored order.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn items(conn: &mut SqliteConnection, op_id: OperationId) -> Result<Vec<OperationItem>> {
    Ok(
        sqlx::query_as("SELECT * FROM operation_items WHERE op_id = ?1 ORDER BY seq")
            .bind(op_id.to_string())
            .fetch_all(conn)
            .await?,
    )
}

/// A value for the SQLite arguments of [`list`].
enum Bind<'a> {
    Status(OperationStatus),
    Text(&'a str),
    Integer(i64),
}
