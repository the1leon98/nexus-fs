//! Request dispatch from the protocol contract to core logic.
//!
//! [`dispatch`] is the single place that routes a [`Request`] to its implementation and the single
//! place that maps every method to its access rule (API.md 5). A method without an entry is denied
//! for everyone, and in particular for agents.

use nexus_protocol::{ErrorCode, NexusError, PathRef, Principal, Request, Response, RootId};
use serde_json::json;

use crate::context::RequestContext;
use crate::error::Result;
use crate::permissions::{self, Permission};
use crate::rate_limit::RateDecision;
use crate::{Core, ai, approvals, audit, files, ops, projects, roots, search, settings, tags, ui};

/// The access rule of one protocol method. The mapping lives only here.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MethodPolicy {
    /// No permission check: `system.status` and (from S6-01) `session.hello`.
    Free,
    /// Humans (`user:desktop` and `user:cli`); agents are denied.
    UserOnly,
    /// Only `user:desktop`; `user:cli` and agents are denied.
    DesktopOnly,
    /// Requires a permission in the addressed storage root.
    Root(Permission),
    /// Touches a source root and a target root with separate permissions (S6-05).
    TwoRoots {
        /// Permission in the root of every source entry.
        source: Permission,
        /// Permission in the root of the target folder.
        target: Permission,
    },
    /// Searches the roots that the caller may search; `read` is required additionally.
    Search {
        search: Permission,
        read: Option<Permission>,
    },
    /// Reads a project context; agents need an enabled profile with read access to at least one
    /// root and only see files of roots they may read.
    ProjectContext,
    /// Humans see all operations; agents need an enabled profile with at least one grant and see
    /// only their own operations.
    OwnOperations,
}

/// Returns the central access rule for a method name.
///
/// `None` means the method is not classified and therefore denied for everyone.
pub(crate) fn policy(method: &str) -> Option<MethodPolicy> {
    Some(match method {
        "system.status" | "session.hello" => MethodPolicy::Free,
        "roots.list" => MethodPolicy::Root(Permission::Read),
        "roots.add"
        | "roots.create_managed"
        | "roots.update"
        | "roots.remove"
        | "volumes.list"
        | "files.open_external"
        | "projects.list"
        | "projects.create"
        | "projects.update"
        | "projects.add_files"
        | "projects.remove_files"
        | "tags.list"
        | "tags.create"
        | "tags.update"
        | "tags.delete"
        | "tags.assign"
        | "tags.unassign"
        | "ui.appearance.set"
        | "ui.pins.list"
        | "ui.pins.add"
        | "ui.pins.remove"
        | "ui.pins.reorder"
        | "ui.recent.list"
        | "ui.recent.touch"
        | "settings.get"
        | "settings.set" => MethodPolicy::UserOnly,
        "profiles.list"
        | "profiles.create"
        | "profiles.update"
        | "profiles.delete"
        | "grants.list"
        | "grants.set"
        | "approvals.list"
        | "approvals.decide"
        | "audit.list"
        | "audit.export"
        | "diagnostics.report"
        | "ai.providers.list"
        | "ai.providers.add"
        | "ai.providers.update"
        | "ai.providers.remove"
        | "ai.providers.set_secret"
        | "ai.providers.test"
        | "ai.prepare_context"
        | "ai.chat"
        | "ai.cancel" => MethodPolicy::DesktopOnly,
        "files.list" | "files.get_metadata" | "files.read" => MethodPolicy::Root(Permission::Read),
        "files.create" => MethodPolicy::Root(Permission::Create),
        "files.edit" => MethodPolicy::Root(Permission::Modify),
        "files.rename" => MethodPolicy::Root(Permission::Move),
        "files.move" => MethodPolicy::TwoRoots {
            source: Permission::Move,
            target: Permission::Move,
        },
        "files.copy" => MethodPolicy::TwoRoots {
            source: Permission::Read,
            target: Permission::Create,
        },
        "files.delete" => MethodPolicy::Root(Permission::Delete),
        "projects.get_context" => MethodPolicy::ProjectContext,
        "search.files" => MethodPolicy::Search {
            search: Permission::Search,
            read: None,
        },
        "search.content" => MethodPolicy::Search {
            search: Permission::Search,
            read: Some(Permission::Read),
        },
        "ops.history" | "ops.get" | "ops.undo" => MethodPolicy::OwnOperations,
        _ => return None,
    })
}

/// Routes one request to its implementation and audits agent tool calls (S6-06).
pub(crate) async fn dispatch(
    core: &Core,
    context: &RequestContext,
    request: Request,
) -> Result<Response> {
    if matches!(context.principal, Principal::Agent(_)) {
        enforce_rate_limit(core, context, &request).await?;
    }
    if !matches!(context.principal, Principal::Agent(_)) {
        return dispatch_inner(core, context, request).await;
    }
    let info = crate::audit::tool_call_info(&request);
    let result = dispatch_inner(core, context, request).await;
    let result_code = match &result {
        Ok(_) => "OK".to_owned(),
        Err(error) => serde_json::to_value(error.code)
            .ok()
            .and_then(|value| value.as_str().map(str::to_owned))
            .unwrap_or_else(|| "INTERNAL".to_owned()),
    };
    crate::audit::record_tool_call(core, context, &info, &result_code).await;
    result
}

/// Applies `agent_profiles.rate_limit_per_min` before any other work (S6-08).
async fn enforce_rate_limit(
    core: &Core,
    context: &RequestContext,
    request: &Request,
) -> Result<()> {
    let Some(profile) = permissions::agent_profile(core, context).await? else {
        return Ok(());
    };
    if !profile.enabled {
        return Ok(());
    }
    let limit = u32::try_from(profile.rate_limit_per_min).unwrap_or(u32::MAX);
    match core
        .rate_limiter
        .check(&profile.profile_id, limit, core.clock.now_ms())
    {
        RateDecision::Allowed => Ok(()),
        RateDecision::Limited {
            retry_after_ms,
            first_in_audit_window,
        } => {
            if first_in_audit_window {
                let info = audit::tool_call_info(request);
                audit::record_tool_call(core, context, &info, "RATE_LIMITED").await;
            }
            Err(
                NexusError::new(ErrorCode::RateLimited, "Too many requests from this agent")
                    .with_details(json!({
                        "retry_after_ms": retry_after_ms,
                        "limit": limit,
                    })),
            )
        }
    }
}

async fn dispatch_inner(
    core: &Core,
    context: &RequestContext,
    request: Request,
) -> Result<Response> {
    if core.is_readonly() && changes(&request) {
        return Err(NexusError::new(
            ErrorCode::PermissionDenied,
            "The database is open read-only; this client cannot change anything",
        ));
    }
    let method = request.method_name();
    let access = authorize_method(core, context, method, &request).await?;
    match request {
        Request::SessionHello(_) => {
            let capabilities = Request::ALL_METHOD_NAMES
                .iter()
                .map(|method| (*method).to_owned())
                .collect();
            Ok(Response::SessionHello(nexus_protocol::SessionHelloResult {
                session_id: context.session_id,
                server_version: core.config().server_version.clone(),
                protocol_version: nexus_protocol::protocol_version_string(),
                principal: context.principal.as_wire_name(),
                capabilities,
            }))
        }
        Request::SystemStatus(_) => core.status().await.map(Response::SystemStatus),
        Request::RootsList(_) => {
            let permission = required_root_permission(access)?;
            roots::list(core, context, method, permission)
                .await
                .map(Response::RootsList)
        }
        Request::RootsAdd(params) => {
            let root = roots::add(core, context, params).await?;
            Ok(Response::RootsAdd(root))
        }
        Request::RootsCreateManaged(params) => {
            let root = roots::create_managed(core, context, params).await?;
            Ok(Response::RootsCreateManaged(root))
        }
        Request::RootsUpdate(params) => {
            let root = roots::update(core, context, params).await?;
            Ok(Response::RootsUpdate(root))
        }
        Request::RootsRemove(params) => {
            let removed = roots::remove(core, context, params).await?;
            Ok(Response::RootsRemove(removed))
        }
        Request::VolumesList(_) => roots::list_volumes().await.map(Response::VolumesList),
        Request::FilesList(params) => {
            let permission = required_root_permission(access)?;
            let result = files::list(core, context, params, method, permission).await?;
            Ok(Response::FilesList(result))
        }
        Request::FilesGetMetadata(params) => {
            let permission = required_root_permission(access)?;
            let metadata = files::get_metadata(core, context, params, method, permission).await?;
            Ok(Response::FilesGetMetadata(metadata))
        }
        Request::FilesRead(params) => {
            let permission = required_root_permission(access)?;
            let result = files::read(core, context, params, method, permission).await?;
            Ok(Response::FilesRead(result))
        }
        Request::FilesOpenExternal(params) => {
            let result = files::open_external(core, context, params, method).await?;
            Ok(Response::FilesOpenExternal(result))
        }
        Request::FilesCreate(params) => {
            let permission = required_root_permission(access)?;
            let result = files::write::create(core, context, params, method, permission).await?;
            Ok(Response::FilesCreate(result))
        }
        Request::FilesEdit(params) => {
            let permission = required_root_permission(access)?;
            let result = files::write::edit(core, context, params, method, permission).await?;
            Ok(Response::FilesEdit(result))
        }
        Request::FilesRename(params) => {
            let permission = required_root_permission(access)?;
            let result =
                files::write::rename_entry(core, context, params, method, permission).await?;
            Ok(Response::FilesRename(result))
        }
        Request::FilesMove(params) => {
            let (source, target) = two_root_permissions(access)?;
            let result =
                files::write::move_entries(core, context, params, method, source, target).await?;
            Ok(Response::FilesMove(result))
        }
        Request::FilesCopy(params) => {
            let (source, target) = two_root_permissions(access)?;
            let result =
                files::write::copy_entries(core, context, params, method, source, target).await?;
            Ok(Response::FilesCopy(result))
        }
        Request::FilesDelete(params) => {
            let permission = required_root_permission(access)?;
            let result = files::write::delete(core, context, params, method, permission).await?;
            Ok(Response::FilesDelete(result))
        }
        Request::OpsHistory(params) => ops::history::history(core, context, params, method)
            .await
            .map(Response::OpsHistory),
        Request::OpsGet(params) => ops::history::get(core, context, params, method)
            .await
            .map(Response::OpsGet),
        Request::OpsUndo(params) => ops::undo::undo(core, context, params, method)
            .await
            .map(Response::OpsUndo),
        Request::ProjectsList(params) => {
            projects_policy(access)?;
            projects::list(core, context, params)
                .await
                .map(Response::ProjectsList)
        }
        Request::ProjectsGetContext(params) => projects::get_context(core, context, params, method)
            .await
            .map(Response::ProjectsGetContext),
        Request::ProjectsCreate(params) => {
            projects_policy(access)?;
            projects::create(core, context, params)
                .await
                .map(Response::ProjectsCreate)
        }
        Request::ProjectsUpdate(params) => {
            projects_policy(access)?;
            projects::update(core, context, params)
                .await
                .map(Response::ProjectsUpdate)
        }
        Request::ProjectsAddFiles(params) => {
            projects_policy(access)?;
            projects::add_files(core, context, params)
                .await
                .map(Response::ProjectsAddFiles)
        }
        Request::ProjectsRemoveFiles(params) => {
            projects_policy(access)?;
            projects::remove_files(core, context, params)
                .await
                .map(Response::ProjectsRemoveFiles)
        }
        Request::SearchFiles(params) => {
            let (search_permission, read_permission) = search_permissions(access)?;
            if read_permission.is_some() {
                return Err(internal_error());
            }
            let result = search::files(core, context, params, method, search_permission).await?;
            Ok(Response::SearchFiles(result))
        }
        Request::SearchContent(params) => {
            let (search_permission, read_permission) = search_permissions(access)?;
            let read_permission = read_permission.ok_or_else(internal_error)?;
            let result = search::content(
                core,
                context,
                params,
                method,
                search_permission,
                read_permission,
            )
            .await?;
            Ok(Response::SearchContent(result))
        }
        Request::TagsList(params) => tags::list(core, context, params)
            .await
            .map(Response::TagsList),
        Request::TagsCreate(params) => tags::create(core, context, params)
            .await
            .map(Response::TagsCreate),
        Request::TagsUpdate(params) => tags::update(core, context, params)
            .await
            .map(Response::TagsUpdate),
        Request::TagsDelete(params) => tags::delete(core, context, params)
            .await
            .map(Response::TagsDelete),
        Request::TagsAssign(params) => tags::assign(core, context, params)
            .await
            .map(Response::TagsAssign),
        Request::TagsUnassign(params) => tags::unassign(core, context, params)
            .await
            .map(Response::TagsUnassign),
        Request::UiAppearanceSet(params) => ui::appearance_set(core, context, params)
            .await
            .map(Response::UiAppearanceSet),
        Request::UiPinsList(params) => ui::pins_list(core, context, params)
            .await
            .map(Response::UiPinsList),
        Request::UiPinsAdd(params) => ui::pins_add(core, context, params)
            .await
            .map(Response::UiPinsAdd),
        Request::UiPinsRemove(params) => ui::pins_remove(core, context, params)
            .await
            .map(Response::UiPinsRemove),
        Request::UiPinsReorder(params) => ui::pins_reorder(core, context, params)
            .await
            .map(Response::UiPinsReorder),
        Request::UiRecentList(params) => ui::recent_list(core, context, params)
            .await
            .map(Response::UiRecentList),
        Request::UiRecentTouch(params) => ui::recent_touch(core, context, params)
            .await
            .map(Response::UiRecentTouch),
        Request::SettingsGet(params) => settings::get(core, context, params)
            .await
            .map(Response::SettingsGet),
        Request::SettingsSet(params) => settings::set(core, context, params)
            .await
            .map(Response::SettingsSet),
        Request::ProfilesList(params) => permissions::profiles_list(core, context, params)
            .await
            .map(Response::ProfilesList),
        Request::ProfilesCreate(params) => permissions::profiles_create(core, context, params)
            .await
            .map(Response::ProfilesCreate),
        Request::ProfilesUpdate(params) => permissions::profiles_update(core, context, params)
            .await
            .map(Response::ProfilesUpdate),
        Request::ProfilesDelete(params) => permissions::profiles_delete(core, context, params)
            .await
            .map(Response::ProfilesDelete),
        Request::GrantsList(params) => permissions::grants_list(core, context, params)
            .await
            .map(Response::GrantsList),
        Request::GrantsSet(params) => permissions::grants_set(core, context, params)
            .await
            .map(Response::GrantsSet),
        Request::ApprovalsList(params) => approvals::list(core, context, params)
            .await
            .map(Response::ApprovalsList),
        Request::ApprovalsDecide(params) => approvals::decide(core, context, params)
            .await
            .map(|result| Response::ApprovalsDecide(Box::new(result))),
        Request::AuditList(params) => audit::list_events(core, context, params)
            .await
            .map(Response::AuditList),
        Request::AuditExport(params) => audit::export_events(core, context, params)
            .await
            .map(Response::AuditExport),
        Request::DiagnosticsReport(params) => audit::report(core, context, params)
            .await
            .map(Response::DiagnosticsReport),
        Request::AiProvidersList(params) => ai::providers_list(core, context, params)
            .await
            .map(Response::AiProvidersList),
        Request::AiProvidersAdd(params) => ai::providers_add(core, context, params)
            .await
            .map(Response::AiProvidersAdd),
        Request::AiProvidersUpdate(params) => ai::providers_update(core, context, params)
            .await
            .map(Response::AiProvidersUpdate),
        Request::AiProvidersRemove(params) => ai::providers_remove(core, context, params)
            .await
            .map(Response::AiProvidersRemove),
        Request::AiProvidersSetSecret(params) => ai::providers_set_secret(core, context, params)
            .await
            .map(Response::AiProvidersSetSecret),
        Request::AiProvidersTest(params) => ai::providers_test(core, context, params)
            .await
            .map(Response::AiProvidersTest),
        Request::AiPrepareContext(params) => ai::prepare_context(core, context, params)
            .await
            .map(Response::AiPrepareContext),
        Request::AiChat(params) => ai::chat(core, context, params).await.map(Response::AiChat),
        Request::AiCancel(params) => ai::cancel(core, context, params)
            .await
            .map(Response::AiCancel),
    }
}

/// Applies the method-level part of the access rule before any handler runs.
async fn authorize_method(
    core: &Core,
    context: &RequestContext,
    method: &'static str,
    request: &Request,
) -> Result<MethodPolicy> {
    let Some(access) = policy(method) else {
        return Err(permissions::deny(core, context, method, root_hint(request), None).await);
    };
    if context.principal.is_user() {
        return match access {
            MethodPolicy::DesktopOnly if context.principal != Principal::UserDesktop => {
                Err(permissions::deny(core, context, method, None, None).await)
            }
            _ => Ok(access),
        };
    }
    match access {
        MethodPolicy::Free => Ok(access),
        MethodPolicy::UserOnly | MethodPolicy::DesktopOnly => {
            Err(permissions::deny(core, context, method, None, None).await)
        }
        MethodPolicy::Root(permission) => {
            ensure_agent_profile(core, context, method, request, Some(permission)).await?;
            Ok(access)
        }
        MethodPolicy::TwoRoots { source, .. } => {
            ensure_agent_profile(core, context, method, request, Some(source)).await?;
            Ok(access)
        }
        MethodPolicy::Search { search, read } => {
            ensure_agent_profile(core, context, method, request, Some(search)).await?;
            let required: Vec<Permission> = std::iter::once(search).chain(read).collect();
            if permissions::permitted_root_ids(core, context, &required)
                .await?
                .is_empty()
            {
                return Err(permissions::deny(
                    core,
                    context,
                    method,
                    root_hint(request),
                    Some(search),
                )
                .await);
            }
            Ok(access)
        }
        MethodPolicy::ProjectContext => {
            ensure_agent_profile(core, context, method, request, Some(Permission::Read)).await?;
            if permissions::permitted_root_ids(core, context, &[Permission::Read])
                .await?
                .is_empty()
            {
                return Err(permissions::deny(
                    core,
                    context,
                    method,
                    root_hint(request),
                    Some(Permission::Read),
                )
                .await);
            }
            Ok(access)
        }
        MethodPolicy::OwnOperations => {
            ensure_agent_profile(core, context, method, request, None).await?;
            if !permissions::agent_has_any_grant(core, context).await? {
                return Err(permissions::deny(core, context, method, None, None).await);
            }
            Ok(access)
        }
    }
}

/// Requires an existing, enabled profile for an agent caller and records a denial otherwise.
async fn ensure_agent_profile(
    core: &Core,
    context: &RequestContext,
    method: &'static str,
    request: &Request,
    permission: Option<Permission>,
) -> Result<()> {
    let allowed = matches!(
        permissions::agent_profile(core, context).await?,
        Some(profile) if profile.enabled
    );
    if allowed {
        Ok(())
    } else {
        Err(permissions::deny(core, context, method, root_hint(request), permission).await)
    }
}

/// Extracts a root identifier from the request without touching the database or file system.
///
/// Used only for the audit details of a denial; absolute paths are never stored.
fn root_hint(request: &Request) -> Option<RootId> {
    let target_root = |target: &PathRef| match target {
        PathRef::Root { root_id, .. } => Some(*root_id),
        PathRef::FileId { .. } | PathRef::Path { .. } => None,
    };
    match request {
        Request::FilesList(params) => Some(params.root_id),
        Request::FilesGetMetadata(params) => target_root(&params.target),
        Request::FilesRead(params) => target_root(&params.target),
        Request::FilesOpenExternal(params) => target_root(&params.target),
        Request::FilesCreate(params) => target_root(&params.target),
        Request::FilesEdit(params) => target_root(&params.target),
        Request::FilesRename(params) => target_root(&params.target),
        Request::FilesMove(params) => {
            target_root(&params.target_dir).or_else(|| params.targets.iter().find_map(&target_root))
        }
        Request::FilesCopy(params) => {
            target_root(&params.target_dir).or_else(|| params.targets.iter().find_map(&target_root))
        }
        Request::FilesDelete(params) => params.targets.iter().find_map(&target_root),
        Request::SearchFiles(params) if params.root_ids.len() == 1 => Some(params.root_ids[0]),
        Request::SearchContent(params) if params.root_ids.len() == 1 => Some(params.root_ids[0]),
        Request::GrantsSet(params) => Some(params.root_id),
        _ => None,
    }
}

fn required_root_permission(access: MethodPolicy) -> Result<Permission> {
    if let MethodPolicy::Root(permission) = access {
        Ok(permission)
    } else {
        Err(internal_error())
    }
}

fn two_root_permissions(access: MethodPolicy) -> Result<(Permission, Permission)> {
    if let MethodPolicy::TwoRoots { source, target } = access {
        Ok((source, target))
    } else {
        Err(internal_error())
    }
}

fn search_permissions(access: MethodPolicy) -> Result<(Permission, Option<Permission>)> {
    if let MethodPolicy::Search { search, read } = access {
        Ok((search, read))
    } else {
        Err(internal_error())
    }
}

fn projects_policy(access: MethodPolicy) -> Result<()> {
    if access == MethodPolicy::UserOnly {
        Ok(())
    } else {
        Err(internal_error())
    }
}

fn internal_error() -> NexusError {
    NexusError::new(ErrorCode::Internal, "Unexpected error")
}

/// Whether a request would change NEXUS data or files.
///
/// A read-only core refuses these before any other check, so a write never reaches the pipeline.
const fn changes(request: &Request) -> bool {
    !matches!(
        request,
        Request::SessionHello(_)
            | Request::SystemStatus(_)
            | Request::RootsList(_)
            | Request::VolumesList(_)
            | Request::FilesList(_)
            | Request::FilesGetMetadata(_)
            | Request::FilesRead(_)
            | Request::FilesOpenExternal(_)
            | Request::OpsHistory(_)
            | Request::OpsGet(_)
            | Request::ProjectsList(_)
            | Request::ProjectsGetContext(_)
            | Request::SearchFiles(_)
            | Request::SearchContent(_)
            | Request::TagsList(_)
            | Request::UiPinsList(_)
            | Request::UiRecentList(_)
            | Request::SettingsGet(_)
            | Request::ProfilesList(_)
            | Request::GrantsList(_)
            | Request::ApprovalsList(_)
            | Request::AuditList(_)
            | Request::AiProvidersList(_)
            | Request::AiPrepareContext(_)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_protocol_method_has_an_explicit_policy() {
        for method in Request::ALL_METHOD_NAMES {
            assert!(policy(method).is_some(), "missing access rule for {method}");
        }
        assert_eq!(policy("unknown.method"), None);
        assert_eq!(policy("system.status"), Some(MethodPolicy::Free));
        assert_eq!(policy("session.hello"), Some(MethodPolicy::Free));
        for method in [
            "profiles.list",
            "profiles.create",
            "profiles.update",
            "profiles.delete",
            "grants.list",
            "grants.set",
            "approvals.list",
            "approvals.decide",
            "audit.list",
            "audit.export",
            "diagnostics.report",
            "ai.providers.list",
            "ai.providers.add",
            "ai.providers.update",
            "ai.providers.remove",
            "ai.providers.set_secret",
            "ai.providers.test",
            "ai.prepare_context",
            "ai.chat",
            "ai.cancel",
        ] {
            assert_eq!(policy(method), Some(MethodPolicy::DesktopOnly), "{method}");
        }
        for method in ["files.create", "files.edit", "files.rename", "files.delete"] {
            assert!(
                matches!(
                    policy(method),
                    Some(MethodPolicy::Root(
                        Permission::Create
                            | Permission::Modify
                            | Permission::Move
                            | Permission::Delete
                    ))
                ),
                "{method}"
            );
        }
        assert_eq!(
            policy("files.copy"),
            Some(MethodPolicy::TwoRoots {
                source: Permission::Read,
                target: Permission::Create,
            })
        );
        assert_eq!(
            policy("files.move"),
            Some(MethodPolicy::TwoRoots {
                source: Permission::Move,
                target: Permission::Move,
            })
        );
        assert_eq!(
            policy("search.content"),
            Some(MethodPolicy::Search {
                search: Permission::Search,
                read: Some(Permission::Read),
            })
        );
    }

    #[test]
    fn missing_policy_is_denied() {
        // `policy` returning None leads to a denial before any handler runs.
        assert_eq!(policy("not.a.method"), None);
    }
}
