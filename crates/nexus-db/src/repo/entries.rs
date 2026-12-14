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
    /// Byte-comparable natural sort key of `name` (DATABASE.md 6.3, D-137).
    pub sort_key: String,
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
                sort_key: row.try_get("sort_key")?,
            },
        })
    }
}

const UPSERT: &str = "INSERT INTO file_entries (\
    uid, root_id, parent_id, name, name_key, rel_path, rel_path_key, kind, ext, size, \
    created_at, modified_at, attributes, link_count, fs_file_id, reparse_tag, reparse_target, \
    dir_case_sensitive, content_hash, hash_mtime, index_state, index_error, scan_generation, \
    indexed_at, sort_key\
) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, \
    ?19, ?20, ?21, ?22, ?23, ?24, ?25) \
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
    indexed_at = excluded.indexed_at, \
    sort_key = excluded.sort_key";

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
            .bind(&entry.sort_key)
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

/// What a [`page_children`] call keeps from the folder's children.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ChildFilter {
    /// Kinds to keep; `None` keeps all. Folders first is a property of the listing, not a filter.
    pub kinds: Option<Vec<EntryKind>>,
    /// Lower-case extensions without a dot; empty keeps every extension.
    pub extensions: Vec<String>,
}

impl ChildFilter {
    /// SQL suffix for the filter and the values of its placeholders.
    fn sql(&self) -> (String, Vec<String>) {
        let mut sql = String::new();
        if let Some(kinds) = &self.kinds {
            let names: Vec<&str> = kinds.iter().map(kind_name).collect();
            sql.push_str(&format!(" AND kind IN ({})", names.join(", ")));
        }
        let mut extensions = Vec::new();
        if !self.extensions.is_empty() {
            let placeholders = vec!["?"; self.extensions.len()].join(", ");
            sql.push_str(&format!(" AND (kind = 'dir' OR ext IN ({placeholders}))"));
            extensions.clone_from(&self.extensions);
        }
        (sql, extensions)
    }
}

fn kind_name(kind: &EntryKind) -> &'static str {
    match kind {
        EntryKind::File => "'file'",
        EntryKind::Dir => "'dir'",
        EntryKind::Symlink => "'symlink'",
        EntryKind::Junction => "'junction'",
        EntryKind::ReparseOther => "'reparse_other'",
    }
}

/// One value of a keyset cursor, in the type of the sorted column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SortValue {
    /// No value; used for the name sort.
    Nothing,
    /// Time or size.
    Integer(i64),
    /// Lower-case extension; used for the kind sort.
    Text(String),
}

/// Position of the last entry of a page (D-137).
///
/// The database continues behind this position instead of an offset, so entries that are added or
/// removed between two pages neither repeat nor hide others.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChildCursor {
    /// Folders always come first in both directions.
    pub is_folder: bool,
    /// Value of the sorted column.
    pub value: SortValue,
    /// Natural sort key of `name`.
    pub sort_key: String,
    /// Name exactly as on disk; unique within a folder.
    pub name: String,
}

/// One page of the direct children of a folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChildPage {
    /// The entries of the page in the requested order.
    pub entries: Vec<FileEntry>,
    /// Number of folders below the folder, after the filter.
    pub folders: u64,
    /// Number of files and links below the folder, after the filter.
    pub files: u64,
    /// Whether more entries follow behind the page.
    pub has_more: bool,
}

/// A value for the SQLite arguments of [`page_children`].
enum Bind<'a> {
    Integer(i64),
    Text(&'a str),
}

/// Returns one page of the direct children of a folder, sorted and paginated in SQL (D-137).
///
/// Folders come first in both directions, then the sorted value, then the natural `sort_key`, then
/// the exact name. This is the order of `list::page` in the core; `files.list` compares both paths.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn page_children(
    conn: &mut SqliteConnection,
    parent_id: i64,
    sort: EntrySort,
    order: SortOrder,
    filter: &ChildFilter,
    after: Option<&ChildCursor>,
    limit: u32,
) -> Result<ChildPage> {
    let (filter_sql, extensions) = filter.sql();
    let (folders, files) = counts(conn, parent_id, &filter_sql, &extensions).await?;

    let mut entries = Vec::new();
    let mut has_more = false;
    let mut remaining = limit;

    // A page behind a folder cursor continues with the next folders; behind a file cursor the
    // folder group is already complete. A folder without subfolders skips the folder query, which
    // would otherwise read every entry of the folder (D-137).
    if folders > 0 && after.is_none_or(|cursor| cursor.is_folder) {
        let prefix = format!("parent_id = ? AND kind = 'dir'{filter_sql}");
        let (sql, binds) = group_query(
            &prefix,
            sort,
            order,
            &extensions,
            after.filter(|cursor| cursor.is_folder),
            remaining + 1,
        );
        let rows = fetch(conn, parent_id, sql, binds).await?;
        let more = usize::try_from(remaining).is_ok_and(|space| rows.len() > space);
        take(&mut entries, rows, remaining);
        remaining -= u32::try_from(entries.len()).unwrap_or(remaining);
        has_more |= more;
    }

    if !has_more {
        let prefix = format!("parent_id = ? AND kind <> 'dir'{filter_sql}");
        let (sql, binds) = group_query(
            &prefix,
            sort,
            order,
            &extensions,
            after.filter(|cursor| !cursor.is_folder),
            remaining + 1,
        );
        let rows = fetch(conn, parent_id, sql, binds).await?;
        let more = usize::try_from(remaining).is_ok_and(|space| rows.len() > space);
        take(&mut entries, rows, remaining);
        has_more |= more;
    }

    Ok(ChildPage {
        entries,
        folders,
        files,
        has_more,
    })
}

/// Keeps at most `space` rows of `rows` and appends them to `entries`.
fn take(entries: &mut Vec<FileEntry>, mut rows: Vec<FileEntry>, space: u32) {
    if let Ok(space) = usize::try_from(space) {
        rows.truncate(space);
    }
    entries.append(&mut rows);
}

/// Counts the folders and the other entries below a folder, after the filter.
async fn counts(
    conn: &mut SqliteConnection,
    parent_id: i64,
    filter_sql: &str,
    extensions: &[String],
) -> Result<(u64, u64)> {
    let sql = format!(
        "SELECT coalesce(sum(kind = 'dir'), 0), coalesce(sum(kind <> 'dir'), 0) \
         FROM file_entries WHERE parent_id = ?{filter_sql}"
    );
    let mut query = sqlx::query_as::<_, (i64, i64)>(AssertSqlSafe(sql)).bind(parent_id);
    for extension in extensions {
        query = query.bind(extension.clone());
    }
    let (folders, files) = query.fetch_one(conn).await?;
    Ok((
        u64::try_from(folders).unwrap_or(0),
        u64::try_from(files).unwrap_or(0),
    ))
}

/// Builds one group query (folders or the other entries) with placeholders in binding order.
fn group_query<'a>(
    prefix: &str,
    sort: EntrySort,
    order: SortOrder,
    extensions: &'a [String],
    after: Option<&'a ChildCursor>,
    limit: u32,
) -> (String, Vec<Bind<'a>>) {
    let direction = match order {
        SortOrder::Asc => "ASC",
        SortOrder::Desc => "DESC",
    };
    let comparator = match order {
        SortOrder::Asc => ">",
        SortOrder::Desc => "<",
    };
    let value_column = match sort {
        EntrySort::Name => None,
        EntrySort::Modified => Some("modified_at"),
        EntrySort::Size => Some("coalesce(size, 0)"),
        EntrySort::Kind => Some("coalesce(ext, '')"),
    };
    let order_sql = match value_column {
        Some(column) => format!(
            "{column} {direction}, sort_key {direction}, name {direction}, entry_id {direction}"
        ),
        None => format!("sort_key {direction}, name {direction}, entry_id {direction}"),
    };
    let cursor_sql = match value_column {
        Some(column) => format!(" AND ({column}, sort_key, name) {comparator} (?, ?, ?)"),
        None => format!(" AND (sort_key, name) {comparator} (?, ?)"),
    };

    let mut sql = format!("SELECT * FROM file_entries WHERE {prefix}");
    let mut binds = Vec::new();
    if let Some(cursor) = after {
        sql.push_str(&cursor_sql);
        match (&cursor.value, value_column.is_some()) {
            (SortValue::Integer(value), true) => binds.push(Bind::Integer(*value)),
            (SortValue::Text(value), true) => binds.push(Bind::Text(value)),
            (SortValue::Nothing, _) => {}
            // A cursor whose value does not fit the order cannot come from this code path.
            (SortValue::Integer(_) | SortValue::Text(_), false) => {}
        }
        binds.push(Bind::Text(&cursor.sort_key));
        binds.push(Bind::Text(&cursor.name));
    }
    sql.push_str(&format!(" ORDER BY {order_sql} LIMIT ?"));

    let mut all = Vec::with_capacity(binds.len() + extensions.len() + 1);
    for extension in extensions {
        all.push(Bind::Text(extension));
    }
    all.extend(binds);
    all.push(Bind::Integer(i64::from(limit)));
    (sql, all)
}

/// Runs one group query. `parent_id` is bound first, then the extensions, cursor values and limit.
async fn fetch(
    conn: &mut SqliteConnection,
    parent_id: i64,
    sql: String,
    binds: Vec<Bind<'_>>,
) -> Result<Vec<FileEntry>> {
    let mut query = sqlx::query_as::<_, FileEntry>(AssertSqlSafe(sql)).bind(parent_id);
    for bind in binds {
        query = match bind {
            Bind::Integer(value) => query.bind(value),
            Bind::Text(value) => query.bind(value),
        };
    }
    Ok(query.fetch_all(conn).await?)
}

/// Returns one entry by its public identifier.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn get_by_uid(conn: &mut SqliteConnection, uid: FileId) -> Result<Option<FileEntry>> {
    Ok(sqlx::query_as("SELECT * FROM file_entries WHERE uid = ?1")
        .bind(uid.to_string())
        .fetch_optional(conn)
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
/// [`crate::Db::write`] so that the whole subtree changes in one transaction.
///
/// Both statements use a range on `idx_file_entries_root_rel_path`, so the work depends on the
/// moved subtree and not on the size of the storage area (BUG-005).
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
    // A range instead of `substr(rel_path_key, 1, length(?)) = ?` or `LIKE`: only `>=`/`<=` on the
    // key lets SQLite use the index. `LIKE` would additionally ignore ASCII case and move `a\…`
    // when `A` moves in a case-sensitive folder.
    let prefix = format!("{old_rel_path_key}\\");
    // Every descendant key starts with `prefix` (`<old key>\`). Keys compare as bytes (BINARY), and
    // `]` is the byte after `\`, so `<old key>]` is an exclusive upper bound that holds exactly the
    // descendants – whatever character follows the separator (BUG-005 review).
    let descendants = format!("{old_rel_path_key}]");
    let updated_self = sqlx::query(MOVE_SUBTREE_SELF)
        .bind(root_id.to_string())
        .bind(old_rel_path_key)
        .bind(new_rel_path)
        .bind(new_rel_path_key)
        .execute(&mut *conn)
        .await?
        .rows_affected();
    let updated_children = sqlx::query(MOVE_SUBTREE_DESCENDANTS)
        .bind(root_id.to_string())
        .bind(&prefix)
        .bind(&descendants)
        .bind(old_rel_path)
        .bind(new_rel_path)
        .bind(old_rel_path_key)
        .bind(new_rel_path_key)
        .execute(&mut *conn)
        .await?
        .rows_affected();
    Ok(updated_self + updated_children)
}

/// The statements that [`move_subtree`] runs, exposed so the query-plan test can explain them
/// (BUG-005).
#[must_use]
pub fn move_subtree_plan_queries() -> [&'static str; 2] {
    [MOVE_SUBTREE_SELF, MOVE_SUBTREE_DESCENDANTS]
}

const MOVE_SUBTREE_SELF: &str = "UPDATE file_entries \
     SET rel_path = ?3, rel_path_key = ?4 \
     WHERE root_id = ?1 AND rel_path_key = ?2";

const MOVE_SUBTREE_DESCENDANTS: &str = "UPDATE file_entries \
     SET rel_path = ?5 || substr(rel_path, length(?4) + 1), \
         rel_path_key = ?7 || substr(rel_path_key, length(?6) + 1) \
     WHERE root_id = ?1 AND rel_path_key >= ?2 AND rel_path_key < ?3";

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
