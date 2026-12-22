//! BUG-014: `nexus-mcp` explains what to do when `nexusd` refuses a redirected data folder.
//!
//! This test binary contains one test because the child processes inherit `NEXUS_DATA_DIR` from
//! their own command line.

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
fn mcp_explains_a_redirected_data_folder_and_leaves_no_database() {
    let temp = tempfile::tempdir().unwrap();
    let target = temp.path().join("elsewhere");
    fs::create_dir(&target).unwrap();
    fs::write(target.join("keep.txt"), "unchanged").unwrap();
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
    assert!(!target.join("database").exists());
    assert_eq!(
        fs::read_to_string(target.join("keep.txt")).unwrap(),
        "unchanged"
    );
}
