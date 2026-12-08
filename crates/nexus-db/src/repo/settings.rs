//! Table `settings`: JSON values by key. Valid keys are defined by the core. Never store secrets.

use serde_json::Value;
use sqlx::sqlite::SqliteRow;
use sqlx::{FromRow, Row, SqliteConnection};

use super::json_column;
use crate::error::Result;

/// A row of `settings`.
#[derive(Debug, Clone, PartialEq)]
pub struct Setting {
    /// Key in dot notation, for example `daemon.idle_shutdown_minutes`.
    pub key: String,
    /// Value.
    pub value: Value,
    /// Time of the last change.
    pub updated_at: i64,
}

impl<'r> FromRow<'r, SqliteRow> for Setting {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        Ok(Self {
            key: row.try_get("key")?,
            value: json_column(row, "value_json")?.unwrap_or(Value::Null),
            updated_at: row.try_get("updated_at")?,
        })
    }
}

/// Inserts a setting.
///
/// # Errors
/// Fails if the key already exists.
pub async fn insert(conn: &mut SqliteConnection, setting: &Setting) -> Result<()> {
    sqlx::query("INSERT INTO settings (key, value_json, updated_at) VALUES (?1, ?2, ?3)")
        .bind(&setting.key)
        .bind(setting.value.to_string())
        .bind(setting.updated_at)
        .execute(conn)
        .await?;
    Ok(())
}

/// Returns one setting.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn get(conn: &mut SqliteConnection, key: &str) -> Result<Option<Setting>> {
    Ok(sqlx::query_as("SELECT * FROM settings WHERE key = ?1")
        .bind(key)
        .fetch_optional(conn)
        .await?)
}

/// Returns all settings ordered by key.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn list(conn: &mut SqliteConnection) -> Result<Vec<Setting>> {
    Ok(sqlx::query_as("SELECT * FROM settings ORDER BY key")
        .fetch_all(conn)
        .await?)
}

/// Replaces the value of an existing setting.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn update(conn: &mut SqliteConnection, setting: &Setting) -> Result<bool> {
    let result = sqlx::query("UPDATE settings SET value_json = ?2, updated_at = ?3 WHERE key = ?1")
        .bind(&setting.key)
        .bind(setting.value.to_string())
        .bind(setting.updated_at)
        .execute(conn)
        .await?;
    Ok(result.rows_affected() > 0)
}
