//! Database copies via `VACUUM INTO`.
//!
//! The only direct file system access of this crate is here: creating the folders that hold the
//! database and its backups. Both belong to NEXUS itself; user files are never touched.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use sqlx::SqliteConnection;

use crate::error::{DbError, Result};

pub(crate) fn ensure_parent_dir(path: &Path) -> Result<()> {
    match path.parent() {
        Some(dir) if !dir.as_os_str().is_empty() => {
            std::fs::create_dir_all(dir).map_err(|source| DbError::CreateDir {
                path: dir.to_path_buf(),
                source,
            })
        }
        _ => Ok(()),
    }
}

/// Copies the database into a new file. SQLite refuses to overwrite an existing one.
pub(crate) async fn vacuum_into(conn: &mut SqliteConnection, path: &Path) -> Result<()> {
    let target = path
        .to_str()
        .ok_or_else(|| DbError::NonUtf8Path(path.to_path_buf()))?;
    ensure_parent_dir(path)?;
    sqlx::query("VACUUM INTO ?1")
        .bind(target)
        .execute(conn)
        .await?;
    Ok(())
}

/// Names the copy taken before migrating to `version`.
///
/// A copy left by an earlier failed attempt is kept, so a retry gets a time suffix.
pub(crate) fn pre_migration_name(version: i64, dir: &Path) -> PathBuf {
    let name = PathBuf::from(format!("pre-migration-{version}.db"));
    if !dir.join(&name).exists() {
        return name;
    }
    let millis = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis());
    PathBuf::from(format!("pre-migration-{version}-{millis}.db"))
}
