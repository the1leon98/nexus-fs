//! In-process transport used while the core runs inside the same process (Sprint 1-5).
//!
//! The transport owns a handler and a fixed caller context. Each call forwards the context and
//! the request to the handler; from Sprint 6 the same [`Transport`] trait is implemented by a
//! named-pipe client.

use std::sync::Arc;

use nexus_protocol::{Request, RequestContext};

use crate::transport::{Handler, ResponseFuture, Transport};

/// A transport that calls a [`Handler`] directly in the current process.
pub struct InProcessTransport {
    handler: Arc<dyn Handler>,
    context: RequestContext,
}

impl InProcessTransport {
    /// Creates an in-process transport for one caller context.
    #[must_use]
    pub fn new(handler: Arc<dyn Handler>, context: RequestContext) -> Self {
        Self { handler, context }
    }

    /// Returns the caller context bound to this transport.
    #[must_use]
    pub fn context(&self) -> &RequestContext {
        &self.context
    }
}

impl Transport for InProcessTransport {
    fn call(&self, request: Request) -> ResponseFuture<'_> {
        self.handler.handle(&self.context, request)
    }
}
