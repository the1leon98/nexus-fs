//! Types for `profiles.*`: agent profiles (API.md 5, DATABASE.md 6.12, S6-04).

use serde::{Deserialize, Serialize};

/// An agent profile as the desktop client sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AgentProfileDto {
    /// Slug used as `agent:<profile_id>`, `[a-z0-9-]{2,40}`.
    pub profile_id: String,
    /// Name shown to the user.
    pub display_name: String,
    /// Disabled profiles are denied every request.
    pub enabled: bool,
    /// Maximum calls per minute (enforced from S6-08).
    pub rate_limit_per_min: u32,
    /// Maximum bytes returned by `files.read` for this agent.
    pub max_read_bytes: u64,
    /// Creation time in Unix milliseconds.
    pub created_at: i64,
    /// Time of the last change in Unix milliseconds.
    pub updated_at: i64,
}

/// Parameters for `profiles.list`. The method takes no parameters.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct ProfilesListParams {}

/// Result of `profiles.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ProfilesListResult {
    /// Profiles in the order in which they were created.
    pub profiles: Vec<AgentProfileDto>,
}

/// Parameters for `profiles.create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfilesCreateParams {
    /// Slug of the new profile, `[a-z0-9-]{2,40}`.
    pub profile_id: String,
    /// Name shown to the user.
    pub display_name: String,
    /// Whether the profile is active. Defaults to `true`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// Maximum calls per minute. Defaults to 120.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate_limit_per_min: Option<u32>,
    /// Maximum bytes returned by `files.read`. Defaults to 1 MiB.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_read_bytes: Option<u64>,
}

/// Result of `profiles.create`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ProfilesCreateResult {
    /// The created profile.
    pub profile: AgentProfileDto,
}

/// Parameters for `profiles.update`. Omitted fields stay unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfilesUpdateParams {
    /// Profile to change.
    pub profile_id: String,
    /// New display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// New enabled state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
    /// New maximum calls per minute.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rate_limit_per_min: Option<u32>,
    /// New maximum bytes returned by `files.read`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_read_bytes: Option<u64>,
}

/// Result of `profiles.update`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ProfilesUpdateResult {
    /// The changed profile.
    pub profile: AgentProfileDto,
}

/// Parameters for `profiles.delete`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ProfilesDeleteParams {
    /// Profile to remove together with its grants.
    pub profile_id: String,
}

/// Result of `profiles.delete`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct ProfilesDeleteResult {
    /// The removed profile.
    pub profile_id: String,
}
