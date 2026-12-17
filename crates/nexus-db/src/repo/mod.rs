//! Typed access to the tables, one module per table.
//!
//! Timestamps are Unix milliseconds (UTC). Identifiers are stored as lowercase UUID text.
//! `update` and `delete` return `false` if no row matched.

pub mod agents;
pub mod ai_providers;
pub mod approvals;
pub mod audit;
pub mod content;
pub mod entries;
pub mod grants;
pub mod operations;
pub mod projects;
pub mod roots;
pub mod scans;
pub mod search;
pub mod settings;
pub mod snapshots;
pub mod tags;
pub mod ui;
pub mod volumes;

use sqlx::Row;
use sqlx::sqlite::SqliteRow;
use uuid::Uuid;

fn decode_error(
    column: &str,
    source: impl std::error::Error + Send + Sync + 'static,
) -> sqlx::Error {
    sqlx::Error::ColumnDecode {
        index: column.to_owned(),
        source: Box::new(source),
    }
}

fn parse_uuid(column: &str, text: &str) -> sqlx::Result<Uuid> {
    Uuid::parse_str(text).map_err(|error| decode_error(column, error))
}

fn json_column(row: &SqliteRow, column: &str) -> sqlx::Result<Option<serde_json::Value>> {
    row.try_get::<Option<String>, _>(column)?
        .map(|text| serde_json::from_str(&text).map_err(|error| decode_error(column, error)))
        .transpose()
}
