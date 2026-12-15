//! Windows security helpers for the named-pipe transport (SECURITY.md 12).
//!
//! The server creates every pipe instance with a protected DACL that grants full access to the
//! current user's SID and to nobody else. The pipe name also includes the user SID and, when a
//! data folder is configured, a short hash of the normalized folder path so a test instance never
//! talks to the real daemon.

use std::env;
use std::mem::size_of;
use std::path::{Component, Path, PathBuf};

use windows::Win32::Foundation::{CloseHandle, GENERIC_ALL, HANDLE};
use windows::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACL, ACL_REVISION, AddAccessAllowedAce, GetLengthSid, GetTokenInformation,
    InitializeAcl, InitializeSecurityDescriptor, PSECURITY_DESCRIPTOR, PSID, SE_DACL_PROTECTED,
    SECURITY_ATTRIBUTES, SECURITY_DESCRIPTOR, SetSecurityDescriptorControl,
    SetSecurityDescriptorDacl, TOKEN_QUERY, TOKEN_USER, TokenUser,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::BOOL;

use crate::PipeError;

/// Owned copy of a Windows SID stored in an 8-byte-aligned buffer.
#[derive(Debug, Clone)]
pub struct UserSid {
    storage: Vec<u64>,
    length: usize,
}

impl UserSid {
    fn copy_from(psid: PSID) -> Result<Self, PipeError> {
        // SAFETY: `psid` comes from a valid `TOKEN_USER` buffer and `GetLengthSid` returns its
        // byte length. The bytes are copied into an owned, aligned allocation before the token
        // buffer is released.
        let length = usize::try_from(unsafe { GetLengthSid(psid) })
            .map_err(|_| PipeError::Protocol("invalid SID length".to_owned()))?;
        if length == 0 {
            return Err(PipeError::Protocol("empty user SID".to_owned()));
        }
        let mut storage = vec![0_u64; length.div_ceil(8)];
        // SAFETY: both pointers are valid for `length` bytes; the destination buffer is at least
        // `length` bytes long and does not overlap the source.
        unsafe {
            std::ptr::copy_nonoverlapping(
                psid.0.cast::<u8>(),
                storage.as_mut_ptr().cast::<u8>(),
                length,
            );
        }
        Ok(Self { storage, length })
    }

    fn bytes(&self) -> &[u8] {
        // SAFETY: `storage` owns at least `length` initialized bytes and lives as long as `self`.
        unsafe { std::slice::from_raw_parts(self.storage.as_ptr().cast::<u8>(), self.length) }
    }

    fn as_psid(&self) -> PSID {
        PSID(self.storage.as_ptr().cast_mut().cast())
    }

    /// Returns the canonical SDDL-style string form, for example `S-1-5-21-...`.
    #[must_use]
    pub fn to_sid_string(&self) -> String {
        let bytes = self.bytes();
        if bytes.len() < 8 {
            return String::new();
        }
        let revision = bytes[0];
        let sub_authority_count = usize::from(bytes[1]);
        let mut authority = 0_u64;
        for byte in &bytes[2..8] {
            authority = (authority << 8) | u64::from(*byte);
        }
        let mut parts = vec![format!("S-{revision}-{authority}")];
        for index in 0..sub_authority_count {
            let start = 8 + index * 4;
            let end = start + 4;
            if end > bytes.len() {
                break;
            }
            let mut value = [0_u8; 4];
            value.copy_from_slice(&bytes[start..end]);
            parts.push(u32::from_le_bytes(value).to_string());
        }
        parts.join("-")
    }
}

fn current_user_sid_owned() -> Result<UserSid, PipeError> {
    // SAFETY: `GetCurrentProcess` returns a pseudo handle that does not need to be closed.
    let process = unsafe { GetCurrentProcess() };
    let mut token = HANDLE::default();
    // SAFETY: both handles are valid; `token` receives a new handle owned by this function.
    unsafe { OpenProcessToken(process, TOKEN_QUERY, &mut token)? };
    let token = OwnedHandle(token);

    let mut needed = 0_u32;
    // SAFETY: the first call asks for the required buffer size; a null buffer is expected to
    // fail with ERROR_INSUFFICIENT_BUFFER, which is not an error here.
    let _ =
        unsafe { GetTokenInformation(token.0, TokenUser, None, 0, std::ptr::addr_of_mut!(needed)) };
    if needed == 0 {
        return Err(PipeError::Protocol(
            "could not query the size of the user SID".to_owned(),
        ));
    }
    let mut buffer = vec![0_u64; (needed as usize).div_ceil(8)];
    // SAFETY: the buffer is at least `needed` bytes long and `needed` was returned by Windows.
    unsafe {
        GetTokenInformation(
            token.0,
            TokenUser,
            Some(buffer.as_mut_ptr().cast()),
            needed,
            std::ptr::addr_of_mut!(needed),
        )?;
    }
    if (needed as usize) < size_of::<TOKEN_USER>() {
        return Err(PipeError::Protocol(
            "the user token information is too small".to_owned(),
        ));
    }
    // SAFETY: Windows filled a TOKEN_USER with a valid SID pointer at the start of the buffer.
    let token_user = unsafe { &*buffer.as_ptr().cast::<TOKEN_USER>() };
    UserSid::copy_from(token_user.User.Sid)
}

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: the handle is owned by this wrapper and is closed exactly once.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

/// Returns the string form of the current Windows user's SID.
///
/// # Errors
/// Returns an error when the process token or its user SID cannot be read.
pub fn current_user_sid() -> Result<String, PipeError> {
    Ok(current_user_sid_owned()?.to_sid_string())
}

/// Builds the pipe name for a data folder.
///
/// Without a data folder the name is `\\.\pipe\nexus-v1-<SID>`. With a folder the first 16 hex
/// characters of `blake3` over the normalized, lower-case path are appended after a dash
/// (SECURITY.md 12).
///
/// # Errors
/// Returns an error when the user SID or the current directory cannot be determined.
pub fn pipe_name_for_data_dir(data_dir: Option<&Path>) -> Result<String, PipeError> {
    let sid = current_user_sid()?;
    let mut name = format!(r"\\.\pipe\nexus-v1-{sid}");
    if let Some(dir) = data_dir {
        let hash = data_dir_hash(dir)?;
        name.push('-');
        name.push_str(&hash);
    }
    Ok(name)
}

/// Builds the pipe name for the folder configured in `NEXUS_DATA_DIR`, or the user-only name when
/// the variable is not set or empty.
///
/// # Errors
/// Returns an error when the user SID or the current directory cannot be determined.
pub fn pipe_name() -> Result<String, PipeError> {
    let data_dir = env::var_os("NEXUS_DATA_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from);
    pipe_name_for_data_dir(data_dir.as_deref())
}

/// Returns the plain data folder from `NEXUS_DATA_DIR` if it is set and non-empty.
#[must_use]
pub fn env_data_dir() -> Option<PathBuf> {
    env::var_os("NEXUS_DATA_DIR")
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

fn data_dir_hash(data_dir: &Path) -> Result<String, PipeError> {
    let normalized = normalize_windows_path(data_dir)?;
    let hash = blake3::hash(normalized.as_bytes()).to_hex().to_string();
    Ok(hash[..16].to_owned())
}

/// Lexically normalizes a Windows path to a lower-case comparison string.
///
/// The path is made absolute if needed, `.` components are removed, `..` pops a preceding normal
/// component, prefixes such as `\\?\` are stripped, trailing separators are dropped and the result
/// is lower-cased because Windows paths are case-insensitive.
pub(crate) fn normalize_windows_path(path: &Path) -> Result<String, PipeError> {
    let absolute = if path.is_absolute() {
        path.to_path_buf()
    } else {
        env::current_dir()?.join(path)
    };
    let mut normalized = PathBuf::new();
    for component in absolute.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => normalized.push(component.as_os_str()),
            Component::CurDir => {}
            Component::ParentDir => {
                normalized.pop();
            }
            Component::Normal(part) => normalized.push(part),
        }
    }
    let mut text = normalized.to_string_lossy().replace('/', "\\");
    if let Some(stripped) = text.strip_prefix(r"\\?\") {
        text = stripped.to_owned();
    }
    while text.len() > 3 && text.ends_with('\\') {
        text.pop();
    }
    Ok(text.to_lowercase())
}

/// A security descriptor and matching `SECURITY_ATTRIBUTES` for pipe creation.
///
/// The protected DACL has exactly one access-allowed ACE with full access for one user SID and no
/// entries for `Everyone`, administrators or any other principal (SECURITY.md 12, S6-01).
pub struct PipeSecurity {
    _descriptor: Vec<u64>,
    _acl: Vec<u64>,
    attributes: SECURITY_ATTRIBUTES,
}

// SAFETY: the raw pointers in `attributes` point into the heap buffers owned by this value, and
// those buffers are never mutated or moved after construction. The descriptor and ACL are
// immutable once built, so sharing references across threads is sound.
unsafe impl Send for PipeSecurity {}
// SAFETY: see above; all access is read-only after construction.
unsafe impl Sync for PipeSecurity {}

impl PipeSecurity {
    /// Builds a protected single-entry DACL for the current Windows user.
    ///
    /// # Errors
    /// Returns an error when the token SID cannot be read or Windows rejects the descriptor.
    pub fn for_current_user() -> Result<Self, PipeError> {
        let sid = current_user_sid_owned()?;
        Self::for_sid(&sid)
    }

    fn for_sid(sid: &UserSid) -> Result<Self, PipeError> {
        let sid_length = u32::try_from(sid.length)
            .map_err(|_| PipeError::Protocol("the user SID is too long".to_owned()))?;
        let acl_size = size_of::<ACL>() + size_of::<ACCESS_ALLOWED_ACE>() - size_of::<u32>()
            + sid_length as usize;
        let mut acl = vec![0_u64; acl_size.div_ceil(8)];
        let acl_pointer = acl.as_mut_ptr().cast::<ACL>();
        let acl_size_u32 = u32::try_from(acl_size)
            .map_err(|_| PipeError::Protocol("the DACL is too long".to_owned()))?;
        // SAFETY: `acl` is an aligned buffer of at least `acl_size` bytes and stays alive as long
        // as `self`; `sid` is a valid SID with the given length.
        unsafe {
            InitializeAcl(acl_pointer, acl_size_u32, ACL_REVISION)?;
            AddAccessAllowedAce(acl_pointer, ACL_REVISION, GENERIC_ALL.0, sid.as_psid())?;
        }

        let mut descriptor = vec![0_u64; size_of::<SECURITY_DESCRIPTOR>().div_ceil(8)];
        let descriptor_pointer = PSECURITY_DESCRIPTOR(descriptor.as_mut_ptr().cast());
        // SAFETY: the descriptor buffer is aligned and large enough for SECURITY_DESCRIPTOR; the
        // ACL stays alive for the lifetime of `PipeSecurity`.
        unsafe {
            InitializeSecurityDescriptor(descriptor_pointer, 1)?;
            SetSecurityDescriptorDacl(descriptor_pointer, true, Some(acl_pointer), false)?;
            SetSecurityDescriptorControl(descriptor_pointer, SE_DACL_PROTECTED, SE_DACL_PROTECTED)?;
        }

        let attributes = SECURITY_ATTRIBUTES {
            nLength: u32::try_from(size_of::<SECURITY_ATTRIBUTES>())
                .map_err(|_| PipeError::Protocol("SECURITY_ATTRIBUTES is too large".to_owned()))?,
            lpSecurityDescriptor: descriptor_pointer.0,
            bInheritHandle: BOOL::from(false),
        };
        Ok(Self {
            _descriptor: descriptor,
            _acl: acl,
            attributes,
        })
    }

    /// Returns the `SECURITY_ATTRIBUTES` pointer passed to every `CreateNamedPipe` call.
    ///
    /// The returned pointer is valid for the lifetime of this value and must not be retained after
    /// it is dropped.
    pub(crate) fn attributes_mut_ptr(&mut self) -> *mut core::ffi::c_void {
        std::ptr::addr_of_mut!(self.attributes).cast()
    }
}

#[cfg(test)]
impl PipeSecurity {
    pub(crate) fn dacl_entries(&self) -> (bool, u16, Vec<PSID>) {
        use windows::Win32::Security::{
            GetAce, GetSecurityDescriptorControl, GetSecurityDescriptorDacl,
        };

        let descriptor = PSECURITY_DESCRIPTOR(self._descriptor.as_ptr().cast_mut().cast());
        let mut dacl_present = BOOL::from(false);
        let mut dacl = std::ptr::null_mut::<ACL>();
        let mut dacl_defaulted = BOOL::from(false);
        // SAFETY: the descriptor was built by `for_sid` and is valid for this read.
        unsafe {
            GetSecurityDescriptorDacl(
                descriptor,
                &mut dacl_present,
                &mut dacl,
                &mut dacl_defaulted,
            )
            .expect("descriptor has a DACL");
            let mut raw_control = 0_u16;
            let mut revision = 0_u32;
            GetSecurityDescriptorControl(descriptor, &mut raw_control, &mut revision)
                .expect("descriptor control readable");
            let control = windows::Win32::Security::SECURITY_DESCRIPTOR_CONTROL(raw_control);
            let protected = control.contains(SE_DACL_PROTECTED);
            assert!(dacl_present.as_bool());
            assert!(!dacl_defaulted.as_bool());
            let ace_count = (*dacl).AceCount;
            let mut sids = Vec::with_capacity(usize::from(ace_count));
            for index in 0..u32::from(ace_count) {
                let mut ace_pointer: *mut core::ffi::c_void = std::ptr::null_mut();
                GetAce(dacl, index, &mut ace_pointer).expect("ACE readable");
                let ace = &*ace_pointer.cast::<ACCESS_ALLOWED_ACE>();
                assert_eq!(ace.Header.AceType, 0, "access-allowed ACE");
                let sid_pointer = std::ptr::addr_of!(ace.SidStart)
                    .cast_mut()
                    .cast::<core::ffi::c_void>();
                sids.push(PSID(sid_pointer));
            }
            (protected, ace_count, sids)
        }
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::Security::EqualSid;

    use super::*;

    #[test]
    fn current_user_sid_has_the_expected_windows_format() {
        let sid = current_user_sid().expect("user SID");
        assert!(sid.starts_with("S-1-"), "{sid}");
        let parts: Vec<_> = sid.split('-').collect();
        assert!(parts.len() >= 4, "{sid}");
    }

    #[test]
    fn security_descriptor_is_protected_and_has_only_the_user_sid() {
        let sid = current_user_sid_owned().expect("user SID");
        let security = PipeSecurity::for_sid(&sid).expect("security descriptor");
        let (protected, ace_count, sids) = security.dacl_entries();
        assert!(protected, "the DACL must be protected");
        assert_eq!(ace_count, 1, "only one ACE is allowed");
        assert_eq!(sids.len(), 1);
        // SAFETY: both SIDs are valid for the duration of the call.
        unsafe { EqualSid(sids[0], sid.as_psid()) }.expect("ACE belongs to the current user");
    }

    #[test]
    fn two_data_folders_produce_two_pipe_names() {
        let first = env::temp_dir().join("nexus-pipe-name-a");
        let second = env::temp_dir().join("nexus-pipe-name-b");
        let name_a = pipe_name_for_data_dir(Some(&first)).expect("pipe name a");
        let name_b = pipe_name_for_data_dir(Some(&second)).expect("pipe name b");
        assert_ne!(name_a, name_b);
        assert!(name_a.contains("-"), "{name_a}");
        let parts: Vec<_> = name_a.rsplit('-').collect();
        assert_eq!(parts[0].len(), 16, "{name_a}");
        assert!(parts[0].chars().all(|c| c.is_ascii_hexdigit()), "{name_a}");
    }

    #[test]
    fn data_folder_hash_ignores_case_and_trailing_separator() {
        let path = env::temp_dir().join("Nexus-Pipe-Hash-Test");
        let upper = PathBuf::from(path.to_string_lossy().to_uppercase());
        let with_separator = PathBuf::from(format!("{}\\", path.display()));
        let name = pipe_name_for_data_dir(Some(&path)).expect("name");
        assert_eq!(
            name,
            pipe_name_for_data_dir(Some(&upper)).expect("upper name")
        );
        assert_eq!(
            name,
            pipe_name_for_data_dir(Some(&with_separator)).expect("separator name")
        );
    }

    #[test]
    fn pipe_name_without_data_folder_has_no_hash_suffix() {
        let name = pipe_name_for_data_dir(None).expect("plain name");
        let sid = current_user_sid().expect("sid");
        assert_eq!(name, format!(r"\\.\pipe\nexus-v1-{sid}"));
    }
}
