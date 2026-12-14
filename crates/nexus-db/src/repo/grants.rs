//! Table `permission_grants`: rights of agent principals per storage root (DATABASE.md 6.13).
//!
//! Only `agent:*` principals have rows (D-145). Humans have all rights in the core.

use nexus_protocol::RootId;
use sqlx::sqlite::SqliteRow;
use sqlx::{FromRow, Row, SqliteConnection};

use super::parse_uuid;
use crate::error::Result;

/// A grantable permission as stored in `permission_grants.permission`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GrantPermission {
    /// Read files and folders.
    Read,
    /// Search the index.
    Search,
    /// Create files and folders.
    Create,
    /// Change file content.
    Modify,
    /// Rename and move entries.
    Move,
    /// Delete entries. Not grantable to agents in v0.1 (D-107); the database rejects it.
    Delete,
}

impl GrantPermission {
    /// Wire and database spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Read => "filesystem.read",
            Self::Search => "filesystem.search",
            Self::Create => "filesystem.create",
            Self::Modify => "filesystem.modify",
            Self::Move => "filesystem.move",
            Self::Delete => "filesystem.delete",
        }
    }

    /// Parses a stored permission.
    #[must_use]
    pub fn from_db_str(text: &str) -> Option<Self> {
        match text {
            "filesystem.read" => Some(Self::Read),
            "filesystem.search" => Some(Self::Search),
            "filesystem.create" => Some(Self::Create),
            "filesystem.modify" => Some(Self::Modify),
            "filesystem.move" => Some(Self::Move),
            "filesystem.delete" => Some(Self::Delete),
            _ => None,
        }
    }
}

/// How a permission is applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GrantMode {
    /// The agent may do it directly.
    Allow,
    /// The agent needs human approval first.
    ApprovalRequired,
}

impl GrantMode {
    /// Wire and database spelling.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Allow => "allow",
            Self::ApprovalRequired => "approval_required",
        }
    }

    /// Parses a stored mode.
    #[must_use]
    pub fn from_db_str(text: &str) -> Option<Self> {
        match text {
            "allow" => Some(Self::Allow),
            "approval_required" => Some(Self::ApprovalRequired),
            _ => None,
        }
    }
}

/// A row of `permission_grants`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Grant {
    /// Agent principal, `agent:<profile_id>`.
    pub principal: String,
    /// Storage root.
    pub root_id: RootId,
    /// Permission.
    pub permission: GrantPermission,
    /// Direct or with approval.
    pub mode: GrantMode,
    /// Creation time.
    pub created_at: i64,
}

fn decode_enum<T>(
    column: &str,
    text: &str,
    parse: impl FnOnce(&str) -> Option<T>,
) -> sqlx::Result<T> {
    parse(text).ok_or_else(|| sqlx::Error::ColumnDecode {
        index: column.to_owned(),
        source: format!("unknown value {text:?}").into(),
    })
}

impl<'r> FromRow<'r, SqliteRow> for Grant {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        let permission: String = row.try_get("permission")?;
        let mode: String = row.try_get("mode")?;
        Ok(Self {
            principal: row.try_get("principal")?,
            root_id: RootId::from_uuid(parse_uuid("root_id", row.try_get("root_id")?)?),
            permission: decode_enum("permission", &permission, GrantPermission::from_db_str)?,
            mode: decode_enum("mode", &mode, GrantMode::from_db_str)?,
            created_at: row.try_get("created_at")?,
        })
    }
}

/// Inserts or replaces one grant.
///
/// # Errors
/// Fails if a constraint or the delete trigger is violated.
pub async fn set(conn: &mut SqliteConnection, grant: &Grant) -> Result<()> {
    sqlx::query(
        "INSERT INTO permission_grants (principal, root_id, permission, mode, created_at) \
         VALUES (?1, ?2, ?3, ?4, ?5) \
         ON CONFLICT (principal, root_id, permission) DO UPDATE SET mode = excluded.mode",
    )
    .bind(&grant.principal)
    .bind(grant.root_id.to_string())
    .bind(grant.permission.as_str())
    .bind(grant.mode.as_str())
    .bind(grant.created_at)
    .execute(conn)
    .await?;
    Ok(())
}

/// Returns one grant, or `None` if the agent has no grant for this root and permission.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn get(
    conn: &mut SqliteConnection,
    principal: &str,
    root_id: RootId,
    permission: GrantPermission,
) -> Result<Option<Grant>> {
    Ok(sqlx::query_as(
        "SELECT * FROM permission_grants \
         WHERE principal = ?1 AND root_id = ?2 AND permission = ?3",
    )
    .bind(principal)
    .bind(root_id.to_string())
    .bind(permission.as_str())
    .fetch_optional(conn)
    .await?)
}

/// Returns all grants, optionally only those of one principal, ordered by root and permission.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn list(conn: &mut SqliteConnection, principal: Option<&str>) -> Result<Vec<Grant>> {
    match principal {
        Some(principal) => Ok(sqlx::query_as(
            "SELECT * FROM permission_grants WHERE principal = ?1 \
             ORDER BY root_id, permission",
        )
        .bind(principal)
        .fetch_all(conn)
        .await?),
        None => Ok(sqlx::query_as(
            "SELECT * FROM permission_grants ORDER BY principal, root_id, permission",
        )
        .fetch_all(conn)
        .await?),
    }
}

/// Returns the grants of one principal on one root.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn for_root(
    conn: &mut SqliteConnection,
    principal: &str,
    root_id: RootId,
) -> Result<Vec<Grant>> {
    Ok(sqlx::query_as(
        "SELECT * FROM permission_grants WHERE principal = ?1 AND root_id = ?2 \
         ORDER BY permission",
    )
    .bind(principal)
    .bind(root_id.to_string())
    .fetch_all(conn)
    .await?)
}

/// Deletes one grant. Returns `false` if it did not exist.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn remove(
    conn: &mut SqliteConnection,
    principal: &str,
    root_id: RootId,
    permission: GrantPermission,
) -> Result<bool> {
    let result = sqlx::query(
        "DELETE FROM permission_grants \
         WHERE principal = ?1 AND root_id = ?2 AND permission = ?3",
    )
    .bind(principal)
    .bind(root_id.to_string())
    .bind(permission.as_str())
    .execute(conn)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Deletes the grants of one principal on one root. Returns how many rows were removed.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn clear_root(
    conn: &mut SqliteConnection,
    principal: &str,
    root_id: RootId,
) -> Result<u64> {
    let result = sqlx::query("DELETE FROM permission_grants WHERE principal = ?1 AND root_id = ?2")
        .bind(principal)
        .bind(root_id.to_string())
        .execute(conn)
        .await?;
    Ok(result.rows_affected())
}

/// Deletes all grants of one principal, used when its profile is removed.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn delete_for_principal(conn: &mut SqliteConnection, principal: &str) -> Result<u64> {
    let result = sqlx::query("DELETE FROM permission_grants WHERE principal = ?1")
        .bind(principal)
        .execute(conn)
        .await?;
    Ok(result.rows_affected())
}
