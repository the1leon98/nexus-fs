//! The business logic of NEXUS FS.
//!
//! The single entry point is `Core::handle(ctx, Request) -> Response`. Its modules cover
//! dispatching, roots, files, operations, safety, permissions, approvals, audit, projects,
//! tags, settings, AI orchestration, events, and path locks.

#![cfg_attr(test, allow(clippy::unwrap_used))]

#[cfg(test)]
mod tests {
    #[test]
    fn it_compiles() {}
}
