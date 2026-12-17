//! Storage roots and volumes (DATABASE.md 6.1 and 6.2).
//!
//! A root is stored as volume GUID plus relative path, so it is found again when the drive letter
//! changes. Whether a root is available is determined at the time of the request; the database
//! only knows the last mount point.

use std::env;
use std::path::Path;

use nexus_db::repo::roots::{self as root_repo, StorageRoot};
use nexus_db::repo::volumes::{self as volume_repo, Volume};
use nexus_filesystem::{
    FsError, FsType as DiskFsType, Links, NormalizedPath, PathKey, RootHandle, VolumeInfo,
    canonical_dir, ensure_dir_exists, read_dir, volume_by_id, volume_for_path,
};
use nexus_protocol::{
    ErrorCode, FsType, NexusError, Principal, RootDto, RootId, RootKind, RootStatus,
    RootsAddParams, RootsCreateManagedParams, RootsListResult, RootsRemoveParams,
    RootsRemoveResult, RootsUpdateParams, VolumeDto, VolumesListResult,
};
use serde_json::json;

use crate::Core;
use crate::audit::{self, now_ms};
use crate::context::RequestContext;
use crate::error::{Result, blocking, db_error, fs_error, root_offline};
use crate::permissions::{self, Permission};

const MAX_NAME_LENGTH: usize = 100;
/// `volumes.last_seen_at` does not have to be exact, so listing rarely needs to write.
const LAST_SEEN_INTERVAL_MS: i64 = 60 * 60 * 1000;
const SYSTEM_FOLDERS: [&str; 4] = [
    r"C:\Windows",
    r"C:\Program Files",
    r"C:\Program Files (x86)",
    r"C:\ProgramData",
];
/// Windows can be installed on another drive.
const SYSTEM_VARIABLES: [&str; 5] = [
    "SystemRoot",
    "ProgramFiles",
    "ProgramFiles(x86)",
    "ProgramW6432",
    "ProgramData",
];

/// Folders that must be neither inside a root nor contain one.
#[derive(Debug, Clone)]
pub(crate) struct ProtectedFolders {
    system: Vec<NormalizedPath>,
    data_dir: NormalizedPath,
}

impl ProtectedFolders {
    /// Determines the folders. `data_dir` must exist.
    pub(crate) fn detect(data_dir: &Path) -> Result<Self> {
        let data_dir = data_dir
            .to_str()
            .ok_or(FsError::NameNotUnicode)
            .and_then(|path| Ok(NormalizedPath::parse(path)?))
            .and_then(|path| canonical_dir(&path))
            .map_err(fs_error)?;
        let variables = SYSTEM_VARIABLES
            .iter()
            .filter_map(|name| env::var(name).ok());
        let system = SYSTEM_FOLDERS
            .into_iter()
            .map(String::from)
            .chain(variables)
            .filter_map(|path| NormalizedPath::parse(&path).ok())
            .map(|path| canonical_dir(&path).unwrap_or(path))
            .collect();
        Ok(Self { system, data_dir })
    }

    fn check(&self, path: &NormalizedPath) -> Result<()> {
        let overlaps = |folder: &NormalizedPath| {
            path.relative_to(folder).is_some() || folder.relative_to(path).is_some()
        };
        let (reason, message) = if self.system.iter().any(overlaps) {
            (
                "system_folder",
                "The folder belongs to Windows or installed programs, or contains such folders",
            )
        } else if overlaps(&self.data_dir) {
            (
                "nexus_data",
                "The folder belongs to the data of NEXUS itself, or contains it",
            )
        } else {
            return Ok(());
        };
        Err(invalid(message).with_details(json!({ "reason": reason, "path": path.as_str() })))
    }
}

/// `roots.list`
pub(crate) async fn list(
    core: &Core,
    context: &RequestContext,
    method: &'static str,
    permission: Permission,
) -> Result<RootsListResult> {
    if context.principal.is_user() {
        return Ok(RootsListResult {
            roots: load(core).await?,
        });
    }
    let allowed = permissions::permitted_root_ids(core, context, &[permission]).await?;
    if allowed.is_empty() {
        return Err(permissions::deny(core, context, method, None, Some(permission)).await);
    }
    // `load` may update volume timestamps, so it runs only after the permission check.
    let roots = load(core)
        .await?
        .into_iter()
        .filter(|root| allowed.contains(&root.root_id))
        .collect();
    Ok(RootsListResult { roots })
}

/// Number of available roots and of all roots.
pub(crate) async fn count(core: &Core) -> Result<(u32, u32)> {
    let roots = load(core).await?;
    let online = roots
        .iter()
        .filter(|root| root.status == RootStatus::Online)
        .count();
    let number = |count| u32::try_from(count).unwrap_or(u32::MAX);
    Ok((number(online), number(roots.len())))
}

/// `roots.add`
pub(crate) async fn add(
    core: &Core,
    context: &RequestContext,
    params: RootsAddParams,
) -> Result<RootDto> {
    let name = params.display_name.as_deref().map(valid_name).transpose()?;
    let protected = core.protected.clone();
    let (path, rel_path, info) = blocking(move || locate(&params.path, &protected)).await?;

    let now = now_ms();
    let root = StorageRoot {
        root_id: RootId::new(),
        kind: root_repo::RootKind::Native,
        display_name: name.unwrap_or_else(|| default_name(&path, &info)),
        volume_id: info.volume_id.clone(),
        rel_path_key: PathKey::of(&rel_path).as_str().to_owned(),
        rel_path,
        status: root_repo::RootStatus::Online,
        follow_reparse_points: false,
        index_content: true,
        ai_cloud_allowed: false,
        last_full_scan_at: None,
        created_at: now,
        updated_at: now,
    };
    let volume = volume_row(&info, now);

    // The check and the insert share a transaction, so two requests cannot add overlapping roots.
    // Nothing has been written when the check fails.
    core.db
        .write(async |conn| {
            for other in root_repo::list(conn).await? {
                if let Some(error) = overlap(&root, &other, &path) {
                    return Ok(Err(error));
                }
            }
            if !volume_repo::update(conn, &volume).await? {
                volume_repo::insert(conn, &volume).await?;
            }
            root_repo::insert(conn, &root).await?;
            let details = json!({
                "action": "added",
                "root_id": root.root_id,
                "display_name": root.display_name,
            });
            audit::root_changed(conn, context, path.to_string(), details).await?;
            Ok(Ok(()))
        })
        .await
        .map_err(db_error)??;

    // Index in the background; a failure there is reported through events, not to the caller.
    core.index.add_root(root.clone()).await;

    let path = path.to_string();
    Ok(dto(root, &volume, path, RootStatus::Online, Some(&info)))
}

/// `roots.create_managed`: creates (or adopts an empty) folder and stores it as a managed root.
///
/// The folder is only ever created through [`ensure_dir_exists`]; nothing is deleted. System
/// folders, the NEXUS data folder, links in the path and overlaps with existing roots are refused.
/// An existing non-empty folder is `ALREADY_EXISTS`; an existing empty folder is adopted.
pub(crate) async fn create_managed(
    core: &Core,
    context: &RequestContext,
    params: RootsCreateManagedParams,
) -> Result<RootDto> {
    let name = params.display_name.as_deref().map(valid_name).transpose()?;
    let input = match params.path {
        Some(path) => path,
        None => default_managed_path()?,
    };
    let protected = core.protected.clone();
    let check = protected.clone();

    // Check the target before anything is created, so a forbidden folder is never touched.
    let prepared = blocking(move || prepare_managed(&input, &check)).await?;
    for other in all(core).await? {
        if let Some(error) = overlap(&prepared.root, &other, &prepared.path) {
            return Err(error);
        }
    }

    let prepared = blocking(move || finish_managed(prepared, &protected)).await?;

    let now = now_ms();
    let root = StorageRoot {
        root_id: RootId::new(),
        kind: root_repo::RootKind::Managed,
        display_name: name.unwrap_or_else(|| default_name(&prepared.path, &prepared.info)),
        volume_id: prepared.info.volume_id.clone(),
        rel_path_key: PathKey::of(&prepared.rel_path).as_str().to_owned(),
        rel_path: prepared.rel_path,
        status: root_repo::RootStatus::Online,
        follow_reparse_points: false,
        index_content: true,
        ai_cloud_allowed: false,
        last_full_scan_at: None,
        created_at: now,
        updated_at: now,
    };
    let volume = volume_row(&prepared.info, now);

    core.db
        .write(async |conn| {
            for other in root_repo::list(conn).await? {
                if let Some(error) = overlap(&root, &other, &prepared.path) {
                    return Ok(Err(error));
                }
            }
            if !volume_repo::update(conn, &volume).await? {
                volume_repo::insert(conn, &volume).await?;
            }
            root_repo::insert(conn, &root).await?;
            let details = json!({
                "action": "created_managed",
                "root_id": root.root_id,
                "display_name": root.display_name,
                "path": prepared.path.as_str(),
            });
            audit::root_changed(conn, context, prepared.path.to_string(), details).await?;
            Ok(Ok(()))
        })
        .await
        .map_err(db_error)??;

    core.index.add_root(root.clone()).await;

    let path = prepared.path.to_string();
    Ok(dto(
        root,
        &volume,
        path,
        RootStatus::Online,
        Some(&prepared.info),
    ))
}

/// The default managed folder, `%USERPROFILE%\NEXUS` (D-105).
fn default_managed_path() -> Result<String> {
    let profile = env::var("USERPROFILE")
        .map_err(|_| invalid("The user profile folder is unknown; pass an explicit path"))?;
    Ok(format!(r"{}\NEXUS", profile.trim_end_matches('\\')))
}

/// A managed folder that passed the path checks but may not exist yet.
struct ManagedTarget {
    /// The requested path as given (after normalization).
    path: NormalizedPath,
    /// The real path after resolving links. Used for checks and stored in the error details.
    expected: NormalizedPath,
    /// Whether the folder already existed.
    exists: bool,
    /// Volume and relative path of the expected folder, for the overlap check.
    info: VolumeInfo,
    rel_path: String,
    /// Draft root for the overlap check before the folder is created.
    root: StorageRoot,
}

/// Checks a requested managed folder without creating anything.
fn prepare_managed(input: &str, protected: &ProtectedFolders) -> Result<ManagedTarget> {
    let path = NormalizedPath::parse(input).map_err(|error| fs_error(error.into()))?;
    let text = path.as_str().to_owned();
    let drive = &text[..3];
    let components: Vec<&str> = text[3..]
        .split('\\')
        .filter(|name| !name.is_empty())
        .collect();
    if components.is_empty() {
        return Err(invalid("A drive root cannot be a managed folder"));
    }

    // The deepest existing ancestor tells us whether a link hides the real target.
    let mut existing = None;
    for length in (0..=components.len()).rev() {
        let candidate_text = if length == 0 {
            drive.to_owned()
        } else {
            format!("{drive}{}", components[..length].join("\\"))
        };
        let candidate =
            NormalizedPath::parse(&candidate_text).map_err(|error| fs_error(error.into()))?;
        if let Ok(canonical) = canonical_dir(&candidate) {
            existing = Some((length, candidate, canonical));
            break;
        }
    }
    let Some((length, candidate, canonical)) = existing else {
        return Err(root_offline());
    };
    if PathKey::from(&candidate) != PathKey::from(&canonical) {
        return Err(fs_error(FsError::ReparsePointDenied));
    }
    let expected = if length == components.len() {
        canonical
    } else {
        NormalizedPath::join_relative(&canonical, &components[length..].join("\\"))
            .map_err(|error| fs_error(error.into()))?
    };
    protected.check(&expected)?;

    let info = volume_for_path(&expected).map_err(|error| fs_error(error.into()))?;
    let rel_path = info
        .mount_points
        .iter()
        .filter_map(|mount_point| NormalizedPath::parse(mount_point).ok())
        .filter_map(|mount_point| expected.relative_to(&mount_point).map(String::from))
        .min_by_key(String::len)
        .ok_or_else(|| invalid("The drive of the folder is not supported"))?;
    let root = StorageRoot {
        root_id: RootId::new(),
        kind: root_repo::RootKind::Managed,
        display_name: String::new(),
        volume_id: info.volume_id.clone(),
        rel_path_key: PathKey::of(&rel_path).as_str().to_owned(),
        rel_path: rel_path.clone(),
        status: root_repo::RootStatus::Online,
        follow_reparse_points: false,
        index_content: true,
        ai_cloud_allowed: false,
        last_full_scan_at: None,
        created_at: 0,
        updated_at: 0,
    };
    Ok(ManagedTarget {
        path,
        expected,
        exists: length == components.len(),
        info,
        rel_path,
        root,
    })
}

/// Creates the folder when it is missing and rejects an existing folder that is not empty.
fn finish_managed(target: ManagedTarget, protected: &ProtectedFolders) -> Result<PreparedManaged> {
    let ManagedTarget {
        path,
        expected,
        exists,
        info,
        rel_path,
        ..
    } = target;
    if exists {
        let handle = RootHandle::open(&expected).map_err(fs_error)?;
        let dir = handle.scope("", Links::Deny).map_err(fs_error)?;
        let mut entries = read_dir(&dir).map_err(fs_error)?;
        if entries.next().is_some() {
            return Err(NexusError::new(
                ErrorCode::AlreadyExists,
                "The folder already exists and is not empty",
            )
            .with_details(json!({ "reason": "not_empty", "path": expected.as_str() })));
        }
        return Ok(PreparedManaged {
            path: expected,
            rel_path,
            info,
        });
    }

    ensure_dir_exists(&path).map_err(fs_error)?;
    let actual = canonical_dir(&path).map_err(fs_error)?;
    // A link that appeared between the check and the creation would lead elsewhere.
    if PathKey::from(&actual) != PathKey::from(&expected) {
        return Err(fs_error(FsError::ReparsePointDenied));
    }
    protected.check(&actual)?;
    let expected = actual;
    let (path, rel_path, info) = locate(expected.as_str(), protected)?;
    Ok(PreparedManaged {
        path,
        rel_path,
        info,
    })
}

/// A managed folder that exists and is ready for the database row.
struct PreparedManaged {
    path: NormalizedPath,
    rel_path: String,
    info: VolumeInfo,
}

/// `roots.update`
pub(crate) async fn update(
    core: &Core,
    context: &RequestContext,
    params: RootsUpdateParams,
) -> Result<RootDto> {
    // Changing the cloud-content switch is reserved for the desktop human (S7-03, SECURITY.md 8),
    // even though renaming a root stays open to every user principal.
    if params.ai_cloud_allowed.is_some() && context.principal != Principal::UserDesktop {
        return Err(
            permissions::deny(core, context, "roots.update", Some(params.root_id), None).await,
        );
    }
    let name = valid_name(&params.display_name)?;
    core.db
        .write(async |conn| {
            let Some(mut root) = root_repo::get(conn, params.root_id).await? else {
                return Ok(Err(not_found()));
            };
            let details = json!({
                "action": "renamed",
                "root_id": root.root_id,
                "from": root.display_name,
                "to": name,
            });
            root.display_name.clone_from(&name);
            if let Some(allowed) = params.ai_cloud_allowed {
                root.ai_cloud_allowed = allowed;
            }
            root.updated_at = now_ms();
            root_repo::update(conn, &root).await?;
            let volume = volume_repo::get(conn, &root.volume_id).await?;
            audit::root_changed(conn, context, last_path(&root, volume.as_ref()), details).await?;
            if let Some(allowed) = params.ai_cloud_allowed {
                audit::settings_changed(
                    conn,
                    context,
                    format!("roots.{}.ai_cloud_allowed", root.root_id),
                    json!(allowed),
                )
                .await?;
            }
            Ok(Ok(()))
        })
        .await
        .map_err(db_error)??;

    load(core)
        .await?
        .into_iter()
        .find(|root| root.root_id == params.root_id)
        .ok_or_else(not_found)
}

/// `roots.remove`: deletes database entries only, never files.
pub(crate) async fn remove(
    core: &Core,
    context: &RequestContext,
    params: RootsRemoveParams,
) -> Result<RootsRemoveResult> {
    let root_id = params.root_id;
    // Stop the watcher and a running scan before their rows disappear (S3-05).
    core.index.remove_root(root_id).await;
    let removed = core
        .db
        .write(async |conn| {
            let Some(root) = root_repo::get(conn, root_id).await? else {
                return Ok(Err(not_found()));
            };
            let volume = volume_repo::get(conn, &root.volume_id).await?;
            root_repo::delete(conn, root_id).await?;
            let details = json!({
                "action": "removed",
                "root_id": root_id,
                "display_name": root.display_name,
            });
            audit::root_changed(conn, context, last_path(&root, volume.as_ref()), details).await?;
            Ok(Ok(()))
        })
        .await
        .map_err(db_error)
        .and_then(|inner| inner);
    if let Err(error) = removed {
        // The rows still exist, so the root must not stay paused until the next start (S3-08).
        core.index.resume_root(root_id);
        return Err(error);
    }
    Ok(RootsRemoveResult { root_id })
}

/// `volumes.list`
pub(crate) async fn list_volumes() -> Result<VolumesListResult> {
    let mut volumes: Vec<_> = blocking(available_volumes)
        .await?
        .into_iter()
        // Recovery and boot partitions have no mount point and are of no use here.
        .filter(|volume| !volume.mount_points.is_empty())
        .map(|volume| VolumeDto {
            volume_id: volume.volume_id,
            label: volume.label,
            fs_type: wire_fs_type(stored_fs_type(volume.fs_type)),
            mount_points: volume.mount_points,
            is_removable: volume.is_removable,
            total_bytes: volume.total_bytes,
            free_bytes: volume.free_bytes,
        })
        .collect();
    volumes.sort_by(|a, b| a.mount_points.cmp(&b.mount_points));
    Ok(VolumesListResult { volumes })
}

/// Returns a stored root.
pub(crate) async fn find(core: &Core, root_id: RootId) -> Result<StorageRoot> {
    let mut conn = core.db.read().await.map_err(db_error)?;
    root_repo::get(&mut conn, root_id)
        .await
        .map_err(db_error)?
        .ok_or_else(not_found)
}

/// Returns all stored roots.
pub(crate) async fn all(core: &Core) -> Result<Vec<StorageRoot>> {
    let mut conn = core.db.read().await.map_err(db_error)?;
    root_repo::list(&mut conn).await.map_err(db_error)
}

/// Determines where a root is mounted at the moment. Blocks.
///
/// # Errors
/// Returns `ROOT_OFFLINE` if its volume is not available.
pub(crate) fn current_path(root: &StorageRoot) -> Result<NormalizedPath> {
    let info = volume_by_id(&root.volume_id).map_err(|error| {
        tracing::info!(root_id = %root.root_id, %error, "volume is not available");
        root_offline()
    })?;
    preferred_mount_point(&info)
        .and_then(|mount_point| absolute(mount_point, &root.rel_path))
        .ok_or_else(root_offline)
}

/// Reads all roots and determines their current path and availability.
async fn load(core: &Core) -> Result<Vec<RootDto>> {
    let (roots, volumes) = stored(core).await.map_err(db_error)?;
    if roots.is_empty() {
        return Ok(Vec::new());
    }

    let (roots, outdated) = blocking(move || {
        let available = available_volumes()?;
        let find = |id: &str| available.iter().find(|info| info.volume_id == id);
        let now = now_ms();
        let outdated: Vec<Volume> = volumes
            .iter()
            .filter_map(|old| {
                let new = volume_row(find(&old.volume_id)?, now);
                let recent = (0..LAST_SEEN_INTERVAL_MS).contains(&(now - old.last_seen_at));
                let same = *old == volume_row(find(&old.volume_id)?, old.last_seen_at);
                (!same || !recent).then_some(new)
            })
            .collect();
        let roots = roots
            .into_iter()
            .filter_map(|root| {
                // Always present, the database enforces the reference.
                let volume = volumes.iter().find(|v| v.volume_id == root.volume_id)?;
                let info = find(&root.volume_id);
                Some(current_state(root, volume, info))
            })
            .collect();
        Ok((roots, outdated))
    })
    .await?;

    if !core.is_readonly() && !outdated.is_empty() {
        core.db
            .write(async |conn| {
                for volume in &outdated {
                    volume_repo::update(conn, volume).await?;
                }
                Ok(())
            })
            .await
            .map_err(db_error)?;
    }
    Ok(roots)
}

async fn stored(core: &Core) -> nexus_db::Result<(Vec<StorageRoot>, Vec<Volume>)> {
    let mut conn = core.db.read().await?;
    // In this order: a root that is added in between is missing, but never without its volume.
    let roots = root_repo::list(&mut conn).await?;
    let volumes = volume_repo::list(&mut conn).await?;
    Ok((roots, volumes))
}

fn current_state(root: StorageRoot, stored: &Volume, info: Option<&VolumeInfo>) -> RootDto {
    let mounted = info.and_then(|info| {
        let path = absolute(preferred_mount_point(info)?, &root.rel_path)?;
        Some((info, path))
    });
    let Some((info, path)) = mounted else {
        let path = last_path(&root, Some(stored));
        return dto(root, stored, path, RootStatus::Offline, None);
    };
    let status = match RootHandle::open(&path) {
        Ok(_) => RootStatus::Online,
        Err(error) => {
            tracing::warn!(%path, ?error, "storage root cannot be opened");
            RootStatus::Error
        }
    };
    let volume = volume_row(info, stored.last_seen_at);
    dto(root, &volume, path.to_string(), status, Some(info))
}

fn dto(
    root: StorageRoot,
    volume: &Volume,
    path: String,
    status: RootStatus,
    info: Option<&VolumeInfo>,
) -> RootDto {
    RootDto {
        root_id: root.root_id,
        kind: match root.kind {
            root_repo::RootKind::Native => RootKind::Native,
            root_repo::RootKind::Managed => RootKind::Managed,
        },
        display_name: root.display_name,
        path,
        volume_label: volume.label.clone(),
        fs_type: wire_fs_type(volume.fs_type),
        status,
        free_bytes: info.map(|info| info.free_bytes),
        total_bytes: info.map(|info| info.total_bytes),
        ai_cloud_allowed: root.ai_cloud_allowed,
        created_at: root.created_at,
    }
}

/// Validates the folder for a new root and splits its path into volume and relative path.
fn locate(
    input: &str,
    protected: &ProtectedFolders,
) -> Result<(NormalizedPath, String, VolumeInfo)> {
    let path = NormalizedPath::parse(input).map_err(|error| fs_error(error.into()))?;
    // Links are resolved first. Otherwise a link could hide a system folder or an overlap, and
    // the volume would not match the path.
    let path = canonical_dir(&path).map_err(fs_error)?;
    protected.check(&path)?;
    let info = volume_for_path(&path).map_err(|error| fs_error(error.into()))?;
    let rel_path = info
        .mount_points
        .iter()
        .filter_map(|mount_point| NormalizedPath::parse(mount_point).ok())
        .filter_map(|mount_point| path.relative_to(&mount_point).map(String::from))
        .min_by_key(String::len)
        .ok_or_else(|| invalid("The drive of the folder is not supported"))?;
    Ok((path, rel_path, info))
}

fn overlap(new: &StorageRoot, other: &StorageRoot, path: &NormalizedPath) -> Option<NexusError> {
    if new.volume_id != other.volume_id {
        return None;
    }
    let (new_key, other_key) = (&new.rel_path_key, &other.rel_path_key);
    let (reason, message) = if new_key == other_key {
        ("already_added", "The folder is already a storage root")
    } else if contains(new_key, other_key) || contains(other_key, new_key) {
        (
            "overlaps_root",
            "The folder overlaps with an existing storage root",
        )
    } else {
        return None;
    };
    Some(invalid(message).with_details(json!({
        "reason": reason,
        "root_id": other.root_id,
        "path": path.as_str(),
    })))
}

/// Whether the folder `inner` is below `outer`. Both are keys relative to the same volume.
fn contains(outer: &str, inner: &str) -> bool {
    outer.is_empty()
        || inner
            .strip_prefix(outer)
            .is_some_and(|rest| rest.starts_with('\\'))
}

fn valid_name(name: &str) -> Result<String> {
    let name = name.trim();
    let length = name.chars().count();
    if length == 0 || length > MAX_NAME_LENGTH || name.chars().any(char::is_control) {
        return Err(invalid(
            "The name must have 1 to 100 characters and no control characters",
        ));
    }
    Ok(name.to_owned())
}

/// The name of the folder. For a whole drive its label, or the drive letter.
fn default_name(path: &NormalizedPath, info: &VolumeInfo) -> String {
    let text = path.as_str().trim_end_matches('\\');
    let name = match text.rsplit_once('\\') {
        Some((_, name)) => name,
        None => info.label.as_deref().unwrap_or(text),
    };
    name.chars().take(MAX_NAME_LENGTH).collect()
}

/// Drive letters are preferred over folders.
fn preferred_mount_point(info: &VolumeInfo) -> Option<&str> {
    info.mount_points
        .iter()
        .map(String::as_str)
        .min_by_key(|mount_point| mount_point.len())
}

fn absolute(mount_point: &str, rel_path: &str) -> Option<NormalizedPath> {
    let mount_point = NormalizedPath::parse(mount_point).ok()?;
    NormalizedPath::join_relative(&mount_point, rel_path).ok()
}

/// Last known path of a root, for display and the audit log.
fn last_path(root: &StorageRoot, volume: Option<&Volume>) -> String {
    volume
        .and_then(|volume| volume.last_mount_point.as_deref())
        .and_then(|mount_point| absolute(mount_point, &root.rel_path))
        .map_or_else(
            || format!("{}{}", root.volume_id, root.rel_path),
            |path| path.to_string(),
        )
}

fn available_volumes() -> Result<Vec<VolumeInfo>> {
    nexus_filesystem::list_volumes().map_err(|error| fs_error(error.into()))
}

fn volume_row(info: &VolumeInfo, last_seen_at: i64) -> Volume {
    Volume {
        volume_id: info.volume_id.clone(),
        serial: i64::from(info.serial),
        fs_type: stored_fs_type(info.fs_type),
        label: info.label.clone(),
        last_mount_point: preferred_mount_point(info).map(String::from),
        supports_file_ids: info.supports_file_ids,
        is_removable: info.is_removable,
        last_seen_at,
    }
}

const fn stored_fs_type(fs_type: DiskFsType) -> volume_repo::FsType {
    match fs_type {
        DiskFsType::Ntfs => volume_repo::FsType::Ntfs,
        DiskFsType::Refs => volume_repo::FsType::Refs,
        DiskFsType::ExFat => volume_repo::FsType::ExFat,
        DiskFsType::Fat32 => volume_repo::FsType::Fat32,
        DiskFsType::Other => volume_repo::FsType::Other,
    }
}

const fn wire_fs_type(fs_type: volume_repo::FsType) -> FsType {
    match fs_type {
        volume_repo::FsType::Ntfs => FsType::Ntfs,
        volume_repo::FsType::Refs => FsType::Refs,
        volume_repo::FsType::ExFat => FsType::ExFat,
        volume_repo::FsType::Fat32 => FsType::Fat32,
        volume_repo::FsType::Other => FsType::Other,
    }
}

fn invalid(message: &str) -> NexusError {
    NexusError::new(ErrorCode::InvalidArgument, message)
}

fn not_found() -> NexusError {
    NexusError::new(ErrorCode::NotFound, "The storage root does not exist")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn containment_respects_folder_names() {
        assert!(contains("", "PROJECTS"));
        assert!(contains("PROJECTS", r"PROJECTS\A"));
        assert!(!contains("PROJECTS", "PROJECTS2"));
        assert!(!contains(r"PROJECTS\A", "PROJECTS"));
    }

    #[test]
    fn names_are_trimmed_and_limited() {
        assert_eq!(valid_name("  Projekte ä ").unwrap(), "Projekte ä");
        assert!(valid_name(&"ä".repeat(100)).is_ok());
        for name in ["", "   ", "a\nb", &"a".repeat(101)] {
            let error = valid_name(name).unwrap_err();
            assert_eq!(error.code, ErrorCode::InvalidArgument, "{name:?}");
        }
    }

    #[test]
    fn default_name_is_the_folder_or_the_drive() {
        let mut info = VolumeInfo {
            volume_id: String::new(),
            serial: 0,
            fs_type: DiskFsType::Ntfs,
            label: Some("Data".to_owned()),
            mount_points: vec![r"D:\".to_owned()],
            supports_file_ids: true,
            is_removable: false,
            total_bytes: 0,
            free_bytes: 0,
        };
        let name = |path: &str, info: &VolumeInfo| {
            default_name(&NormalizedPath::parse(path).unwrap(), info)
        };
        assert_eq!(name(r"D:\a\Projects", &info), "Projects");
        assert_eq!(name(r"D:\", &info), "Data");
        assert_eq!(name(&format!(r"D:\{}", "x".repeat(200)), &info).len(), 100);
        info.label = None;
        assert_eq!(name(r"D:\", &info), "D:");
    }

    #[tokio::test]
    async fn a_failed_remove_releases_the_paused_root() {
        use crate::{ClientInfo, CoreConfig, Principal, RequestContext};
        use nexus_protocol::SessionId;

        let temp = tempfile::tempdir().unwrap();
        let core = Core::start(
            CoreConfig::new("0.1.0-test", temp.path().join("data")),
            crate::memory_store(),
        )
        .await
        .unwrap();
        let context = RequestContext::new(
            Principal::UserDesktop,
            SessionId::new(),
            ClientInfo::new("roots-test", "0.0.0"),
        );
        let root_id = RootId::new();

        let result = remove(&core, &context, RootsRemoveParams { root_id }).await;

        assert!(result.is_err(), "removing an unknown root fails");
        assert!(
            !core.index.is_paused(root_id),
            "a failed remove must not keep the root paused"
        );

        core.shutdown().await;
        temp.close().unwrap();
    }
}
