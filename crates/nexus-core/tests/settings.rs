//! `settings.get` and `settings.set` (S3-07).

#![allow(clippy::unwrap_used)]

use std::path::PathBuf;

use nexus_core::{ClientInfo, Core, CoreConfig, Principal, RequestContext, SessionId};
use nexus_db::Db;
use nexus_db::repo::audit::{self, AuditEventType};
use nexus_protocol::{
    ErrorCode, NexusError, Request, Response, SettingDto, SettingValue, SettingsGetParams,
    SettingsGetResult, SettingsSetParams, SettingsSetResult,
};
use tempfile::TempDir;

struct Setup {
    core: Core,
    data_dir: PathBuf,
    temp: TempDir,
}

impl Setup {
    async fn new() -> Self {
        let temp = tempfile::tempdir().unwrap();
        let data_dir = temp.path().join("data");
        let config = CoreConfig::new("0.1.0-test", data_dir.clone());
        let core = Core::start(config, nexus_core::memory_store())
            .await
            .unwrap();
        Self {
            core,
            data_dir,
            temp,
        }
    }

    async fn request(&self, request: Request) -> Result<Response, NexusError> {
        self.core
            .handle(&context(Principal::UserDesktop), request)
            .await
    }

    async fn get(&self, keys: Option<Vec<&str>>) -> Result<SettingsGetResult, NexusError> {
        let response = self
            .request(Request::SettingsGet(SettingsGetParams {
                keys: keys.map(|keys| keys.into_iter().map(ToOwned::to_owned).collect()),
            }))
            .await?;
        let Response::SettingsGet(result) = response else {
            panic!("wrong response: {response:?}");
        };
        Ok(result)
    }

    async fn set(&self, key: &str, value: SettingValue) -> Result<SettingsSetResult, NexusError> {
        let response = self
            .request(Request::SettingsSet(SettingsSetParams {
                key: key.to_owned(),
                value,
            }))
            .await?;
        let Response::SettingsSet(result) = response else {
            panic!("wrong response: {response:?}");
        };
        Ok(result)
    }

    fn setting<'a>(result: &'a SettingsGetResult, key: &str) -> &'a SettingDto {
        result
            .settings
            .iter()
            .find(|setting| setting.key == key)
            .unwrap_or_else(|| panic!("{key} is missing: {:?}", result.settings))
    }

    async fn close(self) {
        self.core.shutdown().await;
        self.temp.close().unwrap();
    }
}

fn context(principal: Principal) -> RequestContext {
    RequestContext::new(
        principal,
        SessionId::new(),
        ClientInfo::new("settings-test", "0.0.0"),
    )
}

#[tokio::test]
async fn defaults_are_returned_and_can_be_changed() {
    let setup = Setup::new().await;
    let all = setup.get(None).await.unwrap();
    assert_eq!(
        Setup::setting(&all, "index.content.enabled").value,
        SettingValue::Bool(true)
    );
    assert_eq!(
        Setup::setting(&all, "index.content.max_bytes").value,
        SettingValue::Number(2 * 1024 * 1024)
    );
    assert_eq!(
        Setup::setting(&all, "user.display_name").value,
        SettingValue::Text(String::new())
    );
    assert_eq!(
        Setup::setting(&all, "daemon.idle_shutdown_minutes").value,
        SettingValue::Number(10)
    );
    assert_eq!(
        Setup::setting(&all, "ai.max_context_bytes").value,
        SettingValue::Number(200 * 1024)
    );
    assert_eq!(all.settings.len(), 6);

    let subset = setup
        .get(Some(vec!["index.content.enabled"]))
        .await
        .unwrap();
    assert_eq!(subset.settings.len(), 1);

    let set = setup
        .set("index.content.enabled", SettingValue::Bool(false))
        .await
        .unwrap();
    assert_eq!(set.setting.value, SettingValue::Bool(false));
    let after = setup.get(None).await.unwrap();
    assert_eq!(
        Setup::setting(&after, "index.content.enabled").value,
        SettingValue::Bool(false)
    );

    setup
        .set(
            "index.content.max_bytes",
            SettingValue::Number(20 * 1024 * 1024),
        )
        .await
        .unwrap();
    let after = setup.get(None).await.unwrap();
    assert_eq!(
        Setup::setting(&after, "index.content.max_bytes").value,
        SettingValue::Number(20 * 1024 * 1024)
    );

    let set = setup
        .set(
            "user.display_name",
            SettingValue::Text("  Leon  ".to_owned()),
        )
        .await
        .unwrap();
    assert_eq!(set.setting.value, SettingValue::Text("Leon".to_owned()));
    let after = setup.get(None).await.unwrap();
    assert_eq!(
        Setup::setting(&after, "user.display_name").value,
        SettingValue::Text("Leon".to_owned())
    );

    setup.close().await;
}

#[tokio::test]
async fn unknown_keys_types_and_ranges_are_rejected() {
    let setup = Setup::new().await;
    for result in [
        setup.get(Some(vec!["unknown.key"])).await,
        setup
            .set("unknown.key", SettingValue::Bool(true))
            .await
            .map(|_| SettingsGetResult { settings: vec![] }),
        setup
            .set("index.content.max_bytes", SettingValue::Bool(true))
            .await
            .map(|_| SettingsGetResult { settings: vec![] }),
        setup
            .set("index.content.max_bytes", SettingValue::Number(-1))
            .await
            .map(|_| SettingsGetResult { settings: vec![] }),
        setup
            .set(
                "index.content.max_bytes",
                SettingValue::Number(20 * 1024 * 1024 + 1),
            )
            .await
            .map(|_| SettingsGetResult { settings: vec![] }),
        setup
            .set("user.display_name", SettingValue::Text("x".repeat(41)))
            .await
            .map(|_| SettingsGetResult { settings: vec![] }),
        setup
            .set(
                "user.display_name",
                SettingValue::Text("line\nbreak".to_owned()),
            )
            .await
            .map(|_| SettingsGetResult { settings: vec![] }),
        setup
            .set("user.display_name", SettingValue::Number(7))
            .await
            .map(|_| SettingsGetResult { settings: vec![] }),
        setup
            .set("daemon.idle_shutdown_minutes", SettingValue::Number(-1))
            .await
            .map(|_| SettingsGetResult { settings: vec![] }),
        setup
            .set(
                "daemon.idle_shutdown_minutes",
                SettingValue::Number(7 * 24 * 60 + 1),
            )
            .await
            .map(|_| SettingsGetResult { settings: vec![] }),
        setup
            .set("daemon.idle_shutdown_minutes", SettingValue::Bool(true))
            .await
            .map(|_| SettingsGetResult { settings: vec![] }),
        setup
            .set("ai.max_context_bytes", SettingValue::Number(-1))
            .await
            .map(|_| SettingsGetResult { settings: vec![] }),
        setup
            .set(
                "ai.max_context_bytes",
                SettingValue::Number(8 * 1024 * 1024 + 1),
            )
            .await
            .map(|_| SettingsGetResult { settings: vec![] }),
        setup
            .set("ai.max_context_bytes", SettingValue::Text("big".to_owned()))
            .await
            .map(|_| SettingsGetResult { settings: vec![] }),
    ] {
        assert_eq!(result.unwrap_err().code, ErrorCode::InvalidArgument);
    }
    assert_eq!(setup.get(None).await.unwrap().settings.len(), 6);
    setup.close().await;
}

#[tokio::test]
async fn the_idle_shutdown_minutes_allow_zero_and_integer_minutes() {
    let setup = Setup::new().await;
    for minutes in [0, 1, 42, 7 * 24 * 60] {
        let set = setup
            .set(
                "daemon.idle_shutdown_minutes",
                SettingValue::Number(minutes),
            )
            .await
            .unwrap();
        assert_eq!(set.setting.value, SettingValue::Number(minutes));
    }
    setup.close().await;
}

#[tokio::test]
async fn the_window_state_is_a_bounded_text_setting() {
    let setup = Setup::new().await;
    let all = setup.get(None).await.unwrap();
    assert_eq!(
        Setup::setting(&all, "ui.window_state").value,
        SettingValue::Text(String::new())
    );

    let geometry = r#"{"x":100,"y":50,"width":1440,"height":900,"maximized":false}"#;
    setup
        .set("ui.window_state", SettingValue::Text(geometry.to_owned()))
        .await
        .unwrap();
    let after = setup.get(Some(vec!["ui.window_state"])).await.unwrap();
    assert_eq!(
        Setup::setting(&after, "ui.window_state").value,
        SettingValue::Text(geometry.to_owned())
    );

    for value in [
        SettingValue::Text("x".repeat(401)),
        SettingValue::Text("line\nbreak".to_owned()),
        SettingValue::Bool(true),
        SettingValue::Number(7),
    ] {
        assert_eq!(
            setup.set("ui.window_state", value).await.unwrap_err().code,
            ErrorCode::InvalidArgument
        );
    }
    setup.close().await;
}

#[tokio::test]
async fn agents_cannot_read_or_change_settings() {
    let setup = Setup::new().await;
    for request in [
        Request::SettingsGet(SettingsGetParams { keys: None }),
        Request::SettingsSet(SettingsSetParams {
            key: "index.content.enabled".to_owned(),
            value: SettingValue::Bool(false),
        }),
    ] {
        let error = setup
            .core
            .handle(&context(Principal::Agent("agent-x".to_owned())), request)
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::PermissionDenied);
    }
    setup.close().await;
}

#[tokio::test]
async fn changes_are_audited_and_survive_a_restart() {
    let setup = Setup::new().await;
    setup
        .set("index.content.enabled", SettingValue::Bool(false))
        .await
        .unwrap();
    setup
        .set("index.content.max_bytes", SettingValue::Number(4096))
        .await
        .unwrap();
    setup.core.shutdown().await;

    let db = Db::open(setup.data_dir.join("database").join("nexus.db"))
        .await
        .unwrap();
    let mut conn = db.read().await.unwrap();
    let events = audit::list(&mut conn, None, 100).await.unwrap();
    drop(conn);
    let changed: Vec<_> = events
        .iter()
        .filter(|event| event.event.event_type == AuditEventType::SettingsChanged)
        .collect();
    assert_eq!(changed.len(), 2, "{events:?}");
    assert!(
        changed
            .iter()
            .any(|event| event.event.target.as_deref() == Some("index.content.enabled"))
    );
    db.close().await;

    let config = CoreConfig::new("0.1.0-test", setup.data_dir.clone());
    let core = Core::start(config, nexus_core::memory_store())
        .await
        .unwrap();
    let response = core
        .handle(
            &context(Principal::UserDesktop),
            Request::SettingsGet(SettingsGetParams { keys: None }),
        )
        .await
        .unwrap();
    let Response::SettingsGet(result) = response else {
        panic!("wrong response");
    };
    assert_eq!(
        Setup::setting(&result, "index.content.enabled").value,
        SettingValue::Bool(false)
    );
    assert_eq!(
        Setup::setting(&result, "index.content.max_bytes").value,
        SettingValue::Number(4096)
    );
    core.shutdown().await;
    setup.temp.close().unwrap();
}
