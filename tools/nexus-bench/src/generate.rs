//! Reproducible benchmark datasets (TESTING.md 6.2).
//!
//! This is a development tool: it writes only below the folder the caller passes and refuses to
//! touch a non-empty folder. It never runs as part of the product.

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

/// Datasets that `generate` can create.
#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum Dataset {
    /// 10,000 files, 500 folders, depth up to 6.
    #[value(name = "DS-10K")]
    Ds10k,
    /// 100,000 files, 5,000 folders, depth up to 10.
    #[value(name = "DS-100K")]
    Ds100k,
    /// One folder with 50,000 files, or with `--files` entries.
    #[value(name = "DS-FLAT")]
    DsFlat,
}

impl Dataset {
    /// Number of files and folders (the root counts as a folder).
    pub fn shape(self, files_override: Option<usize>) -> (usize, usize) {
        match self {
            Self::Ds10k => (10_000, 500),
            Self::Ds100k => (100_000, 5_000),
            Self::DsFlat => (files_override.unwrap_or(50_000), 1),
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Ds10k => "DS-10K",
            Self::Ds100k => "DS-100K",
            Self::DsFlat => "DS-FLAT",
        }
    }
}

/// What `generate` created.
#[derive(Debug, Clone)]
pub struct Generated {
    pub files: usize,
    pub folders: usize,
    pub bytes: u64,
    pub root: PathBuf,
}

const EXTENSIONS: [&str; 10] = [
    "txt", "md", "json", "csv", "png", "jpg", "pdf", "docx", "xlsx", "bin",
];

/// Small deterministic generator so a seed always produces the same tree.
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }

    fn next(&mut self) -> u64 {
        // xorshift64*
        let mut value = self.0;
        value ^= value >> 12;
        value ^= value << 25;
        value ^= value >> 27;
        self.0 = value;
        value.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
}

/// Writes the dataset below `target`, which must be missing or empty.
pub fn generate(
    dataset: Dataset,
    seed: u64,
    files_override: Option<usize>,
    target: &Path,
) -> Result<Generated> {
    let (files, folders) = dataset.shape(files_override);
    prepare_target(target)?;

    let mut rng = Rng::new(seed);
    let dirs = create_folders(target, folders)?;
    let mut bytes = 0_u64;

    for index in 0..files {
        let dir = &dirs[(rng.next() as usize) % dirs.len()];
        let extension = EXTENSIONS[(rng.next() as usize) % EXTENSIONS.len()];
        let name = format!("file-{index:06}.{extension}");
        let path = dir.join(name);
        let content = content_for(extension, index);
        let mut file =
            fs::File::create(&path).with_context(|| format!("creating {}", path.display()))?;
        file.write_all(content.as_bytes())
            .with_context(|| format!("writing {}", path.display()))?;
        bytes += content.len() as u64;

        if index > 0 && index % 10_000 == 0 {
            println!("  wrote {index} of {files} files…");
        }
    }

    Ok(Generated {
        files,
        folders: dirs.len(),
        bytes,
        root: target.to_path_buf(),
    })
}

fn prepare_target(target: &Path) -> Result<()> {
    if target.exists() {
        let mut entries =
            fs::read_dir(target).with_context(|| format!("reading {}", target.display()))?;
        if entries.next().is_some() {
            bail!(
                "{} is not empty; choose a new folder or remove it first",
                target.display()
            );
        }
    } else {
        fs::create_dir_all(target).with_context(|| format!("creating {}", target.display()))?;
    }
    Ok(())
}

/// Builds a balanced folder tree with `folders` directories including the root.
fn create_folders(target: &Path, folders: usize) -> Result<Vec<PathBuf>> {
    let mut dirs = Vec::with_capacity(folders);
    dirs.push(target.to_path_buf());
    for index in 0..folders.saturating_sub(1) {
        let parent = if index == 0 { 0 } else { (index - 1) / 5 };
        let path = dirs[parent].join(format!("folder-{index:04}"));
        fs::create_dir(&path).with_context(|| format!("creating {}", path.display()))?;
        dirs.push(path);
    }
    Ok(dirs)
}

fn content_for(extension: &str, index: usize) -> String {
    match extension {
        "txt" | "md" | "json" | "csv" => format!("benchmark file {index}\n"),
        _ => String::new(),
    }
}

/// Counts files and folders below `root` without following links.
pub fn count_entries(root: &Path) -> Result<(usize, usize, u64)> {
    let mut files = 0_usize;
    let mut folders = 0_usize;
    let mut bytes = 0_u64;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        folders += 1;
        for entry in fs::read_dir(&dir).with_context(|| format!("reading {}", dir.display()))? {
            let entry = entry.with_context(|| format!("reading an entry of {}", dir.display()))?;
            let file_type = entry
                .file_type()
                .with_context(|| format!("reading the type of {}", entry.path().display()))?;
            if file_type.is_dir() {
                stack.push(entry.path());
            } else if file_type.is_file() {
                files += 1;
                bytes += entry
                    .metadata()
                    .with_context(|| format!("reading metadata of {}", entry.path().display()))?
                    .len();
            }
        }
    }
    Ok((files, folders, bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dataset_is_reproducible() {
        let first = tempfile::tempdir().unwrap();
        let second = tempfile::tempdir().unwrap();
        let a = generate(Dataset::DsFlat, 7, Some(200), first.path()).unwrap();
        let b = generate(Dataset::DsFlat, 7, Some(200), second.path()).unwrap();

        assert_eq!(a.files, b.files);
        assert_eq!(a.folders, b.folders);
        assert_eq!(a.bytes, b.bytes);
        assert_eq!(
            count_entries(first.path()).unwrap(),
            count_entries(second.path()).unwrap()
        );

        // The same files end up in the same places.
        let names = |dir: &Path| {
            let mut names: Vec<String> = fs::read_dir(dir)
                .unwrap()
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect();
            names.sort();
            names
        };
        assert_eq!(names(first.path()), names(second.path()));
    }

    #[test]
    fn a_non_empty_folder_is_rejected() {
        let temp = tempfile::tempdir().unwrap();
        fs::write(temp.path().join("keep.txt"), "keep").unwrap();

        let error = generate(Dataset::Ds10k, 1, None, temp.path()).unwrap_err();

        assert!(error.to_string().contains("not empty"));
    }

    #[test]
    fn flat_files_override_is_used() {
        let temp = tempfile::tempdir().unwrap();
        let generated = generate(Dataset::DsFlat, 1, Some(10), temp.path()).unwrap();
        assert_eq!(generated.files, 10);
        assert_eq!(generated.folders, 1);
        assert_eq!(count_entries(temp.path()).unwrap().0, 10);
    }
}
