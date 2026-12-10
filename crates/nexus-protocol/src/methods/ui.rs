//! Types for the `ui.*` methods (API.md 5, D-138).
//!
//! These methods change only NEXUS data, never a file. All of them are reserved for the user.

use serde::{Deserialize, Serialize};

use crate::ids::FileId;
use crate::methods::files::{FileKind, PathRef};

/// Colour of a folder card. `grey` is the default of the interface and removes a stored colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum UiColor {
    /// No colour.
    Grey,
    /// Red.
    Red,
    /// Blue.
    Blue,
    /// Green.
    Green,
    /// Yellow.
    Yellow,
}

/// Where a pinned entry is shown.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum PinPlacement {
    /// Only on the home page.
    Home,
    /// Only in the sidebar.
    Sidebar,
    /// On both.
    #[default]
    Both,
}

/// Parameters for `ui.appearance.set`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UiAppearanceSetParams {
    /// The folder or file. It must be in the index.
    pub target: PathRef,
    /// The colour. `grey` removes a stored colour.
    pub color: UiColor,
}

/// Result of `ui.appearance.set`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UiAppearanceSetResult {
    /// The stored colour.
    pub color: UiColor,
}

/// One pinned entry.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct PinnedEntryDto {
    /// The storage root that contains the entry.
    pub root_id: crate::ids::RootId,
    /// Path below the storage root.
    pub rel_path: String,
    /// Name exactly as stored on disk.
    pub name: String,
    /// What the entry is.
    pub kind: FileKind,
    /// Where the entry is shown.
    pub placement: PinPlacement,
}

/// Parameters for `ui.pins.list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UiPinsListParams {}

/// Result of `ui.pins.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UiPinsListResult {
    /// Pinned entries in their stored order.
    pub pins: Vec<PinnedEntryDto>,
}

/// Parameters for `ui.pins.add`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UiPinsAddParams {
    /// The folder or file. It must be in the index.
    pub target: PathRef,
    /// Where the entry is shown. Defaults to `both`.
    #[serde(default)]
    pub placement: PinPlacement,
}

/// Result of `ui.pins.add`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UiPinsAddResult {
    /// The pinned entry.
    pub pin: PinnedEntryDto,
}

/// Parameters for `ui.pins.remove`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UiPinsRemoveParams {
    /// The entry to unpin.
    pub target: PathRef,
}

/// Result of `ui.pins.remove`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UiPinsRemoveResult {
    /// Whether the entry was pinned.
    pub removed: bool,
}

/// Parameters for `ui.pins.reorder`. Identifiers that are not pinned are ignored.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UiPinsReorderParams {
    /// File identifiers in the new order.
    pub entry_ids: Vec<FileId>,
}

/// Result of `ui.pins.reorder`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UiPinsReorderResult {
    /// The pinned entries in their new order.
    pub pins: Vec<PinnedEntryDto>,
}

/// Parameters for `ui.recent.list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UiRecentListParams {
    /// Maximum number of entries, 1 to 200. Defaults to 20.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
}

/// One entry of the "Recently opened" list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct RecentEntryDto {
    /// The storage root that contains the entry.
    pub root_id: crate::ids::RootId,
    /// Path below the storage root.
    pub rel_path: String,
    /// Name exactly as stored on disk.
    pub name: String,
    /// What the entry is.
    pub kind: FileKind,
    /// When it was opened last, in Unix milliseconds.
    pub opened_at: i64,
    /// How often it was opened.
    pub open_count: u64,
}

/// Result of `ui.recent.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UiRecentListResult {
    /// The most recently opened entries, newest first.
    pub entries: Vec<RecentEntryDto>,
}

/// Parameters for `ui.recent.touch`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct UiRecentTouchParams {
    /// The folder or file that was opened. It must be in the index.
    pub target: PathRef,
}

/// Result of `ui.recent.touch`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct UiRecentTouchResult {
    /// Time of this opening, in Unix milliseconds.
    pub opened_at: i64,
}
