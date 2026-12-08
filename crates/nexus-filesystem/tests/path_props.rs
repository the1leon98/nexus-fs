//! Property tests and an exhaustive comparison with `CompareStringOrdinal`.

#![allow(unsafe_code, clippy::unwrap_used)]

use std::cmp::Ordering;

use nexus_filesystem::{NormalizedPath, PathError, PathKey};
use proptest::prelude::*;
use windows::Win32::Globalization::{
    CSTR_EQUAL, CSTR_GREATER_THAN, CSTR_LESS_THAN, CompareStringOrdinal,
};

fn windows_compare(a: &str, b: &str) -> Ordering {
    let a: Vec<u16> = a.encode_utf16().collect();
    let b: Vec<u16> = b.encode_utf16().collect();
    // SAFETY: Both slices are valid for the duration of the call; the wrapper passes their length.
    let result = unsafe { CompareStringOrdinal(&a, &b, true) };
    match result {
        CSTR_LESS_THAN => Ordering::Less,
        CSTR_EQUAL => Ordering::Equal,
        CSTR_GREATER_THAN => Ordering::Greater,
        other => panic!("CompareStringOrdinal failed: {other:?}"),
    }
}

/// Every character of the basic multilingual plane, not just a random sample.
#[test]
fn key_matches_windows_for_every_bmp_character() {
    let mut all: Vec<String> = (1..=0xFFFF)
        .filter_map(char::from_u32)
        .map(String::from)
        .collect();
    assert_eq!(all.len(), 0xFFFF - 0x800);
    // Same key => equal for Windows: every character is equal to its own key.
    for text in &all {
        let key = PathKey::of(text);
        assert!(windows_compare(text, key.as_str()).is_eq(), "{text:?}");
    }
    // Equal for Windows => same key: after sorting by the Windows order, equal characters are
    // neighbours.
    all.sort_by(|a, b| windows_compare(a, b));
    for pair in all.windows(2) {
        assert_eq!(
            PathKey::of(&pair[0]) == PathKey::of(&pair[1]),
            windows_compare(&pair[0], &pair[1]).is_eq(),
            "{:?} / {:?}",
            pair[0],
            pair[1]
        );
    }
}

/// Characters whose case rules differ between Windows, Rust and languages.
fn tricky_char() -> impl Strategy<Value = char> {
    prop_oneof![
        4 => prop::sample::select(vec![
            'a', 'A', 'b', 'B', 'i', 'I', 'ı', 'İ', 'ß', 'ẞ', 's', 'S', 'ſ', 'ä', 'Ä', 'é', 'É',
            '\u{301}', 'e', 'E', 'σ', 'ς', 'Σ', 'ǆ', 'ǅ', 'Ǆ', 'K', 'k', 'ÿ', 'Ÿ', 'µ', 'μ',
            '𐐨', '𐐀', '😀', '\\', '.',
        ]),
        1 => any::<char>().prop_filter("NUL", |c| *c != '\0'),
    ]
}

fn tricky_text() -> impl Strategy<Value = String> {
    prop::collection::vec(tricky_char(), 1..6).prop_map(String::from_iter)
}

/// A text and a variant that differs only in case, according to Rust.
fn text_and_variant() -> impl Strategy<Value = (String, String)> {
    tricky_text().prop_flat_map(|text| {
        let variants = vec![text.clone(), text.to_uppercase(), text.to_lowercase()];
        (Just(text), prop::sample::select(variants))
    })
}

fn path_like() -> impl Strategy<Value = String> {
    let part = prop_oneof![
        Just(".".to_owned()),
        Just("..".to_owned()),
        Just(String::new()),
        "[a-zA-Z0-9äß ._~-]{1,12}",
        any::<String>(),
    ];
    let separator = prop::sample::select(vec!["\\", "/", "\\\\"]);
    ("[a-zA-Z]", prop::collection::vec((separator, part), 1..8)).prop_map(|(drive, parts)| {
        parts
            .into_iter()
            .fold(format!("{drive}:"), |path, (separator, part)| {
                path + separator + &part
            })
    })
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, failure_persistence: None, ..ProptestConfig::default() })]

    #[test]
    fn key_equality_matches_windows(a in tricky_text(), b in tricky_text()) {
        prop_assert_eq!(PathKey::of(&a) == PathKey::of(&b), windows_compare(&a, &b).is_eq());
    }

    #[test]
    fn key_equality_matches_windows_for_case_variants((a, b) in text_and_variant()) {
        prop_assert_eq!(PathKey::of(&a) == PathKey::of(&b), windows_compare(&a, &b).is_eq());
    }

    #[test]
    fn parsing_is_idempotent(input in path_like()) {
        if let Ok(path) = NormalizedPath::parse(&input) {
            prop_assert_eq!(NormalizedPath::parse(&path.to_string()), Ok(path));
        }
    }

    #[test]
    fn parsed_paths_are_canonical(input in path_like()) {
        if let Ok(path) = NormalizedPath::parse(&input) {
            let (drive, rest) = path.as_str().split_at(3);
            prop_assert!(drive.as_bytes()[0].is_ascii_uppercase() && drive.ends_with(":\\"));
            prop_assert!(!rest.contains([':', '/']));
            prop_assert!(rest.is_empty() || rest.split('\\').all(|c| !matches!(c, "" | "." | "..")));
        }
    }

    #[test]
    fn arbitrary_input_never_panics(input in any::<String>()) {
        let root = NormalizedPath::parse("C:\\").unwrap();
        let _ = NormalizedPath::parse(&input);
        let _ = NormalizedPath::join_relative(&root, &input);
        let _ = nexus_filesystem::validate_new_name(&input);
    }

    #[test]
    fn joined_paths_stay_inside_the_root(input in path_like()) {
        let root = NormalizedPath::parse(r"D:\Projects").unwrap();
        // Without the drive, the generated text is a relative path.
        let relative = input[2..].trim_start_matches(['\\', '/']);
        match NormalizedPath::join_relative(&root, relative) {
            Ok(path) => prop_assert!(path == root || path.as_str().starts_with(r"D:\Projects\")),
            Err(PathError::OutsideRoot) => prop_assert!(relative.contains("..")),
            Err(PathError::Invalid { .. }) => {}
        }
    }
}
