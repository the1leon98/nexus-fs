//! Security cases of TESTING.md 4 on a real disk with real junctions and symlinks.

#![allow(clippy::unwrap_used)]

mod common;

use std::fs;
use std::os::windows::fs::{symlink_dir, symlink_file};
use std::path::Path;

use common::{Env, junction, normalized};
use nexus_filesystem::{
    FsError, Links, PathError, RootHandle, canonical_dir, read_range, volume_for_path,
};

#[track_caller]
fn assert_outside<T: std::fmt::Debug>(result: Result<T, FsError>) {
    assert!(
        matches!(result, Err(FsError::Path(PathError::OutsideRoot))),
        "{result:?}"
    );
}

#[track_caller]
fn assert_link_denied<T: std::fmt::Debug>(result: Result<T, FsError>) {
    assert!(
        matches!(result, Err(FsError::ReparsePointDenied)),
        "{result:?}"
    );
}

/// Symlinks need the developer mode of Windows or administrator rights.
fn symlinks_available(env: &Env) -> bool {
    let available = symlink_file("file.txt", env.in_root("probe")).is_ok();
    if !available {
        eprintln!("not checked: this system does not allow the creation of symlinks");
    }
    available
}

#[test]
fn sec_01_relative_traversal() {
    let env = Env::new();
    for links in [Links::Deny, Links::FollowInto(&[&env.other])] {
        assert_outside(env.read(r"..\..\Windows\win.ini", links));
        assert_outside(env.read(r"..\outside\file.txt", links));
        assert_outside(env.read(r"sub\..\..\outside\file.txt", links));
        // Even another allowed root is not reachable through `..`.
        assert_outside(env.read(r"..\other\file.txt", links));
    }
}

#[test]
fn sec_02_absolute_path() {
    let env = Env::new();
    for path in [
        r"C:\Windows\win.ini",
        r"\Windows\win.ini",
        r"\\?\C:\Windows\win.ini",
    ] {
        let result = env.read(path, Links::Deny);
        assert!(
            matches!(result, Err(FsError::Path(PathError::Invalid { .. }))),
            "{path}: {result:?}"
        );
    }
}

#[test]
fn sec_03_junction_is_denied_without_following() {
    let env = Env::new();
    junction(&env.in_root("windows"), Path::new(r"C:\Windows"));
    assert_link_denied(env.read(r"windows\win.ini", Links::Deny));
    assert_link_denied(env.root.scope("windows", Links::Deny));
    // Wherever it points to.
    junction(&env.in_root("inner"), &env.in_root("sub"));
    assert_link_denied(env.read(r"inner\file.txt", Links::Deny));
}

#[test]
fn sec_04_followed_junction_must_not_leave_the_roots() {
    let env = Env::new();
    junction(&env.in_root("windows"), Path::new(r"C:\Windows"));
    junction(&env.in_root("outside"), &env.base.join("outside"));
    // `other` contains a junction that leads outside.
    junction(
        &env.base.join("other").join("out"),
        &env.base.join("outside"),
    );
    junction(&env.in_root("other"), &env.base.join("other"));
    let follow = Links::FollowInto(&[&env.other]);
    assert_outside(env.read(r"windows\win.ini", follow));
    assert_outside(env.read(r"outside\file.txt", follow));
    assert_outside(env.root.scope("outside", follow));
    assert_outside(env.read(r"other\out\file.txt", follow));
}

#[test]
fn sec_05_junction_into_another_allowed_root() {
    let env = Env::new();
    junction(&env.in_root("other"), &env.base.join("other"));
    junction(&env.in_root("inner"), &env.in_root("sub"));
    let follow = Links::FollowInto(&[&env.other]);
    assert_eq!(env.read(r"other\sub\file.txt", follow).unwrap(), "OTHER");
    assert_eq!(env.read(r"inner\file.txt", follow).unwrap(), "INSIDE");
    let path = env.root.scope(r"other\sub\file.txt", follow).unwrap();
    assert_eq!(
        *path.path(),
        normalized(&env.base.join(r"other\sub\file.txt"))
    );
    // Only if the caller may use that root.
    assert_outside(env.read(r"other\sub\file.txt", Links::FollowInto(&[])));
    assert_link_denied(env.read(r"other\sub\file.txt", Links::Deny));
}

#[test]
fn similar_names_are_not_inside_the_root() {
    let env = Env::new();
    let neighbour = env.base.join("root-2");
    fs::create_dir(&neighbour).unwrap();
    fs::write(neighbour.join("file.txt"), "NEIGHBOUR").unwrap();
    junction(&env.in_root("link"), &neighbour);
    assert_outside(env.read(r"link\file.txt", Links::FollowInto(&[])));
}

#[test]
fn sec_06_writing_mode_denies_every_link() {
    // Writing operations follow in sprint 5 and resolve with `Links::Deny`.
    let env = Env::new();
    junction(&env.in_root("junction"), &env.in_root("sub"));
    assert_link_denied(env.root.scope(r"junction\file.txt", Links::Deny));
    if symlinks_available(&env) {
        symlink_dir("sub", env.in_root("symlink")).unwrap();
        assert_link_denied(env.root.scope(r"symlink\file.txt", Links::Deny));
        assert_link_denied(env.root.scope("probe", Links::Deny));
    }
}

#[test]
fn sec_07_symlinks_are_treated_like_junctions() {
    let env = Env::new();
    if !symlinks_available(&env) {
        return;
    }
    symlink_file(
        env.base.join(r"outside\file.txt"),
        env.in_root("file_absolute"),
    )
    .unwrap();
    symlink_file(r"..\outside\file.txt", env.in_root("file_relative")).unwrap();
    symlink_dir(env.base.join("outside"), env.in_root("dir_absolute")).unwrap();
    symlink_dir(r"..\outside", env.in_root("dir_relative")).unwrap();
    symlink_dir(r"..\..\other", env.in_root(r"sub\other")).unwrap();
    let follow = Links::FollowInto(&[&env.other]);
    for path in [
        "file_absolute",
        "file_relative",
        r"dir_absolute\file.txt",
        r"dir_relative\file.txt",
    ] {
        assert_link_denied(env.read(path, Links::Deny));
        assert_outside(env.read(path, follow));
    }
    assert_eq!(env.read("probe", follow).unwrap(), "INSIDE");
    assert_eq!(env.read(r"sub\other\file.txt", follow).unwrap(), "OTHER");
}

#[test]
fn symlinks_to_network_paths_are_outside() {
    let env = Env::new();
    if !symlinks_available(&env) {
        return;
    }
    // The address is reserved for documentation. The test is fast only if nothing is contacted.
    symlink_dir(r"\\192.0.2.1\share", env.in_root("network")).unwrap();
    let start = std::time::Instant::now();
    assert_outside(env.read(r"network\file.txt", Links::FollowInto(&[])));
    assert!(start.elapsed().as_millis() < 500, "{:?}", start.elapsed());
}

#[test]
fn link_loops_end() {
    let env = Env::new();
    junction(&env.in_root("a"), &env.in_root("b"));
    junction(&env.in_root("b"), &env.in_root("a"));
    let result = env.read(r"a\file.txt", Links::FollowInto(&[]));
    assert!(matches!(result, Err(FsError::LinkLoop)), "{result:?}");
}

#[test]
fn sec_12_long_paths() {
    let env = Env::new();
    let relative = ["a".repeat(100).as_str(); 4].join("\\");
    let folder = env.root.path().to_win32_long() + "\\" + &relative;
    fs::create_dir_all(&folder).unwrap();
    fs::write(format!(r"{folder}\long.txt"), "LONG").unwrap();
    assert!(folder.len() > 260);
    assert_eq!(
        env.read(&format!(r"{relative}\long.txt"), Links::Deny)
            .unwrap(),
        "LONG"
    );
}

#[test]
fn sec_13_nfc_and_nfd_are_different_files() {
    let env = Env::new();
    fs::write(env.in_root("caf\u{e9}.txt"), "NFC").unwrap();
    fs::write(env.in_root("cafe\u{301}.txt"), "NFD").unwrap();
    assert_eq!(env.read("caf\u{e9}.txt", Links::Deny).unwrap(), "NFC");
    assert_eq!(env.read("cafe\u{301}.txt", Links::Deny).unwrap(), "NFD");
}

#[test]
fn names_with_a_trailing_dot_are_not_confused() {
    let env = Env::new();
    let root = env.root.path().to_win32_long();
    fs::write(format!(r"{root}\twin"), "WITHOUT").unwrap();
    fs::write(format!(r"{root}\twin."), "WITH").unwrap();
    assert_eq!(env.read("twin", Links::Deny).unwrap(), "WITHOUT");
    assert_eq!(env.read("twin.", Links::Deny).unwrap(), "WITH");
}

#[test]
fn roots_must_not_lead_through_links() {
    let env = Env::new();
    let link = env.base.join("link");
    junction(&link, &env.base.join("root"));
    assert_link_denied(RootHandle::open(&normalized(&link)));
    assert_link_denied(RootHandle::open(&normalized(&link.join("sub"))));
    // Adding a root resolves the links first.
    let resolved = canonical_dir(&normalized(&link.join("sub"))).unwrap();
    assert_eq!(resolved, normalized(&env.in_root("sub")));
    RootHandle::open(&resolved).unwrap();
    assert!(volume_for_path(&resolved).is_ok());

    let file = RootHandle::open(&normalized(&env.in_root("file.txt")));
    assert!(matches!(file, Err(FsError::NotADirectory)), "{file:?}");
    let missing = RootHandle::open(&normalized(&env.in_root("missing")));
    assert!(matches!(missing, Err(FsError::NotFound)), "{missing:?}");
}

#[test]
fn a_whole_drive_can_be_a_root() {
    let env = Env::new();
    let drive = normalized(Path::new(&env.root.path().as_str()[..3]));
    let root = RootHandle::open(&drive).unwrap();
    let relative = &env.root.path().as_str()[3..];
    let path = root
        .scope(&format!(r"{relative}\file.txt"), Links::Deny)
        .unwrap();
    assert_eq!(read_range(&path, 0, 100).unwrap().bytes, b"INSIDE");
    assert_eq!(*root.scope("", Links::Deny).unwrap().path(), drive);
}

#[test]
fn open_handles_do_not_disturb_the_user() {
    let env = Env::new();
    let folder = env.root.scope("sub", Links::Deny).unwrap();
    fs::rename(env.in_root("sub"), env.in_root("renamed")).unwrap();
    drop(folder);
    let file = env.root.scope("file.txt", Links::Deny).unwrap();
    fs::write(env.in_root("file.txt"), "CHANGED").unwrap();
    fs::remove_file(env.in_root("file.txt")).unwrap();
    drop(file);
}
