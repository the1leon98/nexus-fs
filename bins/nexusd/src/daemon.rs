//! Lifecycle state of the NEXUS daemon (ARCHITECTURE.md 4.4, S6-02).
//!
//! The daemon binds its pipe before the core is ready. Handlers and the principal resolver wait
//! for the core for at most [`START_WAIT`]. During an orderly shutdown new requests are refused
//! with `SHUTTING_DOWN` while in-flight requests may finish.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use nexus_core::{Core, Request, RequestContext, Response};
use nexus_ipc::nexus_protocol::{
    ClientInfo, ClientKind, ErrorCode, OperationStatusDto, OpsHistoryParams, Principal,
    ProfilesListParams, SessionHelloParams, SessionId, SettingsGetParams,
};
use nexus_ipc::{Handler, PrincipalResolver, ResolverFuture, ResponseFuture};
use tokio::sync::{Notify, watch};
use tokio::time::timeout;

/// Maximum time a request waits for the core to finish its startup.
pub const START_WAIT: Duration = Duration::from_secs(30);
/// Maximum time an orderly shutdown waits for in-flight requests.
pub const SHUTDOWN_DRAIN_TIMEOUT: Duration = Duration::from_secs(30);
/// Setting that controls the idle shutdown in minutes; `0` disables it.
pub const IDLE_SHUTDOWN_SETTING: &str = "daemon.idle_shutdown_minutes";
/// Default idle timeout when the setting cannot be read: ten minutes.
pub const DEFAULT_IDLE_MINUTES: u64 = 10;
/// How often the idle setting is read while the daemon is running.
const SETTING_REFRESH: Duration = Duration::from_secs(5);
/// How often the lifecycle loop checks clients, requests and open operations.
const IDLE_TICK: Duration = Duration::from_millis(200);

/// State shared with handlers and the principal resolver while the core starts.
#[derive(Clone)]
pub enum ServerState {
    /// The pipe is bound, the core is still starting.
    Starting,
    /// The core is ready.
    Running(Arc<Core>),
    /// The core could not be started.
    Failed,
}

/// Tracks in-flight requests and the orderly shutdown gate.
pub struct Lifecycle {
    shutting_down: AtomicBool,
    in_flight: AtomicUsize,
    drained: Notify,
}

impl Lifecycle {
    /// Creates a lifecycle in the running state.
    #[must_use]
    pub fn new() -> Arc<Self> {
        Arc::new(Self {
            shutting_down: AtomicBool::new(false),
            in_flight: AtomicUsize::new(0),
            drained: Notify::new(),
        })
    }

    /// Admits a new request or rejects it with `SHUTTING_DOWN` once shutdown started.
    ///
    /// # Errors
    /// Returns `SHUTTING_DOWN` during an orderly shutdown.
    pub fn begin_request(self: &Arc<Self>) -> Result<InFlightGuard, nexus_ipc::NexusError> {
        if self.shutting_down.load(Ordering::SeqCst) {
            return Err(shutting_down_error());
        }
        self.in_flight.fetch_add(1, Ordering::SeqCst);
        if self.shutting_down.load(Ordering::SeqCst) {
            self.finish_one();
            return Err(shutting_down_error());
        }
        Ok(InFlightGuard {
            lifecycle: Arc::clone(self),
        })
    }

    /// Rejects every new request from now on.
    pub fn begin_shutdown(&self) {
        self.shutting_down.store(true, Ordering::SeqCst);
    }

    /// Number of requests that were admitted and have not finished yet.
    #[must_use]
    pub fn in_flight(&self) -> usize {
        self.in_flight.load(Ordering::SeqCst)
    }

    /// Waits up to `limit` for all admitted requests to finish.
    ///
    /// Returns `true` when no request is in flight, `false` when the time limit was reached.
    pub async fn wait_for_drain(&self, limit: Duration) -> bool {
        let deadline = Instant::now() + limit;
        loop {
            if self.in_flight.load(Ordering::SeqCst) == 0 {
                return true;
            }
            let now = Instant::now();
            if now >= deadline {
                return false;
            }
            let wait = (deadline - now).min(Duration::from_millis(50));
            let _ = timeout(wait, self.drained.notified()).await;
        }
    }

    fn finish_one(&self) {
        if self.in_flight.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.drained.notify_waiters();
        }
    }
}

/// Releases one admitted request when it finishes or is cancelled.
pub struct InFlightGuard {
    lifecycle: Arc<Lifecycle>,
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        self.lifecycle.finish_one();
    }
}

fn shutting_down_error() -> nexus_ipc::NexusError {
    nexus_ipc::NexusError::new(
        ErrorCode::ShuttingDown,
        "The NEXUS service is shutting down",
    )
}

/// Waits until the core is running, fails or the time limit expires.
///
/// # Errors
/// Returns `IO_ERROR` when the core failed to start or did not finish in time.
pub async fn wait_for_core(
    state: &mut watch::Receiver<ServerState>,
    limit: Duration,
) -> Result<Arc<Core>, nexus_ipc::NexusError> {
    let started = timeout(limit, async {
        loop {
            let current = state.borrow().clone();
            match current {
                ServerState::Running(core) => return Ok(core),
                ServerState::Failed => {
                    return Err(nexus_ipc::NexusError::new(
                        ErrorCode::IoError,
                        "The NEXUS service could not start",
                    ));
                }
                ServerState::Starting => {
                    if state.changed().await.is_err() {
                        return Err(nexus_ipc::NexusError::new(
                            ErrorCode::IoError,
                            "The NEXUS service is not available",
                        ));
                    }
                }
            }
        }
    })
    .await;
    started.unwrap_or_else(|_| {
        Err(nexus_ipc::NexusError::new(
            ErrorCode::IoError,
            "The NEXUS service did not finish starting in time",
        ))
    })
}

/// Internal trusted context for daemon-side queries.
pub fn internal_context() -> RequestContext {
    RequestContext::new(
        Principal::UserDesktop,
        SessionId::new(),
        ClientInfo::new("nexusd", env!("CARGO_PKG_VERSION")),
    )
}

/// Connects the pipe handler to the core and the shutdown gate.
pub struct DaemonHandler {
    state: watch::Receiver<ServerState>,
    lifecycle: Arc<Lifecycle>,
}

impl DaemonHandler {
    /// Creates a handler reading the core from `state`.
    #[must_use]
    pub fn new(state: watch::Receiver<ServerState>, lifecycle: Arc<Lifecycle>) -> Self {
        Self { state, lifecycle }
    }
}

impl Handler for DaemonHandler {
    fn handle<'a>(&'a self, context: &'a RequestContext, request: Request) -> ResponseFuture<'a> {
        Box::pin(async move {
            let _guard = self.lifecycle.begin_request()?;
            let mut state = self.state.clone();
            let core = wait_for_core(&mut state, START_WAIT).await?;
            core.handle(context, request).await
        })
    }
}

/// Resolves the principal of a connection from `session.hello` (API.md 3, SEC-20).
pub struct DaemonResolver {
    state: watch::Receiver<ServerState>,
}

impl DaemonResolver {
    /// Creates a resolver reading the core from `state`.
    #[must_use]
    pub fn new(state: watch::Receiver<ServerState>) -> Self {
        Self { state }
    }
}

impl PrincipalResolver for DaemonResolver {
    fn resolve<'a>(&'a self, hello: &'a SessionHelloParams) -> ResolverFuture<'a> {
        Box::pin(async move {
            let mut state = self.state.clone();
            match hello.client.kind {
                ClientKind::Desktop => Ok(Principal::UserDesktop),
                ClientKind::Cli => Ok(Principal::UserCli),
                ClientKind::Mcp => {
                    let Some(profile_id) = hello.agent_profile.as_deref() else {
                        return Err(profile_permission_denied());
                    };
                    let core = wait_for_core(&mut state, START_WAIT).await?;
                    let enabled = agent_profile_enabled(&core, profile_id).await?;
                    if enabled {
                        Ok(Principal::Agent(profile_id.to_owned()))
                    } else {
                        Err(profile_permission_denied())
                    }
                }
            }
        })
    }
}

fn profile_permission_denied() -> nexus_ipc::NexusError {
    nexus_ipc::NexusError::new(
        ErrorCode::PermissionDenied,
        "The agent profile does not exist or is disabled",
    )
}

async fn agent_profile_enabled(
    core: &Core,
    profile_id: &str,
) -> Result<bool, nexus_ipc::NexusError> {
    let response = core
        .handle(
            &internal_context(),
            Request::ProfilesList(ProfilesListParams {}),
        )
        .await?;
    match response {
        Response::ProfilesList(result) => Ok(result
            .profiles
            .iter()
            .any(|profile| profile.profile_id == profile_id && profile.enabled)),
        _ => Err(nexus_ipc::NexusError::new(
            ErrorCode::Internal,
            "The agent profiles could not be read",
        )),
    }
}

/// Returns whether the database still has operations in `approved` or `running`.
///
/// `pending_approval` is deliberately not checked: it waits for a human and must not keep the
/// daemon alive.
pub async fn has_active_operations(core: &Arc<Core>) -> bool {
    for status in [OperationStatusDto::Approved, OperationStatusDto::Running] {
        let request = Request::OpsHistory(OpsHistoryParams {
            status: Some(status),
            limit: Some(1),
            ..OpsHistoryParams::default()
        });
        match core.handle(&internal_context(), request).await {
            Ok(Response::OpsHistory(result)) if result.operations.is_empty() => {}
            Ok(Response::OpsHistory(_)) => return true,
            Ok(_) => {
                tracing::warn!("unexpected response while checking open operations");
                return true;
            }
            Err(error) => {
                tracing::warn!(code = ?error.code, "could not check open operations");
                return true;
            }
        }
    }
    false
}

/// Reads the idle timeout from `--idle-seconds` or the `daemon.idle_shutdown_minutes` setting.
///
/// Returns `None` when the timeout is disabled (`0`).
pub async fn read_idle_timeout(
    core: &Arc<Core>,
    override_seconds: Option<u64>,
) -> Option<Duration> {
    if let Some(seconds) = override_seconds {
        return (seconds > 0).then(|| Duration::from_secs(seconds));
    }
    let request = Request::SettingsGet(SettingsGetParams {
        keys: Some(vec![IDLE_SHUTDOWN_SETTING.to_owned()]),
    });
    match core.handle(&internal_context(), request).await {
        Ok(Response::SettingsGet(result)) => {
            let minutes = result
                .settings
                .first()
                .and_then(|setting| setting.value.as_number());
            idle_timeout_from_minutes(minutes)
        }
        Ok(_) => {
            tracing::warn!("unexpected response while reading the idle shutdown setting");
            Some(Duration::from_secs(DEFAULT_IDLE_MINUTES * 60))
        }
        Err(error) => {
            tracing::warn!(
                code = ?error.code,
                "could not read the idle shutdown setting; using the default"
            );
            Some(Duration::from_secs(DEFAULT_IDLE_MINUTES * 60))
        }
    }
}

fn idle_timeout_from_minutes(minutes: Option<i64>) -> Option<Duration> {
    let minutes = minutes.unwrap_or(DEFAULT_IDLE_MINUTES as i64);
    if minutes <= 0 {
        return None;
    }
    let minutes = u64::try_from(minutes).unwrap_or(DEFAULT_IDLE_MINUTES);
    Some(Duration::from_secs(minutes.saturating_mul(60)))
}

/// Tracks how long the daemon has been idle without clients, requests or open operations.
#[derive(Debug)]
pub struct IdleTracker {
    timeout: Option<Duration>,
    since: Option<Instant>,
}

impl IdleTracker {
    /// Creates a tracker for the given timeout; `None` disables the idle shutdown.
    #[must_use]
    pub fn new(timeout: Option<Duration>) -> Self {
        Self {
            timeout,
            since: None,
        }
    }

    /// Replaces the timeout, for example after the setting changed.
    pub fn set_timeout(&mut self, timeout: Option<Duration>) {
        self.timeout = timeout;
        if timeout.is_none() {
            self.since = None;
        }
    }

    /// Records one observation and returns `true` when the idle timeout has elapsed.
    pub fn update(&mut self, now: Instant, busy: bool) -> bool {
        let Some(timeout) = self.timeout else {
            self.since = None;
            return false;
        };
        if busy {
            self.since = None;
            return false;
        }
        let since = *self.since.get_or_insert(now);
        now.duration_since(since) >= timeout
    }
}

/// Reason why the supervisor asks the daemon to stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShutdownReason {
    /// Idle timeout with no clients, requests or open operations.
    Idle,
    /// Ctrl+C, Ctrl+Break, close, logoff or system shutdown.
    Signal(&'static str),
}

impl ShutdownReason {
    /// Stable label for the log line.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Signal(name) => name,
        }
    }
}

/// Waits until the idle timeout expires or a shutdown signal arrives.
pub async fn wait_for_shutdown<F, S>(
    core: &Arc<Core>,
    server: &nexus_ipc::PipeServer,
    lifecycle: &Arc<Lifecycle>,
    override_idle_seconds: Option<u64>,
    signal: S,
    active_operations: F,
) -> ShutdownReason
where
    F: Fn() -> Pin<Box<dyn Future<Output = bool> + Send>>,
    S: Future<Output = &'static str>,
{
    tokio::pin!(signal);
    let mut tracker = IdleTracker::new(read_idle_timeout(core, override_idle_seconds).await);
    let mut setting_checked = Instant::now();
    let mut ticker = tokio::time::interval(IDLE_TICK);
    ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
    loop {
        tokio::select! {
            name = &mut signal => return ShutdownReason::Signal(name),
            _ = ticker.tick() => {
                if override_idle_seconds.is_none() && setting_checked.elapsed() >= SETTING_REFRESH {
                    let timeout = read_idle_timeout(core, None).await;
                    tracker.set_timeout(timeout);
                    setting_checked = Instant::now();
                }
                let busy = server.active_connections() > 0
                    || lifecycle.in_flight() > 0
                    || active_operations().await;
                if tracker.update(Instant::now(), busy) {
                    return ShutdownReason::Idle;
                }
            }
        }
    }
}

/// Registered console listeners for Ctrl+C, Ctrl+Break, close, logoff and system shutdown.
///
/// The listeners are created synchronously so the Windows handler is installed before the
/// daemon reports itself as ready. A signal that arrives before [`ShutdownSignals::recv`] is
/// polled is buffered by the tokio watch channel.
pub struct ShutdownSignals {
    #[cfg(windows)]
    ctrl_c: Option<tokio::signal::windows::CtrlC>,
    #[cfg(windows)]
    ctrl_break: Option<tokio::signal::windows::CtrlBreak>,
    #[cfg(windows)]
    ctrl_close: Option<tokio::signal::windows::CtrlClose>,
    #[cfg(windows)]
    ctrl_logoff: Option<tokio::signal::windows::CtrlLogoff>,
    #[cfg(windows)]
    ctrl_shutdown: Option<tokio::signal::windows::CtrlShutdown>,
}

impl ShutdownSignals {
    /// Registers all console signal listeners.
    #[must_use]
    pub fn new() -> Self {
        #[cfg(windows)]
        {
            use tokio::signal::windows::{
                ctrl_break, ctrl_c, ctrl_close, ctrl_logoff, ctrl_shutdown,
            };

            fn listen<T>(result: std::io::Result<T>, name: &'static str) -> Option<T> {
                match result {
                    Ok(listener) => Some(listener),
                    Err(error) => {
                        tracing::warn!(
                            signal = name,
                            %error,
                            "cannot listen for a console signal"
                        );
                        None
                    }
                }
            }

            Self {
                ctrl_c: listen(ctrl_c(), "ctrl_c"),
                ctrl_break: listen(ctrl_break(), "ctrl_break"),
                ctrl_close: listen(ctrl_close(), "ctrl_close"),
                ctrl_logoff: listen(ctrl_logoff(), "ctrl_logoff"),
                ctrl_shutdown: listen(ctrl_shutdown(), "ctrl_shutdown"),
            }
        }
        #[cfg(not(windows))]
        {
            Self {}
        }
    }

    /// Waits for the first shutdown signal and returns its stable name.
    pub async fn recv(self) -> &'static str {
        #[cfg(windows)]
        {
            let Self {
                mut ctrl_c,
                mut ctrl_break,
                mut ctrl_close,
                mut ctrl_logoff,
                mut ctrl_shutdown,
            } = self;
            macro_rules! wait_signal {
                ($listener:ident, $name:literal) => {{
                    async {
                        match $listener.as_mut() {
                            Some(listener) => {
                                listener.recv().await;
                                $name
                            }
                            None => std::future::pending::<&'static str>().await,
                        }
                    }
                }};
            }
            tokio::select! {
                name = wait_signal!(ctrl_c, "ctrl_c") => name,
                name = wait_signal!(ctrl_break, "ctrl_break") => name,
                name = wait_signal!(ctrl_close, "ctrl_close") => name,
                name = wait_signal!(ctrl_logoff, "ctrl_logoff") => name,
                name = wait_signal!(ctrl_shutdown, "ctrl_shutdown") => name,
            }
        }
        #[cfg(not(windows))]
        {
            let _ = tokio::signal::ctrl_c().await;
            "ctrl_c"
        }
    }
}

impl Default for ShutdownSignals {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_tracker_requires_a_continuous_idle_period() {
        let start = Instant::now();
        let mut tracker = IdleTracker::new(Some(Duration::from_secs(10)));
        assert!(!tracker.update(start, true));
        assert!(!tracker.update(start + Duration::from_secs(5), true));
        assert!(!tracker.update(start + Duration::from_secs(14), false));
        assert!(!tracker.update(start + Duration::from_secs(20), false));
        assert!(!tracker.update(start + Duration::from_secs(23), false));
        // A busy tick resets the idle period.
        assert!(!tracker.update(start + Duration::from_secs(24), true));
        assert!(!tracker.update(start + Duration::from_secs(30), false));
        assert!(!tracker.update(start + Duration::from_secs(39), false));
        assert!(tracker.update(start + Duration::from_secs(40), false));
    }

    #[test]
    fn idle_shutdown_can_be_disabled() {
        let start = Instant::now();
        let mut tracker = IdleTracker::new(None);
        assert!(!tracker.update(start, false));
        assert!(!tracker.update(start + Duration::from_secs(86_400), false));
        let mut configured = IdleTracker::new(Some(Duration::from_secs(60)));
        assert!(!configured.update(start, false));
        configured.set_timeout(None);
        assert!(!configured.update(start + Duration::from_secs(3600), false));
    }

    #[tokio::test]
    async fn shutting_down_rejects_new_requests_with_shutting_down() {
        let (state_tx, state_rx) = watch::channel(ServerState::Starting);
        let lifecycle = Lifecycle::new();
        let handler = DaemonHandler::new(state_rx, Arc::clone(&lifecycle));
        let context = internal_context();
        lifecycle.begin_shutdown();
        let error = handler
            .handle(&context, Request::SystemStatus(Default::default()))
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::ShuttingDown);
        drop(state_tx);
    }

    #[tokio::test]
    async fn drain_waits_for_admitted_requests() {
        let lifecycle = Lifecycle::new();
        let guard = lifecycle.begin_request().unwrap();
        lifecycle.begin_shutdown();
        assert!(
            !lifecycle.wait_for_drain(Duration::from_millis(30)).await,
            "an in-flight request must keep the server alive"
        );
        drop(guard);
        assert!(lifecycle.wait_for_drain(Duration::from_secs(1)).await);
    }

    #[tokio::test]
    async fn requests_wait_for_the_starting_core_but_not_longer_than_the_limit() {
        let (state_tx, mut state_rx) = watch::channel(ServerState::Starting);
        let error = wait_for_core(&mut state_rx, Duration::from_millis(30))
            .await
            .unwrap_err();
        assert_eq!(error.code, ErrorCode::IoError);

        let temp = tempfile::tempdir().unwrap();
        let core = Arc::new(
            Core::start(
                nexus_core::CoreConfig::new("test", temp.path().join("data")),
                nexus_core::memory_store(),
            )
            .await
            .unwrap(),
        );
        state_tx
            .send(ServerState::Running(Arc::clone(&core)))
            .unwrap();
        let loaded = wait_for_core(&mut state_rx, Duration::from_secs(1))
            .await
            .unwrap();
        assert!(Arc::ptr_eq(&core, &loaded));
        core.shutdown().await;
    }

    #[tokio::test]
    async fn idle_timeout_parses_minutes_and_zero_disables_it() {
        assert_eq!(
            idle_timeout_from_minutes(None),
            Some(Duration::from_secs(600))
        );
        assert_eq!(idle_timeout_from_minutes(Some(0)), None);
        assert_eq!(
            idle_timeout_from_minutes(Some(1)),
            Some(Duration::from_secs(60))
        );
        assert_eq!(idle_timeout_from_minutes(Some(-5)), None);
    }
}
