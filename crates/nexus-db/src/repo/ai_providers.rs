//! Table `ai_providers`: configured model providers (DATABASE.md 6.18, S7-01).
//!
//! API keys never appear in this table. `secret_ref` only names the entry in the Windows
//! Credential Manager; the key itself lives in the `SecretStore` of `nexus-ai`.

use sqlx::sqlite::SqliteRow;
use sqlx::{FromRow, Row, SqliteConnection};

use crate::error::Result;

/// Supported provider adapter kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
pub enum ProviderKind {
    /// OpenAI-compatible Chat Completions API.
    #[sqlx(rename = "openai_compatible")]
    OpenAiCompatible,
}

/// Configured locality of a provider. Whether it is effective depends on the URL (D-146).
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(rename_all = "lowercase")]
pub enum ProviderLocality {
    /// Intended to run on this PC.
    Local,
    /// A remote cloud provider.
    Cloud,
}

/// A row of `ai_providers`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AiProvider {
    /// Stable slug identifying the provider and its secret entry.
    pub provider_id: String,
    /// Adapter kind.
    pub kind: ProviderKind,
    /// Name shown to the user.
    pub display_name: String,
    /// Base URL without a trailing slash requirement.
    pub base_url: String,
    /// Default model name.
    pub default_model: String,
    /// Configured locality.
    pub locality: ProviderLocality,
    /// Credential Manager target name, or `None` when no secret is stored.
    pub secret_ref: Option<String>,
    /// Whether file contents may be sent to this provider.
    pub allow_file_content: bool,
    /// Whether the provider is enabled.
    pub enabled: bool,
    /// Creation time in Unix milliseconds.
    pub created_at: i64,
    /// Time of the last change in Unix milliseconds.
    pub updated_at: i64,
}

impl<'r> FromRow<'r, SqliteRow> for AiProvider {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        Ok(Self {
            provider_id: row.try_get("provider_id")?,
            kind: row.try_get("kind")?,
            display_name: row.try_get("display_name")?,
            base_url: row.try_get("base_url")?,
            default_model: row.try_get("default_model")?,
            locality: row.try_get("locality")?,
            secret_ref: row.try_get("secret_ref")?,
            allow_file_content: row.try_get("allow_file_content")?,
            enabled: row.try_get("enabled")?,
            created_at: row.try_get("created_at")?,
            updated_at: row.try_get("updated_at")?,
        })
    }
}

/// Inserts a provider.
///
/// # Errors
/// Fails if a constraint is violated, for example for a duplicate identifier or an invalid URL.
pub async fn insert(conn: &mut SqliteConnection, provider: &AiProvider) -> Result<()> {
    sqlx::query(
        "INSERT INTO ai_providers (provider_id, kind, display_name, base_url, default_model, \
         locality, secret_ref, allow_file_content, enabled, created_at, updated_at) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
    )
    .bind(&provider.provider_id)
    .bind(provider.kind)
    .bind(&provider.display_name)
    .bind(&provider.base_url)
    .bind(&provider.default_model)
    .bind(provider.locality)
    .bind(&provider.secret_ref)
    .bind(provider.allow_file_content)
    .bind(provider.enabled)
    .bind(provider.created_at)
    .bind(provider.updated_at)
    .execute(conn)
    .await?;
    Ok(())
}

/// Returns one provider.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn get(conn: &mut SqliteConnection, provider_id: &str) -> Result<Option<AiProvider>> {
    Ok(
        sqlx::query_as("SELECT * FROM ai_providers WHERE provider_id = ?1")
            .bind(provider_id)
            .fetch_optional(conn)
            .await?,
    )
}

/// Returns all providers in creation order.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn list(conn: &mut SqliteConnection) -> Result<Vec<AiProvider>> {
    Ok(
        sqlx::query_as("SELECT * FROM ai_providers ORDER BY created_at, provider_id")
            .fetch_all(conn)
            .await?,
    )
}

/// Overwrites all mutable columns of an existing provider except `provider_id` and `created_at`.
///
/// # Errors
/// Fails if a constraint is violated or the statement cannot be executed.
pub async fn update(conn: &mut SqliteConnection, provider: &AiProvider) -> Result<bool> {
    let result = sqlx::query(
        "UPDATE ai_providers SET kind = ?2, display_name = ?3, base_url = ?4, default_model = ?5, \
         locality = ?6, secret_ref = ?7, allow_file_content = ?8, enabled = ?9, updated_at = ?10 \
         WHERE provider_id = ?1",
    )
    .bind(&provider.provider_id)
    .bind(provider.kind)
    .bind(&provider.display_name)
    .bind(&provider.base_url)
    .bind(&provider.default_model)
    .bind(provider.locality)
    .bind(&provider.secret_ref)
    .bind(provider.allow_file_content)
    .bind(provider.enabled)
    .bind(provider.updated_at)
    .execute(conn)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Deletes a provider and returns whether a row existed.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn delete(conn: &mut SqliteConnection, provider_id: &str) -> Result<bool> {
    let result = sqlx::query("DELETE FROM ai_providers WHERE provider_id = ?1")
        .bind(provider_id)
        .execute(conn)
        .await?;
    Ok(result.rows_affected() > 0)
}
