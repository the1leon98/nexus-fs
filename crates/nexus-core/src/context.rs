//! Caller context re-exported from the protocol crate.
//!
//! The types are defined in `nexus-protocol` so that `nexus-ipc` can hand a context to its
//! handler without depending on `nexus-core` (ARCHITECTURE.md 3.1). The core and its hosts use
//! the same definitions.

pub use nexus_protocol::{ClientInfo, Principal, RequestContext};
