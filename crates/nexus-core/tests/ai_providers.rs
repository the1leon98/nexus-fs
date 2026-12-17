//! AI provider management, secret storage and permission tests (S7-01, SEC-23 part 1).

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::Path;
use std::sync::Arc;

use nexus_core::{
    ClientInfo, Core, CoreConfig, MemorySecretStore, Principal, RequestContext, SecretError,
    SecretStore, SessionId,
};
use nexus_db::Db;
use nexus_protocol::{
    AiProviderKindDto, AiProviderLocalityDto, AiProvidersAddParams, AiProvidersListParams,
    AiProvidersRemoveParams, AiProvidersSetSecretParams, AiProvidersTestParams,
    AiProvidersUpdateParams, ErrorCode, Request, Response,
};

const SECRET: &str = "sk-test-NEXUS-DO-NOT-LOG";

fn context(principal: Principal) -> RequestContext {
    RequestContext::new(
        principal,
        SessionId::new(),
        ClientInfo::new("ai-providers-test", "0.0.0"),
    )
}

fn desktop() -> RequestContext {
    context(Principal::UserDesktop)
}

fn add_params(provider_id: &str, base_url: &str, locality: AiProviderLocalityDto) -> Request {
    Request::AiProvidersAdd(AiProvidersAddParams {
        provider_id: provider_id.to_owned(),
        kind: AiProviderKindDto::OpenAiCompatible,
        display_name: "Ollama".to_owned(),
        base_url: base_url.to_owned(),
        default_model: "llama3".to_owned(),
        locality,
        allow_file_content: Some(false),
        enabled: Some(true),
    })
}

fn database_path(data_dir: &Path) -> std::path::PathBuf {
    data_dir.join("database").join("nexus.db")
}

fn scan_folder_for_bytes(folder: &Path, needle: &[u8]) -> Vec<String> {
    let mut hits = Vec::new();
    let mut stack = vec![folder.to_path_buf()];
    while let Some(current) = stack.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if let Ok(bytes) = fs::read(&path)
                && bytes.windows(needle.len()).any(|window| window == needle)
            {
                hits.push(path.display().to_string());
            }
        }
    }
    hits
}

#[tokio::test]
async fn provider_lifecycle_never_leaks_the_secret_sec23_part1() {
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("data");
    let store = Arc::new(MemorySecretStore::new());
    let secrets: Arc<dyn SecretStore> = store.clone();
    let core = Core::start(CoreConfig::new("0.1.0-test", &data_dir), secrets)
        .await
        .unwrap();

    let mut answers = Vec::new();
    let call = |request: Request| {
        let core = &core;
        async move {
            let response = core.handle(&desktop(), request).await;
            let text = match &response {
                Ok(response) => serde_json::to_string(response).unwrap(),
                Err(error) => serde_json::to_string(error).unwrap(),
            };
            assert!(!text.contains(SECRET), "response leaked the secret: {text}");
            (response, text)
        }
    };

    let (response, text) = call(add_params(
        "local-ollama",
        "http://127.0.0.1:11434",
        AiProviderLocalityDto::Local,
    ))
    .await;
    assert!(matches!(response, Ok(Response::AiProvidersAdd(_))));
    answers.push(text);

    let (response, text) = call(Request::AiProvidersSetSecret(AiProvidersSetSecretParams {
        provider_id: "local-ollama".to_owned(),
        secret: SECRET.to_owned(),
    }))
    .await;
    match response {
        Ok(Response::AiProvidersSetSecret(result)) => {
            assert_eq!(result.provider_id, "local-ollama");
            assert!(result.has_secret);
        }
        other => panic!("wrong response: {other:?}"),
    }
    answers.push(text);
    assert_eq!(store.get("local-ollama").unwrap().as_deref(), Some(SECRET));

    let (response, text) = call(Request::AiProvidersList(AiProvidersListParams {})).await;
    match response {
        Ok(Response::AiProvidersList(result)) => {
            assert_eq!(result.providers.len(), 1);
            assert!(result.providers[0].has_secret);
            assert_eq!(
                result.providers[0].effective_locality,
                AiProviderLocalityDto::Local
            );
        }
        other => panic!("wrong response: {other:?}"),
    }
    answers.push(text);

    let (response, text) = call(Request::AiProvidersUpdate(AiProvidersUpdateParams {
        provider_id: "local-ollama".to_owned(),
        kind: Some(AiProviderKindDto::OpenAiCompatible),
        display_name: Some("Local model".to_owned()),
        base_url: None,
        default_model: Some("qwen2.5".to_owned()),
        locality: Some(AiProviderLocalityDto::Local),
        allow_file_content: Some(true),
        enabled: Some(true),
    }))
    .await;
    match response {
        Ok(Response::AiProvidersUpdate(result)) => {
            assert_eq!(result.provider.display_name, "Local model");
            assert_eq!(result.provider.default_model, "qwen2.5");
            assert!(result.provider.allow_file_content);
            assert!(result.provider.has_secret, "update keeps the stored key");
        }
        other => panic!("wrong response: {other:?}"),
    }
    answers.push(text);
    assert_eq!(store.get("local-ollama").unwrap().as_deref(), Some(SECRET));

    let (response, text) = call(Request::AiProvidersRemove(AiProvidersRemoveParams {
        provider_id: "local-ollama".to_owned(),
    }))
    .await;
    assert!(matches!(response, Ok(Response::AiProvidersRemove(_))));
    answers.push(text);
    assert_eq!(store.get("local-ollama").unwrap(), None);

    let (response, text) = call(Request::AiProvidersList(AiProvidersListParams {})).await;
    match response {
        Ok(Response::AiProvidersList(result)) => assert!(result.providers.is_empty()),
        other => panic!("wrong response: {other:?}"),
    }
    answers.push(text);

    // Audit table must not contain the secret; settings_changed events were written.
    let db = Db::open(database_path(&data_dir)).await.unwrap();
    let rows: Vec<(String, Option<String>, Option<String>)> = sqlx::query_as(
        "SELECT event_type, target, details_json FROM audit_events ORDER BY event_id",
    )
    .fetch_all(&mut *db.read().await.unwrap())
    .await
    .unwrap();
    assert!(!rows.is_empty(), "provider changes must be audited");
    assert!(
        rows.iter()
            .any(|row| row.1.as_deref() == Some("ai.providers.local-ollama"))
    );
    for (event_type, target, details) in &rows {
        for part in [
            event_type.as_str(),
            target.as_deref().unwrap_or(""),
            details.as_deref().unwrap_or(""),
        ] {
            assert!(!part.contains(SECRET), "audit leaked the secret: {part}");
        }
    }
    db.close().await;

    // No answer, log, audit row or SQLite file byte contains the placeholder.
    for answer in &answers {
        assert!(!answer.contains(SECRET));
    }
    core.shutdown().await;
    let hits = scan_folder_for_bytes(&data_dir, SECRET.as_bytes());
    assert!(hits.is_empty(), "secret found in files: {hits:?}");
    temp.close().unwrap();
}

#[tokio::test]
async fn local_with_non_loopback_url_is_effectively_cloud() {
    let temp = tempfile::tempdir().unwrap();
    let store = Arc::new(MemorySecretStore::new());
    let core = Core::start(
        CoreConfig::new("0.1.0-test", temp.path().join("data")),
        store,
    )
    .await
    .unwrap();

    let response = core
        .handle(
            &desktop(),
            add_params(
                "fake-local",
                "https://api.example.com",
                AiProviderLocalityDto::Local,
            ),
        )
        .await
        .unwrap();
    match response {
        Response::AiProvidersAdd(result) => {
            assert_eq!(result.provider.locality, AiProviderLocalityDto::Local);
            assert_eq!(
                result.provider.effective_locality,
                AiProviderLocalityDto::Cloud
            );
        }
        other => panic!("wrong response: {other:?}"),
    }

    let response = core
        .handle(
            &desktop(),
            Request::AiProvidersList(AiProvidersListParams {}),
        )
        .await
        .unwrap();
    match response {
        Response::AiProvidersList(result) => {
            assert_eq!(
                result.providers[0].effective_locality,
                AiProviderLocalityDto::Cloud
            );
        }
        other => panic!("wrong response: {other:?}"),
    }

    core.shutdown().await;
    temp.close().unwrap();
}

#[tokio::test]
async fn invalid_urls_are_rejected() {
    let temp = tempfile::tempdir().unwrap();
    let store = Arc::new(MemorySecretStore::new());
    let core = Core::start(
        CoreConfig::new("0.1.0-test", temp.path().join("data")),
        store,
    )
    .await
    .unwrap();

    let error = core
        .handle(
            &desktop(),
            add_params(
                "bad-http",
                "http://example.com",
                AiProviderLocalityDto::Cloud,
            ),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    assert_eq!(error.details.unwrap()["reason"], "invalid_base_url");

    let error = core
        .handle(
            &desktop(),
            add_params(
                "bad-local",
                "http://localhost.evil.example",
                AiProviderLocalityDto::Local,
            ),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgument);

    core.shutdown().await;
    temp.close().unwrap();
}

#[tokio::test]
async fn cli_and_agents_are_denied_for_all_ai_providers_methods_with_audit() {
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("data");
    let store = Arc::new(MemorySecretStore::new());
    let secrets: Arc<dyn SecretStore> = store.clone();
    let core = Core::start(CoreConfig::new("0.1.0-test", &data_dir), secrets)
        .await
        .unwrap();

    // Create one provider so update/remove/set_secret have a target to be denied on.
    core.handle(
        &desktop(),
        add_params(
            "local-ollama",
            "http://127.0.0.1:11434",
            AiProviderLocalityDto::Local,
        ),
    )
    .await
    .unwrap();

    let requests = [
        Request::AiProvidersList(AiProvidersListParams {}),
        add_params(
            "other-provider",
            "http://127.0.0.1:11434",
            AiProviderLocalityDto::Local,
        ),
        Request::AiProvidersUpdate(AiProvidersUpdateParams {
            provider_id: "local-ollama".to_owned(),
            kind: None,
            display_name: Some("Changed".to_owned()),
            base_url: None,
            default_model: None,
            locality: None,
            allow_file_content: None,
            enabled: None,
        }),
        Request::AiProvidersRemove(AiProvidersRemoveParams {
            provider_id: "local-ollama".to_owned(),
        }),
        Request::AiProvidersSetSecret(AiProvidersSetSecretParams {
            provider_id: "local-ollama".to_owned(),
            secret: SECRET.to_owned(),
        }),
        Request::AiProvidersTest(AiProvidersTestParams {
            provider_id: "local-ollama".to_owned(),
        }),
    ];
    let principals = [
        ("user:cli", Principal::UserCli),
        ("agent:x", Principal::Agent("x".to_owned())),
    ];
    for (name, principal) in &principals {
        for request in &requests {
            let method = request.method_name();
            let error = core
                .handle(&context(principal.clone()), request.clone())
                .await
                .unwrap_err();
            assert_eq!(error.code, ErrorCode::PermissionDenied, "{name} {method}");
            assert!(!error.message.contains(SECRET));
        }
    }
    assert_eq!(
        store.get("local-ollama").unwrap(),
        None,
        "no denied call stores a secret"
    );

    let db = Db::open(database_path(&data_dir)).await.unwrap();
    let rows: Vec<(String, String, Option<String>)> = sqlx::query_as(
        "SELECT principal, event_type, details_json FROM audit_events \
         WHERE event_type = 'permission_denied'",
    )
    .fetch_all(&mut *db.read().await.unwrap())
    .await
    .unwrap();
    assert_eq!(rows.len(), principals.len() * requests.len());
    for (name, _) in &principals {
        for request in &requests {
            let method = request.method_name();
            assert!(
                rows.iter().any(|(principal, _, details)| {
                    principal == name
                        && details.as_deref().is_some_and(|text| text.contains(method))
                }),
                "missing permission_denied audit for {name} {method}"
            );
        }
    }
    db.close().await;

    core.shutdown().await;
    temp.close().unwrap();
}

#[derive(Debug)]
struct FailingStore;

impl SecretStore for FailingStore {
    fn get(&self, _provider_id: &str) -> Result<Option<String>, SecretError> {
        Err(SecretError)
    }

    fn set(&self, _provider_id: &str, _secret: &str) -> Result<(), SecretError> {
        Err(SecretError)
    }

    fn delete(&self, _provider_id: &str) -> Result<(), SecretError> {
        Err(SecretError)
    }
}

#[tokio::test]
async fn secret_store_errors_are_internal_and_hide_backend_details() {
    let temp = tempfile::tempdir().unwrap();
    let core = Core::start(
        CoreConfig::new("0.1.0-test", temp.path().join("data")),
        Arc::new(FailingStore),
    )
    .await
    .unwrap();
    core.handle(
        &desktop(),
        add_params(
            "local-ollama",
            "http://127.0.0.1:11434",
            AiProviderLocalityDto::Local,
        ),
    )
    .await
    .unwrap();

    let error = core
        .handle(
            &desktop(),
            Request::AiProvidersSetSecret(AiProvidersSetSecretParams {
                provider_id: "local-ollama".to_owned(),
                secret: SECRET.to_owned(),
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::Internal);
    assert_eq!(error.message, "The credential store reported an error");
    assert!(!error.message.contains(SECRET));
    assert!(!serde_json::to_string(&error).unwrap().contains(SECRET));

    let error = core
        .handle(
            &desktop(),
            Request::AiProvidersRemove(AiProvidersRemoveParams {
                provider_id: "local-ollama".to_owned(),
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::Internal);
    assert_eq!(error.message, "The credential store reported an error");

    core.shutdown().await;
    temp.close().unwrap();
}
