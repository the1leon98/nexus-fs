//! Table `file_entries`: the index of files and folders below a storage root.
//!
//! Paths are relative to the root, use `\` as separator and are empty for the root folder itself.
//! `rel_path_key` and `name_key` are the case-folded comparison keys built by `nexus-filesystem`;
//! this crate stores them as given. Timestamps are Unix milliseconds. Hashes are 32-byte BLOBs.

use nexus_protocol::{FileId, RootId};
use sqlx::sqlite::SqliteRow;
use sqlx::{AssertSqlSafe, FromRow, Row, SqliteConnection};

use super::parse_uuid;
use crate::error::Result;

/// Maximum number of entries that one transaction writes (DATABASE.md 9).
pub const MAX_BATCH_SIZE: usize = 1000;

/// What a `file_entries` row describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(rename_all = "snake_case")]
pub enum EntryKind {
    /// A regular file.
    File,
    /// A folder.
    Dir,
    /// A symbolic link.
    Symlink,
    /// A junction.
    Junction,
    /// Any other reparse point.
    ReparseOther,
}

/// How trustworthy an entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, sqlx::Type)]
#[sqlx(rename_all = "snake_case")]
pub enum IndexState {
    /// The entry was read successfully.
    Ok,
    /// The folder could not be read completely; the entry may be outdated.
    Stale,
    /// The entry could not be indexed.
    Error,
}

/// Property by which the children of a folder are sorted.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EntrySort {
    /// Name, using the comparison key.
    #[default]
    Name,
    /// Time of the last change.
    Modified,
    /// Size.
    Size,
    /// File name extension, folders first.
    Kind,
}

/// Direction of sorting.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SortOrder {
    /// Ascending.
    #[default]
    Asc,
    /// Descending.
    Desc,
}

/// An entry that shall be inserted or updated. Its identifier is assigned by the database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEntry {
    /// Public identifier. Kept when an entry with the same path already exists.
    pub uid: FileId,
    /// The storage root that contains the entry.
    pub root_id: RootId,
    /// Parent folder; `None` only for the entry that represents the root itself.
    pub parent_id: Option<i64>,
    /// Name exactly as on disk; empty for the root entry.
    pub name: String,
    /// Comparison key of `name`.
    pub name_key: String,
    /// Path relative to the root, without a trailing separator.
    pub rel_path: String,
    /// Comparison key of `rel_path`.
    pub rel_path_key: String,
    /// File, folder or link.
    pub kind: EntryKind,
    /// Extension without a dot and lower case; `None` for folders.
    pub ext: Option<String>,
    /// Size in bytes; `None` for folders.
    pub size: Option<i64>,
    /// Creation time on disk.
    pub created_at: i64,
    /// Time of the last change on disk.
    pub modified_at: i64,
    /// Bit mask of `FILE_ATTRIBUTE_*`.
    pub attributes: i64,
    /// Number of names (hard links) of the file.
    pub link_count: i64,
    /// Stable file identifier of the volume, 8 or 16 bytes, if supported.
    pub fs_file_id: Option<Vec<u8>>,
    /// Reparse tag, if the entry is a link.
    pub reparse_tag: Option<i64>,
    /// Reparse target for display only, if the entry is a link.
    pub reparse_target: Option<String>,
    /// Whether the folder enables case-sensitive names.
    pub dir_case_sensitive: bool,
    /// BLAKE3 hash of the content, if known for `modified_at`.
    pub content_hash: Option<Vec<u8>>,
    /// `modified_at` to which `content_hash` belongs.
    pub hash_mtime: Option<i64>,
    /// How trustworthy the entry is.
    pub index_state: IndexState,
    /// Error code when `index_state` is not `ok`.
    pub index_error: Option<String>,
    /// Generation of the last scan that saw the entry.
    pub scan_generation: i64,
    /// Time at which the entry was written.
    pub indexed_at: i64,
}

/// A stored row of `file_entries`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileEntry {
    /// Internal row identifier, used by full-text search and child listings.
    pub entry_id: i64,
    /// The entry data.
    pub entry: NewEntry,
}

impl<'r> FromRow<'r, SqliteRow> for FileEntry {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        Ok(Self {
            entry_id: row.try_get("entry_id")?,
            entry: NewEntry {
                uid: FileId::from_uuid(parse_uuid("uid", row.try_get("uid")?)?),
                root_id: RootId::from_uuid(parse_uuid("root_id", row.try_get("root_id")?)?),
                parent_id: row.try_get("parent_id")?,
                name: row.try_get("name")?,
                name_key: row.try_get("name_key")?,
                rel_path: row.try_get("rel_path")?,
                rel_path_key: row.try_get("rel_path_key")?,
                kind: row.try_get("kind")?,
                ext: row.try_get("ext")?,
                size: row.try_get("size")?,
                created_at: row.try_get("created_at")?,
                modified_at: row.try_get("modified_at")?,
                attributes: row.try_get("attributes")?,
                link_count: row.try_get("link_count")?,
                fs_file_id: row.try_get("fs_file_id")?,
                reparse_tag: row.try_get("reparse_tag")?,
                reparse_target: row.try_get("reparse_target")?,
                dir_case_sensitive: row.try_get("dir_case_sensitive")?,
                content_hash: row.try_get("content_hash")?,
                hash_mtime: row.try_get("hash_mtime")?,
                index_state: row.try_get("index_state")?,
                index_error: row.try_get("index_error")?,
                scan_generation: row.try_get("scan_generation")?,
                indexed_at: row.try_get("indexed_at")?,
            },
        })
    }
}

const UPSERT: &str = "INSERT INTO file_entries (\
    uid, root_id, parent_id, name, name_key, rel_path, rel_path_key, kind, ext, size, \
    created_at, modified_at, attributes, link_count, fs_file_id, reparse_tag, reparse_target, \
    dir_case_sensitive, content_hash, hash_mtime, index_state, index_error, scan_generation, \
    indexed_at\
) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, \
    ?19, ?20, ?21, ?22, ?23, ?24) \
ON CONFLICT (root_id, rel_path_key) DO UPDATE SET \
    parent_id = excluded.parent_id, \
    name = excluded.name, \
    name_key = excluded.name_key, \
    rel_path = excluded.rel_path, \
    rel_path_key = excluded.rel_path_key, \
    kind = excluded.kind, \
    ext = excluded.ext, \
    size = excluded.size, \
    created_at = excluded.created_at, \
    modified_at = excluded.modified_at, \
    attributes = excluded.attributes, \
    link_count = excluded.link_count, \
    fs_file_id = excluded.fs_file_id, \
    reparse_tag = excluded.reparse_tag, \
    reparse_target = excluded.reparse_target, \
    dir_case_sensitive = excluded.dir_case_sensitive, \
    content_hash = CASE WHEN file_entries.modified_at = excluded.modified_at \
                        THEN file_entries.content_hash ELSE excluded.content_hash END, \
    hash_mtime = CASE WHEN file_entries.modified_at = excluded.modified_at \
                      THEN file_entries.hash_mtime ELSE excluded.hash_mtime END, \
    index_state = excluded.index_state, \
    index_error = excluded.index_error, \
    scan_generation = excluded.scan_generation, \
    indexed_at = excluded.indexed_at";

/// Inserts entries and updates existing entries with the same `(root_id, rel_path_key)`.
///
/// `entry_id` and `uid` of an existing row are kept, because the same path is the same entry
/// (DATABASE.md 5). The content hash is kept as long as `modified_at` does not change. Call this
/// from [`crate::Db::write`] so that a batch of up to 1000 entries shares one transaction.
///
/// # Errors
/// Fails if a constraint is violated, for example for an invalid path or a duplicate name.
pub async fn upsert_batch(conn: &mut SqliteConnection, entries: &[NewEntry]) -> Result<()> {
    for entry in entries {
        sqlx::query(UPSERT)
            .bind(entry.uid.to_string())
            .bind(entry.root_id.to_string())
            .bind(entry.parent_id)
            .bind(&entry.name)
            .bind(&entry.name_key)
            .bind(&entry.rel_path)
            .bind(&entry.rel_path_key)
            .bind(entry.kind)
            .bind(&entry.ext)
            .bind(entry.size)
            .bind(entry.created_at)
            .bind(entry.modified_at)
            .bind(entry.attributes)
            .bind(entry.link_count)
            .bind(entry.fs_file_id.as_deref())
            .bind(entry.reparse_tag)
            .bind(&entry.reparse_target)
            .bind(entry.dir_case_sensitive)
            .bind(entry.content_hash.as_deref())
            .bind(entry.hash_mtime)
            .bind(entry.index_state)
            .bind(&entry.index_error)
            .bind(entry.scan_generation)
            .bind(entry.indexed_at)
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

/// Returns one entry by its internal identifier.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn get(conn: &mut SqliteConnection, entry_id: i64) -> Result<Option<FileEntry>> {
    Ok(
        sqlx::query_as("SELECT * FROM file_entries WHERE entry_id = ?1")
            .bind(entry_id)
            .fetch_optional(conn)
            .await?,
    )
}

/// Returns the number of index entries of a root, including the root entry itself.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn count_root(conn: &mut SqliteConnection, root_id: RootId) -> Result<i64> {
    Ok(
        sqlx::query_scalar("SELECT count(*) FROM file_entries WHERE root_id = ?1")
            .bind(root_id.to_string())
            .fetch_one(conn)
            .await?,
    )
}

/// Returns all indexed files of a root that are small enough to be read for content search.
///
/// Links and folders are not included. The order is deterministic.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn files_for_content(
    conn: &mut SqliteConnection,
    root_id: RootId,
    max_size: i64,
) -> Result<Vec<FileEntry>> {
    Ok(sqlx::query_as(
        "SELECT * FROM file_entries \
         WHERE root_id = ?1 AND kind = 'file' AND index_state = 'ok' \
           AND size IS NOT NULL AND size <= ?2 \
         ORDER BY rel_path_key",
    )
    .bind(root_id.to_string())
    .bind(max_size)
    .fetch_all(conn)
    .await?)
}

/// Stores the content hash of a file for the given modification time.
///
/// The condition on `modified_at` makes sure that the hash is not attached to a newer version of
/// the file. Returns `false` if the entry changed in the meantime.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn set_content_hash(
    conn: &mut SqliteConnection,
    entry_id: i64,
    hash: &[u8],
    hash_mtime: i64,
) -> Result<bool> {
    let result = sqlx::query(
        "UPDATE file_entries SET content_hash = ?2, hash_mtime = ?3 \
         WHERE entry_id = ?1 AND modified_at = ?3",
    )
    .bind(entry_id)
    .bind(hash)
    .bind(hash_mtime)
    .execute(conn)
    .await?;
    Ok(result.rows_affected() > 0)
}

/// Returns all direct children of a folder without sorting them in SQL.
///
/// `files.list` sorts with the natural name comparison in the core, so the database has to return
/// every child. The order is deterministic only to make failures reproducible.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn children_all(conn: &mut SqliteConnection, parent_id: i64) -> Result<Vec<FileEntry>> {
    Ok(sqlx::query_as(
        "SELECT * FROM file_entries WHERE parent_id = ?1 ORDER BY rel_path_key, entry_id",
    )
    .bind(parent_id)
    .fetch_all(conn)
    .await?)
}

/// Returns the entry at a path below a root.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn get_by_rel_path(
    conn: &mut SqliteConnection,
    root_id: RootId,
    rel_path_key: &str,
) -> Result<Option<FileEntry>> {
    Ok(
        sqlx::query_as("SELECT * FROM file_entries WHERE root_id = ?1 AND rel_path_key = ?2")
            .bind(root_id.to_string())
            .bind(rel_path_key)
            .fetch_optional(conn)
            .await?,
    )
}

/// Returns the entry that a file identifier of the volume belongs to.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn get_by_file_id(
    conn: &mut SqliteConnection,
    root_id: RootId,
    fs_file_id: &[u8],
) -> Result<Option<FileEntry>> {
    Ok(
        sqlx::query_as("SELECT * FROM file_entries WHERE root_id = ?1 AND fs_file_id = ?2")
            .bind(root_id.to_string())
            .bind(fs_file_id)
            .fetch_optional(conn)
            .await?,
    )
}

/// Returns one page of the direct children of a folder.
///
/// The order is deterministic: the selected property, then `entry_id`. Natural sorting and
/// cursors are added with `files.list` in S3-07.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn children(
    conn: &mut SqliteConnection,
    parent_id: i64,
    sort: EntrySort,
    order: SortOrder,
    offset: u32,
    limit: u32,
) -> Result<Vec<FileEntry>> {
    let sort = match sort {
        EntrySort::Name => "name_key",
        EntrySort::Modified => "modified_at",
        EntrySort::Size => "size",
        EntrySort::Kind => "coalesce(ext, '')",
    };
    let order = match order {
        SortOrder::Asc => "ASC",
        SortOrder::Desc => "DESC",
    };
    let sql = format!(
        "SELECT * FROM file_entries WHERE parent_id = ?1 \
         ORDER BY {sort} {order}, entry_id {order} LIMIT ?2 OFFSET ?3"
    );
    Ok(sqlx::query_as::<_, FileEntry>(AssertSqlSafe(sql))
        .bind(parent_id)
        .bind(limit)
        .bind(offset)
        .fetch_all(conn)
        .await?)
}

/// Returns the number of direct children of a folder.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn count_children(conn: &mut SqliteConnection, parent_id: i64) -> Result<i64> {
    Ok(
        sqlx::query_scalar("SELECT count(*) FROM file_entries WHERE parent_id = ?1")
            .bind(parent_id)
            .fetch_one(conn)
            .await?,
    )
}

/// Moves a folder and all its descendants to a new path inside the same root.
///
/// Only `rel_path` and `rel_path_key` are changed; the moved folder's `parent_id`, `name` and
/// `name_key` are updated separately (for example with [`upsert_batch`]). Call this from
/// [`crate::Db::write`] so that the whole subtree changes in one transaction. `%`, `_` and `\`
/// in the old path are escaped, so a sibling whose name only looks similar is not touched.
///
/// Returns the number of changed rows.
///
/// # Errors
/// Fails if a constraint is violated.
pub async fn move_subtree(
    conn: &mut SqliteConnection,
    root_id: RootId,
    old_rel_path: &str,
    old_rel_path_key: &str,
    new_rel_path: &str,
    new_rel_path_key: &str,
) -> Result<u64> {
    // A plain prefix comparison instead of `LIKE`: SQLite's `LIKE` ignores ASCII case, which would
    // also move `a\…` when `A` is moved in a case-sensitive folder.
    let prefix = format!("{old_rel_path_key}\\");
    let result = sqlx::query(
        "UPDATE file_entries \
         SET rel_path = ?4 || substr(rel_path, length(?3) + 1), \
             rel_path_key = ?6 || substr(rel_path_key, length(?5) + 1) \
         WHERE root_id = ?1 AND (rel_path_key = ?5 OR substr(rel_path_key, 1, length(?2)) = ?2)",
    )
    .bind(root_id.to_string())
    .bind(&prefix)
    .bind(old_rel_path)
    .bind(new_rel_path)
    .bind(old_rel_path_key)
    .bind(new_rel_path_key)
    .execute(&mut *conn)
    .await?;
    Ok(result.rows_affected())
}

/// Inserts or updates any number of entries in batches of at most [`MAX_BATCH_SIZE`].
///
/// Call this from [`crate::Db::write`] so that all batches share one transaction.
///
/// # Errors
/// Fails if a constraint is violated or the statement cannot be executed.
pub async fn upsert_batches(conn: &mut SqliteConnection, entries: &[NewEntry]) -> Result<()> {
    for chunk in entries.chunks(MAX_BATCH_SIZE) {
        upsert_batch(conn, chunk).await?;
    }
    Ok(())
}

/// Sets `name` and `name_key` of one entry and nothing else.
///
/// The reconciliation uses this to move a group of swapped names out of the way: the unique
/// constraint on `(parent_id, name_key)` is checked per statement, so writing the final names only
/// works when the rows involved no longer hold the old ones.
///
/// Returns `false` if no entry with this identifier exists.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn set_name(
    conn: &mut SqliteConnection,
    entry_id: i64,
    name: &str,
    name_key: &str,
) -> Result<bool> {
    let result =
        sqlx::query("UPDATE file_entries SET name = ?2, name_key = ?3 WHERE entry_id = ?1")
            .bind(entry_id)
            .bind(name)
            .bind(name_key)
            .execute(conn)
            .await?;
    Ok(result.rows_affected() > 0)
}

/// Deletes the children of a folder that were not seen by the given generation.
///
/// Descendants are removed by the foreign key cascade. Only call this after the whole folder was
/// read successfully (DATABASE.md 11).
///
/// Returns the number of directly deleted rows.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn delete_older_generation(
    conn: &mut SqliteConnection,
    parent_id: i64,
    generation: i64,
) -> Result<u64> {
    let result =
        sqlx::query("DELETE FROM file_entries WHERE parent_id = ?1 AND scan_generation < ?2")
            .bind(parent_id)
            .bind(generation)
            .execute(&mut *conn)
            .await?;
    Ok(result.rows_affected())
}

/// Deletes one entry and, through the foreign key cascade, its descendants.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn delete(conn: &mut SqliteConnection, entry_id: i64) -> Result<bool> {
    let result = sqlx::query("DELETE FROM file_entries WHERE entry_id = ?1")
        .bind(entry_id)
        .execute(&mut *conn)
        .await?;
    Ok(result.rows_affected() > 0)
}
