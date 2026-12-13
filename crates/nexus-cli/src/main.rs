//! `nexus` is the read-only command-line client for NEXUS FS (S5-09, API.md 5.1).
//!
//! Every command runs in-process against [`Core::open_readonly`]: the database is opened with
//! SQLite `mode=ro`, nothing is migrated or repaired, and no indexer, watcher or snapshot
//! retention starts. Changing methods answer `PERMISSION_DENIED`.
//!
//! Exit codes: 0 success, 1 other NEXUS error, 2 usage error, 3 not found, 4 no permission.

#![cfg_attr(test, allow(clippy::unwrap_used))]

use std::process::ExitCode;

use clap::{Parser, Subcommand};
use nexus_core::{ClientInfo, Core, CoreConfig, Principal, RequestContext};
use nexus_protocol::{
    ErrorCode, FileFilter, FileSort, FilesListParams, NexusError, OpsHistoryParams, Request,
    Response, RootsListParams, SearchContentParams, SearchFilesParams, SearchFilter, SessionId,
    SortOrder, SystemStatusParams, VolumesListResult,
};

/// Read NEXUS status, storage areas, files, search results and operation history.
#[derive(Debug, Parser)]
#[command(name = "nexus", version, about)]
struct Cli {
    /// Print the raw protocol result as JSON.
    #[arg(long, global = true)]
    json: bool,
    /// The command to run.
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Server version, protocol version, uptime and storage area count.
    Status,
    /// Manage storage areas (read-only).
    Roots {
        /// What to show.
        #[command(subcommand)]
        command: RootsCommand,
    },
    /// List the content of a storage area or folder.
    Files {
        /// What to show.
        #[command(subcommand)]
        command: FilesCommand,
    },
    /// Find entries by name, or by indexed content with `--content`.
    Search {
        /// Text to find (at most 200 characters).
        text: String,
        /// Search file content instead of names.
        #[arg(long)]
        content: bool,
    },
    /// Read the operation history.
    Operations {
        /// What to show.
        #[command(subcommand)]
        command: OperationsCommand,
    },
}

#[derive(Debug, Subcommand)]
enum RootsCommand {
    /// List every storage area.
    List,
}

#[derive(Debug, Subcommand)]
enum FilesCommand {
    /// List a folder by root id or absolute path.
    List {
        /// A root id (UUID) or an absolute path inside a storage area.
        target: String,
    },
}

#[derive(Debug, Subcommand)]
enum OperationsCommand {
    /// The recorded operations, newest first.
    History,
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    let config = match CoreConfig::from_env(env!("CARGO_PKG_VERSION")) {
        Ok(config) => config,
        Err(error) => return fail(&error),
    };
    let core = match Core::open_readonly(config).await {
        Ok(core) => core,
        Err(error) => {
            // A missing database is a normal state, not a command failure: the CLI never creates
            // one. It is still an error of the run, so the exit code is 1 (see docs/cli.md).
            eprintln!("nexus: {:?}: {}", error.code, error.message);
            return ExitCode::from(1);
        }
    };
    let code = run(&core, cli).await;
    core.shutdown().await;
    code
}

async fn run(core: &Core, cli: Cli) -> ExitCode {
    let context = RequestContext::new(
        Principal::UserCli,
        SessionId::new(),
        ClientInfo::new("nexus-cli", env!("CARGO_PKG_VERSION")),
    );
    let request = match &cli.command {
        Command::Status => Request::SystemStatus(SystemStatusParams {}),
        Command::Roots {
            command: RootsCommand::List,
        } => Request::RootsList(RootsListParams {}),
        Command::Files {
            command: FilesCommand::List { target },
        } => match files_request(core, &context, target).await {
            Ok(request) => request,
            Err(error) => return fail(&error),
        },
        Command::Search { text, content } => {
            if *content {
                Request::SearchContent(SearchContentParams {
                    query: text.clone(),
                    root_ids: Vec::new(),
                    filter: SearchFilter::default(),
                    limit: None,
                    cursor: None,
                })
            } else {
                Request::SearchFiles(SearchFilesParams {
                    query: text.clone(),
                    root_ids: Vec::new(),
                    filter: SearchFilter::default(),
                    sort: nexus_protocol::SearchSort::Relevance,
                    order: SortOrder::Asc,
                    limit: None,
                    cursor: None,
                })
            }
        }
        Command::Operations {
            command: OperationsCommand::History,
        } => Request::OpsHistory(OpsHistoryParams::default()),
    };

    let response = match core.handle(&context, request).await {
        Ok(response) => response,
        Err(error) => return fail(&error),
    };
    if cli.json {
        match response.into_result() {
            Ok(value) => {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&value).unwrap_or_default()
                );
                return ExitCode::SUCCESS;
            }
            Err(error) => {
                eprintln!("nexus: cannot serialize the result: {error}");
                return ExitCode::from(1);
            }
        }
    }
    print_response(response);
    ExitCode::SUCCESS
}

/// Finds the storage area for a root id or absolute path and builds `files.list`.
async fn files_request(
    core: &Core,
    context: &RequestContext,
    target: &str,
) -> Result<Request, NexusError> {
    let roots = match core
        .handle(context, Request::RootsList(RootsListParams {}))
        .await?
    {
        Response::RootsList(result) => result.roots,
        other => {
            return Err(NexusError::new(
                ErrorCode::Internal,
                format!("unexpected roots.list response: {other:?}"),
            ));
        }
    };
    if let Some(root) = roots.iter().find(|root| root.root_id.to_string() == target) {
        return Ok(Request::FilesList(FilesListParams {
            root_id: root.root_id,
            rel_path: String::new(),
            sort: FileSort::Name,
            order: SortOrder::Asc,
            filter: FileFilter::default(),
            limit: None,
            cursor: None,
        }));
    }

    let lower = target.to_lowercase();
    let mut found = None;
    for root in &roots {
        let path = root.path.to_lowercase();
        if lower == path {
            found = Some((root.root_id, String::new()));
            break;
        }
        let prefix = format!("{}\\", path.trim_end_matches('\\'));
        if lower.starts_with(&prefix) {
            let rel = target[root.path.len()..].trim_start_matches(['\\', '/']);
            found = Some((root.root_id, rel.replace('/', "\\")));
            break;
        }
    }
    let Some((root_id, rel_path)) = found else {
        return Err(NexusError::new(
            ErrorCode::NotFound,
            "No storage area contains this path",
        ));
    };
    Ok(Request::FilesList(FilesListParams {
        root_id,
        rel_path,
        sort: FileSort::Name,
        order: SortOrder::Asc,
        filter: FileFilter::default(),
        limit: None,
        cursor: None,
    }))
}

fn print_response(response: Response) {
    match response {
        Response::SystemStatus(status) => {
            println!("server:   {}", status.server_version);
            println!("protocol: {}", status.protocol_version);
            println!(
                "roots:    {} online of {}",
                status.roots_online, status.roots_total
            );
            println!("uptime:   {} ms", status.uptime_ms);
        }
        Response::RootsList(result) => {
            let rows: Vec<Vec<String>> = result
                .roots
                .into_iter()
                .map(|root| {
                    vec![
                        root.root_id.to_string(),
                        format!("{:?}", root.kind).to_lowercase(),
                        root.display_name,
                        format!("{:?}", root.status).to_lowercase(),
                        root.path,
                    ]
                })
                .collect();
            print_table(&["ID", "KIND", "NAME", "STATUS", "PATH"], &rows);
        }
        Response::FilesList(result) => {
            let rows: Vec<Vec<String>> = result
                .items
                .into_iter()
                .map(|entry| {
                    vec![
                        format!("{:?}", entry.kind).to_lowercase(),
                        entry
                            .size
                            .map_or_else(|| "-".to_owned(), |size| size.to_string()),
                        entry.rel_path,
                    ]
                })
                .collect();
            print_table(&["KIND", "SIZE", "PATH"], &rows);
        }
        Response::SearchFiles(result) | Response::SearchContent(result) => {
            let rows: Vec<Vec<String>> = result
                .items
                .into_iter()
                .map(|hit| {
                    vec![
                        format!("{:?}", hit.match_type).to_lowercase(),
                        hit.name,
                        hit.rel_path,
                    ]
                })
                .collect();
            print_table(&["MATCH", "NAME", "PATH"], &rows);
        }
        Response::OpsHistory(result) => {
            let rows: Vec<Vec<String>> = result
                .operations
                .into_iter()
                .map(|entry| {
                    vec![
                        format_time(entry.created_at),
                        format!("{:?}", entry.kind).to_lowercase(),
                        format!("{:?}", entry.status).to_lowercase(),
                        entry.summary,
                    ]
                })
                .collect();
            print_table(&["WHEN", "KIND", "STATUS", "SUMMARY"], &rows);
        }
        Response::VolumesList(VolumesListResult { volumes }) => {
            let rows: Vec<Vec<String>> = volumes
                .into_iter()
                .map(|volume| {
                    vec![
                        volume.volume_id,
                        volume.label.unwrap_or_default(),
                        volume.mount_points.join(", "),
                        volume.free_bytes.to_string(),
                    ]
                })
                .collect();
            print_table(&["VOLUME", "LABEL", "MOUNT", "FREE"], &rows);
        }
        other => {
            // The CLI only builds the read requests above; anything else is a programming error.
            eprintln!("nexus: unexpected response: {other:?}");
        }
    }
}

fn print_table(headers: &[&str], rows: &[Vec<String>]) {
    let mut widths: Vec<usize> = headers.iter().map(|header| header.len()).collect();
    for row in rows {
        for (index, value) in row.iter().enumerate() {
            if index < widths.len() {
                widths[index] = widths[index].max(value.chars().count());
            }
        }
    }
    let line = |values: &[String]| {
        values
            .iter()
            .enumerate()
            .map(|(index, value)| format!("{value:<width$}", width = widths[index]))
            .collect::<Vec<_>>()
            .join("  ")
            .trim_end()
            .to_owned()
    };
    let header: Vec<String> = headers.iter().map(|header| (*header).to_owned()).collect();
    println!("{}", line(&header));
    println!(
        "{}",
        widths
            .iter()
            .map(|width| "-".repeat(*width))
            .collect::<Vec<_>>()
            .join("  ")
            .trim_end()
    );
    for row in rows {
        println!("{}", line(row));
    }
}

/// Formats Unix milliseconds as local time with its offset, for example
/// `2026-12-13 16:21:00 +01:00`.
///
/// `--json` keeps the raw UTC value of the protocol, so scripts stay time zone independent (S6-00).
fn format_time(unix_ms: i64) -> String {
    let offset = local_offset_seconds(unix_ms);
    format_time_with_offset(unix_ms, offset)
}

/// The UTC offset in seconds that applied at `unix_ms` (daylight saving included).
fn local_offset_seconds(unix_ms: i64) -> i32 {
    use time::{OffsetDateTime, UtcOffset};

    OffsetDateTime::from_unix_timestamp(unix_ms.div_euclid(1000))
        .ok()
        .and_then(|local| UtcOffset::local_offset_at(local).ok())
        .unwrap_or(UtcOffset::UTC)
        .whole_seconds()
}

/// Formats Unix milliseconds shifted by `offset_seconds` and appends the offset.
fn format_time_with_offset(unix_ms: i64, offset_seconds: i32) -> String {
    let seconds = unix_ms.div_euclid(1000) + i64::from(offset_seconds);
    let days = seconds.div_euclid(86_400);
    let rest = seconds.rem_euclid(86_400);
    // Days since 1970-01-01 to a civil date (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    let sign = if offset_seconds < 0 { '-' } else { '+' };
    let offset = offset_seconds.abs();
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02} {sign}{:02}:{:02}",
        rest / 3600,
        (rest % 3600) / 60,
        rest % 60,
        offset / 3600,
        (offset % 3600) / 60,
    )
}

fn fail(error: &NexusError) -> ExitCode {
    let code = match error.code {
        ErrorCode::NotFound => 3,
        ErrorCode::PermissionDenied => 4,
        ErrorCode::InvalidArgument => 2,
        _ => 1,
    };
    let reason = error
        .details
        .as_ref()
        .and_then(|details| details.get("reason"))
        .and_then(|reason| reason.as_str());
    match reason {
        Some(reason) => eprintln!("nexus: {:?}: {} ({reason})", error.code, error.message),
        None => eprintln!("nexus: {:?}: {}", error.code, error.message),
    }
    ExitCode::from(code)
}

#[cfg(test)]
mod tests {
    use super::{format_time_with_offset, local_offset_seconds};

    #[test]
    fn the_epoch_is_formatted_with_its_offset() {
        assert_eq!(format_time_with_offset(0, 0), "1970-01-01 00:00:00 +00:00");
        assert_eq!(
            format_time_with_offset(0, 3600),
            "1970-01-01 01:00:00 +01:00"
        );
        assert_eq!(
            format_time_with_offset(0, -5 * 3600 - 1800),
            "1969-12-31 18:30:00 -05:30"
        );
        // 2026-12-13 16:21:00 UTC in a zone one hour ahead.
        assert_eq!(
            format_time_with_offset(1_797_178_860_000, 3600),
            "2026-12-13 17:21:00 +01:00"
        );
    }

    #[test]
    fn a_known_offset_stays_within_the_utc_range() {
        // The machine that runs the test may be anywhere; the offset is a whole number of minutes
        // between -12 and +14 hours.
        for timestamp in [0, 1_797_063_660_000] {
            let offset = local_offset_seconds(timestamp);
            assert!((-12 * 3600..=14 * 3600).contains(&offset), "{offset}");
            assert_eq!(offset % 60, 0);
        }
    }
}
