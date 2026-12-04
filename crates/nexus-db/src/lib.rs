//! Persistence for NEXUS FS.
//!
//! This crate owns SQLite connections, PRAGMAs, migrations, repositories, and database
//! backups. It stores index and management data only; files remain the source of truth.

#![cfg_attr(test, allow(clippy::unwrap_used))]

#[cfg(test)]
mod tests {
    #[test]
    fn it_compiles() {}
}
