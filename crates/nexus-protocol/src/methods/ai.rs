//! Types for `ai.*`: configured model providers, context previews and chat (API.md 5, S7-01/S7-02/S7-03).
//!
//! API keys never appear in these types. `AiProviderDto` only reports `has_secret`.

use serde::{Deserialize, Serialize};

use crate::ids::RootId;

/// Provider adapter kind (DATABASE.md 6.18).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
pub enum AiProviderKindDto {
    /// OpenAI-compatible Chat Completions API.
    #[serde(rename = "openai_compatible")]
    OpenAiCompatible,
}

/// Configured locality of a provider (DATABASE.md 6.18, D-146).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum AiProviderLocalityDto {
    /// Intended to run on this PC.
    Local,
    /// A remote cloud provider.
    Cloud,
}

/// An AI provider as the desktop client sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AiProviderDto {
    /// Stable slug identifying the provider and its secret entry.
    pub provider_id: String,
    /// Adapter kind.
    pub kind: AiProviderKindDto,
    /// Name shown to the user.
    pub display_name: String,
    /// Base URL of the OpenAI-compatible server.
    pub base_url: String,
    /// Default model name.
    pub default_model: String,
    /// Configured locality.
    pub locality: AiProviderLocalityDto,
    /// Effective locality: `cloud` when `local` is configured with a non-loopback URL (D-146).
    pub effective_locality: AiProviderLocalityDto,
    /// Whether file contents may be sent to this provider.
    pub allow_file_content: bool,
    /// Whether the provider is enabled.
    pub enabled: bool,
    /// Whether a key is stored in the credential manager. The key itself is never returned.
    pub has_secret: bool,
    /// Creation time in Unix milliseconds.
    pub created_at: i64,
    /// Time of the last change in Unix milliseconds.
    pub updated_at: i64,
}

/// Parameters for `ai.providers.list`. The method takes no parameters.
#[derive(
    Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(deny_unknown_fields)]
pub struct AiProvidersListParams {}

/// Result of `ai.providers.list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AiProvidersListResult {
    /// Providers in the order in which they were created.
    pub providers: Vec<AiProviderDto>,
}

/// Parameters for `ai.providers.add`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AiProvidersAddParams {
    /// Slug of the new provider, `[a-z0-9-]{2,40}`.
    pub provider_id: String,
    /// Adapter kind.
    pub kind: AiProviderKindDto,
    /// Name shown to the user.
    pub display_name: String,
    /// Base URL: `https://...` or a loopback `http://` URL.
    pub base_url: String,
    /// Default model name.
    pub default_model: String,
    /// Configured locality.
    pub locality: AiProviderLocalityDto,
    /// Whether file contents may be sent to this provider. Defaults to `false`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_file_content: Option<bool>,
    /// Whether the provider is enabled. Defaults to `true`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
}

/// Result of `ai.providers.add`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AiProvidersAddResult {
    /// The created provider.
    pub provider: AiProviderDto,
}

/// Parameters for `ai.providers.update`. Omitted fields stay unchanged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AiProvidersUpdateParams {
    /// Provider to change.
    pub provider_id: String,
    /// New adapter kind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<AiProviderKindDto>,
    /// New display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    /// New base URL.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    /// New default model.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
    /// New configured locality.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub locality: Option<AiProviderLocalityDto>,
    /// New permission for file contents.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allow_file_content: Option<bool>,
    /// New enabled state.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enabled: Option<bool>,
}

/// Result of `ai.providers.update`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AiProvidersUpdateResult {
    /// The changed provider.
    pub provider: AiProviderDto,
}

/// Parameters for `ai.providers.remove`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AiProvidersRemoveParams {
    /// Provider to remove together with its credential entry.
    pub provider_id: String,
}

/// Result of `ai.providers.remove`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AiProvidersRemoveResult {
    /// The removed provider.
    pub provider_id: String,
}

/// Parameters for `ai.providers.set_secret`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AiProvidersSetSecretParams {
    /// Provider whose key is stored.
    pub provider_id: String,
    /// The API key. It is never returned, logged, or stored in SQLite.
    pub secret: String,
}

/// Result of `ai.providers.set_secret`. Contains no secret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AiProvidersSetSecretResult {
    /// Provider whose key was stored.
    pub provider_id: String,
    /// Always `true` after a successful call.
    pub has_secret: bool,
}

/// Parameters for `ai.providers.test`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AiProvidersTestParams {
    /// Provider to test.
    pub provider_id: String,
}

/// Result of `ai.providers.test`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AiProvidersTestResult {
    /// Tested provider.
    pub provider_id: String,
    /// `true` when the provider answered.
    pub ok: bool,
    /// Models reported by `GET {base_url}/v1/models`.
    pub models: Vec<String>,
    /// Time the test took in milliseconds.
    pub duration_ms: u64,
}

/// One file requested for the context preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AiContextFileRef {
    /// Storage root that contains the file.
    pub root_id: RootId,
    /// Path of the file relative to the root.
    pub path: String,
}

/// Parameters for `ai.prepare_context`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AiPrepareContextParams {
    /// Provider the context is prepared for.
    pub provider_id: String,
    /// Files to preview, at most 50.
    pub files: Vec<AiContextFileRef>,
}

/// Why a requested file was left out of the context preview.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "SCREAMING_SNAKE_CASE")]
pub enum AiContextSkipReason {
    /// The path matches the central sensitive-file protection list.
    SensitiveFile,
    /// The file is not valid UTF-8 text (or contains NUL bytes).
    BinaryContent,
}

/// One file included in the context preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AiContextFileDto {
    /// Storage root of the file.
    pub root_id: RootId,
    /// Path relative to the root.
    pub path: String,
    /// Size of the file in bytes.
    pub bytes: u64,
    /// Content hash in the form `blake3:<hex>`.
    pub hash: String,
}

/// One requested file that was skipped in the context preview.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AiSkippedFileDto {
    /// Storage root of the file.
    pub root_id: RootId,
    /// Path relative to the root.
    pub path: String,
    /// Why the file was skipped. No content or hash is included.
    pub reason: AiContextSkipReason,
}

/// A key or confirmation that is still missing before file contents may be sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum AiMissingKey {
    /// Key 1: `allow_file_content` on the provider (D-146).
    ProviderAllowFileContent,
    /// Key 2: `ai_cloud_allowed` on a storage root for cloud transfers.
    RootAiCloudAllowed,
    /// Key 3: the human confirmed this concrete request for a cloud transfer.
    UserConfirmation,
}

/// Result of `ai.prepare_context`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AiPrepareContextResult {
    /// Opaque identifier of the in-memory context, valid for ten minutes and once.
    pub context_id: String,
    /// The provider the preview was built for.
    pub provider: AiProviderDto,
    /// Files included in the context, with bytes and hashes.
    pub files: Vec<AiContextFileDto>,
    /// Files skipped because of the protection list or non-text content.
    pub skipped: Vec<AiSkippedFileDto>,
    /// Total bytes of all included files.
    pub total_bytes: u64,
    /// Effective locality of the provider (`local` only for a loopback URL, D-146).
    pub effective_locality: AiProviderLocalityDto,
    /// Whether sending this context would leave this PC.
    pub leaves_device: bool,
    /// Keys or confirmation that are still missing for sending these files.
    pub missing_keys: Vec<AiMissingKey>,
}

/// One message of a chat request.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AiChatMessageDto {
    /// `system`, `user`, or `assistant`.
    pub role: String,
    /// Message text. It is treated as untrusted text and never logged or audited.
    pub content: String,
}

/// Parameters for `ai.chat`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AiChatParams {
    /// Client-chosen identifier of this request, used for events and `ai.cancel`.
    pub request_id: String,
    /// Provider to send the request to.
    pub provider_id: String,
    /// Model name to ask for.
    pub model: String,
    /// Conversation messages, oldest first.
    pub messages: Vec<AiChatMessageDto>,
    /// Optional context from `ai.prepare_context`; usable once and only once.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_id: Option<String>,
    /// Key 3: the human confirmed sending the concrete files in this request.
    #[serde(default)]
    pub confirmed: bool,
}

/// Result of `ai.chat`. The answer arrives as `ai.chunk`/`ai.done`/`ai.error` events.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AiChatResult {
    /// Identifier of the accepted request.
    pub request_id: String,
}

/// Parameters for `ai.cancel`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct AiCancelParams {
    /// Identifier of the running chat request.
    pub request_id: String,
}

/// Result of `ai.cancel`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
pub struct AiCancelResult {
    /// Identifier of the request that was addressed.
    pub request_id: String,
    /// `true` when a running request of this client was cancelled.
    pub cancelled: bool,
}
