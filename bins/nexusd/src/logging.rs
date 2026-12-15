//! File logging for `nexusd` (ARCHITECTURE.md 9, S6-02).
//!
//! Logs are written to `<data folder>/logs/nexusd.log.<date>` and rotate daily; the newest seven
//! files are kept. Only metadata, error codes and paths are logged, never file contents, secrets
//! or approval reason texts.

use std::path::Path;

use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{RollingFileAppender, Rotation};

/// Prefix of the daily log files in the `logs` folder of the data directory.
pub const LOG_FILE_PREFIX: &str = "nexusd.log";
/// Number of daily log files kept on disk.
pub const LOG_FILES_KEPT: usize = 7;

/// Installs the rolling file logger below `data_dir/logs`.
///
/// The returned guard must be kept alive until the process exits so buffered lines are flushed.
///
/// # Errors
/// Returns a message when the log directory or file cannot be opened or a global logger is
/// already installed.
pub fn init(data_dir: &Path) -> Result<WorkerGuard, String> {
    let logs_dir = data_dir.join("logs");
    let appender = RollingFileAppender::builder()
        .rotation(Rotation::DAILY)
        .filename_prefix(LOG_FILE_PREFIX)
        .filename_suffix("")
        .max_log_files(LOG_FILES_KEPT)
        .build(&logs_dir)
        .map_err(|error| {
            format!(
                "cannot open the log file in {}: {error}",
                logs_dir.display()
            )
        })?;
    let (writer, guard) = tracing_appender::non_blocking(appender);
    tracing_subscriber::fmt()
        .with_writer(writer)
        .with_ansi(false)
        .with_max_level(tracing::Level::INFO)
        .try_init()
        .map_err(|error| format!("cannot install the logger: {error}"))?;
    Ok(guard)
}
