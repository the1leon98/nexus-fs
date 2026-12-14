//! `tags.*`: user-defined labels of files and folders (DATABASE.md 6.17).
//!
//! A tag belongs to the installation, so one tag can label entries of several storage roots.
//! Tags never change a file.

use nexus_db::repo::tags::{self as repo, Tag};
use nexus_filesystem::PathKey;
use nexus_protocol::{
    ErrorCode, NexusError, PathRef, TagDto, TagsAssignParams, TagsAssignResult, TagsCreateParams,
    TagsCreateResult, TagsDeleteParams, TagsDeleteResult, TagsListParams, TagsListResult,
    TagsUnassignParams, TagsUnassignResult, TagsUpdateParams, TagsUpdateResult,
};
use serde_json::json;

use crate::Core;
use crate::audit;
use crate::context::RequestContext;
use crate::error::{Result, db_error};
use crate::ui;

/// Longest accepted tag name.
const MAX_NAME_CHARS: usize = 40;

/// `tags.list`
pub(crate) async fn list(
    core: &Core,
    _context: &RequestContext,
    _params: TagsListParams,
) -> Result<TagsListResult> {
    let mut conn = core.db.read().await.map_err(db_error)?;
    let tags = repo::list(&mut conn)
        .await
        .map_err(db_error)?
        .iter()
        .map(tag_dto)
        .collect();
    Ok(TagsListResult { tags })
}

/// `tags.create`
pub(crate) async fn create(
    core: &Core,
    context: &RequestContext,
    params: TagsCreateParams,
) -> Result<TagsCreateResult> {
    let name = valid_name(&params.name)?;
    let name_key = PathKey::of(&name).as_str().to_owned();
    let color = valid_color(params.color.as_deref())?;
    let now = audit::now_ms();
    let tag_id = core
        .db
        .write(async |conn| {
            let tag_id = repo::create(conn, &name, &name_key, color.as_deref(), now).await?;
            audit::tags_changed(
                conn,
                context,
                "tags.create".to_owned(),
                json!({ "tag_id": &tag_id, "name": &name }),
            )
            .await?;
            Ok(tag_id)
        })
        .await
        .map_err(duplicate_or_db)?;
    Ok(TagsCreateResult {
        tag: TagDto {
            tag_id,
            name,
            color,
        },
    })
}

/// `tags.update`
pub(crate) async fn update(
    core: &Core,
    context: &RequestContext,
    params: TagsUpdateParams,
) -> Result<TagsUpdateResult> {
    let existing = {
        let mut conn = core.db.read().await.map_err(db_error)?;
        repo::get(&mut conn, &params.tag_id)
            .await
            .map_err(db_error)?
            .ok_or_else(unknown_tag)?
    };
    let name = match params.name.as_deref() {
        Some(name) => valid_name(name)?,
        None => existing.name.clone(),
    };
    let name_key = PathKey::of(&name).as_str().to_owned();
    let color = match params.color.as_deref() {
        // An empty string removes the colour; leaving the field out keeps it.
        Some("") => None,
        Some(color) => Some(valid_color(Some(color))?.unwrap_or_default()),
        None => existing.color.clone(),
    };
    let tag_id = params.tag_id.clone();
    core.db
        .write(async |conn| {
            let _ = repo::rename(conn, &tag_id, &name, &name_key).await?;
            repo::set_color(conn, &tag_id, color.as_deref()).await?;
            audit::tags_changed(
                conn,
                context,
                "tags.update".to_owned(),
                json!({ "tag_id": &tag_id, "name": &name, "color": &color }),
            )
            .await?;
            Ok(())
        })
        .await
        .map_err(duplicate_or_db)?;
    Ok(TagsUpdateResult {
        tag: TagDto {
            tag_id: params.tag_id,
            name,
            color,
        },
    })
}

/// `tags.delete`
pub(crate) async fn delete(
    core: &Core,
    context: &RequestContext,
    params: TagsDeleteParams,
) -> Result<TagsDeleteResult> {
    let tag_id = params.tag_id;
    let removed = core
        .db
        .write(async |conn| {
            let removed = repo::delete(conn, &tag_id).await?;
            if removed {
                audit::tags_changed(
                    conn,
                    context,
                    "tags.delete".to_owned(),
                    json!({ "tag_id": &tag_id }),
                )
                .await?;
            }
            Ok(removed)
        })
        .await
        .map_err(db_error)?;
    if !removed {
        return Err(unknown_tag());
    }
    Ok(TagsDeleteResult { tag_id })
}

/// `tags.assign`
pub(crate) async fn assign(
    core: &Core,
    context: &RequestContext,
    params: TagsAssignParams,
) -> Result<TagsAssignResult> {
    let entry_ids = resolve_targets(core, context, params.targets, "tags.assign").await?;
    let tag_id = existing_tag(core, &params.tag_id).await?;
    let added_by = context.principal.to_string();
    let assigned = core
        .db
        .write(async |conn| {
            let mut assigned = 0_u64;
            for entry_id in &entry_ids {
                if repo::assign(conn, *entry_id, &tag_id, &added_by, audit::now_ms()).await? {
                    assigned += 1;
                }
            }
            audit::tags_changed(
                conn,
                context,
                "tags.assign".to_owned(),
                json!({ "tag_id": &tag_id, "entry_ids": &entry_ids, "assigned": assigned }),
            )
            .await?;
            Ok(assigned)
        })
        .await
        .map_err(db_error)?;
    Ok(TagsAssignResult { tag_id, assigned })
}

/// `tags.unassign`
pub(crate) async fn unassign(
    core: &Core,
    context: &RequestContext,
    params: TagsUnassignParams,
) -> Result<TagsUnassignResult> {
    let entry_ids = resolve_targets(core, context, params.targets, "tags.unassign").await?;
    let tag_id = existing_tag(core, &params.tag_id).await?;
    let removed = core
        .db
        .write(async |conn| {
            let mut removed = 0_u64;
            for entry_id in &entry_ids {
                if repo::unassign(conn, *entry_id, &tag_id).await? {
                    removed += 1;
                }
            }
            audit::tags_changed(
                conn,
                context,
                "tags.unassign".to_owned(),
                json!({ "tag_id": &tag_id, "entry_ids": &entry_ids, "removed": removed }),
            )
            .await?;
            Ok(removed)
        })
        .await
        .map_err(db_error)?;
    Ok(TagsUnassignResult { tag_id, removed })
}

/// Resolves every target to its index entry before anything is written.
async fn resolve_targets(
    core: &Core,
    context: &RequestContext,
    targets: Vec<PathRef>,
    method: &'static str,
) -> Result<Vec<i64>> {
    if targets.is_empty() {
        return Err(invalid("At least one target is required"));
    }
    let mut entry_ids = Vec::with_capacity(targets.len());
    for target in targets {
        entry_ids.push(ui::entry_of(core, context, target, method).await?.entry_id);
    }
    Ok(entry_ids)
}

/// Checks that the tag exists and returns its identifier.
async fn existing_tag(core: &Core, tag_id: &str) -> Result<String> {
    let mut conn = core.db.read().await.map_err(db_error)?;
    if repo::get(&mut conn, tag_id)
        .await
        .map_err(db_error)?
        .is_none()
    {
        return Err(unknown_tag());
    }
    Ok(tag_id.to_owned())
}

fn tag_dto(tag: &Tag) -> TagDto {
    TagDto {
        tag_id: tag.tag_id.clone(),
        name: tag.name.clone(),
        color: tag.color.clone(),
    }
}

/// Checks a tag name and returns it without surrounding whitespace.
fn valid_name(name: &str) -> Result<String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.chars().count() > MAX_NAME_CHARS {
        return Err(invalid("A tag name has 1 to 40 characters"));
    }
    Ok(trimmed.to_owned())
}

/// Checks a tag colour and returns it in lower case.
fn valid_color(color: Option<&str>) -> Result<Option<String>> {
    let Some(color) = color else {
        return Ok(None);
    };
    let valid = color.len() == 7
        && color.starts_with('#')
        && color[1..]
            .chars()
            .all(|character| character.is_ascii_hexdigit());
    if !valid {
        return Err(
            NexusError::new(ErrorCode::InvalidArgument, "A tag colour is #rrggbb")
                .with_details(json!({ "reason": "invalid_color" })),
        );
    }
    Ok(Some(color.to_ascii_lowercase()))
}

/// Maps a duplicate tag name to `INVALID_ARGUMENT` instead of an internal error.
fn duplicate_or_db(error: nexus_db::DbError) -> NexusError {
    if error.is_unique_violation() {
        NexusError::new(ErrorCode::InvalidArgument, "A tag with this name exists")
            .with_details(json!({ "reason": "duplicate_name" }))
    } else {
        db_error(error)
    }
}

fn unknown_tag() -> NexusError {
    NexusError::new(ErrorCode::NotFound, "The tag does not exist")
        .with_details(json!({ "reason": "unknown_tag" }))
}

fn invalid(message: &str) -> NexusError {
    NexusError::new(ErrorCode::InvalidArgument, message)
}
