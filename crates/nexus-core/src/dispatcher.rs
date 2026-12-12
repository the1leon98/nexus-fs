//! Request dispatch from the protocol contract to core logic.
//!
//! [`dispatch`] is the single place where a [`Request`] is routed to a method implementation and
//! where methods reserved for the user are protected.

use nexus_protocol::{ErrorCode, NexusError, Request, Response};

use crate::context::RequestContext;
use crate::error::Result;
use crate::{Core, files, ops, projects, roots, search, settings, tags, ui};

/// Routes one request to its implementation.
pub(crate) async fn dispatch(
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
    match request {
        Request::SystemStatus(_) => core.status().await.map(Response::SystemStatus),
        Request::RootsList(_) => roots::list(core, context).await.map(Response::RootsList),
        Request::RootsAdd(params) => {
            require_user(context)?;
            let root = roots::add(core, context, params).await?;
            Ok(Response::RootsAdd(root))
        }
        Request::RootsCreateManaged(params) => {
            require_user(context)?;
            let root = roots::create_managed(core, context, params).await?;
            Ok(Response::RootsCreateManaged(root))
        }
        Request::RootsUpdate(params) => {
            require_user(context)?;
            let root = roots::update(core, context, params).await?;
            Ok(Response::RootsUpdate(root))
        }
        Request::RootsRemove(params) => {
            require_user(context)?;
            let removed = roots::remove(core, context, params).await?;
            Ok(Response::RootsRemove(removed))
        }
        Request::VolumesList(_) => {
            require_user(context)?;
            roots::list_volumes().await.map(Response::VolumesList)
        }
        Request::FilesList(params) => {
            let result = files::list(core, context, params).await?;
            Ok(Response::FilesList(result))
        }
        Request::FilesGetMetadata(params) => {
            let metadata = files::get_metadata(core, context, params).await?;
            Ok(Response::FilesGetMetadata(metadata))
        }
        Request::FilesRead(params) => {
            let result = files::read(core, context, params).await?;
            Ok(Response::FilesRead(result))
        }
        Request::FilesOpenExternal(params) => {
            require_user(context)?;
            let result = files::open_external(core, context, params).await?;
            Ok(Response::FilesOpenExternal(result))
        }
        Request::FilesCreate(params) => {
            require_user(context)?;
            let result = files::write::create(core, context, params).await?;
            Ok(Response::FilesCreate(result))
        }
        Request::FilesEdit(params) => {
            require_user(context)?;
            let result = files::write::edit(core, context, params).await?;
            Ok(Response::FilesEdit(result))
        }
        Request::FilesRename(params) => {
            require_user(context)?;
            let result = files::write::rename_entry(core, context, params).await?;
            Ok(Response::FilesRename(result))
        }
        Request::FilesMove(params) => {
            require_user(context)?;
            let result = files::write::move_entries(core, context, params).await?;
            Ok(Response::FilesMove(result))
        }
        Request::FilesCopy(params) => {
            require_user(context)?;
            let result = files::write::copy_entries(core, context, params).await?;
            Ok(Response::FilesCopy(result))
        }
        Request::FilesDelete(params) => {
            require_user(context)?;
            let result = files::write::delete(core, context, params).await?;
            Ok(Response::FilesDelete(result))
        }
        Request::OpsHistory(params) => ops::history::history(core, context, params)
            .await
            .map(Response::OpsHistory),
        Request::OpsGet(params) => ops::history::get(core, context, params)
            .await
            .map(Response::OpsGet),
        Request::OpsUndo(params) => {
            require_user(context)?;
            ops::undo::undo(core, context, params)
                .await
                .map(Response::OpsUndo)
        }
        Request::ProjectsList(params) => {
            require_user(context)?;
            projects::list(core, context, params)
                .await
                .map(Response::ProjectsList)
        }
        Request::ProjectsCreate(params) => {
            require_user(context)?;
            projects::create(core, context, params)
                .await
                .map(Response::ProjectsCreate)
        }
        Request::ProjectsUpdate(params) => {
            require_user(context)?;
            projects::update(core, context, params)
                .await
                .map(Response::ProjectsUpdate)
        }
        Request::ProjectsAddFiles(params) => {
            require_user(context)?;
            projects::add_files(core, context, params)
                .await
                .map(Response::ProjectsAddFiles)
        }
        Request::ProjectsRemoveFiles(params) => {
            require_user(context)?;
            projects::remove_files(core, context, params)
                .await
                .map(Response::ProjectsRemoveFiles)
        }
        Request::SearchFiles(params) => {
            let result = search::files(core, context, params).await?;
            Ok(Response::SearchFiles(result))
        }
        Request::SearchContent(params) => {
            let result = search::content(core, context, params).await?;
            Ok(Response::SearchContent(result))
        }
        Request::TagsList(params) => {
            require_user(context)?;
            tags::list(core, context, params)
                .await
                .map(Response::TagsList)
        }
        Request::TagsCreate(params) => {
            require_user(context)?;
            tags::create(core, context, params)
                .await
                .map(Response::TagsCreate)
        }
        Request::TagsUpdate(params) => {
            require_user(context)?;
            tags::update(core, context, params)
                .await
                .map(Response::TagsUpdate)
        }
        Request::TagsDelete(params) => {
            require_user(context)?;
            tags::delete(core, context, params)
                .await
                .map(Response::TagsDelete)
        }
        Request::TagsAssign(params) => {
            require_user(context)?;
            tags::assign(core, context, params)
                .await
                .map(Response::TagsAssign)
        }
        Request::TagsUnassign(params) => {
            require_user(context)?;
            tags::unassign(core, context, params)
                .await
                .map(Response::TagsUnassign)
        }
        Request::UiAppearanceSet(params) => {
            require_user(context)?;
            ui::appearance_set(core, context, params)
                .await
                .map(Response::UiAppearanceSet)
        }
        Request::UiPinsList(params) => {
            require_user(context)?;
            ui::pins_list(core, context, params)
                .await
                .map(Response::UiPinsList)
        }
        Request::UiPinsAdd(params) => {
            require_user(context)?;
            ui::pins_add(core, context, params)
                .await
                .map(Response::UiPinsAdd)
        }
        Request::UiPinsRemove(params) => {
            require_user(context)?;
            ui::pins_remove(core, context, params)
                .await
                .map(Response::UiPinsRemove)
        }
        Request::UiPinsReorder(params) => {
            require_user(context)?;
            ui::pins_reorder(core, context, params)
                .await
                .map(Response::UiPinsReorder)
        }
        Request::UiRecentList(params) => {
            require_user(context)?;
            ui::recent_list(core, context, params)
                .await
                .map(Response::UiRecentList)
        }
        Request::UiRecentTouch(params) => {
            require_user(context)?;
            ui::recent_touch(core, context, params)
                .await
                .map(Response::UiRecentTouch)
        }
        Request::SettingsGet(params) => {
            require_user(context)?;
            settings::get(core, context, params)
                .await
                .map(Response::SettingsGet)
        }
        Request::SettingsSet(params) => {
            require_user(context)?;
            settings::set(core, context, params)
                .await
                .map(Response::SettingsSet)
        }
    }
}

fn require_user(context: &RequestContext) -> Result<()> {
    if context.principal.is_user() {
        Ok(())
    } else {
        Err(NexusError::new(
            ErrorCode::PermissionDenied,
            "Only the user may do this",
        ))
    }
}

/// Whether a request would change NEXUS data or files.
///
/// A read-only core refuses these before any other check, so a write never reaches the pipeline.
const fn changes(request: &Request) -> bool {
    !matches!(
        request,
        Request::SystemStatus(_)
            | Request::RootsList(_)
            | Request::VolumesList(_)
            | Request::FilesList(_)
            | Request::FilesGetMetadata(_)
            | Request::FilesRead(_)
            | Request::FilesOpenExternal(_)
            | Request::OpsHistory(_)
            | Request::OpsGet(_)
            | Request::ProjectsList(_)
            | Request::SearchFiles(_)
            | Request::SearchContent(_)
            | Request::TagsList(_)
            | Request::UiPinsList(_)
            | Request::UiRecentList(_)
            | Request::SettingsGet(_)
    )
}
