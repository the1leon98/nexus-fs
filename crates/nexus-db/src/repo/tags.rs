//! Tables `tags` and `file_tags`: user-defined labels of entries (DATABASE.md 6.17).
//!
//! A tag belongs to the installation, not to a root: one tag can label entries of several storage
//! areas. Deleting an entry or a tag removes the assignment through the foreign key cascade.

use sqlx::sqlite::SqliteRow;
use sqlx::{AssertSqlSafe, FromRow, Row, SqliteConnection};
use uuid::Uuid;

use crate::error::Result;

/// A row of `tags`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tag {
    /// Identifier, a lowercase UUID.
    pub tag_id: String,
    /// Display text.
    pub name: String,
    /// Comparison key of `name`; unique, so two tags never differ only in case.
    pub name_key: String,
    /// `#rrggbb`, or `None` for the default colour of the interface.
    pub color: Option<String>,
    /// Creation time.
    pub created_at: i64,
}

impl<'r> FromRow<'r, SqliteRow> for Tag {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        Ok(Self {
            tag_id: row.try_get("tag_id")?,
            name: row.try_get("name")?,
            name_key: row.try_get("name_key")?,
            color: row.try_get("color")?,
            created_at: row.try_get("created_at")?,
        })
    }
}

/// Creates a tag and returns its identifier.
///
/// # Errors
/// Fails if `name_key` is already taken or `color` is not `#rrggbb`.
pub async fn create(
    conn: &mut SqliteConnection,
    name: &str,
    name_key: &str,
    color: Option<&str>,
    created_at: i64,
) -> Result<String> {
    let tag_id = Uuid::now_v7().to_string();
    sqlx::query(
        "INSERT INTO tags (tag_id, name, name_key, color, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
    )
    .bind(&tag_id)
    .bind(name)
    .bind(name_key)
    .bind(color)
    .bind(created_at)
    .execute(conn)
    .await?;
    Ok(tag_id)
}

/// Returns one tag.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn get(conn: &mut SqliteConnection, tag_id: &str) -> Result<Option<Tag>> {
    Ok(sqlx::query_as("SELECT * FROM tags WHERE tag_id = ?1")
        .bind(tag_id)
        .fetch_optional(conn)
        .await?)
}

/// Returns all tags in a stable order.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn list(conn: &mut SqliteConnection) -> Result<Vec<Tag>> {
    Ok(
        sqlx::query_as("SELECT * FROM tags ORDER BY name_key, tag_id")
            .fetch_all(conn)
            .await?,
    )
}

/// Renames a tag. Returns `false` if no tag has this identifier.
///
/// # Errors
/// Fails if `name_key` is already used by another tag.
pub async fn rename(
    conn: &mut SqliteConnection,
    tag_id: &str,
    name: &str,
    name_key: &str,
) -> Result<bool> {
    let result = sqlx::query("UPDATE tags SET name = ?2, name_key = ?3 WHERE tag_id = ?1")
        .bind(tag_id)
        .bind(name)
        .bind(name_key)
        .execute(conn)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Sets or clears the colour of a tag.
///
/// # Errors
/// Fails if `color` is not `#rrggbb` or the statement cannot be executed.
pub async fn set_color(
    conn: &mut SqliteConnection,
    tag_id: &str,
    color: Option<&str>,
) -> Result<bool> {
    let result = sqlx::query("UPDATE tags SET color = ?2 WHERE tag_id = ?1")
        .bind(tag_id)
        .bind(color)
        .execute(conn)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Deletes a tag; its assignments disappear with it.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn delete(conn: &mut SqliteConnection, tag_id: &str) -> Result<bool> {
    let result = sqlx::query("DELETE FROM tags WHERE tag_id = ?1")
        .bind(tag_id)
        .execute(conn)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Labels an entry. Assigning the same tag twice changes nothing.
///
/// Returns `false` if the entry already had the tag.
///
/// # Errors
/// Fails if the entry or the tag does not exist.
pub async fn assign(
    conn: &mut SqliteConnection,
    entry_id: i64,
    tag_id: &str,
    added_by: &str,
    added_at: i64,
) -> Result<bool> {
    let result = sqlx::query(
        "INSERT INTO file_tags (entry_id, tag_id, added_by, added_at) VALUES (?1, ?2, ?3, ?4) \
         ON CONFLICT (entry_id, tag_id) DO NOTHING",
    )
    .bind(entry_id)
    .bind(tag_id)
    .bind(added_by)
    .bind(added_at)
    .execute(conn)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Removes a label from an entry. Returns `false` if the entry did not have it.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn unassign(conn: &mut SqliteConnection, entry_id: i64, tag_id: &str) -> Result<bool> {
    let result = sqlx::query("DELETE FROM file_tags WHERE entry_id = ?1 AND tag_id = ?2")
        .bind(entry_id)
        .bind(tag_id)
        .execute(conn)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Returns the tags of one entry in a stable order.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn of_entry(conn: &mut SqliteConnection, entry_id: i64) -> Result<Vec<Tag>> {
    Ok(sqlx::query_as(
        "SELECT tags.* FROM tags JOIN file_tags ON file_tags.tag_id = tags.tag_id \
         WHERE file_tags.entry_id = ?1 ORDER BY tags.name_key, tags.tag_id",
    )
    .bind(entry_id)
    .fetch_all(conn)
    .await?)
}

/// Returns the internal identifiers of all entries with this tag.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn entries(conn: &mut SqliteConnection, tag_id: &str) -> Result<Vec<i64>> {
    Ok(
        sqlx::query_scalar("SELECT entry_id FROM file_tags WHERE tag_id = ?1 ORDER BY entry_id")
            .bind(tag_id)
            .fetch_all(conn)
            .await?,
    )
}

/// A tag together with the entry it labels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryTag {
    /// Internal identifier of the entry.
    pub entry_id: i64,
    /// The tag.
    pub tag: Tag,
}

impl<'r> FromRow<'r, SqliteRow> for EntryTag {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        Ok(Self {
            entry_id: row.try_get("entry_id")?,
            tag: Tag::from_row(row)?,
        })
    }
}

/// Returns the tags of several entries, each entry grouped together.
///
/// Entries without tags are absent from the result.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn of_entries(conn: &mut SqliteConnection, entry_ids: &[i64]) -> Result<Vec<EntryTag>> {
    if entry_ids.is_empty() {
        return Ok(Vec::new());
    }
    let placeholders = vec!["?"; entry_ids.len()].join(", ");
    let sql = format!(
        "SELECT file_tags.entry_id, tags.* FROM tags \
         JOIN file_tags ON file_tags.tag_id = tags.tag_id \
         WHERE file_tags.entry_id IN ({placeholders}) \
         ORDER BY file_tags.entry_id, tags.name_key, tags.tag_id"
    );
    let mut query = sqlx::query_as::<_, EntryTag>(AssertSqlSafe(sql));
    for entry_id in entry_ids {
        query = query.bind(entry_id);
    }
    Ok(query.fetch_all(conn).await?)
}
