//! Named security cases of TESTING.md 4 that can be decided without touching the disk.

#![allow(clippy::unwrap_used)]

use nexus_filesystem::{InvalidPath, NormalizedPath, PathError, PathKey, validate_new_name};

fn parse(input: &str) -> Result<String, PathError> {
    NormalizedPath::parse(input).map(|path| path.to_string())
}

fn join(relative: &str) -> Result<String, PathError> {
    let root = NormalizedPath::parse(r"D:\Projects").unwrap();
    NormalizedPath::join_relative(&root, relative).map(|path| path.to_string())
}

#[track_caller]
fn assert_invalid(input: &str, reason: InvalidPath) {
    assert_eq!(parse(input), Err(reason.into()), "{input:?}");
}

#[test]
fn normalizes_separators_dots_and_drive_letter() {
    for (input, expected) in [
        (r"C:\", r"C:\"),
        ("c:/", r"C:\"),
        (r"c:\Users/Public\\Documents\", r"C:\Users\Public\Documents"),
        (r"C:\a\.\b\..\c", r"C:\a\c"),
        (r"C:\a\..", r"C:\"),
        (r"C:\.git\..config", r"C:\.git\..config"),
        (r"C:\PROGRA~1", r"C:\PROGRA~1"),
        (r"C:\Grüße 😀\ß.txt", r"C:\Grüße 😀\ß.txt"),
    ] {
        assert_eq!(parse(input).as_deref(), Ok(expected), "{input:?}");
    }
}

#[test]
fn rejects_everything_but_absolute_drive_paths() {
    assert_invalid("", InvalidPath::Empty);
    for input in [
        "file.txt",
        r"..\file",
        r"\Windows",
        "C:",
        "C:file.txt",
        r"1:\x",
        r"ä:\x",
    ] {
        assert_invalid(input, InvalidPath::NotAbsolute);
    }
    for input in [
        r"\\server\share\x",
        "//server/share",
        r"\\",
        r"\\localhost\C$\Windows",
    ] {
        assert_invalid(input, InvalidPath::NetworkPath);
    }
    for input in [r"C:\..", r"C:\a\..\..\Windows"] {
        assert_invalid(input, InvalidPath::AboveDriveRoot);
    }
}

#[test]
fn sec_01_relative_traversal_is_outside_the_root() {
    for relative in [
        r"..\..\Windows\win.ini",
        "../../Windows/win.ini",
        "..",
        r"a\..\..",
        // Leaving the root is rejected even if the path comes back.
        r"..\Projects\file.txt",
    ] {
        assert_eq!(join(relative), Err(PathError::OutsideRoot), "{relative:?}");
    }
}

#[test]
fn join_relative_accepts_paths_inside_the_root() {
    for (relative, expected) in [
        ("", r"D:\Projects"),
        (".", r"D:\Projects"),
        (r"a\..", r"D:\Projects"),
        ("src/main.rs", r"D:\Projects\src\main.rs"),
        (r"a\b\..\c\", r"D:\Projects\a\c"),
    ] {
        assert_eq!(join(relative).as_deref(), Ok(expected), "{relative:?}");
    }
    let drive = NormalizedPath::parse(r"E:\").unwrap();
    let joined = NormalizedPath::join_relative(&drive, "a").unwrap();
    assert_eq!(joined.as_str(), r"E:\a");
}

#[test]
fn join_relative_rejects_absolute_and_special_paths() {
    for (relative, reason) in [
        (r"\Windows", InvalidPath::NotRelative),
        (r"C:\Windows", InvalidPath::NotRelative),
        ("C:file", InvalidPath::NotRelative),
        (r"\\server\share", InvalidPath::NetworkPath),
        (r"\\?\C:\Windows", InvalidPath::DevicePath),
        ("file.txt:stream", InvalidPath::AlternateDataStream),
        ("nul", InvalidPath::ReservedName),
    ] {
        assert_eq!(join(relative), Err(reason.into()), "{relative:?}");
    }
}

#[test]
fn sec_08_alternate_data_streams_are_rejected() {
    for input in [
        r"C:\datei.txt:stream",
        r"C:\datei.txt::$DATA",
        r"C:\folder:x\file",
        r"C:\C:\file",
    ] {
        assert_invalid(input, InvalidPath::AlternateDataStream);
    }
    assert_eq!(
        validate_new_name("datei.txt:stream"),
        Err(InvalidPath::AlternateDataStream.into())
    );
}

#[test]
fn sec_09_reserved_names_are_rejected() {
    let mut names: Vec<String> = [
        "CON",
        "PRN",
        "AUX",
        "NUL",
        "nul.txt",
        "Con.tar.gz",
        "aux .txt",
        "NUL.",
    ]
    .map(String::from)
    .to_vec();
    for number in "123456789¹²³".chars() {
        names.push(format!("COM{number}"));
        names.push(format!("lpt{number}.log"));
    }
    for name in &names {
        assert_invalid(&format!(r"C:\{name}"), InvalidPath::ReservedName);
        assert_invalid(&format!(r"C:\{name}\file"), InvalidPath::ReservedName);
        // Also if a later `..` would remove the component again.
        assert_invalid(&format!(r"C:\{name}\..\file"), InvalidPath::ReservedName);
        assert_eq!(
            validate_new_name(name),
            Err(InvalidPath::ReservedName.into()),
            "{name}"
        );
    }
    for name in [
        "CONSOLE", "COM", "COM0", "COM10", "LPT", "nul_", "x.nul", "ÄUX", "COM⁴",
    ] {
        assert_eq!(validate_new_name(name), Ok(()), "{name}");
    }
}

#[test]
fn sec_10_trailing_dot_or_space_is_rejected_only_for_new_names() {
    for name in ["file.", "file ", "file.txt. ."] {
        assert_eq!(
            validate_new_name(name),
            Err(InvalidPath::TrailingDotOrSpace.into()),
            "{name:?}"
        );
        // Existing files with such names stay readable, and the name is not altered.
        let path = format!(r"C:\{name}");
        assert_eq!(parse(&path), Ok(path.clone()));
    }
}

#[test]
fn sec_11_device_paths_are_rejected() {
    for input in [
        r"\\.\PhysicalDrive0",
        r"\\?\GLOBALROOT\Device\HarddiskVolume1\x",
        r"\\?\Volume{00000000-0000-0000-0000-000000000001}\x",
        r"\\?\C:\Windows",
        r"\\?\UNC\server\share",
        r"\??\C:\Windows",
        "//./PhysicalDrive0",
        "//?/C:/Windows",
        r"\\?",
    ] {
        assert_invalid(input, InvalidPath::DevicePath);
    }
}

#[test]
fn forbidden_characters_are_rejected() {
    for c in (0..0x20)
        .filter_map(char::from_u32)
        .chain("<>\"|?*".chars())
    {
        assert_invalid(&format!("C:\\a{c}b"), InvalidPath::ForbiddenCharacter);
        assert_eq!(
            validate_new_name(&format!("a{c}b")),
            Err(InvalidPath::ForbiddenCharacter.into())
        );
    }
}

#[test]
fn names_of_only_dots_and_spaces_are_rejected() {
    for name in ["...", " ", ".. ", ". .", ". "] {
        assert_invalid(&format!(r"C:\a\{name}\b"), InvalidPath::OnlyDotsAndSpaces);
        assert_eq!(
            join(name),
            Err(InvalidPath::OnlyDotsAndSpaces.into()),
            "{name:?}"
        );
    }
}

#[test]
fn new_names_must_be_a_single_component() {
    assert_eq!(validate_new_name(""), Err(InvalidPath::Empty.into()));
    for name in [r"a\b", "a/b", r"..\a"] {
        assert_eq!(
            validate_new_name(name),
            Err(InvalidPath::Separator.into()),
            "{name:?}"
        );
    }
    for name in [".", ".."] {
        assert_eq!(
            validate_new_name(name),
            Err(InvalidPath::OnlyDotsAndSpaces.into()),
            "{name:?}"
        );
    }
    for name in ["file.txt", ".gitignore", "Grüße 😀", " leading"] {
        assert_eq!(validate_new_name(name), Ok(()), "{name:?}");
    }
}

#[test]
fn sec_12_long_paths_are_accepted() {
    let input = format!(r"C:\{}file.txt", r"folder-äöü\".repeat(60));
    assert!(input.chars().count() > 260);
    let path = NormalizedPath::parse(&input).unwrap();
    assert_eq!(path.as_str(), input);
    assert_eq!(path.to_win32_long(), format!(r"\\?\{input}"));
}

#[test]
fn sec_13_nfc_and_nfd_have_different_keys() {
    let nfc = NormalizedPath::parse("C:\\caf\u{e9}.txt").unwrap();
    let nfd = NormalizedPath::parse("C:\\cafe\u{301}.txt").unwrap();
    assert_ne!(PathKey::from(&nfc), PathKey::from(&nfd));
}

#[test]
fn keys_ignore_case_like_windows_does() {
    let key = |text: &str| PathKey::from(&NormalizedPath::parse(text).unwrap());
    assert_eq!(key(r"c:\users\ÄRGER.TXT"), key(r"C:\Users\ärger.txt"));
    assert_eq!(key(r"C:\a").as_str(), r"C:\A");
    // Unlike Rust's `to_uppercase`, Windows does not turn ß into SS or merge the Turkish i.
    assert_ne!(key(r"C:\straße"), key(r"C:\STRASSE"));
    assert_ne!(key("C:\\ı"), key(r"C:\I"));
}
