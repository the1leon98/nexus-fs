//! `search.files`: find entries by their name in the index (API.md 5, DATABASE.md 6.4).
//!
//! The user text never reaches FTS5 as syntax: a query of at least three characters is wrapped in
//! one quoted phrase (with embedded quotes doubled) and bound as a parameter. One- and two-letter
//! queries use the case-folded `name_key` prefix. Results are ordered and paged in SQL.

use std::collections::BTreeMap;
use std::collections::HashSet;
use std::time::Instant;

use nexus_db::repo::entries::{FileEntry, SortOrder as DbSortOrder, SortValue};
use nexus_db::repo::roots::StorageRoot;
use nexus_db::repo::scans;
use nexus_db::repo::search::{
    self as repo, ContentCursor, ContentRequest, SearchCursor, SearchFilter as DbFilter,
    SearchRequest, SearchSort,
};
use nexus_filesystem::PathKey;
use nexus_protocol::{
    ErrorCode, FileKind, NexusError, SearchContentParams, SearchFilesParams, SearchFilesResult,
    SearchFilter, SearchHitDto, SearchMatch, SearchSort as ProtocolSort, SortOrder,
};
use serde::{Deserialize, Serialize};

use crate::Core;
use crate::base64;
use crate::context::RequestContext;
use crate::error::{Result, db_error};
use crate::permissions::{self, Permission};
use crate::{files, roots};

/// Longest accepted query.
const MAX_QUERY_CHARS: usize = 200;
/// Results per page unless the caller asks for another number.
const DEFAULT_LIMIT: u32 = 200;
/// Largest page that the protocol allows.
const MAX_LIMIT: u32 = 1_000;
/// Version of the cursor format; older cursors are rejected.
const CURSOR_VERSION: u8 = 1;
/// The trigram index can only find sequences of at least three characters.
const TRIGRAM_MIN_CHARS: usize = 3;

/// `search.files`
pub(crate) async fn files(
    core: &Core,
    context: &RequestContext,
    params: SearchFilesParams,
    method: &'static str,
    permission: Permission,
) -> Result<SearchFilesResult> {
    let started = Instant::now();
    let limit = params.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(invalid("The limit must be between 1 and 1000"));
    }
    let query = normalize_query(&params.query)?;
    if query.is_empty() && params.filter.tag_ids.is_empty() {
        return Err(invalid("The query must not be empty unless tags are given"));
    }
    let filter = database_filter(&params.filter);
    let permitted =
        permitted_roots(core, context, method, &params.root_ids, permission, None).await?;
    let fingerprint = fingerprint(&query, &permitted, &filter, params.sort, params.order);
    let after = params
        .cursor
        .as_deref()
        .map(|text| parse_cursor(text, params.sort, params.order, fingerprint))
        .transpose()?;

    let key = PathKey::of(&query).as_str().to_owned();
    let mode = Mode::of(&query);
    let expression = match mode {
        Mode::FullText => Some(quote_for_fts(&query)),
        Mode::Prefix => None,
        Mode::TagsOnly => None,
    };
    let prefix = match mode {
        Mode::Prefix => Some(prefix_pattern(&key)),
        _ => None,
    };
    let query_key = match mode {
        Mode::FullText | Mode::Prefix => Some(key.as_str()),
        Mode::TagsOnly => None,
    };
    let sort = match params.sort {
        ProtocolSort::Relevance => SearchSort::Relevance,
        ProtocolSort::Name => SearchSort::Name,
        ProtocolSort::Modified => SearchSort::Modified,
        ProtocolSort::Size => SearchSort::Size,
    };
    let order = match params.order {
        SortOrder::Asc => DbSortOrder::Asc,
        SortOrder::Desc => DbSortOrder::Desc,
    };
    let root_ids: Vec<String> = permitted
        .iter()
        .map(|root| root.root_id.to_string())
        .collect();
    let repo_cursor = after.as_ref().map(CursorKey::as_repo);

    let (entries, has_more, type_counts, type_counts_capped, total, total_capped) =
        if permitted.is_empty() {
            (Vec::new(), false, BTreeMap::new(), false, 0, false)
        } else {
            let request = SearchRequest {
                match_expression: expression.as_deref(),
                prefix_key: prefix.as_deref(),
                query_key,
                roots: &root_ids,
                filter: &filter,
                sort,
                order,
                after: repo_cursor.as_ref(),
                limit,
            };
            let mut conn = core.db.read().await.map_err(db_error)?;
            let page = repo::by_name(&mut conn, &request).await.map_err(db_error)?;
            let (counts, capped, total) = repo::type_counts(&mut conn, &request)
                .await
                .map_err(db_error)?;
            (page.entries, page.has_more, counts, capped, total, capped)
        };

    let next_cursor = match entries.last() {
        Some(last) if has_more => Some(write_cursor(&Cursor {
            version: CURSOR_VERSION,
            sort: params.sort,
            order: params.order,
            fingerprint,
            after: CursorKey::of(last, mode, query_key, params.sort),
        })?),
        _ => None,
    };
    let items = entries
        .into_iter()
        .map(|entry| SearchHitDto {
            root_id: entry.entry.root_id,
            rel_path: entry.entry.rel_path,
            name: entry.entry.name,
            kind: files::list::stored_file_kind(entry.entry.kind),
            size: entry.entry.size.and_then(|size| u64::try_from(size).ok()),
            modified_at: entry.entry.modified_at,
            match_type: SearchMatch::Name,
        })
        .collect();
    Ok(SearchFilesResult {
        items,
        next_cursor,
        type_counts,
        type_counts_capped,
        total,
        total_capped,
        took_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        index_fresh_at: oldest_finished_scan(core, &permitted).await?,
    })
}

/// `search.content`
pub(crate) async fn content(
    core: &Core,
    context: &RequestContext,
    params: SearchContentParams,
    method: &'static str,
    search_permission: Permission,
    read_permission: Permission,
) -> Result<SearchFilesResult> {
    let started = Instant::now();
    let limit = params.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(invalid("The limit must be between 1 and 1000"));
    }
    let query = normalize_query(&params.query)?;
    if query.is_empty() && params.filter.tag_ids.is_empty() {
        return Err(invalid("The query must not be empty unless tags are given"));
    }
    let filter = database_filter(&params.filter);
    let permitted = permitted_roots(
        core,
        context,
        method,
        &params.root_ids,
        search_permission,
        Some(read_permission),
    )
    .await?;
    let fingerprint = fingerprint(
        &query,
        &permitted,
        &filter,
        ProtocolSort::Relevance,
        SortOrder::Asc,
    );
    let after = params
        .cursor
        .as_deref()
        .map(|text| parse_content_cursor(text, fingerprint))
        .transpose()?;
    let expression = content_expression(&query);
    let root_ids: Vec<String> = permitted
        .iter()
        .map(|root| root.root_id.to_string())
        .collect();
    let repo_cursor = after.as_ref().map(ContentKey::as_repo);

    // A query of only punctuation has no searchable word; it must not reach FTS5.
    let unusable = !query.is_empty() && expression.is_none();
    let (hits, has_more, type_counts, type_counts_capped, total, total_capped) =
        if permitted.is_empty() || unusable {
            (Vec::new(), false, BTreeMap::new(), false, 0, false)
        } else {
            let request = ContentRequest {
                match_expression: expression.as_deref(),
                roots: &root_ids,
                filter: &filter,
                after: repo_cursor.as_ref(),
                limit,
            };
            let mut conn = core.db.read().await.map_err(db_error)?;
            let page = repo::by_content(&mut conn, &request)
                .await
                .map_err(db_error)?;
            let (counts, capped, total) = repo::content_type_counts(&mut conn, &request)
                .await
                .map_err(db_error)?;
            (page.entries, page.has_more, counts, capped, total, capped)
        };

    let next_cursor = match hits.last() {
        Some(last) if has_more => Some(write_content_cursor(&ContentCursorDoc {
            version: CURSOR_VERSION,
            fingerprint,
            after: ContentKey::of(last),
        })?),
        _ => None,
    };
    let items = hits
        .into_iter()
        .map(|hit| SearchHitDto {
            root_id: hit.entry.entry.root_id,
            rel_path: hit.entry.entry.rel_path,
            name: hit.entry.entry.name,
            kind: files::list::stored_file_kind(hit.entry.entry.kind),
            size: hit
                .entry
                .entry
                .size
                .and_then(|size| u64::try_from(size).ok()),
            modified_at: hit.entry.entry.modified_at,
            match_type: SearchMatch::Content,
        })
        .collect();
    Ok(SearchFilesResult {
        items,
        next_cursor,
        type_counts,
        type_counts_capped,
        total,
        total_capped,
        took_ms: u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
        index_fresh_at: oldest_finished_scan(core, &permitted).await?,
    })
}

/// Translates the simplified content syntax into a safe FTS5 expression.
///
/// Words must all occur, `"exact phrase"` must occur in this order and `word*` matches a prefix.
/// Every term becomes one quoted FTS5 string, so no input can reach FTS5 as syntax. Returns `None`
/// when the text contains no searchable word.
fn content_expression(query: &str) -> Option<String> {
    let chars: Vec<char> = query.chars().collect();
    let mut terms = Vec::new();
    let mut index = 0;
    while index < chars.len() {
        let character = chars[index];
        if character == '"' {
            index += 1;
            let mut phrase = String::new();
            while index < chars.len() && chars[index] != '"' {
                phrase.push(chars[index]);
                index += 1;
            }
            if index < chars.len() {
                index += 1;
            }
            terms.extend(quote_term(&phrase, false));
        } else if character.is_whitespace() {
            index += 1;
        } else {
            let mut word = String::new();
            while index < chars.len() && !chars[index].is_whitespace() && chars[index] != '"' {
                word.push(chars[index]);
                index += 1;
            }
            let prefix = word.ends_with('*');
            if prefix {
                word.pop();
            }
            terms.extend(quote_term(&word, prefix));
        }
    }
    (!terms.is_empty()).then(|| terms.join(" "))
}

/// Quotes one term for FTS5. Terms without a letter or digit are not searchable and are dropped.
fn quote_term(text: &str, prefix: bool) -> Option<String> {
    let cleaned: String = text
        .chars()
        .filter(|character| !character.is_control())
        .collect();
    let trimmed = cleaned.trim();
    if !trimmed.chars().any(char::is_alphanumeric) {
        return None;
    }
    let escaped = trimmed.replace('"', "\"\"");
    Some(if prefix {
        format!("\"{escaped}\"*")
    } else {
        format!("\"{escaped}\"")
    })
}

/// How the query is matched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Only tags restrict the search.
    TagsOnly,
    /// One or two characters: prefix of `name_key`.
    Prefix,
    /// At least three characters: quoted phrase in the trigram index.
    FullText,
}

impl Mode {
    fn of(query: &str) -> Self {
        if query.is_empty() {
            Self::TagsOnly
        } else if query.chars().count() < TRIGRAM_MIN_CHARS {
            Self::Prefix
        } else {
            Self::FullText
        }
    }
}

/// Removes control characters and checks the length.
fn normalize_query(query: &str) -> Result<String> {
    let trimmed = query.trim();
    if trimmed.chars().count() > MAX_QUERY_CHARS {
        return Err(invalid("The query is longer than 200 characters"));
    }
    // Control characters (including NUL) cannot occur in names and would confuse FTS5.
    Ok(trimmed
        .chars()
        .filter(|character| !character.is_control())
        .collect())
}

/// Wraps the whole query in one FTS5 string; embedded quotes are doubled.
fn quote_for_fts(query: &str) -> String {
    let escaped = query.replace('"', "\"\"");
    format!("\"{escaped}\"")
}

/// Prefix pattern for `name_key LIKE ? ESCAPE '\'`.
fn prefix_pattern(key: &str) -> String {
    let mut pattern = key
        .replace('\\', "\\\\")
        .replace('%', "\\%")
        .replace('_', "\\_");
    pattern.push('%');
    pattern
}

/// Converts the protocol filter into the form that the database compares.
fn database_filter(filter: &SearchFilter) -> DbFilter {
    DbFilter {
        kinds: filter.kind.map(|kind| match kind {
            FileKind::Folder => vec![nexus_db::repo::entries::EntryKind::Dir],
            FileKind::File => vec![nexus_db::repo::entries::EntryKind::File],
            FileKind::Link => vec![
                nexus_db::repo::entries::EntryKind::Symlink,
                nexus_db::repo::entries::EntryKind::Junction,
                nexus_db::repo::entries::EntryKind::ReparseOther,
            ],
        }),
        extensions: filter
            .ext
            .iter()
            .map(|ext| ext.strip_prefix('.').unwrap_or(ext).to_lowercase())
            .collect(),
        modified_after: filter.modified_after,
        modified_before: filter.modified_before,
        min_size: filter.min_size.and_then(|size| i64::try_from(size).ok()),
        max_size: filter.max_size.and_then(|size| i64::try_from(size).ok()),
        tag_ids: filter.tag_ids.clone(),
    }
}

/// Roots that the caller may search, restricted to the requested ones.
///
/// Agents are limited silently to roots for which they have every required permission with mode
/// `allow`; without any permitted root the request is denied and audited.
async fn permitted_roots(
    core: &Core,
    context: &RequestContext,
    method: &'static str,
    requested: &[nexus_protocol::RootId],
    permission: Permission,
    read_permission: Option<Permission>,
) -> Result<Vec<StorageRoot>> {
    if !context.principal.is_user() {
        let mut required = vec![permission];
        if let Some(read) = read_permission {
            required.push(read);
        }
        let allowed = permissions::permitted_root_ids(core, context, &required).await?;
        if allowed.is_empty() {
            return Err(permissions::deny(core, context, method, None, Some(permission)).await);
        }
        let mut roots = roots::all(core).await?;
        roots.retain(|root| allowed.contains(&root.root_id));
        if !requested.is_empty() {
            let wanted: HashSet<_> = requested.iter().copied().collect();
            roots.retain(|root| wanted.contains(&root.root_id));
        }
        return Ok(roots);
    }
    let mut roots = roots::all(core).await?;
    if !requested.is_empty() {
        let wanted: HashSet<_> = requested.iter().copied().collect();
        roots.retain(|root| wanted.contains(&root.root_id));
    }
    Ok(roots)
}

/// Age of the oldest searched root, or `None` if a searched root has no finished scan.
async fn oldest_finished_scan(core: &Core, roots: &[StorageRoot]) -> Result<Option<i64>> {
    if roots.is_empty() {
        return Ok(None);
    }
    let mut conn = core.db.read().await.map_err(db_error)?;
    let mut oldest = i64::MAX;
    for root in roots {
        let Some(finished) = scans::last_succeeded_at(&mut conn, root.root_id)
            .await
            .map_err(db_error)?
        else {
            return Ok(None);
        };
        oldest = oldest.min(finished);
    }
    Ok((oldest != i64::MAX).then_some(oldest))
}

/// Position of the last hit, as it is stored in the cursor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct CursorKey {
    rank: i64,
    name_length: i64,
    value: CursorValue,
    sort_key: String,
    name: String,
    entry_id: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
enum CursorValue {
    Nothing,
    Integer(i64),
}

impl CursorKey {
    /// Builds the position of a hit that is at the end of a page.
    fn of(entry: &FileEntry, mode: Mode, query_key: Option<&str>, sort: ProtocolSort) -> Self {
        let rank = match mode {
            Mode::TagsOnly => 0,
            Mode::Prefix | Mode::FullText => {
                let key = query_key.unwrap_or_default();
                if entry.entry.name_key == key {
                    0
                } else if entry.entry.name_key.starts_with(key) {
                    1
                } else {
                    2
                }
            }
        };
        let value = match sort {
            ProtocolSort::Relevance | ProtocolSort::Name => CursorValue::Nothing,
            ProtocolSort::Modified => CursorValue::Integer(entry.entry.modified_at),
            ProtocolSort::Size => CursorValue::Integer(entry.entry.size.unwrap_or_default()),
        };
        Self {
            rank,
            name_length: i64::try_from(entry.entry.name.chars().count()).unwrap_or(i64::MAX),
            value,
            sort_key: entry.entry.sort_key.clone(),
            name: entry.entry.name.clone(),
            entry_id: entry.entry_id,
        }
    }

    /// Converts the key into the position that the database pages from.
    fn as_repo(&self) -> SearchCursor {
        SearchCursor {
            rank: self.rank,
            name_length: self.name_length,
            value: match self.value {
                CursorValue::Nothing => SortValue::Nothing,
                CursorValue::Integer(value) => SortValue::Integer(value),
            },
            sort_key: self.sort_key.clone(),
            name: self.name.clone(),
            entry_id: self.entry_id,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct Cursor {
    version: u8,
    sort: ProtocolSort,
    order: SortOrder,
    /// Identifies query, roots and filter, so a cursor cannot be reused for another search.
    fingerprint: u64,
    after: CursorKey,
}

fn write_cursor(cursor: &Cursor) -> Result<String> {
    let json = serde_json::to_vec(cursor).map_err(|error| {
        tracing::error!(%error, "search cursor cannot be serialized");
        NexusError::new(ErrorCode::Internal, "Unexpected error")
    })?;
    Ok(base64::encode(&json))
}

fn parse_cursor(
    text: &str,
    sort: ProtocolSort,
    order: SortOrder,
    fingerprint: u64,
) -> Result<CursorKey> {
    base64::decode(text)
        .and_then(|json| serde_json::from_slice::<Cursor>(&json).ok())
        .filter(|cursor| {
            (
                cursor.version,
                cursor.sort,
                cursor.order,
                cursor.fingerprint,
            ) == (CURSOR_VERSION, sort, order, fingerprint)
        })
        .map(|cursor| cursor.after)
        .ok_or_else(|| {
            NexusError::new(
                ErrorCode::InvalidArgument,
                "The cursor is invalid or belongs to another search",
            )
        })
}

/// Stable identifier of the search parameters, used to reject foreign cursors.
fn fingerprint(
    query: &str,
    roots: &[StorageRoot],
    filter: &DbFilter,
    sort: ProtocolSort,
    order: SortOrder,
) -> u64 {
    let mut root_ids: Vec<String> = roots.iter().map(|root| root.root_id.to_string()).collect();
    root_ids.sort();
    let mut extensions = filter.extensions.clone();
    extensions.sort();
    let mut tags = filter.tag_ids.clone();
    tags.sort();
    let kinds = filter.kinds.as_ref().map(|kinds| {
        let mut names: Vec<String> = kinds.iter().map(|kind| format!("{kind:?}")).collect();
        names.sort();
        names.join(",")
    });
    let canonical = format!(
        "{query}\u{1}{}\u{1}{kinds:?}\u{1}{}\u{1}{:?}\u{1}{:?}\u{1}{:?}\u{1}{:?}\u{1}{}\u{1}{sort:?}\u{1}{order:?}",
        root_ids.join("\u{1}"),
        extensions.join("\u{1}"),
        filter.modified_after,
        filter.modified_before,
        filter.min_size,
        filter.max_size,
        tags.join("\u{1}"),
    );
    // FNV-1a, 64 bit: stable across runs and platforms, unlike `DefaultHasher`.
    let mut hash = 0xcbf2_9ce4_8422_2325_u64;
    for byte in canonical.as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Position of the last content hit, as it is stored in the cursor.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct ContentKey {
    score: f64,
    sort_key: String,
    name: String,
    entry_id: i64,
}

impl ContentKey {
    fn of(hit: &repo::ContentHit) -> Self {
        Self {
            score: hit.score,
            sort_key: hit.entry.entry.sort_key.clone(),
            name: hit.entry.entry.name.clone(),
            entry_id: hit.entry.entry_id,
        }
    }

    fn as_repo(&self) -> ContentCursor {
        ContentCursor {
            score: self.score,
            sort_key: self.sort_key.clone(),
            name: self.name.clone(),
            entry_id: self.entry_id,
        }
    }
}

#[derive(Debug, Serialize, Deserialize)]
struct ContentCursorDoc {
    version: u8,
    fingerprint: u64,
    after: ContentKey,
}

fn write_content_cursor(cursor: &ContentCursorDoc) -> Result<String> {
    let json = serde_json::to_vec(cursor).map_err(|error| {
        tracing::error!(%error, "content search cursor cannot be serialized");
        NexusError::new(ErrorCode::Internal, "Unexpected error")
    })?;
    Ok(base64::encode(&json))
}

fn parse_content_cursor(text: &str, fingerprint: u64) -> Result<ContentKey> {
    base64::decode(text)
        .and_then(|json| serde_json::from_slice::<ContentCursorDoc>(&json).ok())
        .filter(|cursor| (cursor.version, cursor.fingerprint) == (CURSOR_VERSION, fingerprint))
        .map(|cursor| cursor.after)
        .ok_or_else(|| {
            NexusError::new(
                ErrorCode::InvalidArgument,
                "The cursor is invalid or belongs to another search",
            )
        })
}

fn invalid(message: &str) -> NexusError {
    NexusError::new(ErrorCode::InvalidArgument, message)
}
