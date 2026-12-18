//! Database copies via `VACUUM INTO`.
//!
//! The only direct file system access of this crate is here: creating the folders that hold the
//! database and its backups. Both belong to NEXUS itself; user files are never touched.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use sqlx::sqlite::SqliteConnectOptions;
use sqlx::{Connection, SqliteConnection};

use crate::error::{DbError, Result};

/// How many daily database copies are kept (DATABASE.md 10, REC-04).
pub const DAILY_BACKUPS: usize = 7;

/// Milliseconds of one day; the daily copy is named after the day number.
const DAY_MS: i64 = 24 * 60 * 60 * 1000;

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

/// Name of the daily copy for the day that contains `now_ms` (Unix milliseconds).
#[must_use]
pub fn daily_backup_name(now_ms: i64) -> String {
    format!("daily-{}.db", now_ms.div_euclid(DAY_MS))
}

/// Removes the oldest daily copies so that at most [`DAILY_BACKUPS`] remain.
///
/// Only NEXUS's own backup files are touched. A file whose name does not follow the
/// `daily-<day>.db` shape is left alone.
pub(crate) fn prune_daily_backups(dir: &Path) -> Result<()> {
    let mut copies = daily_backups(dir)?;
    while copies.len() > DAILY_BACKUPS {
        let (_, oldest) = copies.remove(0);
        std::fs::remove_file(&oldest).map_err(|source| DbError::File {
            operation: "remove an old daily backup",
            path: oldest,
            source,
        })?;
    }
    Ok(())
}

/// Returns the daily copies as `(day, path)`, oldest first.
fn daily_backups(dir: &Path) -> Result<Vec<(i64, PathBuf)>> {
    let mut copies = Vec::new();
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(copies),
        Err(source) => {
            return Err(DbError::File {
                operation: "list the backup folder",
                path: dir.to_path_buf(),
                source,
            });
        }
    };
    for entry in entries {
        let entry = entry.map_err(|source| DbError::File {
            operation: "list the backup folder",
            path: dir.to_path_buf(),
            source,
        })?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        let Some(day) = name
            .strip_prefix("daily-")
            .and_then(|rest| rest.strip_suffix(".db"))
            .and_then(|day| day.parse::<i64>().ok())
        else {
            continue;
        };
        copies.push((day, entry.path()));
    }
    copies.sort_by_key(|(day, _)| *day);
    Ok(copies)
}

/// Moves the damaged database (and its WAL files) aside and restores the newest valid copy.
///
/// The damaged file is never deleted: it becomes `<database>.corrupt-<millis>`. Every file in
/// `backup_dir` is tried newest first; a copy counts as valid when `PRAGMA quick_check` reports
/// `ok` on a read-only connection.
///
/// Returns the restored copy, or `None` when no valid copy exists. The caller then opens a new,
/// empty database (DATABASE.md 10).
///
/// # Errors
/// Fails if the damaged file cannot be renamed or a copy cannot be written.
pub async fn recover_database(
    database_path: &Path,
    backup_dir: &Path,
    now_ms: i64,
) -> Result<Option<PathBuf>> {
    move_aside(database_path, now_ms)?;
    for suffix in ["-wal", "-shm"] {
        let sidecar = PathBuf::from(format!("{}{suffix}", database_path.display()));
        if sidecar.exists() {
            move_aside(&sidecar, now_ms)?;
        }
    }

    for candidate in backups_newest_first(backup_dir)? {
        if !file_is_healthy(&candidate).await? {
            continue;
        }
        ensure_parent_dir(database_path)?;
        std::fs::copy(&candidate, database_path).map_err(|source| DbError::File {
            operation: "restore a backup",
            path: database_path.to_path_buf(),
            source,
        })?;
        return Ok(Some(candidate));
    }
    Ok(None)
}

fn move_aside(path: &Path, now_ms: i64) -> Result<PathBuf> {
    if !path.exists() {
        return Ok(path.to_path_buf());
    }
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("nexus.db");
    let mut target = path.with_file_name(format!("{name}.corrupt-{now_ms}"));
    let mut counter = 1_u32;
    while target.exists() {
        target = path.with_file_name(format!("{name}.corrupt-{now_ms}-{counter}"));
        counter = counter.saturating_add(1);
    }
    rename_when_released(path, &target).map_err(|source| DbError::File {
        operation: "move a damaged database aside",
        path: path.to_path_buf(),
        source,
    })?;
    Ok(target)
}

/// How often and how long a rename is retried while another handle still holds the file.
const RELEASE_ATTEMPTS: u32 = 40;
const RELEASE_PAUSE: std::time::Duration = std::time::Duration::from_millis(50);

/// Renames `from` to `to`, waiting up to two seconds while the file is still held open.
///
/// On Windows a SQLite connection that failed or was just dropped closes its file handle on its
/// own worker thread, so for a moment the damaged file cannot be renamed (sharing violation).
/// This runs once, on the rare recovery path at start-up, so a short blocking pause is fine.
fn rename_when_released(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut attempt = 1;
    loop {
        match std::fs::rename(from, to) {
            Err(error) if attempt < RELEASE_ATTEMPTS && is_held_open(&error) => {
                attempt += 1;
                std::thread::sleep(RELEASE_PAUSE);
            }
            result => return result,
        }
    }
}

/// `ERROR_ACCESS_DENIED`, `ERROR_SHARING_VIOLATION` and `ERROR_LOCK_VIOLATION`.
fn is_held_open(error: &std::io::Error) -> bool {
    cfg!(windows) && matches!(error.raw_os_error(), Some(5 | 32 | 33))
}

/// Returns every `.db` file of the backup folder, newest first.
fn backups_newest_first(dir: &Path) -> Result<Vec<PathBuf>> {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(source) => {
            return Err(DbError::File {
                operation: "list the backup folder",
                path: dir.to_path_buf(),
                source,
            });
        }
    };
    let mut files = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|source| DbError::File {
            operation: "list the backup folder",
            path: dir.to_path_buf(),
            source,
        })?;
        let path = entry.path();
        if path.extension().is_some_and(|extension| extension == "db") {
            files.push(path);
        }
    }
    files.sort_by_key(|path| {
        std::cmp::Reverse(
            path.metadata()
                .and_then(|metadata| metadata.modified())
                .ok(),
        )
    });
    Ok(files)
}

/// Checks one backup read-only, so a candidate is never changed while it is examined.
async fn file_is_healthy(path: &Path) -> Result<bool> {
    let options = SqliteConnectOptions::new()
        .filename(path)
        .read_only(true)
        .busy_timeout(std::time::Duration::from_secs(5));
    let mut conn = match SqliteConnection::connect_with(&options).await {
        Ok(conn) => conn,
        Err(_) => return Ok(false),
    };
    let report: std::result::Result<Vec<String>, sqlx::Error> =
        sqlx::query_scalar("PRAGMA quick_check")
            .fetch_all(&mut conn)
            .await;
    let _ = conn.close().await;
    Ok(matches!(report, Ok(report) if report.len() == 1 && report[0] == "ok"))
}
