//! `ui.*`: folder colours, pins and recently opened entries (D-138, DATABASE.md 6.20).
//!
//! These methods change only NEXUS data. They are reserved for the user and never touch a file.

use nexus_db::repo::entries::{self, FileEntry};
use nexus_db::repo::ui::{self as repo, AppearanceColor, PinPlacement as DbPlacement};
use nexus_protocol::{
    ErrorCode, FileId, FileKind, NexusError, PathRef, PinPlacement, PinnedEntryDto, RecentEntryDto,
    UiAppearanceSetParams, UiAppearanceSetResult, UiColor, UiPinsAddParams, UiPinsAddResult,
    UiPinsListParams, UiPinsListResult, UiPinsRemoveParams, UiPinsRemoveResult,
    UiPinsReorderParams, UiPinsReorderResult, UiRecentListParams, UiRecentListResult,
    UiRecentTouchParams, UiRecentTouchResult,
};
use serde_json::json;

use crate::Core;
use crate::audit;
use crate::context::RequestContext;
use crate::error::{Result, db_error};
use crate::files;
use crate::permissions::{self, Permission};

/// Default number of entries that `ui.recent.list` returns.
const DEFAULT_RECENT: u32 = 20;
/// Largest number of entries that `ui.recent.list` returns.
const MAX_RECENT: u32 = 200;

/// Finds an entry of the index by any [`PathRef`] and checks the read permission.
///
/// Returns `NOT_FOUND` with `details.reason = "not_indexed"` when the path is not in the index.
pub(crate) async fn entry_of(
    core: &Core,
    context: &RequestContext,
    target: PathRef,
    method: &'static str,
) -> Result<FileEntry> {
    match target {
        PathRef::FileId { file_id } => {
            let mut conn = core.db.read().await.map_err(db_error)?;
            let entry = entries::get_by_uid(&mut conn, file_id)
                .await
                .map_err(db_error)?
                .ok_or_else(not_indexed)?;
            drop(conn);
            permissions::require(core, context, method, entry.entry.root_id, Permission::Read)
                .await?;
            Ok(entry)
        }
        other => {
            let (root, rel_path) =
                files::locate(core, context, other, method, Permission::Read).await?;
            let key = files::rel_path_key(&rel_path);
            let mut conn = core.db.read().await.map_err(db_error)?;
            entries::get_by_rel_path(&mut conn, root.root_id, &key)
                .await
                .map_err(db_error)?
                .ok_or_else(not_indexed)
        }
    }
}

/// `NOT_FOUND` for a target that exists on disk but not in the index.
pub(crate) fn not_indexed() -> NexusError {
    NexusError::new(ErrorCode::NotFound, "The entry is not in the index")
        .with_details(json!({ "reason": "not_indexed" }))
}

/// `ui.appearance.set`
pub(crate) async fn appearance_set(
    core: &Core,
    context: &RequestContext,
    params: UiAppearanceSetParams,
) -> Result<UiAppearanceSetResult> {
    let entry = entry_of(core, context, params.target, "ui.appearance.set").await?;
    let color = protocol_color(params.color);
    let entry_id = entry.entry_id;
    core.db
        .write(async |conn| {
            if params.color == UiColor::Grey {
                repo::clear_color(conn, entry_id).await?;
            } else {
                repo::set_color(conn, entry_id, color, audit::now_ms()).await?;
            }
            audit::ui_changed(
                conn,
                context,
                "ui.appearance.set".to_owned(),
                json!({ "entry_id": entry_id, "color": format_color(params.color) }),
            )
            .await?;
            Ok(())
        })
        .await
        .map_err(db_error)?;
    Ok(UiAppearanceSetResult {
        color: params.color,
    })
}

/// `ui.pins.list`
pub(crate) async fn pins_list(
    core: &Core,
    _context: &RequestContext,
    _params: UiPinsListParams,
) -> Result<UiPinsListResult> {
    let mut conn = core.db.read().await.map_err(db_error)?;
    let rows = repo::pin_rows(&mut conn, None).await.map_err(db_error)?;
    let mut pins = Vec::with_capacity(rows.len());
    for (entry_id, placement) in rows {
        if let Some(entry) = entries::get(&mut conn, entry_id).await.map_err(db_error)? {
            pins.push(pinned_dto(&entry, placement));
        }
    }
    Ok(UiPinsListResult { pins })
}

/// `ui.pins.add`
pub(crate) async fn pins_add(
    core: &Core,
    context: &RequestContext,
    params: UiPinsAddParams,
) -> Result<UiPinsAddResult> {
    let entry = entry_of(core, context, params.target, "ui.pins.add").await?;
    let entry_id = entry.entry_id;
    let placement = db_placement(params.placement);
    core.db
        .write(async |conn| {
            repo::pin(conn, entry_id, placement, audit::now_ms()).await?;
            audit::ui_changed(
                conn,
                context,
                "ui.pins.add".to_owned(),
                json!({ "entry_id": entry_id, "placement": params.placement }),
            )
            .await?;
            Ok(())
        })
        .await
        .map_err(db_error)?;
    Ok(UiPinsAddResult {
        pin: pinned_dto(&entry, placement),
    })
}

/// `ui.pins.remove`
pub(crate) async fn pins_remove(
    core: &Core,
    context: &RequestContext,
    params: UiPinsRemoveParams,
) -> Result<UiPinsRemoveResult> {
    let entry = entry_of(core, context, params.target, "ui.pins.remove").await?;
    let entry_id = entry.entry_id;
    let removed = core
        .db
        .write(async |conn| {
            let removed = repo::unpin(conn, entry_id).await?;
            if removed {
                audit::ui_changed(
                    conn,
                    context,
                    "ui.pins.remove".to_owned(),
                    json!({ "entry_id": entry_id }),
                )
                .await?;
            }
            Ok(removed)
        })
        .await
        .map_err(db_error)?;
    Ok(UiPinsRemoveResult { removed })
}

/// `ui.pins.reorder`
pub(crate) async fn pins_reorder(
    core: &Core,
    context: &RequestContext,
    params: UiPinsReorderParams,
) -> Result<UiPinsReorderResult> {
    let mut conn = core.db.read().await.map_err(db_error)?;
    let mut entry_ids = Vec::with_capacity(params.entry_ids.len());
    for file_id in &params.entry_ids {
        if let Some(entry) = entries::get_by_uid(&mut conn, *file_id)
            .await
            .map_err(db_error)?
        {
            entry_ids.push(entry.entry_id);
        }
    }
    drop(conn);
    core.db
        .write(async |conn| {
            repo::set_pin_order(conn, &entry_ids).await?;
            audit::ui_changed(
                conn,
                context,
                "ui.pins.reorder".to_owned(),
                json!({ "entry_ids": params.entry_ids.iter().map(FileId::to_string).collect::<Vec<_>>() }),
            )
            .await?;
            Ok(())
        })
        .await
        .map_err(db_error)?;
    let list = pins_list(core, context, UiPinsListParams {}).await?;
    Ok(UiPinsReorderResult { pins: list.pins })
}

/// `ui.recent.list`
pub(crate) async fn recent_list(
    core: &Core,
    _context: &RequestContext,
    params: UiRecentListParams,
) -> Result<UiRecentListResult> {
    let limit = params.limit.unwrap_or(DEFAULT_RECENT);
    if !(1..=MAX_RECENT).contains(&limit) {
        return Err(NexusError::new(
            ErrorCode::InvalidArgument,
            "The limit must be between 1 and 200",
        ));
    }
    let mut conn = core.db.read().await.map_err(db_error)?;
    let rows = repo::recent_rows(&mut conn, limit)
        .await
        .map_err(db_error)?;
    let mut entries = Vec::with_capacity(rows.len());
    for (entry_id, opened_at, open_count) in rows {
        if let Some(entry) = entries::get(&mut conn, entry_id).await.map_err(db_error)? {
            entries.push(RecentEntryDto {
                root_id: entry.entry.root_id,
                rel_path: entry.entry.rel_path,
                name: entry.entry.name,
                kind: file_kind(entry.entry.kind),
                opened_at,
                open_count: u64::try_from(open_count).unwrap_or(0),
            });
        }
    }
    Ok(UiRecentListResult { entries })
}

/// `ui.recent.touch`
pub(crate) async fn recent_touch(
    core: &Core,
    context: &RequestContext,
    params: UiRecentTouchParams,
) -> Result<UiRecentTouchResult> {
    let entry = entry_of(core, context, params.target, "ui.recent.touch").await?;
    let entry_id = entry.entry_id;
    let opened_at = audit::now_ms();
    core.db
        .write(async |conn| {
            repo::touch_recent(conn, entry_id, opened_at).await?;
            audit::ui_changed(
                conn,
                context,
                "ui.recent.touch".to_owned(),
                json!({ "entry_id": entry_id }),
            )
            .await?;
            Ok(())
        })
        .await
        .map_err(db_error)?;
    Ok(UiRecentTouchResult { opened_at })
}

/// Converts a stored colour into the protocol type.
pub(crate) const fn ui_color(color: AppearanceColor) -> UiColor {
    match color {
        AppearanceColor::Grey => UiColor::Grey,
        AppearanceColor::Red => UiColor::Red,
        AppearanceColor::Blue => UiColor::Blue,
        AppearanceColor::Green => UiColor::Green,
        AppearanceColor::Yellow => UiColor::Yellow,
    }
}

fn protocol_color(color: UiColor) -> AppearanceColor {
    match color {
        UiColor::Grey => AppearanceColor::Grey,
        UiColor::Red => AppearanceColor::Red,
        UiColor::Blue => AppearanceColor::Blue,
        UiColor::Green => AppearanceColor::Green,
        UiColor::Yellow => AppearanceColor::Yellow,
    }
}

fn db_placement(placement: PinPlacement) -> DbPlacement {
    match placement {
        PinPlacement::Home => DbPlacement::Home,
        PinPlacement::Sidebar => DbPlacement::Sidebar,
        PinPlacement::Both => DbPlacement::Both,
    }
}

fn protocol_placement(placement: DbPlacement) -> PinPlacement {
    match placement {
        DbPlacement::Home => PinPlacement::Home,
        DbPlacement::Sidebar => PinPlacement::Sidebar,
        DbPlacement::Both => PinPlacement::Both,
    }
}

fn pinned_dto(entry: &FileEntry, placement: DbPlacement) -> PinnedEntryDto {
    PinnedEntryDto {
        root_id: entry.entry.root_id,
        rel_path: entry.entry.rel_path.clone(),
        name: entry.entry.name.clone(),
        kind: file_kind(entry.entry.kind),
        placement: protocol_placement(placement),
    }
}

fn format_color(color: UiColor) -> &'static str {
    match color {
        UiColor::Grey => "grey",
        UiColor::Red => "red",
        UiColor::Blue => "blue",
        UiColor::Green => "green",
        UiColor::Yellow => "yellow",
    }
}

/// Maps a stored kind into the protocol kind.
pub(crate) const fn file_kind(kind: nexus_db::repo::entries::EntryKind) -> FileKind {
    files::list::stored_file_kind(kind)
}
