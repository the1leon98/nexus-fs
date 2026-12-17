//! AI provider management and orchestration (API.md 5, SECURITY.md 7 and 8, D-146, D-147, S7-01).
//!
//! Providers are stored in `ai_providers`; API keys live only in the [`SecretStore`] handed to
//! [`crate::Core::start`]. The key is never returned, logged, audited or written to SQLite.

use nexus_ai::Provider as _;
use nexus_db::repo::ai_providers::{
    self as provider_repo, AiProvider, ProviderKind, ProviderLocality,
};
use nexus_db::repo::audit::{AuditEventType as DbAuditEventType, NewAuditEvent};
use nexus_protocol::{
    AiProviderDto, AiProviderKindDto, AiProviderLocalityDto, AiProvidersAddParams,
    AiProvidersAddResult, AiProvidersListParams, AiProvidersListResult, AiProvidersRemoveParams,
    AiProvidersRemoveResult, AiProvidersSetSecretParams, AiProvidersSetSecretResult,
    AiProvidersTestParams, AiProvidersTestResult, AiProvidersUpdateParams, AiProvidersUpdateResult,
    ErrorCode, NexusError,
};
use serde_json::json;

use crate::Core;
use crate::audit::{self, now_ms};
use crate::context::RequestContext;
use crate::error::{Result, db_error};

/// Longest accepted base URL.
const MAX_BASE_URL_CHARS: usize = 2048;
/// Longest accepted display name and model name.
const MAX_DISPLAY_NAME_CHARS: usize = 100;
const MAX_MODEL_CHARS: usize = 200;
/// Longest accepted API key.
const MAX_SECRET_CHARS: usize = 8192;

/// `ai.providers.list`
pub(crate) async fn providers_list(
    core: &Core,
    _context: &RequestContext,
    _params: AiProvidersListParams,
) -> Result<AiProvidersListResult> {
    let rows = {
        let mut conn = core.db.read().await.map_err(db_error)?;
        provider_repo::list(&mut conn).await.map_err(db_error)?
    };
    let providers = rows
        .iter()
        .map(provider_dto)
        .collect::<Vec<AiProviderDto>>();
    Ok(AiProvidersListResult { providers })
}

/// `ai.providers.add`
pub(crate) async fn providers_add(
    core: &Core,
    context: &RequestContext,
    params: AiProvidersAddParams,
) -> Result<AiProvidersAddResult> {
    validate_provider_id(&params.provider_id)?;
    let kind = provider_kind(params.kind)?;
    let display_name = validate_display_name(&params.display_name)?;
    let base_url = validate_base_url(&params.base_url)?;
    let default_model = validate_model(&params.default_model)?;
    let locality = provider_locality(params.locality);
    let now = now_ms();
    let provider = AiProvider {
        provider_id: params.provider_id.clone(),
        kind,
        display_name,
        base_url,
        default_model,
        locality,
        secret_ref: None,
        allow_file_content: params.allow_file_content.unwrap_or(false),
        enabled: params.enabled.unwrap_or(true),
        created_at: now,
        updated_at: now,
    };
    let dto = provider_dto(&provider);
    let audit_value = serde_json::to_value(&dto).unwrap_or_else(|_| json!({}));
    core.db
        .write(async |conn| {
            provider_repo::insert(conn, &provider).await?;
            audit::settings_changed(
                conn,
                context,
                format!("ai.providers.{}", provider.provider_id),
                audit_value,
            )
            .await?;
            Ok(())
        })
        .await
        .map_err(unique_or_db)?;
    Ok(AiProvidersAddResult { provider: dto })
}

/// `ai.providers.update`
pub(crate) async fn providers_update(
    core: &Core,
    context: &RequestContext,
    params: AiProvidersUpdateParams,
) -> Result<AiProvidersUpdateResult> {
    validate_provider_id(&params.provider_id)?;
    let existing = load_provider(core, &params.provider_id).await?;
    let kind = match params.kind {
        Some(kind) => provider_kind(kind)?,
        None => existing.kind,
    };
    let display_name = match params.display_name.as_deref() {
        Some(name) => validate_display_name(name)?,
        None => existing.display_name,
    };
    let base_url = match params.base_url.as_deref() {
        Some(url) => validate_base_url(url)?,
        None => existing.base_url,
    };
    let default_model = match params.default_model.as_deref() {
        Some(model) => validate_model(model)?,
        None => existing.default_model,
    };
    let locality = match params.locality {
        Some(locality) => provider_locality(locality),
        None => existing.locality,
    };
    let updated = AiProvider {
        provider_id: existing.provider_id,
        kind,
        display_name,
        base_url,
        default_model,
        locality,
        secret_ref: existing.secret_ref,
        allow_file_content: params
            .allow_file_content
            .unwrap_or(existing.allow_file_content),
        enabled: params.enabled.unwrap_or(existing.enabled),
        created_at: existing.created_at,
        updated_at: now_ms(),
    };
    let dto = provider_dto(&updated);
    let audit_value = serde_json::to_value(&dto).unwrap_or_else(|_| json!({}));
    let changed = core
        .db
        .write(async |conn| {
            let changed = provider_repo::update(conn, &updated).await?;
            if changed {
                audit::settings_changed(
                    conn,
                    context,
                    format!("ai.providers.{}", updated.provider_id),
                    audit_value,
                )
                .await?;
            }
            Ok(changed)
        })
        .await
        .map_err(unique_or_db)?;
    if !changed {
        return Err(unknown_provider());
    }
    Ok(AiProvidersUpdateResult { provider: dto })
}

/// `ai.providers.remove`
pub(crate) async fn providers_remove(
    core: &Core,
    context: &RequestContext,
    params: AiProvidersRemoveParams,
) -> Result<AiProvidersRemoveResult> {
    validate_provider_id(&params.provider_id)?;
    let _existing = load_provider(core, &params.provider_id).await?;
    // Delete the credential entry first: if the backend fails, the row stays and can be retried.
    core.secrets
        .delete(&params.provider_id)
        .map_err(|_| secret_store_error())?;
    let provider_id = params.provider_id.clone();
    let removed = core
        .db
        .write(async |conn| {
            let removed = provider_repo::delete(conn, &provider_id).await?;
            if removed {
                audit::settings_changed(
                    conn,
                    context,
                    format!("ai.providers.{provider_id}"),
                    json!({ "provider_id": provider_id, "removed": true }),
                )
                .await?;
            }
            Ok(removed)
        })
        .await
        .map_err(db_error)?;
    if !removed {
        return Err(unknown_provider());
    }
    Ok(AiProvidersRemoveResult {
        provider_id: params.provider_id,
    })
}

/// `ai.providers.set_secret`
pub(crate) async fn providers_set_secret(
    core: &Core,
    context: &RequestContext,
    params: AiProvidersSetSecretParams,
) -> Result<AiProvidersSetSecretResult> {
    validate_provider_id(&params.provider_id)?;
    validate_secret(&params.secret)?;
    let mut provider = load_provider(core, &params.provider_id).await?;
    core.secrets
        .set(&params.provider_id, &params.secret)
        .map_err(|_| secret_store_error())?;
    provider.secret_ref = Some(nexus_ai::secret_target(&params.provider_id));
    provider.updated_at = now_ms();
    let provider_id = params.provider_id.clone();
    let updated = provider.clone();
    let result = core
        .db
        .write(async |conn| {
            let changed = provider_repo::update(conn, &updated).await?;
            if changed {
                audit::settings_changed(
                    conn,
                    context,
                    format!("ai.providers.{provider_id}"),
                    json!({ "provider_id": provider_id, "has_secret": true }),
                )
                .await?;
            }
            Ok(changed)
        })
        .await;
    match result {
        Ok(true) => Ok(AiProvidersSetSecretResult {
            provider_id: params.provider_id,
            has_secret: true,
        }),
        Ok(false) => {
            // The row vanished between check and update; do not leave an orphaned credential.
            let _ = core.secrets.delete(&params.provider_id);
            Err(unknown_provider())
        }
        Err(error) => {
            let _ = core.secrets.delete(&params.provider_id);
            Err(db_error(error))
        }
    }
}

/// `ai.providers.test`: contacts the provider and reports success, models and duration.
pub(crate) async fn providers_test(
    core: &Core,
    context: &RequestContext,
    params: AiProvidersTestParams,
) -> Result<AiProvidersTestResult> {
    validate_provider_id(&params.provider_id)?;
    let provider_row = load_provider(core, &params.provider_id).await?;
    let provider = nexus_ai::OpenAiCompatibleProvider::new(
        provider_row.provider_id.clone(),
        provider_row.base_url.clone(),
        core.secrets.clone(),
    )?;
    let started = std::time::Instant::now();
    let outcome = provider.health().await;
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    match outcome {
        Ok(health) => {
            let result = AiProvidersTestResult {
                provider_id: provider_row.provider_id,
                ok: health.ok,
                models: health.models,
                duration_ms,
            };
            record_provider_used(
                core,
                context,
                &result.provider_id,
                json!({
                    "provider_id": result.provider_id,
                    "ok": true,
                    "duration_ms": result.duration_ms,
                    "models_count": result.models.len(),
                }),
            )
            .await
            .map_err(db_error)?;
            Ok(result)
        }
        Err(error) => {
            let code = serde_json::to_value(error.code)
                .ok()
                .and_then(|value| value.as_str().map(str::to_owned))
                .unwrap_or_else(|| "INTERNAL".to_owned());
            // Best-effort audit of the failed attempt; the provider error stays unchanged.
            let _ = record_provider_used(
                core,
                context,
                &provider_row.provider_id,
                json!({
                    "provider_id": provider_row.provider_id,
                    "ok": false,
                    "duration_ms": duration_ms,
                    "error_code": code,
                }),
            )
            .await;
            Err(error)
        }
    }
}

async fn record_provider_used(
    core: &Core,
    context: &RequestContext,
    provider_id: &str,
    details: serde_json::Value,
) -> nexus_db::Result<()> {
    let event = NewAuditEvent {
        ts: now_ms(),
        principal: context.principal.to_string(),
        event_type: DbAuditEventType::ProviderUsed,
        op_id: None,
        target: Some(provider_id.to_owned()),
        details: Some(details),
    };
    core.db
        .write(async |conn| {
            nexus_db::repo::audit::insert(conn, &event).await?;
            Ok(())
        })
        .await
}

/// Converts a stored row into the public DTO (never includes the key).
pub(crate) fn provider_dto(provider: &AiProvider) -> AiProviderDto {
    let locality = locality_dto(provider.locality);
    let effective = effective_locality(provider.locality, &provider.base_url);
    AiProviderDto {
        provider_id: provider.provider_id.clone(),
        kind: match provider.kind {
            ProviderKind::OpenAiCompatible => AiProviderKindDto::OpenAiCompatible,
        },
        display_name: provider.display_name.clone(),
        base_url: provider.base_url.clone(),
        default_model: provider.default_model.clone(),
        locality,
        effective_locality: locality_dto(effective),
        allow_file_content: provider.allow_file_content,
        enabled: provider.enabled,
        has_secret: provider.secret_ref.is_some(),
        created_at: provider.created_at,
        updated_at: provider.updated_at,
    }
}

/// Loads a provider or returns `NOT_FOUND` with `unknown_provider`.
pub(crate) async fn load_provider(core: &Core, provider_id: &str) -> Result<AiProvider> {
    let row = {
        let mut conn = core.db.read().await.map_err(db_error)?;
        provider_repo::get(&mut conn, provider_id)
            .await
            .map_err(db_error)?
    };
    row.ok_or_else(unknown_provider)
}

/// Effective locality per D-146: `local` without a loopback URL is treated as `cloud`.
#[must_use]
pub(crate) fn effective_locality(locality: ProviderLocality, base_url: &str) -> ProviderLocality {
    if locality == ProviderLocality::Local && !is_loopback_url(base_url) {
        ProviderLocality::Cloud
    } else {
        locality
    }
}

/// Whether a base URL points to a loopback host (`127.0.0.1`, `::1`, `localhost`).
#[must_use]
pub(crate) fn is_loopback_url(base_url: &str) -> bool {
    parse_base_url(base_url).is_ok_and(|parsed| parsed.loopback)
}

fn locality_dto(locality: ProviderLocality) -> AiProviderLocalityDto {
    match locality {
        ProviderLocality::Local => AiProviderLocalityDto::Local,
        ProviderLocality::Cloud => AiProviderLocalityDto::Cloud,
    }
}

fn provider_locality(locality: AiProviderLocalityDto) -> ProviderLocality {
    match locality {
        AiProviderLocalityDto::Local => ProviderLocality::Local,
        AiProviderLocalityDto::Cloud => ProviderLocality::Cloud,
    }
}

fn provider_kind(kind: AiProviderKindDto) -> Result<ProviderKind> {
    match kind {
        AiProviderKindDto::OpenAiCompatible => Ok(ProviderKind::OpenAiCompatible),
    }
}

fn validate_provider_id(provider_id: &str) -> Result<()> {
    let valid = (2..=40).contains(&provider_id.len())
        && provider_id
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
    if valid {
        Ok(())
    } else {
        Err(
            invalid("The provider identifier must be a slug of 2 to 40 characters [a-z0-9-]")
                .with_details(json!({ "reason": "invalid_provider_id" })),
        )
    }
}

fn validate_display_name(name: &str) -> Result<String> {
    let name = name.trim();
    let valid = !name.is_empty()
        && name.chars().count() <= MAX_DISPLAY_NAME_CHARS
        && !name.chars().any(char::is_control);
    if valid {
        Ok(name.to_owned())
    } else {
        Err(
            invalid("The display name must have 1 to 100 characters and no control characters")
                .with_details(json!({ "reason": "invalid_display_name" })),
        )
    }
}

fn validate_model(model: &str) -> Result<String> {
    let model = model.trim();
    let valid = !model.is_empty()
        && model.chars().count() <= MAX_MODEL_CHARS
        && !model.chars().any(char::is_control);
    if valid {
        Ok(model.to_owned())
    } else {
        Err(
            invalid("The model name must have 1 to 200 characters and no control characters")
                .with_details(json!({ "reason": "invalid_model" })),
        )
    }
}

fn validate_secret(secret: &str) -> Result<()> {
    if secret.is_empty()
        || secret.chars().count() > MAX_SECRET_CHARS
        || secret.chars().any(char::is_control)
    {
        return Err(invalid(
            "The secret must have 1 to 8192 characters and no control characters",
        ));
    }
    Ok(())
}

/// Validated base URL information.
struct BaseUrlInfo {
    loopback: bool,
}

fn validate_base_url(text: &str) -> Result<String> {
    let trimmed = text.trim();
    parse_base_url(trimmed).map_err(|_| {
        invalid("The base URL must be an https:// URL or a loopback http:// URL")
            .with_details(json!({ "reason": "invalid_base_url" }))
    })?;
    Ok(trimmed.to_owned())
}

fn parse_base_url(text: &str) -> std::result::Result<BaseUrlInfo, ()> {
    if text.is_empty()
        || text.chars().count() > MAX_BASE_URL_CHARS
        || text.chars().any(|c| c.is_control() || c.is_whitespace())
    {
        return Err(());
    }
    let (scheme, rest) = if let Some(rest) = text.strip_prefix("https://") {
        ("https", rest)
    } else if let Some(rest) = text.strip_prefix("http://") {
        ("http", rest)
    } else {
        return Err(());
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err(());
    }
    // Reject malformed queries/fragments only through basic checks; the adapter builds paths.
    let (host, port) = parse_authority(authority)?;
    if let Some(port) = port
        && (port == 0 || port > 65535)
    {
        return Err(());
    }
    let loopback = matches!(host.as_str(), "127.0.0.1" | "localhost" | "::1");
    if scheme == "http" && !loopback {
        return Err(());
    }
    Ok(BaseUrlInfo { loopback })
}

fn parse_authority(authority: &str) -> std::result::Result<(String, Option<u32>), ()> {
    if let Some(after) = authority.strip_prefix('[') {
        let (host, remainder) = after.split_once(']').ok_or(())?;
        if host.is_empty()
            || !host
                .chars()
                .all(|c| c.is_ascii_hexdigit() || c == ':' || c == '%')
        {
            return Err(());
        }
        let port = if remainder.is_empty() {
            None
        } else if let Some(port) = remainder.strip_prefix(':') {
            Some(parse_port(port)?)
        } else {
            return Err(());
        };
        return Ok((host.to_ascii_lowercase(), port));
    }
    if authority.matches(':').count() > 1 {
        return Err(());
    }
    let (host, port) = match authority.split_once(':') {
        Some((host, port)) => (host, Some(parse_port(port)?)),
        None => (authority, None),
    };
    if host.is_empty()
        || !host
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
    {
        return Err(());
    }
    Ok((host.to_ascii_lowercase(), port))
}

fn parse_port(text: &str) -> std::result::Result<u32, ()> {
    if text.is_empty() || !text.bytes().all(|byte| byte.is_ascii_digit()) {
        return Err(());
    }
    text.parse::<u32>().map_err(|_| ())
}

fn secret_store_error() -> NexusError {
    NexusError::new(
        ErrorCode::Internal,
        "The credential store reported an error",
    )
}

fn unknown_provider() -> NexusError {
    NexusError::new(ErrorCode::NotFound, "The AI provider does not exist")
        .with_details(json!({ "reason": "unknown_provider" }))
}

fn invalid(message: &str) -> NexusError {
    NexusError::new(ErrorCode::InvalidArgument, message)
}

fn unique_or_db(error: nexus_db::DbError) -> NexusError {
    if error.is_unique_violation() {
        invalid("A provider with this identifier exists")
            .with_details(json!({ "reason": "duplicate_provider" }))
    } else {
        db_error(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_base_urls_and_detects_loopback() {
        assert!(validate_base_url("https://api.example.com").is_ok());
        assert!(validate_base_url("https://api.example.com/v1/").is_ok());
        assert!(validate_base_url("http://127.0.0.1:11434").is_ok());
        assert!(validate_base_url("http://localhost").is_ok());
        assert!(validate_base_url("http://[::1]:8080").is_ok());
        assert!(validate_base_url("http://example.com").is_err());
        assert!(validate_base_url("http://127.0.0.1.evil.example").is_err());
        assert!(validate_base_url("http://localhost.evil.example").is_err());
        assert!(validate_base_url("ftp://127.0.0.1").is_err());
        assert!(validate_base_url("https://").is_err());
        assert!(validate_base_url("https://user:pass@api.example.com").is_err());
        assert!(is_loopback_url("http://127.0.0.1:1"));
        assert!(is_loopback_url("https://localhost"));
        assert!(is_loopback_url("http://[::1]"));
        assert!(!is_loopback_url("https://api.example.com"));
    }

    #[test]
    fn local_with_non_loopback_url_is_effectively_cloud() {
        assert_eq!(
            effective_locality(ProviderLocality::Local, "https://api.example.com"),
            ProviderLocality::Cloud
        );
        assert_eq!(
            effective_locality(ProviderLocality::Local, "http://127.0.0.1:11434"),
            ProviderLocality::Local
        );
        assert_eq!(
            effective_locality(ProviderLocality::Cloud, "http://127.0.0.1:11434"),
            ProviderLocality::Cloud
        );
    }
}
