//! Request dispatch from the protocol contract to core logic.
//!
//! [`dispatch`] is the single place where a [`Request`] is routed to a method implementation.
//! For Sprint 1 the only method is `system.status`; later tasks add the remaining arms.

use nexus_protocol::{Request, Response};

use crate::Core;
use crate::context::RequestContext;

/// Routes one request to its implementation.
///
/// The caller context is threaded through every arm; authorization checks are added with the
/// permissions module. `system.status` currently needs no principal.
pub(crate) fn dispatch(core: &Core, _context: &RequestContext, request: Request) -> Response {
    match request {
        Request::SystemStatus(_params) => Response::SystemStatus(core.status()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nexus_protocol::{ClientInfo, Principal, SessionId, SystemStatusParams};

    #[test]
    fn dispatches_system_status_to_core() {
        let core = Core::start(crate::CoreConfig::new("9.9.9-test")).unwrap();
        let context = RequestContext::new(
            Principal::UserDesktop,
            SessionId::new(),
            ClientInfo::new("dispatcher-test", "0.0.0"),
        );

        let response = dispatch(
            &core,
            &context,
            Request::SystemStatus(SystemStatusParams {}),
        );

        match response {
            Response::SystemStatus(info) => {
                assert_eq!(info.server_version, "9.9.9-test");
                assert_eq!(info.protocol_version, "1.0");
            }
        }
    }
}
