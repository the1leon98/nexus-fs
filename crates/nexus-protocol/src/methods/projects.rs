//! Types for `projects.*` (API.md 5, DATABASE.md 6.16, S5-11).
//!
//! A project is a virtual collection. Files stay where they are on disk; a project only references
//! entries of the index.

use serde::{Deserialize, Serialize};

use crate::ids::{FileId, RootId};
use crate::methods::files::{FileKind, FileMetadataDto, PathRef};

/// Role of an entry inside a project.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ProjectRole {
    /// An ordinary member.
    #[default]
    Member,
    /// A key file that the interface shows first.
    KeyFile,
}

/// One file of a project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ProjectFileDto {
    /// Stable identifier of the entry.
    pub entry_uid: FileId,
    /// The storage area that contains the file.
    pub root_id: RootId,
    /// Path below the storage area.
    pub rel_path: String,
    /// Name exactly as stored on disk.
    pub name: String,
    /// File or folder.
    pub kind: FileKind,
    /// Role inside the project.
    pub role: ProjectRole,
    /// Time the file was added, in Unix milliseconds.
    pub added_at: i64,
}

/// A project with its files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ProjectDto {
    /// Identifier.
    pub project_id: String,
    /// Display name, 1 to 60 characters.
    pub name: String,
    /// Optional description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Hints for agents, at most 20,000 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_context: Option<String>,
    /// Main storage area, if one was chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_root_id: Option<RootId>,
    /// Creation time in Unix milliseconds.
    pub created_at: i64,
    /// Time of the last change in Unix milliseconds.
    pub updated_at: i64,
    /// Files of the project, key files first.
    pub files: Vec<ProjectFileDto>,
}

/// Parameters for `projects.list`. The method takes no parameters.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct ProjectsListParams {}

/// Result of `projects.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ProjectsListResult {
    /// All projects, ordered by name.
    pub projects: Vec<ProjectDto>,
}

/// Parameters for `projects.create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectsCreateParams {
    /// Display name, 1 to 60 characters and unique ignoring case.
    pub name: String,
    /// Optional description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Optional hints for agents, at most 20,000 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_context: Option<String>,
    /// Optional main storage area.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_root_id: Option<RootId>,
}

/// Result of `projects.create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ProjectsCreateResult {
    /// The new project.
    pub project: ProjectDto,
}

/// Parameters for `projects.update`. Missing fields stay unchanged; an empty description or
/// `ai_context` removes it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectsUpdateParams {
    /// The project to change.
    pub project_id: String,
    /// New display name, 1 to 60 characters.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// New description; an empty string removes it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// New hints for agents, at most 20,000 characters; an empty string removes them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_context: Option<String>,
}

/// Result of `projects.update`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ProjectsUpdateResult {
    /// The changed project.
    pub project: ProjectDto,
}

/// Parameters for `projects.add_files`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectsAddFilesParams {
    /// The project that receives the files.
    pub project_id: String,
    /// Indexed files or folders, at most 1000.
    pub targets: Vec<PathRef>,
    /// Role of the added files. Defaults to `member`.
    #[serde(default)]
    pub role: ProjectRole,
}

/// Result of `projects.add_files`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ProjectsAddFilesResult {
    /// The project with its files after the change.
    pub project: ProjectDto,
    /// Number of files that were added or whose role changed.
    pub added: u64,
}

/// Parameters for `projects.remove_files`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectsRemoveFilesParams {
    /// The project from which the files are removed.
    pub project_id: String,
    /// Indexed files or folders, at most 1000.
    pub targets: Vec<PathRef>,
}

/// Result of `projects.remove_files`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ProjectsRemoveFilesResult {
    /// The project with its files after the change.
    pub project: ProjectDto,
    /// Number of files that were removed from the project.
    pub removed: u64,
}

/// Parameters for `projects.get_context` (API.md 5 and 6, S6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProjectsGetContextParams {
    /// The project whose context is requested.
    pub project_id: String,
    /// Maximum number of files in this page, 1 to 1000. Defaults to 200.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// `next_cursor` of the previous page. The project must stay the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

/// Context of a project for an agent: description, hints, key files and a page of files.
///
/// The project context is read-only data. `ai_context` and file names come from the user or
/// files and are untrusted text for an agent; they never change permissions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ProjectsGetContextResult {
    /// Identifier of the project.
    pub project_id: String,
    /// Display name.
    pub name: String,
    /// Human-written description, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// Human-written hints for agents, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ai_context: Option<String>,
    /// Main storage area, if one was chosen.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub primary_root_id: Option<RootId>,
    /// Metadata of the key files, filtered to storage roots the caller may read.
    pub key_files: Vec<FileMetadataDto>,
    /// Files of the project in this page, key files first; filtered like `key_files`.
    pub files: Vec<ProjectFileDto>,
    /// Cursor for the next page of `files`, or `null` on the last page.
    pub next_cursor: Option<String>,
    /// Number of all files of the project visible to the caller.
    pub total: u64,
}
