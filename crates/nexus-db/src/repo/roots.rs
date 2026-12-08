//! Table `storage_roots`: folders managed by NEXUS.

use nexus_protocol::RootId;
use sqlx::sqlite::SqliteRow;
use sqlx::{FromRow, Row, SqliteConnection};

use super::parse_uuid;
use crate::error::Result;

/// Who owns the folder structure of a root.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(rename_all = "lowercase")]
pub enum RootKind {
    /// An existing folder of the user.
    Native,
    /// A folder created by NEXUS.
    Managed,
}

/// Availability of a root.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(rename_all = "lowercase")]
pub enum RootStatus {
    /// The volume is present.
    Online,
    /// The volume is missing.
    Offline,
    /// The root cannot be read.
    Error,
    /// A scan is running.
    Scanning,
}

/// A row of `storage_roots`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StorageRoot {
    /// Public identifier.
    pub root_id: RootId,
    /// Native or managed.
    pub kind: RootKind,
    /// Name shown to the user, 1 to 100 characters.
    pub display_name: String,
    /// Volume that holds the folder.
    pub volume_id: String,
    /// Path relative to the volume, without a leading separator.
    pub rel_path: String,
    /// Comparison key of `rel_path`.
    pub rel_path_key: String,
    /// Availability.
    pub status: RootStatus,
    /// Whether reparse points are followed when reading.
    pub follow_reparse_points: bool,
    /// Whether file contents are indexed.
    pub index_content: bool,
    /// Whether contents may be sent to cloud providers.
    pub ai_cloud_allowed: bool,
    /// End of the last complete scan.
    pub last_full_scan_at: Option<i64>,
    /// Creation time.
    pub created_at: i64,
    /// Time of the last change.
    pub updated_at: i64,
}

impl<'r> FromRow<'r, SqliteRow> for StorageRoot {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        Ok(Self {
            root_id: RootId::from_uuid(parse_uuid("root_id", row.try_get("root_id")?)?),
            kind: row.try_get("kind")?,
            display_name: row.try_get("display_name")?,
            volume_id: row.try_get("volume_id")?,
            rel_path: row.try_get("rel_path")?,
            rel_path_key: row.try_get("rel_path_key")?,
            status: row.try_get("status")?,
            follow_reparse_points: row.try_get("follow_reparse_points")?,
            index_content: row.try_get("index_content")?,
            ai_cloud_allowed: row.try_get("ai_cloud_allowed")?,
            last_full_scan_at: row.try_get("last_full_scan_at")?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
        })
    }
}

/// Inserts a root. Its volume must already exist.
///
/// # Errors
/// Fails if a constraint is violated, for example for a folder that is already a root.
pub async fn insert(conn: &mut SqliteConnection, root: &StorageRoot) -> Result<()> {
    sqlx::query(
        "INSERT INTO storage_roots (root_id, kind, display_name, volume_id, rel_path, \
         rel_path_key, status, follow_reparse_points, index_content, ai_cloud_allowed, \
         last_full_scan_at, created_at, updated_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13)",
    )
    .bind(root.root_id.to_string())
    .bind(root.kind)
    .bind(&root.display_name)
    .bind(&root.volume_id)
    .bind(&root.rel_path)
    .bind(&root.rel_path_key)
    .bind(root.status)
    .bind(root.follow_reparse_points)
    .bind(root.index_content)
    .bind(root.ai_cloud_allowed)
    .bind(root.last_full_scan_at)
    .bind(root.created_at)
    .bind(root.updated_at)
    .execute(conn)
    .await?;
    Ok(())
}

/// Returns one root.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn get(conn: &mut SqliteConnection, root_id: RootId) -> Result<Option<StorageRoot>> {
    Ok(
        sqlx::query_as("SELECT * FROM storage_roots WHERE root_id = ?1")
            .bind(root_id.to_string())
            .fetch_optional(conn)
            .await?,
    )
}

/// Returns all roots in the order in which they were added.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn list(conn: &mut SqliteConnection) -> Result<Vec<StorageRoot>> {
    Ok(
        sqlx::query_as("SELECT * FROM storage_roots ORDER BY created_at, root_id")
            .fetch_all(conn)
            .await?,
    )
}

/// Overwrites all columns of an existing root except `root_id` and `created_at`.
///
/// # Errors
/// Fails if a constraint is violated.
pub async fn update(conn: &mut SqliteConnection, root: &StorageRoot) -> Result<bool> {
    let result = sqlx::query(
        "UPDATE storage_roots SET kind = ?2, display_name = ?3, volume_id = ?4, rel_path = ?5, \
         rel_path_key = ?6, status = ?7, follow_reparse_points = ?8, index_content = ?9, \
         ai_cloud_allowed = ?10, last_full_scan_at = ?11, updated_at = ?12 WHERE root_id = ?1",
    )
    .bind(root.root_id.to_string())
    .bind(root.kind)
    .bind(&root.display_name)
    .bind(&root.volume_id)
    .bind(&root.rel_path)
    .bind(&root.rel_path_key)
    .bind(root.status)
    .bind(root.follow_reparse_points)
    .bind(root.index_content)
    .bind(root.ai_cloud_allowed)
    .bind(root.last_full_scan_at)
    .bind(root.updated_at)
    .execute(conn)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Removes a root from the database. Files on disk are never touched.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn delete(conn: &mut SqliteConnection, root_id: RootId) -> Result<bool> {
    let result = sqlx::query("DELETE FROM storage_roots WHERE root_id = ?1")
        .bind(root_id.to_string())
        .execute(conn)
        .await?;
    Ok(result.rows_affected() > 0)
}
