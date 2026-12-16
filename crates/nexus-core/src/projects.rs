//! `projects.*`: virtual collections of files (DATABASE.md 6.16, API.md 5, S5-11).
//!
//! A project is not a folder. It references entries of the index; the files stay where they are
//! on disk. Only `user:*` may create, change or fill a project.

use nexus_db::repo::projects::{
    self as repo, NewProject, Project, ProjectChanges, ProjectFileEntry, ProjectFileRole,
};
use nexus_filesystem::PathKey;
use nexus_protocol::{
    ErrorCode, FilesGetMetadataParams, NexusError, PathRef, ProjectDto, ProjectFileDto,
    ProjectRole, ProjectsAddFilesParams, ProjectsAddFilesResult, ProjectsCreateParams,
    ProjectsCreateResult, ProjectsGetContextParams, ProjectsGetContextResult, ProjectsListParams,
    ProjectsListResult, ProjectsRemoveFilesParams, ProjectsRemoveFilesResult, ProjectsUpdateParams,
    ProjectsUpdateResult,
};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::Core;
use crate::audit::now_ms;
use crate::base64;
use crate::error::{Result, db_error};
use crate::files;
use crate::files::list::stored_file_kind;
use crate::permissions::{self, Permission};
use crate::ui;
use crate::{context::RequestContext, roots};

/// Longest accepted project name.
const MAX_NAME_CHARS: usize = 60;
/// Longest accepted `ai_context`, counted in characters and not bytes.
const MAX_AI_CONTEXT_CHARS: usize = 20_000;
/// Largest number of files one call may add or remove.
const MAX_FILES: usize = 1000;
/// Default page size of `projects.get_context`.
const DEFAULT_CONTEXT_FILES: u32 = 200;
/// Largest page size of `projects.get_context`.
const MAX_CONTEXT_FILES: u32 = 1000;
/// Version of the `projects.get_context` cursor format.
const CONTEXT_CURSOR_VERSION: u8 = 1;

/// `projects.list`
pub(crate) async fn list(
    core: &Core,
    _context: &RequestContext,
    _params: ProjectsListParams,
) -> Result<ProjectsListResult> {
    let projects = {
        let mut conn = core.db.read().await.map_err(db_error)?;
        let rows = repo::list(&mut conn).await.map_err(db_error)?;
        let mut projects = Vec::with_capacity(rows.len());
        for project in rows {
            let files = repo::files_with_entries(&mut conn, &project.project_id)
                .await
                .map_err(db_error)?;
            projects.push(dto(project, files));
        }
        projects
    };
    Ok(ProjectsListResult { projects })
}

/// `projects.get_context` (API.md 5 and 6, S6-06).
///
/// Agents see the project only through roots for which they have `filesystem.read` with mode
/// `allow`; files of other roots are omitted. Key files carry their metadata. The file list is
/// paginated; the cursor belongs to the project.
pub(crate) async fn get_context(
    core: &Core,
    context: &RequestContext,
    params: ProjectsGetContextParams,
    method: &'static str,
) -> Result<ProjectsGetContextResult> {
    let limit = params.limit.unwrap_or(DEFAULT_CONTEXT_FILES);
    if !(1..=MAX_CONTEXT_FILES).contains(&limit) {
        return Err(invalid("The limit must be between 1 and 1000"));
    }
    let (project, entries) = {
        let mut conn = core.db.read().await.map_err(db_error)?;
        let project = repo::get(&mut conn, &params.project_id)
            .await
            .map_err(db_error)?
            .ok_or_else(unknown_project)?;
        let entries = repo::files_with_entries(&mut conn, &params.project_id)
            .await
            .map_err(db_error)?;
        (project, entries)
    };
    let allowed_roots = if context.principal.is_user() {
        None
    } else {
        let roots = permissions::permitted_root_ids(core, context, &[Permission::Read]).await?;
        if roots.is_empty() {
            return Err(
                permissions::deny(core, context, method, None, Some(Permission::Read)).await,
            );
        }
        Some(roots)
    };
    let visible: Vec<_> = entries
        .into_iter()
        .filter(|entry| {
            allowed_roots
                .as_ref()
                .is_none_or(|roots| roots.contains(&entry.root_id))
        })
        .collect();
    let total = u64::try_from(visible.len()).unwrap_or(u64::MAX);
    let offset = params
        .cursor
        .as_deref()
        .map(|text| parse_context_cursor(text, &params.project_id))
        .transpose()?
        .unwrap_or(0);
    if offset > visible.len() {
        return Err(invalid("The cursor is invalid"));
    }
    let limit = usize::try_from(limit).unwrap_or(usize::MAX);
    let end = offset.saturating_add(limit).min(visible.len());
    let next_cursor = (end < visible.len()).then(|| write_context_cursor(&params.project_id, end));
    let mut key_files = Vec::new();
    for entry in visible
        .iter()
        .filter(|entry| entry.role == ProjectFileRole::KeyFile)
    {
        // A key file that is gone from disk or on an offline root must not hide the whole
        // project context; it is left out of `key_files` and stays in the file list.
        match files::get_metadata(
            core,
            context,
            FilesGetMetadataParams {
                target: PathRef::Root {
                    root_id: entry.root_id,
                    rel_path: entry.rel_path.clone(),
                },
                include_hash: false,
            },
            method,
            Permission::Read,
        )
        .await
        {
            Ok(metadata) => key_files.push(metadata),
            Err(error) if matches!(error.code, ErrorCode::NotFound | ErrorCode::RootOffline) => {}
            Err(error) => return Err(error),
        }
    }
    let files = visible[offset..end].iter().cloned().map(file_dto).collect();
    Ok(ProjectsGetContextResult {
        project_id: project.project_id,
        name: project.name,
        description: project.description,
        ai_context: project.ai_context,
        primary_root_id: project.primary_root_id,
        key_files,
        files,
        next_cursor,
        total,
    })
}

#[derive(Debug, Serialize, Deserialize)]
struct ContextCursor {
    v: u8,
    project_id: String,
    offset: usize,
}

fn write_context_cursor(project_id: &str, offset: usize) -> String {
    let cursor = ContextCursor {
        v: CONTEXT_CURSOR_VERSION,
        project_id: project_id.to_owned(),
        offset,
    };
    base64::encode(&serde_json::to_vec(&cursor).unwrap_or_default())
}

fn parse_context_cursor(text: &str, project_id: &str) -> Result<usize> {
    let bytes = base64::decode(text).ok_or_else(|| invalid("The cursor is invalid"))?;
    let cursor: ContextCursor =
        serde_json::from_slice(&bytes).map_err(|_| invalid("The cursor is invalid"))?;
    if cursor.v != CONTEXT_CURSOR_VERSION || cursor.project_id != project_id {
        return Err(invalid("The cursor is invalid"));
    }
    Ok(cursor.offset)
}

/// `projects.create`
pub(crate) async fn create(
    core: &Core,
    _context: &RequestContext,
    params: ProjectsCreateParams,
) -> Result<ProjectsCreateResult> {
    let name = valid_name(&params.name)?;
    let name_key = PathKey::of(&name).as_str().to_owned();
    let description = plain_text(params.description.as_deref());
    let ai_context = valid_ai_context(params.ai_context.as_deref())?;
    if let Some(root_id) = params.primary_root_id {
        roots::find(core, root_id).await?;
    }
    let project_id = Uuid::now_v7().to_string();
    let now = now_ms();
    core.db
        .write(async |conn| {
            repo::create(
                conn,
                &NewProject {
                    project_id: &project_id,
                    name: &name,
                    name_key: &name_key,
                    description: description.as_deref(),
                    ai_context: ai_context.as_deref(),
                    primary_root_id: params.primary_root_id,
                    created_at: now,
                    updated_at: now,
                },
            )
            .await?;
            Ok(())
        })
        .await
        .map_err(duplicate_or_db)?;
    let project = load(core, &project_id).await?;
    Ok(ProjectsCreateResult { project })
}

/// `projects.update`
pub(crate) async fn update(
    core: &Core,
    _context: &RequestContext,
    params: ProjectsUpdateParams,
) -> Result<ProjectsUpdateResult> {
    let existing = {
        let mut conn = core.db.read().await.map_err(db_error)?;
        repo::get(&mut conn, &params.project_id)
            .await
            .map_err(db_error)?
            .ok_or_else(unknown_project)?
    };
    let name = params.name.as_deref().map(valid_name).transpose()?;
    let name_key = name
        .as_deref()
        .map(|name| PathKey::of(name).as_str().to_owned());
    let description_text = params
        .description
        .as_deref()
        .map(|text| plain_text(Some(text)));
    let ai_context_text = match params.ai_context.as_deref() {
        Some(text) => Some(valid_ai_context(Some(text))?),
        None => None,
    };
    let description = description_text.as_ref().map(|text| text.as_deref());
    let ai_context = ai_context_text.as_ref().map(|text| text.as_deref());
    core.db
        .write(async |conn| {
            let changed = repo::update(
                conn,
                &existing.project_id,
                &ProjectChanges {
                    name: name.as_deref(),
                    name_key: name_key.as_deref(),
                    description,
                    ai_context,
                    primary_root_id: None,
                    updated_at: now_ms(),
                },
            )
            .await?;
            if !changed {
                return Ok(Err(unknown_project()));
            }
            Ok(Ok(()))
        })
        .await
        .map_err(duplicate_or_db)??;
    let project = load(core, &params.project_id).await?;
    Ok(ProjectsUpdateResult { project })
}

/// `projects.add_files`
pub(crate) async fn add_files(
    core: &Core,
    context: &RequestContext,
    params: ProjectsAddFilesParams,
) -> Result<ProjectsAddFilesResult> {
    let project_id = existing_project(core, &params.project_id).await?;
    let entry_ids = resolve_targets(core, context, params.targets, "projects.add_files").await?;
    let role = match params.role {
        ProjectRole::Member => ProjectFileRole::Member,
        ProjectRole::KeyFile => ProjectFileRole::KeyFile,
    };
    let now = now_ms();
    let added = core
        .db
        .write(async |conn| {
            let mut added = 0_u64;
            for entry_id in &entry_ids {
                repo::add_file(conn, &project_id, *entry_id, role, now).await?;
                added += 1;
            }
            Ok(added)
        })
        .await
        .map_err(db_error)?;
    let project = load(core, &project_id).await?;
    Ok(ProjectsAddFilesResult { project, added })
}

/// `projects.remove_files`
pub(crate) async fn remove_files(
    core: &Core,
    context: &RequestContext,
    params: ProjectsRemoveFilesParams,
) -> Result<ProjectsRemoveFilesResult> {
    let project_id = existing_project(core, &params.project_id).await?;
    let entry_ids = resolve_targets(core, context, params.targets, "projects.remove_files").await?;
    let removed = core
        .db
        .write(async |conn| {
            let mut removed = 0_u64;
            for entry_id in &entry_ids {
                if repo::unlink_file(conn, &project_id, *entry_id).await? {
                    removed += 1;
                }
            }
            Ok(removed)
        })
        .await
        .map_err(db_error)?;
    let project = load(core, &project_id).await?;
    Ok(ProjectsRemoveFilesResult { project, removed })
}

/// Returns the project with its files or `NOT_FOUND`.
async fn load(core: &Core, project_id: &str) -> Result<ProjectDto> {
    let mut conn = core.db.read().await.map_err(db_error)?;
    let project = repo::get(&mut conn, project_id)
        .await
        .map_err(db_error)?
        .ok_or_else(unknown_project)?;
    let files = repo::files_with_entries(&mut conn, project_id)
        .await
        .map_err(db_error)?;
    Ok(dto(project, files))
}

/// Checks that a project exists and returns its identifier.
async fn existing_project(core: &Core, project_id: &str) -> Result<String> {
    let mut conn = core.db.read().await.map_err(db_error)?;
    if repo::get(&mut conn, project_id)
        .await
        .map_err(db_error)?
        .is_none()
    {
        return Err(unknown_project());
    }
    Ok(project_id.to_owned())
}

/// Resolves every target to an indexed entry id before anything is written.
async fn resolve_targets(
    core: &Core,
    context: &RequestContext,
    targets: Vec<PathRef>,
    method: &'static str,
) -> Result<Vec<i64>> {
    if targets.is_empty() {
        return Err(invalid("At least one file is required"));
    }
    if targets.len() > MAX_FILES {
        return Err(NexusError::new(
            ErrorCode::TooLarge,
            "At most 1000 files can be added or removed at once",
        ));
    }
    let mut entry_ids = Vec::with_capacity(targets.len());
    for target in targets {
        entry_ids.push(ui::entry_of(core, context, target, method).await?.entry_id);
    }
    Ok(entry_ids)
}

fn dto(project: Project, files: Vec<ProjectFileEntry>) -> ProjectDto {
    ProjectDto {
        project_id: project.project_id,
        name: project.name,
        description: project.description,
        ai_context: project.ai_context,
        primary_root_id: project.primary_root_id,
        created_at: project.created_at,
        updated_at: project.updated_at,
        files: files.into_iter().map(file_dto).collect(),
    }
}

fn file_dto(file: ProjectFileEntry) -> ProjectFileDto {
    ProjectFileDto {
        entry_uid: file.uid,
        root_id: file.root_id,
        rel_path: file.rel_path,
        name: file.name,
        kind: stored_file_kind(file.kind),
        role: match file.role {
            ProjectFileRole::Member => ProjectRole::Member,
            ProjectFileRole::KeyFile => ProjectRole::KeyFile,
        },
        added_at: file.added_at,
    }
}

/// Checks a project name and returns it without surrounding whitespace.
fn valid_name(name: &str) -> Result<String> {
    let trimmed = name.trim();
    let length = trimmed.chars().count();
    if length == 0 || length > MAX_NAME_CHARS || trimmed.chars().any(char::is_control) {
        return Err(invalid("A project name has 1 to 60 characters"));
    }
    Ok(trimmed.to_owned())
}

/// An empty text removes the description or `ai_context`.
fn plain_text(text: Option<&str>) -> Option<String> {
    text.map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn valid_ai_context(text: Option<&str>) -> Result<Option<String>> {
    let text = plain_text(text);
    if text
        .as_deref()
        .is_some_and(|text| text.chars().count() > MAX_AI_CONTEXT_CHARS)
    {
        return Err(invalid("The AI context has at most 20000 characters"));
    }
    Ok(text)
}

fn duplicate_or_db(error: nexus_db::DbError) -> NexusError {
    if error.is_unique_violation() {
        NexusError::new(
            ErrorCode::InvalidArgument,
            "A project with this name exists",
        )
        .with_details(serde_json::json!({ "reason": "duplicate_name" }))
    } else {
        db_error(error)
    }
}

fn unknown_project() -> NexusError {
    NexusError::new(ErrorCode::NotFound, "The project does not exist")
        .with_details(serde_json::json!({ "reason": "unknown_project" }))
}

fn invalid(message: &str) -> NexusError {
    NexusError::new(ErrorCode::InvalidArgument, message)
}
