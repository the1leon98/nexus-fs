//! Test folders on a real disk.
//!
//! `NEXUS_TEST_DIR` selects another place than the temp folder, for example another file system.

#![allow(dead_code, clippy::unwrap_used)] // Each test binary uses a different subset.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use nexus_filesystem::{FsError, Links, NormalizedPath, RootHandle, canonical_dir, read_range};
use tempfile::TempDir;

/// `root` and `other` are storage roots, `outside` is not.
pub struct Env {
    pub base: PathBuf,
    pub root: RootHandle,
    pub other: RootHandle,
    // Last, so that the handles are closed before the folder is deleted. exFAT requires it.
    _temp: TempDir,
}

impl Env {
    pub fn new() -> Self {
        let parent =
            std::env::var_os("NEXUS_TEST_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
        let temp = tempfile::tempdir_in(parent).unwrap();
        let base = PathBuf::from(canonical_dir(&normalized(temp.path())).unwrap().as_str());
        for (folder, content) in [
            ("root", "INSIDE"),
            ("other", "OTHER"),
            ("outside", "OUTSIDE"),
        ] {
            fs::create_dir_all(base.join(folder).join("sub")).unwrap();
            fs::write(base.join(folder).join("file.txt"), content).unwrap();
            fs::write(base.join(folder).join("sub").join("file.txt"), content).unwrap();
        }
        Self {
            root: RootHandle::open(&normalized(&base.join("root"))).unwrap(),
            other: RootHandle::open(&normalized(&base.join("other"))).unwrap(),
            base,
            _temp: temp,
        }
    }

    pub fn in_root(&self, relative: &str) -> PathBuf {
        self.base.join("root").join(relative)
    }

    /// Reads a file through the scoped API.
    pub fn read(&self, relative: &str, links: Links<'_>) -> Result<String, FsError> {
        let path = self.root.scope(relative, links)?;
        let result = read_range(&path, 0, 1000)?;
        Ok(String::from_utf8(result.bytes).unwrap())
    }
}

pub fn normalized(path: &Path) -> NormalizedPath {
    NormalizedPath::parse(path.to_str().unwrap()).unwrap()
}

pub fn junction(link: &Path, target: &Path) {
    let output = Command::new("cmd")
        .args(["/c", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .unwrap();
    assert!(output.status.success(), "mklink: {output:?}");
}
