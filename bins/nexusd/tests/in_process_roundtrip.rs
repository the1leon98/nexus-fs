//! Integration test for the full in-process path:
//! `InProcessTransport` -> `CoreHandler` adapter -> `Core::handle` -> `system.status`.

use std::sync::Arc;

use nexus_core::{
    ClientInfo, Core, CoreConfig, Principal, Request, RequestContext, Response, SessionId,
    SystemStatusParams,
};
use nexus_ipc::{Handler, InProcessTransport, ResponseFuture, Transport};

/// Thin adapter that connects the core to the IPC handler trait. It lives in the host (here the
/// `nexusd` test) because `nexus-ipc` must not depend on `nexus-core` (ARCHITECTURE.md 3.1).
struct CoreHandler(Arc<Core>);

impl Handler for CoreHandler {
    fn handle<'a>(&'a self, context: &'a RequestContext, request: Request) -> ResponseFuture<'a> {
        Box::pin(self.0.handle(context, request))
    }
}

fn desktop_context() -> RequestContext {
    RequestContext::new(
        Principal::UserDesktop,
        SessionId::new(),
        ClientInfo::new("nexusd-test", "0.0.0"),
    )
}

#[tokio::test]
async fn in_process_transport_reaches_core_status() {
    let temp = tempfile::tempdir().expect("temp folder");
    let core = Core::start(
        CoreConfig::new("0.1.0-s1-05", temp.path()),
        nexus_core::memory_store(),
    )
    .await
    .expect("core starts");
    let core = Arc::new(core);
    let handler: Arc<dyn Handler> = Arc::new(CoreHandler(Arc::clone(&core)));
    let transport = InProcessTransport::new(handler, desktop_context());

    let response = transport
        .call(Request::SystemStatus(SystemStatusParams {}))
        .await;

    match response {
        Ok(Response::SystemStatus(info)) => {
            assert_eq!(info.server_version, "0.1.0-s1-05");
            assert_eq!(info.protocol_version, "1.0");
            assert_eq!(info.roots_online, 0);
            assert_eq!(info.roots_total, 0);
        }
        other => panic!("wrong response: {other:?}"),
    }

    core.shutdown().await;
    temp.close().expect("temp folder is deleted");
}

#[tokio::test]
async fn transport_keeps_the_caller_context() {
    let temp = tempfile::tempdir().expect("temp folder");
    let core = Core::start(
        CoreConfig::new("0.1.0-test", temp.path()),
        nexus_core::memory_store(),
    )
    .await
    .expect("core starts");
    let core = Arc::new(core);
    let handler: Arc<dyn Handler> = Arc::new(CoreHandler(Arc::clone(&core)));
    let transport = InProcessTransport::new(handler, desktop_context());

    assert_eq!(transport.context().principal, Principal::UserDesktop);
    assert_eq!(transport.context().client.name, "nexusd-test");

    core.shutdown().await;
    temp.close().expect("temp folder is deleted");
}
