//! Outbound AI provider adapters for NEXUS FS.
//!
//! This crate provides provider adapters, a provider registry, context-package construction,
//! and size limits, and reports what was sent back to the caller. It never decides about
//! approvals; the core does.
//!
//! The secret store lives here as well (SECURITY.md 7, D-147): API keys are read through the
//! [`SecretStore`] trait, and only `nexusd` hands in the [`KeyringStore`].

#![cfg_attr(test, allow(clippy::unwrap_used))]

pub mod secrets;

pub use secrets::{
    KeyringStore, MemorySecretStore, SECRET_TARGET_PREFIX, SecretError, SecretStore, memory_store,
    secret_target,
};
