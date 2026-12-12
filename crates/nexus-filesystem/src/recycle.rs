//! Deleting through the Windows recycle bin (D-109, D-141, D-142).
//!
//! NEXUS never deletes a user file itself. The shell moves it to the recycle bin through
//! `IFileOperation` with `FOFX_RECYCLEONDELETE`, without a dialog and without a confirmation. On a
//! volume without a recycle bin the call is refused with [`FsError::NoRecycleBin`] before anything
//! is handed to the shell.

use std::mem::size_of;

use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::UI::Shell::{
    FOF_NO_UI, FOFX_ADDUNDORECORD, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FileOperation,
    IFileOperation, IShellItem, SHCreateItemFromParsingName, SHQUERYRBINFO, SHQueryRecycleBinW,
};
use windows::core::HSTRING;

use crate::error::{FsError, io_error};
use crate::handle;
use crate::scope::ScopedPath;
use crate::volume::volume_for_path;

/// Moves a file or folder into the Windows recycle bin.
///
/// The object must not be a link: following one would delete the target outside the root.
///
/// # Errors
/// Returns [`FsError::ReparsePointDenied`] for links, [`FsError::NoRecycleBin`] when the volume has
/// no recycle bin (D-142), and an I/O error when the shell refuses the operation.
pub fn recycle(path: &ScopedPath) -> Result<(), FsError> {
    if handle::attributes(path.file())?.is_link() {
        return Err(FsError::ReparsePointDenied);
    }
    // Use the path of the open handle, not the text from the request. This is the only place where
    // the shell needs a text; the decision and the link check happened on the handle.
    let current = path.current_path()?;
    ensure_recycle_bin(&current)?;

    struct Com(bool);
    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: Balances a successful `CoInitializeEx` on this thread.
                unsafe { CoUninitialize() };
            }
        }
    }
    let initialized =
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok();
    let _com = Com(initialized);

    // SAFETY: The class identifier is the documented `FileOperation`; the call returns a COM
    // interface whose lifetime is managed by the reference count.
    let operation: IFileOperation =
        unsafe { CoCreateInstance(&FileOperation, None, CLSCTX_ALL) }.map_err(io_error)?;
    let flags = FOF_NO_UI | FOFX_RECYCLEONDELETE | FOFX_ADDUNDORECORD | FOFX_EARLYFAILURE;
    // SAFETY: All calls are on the same thread and use valid COM interfaces. The item is created
    // from the path that was read from the open handle.
    unsafe {
        operation.SetOperationFlags(flags).map_err(io_error)?;
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(current.as_str()), None)
            .map_err(io_error)?;
        operation.DeleteItem(&item, None).map_err(io_error)?;
        operation.PerformOperations().map_err(io_error)?;
        if operation
            .GetAnyOperationsAborted()
            .map_err(io_error)?
            .as_bool()
        {
            return Err(FsError::Io(std::io::Error::other(
                "the shell aborted the recycle operation",
            )));
        }
    }
    Ok(())
}

/// Refuses the operation when the volume has no recycle bin (D-142).
fn ensure_recycle_bin(path: &crate::NormalizedPath) -> Result<(), FsError> {
    let volume = volume_for_path(path)?;
    let root = volume
        .mount_points
        .first()
        .cloned()
        .unwrap_or_else(|| volume.volume_id.clone());
    let mut info = SHQUERYRBINFO {
        cbSize: u32::try_from(size_of::<SHQUERYRBINFO>()).unwrap_or(0),
        i64Size: 0,
        i64NumItems: 0,
    };
    // SAFETY: `info` is the documented structure for this call and is valid for writes.
    unsafe { SHQueryRecycleBinW(&HSTRING::from(root), &mut info) }
        .map_err(|_| FsError::NoRecycleBin)
}
