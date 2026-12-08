//! Table `volumes`: drives that hold or held a storage root.

use sqlx::SqliteConnection;

use crate::error::Result;

/// File system of a volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
pub enum FsType {
    /// NTFS.
    #[sqlx(rename = "NTFS")]
    Ntfs,
    /// ReFS.
    #[sqlx(rename = "ReFS")]
    Refs,
    /// exFAT.
    #[sqlx(rename = "exFAT")]
    ExFat,
    /// FAT32.
    #[sqlx(rename = "FAT32")]
    Fat32,
    /// Anything else.
    #[sqlx(rename = "other")]
    Other,
}

/// A row of `volumes`.
#[derive(Debug, Clone, PartialEq, Eq, sqlx::FromRow)]
pub struct Volume {
    /// Volume GUID path, for example `\\?\Volume{…}\`.
    pub volume_id: String,
    /// Volume serial number.
    pub serial: i64,
    /// File system.
    pub fs_type: FsType,
    /// Volume label.
    pub label: Option<String>,
    /// Last known mount point, for display only.
    pub last_mount_point: Option<String>,
    /// Whether file IDs are stable on this file system.
    pub supports_file_ids: bool,
    /// Whether the drive is removable.
    pub is_removable: bool,
    /// Last time the volume was present.
    pub last_seen_at: i64,
}

/// Inserts a volume.
///
/// # Errors
/// Fails if the volume already exists or a constraint is violated.
pub async fn insert(conn: &mut SqliteConnection, volume: &Volume) -> Result<()> {
    sqlx::query(
        "INSERT INTO volumes (volume_id, serial, fs_type, label, last_mount_point, \
         supports_file_ids, is_removable, last_seen_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
    )
    .bind(&volume.volume_id)
    .bind(volume.serial)
    .bind(volume.fs_type)
    .bind(&volume.label)
    .bind(&volume.last_mount_point)
    .bind(volume.supports_file_ids)
    .bind(volume.is_removable)
    .bind(volume.last_seen_at)
    .execute(conn)
    .await?;
    Ok(())
}

/// Returns one volume.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn get(conn: &mut SqliteConnection, volume_id: &str) -> Result<Option<Volume>> {
    Ok(sqlx::query_as("SELECT * FROM volumes WHERE volume_id = ?1")
        .bind(volume_id)
        .fetch_optional(conn)
        .await?)
}

/// Returns all volumes ordered by ID.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn list(conn: &mut SqliteConnection) -> Result<Vec<Volume>> {
    Ok(sqlx::query_as("SELECT * FROM volumes ORDER BY volume_id")
        .fetch_all(conn)
        .await?)
}

/// Overwrites all columns of an existing volume except its ID.
///
/// # Errors
/// Fails if a constraint is violated.
pub async fn update(conn: &mut SqliteConnection, volume: &Volume) -> Result<bool> {
    let result = sqlx::query(
        "UPDATE volumes SET serial = ?2, fs_type = ?3, label = ?4, last_mount_point = ?5, \
         supports_file_ids = ?6, is_removable = ?7, last_seen_at = ?8 WHERE volume_id = ?1",
    )
    .bind(&volume.volume_id)
    .bind(volume.serial)
    .bind(volume.fs_type)
    .bind(&volume.label)
    .bind(&volume.last_mount_point)
    .bind(volume.supports_file_ids)
    .bind(volume.is_removable)
    .bind(volume.last_seen_at)
    .execute(conn)
    .await?;
    Ok(result.rows_affected() > 0)
}
