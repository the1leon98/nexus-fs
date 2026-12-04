//! Indexing and search for NEXUS FS.
//!
//! This crate builds the initial scan, reconciles changes, processes watcher events, detects
//! stale and moved entries, extracts text for content search, and runs name and content
//! queries against the index.

#![cfg_attr(test, allow(clippy::unwrap_used))]

#[cfg(test)]
mod tests {
    #[test]
    fn it_compiles() {}
}
