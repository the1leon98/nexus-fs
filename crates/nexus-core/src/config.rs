//! Configuration for [`crate::Core`].

use std::env;
use std::ffi::OsString;
use std::path::PathBuf;

use nexus_filesystem::NormalizedPath;
use nexus_protocol::{ErrorCode, NexusError};

/// Static configuration passed to [`crate::Core::start`].
///
/// There is deliberately no `Default`: a test must never open the database of the user by accident.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoreConfig {
    /// Version of the running NEXUS server, reported by `system.status`.
    pub server_version: String,
    /// Absolute path of the folder for the database, backups and other runtime data.
    pub data_dir: PathBuf,
    /// Windows version as `major.minor.build`; `nexusd` fills it for problem reports.
    pub windows_build: String,
}

impl CoreConfig {
    /// Creates a configuration with an explicit data folder.
    #[must_use]
    pub fn new(server_version: impl Into<String>, data_dir: impl Into<PathBuf>) -> Self {
        Self {
            server_version: server_version.into(),
            data_dir: data_dir.into(),
            windows_build: String::new(),
        }
    }

    /// Sets the Windows version reported in a problem report (S8-04).
    #[must_use]
    pub fn with_windows_build(mut self, windows_build: impl Into<String>) -> Self {
        self.windows_build = windows_build.into();
        self
    }

    /// Uses the folder in `NEXUS_DATA_DIR`, or `%LOCALAPPDATA%\NEXUS` if it is not set.
    ///
    /// # Errors
    /// Fails if neither variable is set.
    pub fn from_env(server_version: impl Into<String>) -> Result<Self, NexusError> {
        let data_dir = data_dir(env::var_os("NEXUS_DATA_DIR"), env::var_os("LOCALAPPDATA"))
            .ok_or_else(|| {
                NexusError::new(ErrorCode::Internal, "The folder for app data is unknown")
            })?;
        Ok(Self::new(server_version, data_dir))
    }

    pub(crate) fn database_path(&self) -> PathBuf {
        self.data_dir.join("database").join("nexus.db")
    }

    pub(crate) fn backup_dir(&self) -> PathBuf {
        self.data_dir.join("backups")
    }

    /// Returns the data folder without a `\\?\` prefix so the rest of the core opens the same
    /// folder with ordinary drive paths.
    pub(crate) fn without_verbatim_prefix(&self) -> Self {
        let Some(text) = self.data_dir.to_str() else {
            return self.clone();
        };
        let Some(stripped) = text
            .strip_prefix(r"\\?\")
            .or_else(|| text.strip_prefix("//?/"))
        else {
            return self.clone();
        };
        Self {
            data_dir: PathBuf::from(stripped),
            ..self.clone()
        }
    }

    /// Converts the data folder into the path type used by the handle-based location check.
    pub(crate) fn location_path(&self) -> Result<NormalizedPath, NexusError> {
        let text = self.data_dir.to_str().ok_or_else(|| {
            NexusError::new(
                ErrorCode::Internal,
                "The path of the NEXUS data folder is not valid Unicode",
            )
        })?;
        let stripped = text
            .strip_prefix(r"\\?\")
            .or_else(|| text.strip_prefix("//?/"))
            .unwrap_or(text);
        NormalizedPath::parse(stripped).map_err(|error| {
            NexusError::new(
                ErrorCode::Internal,
                format!("The NEXUS data folder is not an absolute folder path: {error}"),
            )
        })
    }
}

fn data_dir(custom: Option<OsString>, local_app_data: Option<OsString>) -> Option<PathBuf> {
    let set = |value: &OsString| !value.is_empty();
    custom.filter(set).map(PathBuf::from).or_else(|| {
        local_app_data
            .filter(set)
            .map(|dir| PathBuf::from(dir).join("NEXUS"))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_folder_wins_over_the_default() {
        let custom = || Some(OsString::from(r"D:\dev-data"));
        let local = || Some(OsString::from(r"C:\Local"));

        assert_eq!(data_dir(custom(), local()), Some(r"D:\dev-data".into()));
        assert_eq!(data_dir(None, local()), Some(r"C:\Local\NEXUS".into()));
        assert_eq!(
            data_dir(Some(OsString::new()), local()),
            Some(r"C:\Local\NEXUS".into())
        );
        assert_eq!(data_dir(None, None), None);
    }
}
