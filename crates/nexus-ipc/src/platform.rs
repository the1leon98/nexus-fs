//! Windows platform details that `nexusd` passes to the core for problem reports (S8-04).

use std::mem::size_of;

use windows::Wdk::System::SystemServices::RtlGetVersion;
use windows::Win32::System::SystemInformation::OSVERSIONINFOW;

/// Returns the running Windows version as `major.minor.build`, for example `10.0.22631`.
///
/// `RtlGetVersion` reports the real build even without an application manifest; the legacy
/// `GetVersionEx` API would report Windows 8.1 on newer systems. Falls back to `unknown` if the
/// call fails.
#[must_use]
pub fn windows_build() -> String {
    let mut info = OSVERSIONINFOW {
        dwOSVersionInfoSize: u32::try_from(size_of::<OSVERSIONINFOW>()).unwrap_or(0),
        ..Default::default()
    };
    // SAFETY: `info` is a valid, writable OSVERSIONINFOW with its size field set, which is the
    // documented contract of RtlGetVersion.
    let status = unsafe { RtlGetVersion(&raw mut info) };
    if status.is_ok() {
        format!(
            "{}.{}.{}",
            info.dwMajorVersion, info.dwMinorVersion, info.dwBuildNumber
        )
    } else {
        "unknown".to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_a_windows_version_triple() {
        let build = windows_build();
        let parts: Vec<&str> = build.split('.').collect();
        assert_eq!(parts.len(), 3, "{build}");
        assert!(
            parts
                .iter()
                .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit())),
            "{build}"
        );
    }
}
