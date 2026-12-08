//! Volume detection on the real machine. The temp folder must be on NTFS (TESTING.md 1).

#![allow(clippy::unwrap_used)]

use nexus_filesystem::{FsType, NormalizedPath, list_volumes, volume_for_path};

fn temp_path(suffix: &str) -> NormalizedPath {
    let temp = std::env::temp_dir();
    NormalizedPath::parse(&format!("{}\\{suffix}", temp.to_str().unwrap())).unwrap()
}

#[test]
fn volumes_contain_the_temp_folder() {
    let temp = temp_path("");
    let volume = volume_for_path(&temp).unwrap();
    assert_eq!(volume.fs_type, FsType::Ntfs);
    assert!(volume.supports_file_ids);
    assert!(volume.volume_id.starts_with(r"\\?\Volume{"), "{volume:?}");
    assert!(volume.volume_id.ends_with(r"}\"), "{volume:?}");
    assert!(volume.total_bytes > 0 && volume.free_bytes <= volume.total_bytes);
    let drive = &temp.as_str()[..3];
    assert!(volume.mount_points.iter().any(|point| point == drive));

    let listed = list_volumes().unwrap();
    let same = listed
        .iter()
        .find(|v| v.volume_id == volume.volume_id)
        .unwrap();
    // Free space may change between the two calls.
    assert_eq!(same.serial, volume.serial);
    assert_eq!(same.label, volume.label);
    assert_eq!(same.mount_points, volume.mount_points);
}

#[test]
fn volumes_are_unique_and_reachable_by_their_drive_letter() {
    let volumes = list_volumes().unwrap();
    for (index, volume) in volumes.iter().enumerate() {
        assert!(
            volumes[..index]
                .iter()
                .all(|v| v.volume_id != volume.volume_id)
        );
        for point in &volume.mount_points {
            let path = NormalizedPath::parse(point).unwrap();
            assert_eq!(volume_for_path(&path).unwrap().volume_id, volume.volume_id);
        }
    }
}

#[test]
fn volumes_are_found_for_missing_and_long_paths() {
    let expected = volume_for_path(&temp_path("")).unwrap().volume_id;
    for suffix in ["does-not-exist\\file.txt".to_owned(), "folder\\".repeat(60)] {
        let path = temp_path(&suffix);
        assert_eq!(
            volume_for_path(&path).unwrap().volume_id,
            expected,
            "{path}"
        );
    }
}

#[test]
fn volumes_of_unused_drive_letters_are_an_error() {
    let used: Vec<String> = list_volumes()
        .unwrap()
        .into_iter()
        .flat_map(|volume| volume.mount_points)
        .collect();
    let unused = ('A'..='Z')
        .rev()
        .map(|letter| format!("{letter}:\\"))
        .find(|drive| !used.contains(drive) && !std::path::Path::new(drive).exists())
        .unwrap();
    let error = volume_for_path(&NormalizedPath::parse(&unused).unwrap()).unwrap_err();
    // A plain Win32 code, not a negative HRESULT.
    assert!(
        error.raw_os_error().is_some_and(|code| code > 0),
        "{error:?}"
    );
}
