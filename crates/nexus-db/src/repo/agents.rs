//! Table `agent_profiles`: agent profiles and their limits (DATABASE.md 6.12).

use sqlx::sqlite::SqliteRow;
use sqlx::{FromRow, Row, SqliteConnection};

use crate::error::Result;

/// A row of `agent_profiles`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentProfile {
    /// Slug, `[a-z0-9-]{2,40}`.
    pub profile_id: String,
    /// Name shown to the user.
    pub display_name: String,
    /// Disabled profiles are denied everything.
    pub enabled: bool,
    /// Maximum calls per minute (enforced from S6-08).
    pub rate_limit_per_min: i64,
    /// Maximum bytes returned by `files.read` for this agent.
    pub max_read_bytes: i64,
    /// Creation time.
    pub created_at: i64,
    /// Time of the last change.
    pub updated_at: i64,
}

impl<'r> FromRow<'r, SqliteRow> for AgentProfile {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        Ok(Self {
            profile_id: row.try_get("profile_id")?,
            display_name: row.try_get("display_name")?,
            enabled: row.try_get("enabled")?,
            rate_limit_per_min: row.try_get("rate_limit_per_min")?,
            max_read_bytes: row.try_get("max_read_bytes")?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
        })
    }
}

/// Inserts a profile. Its identifier must be unique.
///
/// # Errors
/// Fails if a constraint is violated, for example a duplicate or invalid slug.
pub async fn insert(conn: &mut SqliteConnection, profile: &AgentProfile) -> Result<()> {
    sqlx::query(
        "INSERT INTO agent_profiles (profile_id, display_name, enabled, rate_limit_per_min, \
         max_read_bytes, created_at, updated_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
    )
    .bind(&profile.profile_id)
    .bind(&profile.display_name)
    .bind(profile.enabled)
    .bind(profile.rate_limit_per_min)
    .bind(profile.max_read_bytes)
    .bind(profile.created_at)
    .bind(profile.updated_at)
    .execute(conn)
    .await?;
    Ok(())
}

/// Returns one profile.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn get(conn: &mut SqliteConnection, profile_id: &str) -> Result<Option<AgentProfile>> {
    Ok(
        sqlx::query_as("SELECT * FROM agent_profiles WHERE profile_id = ?1")
            .bind(profile_id)
            .fetch_optional(conn)
            .await?,
    )
}

/// Returns all profiles in the order in which they were created.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn list(conn: &mut SqliteConnection) -> Result<Vec<AgentProfile>> {
    Ok(
        sqlx::query_as("SELECT * FROM agent_profiles ORDER BY created_at, profile_id")
            .fetch_all(conn)
            .await?,
    )
}

/// Overwrites all columns except `profile_id` and `created_at`.
///
/// # Errors
/// Fails if a constraint is violated.
pub async fn update(conn: &mut SqliteConnection, profile: &AgentProfile) -> Result<bool> {
    let result = sqlx::query(
        "UPDATE agent_profiles SET display_name = ?2, enabled = ?3, rate_limit_per_min = ?4, \
         max_read_bytes = ?5, updated_at = ?6 WHERE profile_id = ?1",
    )
    .bind(&profile.profile_id)
    .bind(&profile.display_name)
    .bind(profile.enabled)
    .bind(profile.rate_limit_per_min)
    .bind(profile.max_read_bytes)
    .bind(profile.updated_at)
    .execute(conn)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Deletes a profile. Returns `false` if it does not exist.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn delete(conn: &mut SqliteConnection, profile_id: &str) -> Result<bool> {
    let result = sqlx::query("DELETE FROM agent_profiles WHERE profile_id = ?1")
        .bind(profile_id)
        .execute(conn)
        .await?;
    Ok(result.rows_affected() > 0)
}
