//! Persistence for NEXUS FS.
//!
//! This crate owns SQLite connections, PRAGMAs, migrations, repositories, and database
//! backups. It stores index and management data only; files remain the source of truth.
//!
//! [`Db`] holds one writing connection and a small pool of reading connections. Repository
//! functions in [`repo`] take a plain connection, so they work inside [`Db::write`] as well as on
//! a connection from [`Db::read`].

#![cfg_attr(test, allow(clippy::unwrap_used))]

mod backup;
mod error;
mod pool;
pub mod repo;

pub use backup::{daily_backup_name, recover_database};
pub use error::{DbError, Result};
pub use pool::{Db, ReadConn};
pub use sqlx::SqliteConnection;
