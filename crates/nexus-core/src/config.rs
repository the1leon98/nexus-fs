//! Configuration for [`crate::Core`].
//!
//! Sprint 1-5 run the core in-process without a database. The configuration therefore only
//! carries the product version reported by `system.status`; database and root settings are added
//! with the persistence tasks.

/// Static configuration passed to [`crate::Core::start`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreConfig {
    /// Version of the running NEXUS server, reported by `system.status`.
    pub server_version: String,
}

impl CoreConfig {
    /// Creates a configuration with an explicit server version.
    #[must_use]
    pub fn new(server_version: impl Into<String>) -> Self {
        Self {
            server_version: server_version.into(),
        }
    }
}

impl Default for CoreConfig {
    fn default() -> Self {
        Self::new(env!("CARGO_PKG_VERSION"))
    }
}
