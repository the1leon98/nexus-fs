//! Name search over the file index (`file_name_fts`, DATABASE.md 6.4).
//!
//! The match expression is built by the caller and always bound as a parameter; this module never
//! sees raw user text in SQL. All conditions (permitted roots, filters, tags, cursor) are applied
//! in SQL, so only the rows of one page are read (D-137).

use std::collections::BTreeMap;

use sqlx::sqlite::SqliteRow;
use sqlx::{AssertSqlSafe, FromRow, Row, SqliteConnection};

use super::entries::{EntryKind, FileEntry, SortOrder, SortValue};
use crate::error::Result;

/// More results than this are not counted for `type_counts`.
pub const TYPE_COUNT_LIMIT: u32 = 10_000;

/// Order of search results.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchSort {
    /// Exact name, then a match at the name start, then a substring; shorter names first.
    Relevance,
    /// Natural name order.
    Name,
    /// Time of the last change.
    Modified,
    /// Size.
    Size,
}

/// What a search keeps. The core fills it from the protocol filter.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SearchFilter {
    /// Kinds to keep; `None` keeps all.
    pub kinds: Option<Vec<EntryKind>>,
    /// Lower-case extensions without a dot; empty keeps every extension.
    pub extensions: Vec<String>,
    /// Entries changed at or after this time.
    pub modified_after: Option<i64>,
    /// Entries changed at or before this time.
    pub modified_before: Option<i64>,
    /// Entries of at least this size.
    pub min_size: Option<i64>,
    /// Entries of at most this size.
    pub max_size: Option<i64>,
    /// Entries that have all of these tags.
    pub tag_ids: Vec<String>,
}

/// Position of the last hit of a page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchCursor {
    /// Relevance rank: 0 exact name, 1 name start, 2 substring; 0 without a text query.
    pub rank: i64,
    /// Number of characters of the name; shorter names come first at the same rank.
    pub name_length: i64,
    /// Value of the sorted column.
    pub value: SortValue,
    /// Natural sort key of `name`.
    pub sort_key: String,
    /// Name exactly as on disk.
    pub name: String,
    /// Internal identifier, the last tie-break across roots.
    pub entry_id: i64,
}

/// One search call, prepared for SQL.
#[derive(Debug, Clone)]
pub struct SearchRequest<'a> {
    /// FTS5 `MATCH` expression for a query of at least three characters.
    pub match_expression: Option<&'a str>,
    /// Case-folded prefix for a query of one or two characters.
    pub prefix_key: Option<&'a str>,
    /// Case-folded whole query, used for the relevance rank of a full-text search.
    pub query_key: Option<&'a str>,
    /// Root identifiers that the caller may search.
    /// An empty list gives no hits (it never means "all roots").
    pub roots: &'a [String],
    /// Restrictions from the caller.
    pub filter: &'a SearchFilter,
    /// Order of the results.
    pub sort: SearchSort,
    /// Direction of the order.
    pub order: SortOrder,
    /// Position to continue behind, or `None` for the first page.
    pub after: Option<&'a SearchCursor>,
    /// Maximum number of rows of this page.
    pub limit: u32,
}

/// One page of search results.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchPage {
    /// The hits of the page.
    pub entries: Vec<FileEntry>,
    /// Whether more hits follow behind the page.
    pub has_more: bool,
}

/// Position of the last hit of a content search.
#[derive(Debug, Clone, PartialEq)]
pub struct ContentCursor {
    /// `bm25` score of the last hit; smaller is better.
    pub score: f64,
    /// Natural sort key of `name`.
    pub sort_key: String,
    /// Name exactly as on disk.
    pub name: String,
    /// Internal identifier, the last tie-break.
    pub entry_id: i64,
}

/// One content search call, prepared for SQL.
#[derive(Debug, Clone)]
pub struct ContentRequest<'a> {
    /// Safe FTS5 `MATCH` expression, or `None` to list everything with indexed content.
    pub match_expression: Option<&'a str>,
    /// Root identifiers that the caller may search and read.
    /// An empty list gives no hits (it never means "all roots").
    pub roots: &'a [String],
    /// Restrictions from the caller.
    pub filter: &'a SearchFilter,
    /// Position to continue behind, or `None` for the first page.
    pub after: Option<&'a ContentCursor>,
    /// Maximum number of rows of this page.
    pub limit: u32,
}

/// One hit of a content search.
#[derive(Debug, Clone, PartialEq)]
pub struct ContentHit {
    /// The entry that matched.
    pub entry: FileEntry,
    /// `bm25` score of the hit; smaller is better.
    pub score: f64,
}

impl<'r> FromRow<'r, SqliteRow> for ContentHit {
    fn from_row(row: &'r SqliteRow) -> sqlx::Result<Self> {
        Ok(Self {
            entry: FileEntry::from_row(row)?,
            score: row.try_get("score")?,
        })
    }
}

/// One page of content matches.
#[derive(Debug, Clone, PartialEq)]
pub struct ContentPage {
    /// The hits of the page, best match first.
    pub entries: Vec<ContentHit>,
    /// Whether more hits follow behind the page.
    pub has_more: bool,
}

/// A value for the SQLite arguments.
enum Bind<'a> {
    Integer(i64),
    Real(f64),
    Text(&'a str),
}

/// Returns one page of name matches.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn by_name(
    conn: &mut SqliteConnection,
    request: &SearchRequest<'_>,
) -> Result<SearchPage> {
    if request.roots.is_empty() {
        // No permitted root means no hits, never "every root".
        return Ok(SearchPage {
            entries: Vec::new(),
            has_more: false,
        });
    }
    let (sql, binds) = build(request, request.after, "*", request.limit.saturating_add(1));
    let mut rows = fetch(conn, sql, binds).await?;
    let has_more = usize::try_from(request.limit).is_ok_and(|limit| rows.len() > limit);
    if has_more {
        rows.truncate(usize::try_from(request.limit).unwrap_or(0));
    }
    Ok(SearchPage {
        entries: rows,
        has_more,
    })
}

/// Counts the results per extension over all hits, at most [`TYPE_COUNT_LIMIT`].
///
/// Returns the counts, whether more hits were not counted, and the number of all hits.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn type_counts(
    conn: &mut SqliteConnection,
    request: &SearchRequest<'_>,
) -> Result<(BTreeMap<String, u64>, bool, u64)> {
    if request.roots.is_empty() {
        return Ok((BTreeMap::new(), false, 0));
    }
    let (sql, binds) = build(
        request,
        None,
        "coalesce(ext, '')",
        TYPE_COUNT_LIMIT.saturating_add(1),
    );
    let extensions = fetch_extensions(conn, sql, binds).await?;
    let capped = usize::try_from(TYPE_COUNT_LIMIT).is_ok_and(|limit| extensions.len() > limit);
    let total = u64::try_from(
        extensions
            .len()
            .min(usize::try_from(TYPE_COUNT_LIMIT).unwrap_or(usize::MAX)),
    )
    .unwrap_or(u64::MAX);
    let mut counts = BTreeMap::new();
    for extension in extensions
        .into_iter()
        .take(usize::try_from(TYPE_COUNT_LIMIT).unwrap_or(0))
    {
        if !extension.is_empty() {
            *counts.entry(extension).or_insert(0) += 1;
        }
    }
    Ok((counts, capped, total))
}

/// Builds the SQL of one page or of the extension count.
fn build<'a>(
    request: &'a SearchRequest<'a>,
    after: Option<&'a SearchCursor>,
    select: &str,
    limit: u32,
) -> (String, Vec<Bind<'a>>) {
    let mut binds = Vec::new();
    let mut sql = String::from("SELECT ");
    sql.push_str(select);
    sql.push_str(" FROM (SELECT file_entries.*, ");

    // The relevance rank is part of the sorting and has to be available in the outer query.
    if let Some(key) = request.query_key {
        sql.push_str(
            "CASE WHEN file_entries.name_key = ? THEN 0 \
             WHEN substr(file_entries.name_key, 1, length(?)) = ? THEN 1 ELSE 2 END",
        );
        binds.push(Bind::Text(key));
        binds.push(Bind::Text(key));
        binds.push(Bind::Text(key));
    } else if request.prefix_key.is_some() {
        sql.push('1');
    } else {
        sql.push('0');
    }
    sql.push_str(" AS rank, length(file_entries.name) AS name_length FROM ");

    if let Some(expression) = request.match_expression {
        sql.push_str(
            "file_name_fts JOIN file_entries ON file_entries.entry_id = file_name_fts.rowid",
        );
        sql.push_str(" WHERE file_name_fts MATCH ?");
        binds.push(Bind::Text(expression));
    } else {
        sql.push_str("file_entries WHERE 1 = 1");
        if let Some(prefix) = request.prefix_key {
            sql.push_str(" AND file_entries.name_key LIKE ? ESCAPE '\\'");
            binds.push(Bind::Text(prefix));
        }
    }

    // The callers above return early for an empty list, so the filter is always present.
    push_root_filter(&mut sql, &mut binds, request.roots);
    push_filters(&mut sql, &mut binds, request.filter);
    sql.push_str(") AS hits");

    let direction = match request.order {
        SortOrder::Asc => "ASC",
        SortOrder::Desc => "DESC",
    };
    let comparator = match request.order {
        SortOrder::Asc => ">",
        SortOrder::Desc => "<",
    };
    let order_sql = match request.sort {
        SearchSort::Relevance => format!(
            "rank {direction}, name_length {direction}, sort_key {direction}, \
             name {direction}, entry_id {direction}"
        ),
        SearchSort::Name => {
            format!("sort_key {direction}, name {direction}, entry_id {direction}")
        }
        SearchSort::Modified => format!(
            "modified_at {direction}, sort_key {direction}, name {direction}, entry_id {direction}"
        ),
        SearchSort::Size => format!(
            "coalesce(size, 0) {direction}, sort_key {direction}, name {direction}, \
             entry_id {direction}"
        ),
    };

    if let Some(cursor) = after {
        let columns = match request.sort {
            SearchSort::Relevance => "(rank, name_length, sort_key, name, entry_id)",
            SearchSort::Name => "(sort_key, name, entry_id)",
            SearchSort::Modified => "(modified_at, sort_key, name, entry_id)",
            SearchSort::Size => "(coalesce(size, 0), sort_key, name, entry_id)",
        };
        let placeholders = match request.sort {
            SearchSort::Relevance => 5,
            SearchSort::Name => 3,
            SearchSort::Modified | SearchSort::Size => 4,
        };
        sql.push_str(&format!(" WHERE {columns} {comparator} ("));
        push_placeholders(&mut sql, placeholders);
        sql.push(')');
        if request.sort == SearchSort::Relevance {
            binds.push(Bind::Integer(cursor.rank));
            binds.push(Bind::Integer(cursor.name_length));
        } else if let SortValue::Integer(value) = cursor.value {
            binds.push(Bind::Integer(value));
        }
        binds.push(Bind::Text(&cursor.sort_key));
        binds.push(Bind::Text(&cursor.name));
        binds.push(Bind::Integer(cursor.entry_id));
    }

    sql.push_str(&format!(" ORDER BY {order_sql} LIMIT ?"));
    binds.push(Bind::Integer(i64::from(limit)));
    (sql, binds)
}

/// Returns one page of content matches, best `bm25` score first.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn by_content(
    conn: &mut SqliteConnection,
    request: &ContentRequest<'_>,
) -> Result<ContentPage> {
    if request.roots.is_empty() {
        // No permitted root means no hits, never "every root".
        return Ok(ContentPage {
            entries: Vec::new(),
            has_more: false,
        });
    }
    let (sql, binds) = build_content(request, request.after, "*", request.limit.saturating_add(1));
    let mut rows = fetch_hits(conn, sql, binds).await?;
    let has_more = usize::try_from(request.limit).is_ok_and(|limit| rows.len() > limit);
    if has_more {
        rows.truncate(usize::try_from(request.limit).unwrap_or(0));
    }
    Ok(ContentPage {
        entries: rows,
        has_more,
    })
}

/// Counts the content hits per extension, at most [`TYPE_COUNT_LIMIT`].
///
/// Returns the counts, whether more hits were not counted, and the number of all hits.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn content_type_counts(
    conn: &mut SqliteConnection,
    request: &ContentRequest<'_>,
) -> Result<(BTreeMap<String, u64>, bool, u64)> {
    if request.roots.is_empty() {
        return Ok((BTreeMap::new(), false, 0));
    }
    let (sql, binds) = build_content(
        request,
        None,
        "coalesce(ext, '')",
        TYPE_COUNT_LIMIT.saturating_add(1),
    );
    let extensions = fetch_extensions(conn, sql, binds).await?;
    let capped = usize::try_from(TYPE_COUNT_LIMIT).is_ok_and(|limit| extensions.len() > limit);
    let total = u64::try_from(
        extensions
            .len()
            .min(usize::try_from(TYPE_COUNT_LIMIT).unwrap_or(usize::MAX)),
    )
    .unwrap_or(u64::MAX);
    let mut counts = BTreeMap::new();
    for extension in extensions
        .into_iter()
        .take(usize::try_from(TYPE_COUNT_LIMIT).unwrap_or(0))
    {
        if !extension.is_empty() {
            *counts.entry(extension).or_insert(0) += 1;
        }
    }
    Ok((counts, capped, total))
}

/// Builds the SQL of one content page or of the content extension count.
fn build_content<'a>(
    request: &'a ContentRequest<'a>,
    after: Option<&'a ContentCursor>,
    select: &str,
    limit: u32,
) -> (String, Vec<Bind<'a>>) {
    let mut binds = Vec::new();
    let mut sql = String::from("SELECT ");
    sql.push_str(select);
    sql.push_str(" FROM (SELECT file_entries.*, ");
    if request.match_expression.is_some() {
        sql.push_str("bm25(file_content_fts)");
    } else {
        sql.push_str("0.0");
    }
    sql.push_str(" AS score FROM ");
    if let Some(expression) = request.match_expression {
        sql.push_str(
            "file_content_fts JOIN file_entries ON file_entries.entry_id = file_content_fts.rowid \
             WHERE file_content_fts MATCH ?",
        );
        binds.push(Bind::Text(expression));
    } else {
        sql.push_str(
            "file_entries WHERE file_entries.entry_id IN \
             (SELECT entry_id FROM content_index)",
        );
    }
    // The callers above return early for an empty list, so the filter is always present.
    push_root_filter(&mut sql, &mut binds, request.roots);
    push_filters(&mut sql, &mut binds, request.filter);
    sql.push_str(") AS hits");

    // Without a match expression every score is 0, so the tie-breaks decide the order.
    if let Some(cursor) = after {
        sql.push_str(
            " WHERE (score, sort_key, name, entry_id) > (?, ?, ?, ?) \
             ORDER BY score ASC, sort_key ASC, name ASC, entry_id ASC",
        );
        binds.push(Bind::Real(cursor.score));
        binds.push(Bind::Text(&cursor.sort_key));
        binds.push(Bind::Text(&cursor.name));
        binds.push(Bind::Integer(cursor.entry_id));
    } else {
        sql.push_str(" ORDER BY score ASC, sort_key ASC, name ASC, entry_id ASC");
    }
    sql.push_str(" LIMIT ?");
    binds.push(Bind::Integer(i64::from(limit)));
    (sql, binds)
}

fn push_root_filter<'a>(sql: &mut String, binds: &mut Vec<Bind<'a>>, roots: &'a [String]) {
    sql.push_str(" AND file_entries.root_id IN (");
    push_placeholders(sql, roots.len());
    sql.push(')');
    for root in roots {
        binds.push(Bind::Text(root));
    }
}

/// Appends every restriction of [`SearchFilter`] as `AND` conditions.
fn push_filters<'a>(sql: &mut String, binds: &mut Vec<Bind<'a>>, filter: &'a SearchFilter) {
    if let Some(kinds) = &filter.kinds {
        let names: Vec<&str> = kinds.iter().map(kind_name).collect();
        sql.push_str(&format!(" AND file_entries.kind IN ({})", names.join(", ")));
    }
    if !filter.extensions.is_empty() {
        sql.push_str(" AND (file_entries.kind = 'dir' OR file_entries.ext IN (");
        push_placeholders(sql, filter.extensions.len());
        sql.push_str("))");
        for extension in &filter.extensions {
            binds.push(Bind::Text(extension));
        }
    }
    if let Some(after) = filter.modified_after {
        sql.push_str(" AND file_entries.modified_at >= ?");
        binds.push(Bind::Integer(after));
    }
    if let Some(before) = filter.modified_before {
        sql.push_str(" AND file_entries.modified_at <= ?");
        binds.push(Bind::Integer(before));
    }
    if let Some(size) = filter.min_size {
        sql.push_str(" AND coalesce(file_entries.size, 0) >= ?");
        binds.push(Bind::Integer(size));
    }
    if let Some(size) = filter.max_size {
        sql.push_str(" AND coalesce(file_entries.size, 0) <= ?");
        binds.push(Bind::Integer(size));
    }
    if !filter.tag_ids.is_empty() {
        sql.push_str(
            " AND file_entries.entry_id IN (SELECT entry_id FROM file_tags WHERE tag_id IN (",
        );
        push_placeholders(sql, filter.tag_ids.len());
        sql.push_str(") GROUP BY entry_id HAVING count(DISTINCT tag_id) = ?)");
        for tag_id in &filter.tag_ids {
            binds.push(Bind::Text(tag_id));
        }
        binds.push(Bind::Integer(
            i64::try_from(filter.tag_ids.len()).unwrap_or(i64::MAX),
        ));
    }
}

fn push_placeholders(sql: &mut String, count: usize) {
    for index in 0..count {
        if index > 0 {
            sql.push_str(", ");
        }
        sql.push('?');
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

/// Runs the page query.
async fn fetch(
    conn: &mut SqliteConnection,
    sql: String,
    binds: Vec<Bind<'_>>,
) -> Result<Vec<FileEntry>> {
    let mut query = sqlx::query_as::<_, FileEntry>(AssertSqlSafe(sql));
    for bind in binds {
        query = match bind {
            Bind::Integer(value) => query.bind(value),
            Bind::Real(value) => query.bind(value),
            Bind::Text(value) => query.bind(value),
        };
    }
    Ok(query.fetch_all(conn).await?)
}

/// Runs a content page query.
async fn fetch_hits(
    conn: &mut SqliteConnection,
    sql: String,
    binds: Vec<Bind<'_>>,
) -> Result<Vec<ContentHit>> {
    let mut query = sqlx::query_as::<_, ContentHit>(AssertSqlSafe(sql));
    for bind in binds {
        query = match bind {
            Bind::Integer(value) => query.bind(value),
            Bind::Real(value) => query.bind(value),
            Bind::Text(value) => query.bind(value),
        };
    }
    Ok(query.fetch_all(conn).await?)
}

/// Runs the extension query; the result type is a plain string column.
async fn fetch_extensions(
    conn: &mut SqliteConnection,
    sql: String,
    binds: Vec<Bind<'_>>,
) -> Result<Vec<String>> {
    let mut query = sqlx::query_scalar::<_, String>(AssertSqlSafe(sql));
    for bind in binds {
        query = match bind {
            Bind::Integer(value) => query.bind(value),
            Bind::Real(value) => query.bind(value),
            Bind::Text(value) => query.bind(value),
        };
    }
    Ok(query.fetch_all(conn).await?)
}
