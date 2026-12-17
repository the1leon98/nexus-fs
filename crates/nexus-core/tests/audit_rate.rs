//! Audit view and agent rate limits (S6-08).

#![allow(clippy::unwrap_used)]

use std::sync::Arc;
use std::time::Duration;

use nexus_core::{ClientInfo, Core, CoreConfig, Principal, RequestContext, SessionId, TestClock};
use nexus_db::Db;
use nexus_db::repo::audit::{self, AuditEventType, AuditFilter, NewAuditEvent};
use nexus_protocol::{
    AuditEventTypeDto, AuditListParams, ErrorCode, ProfilesCreateParams, Request, Response,
    SystemStatusParams,
};
use serde_json::json;
use tempfile::TempDir;

struct Setup {
    core: Core,
    db: Db,
    temp: TempDir,
}

impl Setup {
    async fn new(clock: Option<Arc<TestClock>>) -> Self {
        let temp = tempfile::tempdir().unwrap();
        let config = CoreConfig::new("0.1.0-test", temp.path().join("data"));
        let core = match clock {
            Some(clock) => Core::start_with_clock(
                config,
                nexus_core::memory_store(),
                clock,
                Duration::from_secs(60),
            )
            .await
            .unwrap(),
            None => Core::start(config, nexus_core::memory_store())
                .await
                .unwrap(),
        };
        let db = Db::open(temp.path().join(r"data\database\nexus.db"))
            .await
            .unwrap();
        Self { core, db, temp }
    }

    async fn close(self) {
        self.core.shutdown().await;
        self.db.close().await;
        self.temp.close().unwrap();
    }

    async fn create_profile(&self, profile_id: &str, rate_limit: Option<u32>) {
        self.core
            .handle(
                &user(),
                Request::ProfilesCreate(ProfilesCreateParams {
                    profile_id: profile_id.to_owned(),
                    display_name: "Test agent".to_owned(),
                    enabled: None,
                    rate_limit_per_min: rate_limit,
                    max_read_bytes: None,
                }),
            )
            .await
            .unwrap();
    }
}

fn context(principal: Principal) -> RequestContext {
    RequestContext::new(
        principal,
        SessionId::new(),
        ClientInfo::new("audit-test", "0.0.0"),
    )
}

fn user() -> RequestContext {
    context(Principal::UserDesktop)
}

fn cli() -> RequestContext {
    context(Principal::UserCli)
}

fn agent(profile_id: &str) -> RequestContext {
    context(Principal::Agent(profile_id.to_owned()))
}

#[tokio::test]
async fn the_121st_agent_call_in_a_minute_is_rate_limited_and_audited_once() {
    let start = 1_764_832_800_000_i64;
    let clock = Arc::new(TestClock::new(start));
    let setup = Setup::new(Some(Arc::clone(&clock))).await;
    setup.create_profile("busy-agent", None).await;
    let ctx = agent("busy-agent");

    for index in 0..120 {
        let response = setup
            .core
            .handle(&ctx, Request::SystemStatus(SystemStatusParams {}))
            .await
            .unwrap_or_else(|error| panic!("call {index} must pass: {error:?}"));
        assert!(matches!(response, Response::SystemStatus(_)));
    }

    // 121st call in the same minute is refused with retry_after_ms.
    let error = setup
        .core
        .handle(&ctx, Request::SystemStatus(SystemStatusParams {}))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::RateLimited);
    assert!(error.retryable);
    assert_eq!(error.details.as_ref().unwrap()["retry_after_ms"], 60_000);

    // 122nd call is refused too, without another audit entry for the burst.
    let error = setup
        .core
        .handle(&ctx, Request::SystemStatus(SystemStatusParams {}))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::RateLimited);

    let events = {
        let mut conn = setup.db.read().await.unwrap();
        audit::list_filtered(
            &mut conn,
            &AuditFilter {
                principal: Some("agent:busy-agent".to_owned()),
                event_type: Some(AuditEventType::ToolCall),
                ..AuditFilter::default()
            },
            None,
            500,
        )
        .await
        .unwrap()
    };
    let limited: Vec<_> = events
        .iter()
        .filter(|event| {
            event.event.details.as_ref().unwrap()["result_code"].as_str() == Some("RATE_LIMITED")
        })
        .collect();
    assert_eq!(limited.len(), 1, "one audit event per limited minute");

    // After the sliding window expired the agent may call again.
    clock.advance(60_001);
    let response = setup
        .core
        .handle(&ctx, Request::SystemStatus(SystemStatusParams {}))
        .await
        .unwrap();
    assert!(matches!(response, Response::SystemStatus(_)));

    // Humans are never rate limited, even with many more calls.
    for _ in 0..200 {
        setup
            .core
            .handle(&user(), Request::SystemStatus(SystemStatusParams {}))
            .await
            .unwrap();
    }
    setup.close().await;
}

#[tokio::test]
async fn audit_list_filters_pages_and_is_desktop_only() {
    let setup = Setup::new(None).await;
    setup
        .db
        .write(async |conn| {
            for (ts, principal, event_type, target) in [
                (
                    1_000_i64,
                    "agent:one",
                    AuditEventType::ToolCall,
                    "read_file",
                ),
                (
                    2_000,
                    "agent:one",
                    AuditEventType::PermissionDenied,
                    "files.list",
                ),
                (3_000, "agent:two", AuditEventType::ToolCall, "search_files"),
                (4_000, "user:desktop", AuditEventType::SettingsChanged, "x"),
            ] {
                audit::insert(
                    conn,
                    &NewAuditEvent {
                        ts,
                        principal: principal.to_owned(),
                        event_type,
                        op_id: None,
                        target: Some(target.to_owned()),
                        details: Some(json!({ "fixture": ts })),
                    },
                )
                .await?;
            }
            Ok::<(), nexus_db::DbError>(())
        })
        .await
        .unwrap();

    let Response::AuditList(all) = setup
        .core
        .handle(
            &user(),
            Request::AuditList(AuditListParams {
                limit: Some(2),
                ..AuditListParams::default()
            }),
        )
        .await
        .unwrap()
    else {
        panic!("wrong response");
    };
    assert_eq!(all.events.len(), 2);
    assert!(all.events[0].ts >= all.events[1].ts);
    let cursor = all.next_cursor.expect("second page");

    let Response::AuditList(second) = setup
        .core
        .handle(
            &user(),
            Request::AuditList(AuditListParams {
                limit: Some(2),
                cursor: Some(cursor),
                ..AuditListParams::default()
            }),
        )
        .await
        .unwrap()
    else {
        panic!("wrong response");
    };
    assert_eq!(second.events.len(), 2);
    assert!(second.next_cursor.is_none());

    let Response::AuditList(filtered) = setup
        .core
        .handle(
            &user(),
            Request::AuditList(AuditListParams {
                principal: Some("agent:one".to_owned()),
                event_type: Some(AuditEventTypeDto::ToolCall),
                created_after: Some(500),
                created_before: Some(1_500),
                ..AuditListParams::default()
            }),
        )
        .await
        .unwrap()
    else {
        panic!("wrong response");
    };
    assert_eq!(filtered.events.len(), 1);
    assert_eq!(filtered.events[0].target.as_deref(), Some("read_file"));

    let error = setup
        .core
        .handle(&cli(), Request::AuditList(AuditListParams::default()))
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);
    let error = setup
        .core
        .handle(
            &agent("any"),
            Request::AuditList(AuditListParams::default()),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::PermissionDenied);

    let error = setup
        .core
        .handle(
            &user(),
            Request::AuditList(AuditListParams {
                limit: Some(0),
                ..AuditListParams::default()
            }),
        )
        .await
        .unwrap_err();
    assert_eq!(error.code, ErrorCode::InvalidArgument);
    setup.close().await;
}
