//! Types for the `tags.*` methods (API.md 5, DATABASE.md 6.17).

use serde::{Deserialize, Serialize};

use crate::methods::files::PathRef;

/// A tag with its display name and optional colour.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TagDto {
    /// Identifier of the tag, used by every other `tags.*` method.
    pub tag_id: String,
    /// Display text, 1 to 40 characters.
    pub name: String,
    /// Colour as `#rrggbb`, or `null` for the default colour of the interface.
    pub color: Option<String>,
}

/// Parameters for `tags.list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TagsListParams {}

/// Result of `tags.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TagsListResult {
    /// All tags, ordered by name.
    pub tags: Vec<TagDto>,
}

/// Parameters for `tags.create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TagsCreateParams {
    /// Display text, 1 to 40 characters. Names are unique, ignoring case.
    pub name: String,
    /// Optional colour as `#rrggbb`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

/// Result of `tags.create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TagsCreateResult {
    /// The new tag.
    pub tag: TagDto,
}

/// Parameters for `tags.update`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TagsUpdateParams {
    /// The tag to change.
    pub tag_id: String,
    /// New display text. Leave it out to keep the name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// New colour as `#rrggbb`. An empty string removes the colour; leaving it out keeps it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
}

/// Result of `tags.update`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TagsUpdateResult {
    /// The changed tag.
    pub tag: TagDto,
}

/// Parameters for `tags.delete`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TagsDeleteParams {
    /// The tag to delete. Its assignments disappear with it.
    pub tag_id: String,
}

/// Result of `tags.delete`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TagsDeleteResult {
    /// Identifier of the deleted tag.
    pub tag_id: String,
}

/// Parameters for `tags.assign`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TagsAssignParams {
    /// The tag to assign.
    pub tag_id: String,
    /// Files and folders that receive the tag. Every target must be in the index.
    pub targets: Vec<PathRef>,
}

/// Result of `tags.assign`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TagsAssignResult {
    /// The assigned tag.
    pub tag_id: String,
    /// Number of targets that received the tag. Targets that already had it are not counted.
    pub assigned: u64,
}

/// Parameters for `tags.unassign`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TagsUnassignParams {
    /// The tag to remove.
    pub tag_id: String,
    /// Files and folders that lose the tag. Every target must be in the index.
    pub targets: Vec<PathRef>,
}

/// Result of `tags.unassign`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct TagsUnassignResult {
    /// The removed tag.
    pub tag_id: String,
    /// Number of targets that had the tag.
    pub removed: u64,
}
