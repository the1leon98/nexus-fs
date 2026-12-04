//! `nexusd` hosts the NEXUS FS core and exposes it over the IPC transport.
//!
//! From Sprint 6 it owns the single-writer lifecycle: single instance, named pipe, idle
//! shutdown, and logging.

#![cfg_attr(test, allow(clippy::unwrap_used))]

fn main() {}

#[cfg(test)]
mod tests {
    #[test]
    fn it_compiles() {}
}
