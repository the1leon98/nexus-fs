//! User settings with fixed keys, types and defaults (API.md 5, S3-07).
//!
//! Only [`ALLOWED_KEYS`] may be read or written. The database stores JSON values, but the typed
//! access in this module is the contract: a stored value of the wrong type falls back to the
//! documented default instead of surprising a client.

use std::collections::HashMap;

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

/// Default of [`CONTENT_MAX_BYTES`]: 2 MiB.
pub const DEFAULT_CONTENT_MAX_BYTES: i64 = 2 * 1024 * 1024;
/// Upper bound of [`CONTENT_MAX_BYTES`]: 20 MiB.
pub const MAX_CONTENT_MAX_BYTES: i64 = 20 * 1024 * 1024;

/// Every setting that clients may use.
pub const ALLOWED_KEYS: [&str; 2] = [CONTENT_ENABLED, CONTENT_MAX_BYTES];

enum Definition {
    Bool { default: bool },
    Number { default: i64, min: i64, max: i64 },
}

impl Definition {
    fn default_value(&self) -> SettingValue {
        match *self {
            Self::Bool { default } => SettingValue::Bool(default),
            Self::Number { default, .. } => SettingValue::Number(default),
        }
    }

    fn accepts(&self, value: SettingValue) -> bool {
        match *self {
            Self::Bool { .. } => value.as_bool().is_some(),
            Self::Number { min, max, .. } => value
                .as_number()
                .is_some_and(|number| (min..=max).contains(&number)),
        }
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
                .filter(|value| definition.accepts(*value))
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
    if !definition.accepts(params.value) {
        return Err(NexusError::new(
            ErrorCode::InvalidArgument,
            format!("The value does not fit the setting {}", params.key),
        ));
    }
    let value = to_json(params.value);
    let now = audit::now_ms();
    let key = params.key.clone();
    core.db
        .write(async |conn| {
            let existing = repo::get(conn, &key).await?;
            let setting = Setting {
                key: key.clone(),
                value: value.clone(),
                updated_at: now,
            };
            if existing.is_some() {
                repo::update(conn, &setting).await?;
            } else {
                repo::insert(conn, &setting).await?;
            }
            audit::settings_changed(conn, context, key, value).await?;
            Ok(())
        })
        .await
        .map_err(db_error)?;
    Ok(SettingsSetResult {
        setting: SettingDto {
            key: params.key,
            value: params.value,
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
        _ => None,
    }
}

fn to_json(value: SettingValue) -> serde_json::Value {
    match value {
        SettingValue::Bool(value) => serde_json::Value::Bool(value),
        SettingValue::Number(value) => serde_json::Value::Number(value.into()),
    }
}
