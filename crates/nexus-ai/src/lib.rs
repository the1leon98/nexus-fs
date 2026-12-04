//! Outbound AI provider adapters for NEXUS FS.
//!
//! This crate provides provider adapters, a provider registry, context-package construction,
//! and size limits, and reports what was sent back to the caller. It never decides about
//! approvals; the core does.

#![cfg_attr(test, allow(clippy::unwrap_used))]

#[cfg(test)]
mod tests {
    #[test]
    fn it_compiles() {}
}
