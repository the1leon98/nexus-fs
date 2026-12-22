//! `ai.prepare_context`: builds the preview of files that could be sent to a provider (S7-03).
//!
//! Files are read through `RootHandle`/`ScopedPath`, filtered through the central sensitive-file
//! protection list, limited to valid UTF-8 and bounded by `ai.max_context_bytes`. The contents
//! stay only in memory for ten minutes and are usable once.

use std::collections::HashMap;

use nexus_db::repo::ai_providers::ProviderLocality;
use nexus_db::repo::roots::StorageRoot;
use nexus_filesystem::{
    EntryKind, Links, RootHandle, hash_bytes, is_protected, is_protected_path, read_range, stat,
};
use nexus_protocol::{
    AiContextFileDto, AiContextSkipReason, AiMissingKey, AiPrepareContextParams,
    AiPrepareContextResult, AiSkippedFileDto, ErrorCode, NexusError, RootId,
};
use serde_json::json;

use super::{
    AI_CONTEXT_TTL_MS, MAX_CONTEXT_FILES, StoredContextItem, effective_locality, invalid,
    load_provider, locality_dto, provider_dto, validate_provider_id,
};
use crate::context::RequestContext;
use crate::error::{Result, blocking, db_error, fs_error};
use crate::settings;
use crate::{Core, roots};

enum ReadOutcome {
    Included {
        content: String,
        bytes: u64,
        hash: String,
    },
    Skipped(AiContextSkipReason),
}

/// `ai.prepare_context` (only `user:desktop`, enforced by the dispatcher).
pub(crate) async fn prepare_context(
    core: &Core,
    _context: &RequestContext,
    params: AiPrepareContextParams,
) -> Result<AiPrepareContextResult> {
    validate_provider_id(&params.provider_id)?;
    if params.files.len() > MAX_CONTEXT_FILES {
        return Err(too_large(
            "At most 50 files can be added to one context",
            "too_many_files",
        ));
    }
    let provider_row = load_provider(core, &params.provider_id).await?;
    if !provider_row.enabled {
        return Err(provider_disabled());
    }
    let max_bytes = settings::ai_context_max_bytes(&core.db)
        .await
        .map_err(db_error)?;

    let mut root_rows: HashMap<RootId, StorageRoot> = HashMap::new();
    let mut files = Vec::new();
    let mut skipped = Vec::new();
    let mut stored_items = Vec::new();
    let mut total_bytes = 0_u64;

    for file in params.files {
        let root = match root_rows.get(&file.root_id) {
            Some(root) => root.clone(),
            None => {
                let root = roots::find(core, file.root_id).await?;
                root_rows.insert(file.root_id, root.clone());
                root
            }
        };
        let remaining = max_bytes.saturating_sub(total_bytes);
        let requested_path = file.path.clone();
        let outcome =
            blocking(move || read_context_file(&root, &requested_path, remaining)).await?;
        match outcome {
            ReadOutcome::Skipped(reason) => skipped.push(AiSkippedFileDto {
                root_id: file.root_id,
                path: file.path,
                reason,
            }),
            ReadOutcome::Included {
                content,
                bytes,
                hash,
            } => {
                total_bytes = total_bytes.saturating_add(bytes);
                files.push(AiContextFileDto {
                    root_id: file.root_id,
                    path: file.path.clone(),
                    bytes,
                    hash: hash.clone(),
                });
                stored_items.push(StoredContextItem {
                    root_id: file.root_id,
                    path: file.path,
                    hash,
                    bytes,
                    content,
                });
            }
        }
    }

    let effective = effective_locality(provider_row.locality, &provider_row.base_url);
    let effective_dto = locality_dto(effective);
    let leaves_device = effective == ProviderLocality::Cloud;
    let missing_keys = missing_keys(
        provider_row.allow_file_content,
        effective,
        false,
        !stored_items.is_empty(),
        &stored_items,
        &root_rows,
    );

    let expires_at_ms = core.clock.now_ms().saturating_add(AI_CONTEXT_TTL_MS);
    let context_id = core.ai.store_context(
        provider_row.provider_id.clone(),
        expires_at_ms,
        stored_items,
    );

    Ok(AiPrepareContextResult {
        context_id,
        provider: provider_dto(&provider_row),
        files,
        skipped,
        total_bytes,
        effective_locality: effective_dto,
        leaves_device,
        missing_keys,
    })
}

/// Computes the keys that are still missing for sending these files (D-146).
pub(super) fn missing_keys(
    allow_file_content: bool,
    effective: ProviderLocality,
    confirmed: bool,
    has_files: bool,
    items: &[StoredContextItem],
    root_rows: &HashMap<RootId, StorageRoot>,
) -> Vec<AiMissingKey> {
    let mut missing = Vec::new();
    if !has_files {
        return missing;
    }
    if !allow_file_content {
        missing.push(AiMissingKey::ProviderAllowFileContent);
    }
    if effective == ProviderLocality::Cloud {
        let any_root_denied = items.iter().any(|item| {
            root_rows
                .get(&item.root_id)
                .is_none_or(|root| !root.ai_cloud_allowed)
        });
        if any_root_denied {
            missing.push(AiMissingKey::RootAiCloudAllowed);
        }
        if !confirmed {
            missing.push(AiMissingKey::UserConfirmation);
        }
    }
    missing
}

fn read_context_file(
    root: &StorageRoot,
    requested_path: &str,
    remaining: u64,
) -> Result<ReadOutcome> {
    if is_protected_path(requested_path) {
        return Ok(ReadOutcome::Skipped(AiContextSkipReason::SensitiveFile));
    }
    let root_path = roots::current_path(root)?;
    let handle = RootHandle::open(&root_path).map_err(fs_error)?;
    let links = if root.follow_reparse_points {
        Links::FollowInto(&[])
    } else {
        Links::Deny
    };
    let object = handle.scope(requested_path, links).map_err(fs_error)?;
    if is_protected(&object).map_err(fs_error)? {
        return Ok(ReadOutcome::Skipped(AiContextSkipReason::SensitiveFile));
    }
    let metadata = stat(&object).map_err(fs_error)?;
    if metadata.kind != EntryKind::File {
        return Err(invalid("Only files can be added to an AI context")
            .with_details(json!({ "reason": "not_a_file" })));
    }

    // Read one byte more than allowed to detect an oversized file without reading it all.
    let cap = remaining.saturating_add(1);
    let max_read = usize::try_from(cap).map_err(|_| {
        too_large(
            "The AI context exceeds the configured size limit",
            "context_too_large",
        )
    })?;
    let part = read_range(&object, 0, max_read).map_err(fs_error)?;
    if part.truncated || u64::try_from(part.bytes.len()).unwrap_or(u64::MAX) > remaining {
        return Err(too_large(
            "The AI context exceeds the configured size limit",
            "context_too_large",
        ));
    }
    let Ok(text) = std::str::from_utf8(&part.bytes) else {
        return Ok(ReadOutcome::Skipped(AiContextSkipReason::BinaryContent));
    };
    if text.contains('\0') {
        return Ok(ReadOutcome::Skipped(AiContextSkipReason::BinaryContent));
    }
    let hash = format!("blake3:{}", hash_bytes(&part.bytes).to_hex());
    Ok(ReadOutcome::Included {
        content: text.to_owned(),
        bytes: u64::try_from(part.bytes.len()).unwrap_or(u64::MAX),
        hash,
    })
}

pub(super) fn provider_disabled() -> NexusError {
    NexusError::new(ErrorCode::ProviderError, "The AI provider is disabled")
        .with_details(json!({ "reason": "provider_disabled" }))
}

pub(super) fn too_large(message: &str, reason: &str) -> NexusError {
    NexusError::new(ErrorCode::TooLarge, message).with_details(json!({ "reason": reason }))
}
