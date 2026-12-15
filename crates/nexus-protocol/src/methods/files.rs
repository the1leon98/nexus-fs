//! Types for the `files.*` methods (API.md 5).

use serde::{Deserialize, Serialize};

use crate::ids::{FileId, OperationId, RootId};

/// Leaves a default `false` flag out of the wire format, so older golden files stay valid.
fn is_false(value: &bool) -> bool {
    !*value
}

/// Refers to a file or folder in exactly one of three ways.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged, deny_unknown_fields)]
pub enum PathRef {
    /// By its identifier in the index. Not available before the index exists.
    FileId {
        /// Identifier of the entry.
        file_id: FileId,
    },
    /// By its absolute path, which must be inside a storage root.
    Path {
        /// Absolute path, for example `D:\Projects\a.txt`.
        path: String,
    },
    /// By a path relative to a storage root.
    Root {
        /// The storage root.
        root_id: RootId,
        /// Path below the root. Empty for the root itself.
        rel_path: String,
    },
}

/// What an entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum FileKind {
    /// A folder.
    Folder,
    /// A file.
    File,
    /// A symbolic link, junction or other link. Links are listed but not followed.
    Link,
}

/// Property by which a folder is sorted. Folders always come first.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum FileSort {
    /// Name, ignoring case.
    #[default]
    Name,
    /// Time of the last change.
    Modified,
    /// Size.
    Size,
    /// File name extension.
    Kind,
}

/// Direction of sorting.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum SortOrder {
    /// Ascending.
    #[default]
    Asc,
    /// Descending.
    Desc,
}

/// Restricts a listing.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FileFilter {
    /// Only entries of this kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<FileKind>,
    /// Only files with one of these extensions, ignoring case. Folders are not affected.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ext: Vec<String>,
}

/// Parameters for `files.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FilesListParams {
    /// The storage root.
    pub root_id: RootId,
    /// Folder below the root. Empty for the root itself.
    #[serde(default)]
    pub rel_path: String,
    /// Property to sort by.
    #[serde(default)]
    pub sort: FileSort,
    /// Direction of sorting.
    #[serde(default)]
    pub order: SortOrder,
    /// Restriction of the listing.
    #[serde(default)]
    pub filter: FileFilter,
    /// Maximum number of entries, 1 to 1000. Defaults to 200.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    /// `next_cursor` of the previous page. The other parameters must stay the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

/// An entry of a folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct FileEntryDto {
    /// Name exactly as stored on disk.
    pub name: String,
    /// Path below the storage root.
    pub rel_path: String,
    /// Stable identity from the index; `null` when the folder was read from disk.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uid: Option<FileId>,
    /// What the entry is.
    pub kind: FileKind,
    /// Size in bytes, or `null` for everything but files.
    pub size: Option<u64>,
    /// Creation time in Unix milliseconds.
    pub created_at: i64,
    /// Time of the last change in Unix milliseconds.
    pub modified_at: i64,
    /// Whether the entry is marked as hidden.
    pub hidden: bool,
    /// Whether the entry is marked as read-only.
    pub read_only: bool,
    /// Tags of the entry, when it is in the index.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<crate::methods::tags::TagDto>,
    /// Stored folder colour, when the entry is in the index and has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<crate::methods::ui::UiColor>,
}

/// Result of `files.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct FilesListResult {
    /// Entries of this page.
    pub items: Vec<FileEntryDto>,
    /// Cursor for the next page, or `null` on the last page.
    pub next_cursor: Option<String>,
    /// Number of folders on all pages.
    pub folders: u64,
    /// Number of files and links on all pages.
    pub files: u64,
    /// Number of entries that are missing because their names are not valid Unicode.
    pub skipped: u64,
    /// Age of the data if it comes from the index, or `null` if it was read from disk.
    pub index_fresh_at: Option<i64>,
}

/// Parameters for `files.get_metadata`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FilesGetMetadataParams {
    /// The file or folder.
    pub target: PathRef,
    /// Whether to calculate `content_hash`, which reads the whole file.
    #[serde(default)]
    pub include_hash: bool,
}

/// Result of `files.get_metadata`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct FileMetadataDto {
    /// The storage root that contains the object.
    pub root_id: RootId,
    /// Absolute path.
    pub path: String,
    /// The same properties as in a listing.
    pub entry: FileEntryDto,
    /// Number of names (hard links) of the file.
    pub link_count: u32,
    /// Hash of the content as `blake3:<hex>`, or `null` if it was not requested or for folders.
    pub content_hash: Option<String>,
}

/// How `files.read` returns the content.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ReadEncoding {
    /// Text in UTF-8, or in UTF-16 with a byte order mark. Anything else is `BINARY_CONTENT`.
    #[default]
    Auto,
    /// Text in UTF-8.
    Utf8,
    /// Any content as Base64.
    Base64,
}

/// Encoding that was found by `files.read`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ContentEncoding {
    /// The file contains UTF-8, and `content` is text.
    Utf8,
    /// The file contains UTF-16 (little endian), and `content` is text.
    Utf16le,
    /// The file contains UTF-16 (big endian), and `content` is text.
    Utf16be,
    /// `content` is Base64.
    Base64,
}

/// Parameters for `files.read`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FilesReadParams {
    /// The file.
    pub target: PathRef,
    /// Position of the first byte.
    #[serde(default)]
    pub offset: u64,
    /// Maximum number of bytes, 4 bytes to 8 MiB. Defaults to 1 MiB.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_bytes: Option<u64>,
    /// How to return the content.
    #[serde(default)]
    pub encoding: ReadEncoding,
}

/// Result of `files.read`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct FilesReadResult {
    /// Text without byte order mark, or Base64.
    pub content: String,
    /// Encoding of the file or of `content`.
    pub encoding: ContentEncoding,
    /// Offset for reading on. Characters are never split between two parts.
    pub next_offset: u64,
    /// Size of the whole file in bytes.
    pub total_size: u64,
    /// Whether the file continues at `next_offset`.
    pub truncated: bool,
    /// Hash of exactly this content as `blake3:<hex>`, or `null` if only a part was read.
    pub hash: Option<String>,
}

/// Parameters for `files.open_external`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FilesOpenExternalParams {
    /// The file.
    pub target: PathRef,
}

/// Result of `files.open_external`. It has no content.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
pub struct FilesOpenExternalResult {}

/// What happens when the target name is already taken (API.md 5).
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum ConflictPolicy {
    /// Refuse with `ALREADY_EXISTS`. The default.
    #[default]
    Fail,
    /// Append ` (2)`, ` (3)`, ... before the extension of the name.
    Rename,
    /// Replace the target. Needs a snapshot and is not available yet.
    Replace,
}

/// What `files.create` creates.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum CreateKind {
    /// A file with optional text content.
    #[default]
    File,
    /// A folder.
    Folder,
}

/// Parameters for `files.create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FilesCreateParams {
    /// The new file or folder. Its folder must exist.
    pub target: PathRef,
    /// Optional explanation by an agent, at most 500 characters (untrusted text).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Whether a file or a folder is created.
    #[serde(default)]
    pub kind: CreateKind,
    /// UTF-8 text of a new file, at most 8 MiB.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content: Option<String>,
    /// What to do when the name is taken.
    #[serde(default)]
    pub conflict: ConflictPolicy,
    /// Allow replacing a file larger than the snapshot limit without a snapshot (D-108).
    #[serde(default, skip_serializing_if = "is_false")]
    pub confirm_no_snapshot: bool,
    /// Only plan the operation without changing anything.
    #[serde(default)]
    pub dry_run: bool,
}

/// One replacement of `files.edit`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct TextEdit {
    /// Text that is replaced. It must occur exactly once.
    pub old_text: String,
    /// Text that takes its place.
    pub new_text: String,
}

/// Parameters for `files.edit`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FilesEditParams {
    /// The text file.
    pub target: PathRef,
    /// Optional explanation by an agent, at most 500 characters (untrusted text).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// Hash of the content that the caller read, as `blake3:<hex>`.
    pub expected_hash: String,
    /// Replacements; each `old_text` must occur exactly once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edits: Vec<TextEdit>,
    /// Replace the whole content instead of using `edits`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replace_all: Option<String>,
    /// Allow changing a file larger than the snapshot limit without a snapshot (D-108).
    #[serde(default, skip_serializing_if = "is_false")]
    pub confirm_no_snapshot: bool,
    /// Only plan the operation without changing anything.
    #[serde(default)]
    pub dry_run: bool,
}

/// Parameters for `files.rename`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FilesRenameParams {
    /// The file or folder to rename.
    pub target: PathRef,
    /// Optional explanation by an agent, at most 500 characters (untrusted text).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The new name without a path.
    pub new_name: String,
    /// Only plan the operation without changing anything.
    #[serde(default)]
    pub dry_run: bool,
}

/// Parameters for `files.move`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FilesMoveParams {
    /// Files and folders to move. At most 1000.
    pub targets: Vec<PathRef>,
    /// Optional explanation by an agent, at most 500 characters (untrusted text).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The folder that receives them. It must lie in the same storage root.
    pub target_dir: PathRef,
    /// What to do when a name is taken.
    #[serde(default)]
    pub conflict: ConflictPolicy,
    /// Allow replacing a file larger than the snapshot limit without a snapshot (D-108).
    #[serde(default, skip_serializing_if = "is_false")]
    pub confirm_no_snapshot: bool,
    /// Only plan the operation without changing anything.
    #[serde(default)]
    pub dry_run: bool,
}

/// Parameters for `files.copy`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FilesCopyParams {
    /// Files and folders to copy. At most 1000 entries together.
    pub targets: Vec<PathRef>,
    /// Optional explanation by an agent, at most 500 characters (untrusted text).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The folder that receives the copies.
    pub target_dir: PathRef,
    /// What to do when a name is taken.
    #[serde(default)]
    pub conflict: ConflictPolicy,
    /// Allow replacing a file larger than the snapshot limit without a snapshot (D-108).
    #[serde(default, skip_serializing_if = "is_false")]
    pub confirm_no_snapshot: bool,
    /// Only plan the operation without changing anything.
    #[serde(default)]
    pub dry_run: bool,
}

/// Parameters for `files.delete`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FilesDeleteParams {
    /// Files and folders for the recycle bin. At most 1000.
    pub targets: Vec<PathRef>,
    /// Only plan the operation without changing anything.
    #[serde(default)]
    pub dry_run: bool,
}

/// Lifecycle of an operation as the caller sees it (API.md 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OperationStatusDto {
    /// A dry run that was never executed.
    Previewed,
    /// Waits for a human decision.
    PendingApproval,
    /// Approved, not started yet.
    Approved,
    /// The first step is running.
    Running,
    /// Every step succeeded.
    Succeeded,
    /// The operation failed before any step was completed.
    Failed,
    /// Some steps succeeded and some failed.
    PartiallyFailed,
    /// A human rejected the operation.
    Rejected,
    /// The approval expired.
    Expired,
    /// A later operation reversed this one.
    Undone,
}

/// What one step of an operation does (API.md 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OperationActionDto {
    /// A new folder.
    Mkdir,
    /// A new file.
    Create,
    /// New content.
    Write,
    /// A new name in the same folder.
    Rename,
    /// Another folder.
    Move,
    /// A copy.
    Copy,
    /// The recycle bin.
    Recycle,
}

/// Status of one step.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum OperationItemStatusDto {
    /// Written before the file system change.
    Pending,
    /// The step succeeded.
    Done,
    /// The step failed.
    Failed,
    /// The step was reversed.
    RolledBack,
    /// The step was not needed.
    Skipped,
}

/// One step of an operation as the caller sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct OperationItemDto {
    /// Position of the step, starting at 0.
    pub seq: i64,
    /// What the step does.
    pub action: OperationActionDto,
    /// Final status of the step.
    pub status: OperationItemStatusDto,
    /// Stable code of a failed step.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
}

/// Result of a changing `files.*` method (API.md 5).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct OperationResultDto {
    /// The recorded operation.
    pub op_id: OperationId,
    /// Its status.
    pub status: OperationStatusDto,
    /// Human-readable summary.
    pub summary: String,
    /// Every step, in order.
    pub items: Vec<OperationItemDto>,
    /// Approval that waits for a decision, when the operation is `pending_approval`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_id: Option<String>,
    /// Agent dry runs only: whether executing this request would need approval.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_required: Option<bool>,
    /// Stable error code of a failed operation.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
}
