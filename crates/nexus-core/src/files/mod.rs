//! Reading access to files and folders, directly from disk.

pub(crate) mod list;
mod text;
pub(crate) mod write;

use std::collections::HashMap;

use nexus_db::repo::entries::{
    self, ChildFilter, EntryKind as DbEntryKind, EntrySort, IndexState, SortOrder as DbSortOrder,
};
use nexus_db::repo::roots::StorageRoot;
use nexus_db::repo::scans;
use nexus_db::repo::{tags as tag_repo, ui as ui_repo};
use nexus_filesystem::{
    Blake3Hash, EntryKind, FsError, Links, NormalizedPath, PathError, PathKey, RootHandle,
    ScopedPath, hash_bytes, hash_file, open_with_default_app, read_dir, read_range, stat,
    volume_by_id,
};
use nexus_protocol::{
    ErrorCode, FileEntryDto, FileFilter, FileKind, FileMetadataDto, FileSort,
    FilesGetMetadataParams, FilesListParams, FilesListResult, FilesOpenExternalParams,
    FilesOpenExternalResult, FilesReadParams, FilesReadResult, NexusError, PathRef, ReadEncoding,
    SortOrder, TagDto, UiColor,
};

use crate::context::RequestContext;
use crate::error::{Result, blocking, db_error, fs_error};
use crate::permissions::{Permission, authorize, denied};
use crate::{Core, roots};

const DEFAULT_LIMIT: u32 = 200;
const MAX_LIMIT: u32 = 1000;
const DEFAULT_READ: u64 = 1024 * 1024;
/// Leaves room for Base64 within the limit of 16 MiB per message.
const MAX_READ: u64 = 8 * 1024 * 1024;
const ATTRIBUTE_READ_ONLY: u32 = 0x1;
const ATTRIBUTE_HIDDEN: u32 = 0x2;

/// `files.list`
pub(crate) async fn list(
    core: &Core,
    context: &RequestContext,
    params: FilesListParams,
) -> Result<FilesListResult> {
    let limit = params.limit.unwrap_or(DEFAULT_LIMIT);
    if !(1..=MAX_LIMIT).contains(&limit) {
        return Err(invalid("The limit must be between 1 and 1000"));
    }
    authorize(context, params.root_id, Permission::Read)?;
    let root = roots::find(core, params.root_id).await?;

    // A completed scan makes the index the source for this folder. It is never mixed with the
    // file system: changes arrive through the watcher (DATABASE.md 11, S3-07). Sorting, filtering
    // and paging happen in SQL, so only one page of a large folder is read (D-137).
    if let Some((folder_rel, folder_id, fresh_at)) =
        indexed_folder(core, &root, &params.rel_path).await?
    {
        let filter = child_filter(&params.filter);
        let after = params
            .cursor
            .as_deref()
            .map(|text| list::parse_cursor(text, params.sort, params.order))
            .transpose()?
            .map(|key| key.child_cursor());
        let page = {
            let mut conn = core.db.read().await.map_err(db_error)?;
            entries::page_children(
                &mut conn,
                folder_id,
                entry_sort(params.sort),
                db_sort_order(params.order),
                &filter,
                after.as_ref(),
                limit,
            )
            .await
            .map_err(db_error)?
        };
        let next_cursor = match page.entries.last() {
            Some(last) if page.has_more => {
                Some(list::cursor_from_entry(last, params.sort, params.order)?)
            }
            _ => None,
        };
        let ui = entry_ui(
            core,
            page.entries
                .iter()
                .map(|row| row.entry_id)
                .collect::<Vec<_>>(),
        )
        .await?;
        let items = page
            .entries
            .into_iter()
            .map(|row| {
                let entry = row.entry;
                let uid = entry.uid;
                let attributes = u32::try_from(entry.attributes).unwrap_or(u32::MAX);
                let (tags, color) = ui.get(&row.entry_id).cloned().unwrap_or_default();
                FileEntryDto {
                    rel_path: if folder_rel.is_empty() {
                        entry.name.clone()
                    } else {
                        format!("{folder_rel}\\{}", entry.name)
                    },
                    uid: Some(uid),
                    name: entry.name,
                    kind: list::stored_file_kind(entry.kind),
                    size: entry.size.and_then(|size| u64::try_from(size).ok()),
                    created_at: entry.created_at,
                    modified_at: entry.modified_at,
                    hidden: attributes & ATTRIBUTE_HIDDEN != 0,
                    read_only: attributes & ATTRIBUTE_READ_ONLY != 0,
                    tags,
                    color,
                }
            })
            .collect();
        return Ok(FilesListResult {
            items,
            next_cursor,
            folders: page.folders,
            files: page.files,
            skipped: 0,
            index_fresh_at: Some(fresh_at),
        });
    }

    blocking(move || {
        let (root, dir) = open(&root, &params.rel_path)?;
        let parent = relative(&root, &dir)?;
        let mut skipped = 0;
        let mut failure = None;
        let entries = read_dir(&dir)
            .map_err(fs_error)?
            .map_while(|entry| match entry {
                Ok(entry) => Some(Some(entry)),
                Err(FsError::NameNotUnicode) => {
                    skipped += 1;
                    Some(None)
                }
                Err(error) => {
                    failure = Some(error);
                    None
                }
            })
            .flatten();
        let page = list::page(
            entries,
            &params.filter,
            (params.sort, params.order),
            limit as usize,
            params.cursor.as_deref(),
        )?;
        // An incomplete listing must not look like a complete one.
        if let Some(error) = failure {
            return Err(fs_error(error));
        }
        let items = page.entries.into_iter().map(|entry| FileEntryDto {
            rel_path: if parent.is_empty() {
                entry.name.clone()
            } else {
                format!("{parent}\\{}", entry.name)
            },
            uid: None,
            name: entry.name,
            kind: list::file_kind(entry.kind),
            size: entry.size,
            created_at: entry.created_at,
            modified_at: entry.modified_at,
            hidden: entry.attributes & ATTRIBUTE_HIDDEN != 0,
            read_only: entry.attributes & ATTRIBUTE_READ_ONLY != 0,
            tags: Vec::new(),
            color: None,
        });
        Ok(FilesListResult {
            items: items.collect(),
            next_cursor: page.next_cursor,
            folders: page.folders,
            files: page.files,
            skipped,
            index_fresh_at: None,
        })
    })
    .await
}

/// Reads one folder from the index if it is trustworthy.
///
/// The root's volume must still be present, at least one scan must have finished and the folder
/// entry must be `ok`. Otherwise the caller lists the folder directly from the file system.
async fn indexed_folder(
    core: &Core,
    root: &StorageRoot,
    rel_path: &str,
) -> Result<Option<(String, i64, i64)>> {
    let volume_id = root.volume_id.clone();
    let present = blocking(move || Ok(volume_by_id(&volume_id).is_ok())).await?;
    if !present {
        return Ok(None);
    }
    let mut conn = core.db.read().await.map_err(db_error)?;
    let Some(fresh_at) = scans::last_succeeded_at(&mut conn, root.root_id)
        .await
        .map_err(db_error)?
    else {
        return Ok(None);
    };
    let Some(folder) = entries::get_by_rel_path(&mut conn, root.root_id, &rel_path_key(rel_path))
        .await
        .map_err(db_error)?
    else {
        return Ok(None);
    };
    if folder.entry.kind != DbEntryKind::Dir || folder.entry.index_state != IndexState::Ok {
        return Ok(None);
    }
    Ok(Some((
        folder.entry.rel_path.clone(),
        folder.entry_id,
        fresh_at,
    )))
}

/// Case-insensitive key of a path relative to the root, as the scanner stores it.
pub(crate) fn rel_path_key(rel_path: &str) -> String {
    let normalized = rel_path.replace('/', "\\");
    PathKey::of(normalized.trim_matches('\\'))
        .as_str()
        .to_owned()
}

/// Converts the protocol filter into the form that the database compares.
fn child_filter(filter: &FileFilter) -> ChildFilter {
    ChildFilter {
        kinds: filter.kind.map(|kind| match kind {
            FileKind::Folder => vec![DbEntryKind::Dir],
            FileKind::File => vec![DbEntryKind::File],
            FileKind::Link => vec![
                DbEntryKind::Symlink,
                DbEntryKind::Junction,
                DbEntryKind::ReparseOther,
            ],
        }),
        extensions: filter
            .ext
            .iter()
            .map(|ext| ext.strip_prefix('.').unwrap_or(ext).to_lowercase())
            .collect(),
    }
}

fn entry_sort(sort: FileSort) -> EntrySort {
    match sort {
        FileSort::Name => EntrySort::Name,
        FileSort::Modified => EntrySort::Modified,
        FileSort::Size => EntrySort::Size,
        FileSort::Kind => EntrySort::Kind,
    }
}

fn db_sort_order(order: SortOrder) -> DbSortOrder {
    match order {
        SortOrder::Asc => DbSortOrder::Asc,
        SortOrder::Desc => DbSortOrder::Desc,
    }
}

/// `files.get_metadata`
pub(crate) async fn get_metadata(
    core: &Core,
    context: &RequestContext,
    params: FilesGetMetadataParams,
) -> Result<FileMetadataDto> {
    let (root, rel_path) = locate(core, context, params.target).await?;
    let root_id = root.root_id;
    let key = rel_path_key(&rel_path);
    let mut metadata = blocking(move || {
        let (root, file) = open(&root, &rel_path)?;
        let metadata = stat(&file).map_err(fs_error)?;
        let content_hash = if params.include_hash && metadata.kind == EntryKind::File {
            Some(hash_text(hash_file(&file).map_err(fs_error)?))
        } else {
            None
        };
        let path = file.path().as_str();
        let name = match path.rsplit_once('\\') {
            Some((_, name)) if !name.is_empty() => name,
            _ => path,
        };
        Ok(FileMetadataDto {
            root_id,
            path: path.to_owned(),
            entry: FileEntryDto {
                name: name.to_owned(),
                rel_path: relative(&root, &file)?,
                uid: None,
                kind: list::file_kind(metadata.kind),
                size: metadata.size,
                created_at: metadata.created_at,
                modified_at: metadata.modified_at,
                hidden: metadata.attributes & ATTRIBUTE_HIDDEN != 0,
                read_only: metadata.attributes & ATTRIBUTE_READ_ONLY != 0,
                tags: Vec::new(),
                color: None,
            },
            link_count: metadata.link_count,
            content_hash,
        })
    })
    .await?;

    // Tags and the colour live in the index; a file that is not indexed has none yet.
    let entry_id = {
        let mut conn = core.db.read().await.map_err(db_error)?;
        entries::get_by_rel_path(&mut conn, root_id, &key)
            .await
            .map_err(db_error)?
            .map(|entry| entry.entry_id)
    };
    if let Some(entry_id) = entry_id {
        let ui = entry_ui(core, vec![entry_id]).await?;
        if let Some((tags, color)) = ui.get(&entry_id) {
            metadata.entry.tags.clone_from(tags);
            metadata.entry.color = *color;
        }
    }
    Ok(metadata)
}

/// Loads tags and colours of several entries in two queries.
///
/// The result maps every entry that has at least one tag or a colour.
async fn entry_ui(
    core: &Core,
    entry_ids: Vec<i64>,
) -> Result<HashMap<i64, (Vec<TagDto>, Option<UiColor>)>> {
    let mut result: HashMap<i64, (Vec<TagDto>, Option<UiColor>)> = HashMap::new();
    if entry_ids.is_empty() {
        return Ok(result);
    }
    let mut conn = core.db.read().await.map_err(db_error)?;
    let tags = tag_repo::of_entries(&mut conn, &entry_ids)
        .await
        .map_err(db_error)?;
    for entry_tag in tags {
        result
            .entry(entry_tag.entry_id)
            .or_default()
            .0
            .push(TagDto {
                tag_id: entry_tag.tag.tag_id,
                name: entry_tag.tag.name,
                color: entry_tag.tag.color,
            });
    }
    let colors = ui_repo::colors_of(&mut conn, &entry_ids)
        .await
        .map_err(db_error)?;
    for (entry_id, color) in colors {
        result.entry(entry_id).or_default().1 = Some(crate::ui::ui_color(color));
    }
    Ok(result)
}

/// `files.read`
pub(crate) async fn read(
    core: &Core,
    context: &RequestContext,
    params: FilesReadParams,
) -> Result<FilesReadResult> {
    let max_bytes = params.max_bytes.unwrap_or(DEFAULT_READ);
    if max_bytes < text::MAX_CHARACTER {
        return Err(invalid("At least 4 bytes must be read"));
    }
    if max_bytes > MAX_READ {
        return Err(NexusError::new(
            ErrorCode::TooLarge,
            "At most 8 MiB can be read at once",
        ));
    }
    let max_bytes = usize::try_from(max_bytes).map_err(|_| invalid("The size is too large"))?;
    let offset = params.offset;
    let (root, rel_path) = locate(core, context, params.target).await?;
    blocking(move || {
        let (_root, file) = open(&root, &rel_path)?;
        let part = read_range(&file, offset, max_bytes).map_err(fs_error)?;
        let head = if offset > 0 && params.encoding == ReadEncoding::Auto {
            read_range(&file, 0, 2).map_err(fs_error)?.bytes
        } else {
            part.bytes.iter().copied().take(2).collect()
        };
        let decoded = text::decode(
            &text::Part {
                bytes: &part.bytes,
                offset,
                is_last: !part.truncated,
                head: &head,
            },
            params.encoding,
        )?;
        let next_offset = offset.saturating_add(decoded.consumed as u64);
        Ok(FilesReadResult {
            content: decoded.content,
            encoding: decoded.encoding,
            next_offset,
            total_size: part.total_size,
            truncated: next_offset < part.total_size,
            hash: (offset == 0 && !part.truncated).then(|| hash_text(hash_bytes(&part.bytes))),
        })
    })
    .await
}

/// `files.open_external`. The dispatcher only lets the user in.
pub(crate) async fn open_external(
    core: &Core,
    context: &RequestContext,
    params: FilesOpenExternalParams,
) -> Result<FilesOpenExternalResult> {
    let (root, rel_path) = locate(core, context, params.target).await?;
    blocking(move || {
        let (_root, file) = open(&root, &rel_path)?;
        open_with_default_app(&file).map_err(fs_error)
    })
    .await?;
    Ok(FilesOpenExternalResult {})
}

/// Finds the storage root of a reference and checks the permission to read in it.
pub(crate) async fn locate(
    core: &Core,
    context: &RequestContext,
    target: PathRef,
) -> Result<(StorageRoot, String)> {
    locate_with(core, context, target, Permission::Read).await
}

/// Finds the storage root of a reference and checks one permission in it.
pub(crate) async fn locate_with(
    core: &Core,
    context: &RequestContext,
    target: PathRef,
    permission: Permission,
) -> Result<(StorageRoot, String)> {
    match target {
        PathRef::FileId { .. } => Err(invalid(
            "References by file_id are not available yet; use path or root_id",
        )),
        PathRef::Root { root_id, rel_path } => {
            authorize(context, root_id, permission)?;
            Ok((roots::find(core, root_id).await?, rel_path))
        }
        PathRef::Path { path } => {
            let path = NormalizedPath::parse(&path).map_err(|error| fs_error(error.into()))?;
            let mut roots = roots::all(core).await?;
            roots.retain(|root| authorize(context, root.root_id, permission).is_ok());
            // Otherwise the error would tell which folders are storage roots.
            if roots.is_empty() && !context.principal.is_user() {
                return Err(denied());
            }
            blocking(move || {
                roots
                    .into_iter()
                    .find_map(|root| {
                        let current = roots::current_path(&root).ok()?;
                        let rel_path = path.relative_to(&current)?.to_owned();
                        Some((root, rel_path))
                    })
                    .ok_or_else(|| fs_error(PathError::OutsideRoot.into()))
            })
            .await
        }
    }
}

/// Opens an object inside a storage root. Links are only followed within the same root, and only
/// if this was enabled for it.
fn open(root: &StorageRoot, rel_path: &str) -> Result<(RootHandle, ScopedPath)> {
    let links = if root.follow_reparse_points {
        Links::FollowInto(&[])
    } else {
        Links::Deny
    };
    let root = RootHandle::open(&roots::current_path(root)?).map_err(fs_error)?;
    let object = root.scope(rel_path, links).map_err(fs_error)?;
    Ok((root, object))
}

/// Path below the root in its real spelling.
fn relative(root: &RootHandle, object: &ScopedPath) -> Result<String> {
    object
        .path()
        .relative_to(root.path())
        .map(String::from)
        .ok_or_else(|| fs_error(PathError::OutsideRoot.into()))
}

fn hash_text(hash: Blake3Hash) -> String {
    format!("blake3:{}", hash.to_hex())
}

fn invalid(message: &str) -> NexusError {
    NexusError::new(ErrorCode::InvalidArgument, message)
}
