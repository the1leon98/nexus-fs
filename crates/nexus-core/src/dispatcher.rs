//! Request dispatch from the protocol contract to core logic.
//!
//! [`dispatch`] is the single place where a [`Request`] is routed to a method implementation and
//! where methods reserved for the user are protected.

use nexus_protocol::{ErrorCode, NexusError, Request, Response};

use crate::context::RequestContext;
use crate::error::Result;
use crate::{Core, roots};

/// Routes one request to its implementation.
pub(crate) async fn dispatch(
    core: &Core,
    context: &RequestContext,
    request: Request,
) -> Result<Response> {
    match request {
        Request::SystemStatus(_) => core.status().await.map(Response::SystemStatus),
        Request::RootsList(_) => roots::list(core, context).await.map(Response::RootsList),
        Request::RootsAdd(params) => {
            require_user(context)?;
            let root = roots::add(core, context, params).await?;
            Ok(Response::RootsAdd(root))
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
