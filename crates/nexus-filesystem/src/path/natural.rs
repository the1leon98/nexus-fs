//! Natural name comparison like the Windows Explorer (`StrCmpLogicalW`).
//!
//! Digit runs are compared by their numeric value, everything else is compared case-insensitively
//! with the Windows upper-case rules of [`super::PathKey`]. This reproduces Explorer for names
//! made of letters, digits and dots. For rare punctuation the Explorer uses its own collation
//! order; NEXUS keeps the [`super::PathKey`] order there on purpose (see S3-07).

use std::cmp::Ordering;

use super::key::upcase;

/// Compares two names the way the Windows Explorer orders them.
///
/// `2.txt` comes before `10.txt`, and a number with more leading zeros comes first (`010` before
/// `10`) exactly like `StrCmpLogicalW`. Case differences alone compare equal; a name that starts
/// with the same case-insensitive text as another name comes first.
#[must_use]
pub fn natural_cmp(left: &str, right: &str) -> Ordering {
    let (mut left_at, mut right_at) = (0, 0);
    while left_at < left.len() && right_at < right.len() {
        let left_char = next_char(left, left_at);
        let right_char = next_char(right, right_at);
        if left_char.is_ascii_digit() && right_char.is_ascii_digit() {
            let left_end = digit_end(left, left_at);
            let right_end = digit_end(right, right_at);
            let order = compare_digit_runs(&left[left_at..left_end], &right[right_at..right_end]);
            if order != Ordering::Equal {
                return order;
            }
            left_at = left_end;
            right_at = right_end;
        } else {
            let order = upcase(left_char).cmp(&upcase(right_char));
            if order != Ordering::Equal {
                return order;
            }
            left_at += left_char.len_utf8();
            right_at += right_char.len_utf8();
        }
    }
    // The case-insensitive texts are equal up to the shorter one, so the longer name comes after
    // the shorter one. Comparing the byte lengths instead would order `ɐ` and `Ɐ` by their UTF-8
    // width even though only the case mapping differs; such a rule cannot be reproduced by a sort
    // key (see `natural_sort_key`).
    match (left_at < left.len(), right_at < right.len()) {
        (true, false) => Ordering::Greater,
        (false, true) => Ordering::Less,
        _ => Ordering::Equal,
    }
}

fn next_char(text: &str, at: usize) -> char {
    text[at..].chars().next().expect("index is inside the text")
}

fn digit_end(text: &str, at: usize) -> usize {
    at + text[at..].bytes().take_while(u8::is_ascii_digit).count()
}

/// Compares two runs of ASCII digits.
///
/// The numeric value decides first (ignoring leading zeros). Equal values are ordered like the
/// Explorer: the run with more leading zeros comes first.
fn compare_digit_runs(left: &str, right: &str) -> Ordering {
    let left_digits = left.trim_start_matches('0');
    let right_digits = right.trim_start_matches('0');
    left_digits
        .len()
        .cmp(&right_digits.len())
        .then_with(|| left_digits.cmp(right_digits))
        .then_with(|| right.len().cmp(&left.len()))
}

/// Marker that ends the key. It sorts before every character and every digit run.
const END: char = '\u{1}';

/// Returns a key whose byte comparison is exactly [`natural_cmp`].
///
/// Large folders are sorted in SQL (D-137), so the comparison has to happen on a stored value
/// instead of in the core. The key is built from the same units as [`natural_cmp`] and is only
/// compared, never decoded:
///
/// * a non-digit character contributes its upper-case form, exactly like
///   [`PathKey`](super::PathKey);
/// * a run of ASCII digits contributes `<digits of the count><significant digits><count of
///   leading zeros>`. The count is prefixed so that longer numbers sort after shorter ones, and
///   the leading-zero part is encoded in reverse so that more zeros sort first;
/// * everything is closed by [`END`], which is smaller than any unit. A name that starts with
///   the same case-insensitive text as another name therefore sorts first.
///
/// Only names of files and folders are passed in. They never contain control characters, so the
/// end marker cannot collide with a character of the name.
#[must_use]
pub fn natural_sort_key(name: &str) -> String {
    let mut key = String::with_capacity(name.len() + 8);
    let mut at = 0;
    while at < name.len() {
        let current = next_char(name, at);
        if current.is_ascii_digit() {
            let end = digit_end(name, at);
            push_digit_run(&mut key, &name[at..end]);
            at = end;
        } else {
            key.push(upcase(current));
            at += current.len_utf8();
        }
    }
    key.push(END);
    key
}

/// Appends one run of ASCII digits to the key.
fn push_digit_run(key: &mut String, run: &str) {
    let significant = run.trim_start_matches('0');
    // A run of zeros has the value 0; all its digits are leading zeros.
    let (digits, leading_zeros) = if significant.is_empty() {
        ("0", run.len())
    } else {
        (significant, run.len() - significant.len())
    };
    push_ascending_number(key, digits.len());
    key.push_str(digits);
    push_descending_number(key, leading_zeros);
}

/// Writes a number ≥ 1 so that the byte order is the numeric order (shorter numbers first).
///
/// `1..=9` become `8x`, `10..=99` become `98xx`, and so on; `8` sorts before `9`, and the digits
/// of two numbers with the same width compare numerically.
fn push_ascending_number(key: &mut String, value: usize) {
    let digits = value.to_string();
    for _ in 1..digits.len() {
        key.push('9');
    }
    key.push('8');
    key.push_str(&digits);
}

/// Writes a number ≥ 0 so that a larger value compares smaller.
///
/// The bytes of `value + 1` in ascending order are turned into digits, which reverses their order
/// while keeping them inside the digit range.
fn push_descending_number(key: &mut String, value: usize) {
    let mut ascending = String::new();
    push_ascending_number(&mut ascending, value + 1);
    for byte in ascending.bytes() {
        key.push(char::from(b'9' - (byte - b'0')));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sorted(names: &[&str]) -> Vec<String> {
        let mut names: Vec<String> = names.iter().map(ToString::to_string).collect();
        names.sort_by(|left, right| natural_cmp(left, right));
        names
    }

    #[test]
    fn numbers_are_compared_by_value() {
        assert_eq!(
            sorted(&["10", "2", "010", "1", "a10", "a2", "B1"]),
            ["1", "2", "010", "10", "a2", "a10", "B1"]
        );
        assert_eq!(
            sorted(&["file10", "file2", "file 10", "file 2"]),
            ["file 2", "file 10", "file2", "file10"]
        );
        assert_eq!(natural_cmp("A1", "a1"), Ordering::Equal);
        assert_eq!(natural_cmp("a01", "a1"), Ordering::Less);
        assert_eq!(natural_cmp("x2", "x002"), Ordering::Greater);
    }

    #[test]
    fn keys_order_like_the_comparison() {
        let order = |left: &str, right: &str| natural_sort_key(left).cmp(&natural_sort_key(right));
        assert_eq!(order("1", "2"), Ordering::Less);
        assert_eq!(order("9", "10"), Ordering::Less);
        assert_eq!(order("010", "10"), Ordering::Less);
        assert_eq!(order("00", "0"), Ordering::Less);
        assert_eq!(order("a2", "a10"), Ordering::Less);
        assert_eq!(order("file 2", "file2"), Ordering::Less);
        assert_eq!(order("A1", "a1"), Ordering::Equal);
        assert_eq!(order("a", "a1"), Ordering::Less);
        assert_eq!(order("", "a"), Ordering::Less);
        // Only the case mapping differs: both names consist of one character, so the comparison
        // says equal and `files.list` continues with the exact spelling.
        assert_eq!(order("ɐ", "Ɐ"), Ordering::Equal);
        assert_eq!(order("Ɐ", "ɐa"), Ordering::Less);
        for pair in [("2", "10"), ("x2", "x002"), ("a", "b"), ("z", "ä")] {
            assert_eq!(
                order(pair.0, pair.1),
                natural_cmp(pair.0, pair.1),
                "{pair:?}"
            );
        }
    }

    #[test]
    fn the_key_of_a_name_with_many_digits_stays_ordered() {
        let long = "9".repeat(30);
        let longer = format!("1{}", "0".repeat(30));
        assert_eq!(natural_cmp(&long, &longer), Ordering::Less);
        assert_eq!(
            natural_sort_key(&long).cmp(&natural_sort_key(&longer)),
            Ordering::Less
        );
        let zeros = format!("{}1", "0".repeat(30));
        assert_eq!(natural_cmp(&zeros, "1"), Ordering::Less);
        assert_eq!(
            natural_sort_key(&zeros).cmp(&natural_sort_key("1")),
            Ordering::Less
        );
    }

    #[test]
    fn comparison_matches_strcmp_logical_w() {
        use windows::Win32::UI::Shell::StrCmpLogicalW;
        use windows::core::{HSTRING, PCWSTR};

        let mut random = Lcg::new(0x5EED_5EED_1234_ABCD);
        let alphabet: &[u8] = b"abcABC0123456789. ";
        let mut names: Vec<String> = (0..1200)
            .map(|_| {
                let length = random.below(13);
                (0..length)
                    .map(|_| char::from(alphabet[random.below(alphabet.len())]))
                    .collect()
            })
            .collect();
        names.sort_by(|left, right| natural_cmp(left, right));

        for pair in names.windows(2) {
            let left = HSTRING::from(pair[0].as_str());
            let right = HSTRING::from(pair[1].as_str());
            // SAFETY: The function only reads the two null-terminated strings; both HSTRING
            // values outlive the call.
            // SAFETY: both pointers come from `HSTRING`s that are null-terminated and live until
            // the end of this iteration; `StrCmpLogicalW` only reads them.
            let windows_order =
                unsafe { StrCmpLogicalW(PCWSTR(left.as_ptr()), PCWSTR(right.as_ptr())) };
            assert!(
                windows_order <= 0,
                "{} must not come after {}",
                pair[0],
                pair[1]
            );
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
            usize::try_from(self.0 >> 33).expect("fits into usize") % bound
        }
    }
}
