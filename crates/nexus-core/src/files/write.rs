//! Writing `files.*` methods: create, edit, rename, move, copy and delete (API.md 5, S5-04).
//!
//! Every method first checks the permission, the protection list and the state on disk, then
//! builds an [`OperationPlan`]. A dry run only stores the plan through `Operations::preview`.
//! Everything else runs through the write-ahead pipeline (S5-02) and the handle-based functions of
//! `nexus-filesystem` (S5-03). After success the index is updated for exactly the changed paths, so
//! `uid`, tags, colour and pin survive a rename or move.

use nexus_db::repo::operations::{ItemStatus, OperationAction, OperationKind, OperationStatus};
use nexus_db::repo::roots::StorageRoot;
use nexus_filesystem::{
    EntryKind, FsError, FsEvent, InvalidPath, Links, NormalizedPath, PathError, PathKey,
    RootHandle, ScopedPath, copy_with, create_dir, hash_bytes, hash_file, move_entry_with,
    read_dir, read_range, recycle, rename, restore_snapshot_atomic, stat, validate_new_name,
    write_atomic,
};
use nexus_protocol::{
    ConflictPolicy, CreateKind, ErrorCode, FilesCopyParams, FilesCreateParams, FilesDeleteParams,
    FilesEditParams, FilesMoveParams, FilesRenameParams, NexusError, OperationActionDto,
    OperationItemDto, OperationItemStatusDto, OperationResultDto, OperationStatusDto, PathRef,
    TextEdit,
};
use serde_json::json;

use crate::context::RequestContext;
use crate::error::{Result, blocking, fs_error};
use crate::files;
use crate::ops::{
    ExpectedState, OperationError, OperationPlan, PlannedStep, SnapshotCall, SnapshotRequest,
    SnapshotStore, StepAction, StepCall, StepFuture, StepPayload, StepState,
};
use crate::permissions::{Decision, Permission};
use crate::{Core, roots};

/// The largest text `files.create` and `files.edit` accept (API.md 5).
const MAX_CONTENT: usize = 8 * 1024 * 1024;
/// The largest number of entries one operation may touch (SECURITY.md 5).
const MAX_ITEMS: usize = 1000;
/// How many numbered names `conflict = rename` tries before it gives up.
const MAX_RENAMES: u32 = 1000;

/// Refuses new names from agents that contain invisible characters (BUG-016).
///
/// Characters such as U+202E reverse the reading direction: `report<U+202E>txt.bat` looks like
/// `reporttab.txt`. A person would approve another file type than the one that is written.
/// People may still use such names, because these characters are part of some languages.
fn deny_hidden_characters(context: &RequestContext, name: &str) -> Result<()> {
    let hidden = |c: char| {
        matches!(c, '\u{061C}' | '\u{200B}' | '\u{200E}' | '\u{200F}' | '\u{FEFF}'
            | '\u{202A}'..='\u{202E}' | '\u{2060}'..='\u{2069}')
    };
    if !context.principal.is_user() && name.chars().any(hidden) {
        return Err(fs_error(
            PathError::from(InvalidPath::ForbiddenCharacter).into(),
        ));
    }
    Ok(())
}

/// `files.create`
pub(crate) async fn create(
    core: &Core,
    context: &RequestContext,
    params: FilesCreateParams,
    method: &'static str,
    permission: Permission,
) -> Result<OperationResultDto> {
    let reason = crate::approvals::validate_reason(params.reason.as_deref())?;
    deny_agent_replace(core, context, params.conflict, method, permission).await?;
    let (root, target_rel, target_path, decision) =
        locate(core, context, params.target, method, permission).await?;
    ensure_safe(&target_path)?;
    let (folder, name) =
        split_relative(&target_rel).map(|(folder, name)| (folder.to_owned(), name.to_owned()))?;
    deny_hidden_characters(context, &name)?;
    let root_path = root_path(&root).await?;
    let is_dir = params.kind == CreateKind::Folder;
    let bytes = match params.kind {
        CreateKind::Folder => {
            if params.content.is_some() {
                return Err(invalid("A folder cannot have content"));
            }
            None
        }
        CreateKind::File => {
            let bytes = params.content.unwrap_or_default().into_bytes();
            if bytes.len() > MAX_CONTENT {
                return Err(too_large("At most 8 MiB can be written"));
            }
            Some(bytes)
        }
    };

    let final_name = destination(
        root_path.clone(),
        folder.clone(),
        name,
        is_dir,
        params.conflict,
        Vec::new(),
    )
    .await?;
    let final_rel = join_relative(&folder, &final_name);
    let final_path = absolute(&root_path, &final_rel)?;
    ensure_safe(&final_path)?;

    let (kind, action) = if is_dir {
        (OperationKind::CreateDir, OperationAction::Mkdir)
    } else {
        (OperationKind::CreateFile, OperationAction::Create)
    };
    let summary = format!(
        "Create {} {}",
        if is_dir { "folder" } else { "file" },
        final_rel
    );
    let request = json!({
        "target": final_rel,
        "kind": if is_dir { "folder" } else { "file" },
        "conflict": policy_name(params.conflict),
    });
    let mut step = PlannedStep::new(action).target(final_path.as_str());
    if params.conflict == ConflictPolicy::Replace {
        step = step.replace_target().with_snapshot();
    }
    let plan = OperationPlan::new(kind, summary, request)
        .root(root.root_id)
        .step(step)
        .affected_count(1);
    let payload = bytes.map_or(Payload::None, Payload::Bytes);
    let action = FileAction::new(
        root_path,
        vec![payload],
        core.snapshots.clone(),
        params.confirm_no_snapshot && context.principal.is_user(),
    );
    run(
        core,
        context,
        &root,
        plan,
        &action,
        params.dry_run,
        decision,
        reason.as_deref(),
    )
    .await
}

/// `files.edit`
pub(crate) async fn edit(
    core: &Core,
    context: &RequestContext,
    params: FilesEditParams,
    method: &'static str,
    permission: Permission,
) -> Result<OperationResultDto> {
    let reason = crate::approvals::validate_reason(params.reason.as_deref())?;
    let (root, rel_path, path, decision) =
        locate(core, context, params.target, method, permission).await?;
    ensure_safe(&path)?;
    let expected = parse_hash(&params.expected_hash)?;
    let root_path = root_path(&root).await?;
    if !context.principal.is_user() {
        ensure_no_protected_alias(root_path.clone(), rel_path.clone()).await?;
    }

    if params.replace_all.is_some() && !params.edits.is_empty() {
        return Err(invalid("Use either edits or replace_all, not both"));
    }
    let (text, current_hash) = read_text(root_path.clone(), rel_path.clone()).await?;
    if current_hash != expected {
        return Err(NexusError::new(
            ErrorCode::Conflict,
            "The file changed since it was read",
        ));
    }
    let content = match params.replace_all {
        Some(replace_all) => replace_all,
        None => {
            if params.edits.is_empty() {
                return Err(invalid("At least one edit is needed"));
            }
            apply_edits(&text, &params.edits)?
        }
    };
    let diff = (!context.principal.is_user())
        .then(|| crate::approvals::unified_diff(&rel_path, &text, &content));
    let bytes = content.into_bytes();
    if bytes.len() > MAX_CONTENT {
        return Err(too_large("At most 8 MiB can be written"));
    }

    let mut plan = OperationPlan::new(
        OperationKind::Edit,
        format!("Edit {rel_path}"),
        json!({ "target": rel_path, "edits": params.edits.len() }),
    )
    .root(root.root_id)
    .step(
        PlannedStep::new(OperationAction::Write)
            .target(path.as_str())
            .expect(ExpectedState::hash(expected))
            .with_snapshot(),
    )
    .affected_count(1);
    if let Some(diff) = diff {
        plan = plan.preview_diff(diff);
    }
    let action = FileAction::new(
        root_path,
        vec![Payload::Bytes(bytes)],
        core.snapshots.clone(),
        params.confirm_no_snapshot && context.principal.is_user(),
    );
    run(
        core,
        context,
        &root,
        plan,
        &action,
        params.dry_run,
        decision,
        reason.as_deref(),
    )
    .await
}

/// `files.rename`
pub(crate) async fn rename_entry(
    core: &Core,
    context: &RequestContext,
    params: FilesRenameParams,
    method: &'static str,
    permission: Permission,
) -> Result<OperationResultDto> {
    tracing::Instrument::instrument(
        rename_entry_inner(core, context, params, method, permission),
        tracing::info_span!("files.rename"),
    )
    .await
}

/// The work of `files.rename`; the caller wraps it in the `files.rename` span (BUG-005).
async fn rename_entry_inner(
    core: &Core,
    context: &RequestContext,
    params: FilesRenameParams,
    method: &'static str,
    permission: Permission,
) -> Result<OperationResultDto> {
    // Everything before the plan is the "check" phase: permission, protection list, state on disk
    // and the conflict check. It must not grow with the size of the storage root.
    let check = tracing::info_span!("ops.check");
    let dry_run = params.dry_run;
    let reason = crate::approvals::validate_reason(params.reason.as_deref())?;
    let prepared = tracing::Instrument::instrument(
        prepare_rename(core, context, params, method, permission),
        check,
    )
    .await?;
    let (root, root_path, plan, decision) = prepared;
    let action = FileAction::new(
        root_path,
        vec![Payload::None],
        core.snapshots.clone(),
        false,
    );
    run(
        core,
        context,
        &root,
        plan,
        &action,
        dry_run,
        decision,
        reason.as_deref(),
    )
    .await
}

/// Resolves the rename target and builds the plan.
async fn prepare_rename(
    core: &Core,
    context: &RequestContext,
    params: FilesRenameParams,
    method: &'static str,
    permission: Permission,
) -> Result<(StorageRoot, NormalizedPath, OperationPlan, Decision)> {
    let (root, rel_path, path, decision) =
        locate(core, context, params.target, method, permission).await?;
    ensure_safe(&path)?;
    validate_new_name(&params.new_name).map_err(|error| fs_error(error.into()))?;
    deny_hidden_characters(context, &params.new_name)?;
    let root_path = root_path(&root).await?;
    let kind = entry_kind(root_path.clone(), rel_path.clone()).await?;
    let (folder, _) = split_relative(&rel_path)?;
    let final_name = destination(
        root_path.clone(),
        folder.to_owned(),
        params.new_name.clone(),
        kind == EntryKind::Dir,
        ConflictPolicy::Fail,
        Vec::new(),
    )
    .await?;
    let final_rel = join_relative(folder, &final_name);
    let final_path = absolute(&root_path, &final_rel)?;
    ensure_safe(&final_path)?;

    let plan = OperationPlan::new(
        OperationKind::Rename,
        format!("Rename {rel_path} to {final_name}"),
        json!({ "target": rel_path, "new_name": final_name }),
    )
    .root(root.root_id)
    .step(
        PlannedStep::new(OperationAction::Rename)
            .source(path.as_str())
            .target(final_path.as_str()),
    )
    .affected_count(1);
    Ok((root, root_path, plan, decision))
}

/// `files.move`
pub(crate) async fn move_entries(
    core: &Core,
    context: &RequestContext,
    params: FilesMoveParams,
    method: &'static str,
    source_permission: Permission,
    target_permission: Permission,
) -> Result<OperationResultDto> {
    tracing::Instrument::instrument(
        move_or_copy(
            core,
            context,
            params,
            false,
            method,
            source_permission,
            target_permission,
        ),
        tracing::info_span!("files.move"),
    )
    .await
}

/// `files.copy`
pub(crate) async fn copy_entries(
    core: &Core,
    context: &RequestContext,
    params: FilesCopyParams,
    method: &'static str,
    source_permission: Permission,
    target_permission: Permission,
) -> Result<OperationResultDto> {
    tracing::Instrument::instrument(
        move_or_copy(
            core,
            context,
            FilesMoveParams {
                targets: params.targets,
                reason: params.reason,
                target_dir: params.target_dir,
                conflict: params.conflict,
                confirm_no_snapshot: params.confirm_no_snapshot,
                dry_run: params.dry_run,
            },
            true,
            method,
            source_permission,
            target_permission,
        ),
        tracing::info_span!("files.copy"),
    )
    .await
}

/// Agents never overwrite an existing entry (review S6-05, API.md 6).
///
/// `replace` turns create, copy and move into a change of existing content. With only the right
/// to create or move, an agent would otherwise reach what needs `modify` – and even `modify` is
/// granted for `files.edit` with an expected hash, not for a blind overwrite.
async fn deny_agent_replace(
    core: &Core,
    context: &RequestContext,
    conflict: ConflictPolicy,
    method: &'static str,
    permission: Permission,
) -> Result<()> {
    if conflict == ConflictPolicy::Replace && !context.principal.is_user() {
        return Err(crate::permissions::deny(core, context, method, None, Some(permission)).await);
    }
    Ok(())
}

async fn move_or_copy(
    core: &Core,
    context: &RequestContext,
    params: FilesMoveParams,
    copying: bool,
    method: &'static str,
    source_permission: Permission,
    target_permission: Permission,
) -> Result<OperationResultDto> {
    let reason = crate::approvals::validate_reason(params.reason.as_deref())?;
    deny_agent_replace(core, context, params.conflict, method, target_permission).await?;
    if params.targets.is_empty() {
        return Err(invalid("At least one target is needed"));
    }
    if params.targets.len() > MAX_ITEMS {
        return Err(too_large("At most 1000 entries per operation"));
    }
    // Resolve the destination and every source, and check every permission before touching the
    // file system. The strictest decision of all single checks wins (S6-05).
    let (root, dest_rel, dest_decision) =
        locate_dir(core, context, params.target_dir, method, target_permission).await?;
    let mut decision = dest_decision;
    let mut resolved = Vec::with_capacity(params.targets.len());
    for target in params.targets {
        let (source_root, source_rel, source_path, source_decision) =
            locate(core, context, target, method, source_permission).await?;
        decision = decision.strictest(source_decision);
        resolved.push((source_root, source_rel, source_path));
    }

    let root_path = root_path(&root).await?;
    // The destination folder must exist even when there is no target to resolve its name.
    if entry_kind(root_path.clone(), dest_rel.clone()).await? != EntryKind::Dir {
        return Err(invalid("The destination is not a folder"));
    }

    let mut steps = Vec::with_capacity(resolved.len());
    let mut used = Vec::new();
    let mut source_paths = Vec::with_capacity(resolved.len());
    let mut copy_budget = MAX_ITEMS;
    let mut move_budget = 101_usize;
    for (source_root, source_rel, source_path) in resolved {
        if source_root.root_id != root.root_id {
            return Err(invalid("All entries must lie in the same storage root"));
        }
        ensure_safe(&source_path)?;
        let kind = entry_kind(root_path.clone(), source_rel.clone()).await?;
        if kind == EntryKind::Dir && is_same_or_below(&dest_rel, &source_rel) {
            return Err(invalid("A folder cannot be copied or moved into itself"));
        }
        if params.conflict == ConflictPolicy::Replace && kind == EntryKind::Dir {
            return Err(not_supported(
                "A folder cannot replace another entry; only a file over a file is supported",
            ));
        }
        if copying {
            // Count the whole tree before anything is created, so an oversized copy leaves no
            // half-finished folder behind (SECURITY.md 5).
            copy_budget = count_entries(root_path.clone(), source_rel.clone(), copy_budget).await?;
            if !context.principal.is_user() {
                ensure_no_protected_alias(root_path.clone(), source_rel.clone()).await?;
            }
        } else {
            count_tree_up_to(root_path.clone(), source_rel.clone(), &mut move_budget).await?;
        }
        let (_, name) = split_relative(&source_rel)?;
        let final_name = destination(
            root_path.clone(),
            dest_rel.clone(),
            name.to_owned(),
            kind == EntryKind::Dir,
            params.conflict,
            used.clone(),
        )
        .await?;
        used.push(final_name.clone());
        let final_rel = join_relative(&dest_rel, &final_name);
        let final_path = absolute(&root_path, &final_rel)?;
        ensure_safe(&final_path)?;
        source_paths.push(source_rel);
        let action = if copying {
            OperationAction::Copy
        } else {
            OperationAction::Move
        };
        let mut step = PlannedStep::new(action)
            .source(source_path.as_str())
            .target(final_path.as_str());
        if params.conflict == ConflictPolicy::Replace {
            step = step.replace_target().with_snapshot();
        }
        steps.push(step);
    }
    let affected_count = if copying {
        MAX_ITEMS - copy_budget
    } else {
        101_usize.saturating_sub(move_budget)
    };

    let (kind, verb) = if copying {
        (OperationKind::Copy, "Copy")
    } else {
        (OperationKind::Move, "Move")
    };
    let summary = format!(
        "{verb} {} {} to {}",
        source_paths.len(),
        if source_paths.len() == 1 {
            "entry"
        } else {
            "entries"
        },
        if dest_rel.is_empty() {
            "the root"
        } else {
            &dest_rel
        }
    );
    let request = json!({
        "targets": source_paths,
        "target_dir": dest_rel,
        "conflict": policy_name(params.conflict),
    });
    let mut plan = OperationPlan::new(kind, summary, request)
        .root(root.root_id)
        .affected_count(affected_count);
    for step in steps {
        plan = plan.step(step);
    }
    let payloads = vec![Payload::None; plan.steps.len()];
    let action = FileAction::new(
        root_path,
        payloads,
        core.snapshots.clone(),
        params.confirm_no_snapshot && context.principal.is_user(),
    );
    run(
        core,
        context,
        &root,
        plan,
        &action,
        params.dry_run,
        decision,
        reason.as_deref(),
    )
    .await
}

/// `files.delete`
pub(crate) async fn delete(
    core: &Core,
    context: &RequestContext,
    params: FilesDeleteParams,
    method: &'static str,
    permission: Permission,
) -> Result<OperationResultDto> {
    delete_with(
        core,
        context,
        params,
        method,
        permission,
        #[cfg(test)]
        false,
    )
    .await
}

async fn delete_with(
    core: &Core,
    context: &RequestContext,
    params: FilesDeleteParams,
    method: &'static str,
    permission: Permission,
    #[cfg(test)] no_recycle_bin: bool,
) -> Result<OperationResultDto> {
    if params.targets.is_empty() {
        return Err(invalid("At least one target is needed"));
    }
    if params.targets.len() > MAX_ITEMS {
        return Err(too_large("At most 1000 entries per operation"));
    }
    let mut root: Option<StorageRoot> = None;
    let mut decision = Decision::Allow;
    let mut steps = Vec::with_capacity(params.targets.len());
    let mut paths = Vec::with_capacity(params.targets.len());
    for target in params.targets {
        let (target_root, rel_path, path, target_decision) =
            locate(core, context, target, method, permission).await?;
        decision = decision.strictest(target_decision);
        if root
            .as_ref()
            .is_some_and(|known| known.root_id != target_root.root_id)
        {
            return Err(invalid("All entries must lie in the same storage root"));
        }
        ensure_safe(&path)?;
        entry_kind(root_path(&target_root).await?, rel_path.clone()).await?;
        paths.push(rel_path);
        steps.push(PlannedStep::new(OperationAction::Recycle).source(path.as_str()));
        root = Some(target_root);
    }
    let root = root.ok_or_else(|| invalid("At least one target is needed"))?;
    let root_path = root_path(&root).await?;
    let summary = format!(
        "Delete {} {}",
        paths.len(),
        if paths.len() == 1 { "entry" } else { "entries" }
    );
    let mut plan = OperationPlan::new(OperationKind::Delete, summary, json!({ "targets": paths }))
        .root(root.root_id)
        .affected_count(paths.len());
    for step in steps {
        plan = plan.step(step);
    }
    let action = {
        #[cfg(test)]
        {
            let mut action = FileAction::new(
                root_path,
                vec![Payload::None; plan.steps.len()],
                core.snapshots.clone(),
                false,
            );
            action.no_recycle_bin = no_recycle_bin;
            action
        }
        #[cfg(not(test))]
        {
            FileAction::new(
                root_path,
                vec![Payload::None; plan.steps.len()],
                core.snapshots.clone(),
                false,
            )
        }
    };
    run(
        core,
        context,
        &root,
        plan,
        &action,
        params.dry_run,
        decision,
        None,
    )
    .await
}

/// Returns the current absolute path of a storage root.
async fn root_path(root: &StorageRoot) -> Result<NormalizedPath> {
    let root = root.clone();
    blocking(move || roots::current_path(&root)).await
}

/// Finds a target and returns its root, relative path, absolute path and permission decision.
async fn locate(
    core: &Core,
    context: &RequestContext,
    target: PathRef,
    method: &'static str,
    permission: Permission,
) -> Result<(StorageRoot, String, NormalizedPath, Decision)> {
    let (root, rel_path, decision) =
        files::locate_write(core, context, target, method, permission).await?;
    let rel_path = rel_path.trim_matches('\\').to_owned();
    if rel_path.is_empty() {
        return Err(invalid(
            "The storage root itself cannot be created, moved or deleted",
        ));
    }
    let (root_for_path, rel_for_path) = (root.clone(), rel_path.clone());
    let path = blocking(move || {
        let current = roots::current_path(&root_for_path)?;
        NormalizedPath::join_relative(&current, &rel_for_path)
            .map_err(|error| fs_error(error.into()))
    })
    .await?;
    Ok((root, rel_path, path, decision))
}

/// Whether `path` is `folder` itself or lies below it; both are relative to the same root.
fn is_same_or_below(path: &str, folder: &str) -> bool {
    let path = PathKey::of(path.trim_matches('\\'));
    let folder = PathKey::of(folder.trim_matches('\\'));
    let (path, folder) = (path.as_str(), folder.as_str());
    path == folder
        || path
            .strip_prefix(folder)
            .is_some_and(|rest| rest.starts_with('\\'))
}

/// Counts the entries of a tree and returns how many of `budget` are left.
///
/// # Errors
/// `TOO_LARGE` as soon as the tree has more entries than `budget`.
async fn count_entries(
    root_path: NormalizedPath,
    relative: String,
    budget: usize,
) -> Result<usize> {
    blocking(move || {
        let root = RootHandle::open(&root_path).map_err(fs_error)?;
        let scoped = root.scope(&relative, Links::Deny).map_err(fs_error)?;
        let mut left = budget;
        count_tree(&root, &scoped, &mut left)?;
        Ok(left)
    })
    .await
}

/// Counts entries until `remaining` reaches zero; used for the approval risk class.
async fn count_tree_up_to(
    root_path: NormalizedPath,
    relative: String,
    remaining: &mut usize,
) -> Result<()> {
    let mut left = *remaining;
    blocking(move || {
        let root = RootHandle::open(&root_path).map_err(fs_error)?;
        let scoped = root.scope(&relative, Links::Deny).map_err(fs_error)?;
        count_tree_up_to_inner(&root, &scoped, &mut left)?;
        Ok(left)
    })
    .await
    .map(|left| *remaining = left)
}

fn count_tree_up_to_inner(root: &RootHandle, entry: &ScopedPath, left: &mut usize) -> Result<()> {
    if *left == 0 {
        return Ok(());
    }
    *left -= 1;
    if stat(entry).map_err(fs_error)?.kind != EntryKind::Dir {
        return Ok(());
    }
    for child in read_dir(entry).map_err(fs_error)? {
        let child = child.map_err(fs_error)?;
        if *left == 0 {
            return Ok(());
        }
        if child.kind == EntryKind::Dir {
            let scoped = root.child(entry, &child.name).map_err(fs_error)?;
            count_tree_up_to_inner(root, &scoped, left)?;
        } else {
            *left -= 1;
        }
    }
    Ok(())
}

fn count_tree(root: &RootHandle, entry: &ScopedPath, left: &mut usize) -> Result<()> {
    if *left == 0 {
        return Err(too_large("At most 1000 entries per operation"));
    }
    *left -= 1;
    if stat(entry).map_err(fs_error)?.kind != EntryKind::Dir {
        return Ok(());
    }
    for child in read_dir(entry).map_err(fs_error)? {
        let child = child.map_err(fs_error)?;
        if child.kind == EntryKind::Dir {
            let scoped = root.child(entry, &child.name).map_err(fs_error)?;
            count_tree(root, &scoped, left)?;
        } else {
            if *left == 0 {
                return Err(too_large("At most 1000 entries per operation"));
            }
            *left -= 1;
        }
    }
    Ok(())
}

/// Finds a destination folder; unlike [`locate`], the top level of the root is allowed.
async fn locate_dir(
    core: &Core,
    context: &RequestContext,
    target: PathRef,
    method: &'static str,
    permission: Permission,
) -> Result<(StorageRoot, String, Decision)> {
    let (root, rel_path, decision) =
        files::locate_write(core, context, target, method, permission).await?;
    Ok((root, rel_path.trim_matches('\\').to_owned(), decision))
}

/// Splits a path relative to the root into its folder and its name.
fn split_relative(relative: &str) -> Result<(&str, &str)> {
    let relative = relative.trim_matches('\\');
    if relative.is_empty() {
        return Err(invalid("The storage root itself has no name"));
    }
    Ok(relative
        .rsplit_once('\\')
        .map_or(("", relative), |(folder, name)| (folder, name)))
}

/// Joins a folder relative to the root and a name.
fn join_relative(folder: &str, name: &str) -> String {
    if folder.is_empty() {
        name.to_owned()
    } else {
        format!("{folder}\\{name}")
    }
}

fn absolute(root_path: &NormalizedPath, relative: &str) -> Result<NormalizedPath> {
    NormalizedPath::join_relative(root_path, relative).map_err(|error| fs_error(error.into()))
}

/// Checks that the protection list does not cover a write target (SECURITY.md 3).
fn ensure_safe(path: &NormalizedPath) -> Result<()> {
    if nexus_filesystem::is_protected_path(path.as_str()) {
        return Err(sensitive_target());
    }
    Ok(())
}

fn sensitive_target() -> NexusError {
    NexusError::new(
        ErrorCode::SensitiveFile,
        "The protection list does not allow changing this file",
    )
    .with_details(json!({ "reason": "sensitive_file" }))
}

/// Refuses agent operations on a file, or on a folder with a file, that is a second name (hard
/// link) of a protected file (SEC-25).
///
/// Copying and editing create a new file with only the harmless name, which the agent could read
/// afterwards. Files that carry a protected name themselves keep it in a copied folder and stay
/// protected there.
async fn ensure_no_protected_alias(root_path: NormalizedPath, relative: String) -> Result<()> {
    fn check(root: &RootHandle, entry: &ScopedPath) -> Result<()> {
        if stat(entry).map_err(fs_error)?.kind == EntryKind::Dir {
            for child in read_dir(entry).map_err(fs_error)? {
                let child = child.map_err(fs_error)?;
                if matches!(child.kind, EntryKind::Dir | EntryKind::File) {
                    check(root, &root.child(entry, &child.name).map_err(fs_error)?)?;
                }
            }
            return Ok(());
        }
        if !nexus_filesystem::is_protected_path(entry.path().as_str())
            && nexus_filesystem::is_protected(entry).map_err(fs_error)?
        {
            return Err(sensitive_target());
        }
        Ok(())
    }
    blocking(move || {
        let root = RootHandle::open(&root_path).map_err(fs_error)?;
        let scoped = root.scope(&relative, Links::Deny).map_err(fs_error)?;
        check(&root, &scoped)
    })
    .await
}

/// Parses a `blake3:<hex>` hash into its 32 bytes.
fn parse_hash(text: &str) -> Result<Vec<u8>> {
    let hex = text.strip_prefix("blake3:").unwrap_or(text);
    if hex.len() != 64 {
        return Err(invalid("The hash must be 32 bytes in hexadecimal form"));
    }
    let mut bytes = Vec::with_capacity(32);
    for pair in hex.as_bytes().chunks(2) {
        let high = hex_value(pair[0]).ok_or_else(|| invalid("The hash is not hexadecimal"))?;
        let low = hex_value(pair[1]).ok_or_else(|| invalid("The hash is not hexadecimal"))?;
        bytes.push(high << 4 | low);
    }
    Ok(bytes)
}

fn hex_value(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

/// Replaces every `old_text` exactly once, in the order of the edits.
fn apply_edits(text: &str, edits: &[TextEdit]) -> Result<String> {
    let mut result = text.to_owned();
    for edit in edits {
        if edit.old_text.is_empty() {
            return Err(invalid("old_text must not be empty"));
        }
        let mut matches = result.match_indices(&edit.old_text);
        let Some((position, _)) = matches.next() else {
            return Err(invalid("old_text does not occur in the file"));
        };
        if matches.next().is_some() {
            return Err(invalid("old_text occurs more than once in the file"));
        }
        result.replace_range(
            position..position.saturating_add(edit.old_text.len()),
            &edit.new_text,
        );
    }
    Ok(result)
}

/// Builds `name (2).ext` (or `name (n)` for a folder).
fn numbered_name(name: &str, number: u32, is_dir: bool) -> String {
    if !is_dir
        && let Some(dot) = name.rfind('.')
        && dot > 0
    {
        return format!("{} ({number}){}", &name[..dot], &name[dot..]);
    }
    format!("{name} ({number})")
}

/// Chooses the target name, applying the conflict policy before anything changes.
async fn destination(
    root_path: NormalizedPath,
    folder: String,
    name: String,
    is_dir: bool,
    policy: ConflictPolicy,
    used: Vec<String>,
) -> Result<String> {
    blocking(move || choose_name(&root_path, &folder, &name, is_dir, policy, &used)).await
}

fn choose_name(
    root_path: &NormalizedPath,
    folder: &str,
    name: &str,
    is_dir: bool,
    policy: ConflictPolicy,
    used: &[String],
) -> Result<String> {
    let root = RootHandle::open(root_path).map_err(fs_error)?;
    let parent = root.scope(folder, Links::Deny).map_err(fs_error)?;
    let existing = |candidate: &str| -> Result<Option<EntryKind>> {
        if used
            .iter()
            .any(|other| PathKey::of(other) == PathKey::of(candidate))
        {
            return Ok(Some(EntryKind::File));
        }
        match root.child(&parent, candidate) {
            Ok(scoped) => Ok(Some(stat(&scoped).map_err(fs_error)?.kind)),
            Err(FsError::NotFound) => Ok(None),
            Err(error) => Err(fs_error(error)),
        }
    };
    let Some(kind) = existing(name)? else {
        return Ok(name.to_owned());
    };
    match policy {
        ConflictPolicy::Fail => Err(NexusError::new(
            ErrorCode::AlreadyExists,
            "The target already exists",
        )),
        ConflictPolicy::Rename => {
            for number in 2..=MAX_RENAMES {
                let candidate = numbered_name(name, number, is_dir);
                if existing(&candidate)?.is_none() {
                    return Ok(candidate);
                }
            }
            Err(NexusError::new(
                ErrorCode::AlreadyExists,
                "No free name was found",
            ))
        }
        ConflictPolicy::Replace => {
            // A snapshot makes a file-over-file replacement safe. Folders and links are refused.
            if is_dir || kind != EntryKind::File {
                Err(not_supported(
                    "Only a file can replace another file; a folder is not supported",
                ))
            } else {
                Ok(name.to_owned())
            }
        }
    }
}

async fn entry_kind(root_path: NormalizedPath, relative: String) -> Result<EntryKind> {
    blocking(move || {
        let root = RootHandle::open(&root_path).map_err(fs_error)?;
        let scoped = root.scope(&relative, Links::Deny).map_err(fs_error)?;
        Ok(stat(&scoped).map_err(fs_error)?.kind)
    })
    .await
}

/// Reads a text file of at most 8 MiB through its handle and returns its content and hash.
async fn read_text(root_path: NormalizedPath, relative: String) -> Result<(String, Vec<u8>)> {
    blocking(move || {
        let root = RootHandle::open(&root_path).map_err(fs_error)?;
        let scoped = root.scope(&relative, Links::Deny).map_err(fs_error)?;
        let metadata = stat(&scoped).map_err(fs_error)?;
        if metadata.kind != EntryKind::File {
            return Err(invalid("The target is not a file"));
        }
        if metadata.size.is_some_and(|size| size > MAX_CONTENT as u64) {
            return Err(too_large("At most 8 MiB can be edited"));
        }
        let part = read_range(&scoped, 0, MAX_CONTENT).map_err(fs_error)?;
        if part.truncated {
            return Err(too_large("At most 8 MiB can be edited"));
        }
        let hash = hash_bytes(&part.bytes).as_bytes().to_vec();
        let content =
            String::from_utf8(part.bytes).map_err(|_| binary_content("The file is not UTF-8"))?;
        if content.contains('\0') {
            return Err(binary_content("The file is not a text file"));
        }
        Ok((content, hash))
    })
    .await
}

fn policy_name(policy: ConflictPolicy) -> &'static str {
    match policy {
        ConflictPolicy::Fail => "fail",
        ConflictPolicy::Rename => "rename",
        ConflictPolicy::Replace => "replace",
    }
}

fn invalid(message: &str) -> NexusError {
    NexusError::new(ErrorCode::InvalidArgument, message)
}

fn too_large(message: &str) -> NexusError {
    NexusError::new(ErrorCode::TooLarge, message)
}

fn binary_content(message: &str) -> NexusError {
    NexusError::new(ErrorCode::BinaryContent, message)
}

fn not_supported(message: &str) -> NexusError {
    NexusError::new(ErrorCode::NotSupported, message)
}

pub(crate) fn operation_error(error: OperationError) -> NexusError {
    match error {
        OperationError::PermissionDenied => NexusError::new(
            ErrorCode::PermissionDenied,
            "Only the user may change files",
        ),
        OperationError::TooLarge => {
            NexusError::new(ErrorCode::TooLarge, "The operation has too many steps")
        }
        OperationError::Busy | OperationError::Conflict => {
            let code = error.code();
            code_error(&code, &error.to_string())
        }
        OperationError::Storage(source) => fs_error(source),
        OperationError::Database(_) | OperationError::Injected => {
            NexusError::new(ErrorCode::Internal, "The operation could not be completed")
        }
        OperationError::Protocol(source) => source,
        OperationError::Action { code, message } => code_error(&code, &message),
    }
}

pub(crate) fn code_error(code: &str, message: &str) -> NexusError {
    let message = if message.is_empty() { code } else { message };
    match code {
        "ALREADY_EXISTS" => NexusError::new(ErrorCode::AlreadyExists, message),
        "CONFLICT" => NexusError::new(ErrorCode::Conflict, message),
        "NOT_FOUND" => NexusError::new(ErrorCode::NotFound, message),
        "LOCKED" | "BUSY" => NexusError::new(ErrorCode::Locked, message),
        "PERMISSION_DENIED" => NexusError::new(ErrorCode::PermissionDenied, message),
        "TOO_LARGE" => NexusError::new(ErrorCode::TooLarge, message),
        "PATH_INVALID" => NexusError::new(ErrorCode::PathInvalid, message),
        "PATH_OUTSIDE_ROOT" => NexusError::new(ErrorCode::PathOutsideRoot, message),
        "REPARSE_POINT_DENIED" => NexusError::new(ErrorCode::ReparsePointDenied, message),
        "NOT_SUPPORTED" => NexusError::new(ErrorCode::NotSupported, message)
            .with_details(json!({ "reason": "no_recycle_bin" })),
        "CROSS_VOLUME" => NexusError::new(ErrorCode::InvalidArgument, message)
            .with_details(json!({ "reason": "cross_volume" })),
        "DISK_FULL" => NexusError::new(ErrorCode::IoError, message)
            .with_details(json!({ "reason": "disk_full" })),
        "INVALID_ARGUMENT" => NexusError::new(ErrorCode::InvalidArgument, message),
        "IO_ERROR" => NexusError::new(ErrorCode::IoError, message),
        _ => NexusError::new(ErrorCode::Internal, message),
    }
}

fn status_dto(status: OperationStatus) -> OperationStatusDto {
    match status {
        OperationStatus::Previewed => OperationStatusDto::Previewed,
        OperationStatus::PendingApproval => OperationStatusDto::PendingApproval,
        OperationStatus::Approved => OperationStatusDto::Approved,
        OperationStatus::Running => OperationStatusDto::Running,
        OperationStatus::Succeeded => OperationStatusDto::Succeeded,
        OperationStatus::Failed => OperationStatusDto::Failed,
        OperationStatus::PartiallyFailed => OperationStatusDto::PartiallyFailed,
        OperationStatus::Rejected => OperationStatusDto::Rejected,
        OperationStatus::Expired => OperationStatusDto::Expired,
        OperationStatus::Undone => OperationStatusDto::Undone,
    }
}

pub(crate) fn action_dto(action: OperationAction) -> OperationActionDto {
    match action {
        OperationAction::Mkdir => OperationActionDto::Mkdir,
        OperationAction::Create => OperationActionDto::Create,
        OperationAction::Write => OperationActionDto::Write,
        OperationAction::Rename => OperationActionDto::Rename,
        OperationAction::Move => OperationActionDto::Move,
        OperationAction::Copy => OperationActionDto::Copy,
        OperationAction::Recycle => OperationActionDto::Recycle,
    }
}

pub(crate) fn item_status_dto(status: ItemStatus) -> OperationItemStatusDto {
    match status {
        ItemStatus::Pending => OperationItemStatusDto::Pending,
        ItemStatus::Done => OperationItemStatusDto::Done,
        ItemStatus::Failed => OperationItemStatusDto::Failed,
        ItemStatus::RolledBack => OperationItemStatusDto::RolledBack,
        ItemStatus::Skipped => OperationItemStatusDto::Skipped,
    }
}

pub(crate) fn result_dto(result: crate::ops::OperationResult) -> OperationResultDto {
    OperationResultDto {
        op_id: result.op_id,
        status: status_dto(result.status),
        summary: result.summary,
        items: result
            .items
            .into_iter()
            .map(|item| OperationItemDto {
                seq: item.seq,
                action: action_dto(item.action),
                status: item_status_dto(item.status),
                error_code: item.error_code,
            })
            .collect(),
        approval_id: result.approval_id,
        approval_required: result.approval_required,
        error_code: result.error_code,
    }
}

/// Runs a plan as a dry run, through the pipeline, or into the approval workflow (S6-05).
#[allow(clippy::too_many_arguments)]
async fn run(
    core: &Core,
    context: &RequestContext,
    root: &StorageRoot,
    plan: OperationPlan,
    action: &FileAction,
    dry_run: bool,
    decision: Decision,
    reason: Option<&str>,
) -> Result<OperationResultDto> {
    let is_agent = !context.principal.is_user();
    let approval_required = is_agent && decision == Decision::ApprovalRequired;
    if dry_run {
        let result = core
            .operations
            .preview_authorized(
                &core.db,
                context,
                &plan,
                is_agent.then_some(approval_required),
            )
            .await
            .map_err(operation_error)?;
        return Ok(result_dto(result));
    }
    if approval_required {
        let result = crate::approvals::request_approval(core, context, &plan, action, reason)
            .await
            .map_err(operation_error)?;
        return Ok(result_dto(result));
    }
    let result = core
        .operations
        .execute_authorized(&core.db, context, &plan, action, &core.execute_options())
        .await
        .map_err(operation_error)?;
    update_index(core, root, &plan, &result).await;
    // A method with a single step reports its failure as the protocol error of that step. A
    // partially failed multi-step operation keeps the result so that the caller sees every item.
    if result.status == OperationStatus::Failed
        && let Some(item) = result
            .items
            .iter()
            .find(|item| item.status == ItemStatus::Failed)
        && let Some(code) = &item.error_code
    {
        return Err(code_error(code, "The operation failed"));
    }
    Ok(result_dto(result))
}

/// Sends the changed paths of a finished operation to the index straight away (D-137).
pub(crate) async fn update_index(
    core: &Core,
    root: &StorageRoot,
    plan: &OperationPlan,
    result: &crate::ops::OperationResult,
) {
    tracing::Instrument::instrument(
        update_index_inner(core, root, plan, result),
        tracing::info_span!("index.update"),
    )
    .await;
}

async fn update_index_inner(
    core: &Core,
    root: &StorageRoot,
    plan: &OperationPlan,
    result: &crate::ops::OperationResult,
) {
    let Ok(current_root) = root_path(root).await else {
        return;
    };
    let mut events = Vec::new();
    let mut copied_folders = Vec::new();
    for (step, item) in plan.steps.iter().zip(&result.items) {
        if item.status != ItemStatus::Done {
            continue;
        }
        let path = |value: Option<&String>| -> Option<String> {
            let absolute = NormalizedPath::parse(value?).ok()?;
            absolute.relative_to(&current_root).map(str::to_owned)
        };
        match step.action {
            OperationAction::Mkdir | OperationAction::Create | OperationAction::Copy => {
                if let Some(path) = path(step.dst_path.as_ref()) {
                    if step.action == OperationAction::Copy {
                        copied_folders.push(path.clone());
                    }
                    events.push(FsEvent::Created(path));
                }
            }
            OperationAction::Write => {
                if let Some(path) = path(step.dst_path.as_ref()) {
                    events.push(FsEvent::Modified(path));
                }
            }
            OperationAction::Rename | OperationAction::Move => {
                if let (Some(from), Some(to)) =
                    (path(step.src_path.as_ref()), path(step.dst_path.as_ref()))
                {
                    events.push(FsEvent::Renamed { from, to });
                }
            }
            OperationAction::Recycle => {
                if let Some(path) = path(step.src_path.as_ref()) {
                    events.push(FsEvent::Removed(path));
                }
            }
        }
    }
    if !events.is_empty() {
        core.index.apply_change(root, &events).await;
    }
    // The parent comparison adds a copied folder only. Read the copy once so its whole content is
    // visible immediately, without waiting for the watcher (S5-10).
    for folder in copied_folders {
        if matches!(
            entry_kind(current_root.clone(), folder.clone()).await,
            Ok(EntryKind::Dir)
        ) {
            core.index.reconcile_subtree(root, &folder).await;
        }
    }
}

/// Content that the action writes for one step.
#[derive(Debug, Clone, Default)]
pub(crate) enum Payload {
    /// The step needs no content.
    #[default]
    None,
    /// New content for a create or write step.
    Bytes(Vec<u8>),
    /// Restore the content of a snapshot (undo of a write).
    Snapshot {
        /// Base folder of the snapshot store.
        base: NormalizedPath,
        /// Path relative to the base folder.
        relative: String,
        /// Hash the restored content must have.
        hash: Vec<u8>,
    },
}

impl Payload {
    fn bytes(&self) -> &[u8] {
        match self {
            Self::None => &[],
            Self::Bytes(bytes) => bytes,
            Self::Snapshot { .. } => &[],
        }
    }
}

/// The file system side of the pipeline for one operation.
pub(crate) struct FileAction {
    root_path: NormalizedPath,
    payloads: Vec<Payload>,
    snapshots: SnapshotStore,
    confirm_no_snapshot: bool,
    /// Test hook: pretend the volume has no recycle bin (the shell cannot remove one in a test).
    #[cfg(test)]
    no_recycle_bin: bool,
}

impl FileAction {
    pub(crate) fn new(
        root_path: NormalizedPath,
        payloads: Vec<Payload>,
        snapshots: SnapshotStore,
        confirm_no_snapshot: bool,
    ) -> Self {
        Self {
            root_path,
            payloads,
            snapshots,
            confirm_no_snapshot,
            #[cfg(test)]
            no_recycle_bin: false,
        }
    }
}

fn join_error(error: tokio::task::JoinError) -> OperationError {
    OperationError::action("INTERNAL", format!("a blocking task failed: {error}"))
}

fn storage(error: FsError) -> OperationError {
    if matches!(error, FsError::Injected) {
        return OperationError::Injected;
    }
    OperationError::Storage(error)
}

fn relative_of(
    root_path: &NormalizedPath,
    absolute: &str,
) -> std::result::Result<String, OperationError> {
    let absolute = NormalizedPath::parse(absolute).map_err(|error| storage(error.into()))?;
    absolute
        .relative_to(root_path)
        .filter(|relative| !relative.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| {
            OperationError::action(
                "INVALID_ARGUMENT",
                "The path lies outside of the storage root",
            )
        })
}

fn step_path(step: &PlannedStep) -> std::result::Result<&str, OperationError> {
    match step.action {
        OperationAction::Mkdir | OperationAction::Create | OperationAction::Write => {
            step.dst_path.as_deref().or(step.src_path.as_deref())
        }
        _ => step.src_path.as_deref(),
    }
    .ok_or_else(|| OperationError::action("INVALID_ARGUMENT", "The step has no path"))
}

/// Splits a relative path inside a step; the error is an operation error.
fn split_step(relative: &str) -> std::result::Result<(&str, &str), OperationError> {
    let relative = relative.trim_matches('\\');
    if relative.is_empty() {
        return Err(OperationError::action(
            "INVALID_ARGUMENT",
            "The path has no name",
        ));
    }
    Ok(relative
        .rsplit_once('\\')
        .map_or(("", relative), |(folder, name)| (folder, name)))
}

fn state_of(
    root: &RootHandle,
    relative: &str,
    with_hash: bool,
) -> std::result::Result<StepState, OperationError> {
    let scoped = root.scope(relative, Links::Deny).map_err(storage)?;
    let metadata = stat(&scoped).map_err(storage)?;
    let hash = if with_hash {
        Some(hash_file(&scoped).map_err(storage)?.as_bytes().to_vec())
    } else {
        None
    };
    Ok(StepState {
        hash,
        size: metadata.size.and_then(|size| i64::try_from(size).ok()),
        mtime: Some(metadata.modified_at),
        kind: Some(metadata.kind),
    })
}

fn execute_step(
    root_path: &NormalizedPath,
    step: &PlannedStep,
    payload: &Payload,
    #[cfg(feature = "fault-injection")] write_crash: bool,
    #[cfg(test)] no_recycle_bin: bool,
) -> std::result::Result<StepState, OperationError> {
    let root = RootHandle::open(root_path).map_err(storage)?;
    match step.action {
        OperationAction::Mkdir => {
            let relative = relative_of(root_path, step_path(step)?)?;
            let (folder, name) = split_step(&relative)?;
            let parent = root.scope(folder, Links::Deny).map_err(storage)?;
            create_dir(&parent, name).map_err(storage)?;
            state_of(&root, &relative, false)
        }
        OperationAction::Create | OperationAction::Write => {
            let relative = relative_of(root_path, step_path(step)?)?;
            let (folder, name) = split_step(&relative)?;
            let parent = root.scope(folder, Links::Deny).map_err(storage)?;
            let outcome = match payload {
                Payload::Snapshot {
                    base,
                    relative,
                    hash,
                } => {
                    restore_snapshot_atomic(base, relative, &parent, name, hash).map_err(storage)?
                }
                other => {
                    #[cfg(feature = "fault-injection")]
                    {
                        if write_crash {
                            nexus_filesystem::write_atomic_with_crash(&parent, name, other.bytes())
                                .map_err(storage)?
                        } else {
                            write_atomic(&parent, name, other.bytes()).map_err(storage)?
                        }
                    }
                    #[cfg(not(feature = "fault-injection"))]
                    {
                        write_atomic(&parent, name, other.bytes()).map_err(storage)?
                    }
                }
            };
            let scoped = root.scope(&relative, Links::Deny).map_err(storage)?;
            let metadata = stat(&scoped).map_err(storage)?;
            Ok(StepState {
                hash: Some(outcome.hash.as_bytes().to_vec()),
                size: Some(i64::try_from(outcome.size).unwrap_or(i64::MAX)),
                mtime: Some(metadata.modified_at),
                kind: Some(metadata.kind),
            })
        }
        OperationAction::Rename => {
            let source = relative_of(root_path, step_path(step)?)?;
            let destination = relative_of(
                root_path,
                step.dst_path.as_deref().ok_or_else(|| {
                    OperationError::action("INVALID_ARGUMENT", "The step has no target")
                })?,
            )?;
            let (folder, name) = split_step(&source)?;
            let (_, new_name) = split_step(&destination)?;
            let parent = root.scope(folder, Links::Deny).map_err(storage)?;
            let entry = root.child(&parent, name).map_err(storage)?;
            rename(&parent, &entry, new_name).map_err(storage)?;
            state_of(&root, &destination, false)
        }
        OperationAction::Move => {
            let source = relative_of(root_path, step_path(step)?)?;
            let destination = relative_of(
                root_path,
                step.dst_path.as_deref().ok_or_else(|| {
                    OperationError::action("INVALID_ARGUMENT", "The step has no target")
                })?,
            )?;
            let (from_folder, from_name) = split_step(&source)?;
            let (to_folder, to_name) = split_step(&destination)?;
            let from_parent = root.scope(from_folder, Links::Deny).map_err(storage)?;
            let entry = root.child(&from_parent, from_name).map_err(storage)?;
            let to_parent = root.scope(to_folder, Links::Deny).map_err(storage)?;
            move_entry_with(&from_parent, &entry, &to_parent, to_name, step.replace)
                .map_err(storage)?;
            state_of(&root, &destination, false)
        }
        OperationAction::Copy => {
            let source = relative_of(root_path, step_path(step)?)?;
            let destination = relative_of(
                root_path,
                step.dst_path.as_deref().ok_or_else(|| {
                    OperationError::action("INVALID_ARGUMENT", "The step has no target")
                })?,
            )?;
            let (to_folder, to_name) = split_step(&destination)?;
            let source = root.scope(&source, Links::Deny).map_err(storage)?;
            let to_parent = root.scope(to_folder, Links::Deny).map_err(storage)?;
            copy_with(&root, &source, &to_parent, to_name, MAX_ITEMS, step.replace)
                .map_err(storage)?;
            state_of(&root, &destination, false)
        }
        OperationAction::Recycle => {
            #[cfg(test)]
            if no_recycle_bin {
                return Err(storage(FsError::NoRecycleBin));
            }
            let relative = relative_of(root_path, step_path(step)?)?;
            let scoped = root.scope(&relative, Links::Deny).map_err(storage)?;
            recycle(&scoped).map_err(storage)?;
            Ok(StepState::default())
        }
    }
}

impl StepAction for FileAction {
    fn pre<'a>(&'a self, step: &'a PlannedStep) -> StepFuture<'a, StepState> {
        let root_path = self.root_path.clone();
        let step = step.clone();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || pre_step_with_hash(&root_path, &step, false))
                .await
                .map_err(join_error)?
        })
    }

    fn pre_for_approval<'a>(&'a self, step: &'a PlannedStep) -> StepFuture<'a, StepState> {
        let root_path = self.root_path.clone();
        let step = step.clone();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || pre_step_with_hash(&root_path, &step, true))
                .await
                .map_err(join_error)?
        })
    }

    fn observe<'a>(&'a self, step: &'a PlannedStep) -> StepFuture<'a, Option<StepState>> {
        let root_path = self.root_path.clone();
        let step = step.clone();
        Box::pin(async move {
            tokio::task::spawn_blocking(move || observe_step(&root_path, &step))
                .await
                .map_err(join_error)?
        })
    }

    fn payload(&self, seq: i64) -> StepPayload {
        match self
            .payloads
            .get(usize::try_from(seq).unwrap_or(usize::MAX))
        {
            Some(Payload::Bytes(bytes)) => StepPayload::Bytes(bytes.clone()),
            Some(Payload::Snapshot { relative, hash, .. }) => StepPayload::Snapshot {
                relative: relative.clone(),
                hash: hash.clone(),
            },
            Some(Payload::None) | None => StepPayload::None,
        }
    }

    fn snapshot<'a>(&'a self, call: SnapshotCall<'a>) -> StepFuture<'a, Option<String>> {
        if !call.step.snapshot {
            return Box::pin(async { Ok(None) });
        }
        let root_path = self.root_path.clone();
        let step = call.step.clone();
        let snapshots = self.snapshots.clone();
        let db = call.db.clone();
        let confirm = self.confirm_no_snapshot;
        let op_id = call.op_id;
        let seq = call.seq;
        Box::pin(async move {
            // Only a file that exists right now gets a snapshot. A free target name (create,
            // copy or move without a conflict) needs none.
            let target = match step.action {
                OperationAction::Mkdir
                | OperationAction::Create
                | OperationAction::Write
                | OperationAction::Copy
                | OperationAction::Move => step.dst_path.clone(),
                OperationAction::Rename | OperationAction::Recycle => None,
            };
            let Some(target) = target else {
                return Ok(None);
            };
            let relative = relative_of(&root_path, &target)?;
            let exists = {
                let root_path = root_path.clone();
                let relative = relative.clone();
                tokio::task::spawn_blocking(move || -> std::result::Result<bool, OperationError> {
                    let root = RootHandle::open(&root_path).map_err(storage)?;
                    match root.scope(&relative, Links::Deny) {
                        Ok(scoped) => {
                            let metadata = stat(&scoped).map_err(storage)?;
                            if metadata.kind != EntryKind::File {
                                return Err(OperationError::action(
                                    "NOT_SUPPORTED",
                                    "Only a file can be replaced with a snapshot",
                                ));
                            }
                            Ok(true)
                        }
                        Err(FsError::NotFound) => Ok(false),
                        Err(error) => Err(storage(error)),
                    }
                })
                .await
                .map_err(join_error)??
            };
            if !exists {
                return Ok(None);
            }
            let info = snapshots
                .create_file(
                    &db,
                    SnapshotRequest {
                        op_id,
                        seq,
                        entry_uid: step.entry_uid.map(|id| id.to_string()),
                        original_path: target.clone(),
                        source_root: root_path,
                        source_relative: relative,
                    },
                    confirm,
                )
                .await?;
            Ok(info.map(|info| info.snapshot_id))
        })
    }

    fn execute<'a>(&'a self, call: StepCall<'a>) -> StepFuture<'a, StepState> {
        let root_path = self.root_path.clone();
        let step = call.step.clone();
        let payload = self
            .payloads
            .get(usize::try_from(call.seq).unwrap_or(usize::MAX))
            .cloned()
            .unwrap_or_default();
        #[cfg(test)]
        let no_recycle_bin = self.no_recycle_bin;
        #[cfg(feature = "fault-injection")]
        let write_crash = call.write_crash;
        Box::pin(async move {
            tokio::task::spawn_blocking(move || {
                execute_step(
                    &root_path,
                    &step,
                    &payload,
                    #[cfg(feature = "fault-injection")]
                    write_crash,
                    #[cfg(test)]
                    no_recycle_bin,
                )
            })
            .await
            .map_err(join_error)?
        })
    }
}

fn pre_step_with_hash(
    root_path: &NormalizedPath,
    step: &PlannedStep,
    force_hash: bool,
) -> std::result::Result<StepState, OperationError> {
    let root = RootHandle::open(root_path).map_err(storage)?;
    let relative = relative_of(root_path, step_path(step)?)?;
    match step.action {
        OperationAction::Mkdir | OperationAction::Create => {
            let (folder, name) = split_step(&relative)?;
            let parent = root.scope(folder, Links::Deny).map_err(storage)?;
            match root.child(&parent, name) {
                Ok(entry) => {
                    if !step.replace {
                        return Err(OperationError::action(
                            "ALREADY_EXISTS",
                            "The target exists",
                        ));
                    }
                    let metadata = stat(&entry).map_err(storage)?;
                    if metadata.kind != EntryKind::File {
                        return Err(OperationError::action(
                            "NOT_SUPPORTED",
                            "Only a file can replace another file",
                        ));
                    }
                    state_of(&root, &relative, true)
                }
                Err(FsError::NotFound) => Ok(StepState::default()),
                Err(error) => Err(storage(error)),
            }
        }
        OperationAction::Write => {
            let scoped = root.scope(&relative, Links::Deny).map_err(storage)?;
            let metadata = stat(&scoped).map_err(storage)?;
            if metadata.kind != EntryKind::File {
                return Err(OperationError::action(
                    "INVALID_ARGUMENT",
                    "The target is not a file",
                ));
            }
            state_of(&root, &relative, true)
        }
        OperationAction::Rename
        | OperationAction::Move
        | OperationAction::Copy
        | OperationAction::Recycle => {
            let scoped = root.scope(&relative, Links::Deny).map_err(storage)?;
            let metadata = stat(&scoped).map_err(storage)?;
            let with_hash = force_hash
                || step
                    .expected
                    .as_ref()
                    .and_then(|expected| expected.hash.as_ref())
                    .is_some();
            let hash = if with_hash && metadata.kind == EntryKind::File {
                Some(hash_file(&scoped).map_err(storage)?.as_bytes().to_vec())
            } else {
                None
            };
            Ok(StepState {
                hash,
                size: metadata.size.and_then(|size| i64::try_from(size).ok()),
                mtime: Some(metadata.modified_at),
                kind: Some(metadata.kind),
            })
        }
    }
}

fn observe_step(
    root_path: &NormalizedPath,
    step: &PlannedStep,
) -> std::result::Result<Option<StepState>, OperationError> {
    let root = RootHandle::open(root_path).map_err(storage)?;
    let relative = relative_of(root_path, step_path(step)?)?;
    let (folder, name) = split_step(&relative)?;
    let parent = match root.scope(folder, Links::Deny) {
        Ok(parent) => parent,
        Err(FsError::NotFound) => return Ok(None),
        Err(error) => return Err(storage(error)),
    };
    let entry = match root.child(&parent, name) {
        Ok(entry) => entry,
        Err(FsError::NotFound) => return Ok(None),
        Err(error) => return Err(storage(error)),
    };
    let metadata = stat(&entry).map_err(storage)?;
    let hash = if metadata.kind == EntryKind::File {
        Some(hash_file(&entry).map_err(storage)?.as_bytes().to_vec())
    } else {
        None
    };
    Ok(Some(StepState {
        hash,
        size: metadata.size.and_then(|size| i64::try_from(size).ok()),
        mtime: Some(metadata.modified_at),
        kind: Some(metadata.kind),
    }))
}

/// Test seam: run `files.delete` as if the volume had no recycle bin.
#[cfg(test)]
async fn delete_without_recycle_bin(
    core: &Core,
    context: &RequestContext,
    params: FilesDeleteParams,
) -> Result<OperationResultDto> {
    delete_with(
        core,
        context,
        params,
        "files.delete",
        Permission::Delete,
        true,
    )
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hash_is_parsed_with_and_without_prefix() {
        let hex = "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262";
        assert_eq!(
            parse_hash(hex).unwrap(),
            hash_bytes(b"").as_bytes().to_vec()
        );
        assert_eq!(
            parse_hash(&format!("blake3:{hex}")).unwrap(),
            hash_bytes(b"").as_bytes().to_vec()
        );
        for broken in ["", "blake3:", "zz", &hex[..62]] {
            assert!(parse_hash(broken).is_err(), "{broken:?}");
        }
    }

    #[test]
    fn numbered_names_keep_the_extension() {
        assert_eq!(numbered_name("report.txt", 2, false), "report (2).txt");
        assert_eq!(numbered_name("report", 2, false), "report (2)");
        assert_eq!(numbered_name("a.tar.gz", 3, false), "a.tar (3).gz");
        assert_eq!(numbered_name(".env", 2, false), ".env (2)");
        assert_eq!(numbered_name("folder", 2, true), "folder (2)");
    }

    #[test]
    fn the_protection_list_covers_secret_files() {
        for path in [
            r"C:\root\.env",
            r"C:\root\.env.local",
            r"C:\root\server.pem",
            r"C:\root\private.key",
            r"C:\root\id_rsa",
            r"C:\root\id_ed25519.pub",
            r"C:\root\credentials.json",
            r"C:\root\.git\config",
        ] {
            let path = NormalizedPath::parse(path).unwrap();
            assert!(ensure_safe(&path).is_err(), "{path}");
        }
        for path in [r"C:\root\notes.txt", r"C:\root\report.md"] {
            let path = NormalizedPath::parse(path).unwrap();
            assert!(ensure_safe(&path).is_ok(), "{path}");
        }
    }

    #[tokio::test]
    async fn deleting_without_a_recycle_bin_keeps_the_file() {
        use nexus_protocol::{Request, Response, RootsAddParams, SessionId};

        use crate::{ClientInfo, CoreConfig, Principal};

        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("root");
        std::fs::create_dir(&folder).unwrap();
        let core = Core::start(
            CoreConfig::new("test", temp.path().join("data")),
            crate::memory_store(),
        )
        .await
        .unwrap();
        let context = RequestContext::new(
            Principal::UserDesktop,
            SessionId::new(),
            ClientInfo::new("write-test", "0.0.0"),
        );
        let response = core
            .handle(
                &context,
                Request::RootsAdd(RootsAddParams {
                    path: folder.to_str().unwrap().to_owned(),
                    display_name: None,
                }),
            )
            .await
            .unwrap();
        let Response::RootsAdd(root) = response else {
            panic!("wrong response: {response:?}");
        };
        let target = PathRef::Root {
            root_id: root.root_id,
            rel_path: "file.txt".to_owned(),
        };
        create(
            &core,
            &context,
            FilesCreateParams {
                reason: None,
                target: target.clone(),
                kind: CreateKind::File,
                content: Some("keep me".to_owned()),
                conflict: ConflictPolicy::Fail,
                confirm_no_snapshot: false,
                dry_run: false,
            },
            "files.create",
            Permission::Create,
        )
        .await
        .unwrap();

        let error = delete_without_recycle_bin(
            &core,
            &context,
            FilesDeleteParams {
                targets: vec![target],
                dry_run: false,
            },
        )
        .await
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::NotSupported);
        assert_eq!(
            error
                .details
                .as_ref()
                .and_then(|details| details["reason"].as_str()),
            Some("no_recycle_bin")
        );
        assert!(folder.join("file.txt").exists(), "the file must stay");

        core.shutdown().await;
        temp.close().unwrap();
    }

    #[test]
    fn edits_replace_each_old_text_exactly_once() {
        let text = "hello world, hello again";
        let error = apply_edits(
            text,
            &[TextEdit {
                old_text: "hello".to_owned(),
                new_text: "bye".to_owned(),
            }],
        )
        .unwrap_err();
        assert_eq!(error.code, ErrorCode::InvalidArgument);

        let edited = apply_edits(
            text,
            &[
                TextEdit {
                    old_text: "world".to_owned(),
                    new_text: "there".to_owned(),
                },
                TextEdit {
                    old_text: "again".to_owned(),
                    new_text: "now".to_owned(),
                },
            ],
        )
        .unwrap();
        assert_eq!(edited, "hello there, hello now");
    }
}
