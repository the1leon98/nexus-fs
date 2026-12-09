//! Case-insensitive comparison by the rules of Windows.

use std::fmt;

use windows::Wdk::System::SystemServices::RtlUpcaseUnicodeChar;

use super::NormalizedPath;

/// Comparison key of a path or name.
///
/// Two keys are equal exactly if `CompareStringOrdinal` with `bIgnoreCase = TRUE` considers the
/// texts equal. There is no Unicode normalization: composed and decomposed spellings are
/// different names on NTFS and get different keys.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PathKey(String);

impl PathKey {
    /// Returns the key of a single name or of a path relative to a storage root.
    ///
    /// The text is not validated; use it for names that come from the file system or from a
    /// [`NormalizedPath`].
    #[must_use]
    pub fn of(text: &str) -> Self {
        Self(text.chars().map(upcase).collect())
    }

    /// Returns the key as text, as stored in the `*_key` columns of the database.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl From<&NormalizedPath> for PathKey {
    fn from(path: &NormalizedPath) -> Self {
        Self::of(path.as_str())
    }
}

impl fmt::Display for PathKey {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

/// Windows compares UTF-16 units, so characters outside the BMP (two units) have no case.
pub(super) fn upcase(c: char) -> char {
    let Ok(unit) = u16::try_from(u32::from(c)) else {
        return c;
    };
    // SAFETY: The function takes and returns a plain integer, accepts every value, and has no
    // other preconditions.
    let upper = unsafe { RtlUpcaseUnicodeChar(unit) };
    char::from_u32(u32::from(upper)).unwrap_or(c)
}
