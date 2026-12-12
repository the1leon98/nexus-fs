//! Types for `settings.get` and `settings.set` (API.md 5).

use serde::{Deserialize, Serialize};

/// A value of a setting. Only the types that the core knows are part of the protocol.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum SettingValue {
    /// An on/off switch.
    Bool(bool),
    /// A whole number, for example a size limit.
    Number(i64),
    /// Free text, for example a display name.
    Text(String),
}

impl SettingValue {
    /// Returns the value as `true`/`false` if it is a boolean.
    #[must_use]
    pub const fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(value) => Some(*value),
            Self::Number(_) | Self::Text(_) => None,
        }
    }

    /// Returns the value as a number if it is one.
    #[must_use]
    pub const fn as_number(&self) -> Option<i64> {
        match self {
            Self::Number(value) => Some(*value),
            Self::Bool(_) | Self::Text(_) => None,
        }
    }

    /// Returns the value as text if it is one.
    #[must_use]
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Self::Text(value) => Some(value),
            Self::Bool(_) | Self::Number(_) => None,
        }
    }
}

/// One setting with its current value.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SettingDto {
    /// Key in dot notation.
    pub key: String,
    /// Stored value or the documented default.
    pub value: SettingValue,
}

/// Parameters for `settings.get`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SettingsGetParams {
    /// Only these keys. Without it every known setting is returned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keys: Option<Vec<String>>,
}

/// Result of `settings.get`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SettingsGetResult {
    /// The requested settings in the requested order, or all known settings.
    pub settings: Vec<SettingDto>,
}

/// Parameters for `settings.set`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct SettingsSetParams {
    /// Key in dot notation. Only the keys that the core allows are accepted.
    pub key: String,
    /// New value. Its type and range must match the key.
    pub value: SettingValue,
}

/// Result of `settings.set`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct SettingsSetResult {
    /// The stored setting.
    pub setting: SettingDto,
}
