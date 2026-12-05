//! Transport for the NEXUS FS protocol.
//!
//! This crate provides the in-process transport used in Sprints 1-5 and the Windows named-pipe
//! server and client used from Sprint 6. It knows the protocol but not the core; the host
//! passes in a handler.

#![allow(unsafe_code)]
// Unsafe code is allowed only in this crate (Windows API). Every unsafe block needs a // SAFETY: comment.
//  See docs/architecture/ARCHITECTURE.md, section 3.2.
#![cfg_attr(test, allow(clippy::unwrap_used))]

#[cfg(test)]
mod tests {
    #[test]
    fn it_compiles() {}
}
