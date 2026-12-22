//! `audit.export` and `diagnostics.report` (S8-04).
//!
//! The tests write only into `tempfile` folders and use a local mock server on `127.0.0.1` for
//! the chat marker; no real provider is contacted.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

use nexus_core::{ClientInfo, Core, CoreConfig, Event, Principal, RequestContext, SessionId};
use nexus_db::Db;
use nexus_db::repo::audit::{AuditEventType, NewAuditEvent, insert};
use nexus_protocol::{
    AiChatMessageDto, AiChatParams, AiContextFileRef, AiPrepareContextParams, AiProviderKindDto,
    AiProviderLocalityDto, AiProvidersAddParams, AiProvidersSetSecretParams, AuditEventTypeDto,
    AuditExportParams, DiagnosticsReportParams, ErrorCode, FilesCreateParams, PathRef, Request,
    Response, RootsAddParams, SettingValue, SettingsSetParams,
};
use serde_json::json;
use tempfile::TempDir;

const SECRET: &str = "sk-test-NEXUS-DO-NOT-LOG";
const FILE_MARKER: &str = "FILE-CONTENT-MARKER-DO-NOT-LEAK-7f3a";
const CHAT_MARKER: &str = "CHAT-TEXT-MARKER-DO-NOT-LEAK-91c2";

fn context(principal: Principal) -> RequestContext {
    RequestContext::new(
        principal,
        SessionId::new(),
        ClientInfo::new("audit-export-test", "0.0.0"),
    )
}

fn desktop() -> RequestContext {
    context(Principal::UserDesktop)
}

struct Env {
    temp: TempDir,
    data_dir: PathBuf,
    target_dir: PathBuf,
    core: Core,
}

impl Env {
    async fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let data_dir = temp.path().join("data");
        let target_dir = temp.path().join("chosen-target");
        fs::create_dir_all(&target_dir).unwrap();
        let config = CoreConfig::new("0.1.0-test", &data_dir).with_windows_build("10.0.22631");
        let core = Core::start(config, nexus_core::memory_store())
            .await
            .unwrap();
        Self {
            temp,
            data_dir,
            target_dir,
            core,
        }
    }

    fn target(&self) -> String {
        self.target_dir.to_str().unwrap().to_owned()
    }

    async fn create_sensitive_state(&self) {
        // Placeholder secret in the provider store: must never appear in export or report.
        self.core
            .handle(
                &desktop(),
                Request::AiProvidersAdd(AiProvidersAddParams {
                    provider_id: "local-mock".to_owned(),
                    kind: AiProviderKindDto::OpenAiCompatible,
                    display_name: "Mock".to_owned(),
                    base_url: spawn_mock_chat(),
                    default_model: "llama3".to_owned(),
                    locality: AiProviderLocalityDto::Local,
                    allow_file_content: Some(true),
                    enabled: Some(true),
                }),
            )
            .await
            .unwrap();
        self.core
            .handle(
                &desktop(),
                Request::AiProvidersSetSecret(AiProvidersSetSecretParams {
                    provider_id: "local-mock".to_owned(),
                    secret: SECRET.to_owned(),
                }),
            )
            .await
            .unwrap();

        // File content marker in a root, created through the normal file pipeline.
        let root_dir = self.temp.path().join("root");
        fs::create_dir_all(&root_dir).unwrap();
        let Response::RootsAdd(root) = self
            .core
            .handle(
                &desktop(),
                Request::RootsAdd(RootsAddParams {
                    path: root_dir.to_str().unwrap().to_owned(),
                    display_name: Some("Root".to_owned()),
                }),
            )
            .await
            .unwrap()
        else {
            panic!("wrong response");
        };
        let target = PathRef::Root {
            root_id: root.root_id,
            rel_path: "note.txt".to_owned(),
        };
        self.core
            .handle(
                &desktop(),
                Request::FilesCreate(FilesCreateParams {
                    target: target.clone(),
                    reason: None,
                    kind: nexus_protocol::CreateKind::File,
                    content: Some(FILE_MARKER.to_owned()),
                    conflict: nexus_protocol::ConflictPolicy::Fail,
                    confirm_no_snapshot: false,
                    dry_run: false,
                }),
            )
            .await
            .unwrap();

        // Chat text marker in a real request, so only the audit metadata exists afterwards.
        let Response::AiPrepareContext(preview) = self
            .core
            .handle(
                &desktop(),
                Request::AiPrepareContext(AiPrepareContextParams {
                    provider_id: "local-mock".to_owned(),
                    files: vec![AiContextFileRef {
                        root_id: root.root_id,
                        path: "note.txt".to_owned(),
                    }],
                }),
            )
            .await
            .unwrap()
        else {
            panic!("wrong response");
        };
        let mut events = self.core.subscribe();
        self.core
            .handle(
                &desktop(),
                Request::AiChat(AiChatParams {
                    request_id: "req-report-marker".to_owned(),
                    provider_id: "local-mock".to_owned(),
                    model: "llama3".to_owned(),
                    messages: vec![AiChatMessageDto {
                        role: "user".to_owned(),
                        content: format!("Please inspect {CHAT_MARKER}"),
                    }],
                    context_id: Some(preview.context_id),
                    confirmed: false,
                }),
            )
            .await
            .unwrap();
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let event = tokio::time::timeout(remaining, events.recv())
                .await
                .unwrap()
                .unwrap();
            if matches!(event, Event::AiDone { .. } | Event::AiError { .. }) {
                break;
            }
        }

        self.core
            .handle(
                &desktop(),
                Request::SettingsSet(SettingsSetParams {
                    key: "user.display_name".to_owned(),
                    value: SettingValue::Text("Test Person".to_owned()),
                }),
            )
            .await
            .unwrap();
    }

    async fn close(self) {
        self.core.shutdown().await;
        self.temp.close().unwrap();
    }
}

fn spawn_mock_chat() -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    std::thread::spawn(move || {
        let Ok((mut stream, _)) = listener.accept() else {
            return;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(3)));
        let mut buffer = Vec::new();
        let mut temp = [0_u8; 4096];
        let header_end = loop {
            match stream.read(&mut temp) {
                Ok(0) | Err(_) => return,
                Ok(read) => {
                    buffer.extend_from_slice(&temp[..read]);
                    if let Some(position) =
                        buffer.windows(4).position(|window| window == b"\r\n\r\n")
                    {
                        break position + 4;
                    }
                }
            }
        };
        let head = String::from_utf8_lossy(&buffer[..header_end - 4]).to_string();
        let content_length = head
            .lines()
            .find_map(|line| {
                let (name, value) = line.split_once(':')?;
                name.trim()
                    .eq_ignore_ascii_case("content-length")
                    .then(|| value.trim().parse::<usize>().ok())?
            })
            .unwrap_or(0);
        while buffer.len() < header_end + content_length {
            match stream.read(&mut temp) {
                Ok(0) | Err(_) => break,
                Ok(read) => buffer.extend_from_slice(&temp[..read]),
            }
        }
        let body =
            b"data: {\"choices\":[{\"delta\":{\"content\":\"answer-ok\"}}]}\n\ndata: [DONE]\n\n";
        let response = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
            body.len()
        );
        let _ = stream.write_all(response.as_bytes());
        let _ = stream.write_all(body);
        let _ = stream.flush();
    });
    format!("http://{addr}")
}

fn assert_report_folder_name(name: &str) {
    let suffix = name
        .strip_prefix("nexus-report-")
        .unwrap_or_else(|| panic!("unexpected report folder name {name}"));
    assert_eq!(suffix.len(), 15, "{name}");
    assert!(
        suffix[..8].bytes().all(|byte| byte.is_ascii_digit())
            && suffix.as_bytes()[8] == b'-'
            && suffix[9..].bytes().all(|byte| byte.is_ascii_digit()),
        "{name}"
    );
}

fn scan_tree_for_markers(folder: &Path) -> Vec<(PathBuf, &'static str)> {
    let mut hits = Vec::new();
    let mut stack = vec![folder.to_path_buf()];
    while let Some(current) = stack.pop() {
        for entry in fs::read_dir(&current).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let bytes = fs::read(&path).unwrap();
                for (name, marker) in [
                    ("secret", SECRET.as_bytes()),
                    ("file content", FILE_MARKER.as_bytes()),
                    ("chat text", CHAT_MARKER.as_bytes()),
                ] {
                    if bytes.windows(marker.len()).any(|window| window == marker) {
                        hits.push((path.clone(), name));
                    }
                }
            }
        }
    }
    hits
}

async fn insert_audit(data_dir: &Path, ts: i64, principal: &str, event_type: AuditEventType) {
    let db = Db::open(data_dir.join(r"database\nexus.db")).await.unwrap();
    db.write(async move |conn| {
        insert(
            conn,
            &NewAuditEvent {
                ts,
                principal: principal.to_owned(),
                event_type,
                op_id: None,
                target: Some("fixture".to_owned()),
                details: Some(json!({ "fixture": ts })),
            },
        )
        .await?;
        Ok::<(), nexus_db::DbError>(())
    })
    .await
    .unwrap();
    db.close().await;
}

#[tokio::test]
async fn audit_export_filters_writes_jsonl_and_never_overwrites() {
    let env = Env::new().await;
    env.create_sensitive_state().await;
    insert_audit(
        &env.data_dir,
        1_000,
        "agent:filter-one",
        AuditEventType::ToolCall,
    )
    .await;
    insert_audit(
        &env.data_dir,
        2_000,
        "agent:filter-two",
        AuditEventType::PermissionDenied,
    )
    .await;

    // Dry run computes the list/count and creates nothing.
    let Response::AuditExport(preview) = env
        .core
        .handle(
            &desktop(),
            Request::AuditExport(AuditExportParams {
                target_dir: env.target(),
                principal: Some("agent:filter-one".to_owned()),
                event_type: Some(AuditEventTypeDto::ToolCall),
                created_after: Some(500),
                created_before: Some(1_500),
                dry_run: true,
            }),
        )
        .await
        .unwrap()
    else {
        panic!("wrong response");
    };
    assert!(!preview.written);
    assert_eq!(preview.file_name, "nexus-audit.jsonl");
    assert_eq!(preview.event_count, 1);
    assert!(!env.target_dir.join("nexus-audit.jsonl").exists());

    // Actual export has one JSON object per line, with no extra fields.
    let Response::AuditExport(result) = env
        .core
        .handle(
            &desktop(),
            Request::AuditExport(AuditExportParams {
                target_dir: env.target(),
                principal: Some("agent:filter-one".to_owned()),
                event_type: Some(AuditEventTypeDto::ToolCall),
                created_after: Some(500),
                created_before: Some(1_500),
                dry_run: false,
            }),
        )
        .await
        .unwrap()
    else {
        panic!("wrong response");
    };
    assert!(result.written);
    assert_eq!(result.event_count, 1);
    let file = env.target_dir.join("nexus-audit.jsonl");
    let text = fs::read_to_string(&file).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.len(), 1);
    let value: serde_json::Value = serde_json::from_str(lines[0]).unwrap();
    let object = value.as_object().unwrap();
    let allowed = [
        "event_id",
        "ts",
        "principal",
        "event_type",
        "op_id",
        "target",
        "details",
    ];
    assert!(
        object.keys().all(|key| allowed.contains(&key.as_str())),
        "unexpected field in {text}"
    );
    assert_eq!(value["principal"], "agent:filter-one");
    assert_eq!(value["event_type"], "tool_call");
    assert_eq!(value["ts"], 1_000);

    // All events can be exported as well, and the sensitive markers never appear.
    let all_target = env.temp.path().join("all-target");
    fs::create_dir_all(&all_target).unwrap();
    let Response::AuditExport(all) = env
        .core
        .handle(
            &desktop(),
            Request::AuditExport(AuditExportParams {
                target_dir: all_target.to_str().unwrap().to_owned(),
                principal: None,
                event_type: None,
                created_after: None,
                created_before: None,
                dry_run: false,
            }),
        )
        .await
        .unwrap()
    else {
        panic!("wrong response");
    };
    assert!(all.event_count >= 3);
    let all_hits = scan_tree_for_markers(&all_target);
    assert!(all_hits.is_empty(), "export leaked data: {all_hits:?}");

    // Existing export file: ALREADY_EXISTS and the old content stays untouched.
    let before = fs::read(&file).unwrap();
    let error = env
        .core
        .handle(
            &desktop(),
            Request::AuditExport(AuditExportParams {
                target_dir: env.target(),
                principal: None,
                event_type: None,
                created_after: None,
                created_before: None,
                dry_run: false,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::AlreadyExists);
    assert_eq!(fs::read(&file).unwrap(), before);

    // Target folder that denies writing: IO_ERROR, no file appears.
    let locked = env.temp.path().join("locked-target");
    fs::create_dir_all(&locked).unwrap();
    let deny = DenyWrite::new(&locked);
    let error = env
        .core
        .handle(
            &desktop(),
            Request::AuditExport(AuditExportParams {
                target_dir: locked.to_str().unwrap().to_owned(),
                principal: None,
                event_type: None,
                created_after: None,
                created_before: None,
                dry_run: false,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::IoError);
    assert!(!locked.join("nexus-audit.jsonl").exists());
    drop(deny);

    env.close().await;
}

#[tokio::test]
async fn report_package_has_metadata_settings_sanitized_logs_and_no_markers() {
    let env = Env::new().await;
    env.create_sensitive_state().await;
    let logs_dir = env.data_dir.join("logs");
    fs::create_dir_all(&logs_dir).unwrap();
    let profile = std::env::var("USERPROFILE").unwrap_or_else(|_| r"C:\Users\test-user".to_owned());
    let username = std::env::var("USERNAME").unwrap_or_else(|_| "test-user".to_owned());
    let profile_forward = profile.replace('\\', "/");
    let profile_escaped = profile.replace('\\', "\\\\");
    fs::write(
        logs_dir.join("nexusd.log.2026-12-20"),
        "INFO older log line\n",
    )
    .unwrap();
    fs::write(
        logs_dir.join("nexusd.log.2026-12-21"),
        format!(
            "INFO nexusd ready at {profile}\\Documents\\report.txt\n\
             INFO forward {profile_forward}/Documents/report.txt\n\
             INFO json {{\"path\":\"{profile_escaped}\\\\Documents\\\\report.txt\"}}\n"
        ),
    )
    .unwrap();
    fs::write(logs_dir.join("not-a-log.txt"), "must not be included\n").unwrap();

    let Response::DiagnosticsReport(preview) = env
        .core
        .handle(
            &desktop(),
            Request::DiagnosticsReport(DiagnosticsReportParams {
                target_dir: env.target(),
                dry_run: true,
            }),
        )
        .await
        .unwrap()
    else {
        panic!("wrong response");
    };
    assert!(!preview.written);
    assert_report_folder_name(&preview.folder_name);
    let preview_folder = preview.folder_name.clone();
    assert_eq!(preview.version, "0.1.0-test");
    assert_eq!(preview.windows_build, "10.0.22631");
    assert_eq!(
        preview.files,
        vec![
            format!("{preview_folder}/report.json"),
            format!("{preview_folder}/settings.json"),
            format!("{preview_folder}/logs/nexusd.log.2026-12-21"),
            format!("{preview_folder}/logs/nexusd.log.2026-12-20"),
        ]
    );
    assert!(!env.target_dir.join(&preview_folder).exists());

    let Response::DiagnosticsReport(result) = env
        .core
        .handle(
            &desktop(),
            Request::DiagnosticsReport(DiagnosticsReportParams {
                target_dir: env.target(),
                dry_run: false,
            }),
        )
        .await
        .unwrap()
    else {
        panic!("wrong response");
    };
    assert!(result.written);
    assert_report_folder_name(&result.folder_name);
    let package = env.target_dir.join(&result.folder_name);
    let prefix = format!("{}/", result.folder_name);
    for file in &result.files {
        let relative = file.strip_prefix(&prefix).unwrap();
        let path = package.join(relative.replace('/', "\\"));
        assert!(path.is_file(), "missing {}", path.display());
    }
    assert!(!package.join("logs").join("not-a-log.txt").exists());

    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(package.join("report.json")).unwrap()).unwrap();
    assert_eq!(report["version"], "0.1.0-test");
    assert_eq!(report["windows_build"], "10.0.22631");
    assert!(report["generated_at"].as_i64().is_some());

    let settings_text = fs::read_to_string(package.join("settings.json")).unwrap();
    let settings: serde_json::Value = serde_json::from_str(&settings_text).unwrap();
    let settings = settings["settings"].as_array().unwrap();
    assert!(!settings.is_empty());
    assert!(
        settings
            .iter()
            .all(|entry| entry["key"] != "user.display_name"),
        "the display name must not be part of the report package"
    );
    assert!(!settings_text.contains("Test Person"));
    assert!(
        settings
            .iter()
            .all(|entry| !entry["key"].as_str().unwrap().contains("secret"))
    );

    let log_text = fs::read_to_string(package.join(r"logs\nexusd.log.2026-12-21")).unwrap();
    assert!(log_text.contains("%USERPROFILE%"), "{log_text}");
    assert!(!log_text.contains(&profile), "{log_text}");
    assert!(!log_text.contains(&profile_escaped), "{log_text}");
    assert!(!log_text.contains(&profile_forward), "{log_text}");
    if !username.is_empty() && username != "test-user" {
        assert!(!log_text.contains(&username), "{log_text}");
    }

    let hits = scan_tree_for_markers(&env.target_dir);
    assert!(hits.is_empty(), "report package leaked data: {hits:?}");

    // Two packages one after another in the same target folder both succeed, have different
    // timestamped folders, and never touch the first package.
    fs::write(package.join("sentinel.txt"), "keep me").unwrap();
    let Response::DiagnosticsReport(second) = env
        .core
        .handle(
            &desktop(),
            Request::DiagnosticsReport(DiagnosticsReportParams {
                target_dir: env.target(),
                dry_run: false,
            }),
        )
        .await
        .unwrap()
    else {
        panic!("wrong response");
    };
    assert!(second.written);
    assert_report_folder_name(&second.folder_name);
    assert_ne!(second.folder_name, result.folder_name);
    let second_package = env.target_dir.join(&second.folder_name);
    let second_prefix = format!("{}/", second.folder_name);
    for file in &second.files {
        let relative = file.strip_prefix(&second_prefix).unwrap();
        let path = second_package.join(relative.replace('/', "\\"));
        assert!(path.is_file(), "missing {}", path.display());
    }
    assert_eq!(
        fs::read_to_string(package.join("sentinel.txt")).unwrap(),
        "keep me"
    );

    // Target folder that denies writing: IO_ERROR, no report folder appears.
    let locked = env.temp.path().join("locked-report-target");
    fs::create_dir_all(&locked).unwrap();
    let deny = DenyWrite::new(&locked);
    let error = env
        .core
        .handle(
            &desktop(),
            Request::DiagnosticsReport(DiagnosticsReportParams {
                target_dir: locked.to_str().unwrap().to_owned(),
                dry_run: false,
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::IoError);
    drop(deny);
    let leftover = fs::read_dir(&locked)
        .unwrap()
        .filter_map(|entry| entry.ok())
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .starts_with("nexus-report-")
        })
        .count();
    assert_eq!(leftover, 0);

    env.close().await;
}

#[tokio::test]
async fn audit_export_and_report_are_desktop_only_and_audit_denials() {
    let env = Env::new().await;
    for principal in [Principal::UserCli, Principal::Agent("someone".to_owned())] {
        let ctx = context(principal);
        for request in [
            Request::AuditExport(AuditExportParams {
                target_dir: env.target(),
                principal: None,
                event_type: None,
                created_after: None,
                created_before: None,
                dry_run: false,
            }),
            Request::DiagnosticsReport(DiagnosticsReportParams {
                target_dir: env.target(),
                dry_run: false,
            }),
        ] {
            let error = env.core.handle(&ctx, request).await.unwrap_err();
            assert_eq!(error.code, ErrorCode::PermissionDenied);
        }
    }
    let db = Db::open(env.data_dir.join(r"database\nexus.db"))
        .await
        .unwrap();
    let rows: Vec<(String, Option<String>)> = sqlx::query_as(
        "SELECT principal, details_json FROM audit_events WHERE event_type = 'permission_denied'",
    )
    .fetch_all(&mut *db.read().await.unwrap())
    .await
    .unwrap();
    db.close().await;
    for method in ["audit.export", "diagnostics.report"] {
        for principal in ["user:cli", "agent:someone"] {
            assert!(
                rows.iter().any(|(row_principal, details)| {
                    row_principal == principal
                        && details.as_deref().is_some_and(|text| text.contains(method))
                }),
                "missing denial audit for {principal} / {method}"
            );
        }
    }
    assert!(!env.target_dir.join("nexus-audit.jsonl").exists());
    assert_eq!(fs::read_dir(&env.target_dir).unwrap().count(), 0);
    env.close().await;
}

struct DenyWrite {
    path: PathBuf,
    user: String,
}

impl DenyWrite {
    fn new(path: &Path) -> Self {
        let user = std::env::var("USERNAME").unwrap_or_else(|_| "Everyone".to_owned());
        let status = Command::new("icacls")
            .arg(path)
            .arg("/deny")
            .arg(format!("{user}:(OI)(CI)(W)"))
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap();
        assert!(
            status.success(),
            "icacls /deny failed for {}",
            path.display()
        );
        Self {
            path: path.to_path_buf(),
            user,
        }
    }
}

impl Drop for DenyWrite {
    fn drop(&mut self) {
        let _ = Command::new("icacls")
            .arg(&self.path)
            .arg("/remove:d")
            .arg(&self.user)
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status();
    }
}
