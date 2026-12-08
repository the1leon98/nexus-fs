//! Transport traits for the NEXUS protocol.
//!
//! [`Handler`] is implemented by the host that owns the core; [`Transport`] is implemented by
//! the concrete connection (in-process now, named pipe from Sprint 6). Both traits use boxed
//! futures so they stay object-safe for `Arc<dyn Handler>` and `Arc<dyn Transport>` without an
//! extra `async-trait` dependency.

use std::future::Future;
use std::pin::Pin;

use nexus_protocol::{NexusError, Request, RequestContext, Response};

/// A boxed, sendable future that resolves to a protocol response or error.
pub type ResponseFuture<'a> =
    Pin<Box<dyn Future<Output = Result<Response, NexusError>> + Send + 'a>>;

/// Handles protocol requests on behalf of a host.
///
/// The host passes its own adapter (for example `CoreHandler(Arc<Core>)`), which keeps this
/// crate independent of `nexus-core` (ARCHITECTURE.md 3.1).
pub trait Handler: Send + Sync {
    /// Handles one request for the given caller context.
    fn handle<'a>(&'a self, context: &'a RequestContext, request: Request) -> ResponseFuture<'a>;
}

/// A client-side transport for protocol requests.
pub trait Transport: Send + Sync {
    /// Sends one request and returns a future for its response.
    fn call(&self, request: Request) -> ResponseFuture<'_>;
}
