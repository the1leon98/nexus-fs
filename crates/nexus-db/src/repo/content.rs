//! Table `content_index`: which files were searched for text and with which extractor.

use sqlx::sqlite::SqliteRow;
use sqlx::{FromRow, Row, SqliteConnection};

use crate::error::Result;

/// A row of `content_index`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentIndex {
    /// The indexed file.
    pub entry_id: i64,
    /// BLAKE3 hash of the indexed content, 32 bytes.
    pub indexed_hash: Vec<u8>,
    /// Extractor that produced the text, for example `plaintext-v1`.
    pub extractor: String,
    /// Number of characters that were indexed.
    pub char_count: i64,
    /// Whether only a prefix of the file was indexed.
    pub truncated: bool,
    /// Time of the last extraction.
    pub indexed_at: i64,
}

impl<'r> FromRow<'r, SqliteRow> for ContentIndex {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        Ok(Self {
            entry_id: row.try_get("entry_id")?,
            indexed_hash: row.try_get("indexed_hash")?,
            extractor: row.try_get("extractor")?,
            char_count: row.try_get("char_count")?,
            truncated: row.try_get("truncated")?,
            indexed_at: row.try_get("indexed_at")?,
        })
    }
}

/// Inserts or replaces the content index row of a file.
///
/// This only manages the bookkeeping table. Writing the text into `file_content_fts` happens in
/// the content extractor (S3-06).
///
/// # Errors
/// Fails if the entry does not exist or a constraint is violated.
pub async fn upsert(conn: &mut SqliteConnection, content: &ContentIndex) -> Result<()> {
    sqlx::query(
        "INSERT INTO content_index (entry_id, indexed_hash, extractor, char_count, truncated, \
         indexed_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6) \
         ON CONFLICT (entry_id) DO UPDATE SET \
         indexed_hash = excluded.indexed_hash, extractor = excluded.extractor, \
         char_count = excluded.char_count, truncated = excluded.truncated, \
         indexed_at = excluded.indexed_at",
    )
    .bind(content.entry_id)
    .bind(&content.indexed_hash)
    .bind(&content.extractor)
    .bind(content.char_count)
    .bind(content.truncated)
    .bind(content.indexed_at)
    .execute(conn)
    .await?;
    Ok(())
}

/// Returns the content index row of a file.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn get(conn: &mut SqliteConnection, entry_id: i64) -> Result<Option<ContentIndex>> {
    Ok(
        sqlx::query_as("SELECT * FROM content_index WHERE entry_id = ?1")
            .bind(entry_id)
            .fetch_optional(conn)
            .await?,
    )
}

/// Deletes the content index row of a file.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn delete(conn: &mut SqliteConnection, entry_id: i64) -> Result<bool> {
    let result = sqlx::query("DELETE FROM content_index WHERE entry_id = ?1")
        .bind(entry_id)
        .execute(conn)
        .await?;
    Ok(result.rows_affected() > 0)
}
