//! Types for the `search.*` methods (API.md 5).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::ids::RootId;
use crate::methods::files::{FileKind, SortOrder};

/// Order of search results.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SearchSort {
    /// Exact name first, then matches at the start of the name, then the rest; shorter names
    /// before longer ones, then the natural name order.
    #[default]
    Relevance,
    /// Natural name order.
    Name,
    /// Time of the last change.
    Modified,
    /// Size.
    Size,
}

/// Which part of an entry matched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum SearchMatch {
    /// The name matched.
    Name,
    /// The indexed content matched.
    Content,
}

/// Restricts a search.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SearchFilter {
    /// Only entries of this kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<FileKind>,
    /// Only files with one of these extensions, ignoring case. Folders are not affected.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ext: Vec<String>,
    /// Only entries changed at or after this time, in Unix milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified_after: Option<i64>,
    /// Only entries changed at or before this time, in Unix milliseconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub modified_before: Option<i64>,
    /// Only entries of at least this size in bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_size: Option<u64>,
    /// Only entries of at most this size in bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_size: Option<u64>,
    /// Only entries that have **all** of these tags.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tag_ids: Vec<String>,
}

/// Parameters for `search.files`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SearchFilesParams {
    /// Text to find in a name, at most 200 characters. Empty only together with `tag_ids`.
    #[serde(default)]
    pub query: String,
    /// Storage roots to search. Empty searches every root the caller may search.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub root_ids: Vec<RootId>,
    /// Restriction of the results.
    #[serde(default)]
    pub filter: SearchFilter,
    /// Order of the results.
    #[serde(default)]
    pub sort: SearchSort,
    /// Direction of the order.
    #[serde(default)]
    pub order: SortOrder,
    /// Maximum number of results, 1 to 1000. Defaults to 200.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// `next_cursor` of the previous page. The other parameters must stay the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

/// One result of a search.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SearchHitDto {
    /// The storage root that contains the entry.
    pub root_id: RootId,
    /// Path below the storage root.
    pub rel_path: String,
    /// Name exactly as stored on disk.
    pub name: String,
    /// What the entry is.
    pub kind: FileKind,
    /// Size in bytes, or `null` for everything but files.
    pub size: Option<u64>,
    /// Time of the last change in Unix milliseconds.
    pub modified_at: i64,
    /// Which part of the entry matched.
    #[serde(rename = "match")]
    pub match_type: SearchMatch,
}

/// Parameters for `search.content`. Same as [`SearchFilesParams`], but the order is always
/// relevance: results with the best match first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SearchContentParams {
    /// Text to find in a file's content, at most 200 characters. Empty only together with
    /// `tag_ids`.
    #[serde(default)]
    pub query: String,
    /// Storage roots to search. Empty searches every root the caller may search and read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub root_ids: Vec<RootId>,
    /// Restriction of the results.
    #[serde(default)]
    pub filter: SearchFilter,
    /// Maximum number of results, 1 to 1000. Defaults to 200.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// `next_cursor` of the previous page. The other parameters must stay the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

/// Result of `search.files` and `search.content`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SearchResult {
    /// Results of this page.
    pub items: Vec<SearchHitDto>,
    /// Cursor for the next page, or `null` on the last page.
    pub next_cursor: Option<String>,
    /// Number of results per file extension, without the dot. Folders and entries without an
    /// extension are not counted.
    pub type_counts: BTreeMap<String, u64>,
    /// Whether only the first 10,000 results were counted.
    pub type_counts_capped: bool,
    /// Number of all results, capped at 10,000 like `type_counts`.
    pub total: u64,
    /// Whether only the first 10,000 results were counted for `total`.
    pub total_capped: bool,
    /// Time that the search took, in milliseconds.
    pub took_ms: u64,
    /// Age of the oldest searched root if every searched root has a finished scan, else `null`.
    pub index_fresh_at: Option<i64>,
}

/// Result of `search.files`; the same shape as [`SearchResult`].
pub type SearchFilesResult = SearchResult;

/// Result of `search.content`; the same shape as [`SearchResult`].
pub type SearchContentResult = SearchResult;
