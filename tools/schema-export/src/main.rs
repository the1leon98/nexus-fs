//! Exports the JSON schemas of `nexus-protocol` to one file per public type.
//!
//! The generated files are the input of `apps/desktop/scripts/gen-types.mjs`, which turns them
//! into the TypeScript types under `apps/desktop/src/generated/` (D-110). The output is
//! deterministic: the same protocol version produces byte-identical files.
//!
//! Usage: `schema-export [OUTPUT_DIR]` (default `generated/schema`, relative to the working
//! directory). `schema-export --help` prints the usage.

#![cfg_attr(test, allow(clippy::unwrap_used))]

use std::collections::BTreeSet;
use std::env;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

/// Output directory used when the caller does not pass one, relative to the working directory.
const DEFAULT_OUTPUT_DIR: &str = "generated/schema";

/// What the exporter should do for the given command line.
enum Command {
    /// Print the usage text and exit successfully.
    Help,
    /// Write the schemas to the given directory.
    Export(String),
}

/// Result of one export run.
struct ExportSummary {
    /// Number of schema files written.
    written: usize,
    /// Number of outdated schema files removed.
    removed: usize,
}

fn main() -> ExitCode {
    match parse_args(env::args_os().skip(1)) {
        Ok(Command::Help) => {
            print_usage();
            ExitCode::SUCCESS
        }
        Ok(Command::Export(output_dir)) => match export_schemas(Path::new(&output_dir)) {
            Ok(summary) => {
                println!(
                    "schema-export: wrote {} files, removed {} outdated file(s) in {output_dir}",
                    summary.written, summary.removed
                );
                ExitCode::SUCCESS
            }
            Err(message) => {
                eprintln!("schema-export: {message}");
                ExitCode::FAILURE
            }
        },
        Err(message) => {
            eprintln!("schema-export: {message}");
            print_usage();
            ExitCode::FAILURE
        }
    }
}

/// Interprets the command line.
///
/// # Errors
///
/// Returns a message when an unknown argument or more than one path is given.
fn parse_args(args: impl Iterator<Item = OsString>) -> Result<Command, String> {
    let mut output_dir = None;

    for arg in args {
        let text = arg
            .into_string()
            .map_err(|_| "arguments must be valid UTF-8".to_owned())?;
        if text == "-h" || text == "--help" {
            return Ok(Command::Help);
        }
        if text.starts_with('-') {
            return Err(format!("unknown option {text}"));
        }
        if output_dir.is_some() {
            return Err("expected at most one output directory".to_owned());
        }
        output_dir = Some(text);
    }

    Ok(Command::Export(
        output_dir.unwrap_or_else(|| DEFAULT_OUTPUT_DIR.to_owned()),
    ))
}

/// Writes one `<Type>.json` per schema and removes leftover files from earlier exports.
///
/// # Errors
///
/// Returns a message when the directory cannot be created, a schema cannot be serialized, or a
/// file cannot be written or removed.
fn export_schemas(output_dir: &Path) -> Result<ExportSummary, String> {
    fs::create_dir_all(output_dir).map_err(|error| {
        format!(
            "cannot create output directory {}: {error}",
            output_dir.display()
        )
    })?;

    let mut written = BTreeSet::new();

    for (name, schema) in nexus_protocol::schema::all_schemas() {
        let file_name = schema_file_name(name)?;
        let json = serde_json::to_string_pretty(&schema.to_value())
            .map_err(|error| format!("cannot serialize schema {name}: {error}"))?;
        let path = output_dir.join(&file_name);

        fs::write(&path, format!("{json}\n"))
            .map_err(|error| format!("cannot write {}: {error}", path.display()))?;
        written.insert(file_name);
    }

    let removed = remove_stale_schemas(output_dir, &written)?;

    Ok(ExportSummary {
        written: written.len(),
        removed,
    })
}

/// Returns the file name for a schema, rejecting names that could escape the output directory.
///
/// # Errors
///
/// Returns a message when the name is empty or contains anything but ASCII letters, digits or
/// underscores.
fn schema_file_name(name: &str) -> Result<String, String> {
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
        return Err(format!("unexpected schema name {name:?}"));
    }
    Ok(format!("{name}.json"))
}

/// Deletes `*.json` files in the output directory that are not part of the current export.
///
/// Only files are removed; subdirectories are left untouched.
///
/// # Errors
///
/// Returns a message when the directory cannot be read or a stale file cannot be removed.
fn remove_stale_schemas(output_dir: &Path, keep: &BTreeSet<String>) -> Result<usize, String> {
    let entries = fs::read_dir(output_dir).map_err(|error| {
        format!(
            "cannot read output directory {}: {error}",
            output_dir.display()
        )
    })?;

    let mut removed = 0;

    for entry in entries {
        let entry = entry.map_err(|error| {
            format!("cannot read an entry of {}: {error}", output_dir.display())
        })?;
        let is_file = entry
            .file_type()
            .map_err(|error| format!("cannot inspect {}: {error}", entry.path().display()))?
            .is_file();
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };

        if !is_file || !name.ends_with(".json") || keep.contains(&name) {
            continue;
        }

        fs::remove_file(entry.path())
            .map_err(|error| format!("cannot remove {}: {error}", entry.path().display()))?;
        removed += 1;
    }

    Ok(removed)
}

/// Prints the command usage.
fn print_usage() {
    println!("usage: schema-export [OUTPUT_DIR]");
    println!("  Writes one JSON schema file per public protocol type.");
    println!("  OUTPUT_DIR defaults to {DEFAULT_OUTPUT_DIR}.");
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU32, Ordering};

    static COUNTER: AtomicU32 = AtomicU32::new(0);

    fn temp_dir(label: &str) -> PathBuf {
        let unique = COUNTER.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!(
            "nexus-schema-export-{}-{label}-{unique}",
            std::process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn read_directory(dir: &Path) -> BTreeMap<String, String> {
        let mut files = BTreeMap::new();
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let name = entry.file_name().to_string_lossy().into_owned();
            files.insert(name, fs::read_to_string(entry.path()).unwrap());
        }
        files
    }

    #[test]
    fn writes_one_valid_json_file_per_schema() {
        let dir = temp_dir("all");
        let summary = export_schemas(&dir).unwrap();

        let schemas = nexus_protocol::schema::all_schemas();
        assert_eq!(summary.written, schemas.len());
        assert_eq!(read_directory(&dir).len(), schemas.len());

        for (name, _) in schemas {
            let text = fs::read_to_string(dir.join(format!("{name}.json"))).unwrap();
            let value: serde_json::Value = serde_json::from_str(&text).unwrap();
            assert!(value.is_object(), "schema {name} is not an object");
        }

        let status_info = fs::read_to_string(dir.join("StatusInfo.json")).unwrap();
        assert!(status_info.contains("protocol_version"));

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn export_is_deterministic() {
        let dir = temp_dir("repeat");
        export_schemas(&dir).unwrap();
        let first = read_directory(&dir);

        export_schemas(&dir).unwrap();
        let second = read_directory(&dir);

        assert_eq!(first, second);
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn removes_schema_files_that_are_no_longer_exported() {
        let dir = temp_dir("stale");
        let stale = dir.join("Obsolete.json");
        fs::write(&stale, "{}").unwrap();
        let other = dir.join("notes.txt");
        fs::write(&other, "keep me").unwrap();

        let summary = export_schemas(&dir).unwrap();

        assert_eq!(summary.removed, 1);
        assert!(!stale.exists());
        assert!(other.exists());

        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_output_path_that_is_a_file() {
        let dir = temp_dir("error");
        let file = dir.join("not-a-directory");
        fs::write(&file, "x").unwrap();

        let result = export_schemas(&file);

        assert!(result.is_err());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rejects_unknown_options_and_extra_paths() {
        let unknown = parse_args([OsString::from("--nope")].into_iter());
        assert!(unknown.is_err());

        let extra = parse_args([OsString::from("a"), OsString::from("b")].into_iter());
        assert!(extra.is_err());
    }
}
