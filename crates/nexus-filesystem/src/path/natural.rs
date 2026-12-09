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
/// `10`) exactly like `StrCmpLogicalW`. Case differences alone compare equal.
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
    left.len().cmp(&right.len())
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
