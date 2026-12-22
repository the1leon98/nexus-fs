//! `nexusd` hosts the NEXUS FS core and exposes it over the named-pipe transport.
//!
//! It owns the single-writer lifecycle: one instance per user and data folder, start on demand
//! through `nexus-ipc`, idle shutdown, orderly shutdown, and file logging (ARCHITECTURE.md 4.4).

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![cfg_attr(test, allow(clippy::unwrap_used))]

mod daemon;
mod logging;

use std::future::Future;
use std::pin::Pin;
use std::process::ExitCode;
use std::sync::Arc;

use daemon::{
    DaemonHandler, DaemonResolver, Lifecycle, SHUTDOWN_DRAIN_TIMEOUT, ServerState, ShutdownSignals,
    has_active_operations, wait_for_shutdown,
};
use nexus_core::{Core, CoreConfig, Event, KeyringStore};
use nexus_ipc::{
    DATA_LOCATION_MISMATCH_EXIT_CODE, EventSource, Handler, PipeServer, PipeServerConfig,
    PrincipalResolver,
};
use tokio::sync::{broadcast, watch};

const USAGE: &str = "\
Usage: nexusd [--idle-seconds N]

Hosts the NEXUS FS core over the named pipe for the current Windows user.

Options:
  --idle-seconds N  Stop after N idle seconds without clients, requests or
                    approved/running operations (for tests; 0 = never).
                    Without this option daemon.idle_shutdown_minutes is used
                    (default 10 minutes, 0 = never).
  -h, --help        Show this help.

Environment:
  NEXUS_DATA_DIR  Data folder; default is %LOCALAPPDATA%\\NEXUS.

Exit codes:
  0  Normal shutdown
  1  Startup error
  2  Already running for this data folder (or invalid arguments)
  3  Data folder or database is not at the expected location
";

#[derive(Debug, Default, PartialEq, Eq)]
struct Args {
    idle_seconds: Option<u64>,
}

#[derive(Debug, PartialEq, Eq)]
enum ParseOutcome {
    Run(Args),
    Help,
}

fn parse_args(args: impl IntoIterator<Item = String>) -> Result<ParseOutcome, String> {
    let mut iter = args.into_iter();
    let mut parsed = Args::default();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "-h" | "--help" => return Ok(ParseOutcome::Help),
            "--idle-seconds" => {
                let value = iter
                    .next()
                    .ok_or_else(|| "--idle-seconds requires a value".to_owned())?;
                parsed.idle_seconds = Some(parse_idle_seconds(&value)?);
            }
            _ if arg.starts_with("--idle-seconds=") => {
                let value = arg.trim_start_matches("--idle-seconds=");
                parsed.idle_seconds = Some(parse_idle_seconds(value)?);
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(ParseOutcome::Run(parsed))
}

fn parse_idle_seconds(value: &str) -> Result<u64, String> {
    value
        .parse::<u64>()
        .map_err(|_| format!("invalid value for --idle-seconds: {value}"))
}

#[tokio::main]
async fn main() -> ExitCode {
    let args = match parse_args(std::env::args().skip(1)) {
        Ok(ParseOutcome::Run(args)) => args,
        Ok(ParseOutcome::Help) => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        Err(message) => {
            eprintln!("nexusd: {message}\n\n{USAGE}");
            return ExitCode::from(2);
        }
    };
    let config = match CoreConfig::from_env(env!("CARGO_PKG_VERSION")) {
        Ok(config) => config.with_windows_build(nexus_ipc::windows_build()),
        Err(error) => {
            eprintln!(
                "nexusd: cannot determine the data folder: {}",
                error.message
            );
            return ExitCode::from(1);
        }
    };
    let _log_guard = match logging::init(&config.data_dir) {
        Ok(guard) => guard,
        Err(message) => {
            eprintln!("nexusd: {message}");
            return ExitCode::from(1);
        }
    };
    if let Err(error) = nexus_core::check_data_location(&config) {
        if error.message == nexus_core::DATA_LOCATION_MISMATCH_MESSAGE {
            tracing::error!(
                reason = "data_location_mismatch",
                "nexusd cannot start: the data folder or database is not at the expected location"
            );
            eprintln!("nexusd: the data folder or database is not at the expected location");
            return ExitCode::from(DATA_LOCATION_MISMATCH_EXIT_CODE);
        }
        tracing::error!(reason = "data_folder_unusable", "nexusd cannot start");
        eprintln!("nexusd: {error}");
        return ExitCode::from(1);
    }
    run(config, args.idle_seconds).await
}

async fn run(config: CoreConfig, idle_seconds: Option<u64>) -> ExitCode {
    let data_dir = config.data_dir.clone();
    // Install the console handler before the pipe exists so a signal during startup is caught.
    let signals = ShutdownSignals::new();
    let (state_tx, state_rx) = watch::channel(ServerState::Starting);
    let lifecycle = Lifecycle::new();
    let handler: Arc<dyn Handler> =
        Arc::new(DaemonHandler::new(state_rx.clone(), Arc::clone(&lifecycle)));
    let resolver: Arc<dyn PrincipalResolver> = Arc::new(DaemonResolver::new(state_rx));
    let (events_tx, _) = broadcast::channel::<Event>(256);
    let events: Arc<dyn EventSource> = Arc::new(events_tx.clone());

    let server_config = PipeServerConfig {
        data_dir: nexus_ipc::security::env_data_dir(),
        server_version: env!("CARGO_PKG_VERSION").to_owned(),
        ..PipeServerConfig::default()
    };
    let server = match PipeServer::bind(server_config, handler, resolver, events).await {
        Ok(server) => server,
        Err(error) if error.is_pipe_occupied() => {
            tracing::warn!(
                reason = "already_running",
                "nexusd is already running for this user and data folder"
            );
            return ExitCode::from(2);
        }
        Err(error) => {
            tracing::error!(%error, "could not create the named pipe");
            return ExitCode::from(1);
        }
    };
    tracing::info!(data_dir = %data_dir.display(), "nexusd starting");

    let core = match Core::start(config, Arc::new(KeyringStore::new())).await {
        Ok(core) => Arc::new(core),
        Err(error) => {
            let _ = state_tx.send(ServerState::Failed);
            lifecycle.begin_shutdown();
            tracing::error!(code = ?error.code, "the core could not start");
            server.shutdown().await;
            return ExitCode::from(1);
        }
    };
    if state_tx
        .send(ServerState::Running(Arc::clone(&core)))
        .is_err()
    {
        lifecycle.begin_shutdown();
        tracing::error!("the server state is no longer observed");
        server.shutdown().await;
        core.shutdown().await;
        return ExitCode::from(1);
    }

    let event_source = Arc::clone(&core);
    let event_target = events_tx.clone();
    let forward_events = tokio::spawn(async move {
        let mut receiver = event_source.subscribe();
        loop {
            match receiver.recv().await {
                Ok(event) => {
                    // No subscriber right now is a normal state; drop the event and keep
                    // forwarding for the next client.
                    let _ = event_target.send(event);
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    });
    tracing::info!(version = env!("CARGO_PKG_VERSION"), "nexusd ready");

    let operations_core = Arc::clone(&core);
    let active_operations = move || -> Pin<Box<dyn Future<Output = bool> + Send>> {
        let core = Arc::clone(&operations_core);
        Box::pin(async move { has_active_operations(&core).await })
    };
    let reason = wait_for_shutdown(
        &core,
        &server,
        &lifecycle,
        idle_seconds,
        signals.recv(),
        active_operations,
    )
    .await;
    tracing::info!(reason = reason.as_str(), "nexusd is shutting down");
    lifecycle.begin_shutdown();
    if !lifecycle.wait_for_drain(SHUTDOWN_DRAIN_TIMEOUT).await {
        tracing::warn!(
            timeout_seconds = SHUTDOWN_DRAIN_TIMEOUT.as_secs(),
            "in-flight requests did not finish in time"
        );
    }
    server.shutdown().await;
    // Core::shutdown stops the indexer and watchers and closes all database connections. SQLite
    // closes the WAL on the last connection, which checkpoints it.
    core.shutdown().await;
    forward_events.abort();
    tracing::info!("nexusd stopped");
    ExitCode::SUCCESS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_idle_seconds_and_help() {
        assert_eq!(
            parse_args(["--idle-seconds".to_owned(), "2".to_owned()]).unwrap(),
            ParseOutcome::Run(Args {
                idle_seconds: Some(2)
            })
        );
        assert_eq!(
            parse_args(["--idle-seconds=0".to_owned()]).unwrap(),
            ParseOutcome::Run(Args {
                idle_seconds: Some(0)
            })
        );
        assert!(matches!(
            parse_args(["--help".to_owned()]).unwrap(),
            ParseOutcome::Help
        ));
        assert!(parse_args(["--idle-seconds".to_owned()]).is_err());
        assert!(parse_args(["--idle-seconds".to_owned(), "x".to_owned()]).is_err());
        assert!(parse_args(["--unknown".to_owned()]).is_err());
    }
}
