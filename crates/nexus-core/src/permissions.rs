//! Access control for storage roots, agent profiles and permission grants (SECURITY.md 3,
//! DATABASE.md 6.12 and 6.13, D-107 and D-145).

use nexus_db::repo::agents::{self as agent_repo, AgentProfile};
use nexus_db::repo::grants::{
    self as grant_repo, Grant, GrantMode as DbGrantMode, GrantPermission as DbGrantPermission,
};
use nexus_db::repo::roots as root_repo;
use nexus_protocol::{
    AgentProfileDto, ErrorCode, GrantDto, GrantModeDto, GrantsListParams, GrantsListResult,
    GrantsSetParams, GrantsSetResult, NexusError, PermissionDto, Principal, ProfilesCreateParams,
    ProfilesCreateResult, ProfilesDeleteParams, ProfilesDeleteResult, ProfilesListParams,
    ProfilesListResult, ProfilesUpdateParams, ProfilesUpdateResult, RootId,
};
use serde_json::json;

use crate::Core;
use crate::audit::{self, now_ms};
use crate::context::RequestContext;
use crate::error::{Result, db_error};

/// Default rate limit of a new agent profile, calls per minute.
pub(crate) const DEFAULT_RATE_LIMIT_PER_MIN: u32 = 120;
/// Largest accepted rate limit.
const MAX_RATE_LIMIT_PER_MIN: u32 = 1_000_000;
/// Default read size of a new agent profile, 1 MiB.
pub(crate) const DEFAULT_MAX_READ_BYTES: u64 = 1_048_576;
/// `files.read` needs at least four bytes to decode a character safely.
const MIN_MAX_READ_BYTES: u64 = 4;
/// Largest accepted `max_read_bytes` of a profile.
const MAX_READ_BYTES_LIMIT: u64 = 64 * 1024 * 1024;
/// Longest accepted display name of a profile.
const MAX_DISPLAY_NAME_CHARS: usize = 100;

/// What a caller wants to do inside a storage root.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Permission {
    /// List folders and read files.
    Read,
    /// Search the index of the root.
    Search,
    /// Create files and folders.
    Create,
    /// Change the content of existing files.
    Modify,
    /// Rename and move entries.
    Move,
    /// Move entries into the recycle bin.
    Delete,
}

impl Permission {
    /// Stored permission name for audit details.
    #[must_use]
    pub(crate) const fn as_str(self) -> &'static str {
        self.to_grant().as_str()
    }

    const fn to_grant(self) -> DbGrantPermission {
        match self {
            Self::Read => DbGrantPermission::Read,
            Self::Search => DbGrantPermission::Search,
            Self::Create => DbGrantPermission::Create,
            Self::Modify => DbGrantPermission::Modify,
            Self::Move => DbGrantPermission::Move,
            Self::Delete => DbGrantPermission::Delete,
        }
    }
}

/// Result of [`authorize`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Decision {
    /// The caller may do it directly.
    Allow,
    /// The caller needs human approval first.
    ApprovalRequired,
    /// The caller may not do it.
    Deny,
}

impl Decision {
    /// Combines two decisions: `Deny` beats `ApprovalRequired`, which beats `Allow`.
    #[must_use]
    pub(crate) const fn strictest(self, other: Self) -> Self {
        match (self, other) {
            (Self::Deny, _) | (_, Self::Deny) => Self::Deny,
            (Self::ApprovalRequired, _) | (_, Self::ApprovalRequired) => Self::ApprovalRequired,
            (Self::Allow, Self::Allow) => Self::Allow,
        }
    }
}

/// Checks whether the caller has a permission in a storage root.
///
/// Humans always get [`Decision::Allow`] (D-145). Agents need an existing, enabled profile and a
/// grant row for `(agent:<profile>, root, permission)`; no row means [`Decision::Deny`]. Delete is
/// never allowed for agents (D-107). An agent write with mode `allow` returns
/// [`Decision::Allow`], with mode `approval_required` it returns [`Decision::ApprovalRequired`].
///
/// # Errors
/// Returns database errors when the profile or grants cannot be read.
pub(crate) async fn authorize(
    core: &Core,
    context: &RequestContext,
    root_id: RootId,
    permission: Permission,
) -> Result<Decision> {
    if context.principal.is_user() {
        return Ok(Decision::Allow);
    }
    let Principal::Agent(profile_id) = &context.principal else {
        return Ok(Decision::Deny);
    };
    if permission == Permission::Delete {
        return Ok(Decision::Deny);
    }
    let mut conn = core.db.read().await.map_err(db_error)?;
    let Some(profile) = agent_repo::get(&mut conn, profile_id)
        .await
        .map_err(db_error)?
    else {
        return Ok(Decision::Deny);
    };
    if !profile.enabled {
        return Ok(Decision::Deny);
    }
    let principal = context.principal.to_string();
    let Some(grant) = grant_repo::get(&mut conn, &principal, root_id, permission.to_grant())
        .await
        .map_err(db_error)?
    else {
        return Ok(Decision::Deny);
    };
    Ok(match grant.mode {
        DbGrantMode::Allow => Decision::Allow,
        DbGrantMode::ApprovalRequired => Decision::ApprovalRequired,
    })
}

/// Requires direct permission (`Allow`) for a read-style operation.
///
/// An agent without permission receives `PERMISSION_DENIED` and a `permission_denied` audit event.
/// The error never tells whether the root or a file exists.
///
/// # Errors
/// Returns `PERMISSION_DENIED` or a database error.
pub(crate) async fn require(
    core: &Core,
    context: &RequestContext,
    method: &'static str,
    root_id: RootId,
    permission: Permission,
) -> Result<()> {
    match authorize(core, context, root_id, permission).await? {
        Decision::Allow => Ok(()),
        Decision::ApprovalRequired | Decision::Deny => {
            Err(deny(core, context, method, Some(root_id), Some(permission)).await)
        }
    }
}

/// Records the denial and returns the generic protocol error.
pub(crate) async fn deny(
    core: &Core,
    context: &RequestContext,
    method: &'static str,
    root_id: Option<RootId>,
    permission: Option<Permission>,
) -> NexusError {
    audit::permission_denied(
        core,
        context,
        method,
        root_id,
        permission.map(Permission::as_str),
    )
    .await;
    denied()
}

pub(crate) fn denied() -> NexusError {
    NexusError::new(
        ErrorCode::PermissionDenied,
        "The caller has no permission for this request",
    )
}

/// Returns the root identifiers in which the caller has every required permission with mode `allow`.
///
/// Humans are not handled here (they have all rights). An agent without a profile, a disabled
/// profile or no matching grant gets an empty list. `ApprovalRequired` never grants direct access
/// to a read or search.
///
/// # Errors
/// Returns database errors when the profile or grants cannot be read.
pub(crate) async fn permitted_root_ids(
    core: &Core,
    context: &RequestContext,
    required: &[Permission],
) -> Result<Vec<RootId>> {
    let Principal::Agent(profile_id) = &context.principal else {
        return Ok(Vec::new());
    };
    let mut conn = core.db.read().await.map_err(db_error)?;
    let Some(profile) = agent_repo::get(&mut conn, profile_id)
        .await
        .map_err(db_error)?
    else {
        return Ok(Vec::new());
    };
    if !profile.enabled {
        return Ok(Vec::new());
    }
    let principal = context.principal.to_string();
    let rows = grant_repo::list(&mut conn, Some(&principal))
        .await
        .map_err(db_error)?;
    let mut roots: std::collections::HashSet<RootId> =
        rows.iter().map(|grant| grant.root_id).collect();
    roots.retain(|root_id| {
        required.iter().all(|permission| {
            let needed = permission.to_grant();
            rows.iter().any(|grant| {
                grant.root_id == *root_id
                    && grant.mode == DbGrantMode::Allow
                    && grant.permission == needed
            })
        })
    });
    Ok(roots.into_iter().collect())
}

/// Whether an agent caller has at least one grant row of any kind.
///
/// # Errors
/// Returns database errors when the grants cannot be read.
pub(crate) async fn agent_has_any_grant(core: &Core, context: &RequestContext) -> Result<bool> {
    let principal = context.principal.to_string();
    let mut conn = core.db.read().await.map_err(db_error)?;
    let rows = grant_repo::list(&mut conn, Some(&principal))
        .await
        .map_err(db_error)?;
    Ok(!rows.is_empty())
}

/// Returns the profile of an agent caller, or `None` for a human or non-agent principal.
///
/// # Errors
/// Returns database errors when the profile cannot be read.
pub(crate) async fn agent_profile(
    core: &Core,
    context: &RequestContext,
) -> Result<Option<AgentProfile>> {
    let Principal::Agent(profile_id) = &context.principal else {
        return Ok(None);
    };
    let mut conn = core.db.read().await.map_err(db_error)?;
    agent_repo::get(&mut conn, profile_id)
        .await
        .map_err(db_error)
}

/// Whether an agent principal still holds every permission needed for an approval (S6-08).
///
/// Any grant mode (`allow` or `approval_required`) keeps the right; a missing or disabled profile,
/// a missing grant row or `filesystem.delete` returns `false`.
///
/// # Errors
/// Returns database errors when the profile or grants cannot be read.
pub(crate) async fn principal_may_execute(
    core: &Core,
    principal: &str,
    root_id: RootId,
    permissions: &[Permission],
) -> Result<bool> {
    let Some(profile_id) = principal.strip_prefix("agent:") else {
        return Ok(true);
    };
    let mut conn = core.db.read().await.map_err(db_error)?;
    let Some(profile) = agent_repo::get(&mut conn, profile_id)
        .await
        .map_err(db_error)?
    else {
        return Ok(false);
    };
    if !profile.enabled {
        return Ok(false);
    }
    for permission in permissions {
        if *permission == Permission::Delete {
            return Ok(false);
        }
        let Some(_grant) = grant_repo::get(&mut conn, principal, root_id, permission.to_grant())
            .await
            .map_err(db_error)?
        else {
            return Ok(false);
        };
    }
    Ok(true)
}

/// `profiles.list` (only `user:desktop`, enforced by the dispatcher).
pub(crate) async fn profiles_list(
    core: &Core,
    _context: &RequestContext,
    _params: ProfilesListParams,
) -> Result<ProfilesListResult> {
    let mut conn = core.db.read().await.map_err(db_error)?;
    let rows = agent_repo::list(&mut conn).await.map_err(db_error)?;
    let profiles = rows
        .into_iter()
        .map(profile_dto)
        .collect::<Result<Vec<_>>>()?;
    Ok(ProfilesListResult { profiles })
}

/// `profiles.create` (only `user:desktop`).
pub(crate) async fn profiles_create(
    core: &Core,
    context: &RequestContext,
    params: ProfilesCreateParams,
) -> Result<ProfilesCreateResult> {
    validate_profile_id(&params.profile_id)?;
    let display_name = validate_display_name(&params.display_name)?;
    let enabled = params.enabled.unwrap_or(true);
    let rate_limit_per_min = validate_rate_limit(
        params
            .rate_limit_per_min
            .unwrap_or(DEFAULT_RATE_LIMIT_PER_MIN),
    )?;
    let max_read_bytes =
        validate_max_read_bytes(params.max_read_bytes.unwrap_or(DEFAULT_MAX_READ_BYTES))?;
    let now = now_ms();
    let profile = AgentProfile {
        profile_id: params.profile_id,
        display_name,
        enabled,
        rate_limit_per_min: i64::from(rate_limit_per_min),
        max_read_bytes: i64::try_from(max_read_bytes)
            .map_err(|_| invalid("max_read_bytes is too large"))?,
        created_at: now,
        updated_at: now,
    };
    let created = core
        .db
        .write(async |conn| {
            if agent_repo::get(conn, &profile.profile_id).await?.is_some() {
                return Ok(None);
            }
            agent_repo::insert(conn, &profile).await?;
            audit::grant_changed(
                conn,
                context,
                format!("profile:{}", profile.profile_id),
                json!({
                    "action": "profile_created",
                    "profile_id": profile.profile_id,
                    "enabled": profile.enabled,
                    "rate_limit_per_min": profile.rate_limit_per_min,
                    "max_read_bytes": profile.max_read_bytes,
                }),
            )
            .await?;
            Ok(Some(profile))
        })
        .await
        .map_err(db_error)?;
    let profile = created.ok_or_else(duplicate_profile)?;
    Ok(ProfilesCreateResult {
        profile: profile_dto(profile)?,
    })
}

/// `profiles.update` (only `user:desktop`).
pub(crate) async fn profiles_update(
    core: &Core,
    context: &RequestContext,
    params: ProfilesUpdateParams,
) -> Result<ProfilesUpdateResult> {
    let display_name = params
        .display_name
        .as_deref()
        .map(validate_display_name)
        .transpose()?;
    let rate_limit_per_min = params
        .rate_limit_per_min
        .map(validate_rate_limit)
        .transpose()?;
    let max_read_bytes = params
        .max_read_bytes
        .map(|bytes| {
            let bytes = validate_max_read_bytes(bytes)?;
            i64::try_from(bytes).map_err(|_| invalid("max_read_bytes is too large"))
        })
        .transpose()?;
    let updated = core
        .db
        .write(async |conn| {
            let Some(mut profile) = agent_repo::get(conn, &params.profile_id).await? else {
                return Ok(None);
            };
            if let Some(display_name) = display_name {
                profile.display_name = display_name;
            }
            if let Some(enabled) = params.enabled {
                profile.enabled = enabled;
            }
            if let Some(rate_limit_per_min) = rate_limit_per_min {
                profile.rate_limit_per_min = i64::from(rate_limit_per_min);
            }
            if let Some(max_read_bytes) = max_read_bytes {
                profile.max_read_bytes = max_read_bytes;
            }
            profile.updated_at = now_ms();
            agent_repo::update(conn, &profile).await?;
            audit::grant_changed(
                conn,
                context,
                format!("profile:{}", profile.profile_id),
                json!({
                    "action": "profile_updated",
                    "profile_id": profile.profile_id,
                    "enabled": profile.enabled,
                    "rate_limit_per_min": profile.rate_limit_per_min,
                    "max_read_bytes": profile.max_read_bytes,
                }),
            )
            .await?;
            Ok(Some(profile))
        })
        .await
        .map_err(db_error)?;
    let profile = updated.ok_or_else(unknown_profile)?;
    crate::approvals::reject_revoked_approvals(core, &profile.profile_id).await?;
    Ok(ProfilesUpdateResult {
        profile: profile_dto(profile)?,
    })
}

/// `profiles.delete` (only `user:desktop`). Removes the profile's grants in the same transaction.
pub(crate) async fn profiles_delete(
    core: &Core,
    context: &RequestContext,
    params: ProfilesDeleteParams,
) -> Result<ProfilesDeleteResult> {
    let principal = format!("agent:{}", params.profile_id);
    let deleted = core
        .db
        .write(async |conn| {
            if agent_repo::get(conn, &params.profile_id).await?.is_none() {
                return Ok(false);
            }
            let removed_grants = grant_repo::delete_for_principal(conn, &principal).await?;
            agent_repo::delete(conn, &params.profile_id).await?;
            audit::grant_changed(
                conn,
                context,
                format!("profile:{}", params.profile_id),
                json!({
                    "action": "profile_deleted",
                    "profile_id": params.profile_id,
                    "removed_grants": removed_grants,
                }),
            )
            .await?;
            Ok(true)
        })
        .await
        .map_err(db_error)?;
    if !deleted {
        return Err(unknown_profile());
    }
    crate::approvals::reject_revoked_approvals(core, &params.profile_id).await?;
    Ok(ProfilesDeleteResult {
        profile_id: params.profile_id,
    })
}

/// `grants.list` (only `user:desktop`).
pub(crate) async fn grants_list(
    core: &Core,
    _context: &RequestContext,
    params: GrantsListParams,
) -> Result<GrantsListResult> {
    let principal = params
        .profile_id
        .map(|profile_id| format!("agent:{profile_id}"));
    let mut conn = core.db.read().await.map_err(db_error)?;
    let rows = grant_repo::list(&mut conn, principal.as_deref())
        .await
        .map_err(db_error)?;
    let grants = rows
        .into_iter()
        .map(grant_dto)
        .collect::<Result<Vec<_>>>()?;
    Ok(GrantsListResult { grants })
}

/// `grants.set` (only `user:desktop`).
pub(crate) async fn grants_set(
    core: &Core,
    context: &RequestContext,
    params: GrantsSetParams,
) -> Result<GrantsSetResult> {
    if params.permission == Some(PermissionDto::FilesystemDelete) {
        return Err(invalid_delete());
    }
    let single = match (params.assign_root, params.permission) {
        (true, None) => {
            if params.mode.is_some() {
                return Err(invalid(
                    "Use either assign_root or a single permission with a mode",
                ));
            }
            None
        }
        (true, Some(_)) => {
            return Err(invalid("Use either assign_root or a single permission"));
        }
        (false, Some(permission)) => Some((permission, params.mode)),
        (false, None) => {
            return Err(invalid("Either assign_root or a permission is required"));
        }
    };
    let principal = format!("agent:{}", params.profile_id);
    let root_id = params.root_id;
    let now = now_ms();
    let rows = core
        .db
        .write(async |conn| -> nexus_db::Result<Result<Vec<Grant>>> {
            if agent_repo::get(conn, &params.profile_id).await?.is_none() {
                return Ok(Err(unknown_profile()));
            }
            if root_repo::get(conn, root_id).await?.is_none() {
                return Ok(Err(NexusError::new(
                    ErrorCode::NotFound,
                    "The storage root does not exist",
                )));
            }
            let (action, permission_name, mode_name) = if let Some((permission, mode)) = single {
                let permission = db_permission(permission);
                if let Some(mode) = mode {
                    let mode = db_mode(mode);
                    grant_repo::set(
                        conn,
                        &Grant {
                            principal: principal.clone(),
                            root_id,
                            permission,
                            mode,
                            created_at: now,
                        },
                    )
                    .await?;
                    ("grant_set", Some(permission.as_str()), Some(mode.as_str()))
                } else {
                    grant_repo::remove(conn, &principal, root_id, permission).await?;
                    ("grant_removed", Some(permission.as_str()), None)
                }
            } else {
                grant_repo::clear_root(conn, &principal, root_id).await?;
                for (permission, mode) in [
                    (DbGrantPermission::Read, DbGrantMode::Allow),
                    (DbGrantPermission::Search, DbGrantMode::Allow),
                    (DbGrantPermission::Create, DbGrantMode::ApprovalRequired),
                    (DbGrantPermission::Modify, DbGrantMode::ApprovalRequired),
                    (DbGrantPermission::Move, DbGrantMode::ApprovalRequired),
                ] {
                    grant_repo::set(
                        conn,
                        &Grant {
                            principal: principal.clone(),
                            root_id,
                            permission,
                            mode,
                            created_at: now,
                        },
                    )
                    .await?;
                }
                ("assign_root", None, None)
            };
            audit::grant_changed(
                conn,
                context,
                format!("profile:{}", params.profile_id),
                json!({
                    "action": action,
                    "profile_id": params.profile_id,
                    "root_id": root_id,
                    "permission": permission_name,
                    "mode": mode_name,
                }),
            )
            .await?;
            Ok(Ok(grant_repo::for_root(conn, &principal, root_id).await?))
        })
        .await
        .map_err(db_error)??;
    crate::approvals::reject_revoked_approvals(core, &params.profile_id).await?;
    let grants = rows
        .into_iter()
        .map(grant_dto)
        .collect::<Result<Vec<_>>>()?;
    Ok(GrantsSetResult { grants })
}

fn profile_dto(profile: AgentProfile) -> Result<AgentProfileDto> {
    let rate_limit_per_min = u32::try_from(profile.rate_limit_per_min)
        .map_err(|_| NexusError::new(ErrorCode::Internal, "Unexpected error"))?;
    let max_read_bytes = u64::try_from(profile.max_read_bytes)
        .map_err(|_| NexusError::new(ErrorCode::Internal, "Unexpected error"))?;
    Ok(AgentProfileDto {
        profile_id: profile.profile_id,
        display_name: profile.display_name,
        enabled: profile.enabled,
        rate_limit_per_min,
        max_read_bytes,
        created_at: profile.created_at,
        updated_at: profile.updated_at,
    })
}

fn grant_dto(grant: Grant) -> Result<GrantDto> {
    let profile_id = grant
        .principal
        .strip_prefix("agent:")
        .ok_or_else(|| NexusError::new(ErrorCode::Internal, "Unexpected error"))?
        .to_owned();
    Ok(GrantDto {
        profile_id,
        root_id: grant.root_id,
        permission: protocol_permission(grant.permission),
        mode: protocol_mode(grant.mode),
    })
}

const fn db_permission(permission: PermissionDto) -> DbGrantPermission {
    match permission {
        PermissionDto::FilesystemRead => DbGrantPermission::Read,
        PermissionDto::FilesystemSearch => DbGrantPermission::Search,
        PermissionDto::FilesystemCreate => DbGrantPermission::Create,
        PermissionDto::FilesystemModify => DbGrantPermission::Modify,
        PermissionDto::FilesystemMove => DbGrantPermission::Move,
        PermissionDto::FilesystemDelete => DbGrantPermission::Delete,
    }
}

const fn protocol_permission(permission: DbGrantPermission) -> PermissionDto {
    match permission {
        DbGrantPermission::Read => PermissionDto::FilesystemRead,
        DbGrantPermission::Search => PermissionDto::FilesystemSearch,
        DbGrantPermission::Create => PermissionDto::FilesystemCreate,
        DbGrantPermission::Modify => PermissionDto::FilesystemModify,
        DbGrantPermission::Move => PermissionDto::FilesystemMove,
        DbGrantPermission::Delete => PermissionDto::FilesystemDelete,
    }
}

const fn db_mode(mode: GrantModeDto) -> DbGrantMode {
    match mode {
        GrantModeDto::Allow => DbGrantMode::Allow,
        GrantModeDto::ApprovalRequired => DbGrantMode::ApprovalRequired,
    }
}

const fn protocol_mode(mode: DbGrantMode) -> GrantModeDto {
    match mode {
        DbGrantMode::Allow => GrantModeDto::Allow,
        DbGrantMode::ApprovalRequired => GrantModeDto::ApprovalRequired,
    }
}

fn validate_profile_id(profile_id: &str) -> Result<()> {
    let valid = (2..=40).contains(&profile_id.len())
        && profile_id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    if valid {
        Ok(())
    } else {
        Err(
            invalid("The profile identifier must be a slug of 2 to 40 characters [a-z0-9-]")
                .with_details(json!({ "reason": "invalid_profile_id" })),
        )
    }
}

fn validate_display_name(name: &str) -> Result<String> {
    let name = name.trim();
    let valid = !name.is_empty()
        && name.chars().count() <= MAX_DISPLAY_NAME_CHARS
        && !name.chars().any(char::is_control);
    if valid {
        Ok(name.to_owned())
    } else {
        Err(
            invalid("The display name must have 1 to 100 characters and no control characters")
                .with_details(json!({ "reason": "invalid_display_name" })),
        )
    }
}

fn validate_rate_limit(rate: u32) -> Result<u32> {
    if (1..=MAX_RATE_LIMIT_PER_MIN).contains(&rate) {
        Ok(rate)
    } else {
        Err(invalid("The rate limit must be between 1 and 1000000")
            .with_details(json!({ "reason": "invalid_rate_limit" })))
    }
}

fn validate_max_read_bytes(bytes: u64) -> Result<u64> {
    if (MIN_MAX_READ_BYTES..=MAX_READ_BYTES_LIMIT).contains(&bytes) {
        Ok(bytes)
    } else {
        Err(invalid("max_read_bytes must be between 4 and 67108864")
            .with_details(json!({ "reason": "invalid_max_read_bytes" })))
    }
}

fn invalid(message: &str) -> NexusError {
    NexusError::new(ErrorCode::InvalidArgument, message)
}

fn invalid_delete() -> NexusError {
    invalid("The permission filesystem.delete cannot be granted to an agent")
        .with_details(json!({ "reason": "delete_not_grantable" }))
}

fn duplicate_profile() -> NexusError {
    invalid("A profile with this identifier exists")
        .with_details(json!({ "reason": "duplicate_profile" }))
}

fn unknown_profile() -> NexusError {
    NexusError::new(ErrorCode::NotFound, "The agent profile does not exist")
        .with_details(json!({ "reason": "unknown_profile" }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexus_db::repo::volumes::{self, FsType, Volume};
    use nexus_protocol::{ClientInfo, SessionId};

    use crate::config::CoreConfig;

    async fn setup() -> (tempfile::TempDir, Core, RootId) {
        let temp = tempfile::tempdir().unwrap();
        let core = Core::start(
            CoreConfig::new("0.1.0-test", temp.path().join("data")),
            crate::memory_store(),
        )
        .await
        .unwrap();
        let root_id = RootId::new();
        let now = now_ms();
        core.db
            .write(async |conn| {
                let volume = Volume {
                    volume_id: r"\\?\Volume{00000000-0000-0000-0000-000000000001}\".to_owned(),
                    serial: 1,
                    fs_type: FsType::Ntfs,
                    label: None,
                    last_mount_point: Some(r"D:\".to_owned()),
                    supports_file_ids: true,
                    is_removable: false,
                    last_seen_at: now,
                };
                volumes::insert(conn, &volume).await?;
                let root = root_repo::StorageRoot {
                    root_id,
                    kind: root_repo::RootKind::Native,
                    display_name: "Projects".to_owned(),
                    volume_id: volume.volume_id,
                    rel_path: "Projects".to_owned(),
                    rel_path_key: "PROJECTS".to_owned(),
                    status: root_repo::RootStatus::Online,
                    follow_reparse_points: false,
                    index_content: true,
                    ai_cloud_allowed: false,
                    last_full_scan_at: None,
                    created_at: now,
                    updated_at: now,
                };
                root_repo::insert(conn, &root).await?;
                agent_repo::insert(
                    conn,
                    &AgentProfile {
                        profile_id: "coding-agent".to_owned(),
                        display_name: "Coding agent".to_owned(),
                        enabled: true,
                        rate_limit_per_min: 120,
                        max_read_bytes: 1_048_576,
                        created_at: now,
                        updated_at: now,
                    },
                )
                .await?;
                for (permission, mode) in [
                    (DbGrantPermission::Read, DbGrantMode::Allow),
                    (DbGrantPermission::Create, DbGrantMode::ApprovalRequired),
                ] {
                    grant_repo::set(
                        conn,
                        &Grant {
                            principal: "agent:coding-agent".to_owned(),
                            root_id,
                            permission,
                            mode,
                            created_at: now,
                        },
                    )
                    .await?;
                }
                Ok(())
            })
            .await
            .unwrap();
        (temp, core, root_id)
    }

    fn agent() -> RequestContext {
        RequestContext::new(
            Principal::Agent("coding-agent".to_owned()),
            SessionId::new(),
            ClientInfo::new("permission-test", "0.0.0"),
        )
    }

    #[tokio::test]
    async fn authorize_returns_allow_approval_required_and_deny() {
        let (temp, core, root_id) = setup().await;
        let context = agent();
        assert_eq!(
            authorize(&core, &context, root_id, Permission::Read)
                .await
                .unwrap(),
            Decision::Allow
        );
        assert_eq!(
            authorize(&core, &context, root_id, Permission::Create)
                .await
                .unwrap(),
            Decision::ApprovalRequired
        );
        assert_eq!(
            authorize(&core, &context, root_id, Permission::Modify)
                .await
                .unwrap(),
            Decision::Deny
        );
        assert_eq!(
            authorize(&core, &context, root_id, Permission::Delete)
                .await
                .unwrap(),
            Decision::Deny
        );
        let desktop = RequestContext::new(
            Principal::UserDesktop,
            SessionId::new(),
            ClientInfo::new("permission-test", "0.0.0"),
        );
        assert_eq!(
            authorize(&core, &desktop, root_id, Permission::Delete)
                .await
                .unwrap(),
            Decision::Allow,
            "humans always get Allow (D-145)"
        );
        let workspace = RequestContext::new(
            Principal::AiWorkspace,
            SessionId::new(),
            ClientInfo::new("permission-test", "0.0.0"),
        );
        assert_eq!(
            authorize(&core, &workspace, root_id, Permission::Read)
                .await
                .unwrap(),
            Decision::Deny
        );

        // A disabled profile is denied even with a grant.
        core.db
            .write(async |conn| {
                let mut profile = agent_repo::get(conn, "coding-agent").await?.unwrap();
                profile.enabled = false;
                agent_repo::update(conn, &profile).await?;
                Ok(())
            })
            .await
            .unwrap();
        assert_eq!(
            authorize(&core, &context, root_id, Permission::Read)
                .await
                .unwrap(),
            Decision::Deny
        );
        core.shutdown().await;
        temp.close().unwrap();
    }
}
