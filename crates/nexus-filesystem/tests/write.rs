//! Writing operations on a real disk (S5-03, SECURITY.md 5, TESTING.md SEC-06/14/15).

#![allow(clippy::unwrap_used)]

mod common;

use std::fs;
use std::time::Duration;

use common::{Env, junction, normalized};
use nexus_filesystem::{
    FsError, Links, RootHandle, cleanup_temp, copy, create_dir, move_entry, read_range, recycle,
    rename, stat, write_atomic,
};

#[track_caller]
fn assert_link_denied<T: std::fmt::Debug>(result: Result<T, FsError>) {
    assert!(
        matches!(result, Err(FsError::ReparsePointDenied)),
        "{result:?}"
    );
}

fn content(path: &nexus_filesystem::ScopedPath) -> String {
    String::from_utf8(read_range(path, 0, 1000).unwrap().bytes).unwrap()
}

#[test]
fn atomic_write_creates_and_replaces() {
    let env = Env::new();
    let dir = env.root.scope("", Links::Deny).unwrap();

    let created = write_atomic(&dir, "new.txt", b"ONE").unwrap();
    assert!(!created.replaced);
    assert_eq!(fs::read_to_string(env.in_root("new.txt")).unwrap(), "ONE");

    let replaced = write_atomic(&dir, "new.txt", b"TWO").unwrap();
    assert!(replaced.replaced);
    assert_eq!(fs::read_to_string(env.in_root("new.txt")).unwrap(), "TWO");
    assert_eq!(replaced.hash, nexus_filesystem::hash_bytes(b"TWO"));
    // No temp file is left behind.
    let names: Vec<_> = fs::read_dir(env.in_root(""))
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        names.iter().all(|name| !name.contains(".nexus-tmp-")),
        "{names:?}"
    );
}

#[test]
fn existing_links_and_folders_are_not_overwritten() {
    let env = Env::new();
    let dir = env.root.scope("", Links::Deny).unwrap();
    junction(&env.in_root("link"), &env.in_root("sub"));
    assert_link_denied(write_atomic(&dir, "link", b"X"));
    assert!(matches!(
        write_atomic(&dir, "sub", b"X"),
        Err(FsError::NotAFile)
    ));
    assert_eq!(
        fs::read_to_string(env.in_root(r"sub\file.txt")).unwrap(),
        "INSIDE"
    );
}

#[test]
fn sec_06_writing_through_a_junction_is_denied() {
    let env = Env::new();
    junction(&env.in_root("junction"), &env.base.join("outside"));
    let root_dir = env.root.scope("", Links::Deny).unwrap();
    let link = env.root.child(&root_dir, "junction").unwrap();
    let outside_before = fs::read_dir(env.base.join("outside")).unwrap().count();

    assert_link_denied(write_atomic(&link, "file.txt", b"X"));
    assert_link_denied(create_dir(&link, "new-folder"));
    assert_link_denied(rename(&root_dir, &link, "renamed"));
    assert_link_denied(move_entry(
        &root_dir,
        &link,
        &env.other.scope("", Links::Deny).unwrap(),
        "moved",
    ));
    assert_eq!(
        fs::read_dir(env.base.join("outside")).unwrap().count(),
        outside_before
    );
    assert_eq!(
        fs::read_to_string(env.base.join(r"outside\file.txt")).unwrap(),
        "OUTSIDE"
    );
}

#[test]
fn sec_14_writing_breaks_a_hardlink_instead_of_changing_the_other_name() {
    let env = Env::new();
    let outside = env.base.join("outside").join("linked.txt");
    fs::hard_link(env.in_root("file.txt"), &outside).unwrap();
    let outside_root = RootHandle::open(&normalized(&env.base.join("outside"))).unwrap();
    let outside_path = outside_root.scope("linked.txt", Links::Deny).unwrap();
    assert_eq!(
        stat(&outside_path).unwrap().link_count,
        2,
        "the test needs a real hard link"
    );

    let dir = env.root.scope("", Links::Deny).unwrap();
    let outcome = write_atomic(&dir, "file.txt", b"CHANGED").unwrap();
    assert!(outcome.replaced);

    assert_eq!(
        fs::read_to_string(env.in_root("file.txt")).unwrap(),
        "CHANGED"
    );
    assert_eq!(fs::read_to_string(&outside).unwrap(), "INSIDE");
    assert_eq!(stat(&outside_path).unwrap().link_count, 1);
}

#[test]
fn sec_15_a_swapped_folder_targets_the_checked_handle() {
    let env = Env::new();
    let dir = env.root.scope("sub", Links::Deny).unwrap();
    let parked = env.in_root("parked");
    fs::rename(env.in_root("sub"), &parked).unwrap();
    junction(&env.in_root("sub"), &env.base.join("outside"));

    write_atomic(&dir, "written.txt", b"INSIDE-HANDLE").unwrap();
    assert_eq!(
        fs::read_to_string(parked.join("written.txt")).unwrap(),
        "INSIDE-HANDLE"
    );
    assert!(!env.base.join(r"outside\written.txt").exists());
    assert_eq!(
        fs::read_to_string(env.base.join(r"outside\file.txt")).unwrap(),
        "OUTSIDE"
    );
}

#[test]
fn rename_move_and_copy_stay_in_the_checked_folders() {
    let env = Env::new();
    let root_dir = env.root.scope("", Links::Deny).unwrap();
    let other_dir = env.other.scope("", Links::Deny).unwrap();
    let source = env.root.scope("file.txt", Links::Deny).unwrap();

    let renamed = rename(&root_dir, &source, "renamed.txt").unwrap();
    assert_eq!(
        renamed.path().as_str(),
        env.in_root("renamed.txt").to_str().unwrap()
    );
    assert!(!env.in_root("file.txt").exists());

    let moved = move_entry(&root_dir, &renamed, &other_dir, "moved.txt").unwrap();
    assert_eq!(
        fs::read_to_string(env.base.join(r"other\moved.txt")).unwrap(),
        "INSIDE"
    );
    assert_eq!(
        moved.path().as_str(),
        env.base.join(r"other\moved.txt").to_str().unwrap()
    );

    let copied = copy(&env.root, &moved, &root_dir, "copy.txt", 1000).unwrap();
    assert_eq!(content(&copied), "INSIDE");
    assert_eq!(
        fs::read_to_string(env.in_root("copy.txt")).unwrap(),
        "INSIDE"
    );
}

#[test]
fn copy_of_a_folder_is_recursive_and_limited() {
    let env = Env::new();
    let root_dir = env.root.scope("", Links::Deny).unwrap();
    let source = env.root.scope("sub", Links::Deny).unwrap();
    copy(&env.root, &source, &root_dir, "sub-copy", 1000).unwrap();
    assert!(fs::metadata(env.in_root("sub-copy")).unwrap().is_dir());
    assert_eq!(
        fs::read_to_string(env.in_root(r"sub-copy\file.txt")).unwrap(),
        "INSIDE"
    );

    let error = copy(&env.root, &source, &root_dir, "too-big", 1).unwrap_err();
    assert!(matches!(error, FsError::TooLarge), "{error:?}");
}

#[test]
fn an_existing_name_is_never_replaced_by_rename_or_move() {
    let env = Env::new();
    let root_dir = env.root.scope("", Links::Deny).unwrap();
    let source = env.root.scope("file.txt", Links::Deny).unwrap();
    let error = rename(&root_dir, &source, "sub").unwrap_err();
    assert!(matches!(error, FsError::AlreadyExists), "{error:?}");
    let error = copy(&env.root, &source, &root_dir, "sub", 1000).unwrap_err();
    assert!(matches!(error, FsError::AlreadyExists), "{error:?}");
}

#[test]
fn cleanup_removes_only_own_temp_files() {
    let env = Env::new();
    let dir = env.root.scope("", Links::Deny).unwrap();
    fs::write(env.in_root("data.txt.nexus-tmp-1-2"), "TEMP").unwrap();
    fs::write(env.in_root("keep.txt"), "KEEP").unwrap();
    let removed = cleanup_temp(&dir, Duration::ZERO).unwrap();
    assert_eq!(removed, 1);
    assert!(!env.in_root("data.txt.nexus-tmp-1-2").exists());
    assert!(env.in_root("keep.txt").exists());
}

#[test]
fn recycle_moves_a_test_file_out_of_the_folder() {
    let env = Env::new();
    fs::write(env.in_root("recycle-me.txt"), "RECYCLE").unwrap();
    let path = env.root.scope("recycle-me.txt", Links::Deny).unwrap();
    match recycle(&path) {
        Ok(()) => assert!(
            !env.in_root("recycle-me.txt").exists(),
            "a recycled file must be gone from its folder"
        ),
        // A volume without a recycle bin must refuse the delete and keep the file (D-142).
        Err(FsError::NoRecycleBin) => {
            assert!(env.in_root("recycle-me.txt").exists());
            eprintln!("not checked: this volume has no recycle bin");
        }
        Err(error) => panic!("unexpected recycle error: {error:?}"),
    }
}

#[test]
fn junctions_cannot_be_recycled() {
    let env = Env::new();
    junction(&env.in_root("link"), &env.base.join("outside"));
    let root_dir = env.root.scope("", Links::Deny).unwrap();
    let link = env.root.child(&root_dir, "link").unwrap();
    assert_link_denied(recycle(&link));
    assert!(env.base.join(r"outside\file.txt").exists());
}
