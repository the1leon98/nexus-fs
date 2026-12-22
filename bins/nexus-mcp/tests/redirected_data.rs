//! BUG-014: `nexus-mcp` explains what to do when `nexusd` refuses a redirected data folder.
//!
//! `NEXUS_DATA_DIR` is set only for the child processes, so the tests can run in parallel.

#![allow(clippy::unwrap_used)]

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn find_binary(name: &str) -> PathBuf {
    let current = std::env::current_exe().expect("test executable");
    for directory in current.ancestors() {
        let candidate = directory.join(name);
        if candidate.is_file() {
            return candidate;
        }
    }
    panic!(
        "{name} is missing next to {}; build the workspace first",
        current.display()
    );
}

fn junction(link: &Path, target: &Path) {
    let output = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .expect("run mklink");
    assert!(output.status.success(), "mklink: {output:?}");
}

#[test]
fn mcp_explains_a_redirected_data_folder_and_leaves_the_files_alone() {
    let temp = tempfile::tempdir().unwrap();
    let target = temp.path().join("elsewhere");
    fs::create_dir(&target).unwrap();
    fs::create_dir(target.join("database")).unwrap();
    fs::write(target.join("database").join("nexus.db"), "unchanged").unwrap();
    let data_dir = temp.path().join("data");
    junction(&data_dir, &target);

    let exe = find_binary("nexus-mcp.exe");
    // Make sure the daemon next to the MCP server exists before the test starts it.
    assert!(find_binary("nexusd.exe").is_file());
    let output = Command::new(&exe)
        .args(["--profile", "coding-agent"])
        .env("NEXUS_DATA_DIR", &data_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .expect("run nexus-mcp");

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("Open NEXUS FS normally once, then restart the agent"),
        "{stderr}"
    );
    assert_eq!(
        fs::read_to_string(target.join("database").join("nexus.db")).unwrap(),
        "unchanged"
    );
}

/// An agent can do nothing before NEXUS FS was set up. If it created the data folder, a packaged
/// app would keep an empty private copy that hides the real folder for good.
#[test]
fn mcp_never_creates_a_missing_data_folder() {
    let temp = tempfile::tempdir().unwrap();
    let data_dir = temp.path().join("data");
    let output = Command::new(find_binary("nexus-mcp.exe"))
        .args(["--profile", "coding-agent"])
        .env("NEXUS_DATA_DIR", &data_dir)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .output()
        .expect("run nexus-mcp");

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("Open NEXUS FS normally once, then restart the agent"),
        "{stderr}"
    );
    assert!(!data_dir.exists(), "the data folder must not be created");
}
