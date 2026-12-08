//! Listing, metadata, reading and hashing on a real disk.

#![allow(clippy::unwrap_used)]

mod common;

use std::collections::BTreeMap;
use std::fs;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::OpenOptionsExt;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use common::{Env, junction};
use nexus_filesystem::{
    EntryKind, FsError, Links, RawEntry, ScopedPath, hash_file, open_with_default_app, read_dir,
    read_range, stat, volume_for_path,
};

fn scope(env: &Env, relative: &str) -> ScopedPath {
    env.root.scope(relative, Links::Deny).unwrap()
}

fn list(path: &ScopedPath) -> BTreeMap<String, RawEntry> {
    read_dir(path)
        .unwrap()
        .map(|entry| entry.map(|entry| (entry.name.clone(), entry)).unwrap())
        .collect()
}

#[test]
fn folder_is_listed_with_properties() {
    let env = Env::new();
    let modified = UNIX_EPOCH + Duration::from_secs(1_600_000_000);
    let file = fs::File::create(env.in_root("Grüße 😀.TXT")).unwrap();
    file.set_len(5).unwrap();
    file.set_modified(modified).unwrap();
    drop(file);

    let entries = list(&scope(&env, ""));
    let names: Vec<&str> = entries.keys().map(String::as_str).collect();
    assert_eq!(names, ["Grüße 😀.TXT", "file.txt", "sub"]);
    let file = &entries["Grüße 😀.TXT"];
    assert_eq!((file.kind, file.size), (EntryKind::File, Some(5)));
    assert_eq!(file.modified_at, 1_600_000_000_000);
    assert_eq!(file.reparse_tag, None);
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    assert!(now.abs_diff(u128::try_from(file.created_at).unwrap()) < 60_000);
    assert_eq!(
        (entries["sub"].kind, entries["sub"].size),
        (EntryKind::Dir, None)
    );
    assert_eq!(entries["sub"].attributes & 0x10, 0x10);
}

#[test]
fn links_are_listed_but_not_followed() {
    let env = Env::new();
    junction(&env.in_root("junction"), &env.base.join("outside"));
    let entry = &list(&scope(&env, ""))["junction"];
    assert_eq!((entry.kind, entry.size), (EntryKind::Junction, None));
    assert_eq!(entry.reparse_tag, Some(0xA000_0003));
}

#[test]
fn unrepresentable_names_do_not_stop_the_listing() {
    let env = Env::new();
    // A lone surrogate is allowed in NTFS names, but it is not Unicode.
    let name = std::ffi::OsString::from_wide(&[0x61, 0xD800]);
    fs::write(env.base.join("root").join(name), "").unwrap();
    let (good, bad): (Vec<_>, Vec<_>) =
        read_dir(&scope(&env, "")).unwrap().partition(Result::is_ok);
    assert_eq!(good.len(), 2);
    assert!(matches!(bad[..], [Err(FsError::NameNotUnicode)]), "{bad:?}");
}

#[test]
fn large_and_empty_folders_are_complete() {
    let env = Env::new();
    for index in 0..3000 {
        fs::write(
            env.in_root(&format!(r"sub\file-{index:05}-{}", "x".repeat(40))),
            "",
        )
        .unwrap();
    }
    assert_eq!(list(&scope(&env, "sub")).len(), 3001);
    fs::create_dir(env.in_root("empty")).unwrap();
    assert!(list(&scope(&env, "empty")).is_empty());
}

#[test]
fn metadata_matches_the_listing() {
    let env = Env::new();
    let path = scope(&env, "file.txt");
    let (metadata, entry) = (stat(&path).unwrap(), &list(&scope(&env, ""))["file.txt"]);
    assert_eq!((metadata.kind, metadata.size), (EntryKind::File, Some(6)));
    assert_eq!(metadata.modified_at, entry.modified_at);
    assert_eq!(metadata.created_at, entry.created_at);
    assert_eq!(metadata.attributes, entry.attributes);
    assert_eq!(metadata.link_count, 1);
    let folder = stat(&scope(&env, "sub")).unwrap();
    assert_eq!((folder.kind, folder.size), (EntryKind::Dir, None));
}

#[test]
fn file_id_survives_a_rename_and_is_shared_by_hard_links() {
    let env = Env::new();
    if !volume_for_path(env.root.path()).unwrap().supports_file_ids {
        return;
    }
    let id = |name: &str| stat(&scope(&env, name)).unwrap().fs_file_id.unwrap();
    let original = id("file.txt");
    assert_ne!(original, id(r"sub\file.txt"));
    fs::rename(env.in_root("file.txt"), env.in_root(r"sub\moved.txt")).unwrap();
    assert_eq!(id(r"sub\moved.txt"), original);
    // ReFS supports hard links only in newer versions.
    if fs::hard_link(env.in_root(r"sub\moved.txt"), env.in_root("hard.txt")).is_ok() {
        assert_eq!(id("hard.txt"), original);
        assert_eq!(stat(&scope(&env, "hard.txt")).unwrap().link_count, 2);
    }
}

#[test]
fn ranges_are_read_exactly() {
    let env = Env::new();
    fs::write(env.in_root("data"), b"0123456789").unwrap();
    let path = scope(&env, "data");
    for (offset, max, expected, truncated) in [
        (0, 100, "0123456789", false),
        (0, 10, "0123456789", false),
        (0, 4, "0123", true),
        (4, 4, "4567", true),
        (8, 4, "89", false),
        (10, 4, "", false),
        (u64::MAX, 4, "", false),
        (0, 0, "", true),
    ] {
        let result = read_range(&path, offset, max).unwrap();
        assert_eq!(result.bytes, expected.as_bytes(), "{offset} {max}");
        assert_eq!(
            (result.truncated, result.total_size),
            (truncated, 10),
            "{offset} {max}"
        );
    }
    // The limit is not allocated in advance.
    assert_eq!(read_range(&path, 0, usize::MAX).unwrap().bytes.len(), 10);
}

#[test]
fn wrong_kinds_and_missing_paths_are_reported() {
    let env = Env::new();
    let (file, folder) = (scope(&env, "file.txt"), scope(&env, "sub"));
    assert!(matches!(read_dir(&file), Err(FsError::NotADirectory)));
    assert!(matches!(read_range(&folder, 0, 1), Err(FsError::NotAFile)));
    assert!(matches!(hash_file(&folder), Err(FsError::NotAFile)));
    assert!(matches!(
        open_with_default_app(&folder),
        Err(FsError::NotAFile)
    ));
    for missing in ["missing.txt", r"missing\file.txt"] {
        let result = env.root.scope(missing, Links::Deny);
        assert!(
            matches!(result, Err(FsError::NotFound)),
            "{missing}: {result:?}"
        );
    }
    let result = env.root.scope(r"file.txt\x", Links::Deny);
    assert!(matches!(result, Err(FsError::NotADirectory)), "{result:?}");
}

#[test]
fn exclusively_opened_files_are_locked() {
    let env = Env::new();
    let exclusive = fs::OpenOptions::new()
        .write(true)
        .share_mode(0)
        .open(env.in_root("file.txt"))
        .unwrap();
    let path = scope(&env, "file.txt");
    assert_eq!(stat(&path).unwrap().size, Some(6));
    assert!(matches!(read_range(&path, 0, 1), Err(FsError::Locked)));
    drop(exclusive);
    assert_eq!(read_range(&path, 0, 1).unwrap().bytes, b"I");
}

#[test]
fn hashes_match_the_reference() {
    let env = Env::new();
    fs::write(env.in_root("empty"), b"").unwrap();
    fs::write(env.in_root("abc"), b"abc").unwrap();
    // Published BLAKE3 test vectors.
    assert_eq!(
        hash_file(&scope(&env, "empty")).unwrap().to_hex().as_str(),
        "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262"
    );
    assert_eq!(
        hash_file(&scope(&env, "abc")).unwrap().to_hex().as_str(),
        "6437b3ac38465133ffb63b75273a8db548c558465d79db03fd359c6cd5bd9d85"
    );
    let large: Vec<u8> = (0..200_000u32).flat_map(u32::to_le_bytes).collect();
    fs::write(env.in_root("large"), &large).unwrap();
    assert_eq!(
        hash_file(&scope(&env, "large")).unwrap(),
        blake3::hash(&large)
    );
}

#[test]
fn dangerous_files_are_not_opened() {
    let env = Env::new();
    for name in ["run.exe", "run.BAT", "run.lnk", "script.ps1"] {
        fs::write(env.in_root(name), "").unwrap();
        let result = open_with_default_app(&scope(&env, name));
        assert!(
            matches!(result, Err(FsError::NotAllowed)),
            "{name}: {result:?}"
        );
    }
}

#[test]
fn moved_files_are_not_opened_under_their_old_name() {
    let env = Env::new();
    let path = scope(&env, "file.txt");
    fs::rename(env.in_root("file.txt"), env.in_root("renamed.txt")).unwrap();
    fs::write(env.in_root("file.txt"), "ANOTHER FILE").unwrap();
    let result = open_with_default_app(&path);
    assert!(matches!(result, Err(FsError::NotFound)), "{result:?}");
}
