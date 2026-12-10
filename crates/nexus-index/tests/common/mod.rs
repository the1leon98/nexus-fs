//! Shared helpers for the index tests. Every test works in its own temporary folder.

#![allow(dead_code)] // Each test binary uses a different subset.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use nexus_db::Db;
use nexus_db::repo::entries::{self, EntryKind, EntrySort, FileEntry, SortOrder};
use nexus_db::repo::roots::{self, RootKind, RootStatus, StorageRoot};
use nexus_db::repo::volumes::{self, FsType as DbFsType, Volume};
use nexus_filesystem::FsType as FsVolumeType;
use nexus_filesystem::{NormalizedPath, PathKey, canonical_dir, volume_for_path};
use nexus_protocol::{FileId, RootId};
use tempfile::TempDir;

/// A migrated database, a real folder on NTFS and the matching root row.
pub struct Fixture {
    pub temp: TempDir,
    pub db: Db,
    pub root: StorageRoot,
    pub dir: PathBuf,
}

impl Fixture {
    /// Closes the database before the temporary folder is deleted (BUG-002).
    pub async fn close(self) {
        let Fixture { temp, db, .. } = self;
        db.close().await;
        temp.close().unwrap();
    }
}

pub async fn create(supports_file_ids: bool) -> Fixture {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("root");
    fs::create_dir_all(&dir).unwrap();
    let canonical = canonical_dir(&normalized(&dir)).unwrap();
    let volume = volume_for_path(&canonical).unwrap();
    let mount = volume
        .mount_points
        .first()
        .expect("the volume has a mount point")
        .clone();
    let rel_path = relative_to_mount(canonical.as_str(), &mount);

    let db = Db::open(temp.path().join("database").join("nexus.db"))
        .await
        .unwrap();
    db.migrate(
        temp.path().join("backups"),
        nexus_filesystem::natural_sort_key,
    )
    .await
    .unwrap();

    let row = Volume {
        volume_id: volume.volume_id.clone(),
        serial: i64::from(volume.serial),
        fs_type: db_fs_type(volume.fs_type),
        label: volume.label.clone(),
        last_mount_point: Some(mount),
        supports_file_ids,
        is_removable: false,
        last_seen_at: 1,
    };
    let root = StorageRoot {
        root_id: RootId::new(),
        kind: RootKind::Native,
        display_name: "Test".to_owned(),
        volume_id: volume.volume_id.clone(),
        rel_path_key: PathKey::of(&rel_path).as_str().to_owned(),
        rel_path,
        status: RootStatus::Online,
        follow_reparse_points: false,
        index_content: true,
        ai_cloud_allowed: false,
        last_full_scan_at: None,
        created_at: 1,
        updated_at: 1,
    };
    db.write(async |conn| {
        volumes::insert(&mut *conn, &row).await?;
        roots::insert(&mut *conn, &root).await?;
        Ok(())
    })
    .await
    .unwrap();

    Fixture {
        temp,
        db,
        root,
        dir,
    }
}

fn normalized(path: &Path) -> NormalizedPath {
    NormalizedPath::parse(path.to_str().unwrap()).unwrap()
}

fn relative_to_mount(path: &str, mount: &str) -> String {
    let mount = mount.trim_end_matches('\\');
    if path.eq_ignore_ascii_case(mount) {
        return String::new();
    }
    path.strip_prefix(&format!("{mount}\\"))
        .or_else(|| path.get(mount.len() + 1..))
        .unwrap_or_default()
        .to_owned()
}

fn db_fs_type(fs_type: FsVolumeType) -> DbFsType {
    match fs_type {
        FsVolumeType::Ntfs => DbFsType::Ntfs,
        FsVolumeType::Refs => DbFsType::Refs,
        FsVolumeType::ExFat => DbFsType::ExFat,
        FsVolumeType::Fat32 => DbFsType::Fat32,
        FsVolumeType::Other => DbFsType::Other,
    }
}

/// All indexed entries below the root, without the root entry itself.
pub async fn all_entries(fixture: &Fixture) -> Vec<FileEntry> {
    let mut conn = fixture.db.read().await.unwrap();
    let root = entries::get_by_rel_path(&mut conn, fixture.root.root_id, "")
        .await
        .unwrap()
        .expect("the root entry exists");
    drop(conn);
    let mut found = Vec::new();
    let mut queue = vec![root.entry_id];
    while let Some(parent_id) = queue.pop() {
        let mut conn = fixture.db.read().await.unwrap();
        let mut offset = 0_u32;
        loop {
            let page = entries::children(
                &mut conn,
                parent_id,
                EntrySort::Name,
                SortOrder::Asc,
                offset,
                1000,
            )
            .await
            .unwrap();
            let count = page.len();
            for entry in page {
                queue.push(entry.entry_id);
                found.push(entry);
            }
            offset += u32::try_from(count).unwrap();
            if count < 1000 {
                break;
            }
        }
    }
    found
}

/// Paths (relative to the root, `\` as separator) with `uid` and kind.
pub async fn uid_map(fixture: &Fixture) -> BTreeMap<String, (FileId, EntryKind)> {
    all_entries(fixture)
        .await
        .into_iter()
        .map(|entry| {
            (
                entry.entry.rel_path.clone(),
                (entry.entry.uid, entry.entry.kind),
            )
        })
        .collect()
}

pub async fn entry(fixture: &Fixture, rel_path: &str) -> Option<FileEntry> {
    let key = PathKey::of(rel_path);
    let mut conn = fixture.db.read().await.unwrap();
    entries::get_by_rel_path(&mut conn, fixture.root.root_id, key.as_str())
        .await
        .unwrap()
}

/// Directory tree as the test expects it: relative path -> (is folder, size).
pub fn walk(dir: &Path) -> BTreeMap<String, (bool, u64)> {
    fn visit(base: &Path, dir: &Path, out: &mut BTreeMap<String, (bool, u64)>) {
        for entry in fs::read_dir(dir).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let rel = path
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .replace('/', "\\");
            let metadata = entry.metadata().unwrap();
            out.insert(rel, (metadata.is_dir(), metadata.len()));
            if metadata.is_dir() {
                visit(base, &path, out);
            }
        }
    }
    let mut out = BTreeMap::new();
    visit(dir, dir, &mut out);
    out
}

/// Indexed tree in the same shape as [`walk`].
pub async fn indexed_map(fixture: &Fixture) -> BTreeMap<String, (bool, u64)> {
    all_entries(fixture)
        .await
        .into_iter()
        .map(|entry| {
            (
                entry.entry.rel_path.clone(),
                (
                    entry.entry.kind == EntryKind::Dir,
                    entry.entry.size.unwrap_or(0).cast_unsigned(),
                ),
            )
        })
        .collect()
}

/// Deterministic tree: `dirs` folders and `files` empty files, depth at most 6 (testplan DS-10K).
pub fn build_tree(root: &Path, dirs: usize, files: usize) {
    let mut random = Lcg::new(0x5EED_1234_ABCD);
    let mut folders = vec![root.to_path_buf()];
    for index in 0..dirs {
        let candidate = &folders[random.below(folders.len())];
        let depth = candidate.strip_prefix(root).unwrap().components().count();
        let parent = if depth >= 5 {
            root.to_path_buf()
        } else {
            candidate.clone()
        };
        let folder = parent.join(format!("dir_{index:04}"));
        fs::create_dir(&folder).unwrap();
        folders.push(folder);
    }
    for index in 0..files {
        let folder = &folders[random.below(folders.len())];
        let extension = ["txt", "bin", "rs", "json"][random.below(4)];
        fs::write(folder.join(format!("file_{index:05}.{extension}")), []).unwrap();
    }
}

struct Lcg(u64);

impl Lcg {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn below(&mut self, bound: usize) -> usize {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        usize::try_from(self.0 >> 33).unwrap() % bound
    }
}

/// A junction. Can be created without administrator rights.
pub fn junction(link: &Path, target: &Path) {
    let status = Command::new("cmd")
        .arg("/C")
        .arg("mklink")
        .arg("/J")
        .arg(link)
        .arg(target)
        .status()
        .unwrap();
    assert!(status.success(), "mklink failed for {}", link.display());
}

/// Denies the current user the right to list a folder; the guard restores it on drop.
pub struct DeniedFolder {
    path: PathBuf,
    user: String,
}

impl Drop for DeniedFolder {
    fn drop(&mut self) {
        let _ = Command::new("icacls")
            .arg(&self.path)
            .arg("/remove:d")
            .arg(&self.user)
            .status();
    }
}

pub fn deny_read(path: &Path) -> DeniedFolder {
    let user = std::env::var("USERNAME").unwrap_or_else(|_| "Everyone".to_owned());
    let status = Command::new("icacls")
        .arg(path)
        .arg("/deny")
        .arg(format!("{user}:(OI)(CI)(RD)"))
        .status()
        .unwrap();
    assert!(
        status.success(),
        "icacls /deny failed for {}",
        path.display()
    );
    DeniedFolder {
        path: path.to_path_buf(),
        user,
    }
}
