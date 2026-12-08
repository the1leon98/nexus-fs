//! Rules for single path components.

use crate::error::{InvalidPath, PathError};

/// Checks a component of a path that may already exist on disk.
pub(super) fn component(name: &str) -> Result<(), InvalidPath> {
    if name.contains(':') {
        return Err(InvalidPath::AlternateDataStream);
    }
    if name
        .chars()
        .any(|c| c < ' ' || matches!(c, '<' | '>' | '"' | '|' | '?' | '*'))
    {
        return Err(InvalidPath::ForbiddenCharacter);
    }
    // Win32 strips trailing dots and spaces, so `.. ` could turn into `..` in another program.
    if name.chars().all(|c| matches!(c, '.' | ' ')) {
        return Err(InvalidPath::OnlyDotsAndSpaces);
    }
    if is_reserved(name) {
        return Err(InvalidPath::ReservedName);
    }
    Ok(())
}

/// Device names are reserved regardless of case, extension and spaces before the extension.
fn is_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
    if ["CON", "PRN", "AUX", "NUL"]
        .iter()
        .any(|device| stem.eq_ignore_ascii_case(device))
    {
        return true;
    }
    let Some((prefix, number)) = stem.split_at_checked(3) else {
        return false;
    };
    (prefix.eq_ignore_ascii_case("COM") || prefix.eq_ignore_ascii_case("LPT"))
        && matches!(
            number,
            "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
        )
}

/// Checks the name of a file or folder that is about to be created.
///
/// In addition to the rules for existing paths, the name must be a single component and must not
/// end with a dot or a space.
///
/// # Errors
/// Returns [`PathError::Invalid`] with the violated rule.
pub fn validate_new_name(name: &str) -> Result<(), PathError> {
    if name.is_empty() {
        return Err(InvalidPath::Empty.into());
    }
    if name.contains(['\\', '/']) {
        return Err(InvalidPath::Separator.into());
    }
    component(name)?;
    if name.ends_with(['.', ' ']) {
        return Err(InvalidPath::TrailingDotOrSpace.into());
    }
    Ok(())
}
