//! Start-on-demand helper for the named-pipe server (ARCHITECTURE.md 4.4, S6-02).
//!
//! Clients try to connect to the pipe derived from the current user and `NEXUS_DATA_DIR`. When
//! no server is listening, they start `nexusd.exe` next to their own executable as a detached
//! process without a console and retry with backoff. The environment, including
//! `NEXUS_DATA_DIR`, is inherited unchanged.

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use windows::Win32::System::Threading::{CREATE_NO_WINDOW, DETACHED_PROCESS};

use crate::{DATA_LOCATION_MISMATCH_EXIT_CODE, PipeClient, PipeError};

/// Number of connection attempts after the server process was started.
pub const SPAWN_CONNECT_ATTEMPTS: u32 = 5;
/// Base delay before the second attempt; doubles for each further attempt.
const RETRY_BASE: Duration = Duration::from_millis(100);

/// Returns the path of `nexusd.exe` next to the current executable.
///
/// # Errors
/// Returns an error when the path of the current executable cannot be determined.
pub fn default_server_executable() -> Result<PathBuf, PipeError> {
    let current = std::env::current_exe()?;
    let directory = current.parent().ok_or_else(|| {
        PipeError::Io(std::io::Error::other(
            "the current executable has no directory",
        ))
    })?;
    Ok(directory.join("nexusd.exe"))
}

/// Connects to the pipe and starts `nexusd.exe` next to the current executable when needed.
///
/// # Errors
/// Returns the last connection error when the server cannot be reached after all attempts, or
/// the error of starting the server process.
pub async fn connect_or_spawn() -> Result<PipeClient, PipeError> {
    let server = default_server_executable()?;
    connect_or_spawn_at(&server).await
}

/// Connects to the pipe and starts the given server executable when needed.
///
/// The executable is always verified by [`PipeClient::connect`] against this exact path. There
/// is no switch that skips the verification. This variant exists for hosts with a different
/// installation layout and for integration tests.
///
/// # Errors
/// Returns the last connection error when the server cannot be reached after all attempts, or
/// the error of starting the server process.
pub async fn connect_or_spawn_at(server_executable: &Path) -> Result<PipeClient, PipeError> {
    match PipeClient::connect(server_executable).await {
        Ok(client) => Ok(client),
        Err(first_error) => {
            let mut child = spawn_detached(server_executable)?;
            let mut last_error = first_error;
            for attempt in 0..SPAWN_CONNECT_ATTEMPTS {
                if attempt > 0 {
                    tokio::time::sleep(retry_delay(attempt)).await;
                }
                // Any other exit is no reason to give up: when several clients start the server
                // together, all but one of the processes exit and the winner takes the connections.
                if let Ok(Some(status)) = child.try_wait()
                    && status.code() == Some(i32::from(DATA_LOCATION_MISMATCH_EXIT_CODE))
                {
                    return Err(PipeError::DataLocationMismatch);
                }
                match PipeClient::connect(server_executable).await {
                    Ok(client) => return Ok(client),
                    Err(error) => last_error = error,
                }
            }
            Err(last_error)
        }
    }
}

/// Starts `server_executable` detached and without a console window.
///
/// Standard streams are redirected to null so the child does not inherit the handles of the
/// client. The environment is inherited, including `NEXUS_DATA_DIR`.
fn spawn_detached(server_executable: &Path) -> Result<std::process::Child, PipeError> {
    let flags = DETACHED_PROCESS.0 | CREATE_NO_WINDOW.0;
    Ok(Command::new(server_executable)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(flags)
        .spawn()?)
}

fn retry_delay(attempt: u32) -> Duration {
    let factor = 1_u32 << attempt.saturating_sub(1).min(8);
    RETRY_BASE * factor
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn retry_delays_grow_with_the_attempt() {
        assert_eq!(retry_delay(1), Duration::from_millis(100));
        assert_eq!(retry_delay(2), Duration::from_millis(200));
        assert_eq!(retry_delay(3), Duration::from_millis(400));
        assert_eq!(retry_delay(4), Duration::from_millis(800));
        assert_eq!(retry_delay(5), Duration::from_millis(1600));
    }

    #[test]
    fn default_server_executable_is_next_to_the_current_exe() {
        let path = default_server_executable().expect("server path");
        let current = std::env::current_exe().expect("current exe");
        assert_eq!(
            path.file_name().and_then(|name| name.to_str()),
            Some("nexusd.exe")
        );
        assert_eq!(path.parent(), current.parent());
    }
}
