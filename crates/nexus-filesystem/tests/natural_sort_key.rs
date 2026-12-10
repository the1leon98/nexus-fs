//! Property test for the sort key of `file_entries.sort_key` (D-137, S4-01).
//!
//! `files.list` sorts large folders in SQL, so the byte order of the stored key must be exactly
//! the order of [`natural_cmp`]. The generator builds names from several scripts, digit runs with
//! leading zeros, punctuation and spaces, and includes characters whose upper-case form has a
//! different UTF-8 width.

#![allow(clippy::unwrap_used)]

use std::cmp::Ordering;

use nexus_filesystem::{natural_cmp, natural_sort_key};
use proptest::prelude::*;

/// One character that can appear in a file name. No control characters (Windows forbids them).
fn letter() -> impl Strategy<Value = char> {
    prop_oneof![
        prop::char::range('a', 'z'),
        prop::char::range('A', 'Z'),
        prop::sample::select(vec![
            '0', '9', '.', ' ', '_', '-', '#', '(', ')', '!', '\'', '+', ',', ';', '=',
            // Letters from several scripts and case-mapping corner cases.
            'ä', 'Ä', 'ö', 'Ö', 'ü', 'Ü', 'ß', 'é', 'É', 'Å', 'å', 'ø', 'ñ', 'σ', 'Σ', 'ς', 'д',
            'Д', 'я', '中', 'あ', 'カ', '😀', '𝕏', 'ɐ', 'Ɐ', 'ⱥ', 'Ⱥ', 'ɑ', 'Ɑ', 'ɫ', 'Ɫ', 'ɱ',
            'Ɱ', 'ɽ', 'Ɽ', 'ı', 'ſ',
        ]),
    ]
}

/// A run of ASCII digits with optional leading zeros and up to 8 places.
fn digit_run() -> impl Strategy<Value = String> {
    (1..=10_usize, 0..1_000_u64).prop_map(|(width, value)| format!("{value:0width$}"))
}

/// One piece of a name: a whole digit run or a single character.
fn element() -> impl Strategy<Value = String> {
    prop_oneof![
        4 => digit_run(),
        6 => letter().prop_map(String::from),
    ]
}

/// A name of up to eight pieces; adjacent digit runs merge into one run, like on disk.
fn name() -> impl Strategy<Value = String> {
    prop::collection::vec(element(), 0..8).prop_map(|pieces| pieces.concat())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(10_000))]

    #[test]
    fn key_order_is_the_natural_order(left in name(), right in name()) {
        let expected: Ordering = natural_cmp(&left, &right);
        let actual = natural_sort_key(&left).cmp(&natural_sort_key(&right));
        prop_assert_eq!(
            actual,
            expected,
            "natural_cmp({:?}, {:?}) is {:?} but the keys compare {:?}",
            left,
            right,
            expected,
            actual
        );
    }
}
