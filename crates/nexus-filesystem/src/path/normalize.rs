//! Lexical normalization of absolute paths.

use std::fmt;

use super::{PathKey, validate};
use crate::error::{InvalidPath, PathError};

/// An absolute, syntactically valid drive path in canonical spelling.
///
/// The drive letter is upper case, separators are single backslashes, `.` and `..` are resolved,
/// and only a drive root ends with a separator. The case of names is preserved; compare paths
/// with [`super::PathKey`], not with `==`.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct NormalizedPath(String);

impl NormalizedPath {
    /// Parses an absolute drive path such as `C:\Folder\file.txt`.
    ///
    /// # Errors
    /// Returns [`PathError::Invalid`] for everything that SECURITY.md 4.1 forbids.
    pub fn parse(input: &str) -> Result<Self, PathError> {
        if input.is_empty() {
            return Err(InvalidPath::Empty.into());
        }
        let path = input.replace('/', "\\");
        reject_special_prefix(&path)?;

        let mut chars = path.chars();
        let (Some(drive), Some(':'), Some('\\')) = (chars.next(), chars.next(), chars.next())
        else {
            return Err(InvalidPath::NotAbsolute.into());
        };
        if !drive.is_ascii_alphabetic() {
            return Err(InvalidPath::NotAbsolute.into());
        }

        let mut components = Vec::new();
        if !resolve(&mut components, chars.as_str())? {
            return Err(InvalidPath::AboveDriveRoot.into());
        }
        Ok(Self(format!(
            "{}:\\{}",
            drive.to_ascii_uppercase(),
            components.join("\\")
        )))
    }

    /// Appends a relative path to `root`. An empty path returns the root itself.
    ///
    /// # Errors
    /// Returns [`PathError::OutsideRoot`] as soon as `..` leaves the root, even if a later
    /// component would lead back, and [`PathError::Invalid`] for forbidden syntax.
    pub fn join_relative(root: &Self, relative: &str) -> Result<Self, PathError> {
        let path = relative.replace('/', "\\");
        reject_special_prefix(&path)?;
        let has_drive = matches!(path.as_bytes(), [drive, b':', ..] if drive.is_ascii_alphabetic());
        if path.starts_with('\\') || has_drive {
            return Err(InvalidPath::NotRelative.into());
        }

        let mut components = Vec::new();
        if !resolve(&mut components, &path)? {
            return Err(PathError::OutsideRoot);
        }
        let mut joined = root.0.clone();
        for component in components {
            if !joined.ends_with('\\') {
                joined.push('\\');
            }
            joined.push_str(component);
        }
        Ok(Self(joined))
    }

    /// Returns the part of the path below `root`, or `None` if the path is not inside `root`.
    ///
    /// The comparison is purely textual and ignores case like Windows does. The root itself yields
    /// an empty text.
    #[must_use]
    pub fn relative_to(&self, root: &Self) -> Option<&str> {
        let mut rest = self.0.as_str();
        for expected in root.0.split('\\').filter(|part| !part.is_empty()) {
            let (part, tail) = rest.split_once('\\').unwrap_or((rest, ""));
            if PathKey::of(part) != PathKey::of(expected) {
                return None;
            }
            rest = tail;
        }
        Some(rest)
    }

    /// Returns the path in display form, without a `\\?\` prefix.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    /// Returns the `\\?\` form for Windows API calls.
    ///
    /// It lifts the limit of 260 characters and stops Windows from reinterpreting the path.
    #[must_use]
    pub fn to_win32_long(&self) -> String {
        format!(r"\\?\{}", self.0)
    }
}

impl fmt::Display for NormalizedPath {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

fn reject_special_prefix(path: &str) -> Result<(), InvalidPath> {
    if [r"\\.\", r"\\?\", r"\??\"]
        .iter()
        .any(|prefix| path.starts_with(prefix))
        || matches!(path, r"\\." | r"\\?" | r"\??")
    {
        Err(InvalidPath::DevicePath)
    } else if path.starts_with(r"\\") {
        Err(InvalidPath::NetworkPath)
    } else {
        Ok(())
    }
}

/// Validates the components of `path` and resolves `.` and `..`.
///
/// Returns `false` if `..` goes above the starting point. Components that are removed again by a
/// later `..` are validated as well.
fn resolve<'a>(components: &mut Vec<&'a str>, path: &'a str) -> Result<bool, InvalidPath> {
    for component in path.split('\\') {
        match component {
            "" | "." => {}
            ".." => {
                if components.pop().is_none() {
                    return Ok(false);
                }
            }
            name => {
                validate::component(name)?;
                components.push(name);
            }
        }
    }
    Ok(true)
}
