//! Tables `entry_appearance`, `pinned_entries` and `recent_entries`: interface data only.
//!
//! None of these rows changes a file. They belong to one entry and disappear with it through the
//! foreign key cascade (DATABASE.md 6.20).

use sqlx::{SqliteConnection, Type};

use crate::error::Result;

/// How many entries `recent_entries` keeps at most (DATABASE.md 6.20).
pub const RECENT_LIMIT: u32 = 200;

/// Folder colour of one entry. The default of the interface is [`AppearanceColor::Grey`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Type)]
#[sqlx(rename_all = "lowercase")]
pub enum AppearanceColor {
    /// No colour chosen.
    Grey,
    /// Red.
    Red,
    /// Blue.
    Blue,
    /// Green.
    Green,
    /// Yellow.
    Yellow,
}

/// Where a pinned entry is shown (DATABASE.md 6.20).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Type)]
#[sqlx(rename_all = "lowercase")]
pub enum PinPlacement {
    /// Only on the home page.
    Home,
    /// Only in the sidebar.
    Sidebar,
    /// Both.
    Both,
}

/// Sets the colour of an entry.
///
/// # Errors
/// Fails if the entry does not exist or the statement cannot be executed.
pub async fn set_color(
    conn: &mut SqliteConnection,
    entry_id: i64,
    color: AppearanceColor,
    updated_at: i64,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO entry_appearance (entry_id, color, updated_at) VALUES (?1, ?2, ?3) \
         ON CONFLICT (entry_id) DO UPDATE SET color = excluded.color, \
         updated_at = excluded.updated_at",
    )
    .bind(entry_id)
    .bind(color)
    .bind(updated_at)
    .execute(conn)
    .await?;
    Ok(())
}

/// Returns the chosen colour, or `None` when the entry uses the default.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn color(conn: &mut SqliteConnection, entry_id: i64) -> Result<Option<AppearanceColor>> {
    Ok(
        sqlx::query_scalar("SELECT color FROM entry_appearance WHERE entry_id = ?1")
            .bind(entry_id)
            .fetch_optional(conn)
            .await?,
    )
}

/// Returns the chosen colours of several entries.
///
/// Entries without a stored colour are absent from the result.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn colors_of(
    conn: &mut SqliteConnection,
    entry_ids: &[i64],
) -> Result<Vec<(i64, AppearanceColor)>> {
    if entry_ids.is_empty() {
        return Ok(Vec::new());
    }
    let placeholders = vec!["?"; entry_ids.len()].join(", ");
    let sql =
        format!("SELECT entry_id, color FROM entry_appearance WHERE entry_id IN ({placeholders})");
    let mut query = sqlx::query_as::<_, (i64, AppearanceColor)>(sqlx::AssertSqlSafe(sql));
    for entry_id in entry_ids {
        query = query.bind(entry_id);
    }
    Ok(query.fetch_all(conn).await?)
}

/// Removes the chosen colour. Returns `false` if the entry had none.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn clear_color(conn: &mut SqliteConnection, entry_id: i64) -> Result<bool> {
    let result = sqlx::query("DELETE FROM entry_appearance WHERE entry_id = ?1")
        .bind(entry_id)
        .execute(conn)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Pins an entry at the end of the list. Pinning it again only changes the placement.
///
/// # Errors
/// Fails if the entry does not exist or the statement cannot be executed.
pub async fn pin(
    conn: &mut SqliteConnection,
    entry_id: i64,
    placement: PinPlacement,
    pinned_at: i64,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO pinned_entries (entry_id, position, pinned_at, placement) \
         VALUES (?1, (SELECT coalesce(max(position), -1) + 1 FROM pinned_entries), ?2, ?3) \
         ON CONFLICT (entry_id) DO UPDATE SET placement = excluded.placement",
    )
    .bind(entry_id)
    .bind(pinned_at)
    .bind(placement)
    .execute(conn)
    .await?;
    Ok(())
}

/// Removes the pin. Returns `false` if the entry was not pinned.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn unpin(conn: &mut SqliteConnection, entry_id: i64) -> Result<bool> {
    let result = sqlx::query("DELETE FROM pinned_entries WHERE entry_id = ?1")
        .bind(entry_id)
        .execute(conn)
        .await?;
    Ok(result.rows_affected() > 0)
}

/// Sets the order of the pinned entries: the first identifier gets position 0.
///
/// Call this from [`crate::Db::write`] so the new order becomes visible at once. Identifiers that
/// are not pinned are ignored.
///
/// # Errors
/// Fails if the statement cannot be executed.
pub async fn set_pin_order(conn: &mut SqliteConnection, entry_ids: &[i64]) -> Result<()> {
    for (position, entry_id) in entry_ids.iter().enumerate() {
        sqlx::query("UPDATE pinned_entries SET position = ?2 WHERE entry_id = ?1")
            .bind(entry_id)
            .bind(i64::try_from(position).unwrap_or(i64::MAX))
            .execute(&mut *conn)
            .await?;
    }
    Ok(())
}

/// Returns the pinned entries in their order. A placement includes the pins marked as `both`.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn pins(
    conn: &mut SqliteConnection,
    placement: Option<PinPlacement>,
) -> Result<Vec<i64>> {
    Ok(match placement {
        None => {
            sqlx::query_scalar("SELECT entry_id FROM pinned_entries ORDER BY position, entry_id")
                .fetch_all(conn)
                .await?
        }
        Some(placement) => {
            sqlx::query_scalar(
                "SELECT entry_id FROM pinned_entries WHERE placement = ?1 OR placement = 'both' \
                 ORDER BY position, entry_id",
            )
            .bind(placement)
            .fetch_all(conn)
            .await?
        }
    })
}

/// Returns the pinned entries together with their placement, in their stored order.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn pin_rows(
    conn: &mut SqliteConnection,
    placement: Option<PinPlacement>,
) -> Result<Vec<(i64, PinPlacement)>> {
    Ok(match placement {
        None => {
            sqlx::query_as(
                "SELECT entry_id, placement FROM pinned_entries \
                            ORDER BY position, entry_id",
            )
            .fetch_all(conn)
            .await?
        }
        Some(placement) => {
            sqlx::query_as(
                "SELECT entry_id, placement FROM pinned_entries \
                 WHERE placement = ?1 OR placement = 'both' ORDER BY position, entry_id",
            )
            .bind(placement)
            .fetch_all(conn)
            .await?
        }
    })
}

/// Remembers that an entry was opened and drops everything beyond the newest [`RECENT_LIMIT`].
///
/// # Errors
/// Fails if the entry does not exist or the statement cannot be executed.
pub async fn touch_recent(
    conn: &mut SqliteConnection,
    entry_id: i64,
    opened_at: i64,
) -> Result<()> {
    sqlx::query(
        "INSERT INTO recent_entries (entry_id, opened_at, open_count) VALUES (?1, ?2, 1) \
         ON CONFLICT (entry_id) DO UPDATE SET opened_at = excluded.opened_at, \
         open_count = recent_entries.open_count + 1",
    )
    .bind(entry_id)
    .bind(opened_at)
    .execute(&mut *conn)
    .await?;
    sqlx::query(
        "DELETE FROM recent_entries WHERE entry_id NOT IN \
         (SELECT entry_id FROM recent_entries ORDER BY opened_at DESC, entry_id DESC LIMIT ?1)",
    )
    .bind(RECENT_LIMIT)
    .execute(conn)
    .await?;
    Ok(())
}

/// Returns the most recently opened entries, newest first.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn recent(conn: &mut SqliteConnection, limit: u32) -> Result<Vec<i64>> {
    Ok(sqlx::query_scalar(
        "SELECT entry_id FROM recent_entries ORDER BY opened_at DESC, entry_id DESC LIMIT ?1",
    )
    .bind(limit)
    .fetch_all(conn)
    .await?)
}

/// Returns the most recently opened entries with their time and count, newest first.
///
/// # Errors
/// Fails if the query cannot be executed.
pub async fn recent_rows(conn: &mut SqliteConnection, limit: u32) -> Result<Vec<(i64, i64, i64)>> {
    Ok(sqlx::query_as(
        "SELECT entry_id, opened_at, open_count FROM recent_entries \
         ORDER BY opened_at DESC, entry_id DESC LIMIT ?1",
    )
    .bind(limit)
    .fetch_all(conn)
    .await?)
}
