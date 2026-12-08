//! Volumes and their properties (DATABASE.md 6.1).
//!
//! A volume is identified by its GUID path (`\\?\Volume{…}\`), which stays the same when the drive
//! letter changes.

use std::io;

use windows::Win32::Foundation::{ERROR_MORE_DATA, ERROR_NO_MORE_FILES, HANDLE, WIN32_ERROR};
use windows::Win32::Storage::FileSystem::{
    FindFirstVolumeW, FindNextVolumeW, FindVolumeClose, GetDiskFreeSpaceExW, GetDriveTypeW,
    GetVolumeInformationW, GetVolumeNameForVolumeMountPointW, GetVolumePathNameW,
    GetVolumePathNamesForVolumeNameW,
};
use windows::Win32::System::Diagnostics::Debug::{
    SEM_FAILCRITICALERRORS, SetThreadErrorMode, THREAD_ERROR_MODE,
};
use windows::Win32::System::WindowsProgramming::DRIVE_REMOVABLE;
use windows::core::HSTRING;

use crate::path::NormalizedPath;

/// `MAX_PATH + 1`, the documented buffer size for volume labels and file system names.
const NAME_LENGTH: usize = 261;
/// Documented buffer size for a volume GUID path.
const GUID_PATH_LENGTH: usize = 50;
/// Longest path that Windows supports.
const LONG_PATH_LENGTH: usize = 32_768;

/// File system of a volume.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FsType {
    /// NTFS.
    Ntfs,
    /// ReFS.
    Refs,
    /// exFAT.
    ExFat,
    /// FAT32.
    Fat32,
    /// Anything else.
    Other,
}

impl FsType {
    fn from_name(name: &str) -> Self {
        match name.to_ascii_uppercase().as_str() {
            "NTFS" => Self::Ntfs,
            "REFS" => Self::Refs,
            "EXFAT" => Self::ExFat,
            "FAT32" => Self::Fat32,
            _ => Self::Other,
        }
    }

    /// Whether files keep their ID when they are renamed or moved within the volume.
    #[must_use]
    pub const fn supports_file_ids(self) -> bool {
        matches!(self, Self::Ntfs | Self::Refs)
    }
}

/// Properties of a volume at the time of the query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolumeInfo {
    /// Volume GUID path with a trailing separator.
    pub volume_id: String,
    /// Serial number assigned when the volume was formatted.
    pub serial: u32,
    /// File system.
    pub fs_type: FsType,
    /// Label, `None` if the volume has none.
    pub label: Option<String>,
    /// Drive letters and folders where the volume is mounted, for example `D:\`. Can be empty.
    pub mount_points: Vec<String>,
    /// See [`FsType::supports_file_ids`].
    pub supports_file_ids: bool,
    /// Whether Windows reports a removable medium. External hard disks usually count as fixed.
    pub is_removable: bool,
    /// Size available to the current user.
    pub total_bytes: u64,
    /// Free space available to the current user.
    pub free_bytes: u64,
}

/// Lists all volumes that can be used at the moment.
///
/// Volumes that cannot be queried are skipped, for example empty card readers, locked volumes, or
/// a drive that is being removed. Volumes without a drive letter are included.
///
/// # Errors
/// Fails if Windows cannot enumerate the volumes at all.
pub fn list_volumes() -> io::Result<Vec<VolumeInfo>> {
    let _quiet = QuietErrors::new();
    let mut volumes = Vec::new();
    for volume_id in volume_ids().map_err(io_error)? {
        if let Ok(volume) = query(volume_id) {
            volumes.push(volume);
        }
    }
    Ok(volumes)
}

/// Returns the volume that holds `path`. The path itself does not have to exist.
///
/// Windows follows links here: for `C:\Link\x`, where `C:\Link` is a junction to `D:\`, the result
/// is the volume of `D:`. The text of such a path must not be combined with the returned volume;
/// resolve the links first.
///
/// Network drives and drive letters created with `subst` have no volume and return an error.
///
/// # Errors
/// Fails if the drive does not exist or its volume cannot be queried.
pub fn volume_for_path(path: &NormalizedPath) -> io::Result<VolumeInfo> {
    let _quiet = QuietErrors::new();
    // The mount point can be longer than the path, because links are followed.
    let mut mount_point = vec![0; LONG_PATH_LENGTH];
    let mut volume_id = [0; GUID_PATH_LENGTH];
    // SAFETY: The texts are NUL-terminated and the wrapper passes the lengths of the buffers.
    unsafe {
        GetVolumePathNameW(&HSTRING::from(path.to_win32_long()), &mut mount_point)
            .map_err(io_error)?;
        GetVolumeNameForVolumeMountPointW(&HSTRING::from(until_nul(&mount_point)), &mut volume_id)
            .map_err(io_error)?;
    }
    query(until_nul(&volume_id))
}

fn volume_ids() -> windows::core::Result<Vec<String>> {
    struct Search(HANDLE);
    impl Drop for Search {
        fn drop(&mut self) {
            // SAFETY: The handle comes from `FindFirstVolumeW` and is closed only here.
            let _ = unsafe { FindVolumeClose(self.0) };
        }
    }

    let mut buffer = [0; GUID_PATH_LENGTH];
    // SAFETY: The wrapper passes the length of the buffer.
    let search = Search(unsafe { FindFirstVolumeW(&mut buffer)? });
    let mut ids = vec![until_nul(&buffer)];
    loop {
        // SAFETY: The search handle is open and the wrapper passes the length of the buffer.
        match unsafe { FindNextVolumeW(search.0, &mut buffer) } {
            Ok(()) => ids.push(until_nul(&buffer)),
            Err(error) if error.code() == ERROR_NO_MORE_FILES.to_hresult() => return Ok(ids),
            Err(error) => return Err(error),
        }
    }
}

fn query(volume_id: String) -> io::Result<VolumeInfo> {
    let name = HSTRING::from(volume_id.as_str());
    let (mut label, mut fs_name) = ([0; NAME_LENGTH], [0; NAME_LENGTH]);
    let (mut serial, mut free_bytes, mut total_bytes) = (0, 0, 0);
    // SAFETY: `name` is NUL-terminated, all pointers are valid for writes during the calls, and
    // the wrapper passes the lengths of the buffers.
    let drive_type = unsafe {
        GetVolumeInformationW(
            &name,
            Some(&mut label),
            Some(&raw mut serial),
            None,
            None,
            Some(&mut fs_name),
        )
        .map_err(io_error)?;
        GetDiskFreeSpaceExW(
            &name,
            Some(&raw mut free_bytes),
            Some(&raw mut total_bytes),
            None,
        )
        .map_err(io_error)?;
        GetDriveTypeW(&name)
    };
    let fs_type = FsType::from_name(&until_nul(&fs_name));
    Ok(VolumeInfo {
        mount_points: mount_points(&name).map_err(io_error)?,
        volume_id,
        serial,
        fs_type,
        label: Some(until_nul(&label)).filter(|label| !label.is_empty()),
        supports_file_ids: fs_type.supports_file_ids(),
        is_removable: drive_type == DRIVE_REMOVABLE,
        total_bytes,
        free_bytes,
    })
}

fn mount_points(volume_id: &HSTRING) -> windows::core::Result<Vec<String>> {
    let mut buffer = vec![0; NAME_LENGTH];
    loop {
        let mut length = 0;
        // SAFETY: `volume_id` is NUL-terminated, `length` is valid for writes, and the wrapper
        // passes the length of the buffer.
        let result = unsafe {
            GetVolumePathNamesForVolumeNameW(volume_id, Some(&mut buffer), &raw mut length)
        };
        match result {
            Ok(()) => {
                // A list of NUL-terminated texts that ends with an empty one.
                return Ok(buffer
                    .split(|unit| *unit == 0)
                    .take_while(|text| !text.is_empty())
                    .map(String::from_utf16_lossy)
                    .collect());
            }
            // Another mount point can appear between two calls, so the size is checked again.
            Err(error) if error.code() == ERROR_MORE_DATA.to_hresult() => {
                buffer.resize((length as usize).max(buffer.len() * 2), 0);
            }
            Err(error) => return Err(error),
        }
    }
}

/// Keeps the plain Win32 code. The conversion in the `windows` crate stores the `HRESULT` instead,
/// and `io::Error::kind` does not understand it.
#[allow(clippy::needless_pass_by_value)] // Signature for `map_err`.
fn io_error(error: windows::core::Error) -> io::Error {
    match WIN32_ERROR::from_error(&error) {
        Some(WIN32_ERROR(code)) => io::Error::from_raw_os_error(code.cast_signed()),
        None => error.into(),
    }
}

fn until_nul(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|unit| *unit == 0);
    String::from_utf16_lossy(&buffer[..end.unwrap_or(buffer.len())])
}

/// Prevents the "no disk in drive" dialog of Windows on this thread while it exists.
struct QuietErrors(Option<THREAD_ERROR_MODE>);

impl QuietErrors {
    fn new() -> Self {
        let mut previous = THREAD_ERROR_MODE::default();
        // SAFETY: `previous` is valid for writes.
        let result = unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, Some(&raw mut previous)) };
        Self(result.ok().map(|()| previous))
    }
}

impl Drop for QuietErrors {
    fn drop(&mut self) {
        if let Some(previous) = self.0 {
            // SAFETY: Restores the mode that was active before; no pointer is passed.
            let _ = unsafe { SetThreadErrorMode(previous, None) };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_system_names_are_mapped() {
        for (name, expected, file_ids) in [
            ("NTFS", FsType::Ntfs, true),
            ("ReFS", FsType::Refs, true),
            ("exFAT", FsType::ExFat, false),
            ("FAT32", FsType::Fat32, false),
            ("FAT", FsType::Other, false),
            ("CDFS", FsType::Other, false),
            ("", FsType::Other, false),
        ] {
            let fs_type = FsType::from_name(name);
            assert_eq!(fs_type, expected, "{name}");
            assert_eq!(fs_type.supports_file_ids(), file_ids, "{name}");
        }
    }

    #[test]
    fn unknown_volume_is_an_error() {
        let id = r"\\?\Volume{00000000-0000-0000-0000-000000000000}\";
        let error = query(id.to_owned()).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::NotFound, "{error:?}");
    }

    #[test]
    fn error_mode_is_restored() {
        let mode = || {
            let mut mode = THREAD_ERROR_MODE::default();
            // SAFETY: `mode` is valid for writes; the second call restores the original value.
            unsafe {
                SetThreadErrorMode(THREAD_ERROR_MODE(0), Some(&raw mut mode)).unwrap();
                SetThreadErrorMode(mode, None).unwrap();
            }
            mode
        };
        let before = mode();
        let quiet = QuietErrors::new();
        assert_eq!(mode(), SEM_FAILCRITICALERRORS);
        drop(quiet);
        assert_eq!(mode(), before);
    }
}
