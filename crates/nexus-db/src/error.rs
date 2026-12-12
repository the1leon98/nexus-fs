//! Error type of the persistence layer.

use std::path::PathBuf;

/// Result alias used throughout this crate.
pub type Result<T, E = DbError> = std::result::Result<T, E>;

/// Everything that can go wrong in the persistence layer.
#[derive(Debug, thiserror::Error)]
pub enum DbError {
    /// The database was written by a newer NEXUS version. It is left untouched.
    #[error("database schema version {found} is newer than the supported version {supported}")]
    SchemaTooNew {
        /// Highest version recorded in the database.
        found: i64,
        /// Highest version known to this build.
        supported: i64,
    },

    /// A read-only open was requested for a database that does not exist.
    #[error("database does not exist: {}", .0.display())]
    ReadOnlyMissing(PathBuf),

    /// `PRAGMA quick_check` reported damage.
    #[error("database integrity check failed: {0}")]
    Corrupt(String),

    /// A directory for the database or a backup could not be created.
    #[error("cannot create directory {}", path.display())]
    CreateDir {
        /// The directory that was requested.
        path: PathBuf,
        /// The underlying operating system error.
        source: std::io::Error,
    },

    /// A file operation on NEXUS's own database files failed.
    #[error("cannot {operation} {}", path.display())]
    File {
        /// What was attempted, for example "rename" or "copy".
        operation: &'static str,
        /// The file that could not be changed.
        path: PathBuf,
        /// The underlying operating system error.
        source: std::io::Error,
    },

    /// SQLite expects UTF-8 file names.
    #[error("path is not valid UTF-8: {}", .0.display())]
    NonUtf8Path(PathBuf),

    /// A migration failed and was rolled back.
    #[error("database migration failed")]
    Migration(#[from] sqlx::migrate::MigrateError),

    /// An operation status would change along a transition that DATABASE.md 6.8 forbids.
    #[error("operation status cannot change from {from} to {to}")]
    InvalidTransition {
        /// Current status as stored in the database.
        from: String,
        /// Requested next status.
        to: String,
    },

    /// Any other database error, including violated constraints.
    #[error(transparent)]
    Sqlx(#[from] sqlx::Error),
}

impl DbError {
    /// Whether the error comes from a violated `UNIQUE` or `PRIMARY KEY` constraint.
    #[must_use]
    pub fn is_unique_violation(&self) -> bool {
        matches!(self, Self::Sqlx(sqlx::Error::Database(error)) if error.is_unique_violation())
    }

    /// Whether the file is damaged rather than merely unreadable for another reason.
    ///
    /// SQLite reports damage either through [`DbError::Corrupt`] from `PRAGMA quick_check` or as
    /// `SQLITE_CORRUPT` (11) / `SQLITE_NOTADB` (26) while opening the file.
    #[must_use]
    pub fn is_corrupt(&self) -> bool {
        match self {
            Self::Corrupt(_) => true,
            Self::Sqlx(sqlx::Error::Database(error)) => {
                matches!(error.code().as_deref(), Some("11" | "26"))
                    || error.message().contains("file is not a database")
                    || error.message().contains("database disk image is malformed")
            }
            _ => false,
        }
    }
}
