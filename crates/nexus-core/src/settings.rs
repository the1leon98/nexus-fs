//! User settings with fixed keys, types and defaults (API.md 5, S3-07).
//!
//! Only [`ALLOWED_KEYS`] may be read or written. The database stores JSON values, but the typed
//! access in this module is the contract: a stored value of the wrong type falls back to the
//! documented default instead of surprising a client.

use std::collections::HashMap;

use nexus_db::Db;
use nexus_db::repo::content as content_repo;
use nexus_db::repo::settings::{self as repo, Setting};
use nexus_protocol::{
    ErrorCode, NexusError, SettingDto, SettingValue, SettingsGetParams, SettingsGetResult,
    SettingsSetParams, SettingsSetResult,
};

use crate::Core;
use crate::audit;
use crate::context::RequestContext;
use crate::error::{Result, db_error};

/// Setting that enables content extraction.
pub const CONTENT_ENABLED: &str = "index.content.enabled";
/// Setting with the size limit for content extraction.
pub const CONTENT_MAX_BYTES: &str = "index.content.max_bytes";
/// Display name used in the greeting on the Home page.
pub const USER_DISPLAY_NAME: &str = "user.display_name";
/// Window geometry of the desktop app as opaque text (S6-00).
pub const UI_WINDOW_STATE: &str = "ui.window_state";
/// Idle time in minutes after which `nexusd` stops; `0` means never (S6-02).
pub const DAEMON_IDLE_SHUTDOWN_MINUTES: &str = "daemon.idle_shutdown_minutes";
/// Total size limit for file contents in one AI context (S7-03).
pub const AI_MAX_CONTEXT_BYTES: &str = "ai.max_context_bytes";

/// Default of [`CONTENT_MAX_BYTES`]: 2 MiB.
pub const DEFAULT_CONTENT_MAX_BYTES: i64 = 2 * 1024 * 1024;
/// Upper bound of [`CONTENT_MAX_BYTES`]: 20 MiB.
pub const MAX_CONTENT_MAX_BYTES: i64 = 20 * 1024 * 1024;
/// Default of [`AI_MAX_CONTEXT_BYTES`]: 200 KiB.
pub const DEFAULT_AI_MAX_CONTEXT_BYTES: i64 = 200 * 1024;
/// Upper bound of [`AI_MAX_CONTEXT_BYTES`]: 8 MiB.
pub const MAX_AI_MAX_CONTEXT_BYTES: i64 = 8 * 1024 * 1024;
/// Default of [`DAEMON_IDLE_SHUTDOWN_MINUTES`].
pub const DEFAULT_IDLE_SHUTDOWN_MINUTES: i64 = 10;
/// Upper bound of [`DAEMON_IDLE_SHUTDOWN_MINUTES`]: seven days.
pub const MAX_IDLE_SHUTDOWN_MINUTES: i64 = 7 * 24 * 60;
/// Longest accepted display name.
pub const MAX_DISPLAY_NAME_CHARS: usize = 40;
/// Longest accepted window state. The host writes a short JSON object.
pub const MAX_WINDOW_STATE_CHARS: usize = 400;

/// Every setting that clients may use.
pub const ALLOWED_KEYS: [&str; 6] = [
    CONTENT_ENABLED,
    CONTENT_MAX_BYTES,
    USER_DISPLAY_NAME,
    UI_WINDOW_STATE,
    DAEMON_IDLE_SHUTDOWN_MINUTES,
    AI_MAX_CONTEXT_BYTES,
];

enum Definition {
    Bool { default: bool },
    Number { default: i64, min: i64, max: i64 },
    Text { default: &'static str, max: usize },
}

impl Definition {
    fn default_value(&self) -> SettingValue {
        match *self {
            Self::Bool { default } => SettingValue::Bool(default),
            Self::Number { default, .. } => SettingValue::Number(default),
            Self::Text { default, .. } => SettingValue::Text(default.to_owned()),
        }
    }

    /// Validates a value and returns it in the form that is stored.
    ///
    /// Text is trimmed and must not contain control characters.
    fn normalize(&self, value: &SettingValue) -> Option<SettingValue> {
        match *self {
            Self::Bool { .. } => value.as_bool().map(SettingValue::Bool),
            Self::Number { min, max, .. } => value
                .as_number()
                .filter(|number| (min..=max).contains(number))
                .map(SettingValue::Number),
            Self::Text { max, .. } => {
                let text = value.as_text()?;
                let trimmed = text.trim();
                if trimmed.chars().any(char::is_control) || trimmed.chars().count() > max {
                    return None;
                }
                Some(SettingValue::Text(trimmed.to_owned()))
            }
        }
    }

    fn accepts(&self, value: &SettingValue) -> bool {
        self.normalize(value).is_some()
    }
}

fn definition(key: &str) -> Option<Definition> {
    match key {
        CONTENT_ENABLED => Some(Definition::Bool { default: true }),
        CONTENT_MAX_BYTES => Some(Definition::Number {
            default: DEFAULT_CONTENT_MAX_BYTES,
            min: 0,
            max: MAX_CONTENT_MAX_BYTES,
        }),
        USER_DISPLAY_NAME => Some(Definition::Text {
            default: "",
            max: MAX_DISPLAY_NAME_CHARS,
        }),
        // The window state is written and read by the desktop host only. The core treats it as
        // opaque text (JSON) so a later transport does not need a new method (S6-00, S6-03).
        UI_WINDOW_STATE => Some(Definition::Text {
            default: "",
            max: MAX_WINDOW_STATE_CHARS,
        }),
        DAEMON_IDLE_SHUTDOWN_MINUTES => Some(Definition::Number {
            default: DEFAULT_IDLE_SHUTDOWN_MINUTES,
            min: 0,
            max: MAX_IDLE_SHUTDOWN_MINUTES,
        }),
        AI_MAX_CONTEXT_BYTES => Some(Definition::Number {
            default: DEFAULT_AI_MAX_CONTEXT_BYTES,
            min: 0,
            max: MAX_AI_MAX_CONTEXT_BYTES,
        }),
        _ => None,
    }
}

/// `settings.get`
pub(crate) async fn get(
    core: &Core,
    _context: &RequestContext,
    params: SettingsGetParams,
) -> Result<SettingsGetResult> {
    let keys = match params.keys {
        Some(keys) => {
            for key in &keys {
                unknown(key)?;
            }
            keys
        }
        None => ALLOWED_KEYS.iter().map(|key| (*key).to_owned()).collect(),
    };
    let mut conn = core.db.read().await.map_err(db_error)?;
    let stored: HashMap<String, Setting> = repo::list(&mut conn)
        .await
        .map_err(db_error)?
        .into_iter()
        .map(|setting| (setting.key.clone(), setting))
        .collect();
    let settings = keys
        .into_iter()
        .filter_map(|key| {
            let definition = definition(&key)?;
            let value = stored
                .get(&key)
                .and_then(|setting| from_json(&setting.value))
                .filter(|value| definition.accepts(value))
                .unwrap_or_else(|| definition.default_value());
            Some(SettingDto { key, value })
        })
        .collect();
    Ok(SettingsGetResult { settings })
}

/// `settings.set`
pub(crate) async fn set(
    core: &Core,
    context: &RequestContext,
    params: SettingsSetParams,
) -> Result<SettingsSetResult> {
    let definition = definition(&params.key).ok_or_else(|| unknown_error(&params.key))?;
    let value = definition.normalize(&params.value).ok_or_else(|| {
        NexusError::new(
            ErrorCode::InvalidArgument,
            format!("The value does not fit the setting {}", params.key),
        )
    })?;
    let value_json = to_json(&value);
    let now = audit::now_ms();
    let key = params.key.clone();
    let disabling_content = key == CONTENT_ENABLED && value == SettingValue::Bool(false);
    core.db
        .write(async |conn| {
            let existing = repo::get(conn, &key).await?;
            let setting = Setting {
                key: key.clone(),
                value: value_json.clone(),
                updated_at: now,
            };
            if existing.is_some() {
                repo::update(conn, &setting).await?;
            } else {
                repo::insert(conn, &setting).await?;
            }
            // Switching content search off removes the stored text at once, so no old hit can
            // survive the change (S4-04).
            if key == CONTENT_ENABLED && value_json == serde_json::Value::Bool(false) {
                content_repo::clear_all(conn).await?;
            }
            audit::settings_changed(conn, context, key, value_json).await?;
            Ok(())
        })
        .await
        .map_err(db_error)?;
    if disabling_content {
        // A run that is still writing must not bring back what was just deleted.
        core.index.stop_all_content().await;
    }
    Ok(SettingsSetResult {
        setting: SettingDto {
            key: params.key,
            value,
        },
    })
}

fn unknown(key: &str) -> Result<()> {
    if definition(key).is_some() {
        Ok(())
    } else {
        Err(unknown_error(key))
    }
}

fn unknown_error(key: &str) -> NexusError {
    NexusError::new(ErrorCode::InvalidArgument, format!("Unknown setting {key}"))
}

fn from_json(value: &serde_json::Value) -> Option<SettingValue> {
    match value {
        serde_json::Value::Bool(value) => Some(SettingValue::Bool(*value)),
        serde_json::Value::Number(value) => value.as_i64().map(SettingValue::Number),
        serde_json::Value::String(value) => Some(SettingValue::Text(value.clone())),
        _ => None,
    }
}

fn to_json(value: &SettingValue) -> serde_json::Value {
    match value {
        SettingValue::Bool(value) => serde_json::Value::Bool(*value),
        SettingValue::Number(value) => serde_json::Value::Number((*value).into()),
        SettingValue::Text(value) => serde_json::Value::String(value.clone()),
    }
}

/// Reads the two settings that control content extraction for the indexer (S4-04).
///
/// Returns whether content search is enabled and the size limit in bytes. Stored values of the
/// wrong type or range fall back to the defaults, exactly like `settings.get`.
///
/// # Errors
/// Fails if the settings cannot be read.
pub(crate) async fn content_index_settings(db: &Db) -> nexus_db::Result<(bool, u64)> {
    let mut conn = db.read().await?;
    let stored: HashMap<String, Setting> = repo::list(&mut conn)
        .await?
        .into_iter()
        .map(|setting| (setting.key.clone(), setting))
        .collect();
    let value = |key: &str| {
        stored
            .get(key)
            .and_then(|setting| from_json(&setting.value))
            .filter(|value| definition(key).is_some_and(|definition| definition.accepts(value)))
    };
    let enabled = value(CONTENT_ENABLED)
        .and_then(|value| value.as_bool())
        .unwrap_or(true);
    let max_bytes = value(CONTENT_MAX_BYTES)
        .and_then(|value| value.as_number())
        .unwrap_or(DEFAULT_CONTENT_MAX_BYTES);
    Ok((enabled, u64::try_from(max_bytes).unwrap_or(0)))
}

/// Reads the total size limit of an AI context preview (S7-03).
///
/// Stored values of the wrong type or range fall back to the default, like `settings.get`.
///
/// # Errors
/// Fails if the settings cannot be read.
pub(crate) async fn ai_context_max_bytes(db: &Db) -> nexus_db::Result<u64> {
    let mut conn = db.read().await?;
    let stored: HashMap<String, Setting> = repo::list(&mut conn)
        .await?
        .into_iter()
        .map(|setting| (setting.key.clone(), setting))
        .collect();
    let value = stored
        .get(AI_MAX_CONTEXT_BYTES)
        .and_then(|setting| from_json(&setting.value))
        .filter(|value| definition(AI_MAX_CONTEXT_BYTES).is_some_and(|d| d.accepts(value)))
        .and_then(|value| value.as_number())
        .unwrap_or(DEFAULT_AI_MAX_CONTEXT_BYTES);
    Ok(u64::try_from(value).unwrap_or(0))
}
