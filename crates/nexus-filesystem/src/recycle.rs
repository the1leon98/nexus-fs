//! Deleting through the Windows recycle bin (D-109, D-141, D-142).
//!
//! NEXUS never deletes a user file itself. The shell moves it to the recycle bin through
//! `IFileOperation` with `FOFX_RECYCLEONDELETE`, without a dialog and without a confirmation. A
//! progress sink watches the delete: as soon as the shell would delete permanently, the operation
//! is aborted (or reported as a failure afterwards). On a volume without a recycle bin the call is
//! refused with [`FsError::NoRecycleBin`] before anything is handed to the shell.

use std::fs::File;
use std::mem::size_of;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use windows::Win32::Foundation::E_ABORT;
use windows::Win32::System::Com::{
    CLSCTX_ALL, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx,
    CoUninitialize,
};
use windows::Win32::UI::Shell::{
    FOF_NO_UI, FOFX_ADDUNDORECORD, FOFX_EARLYFAILURE, FOFX_RECYCLEONDELETE, FileOperation,
    IFileOperation, IFileOperationProgressSink, IFileOperationProgressSink_Impl, IShellItem,
    SHCreateItemFromParsingName, SHQUERYRBINFO, SHQueryRecycleBinW, TSF_DELETE_RECYCLE_IF_POSSIBLE,
};
use windows::core::{HRESULT, HSTRING, Ref};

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
/// no recycle bin or the shell would delete the item permanently instead of recycling it (D-142),
/// and an I/O error when the shell refuses the operation.
pub fn recycle(path: &ScopedPath) -> Result<(), FsError> {
    recycle_checked(path, || {})
}

/// Runs the recycle operation and calls `after_pin` between pinning the parent and re-reading the
/// path. Tests use the hook to swap the object at the worst possible moment (SECURITY.md 6).
fn recycle_checked(path: &ScopedPath, after_pin: impl FnOnce()) -> Result<(), FsError> {
    if handle::attributes(path.file())?.is_link() {
        return Err(FsError::ReparsePointDenied);
    }
    // Use the path of the open handle, not the text from the request. This is the only place where
    // the shell needs a text; the decision and the link check happened on the handle.
    let current = path.current_path()?;
    ensure_recycle_bin(&current)?;
    // SECURITY.md 6: keep the parent open without `FILE_SHARE_DELETE` while the shell works, so
    // neither the parent nor one of its ancestors can be renamed or replaced under the path text.
    let _pinned_parent = pin_parent(&current)?;
    after_pin();
    // The object itself can still be renamed through a different share mode. Read the path from the
    // handle again; if it moved, the text handed to the shell no longer describes this object.
    let checked = path.current_path()?;
    if checked != current {
        return Err(FsError::Io(std::io::Error::other(
            "the item moved while its parent was pinned",
        )));
    }

    struct Com(bool);
    impl Drop for Com {
        fn drop(&mut self) {
            if self.0 {
                // SAFETY: Balances a successful `CoInitializeEx` on this thread.
                unsafe { CoUninitialize() };
            }
        }
    }
    // SAFETY: Initializes COM on the current thread for the shell operation without a message
    // loop; a successful call is balanced by the `Com` guard when this function returns.
    let initialized =
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) }.is_ok();
    let _com = Com(initialized);

    let outcome = Arc::new(SinkOutcome::default());
    let sink: IFileOperationProgressSink = RecycleSink {
        outcome: Arc::clone(&outcome),
    }
    .into();

    // SAFETY: The class identifier is the documented `FileOperation`; the call returns a COM
    // interface whose lifetime is managed by the reference count.
    let operation: IFileOperation =
        unsafe { CoCreateInstance(&FileOperation, None, CLSCTX_ALL) }.map_err(io_error)?;
    let flags = FOF_NO_UI | FOFX_RECYCLEONDELETE | FOFX_ADDUNDORECORD | FOFX_EARLYFAILURE;
    // SAFETY: All calls are on the same thread and use valid COM interfaces. The item is created
    // from the path that was read from the open handle. `Unadvise` runs before the interface is
    // dropped, also when the delete fails.
    let cookie = unsafe {
        operation.SetOperationFlags(flags).map_err(io_error)?;
        operation.Advise(&sink).map_err(io_error)?
    };
    let performed = unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(current.as_str()), None)
            .map_err(io_error)?;
        operation.DeleteItem(&item, None).map_err(io_error)?;
        operation.PerformOperations().map_err(io_error)
    };
    // SAFETY: `cookie` belongs to the advised sink of this interface.
    let unadvised = unsafe { operation.Unadvise(cookie) }.map_err(io_error);
    unadvised?;
    performed?;

    if outcome.refused.load(Ordering::Relaxed) {
        return Err(FsError::NoRecycleBin);
    }
    if outcome.permanent.load(Ordering::Relaxed) {
        return Err(FsError::Io(std::io::Error::other(
            "the shell deleted the item permanently instead of recycling it",
        )));
    }
    // SAFETY: The interface is still alive; the call only reads its state.
    if unsafe { operation.GetAnyOperationsAborted() }
        .map_err(io_error)?
        .as_bool()
    {
        return Err(FsError::Io(std::io::Error::other(
            "the shell aborted the recycle operation",
        )));
    }
    Ok(())
}

/// What the progress sink saw while the shell worked.
#[derive(Debug, Default)]
struct SinkOutcome {
    /// The shell was about to delete permanently; `PreDeleteItem` aborted the operation.
    refused: AtomicBool,
    /// The shell reported success but created no item in the recycle bin.
    permanent: AtomicBool,
}

/// Watches `IFileOperation`: refuses a delete without the recycle flag and notices a permanent one.
#[windows::core::implement(IFileOperationProgressSink)]
struct RecycleSink {
    outcome: Arc<SinkOutcome>,
}

impl IFileOperationProgressSink_Impl for RecycleSink_Impl {
    fn StartOperations(&self) -> windows::core::Result<()> {
        Ok(())
    }

    fn FinishOperations(&self, _hrresult: HRESULT) -> windows::core::Result<()> {
        Ok(())
    }

    fn PreRenameItem(
        &self,
        _dwflags: u32,
        _psiitem: Ref<'_, IShellItem>,
        _psznewname: &windows::core::PCWSTR,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn PostRenameItem(
        &self,
        _dwflags: u32,
        _psiitem: Ref<'_, IShellItem>,
        _psznewname: &windows::core::PCWSTR,
        _hrrename: HRESULT,
        _psinewlycreated: Ref<'_, IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn PreMoveItem(
        &self,
        _dwflags: u32,
        _psiitem: Ref<'_, IShellItem>,
        _psidestinationfolder: Ref<'_, IShellItem>,
        _psznewname: &windows::core::PCWSTR,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn PostMoveItem(
        &self,
        _dwflags: u32,
        _psiitem: Ref<'_, IShellItem>,
        _psidestinationfolder: Ref<'_, IShellItem>,
        _psznewname: &windows::core::PCWSTR,
        _hrmove: HRESULT,
        _psinewlycreated: Ref<'_, IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn PreCopyItem(
        &self,
        _dwflags: u32,
        _psiitem: Ref<'_, IShellItem>,
        _psidestinationfolder: Ref<'_, IShellItem>,
        _psznewname: &windows::core::PCWSTR,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn PostCopyItem(
        &self,
        _dwflags: u32,
        _psiitem: Ref<'_, IShellItem>,
        _psidestinationfolder: Ref<'_, IShellItem>,
        _psznewname: &windows::core::PCWSTR,
        _hrcopy: HRESULT,
        _psinewlycreated: Ref<'_, IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn PreDeleteItem(
        &self,
        dwflags: u32,
        _psiitem: Ref<'_, IShellItem>,
    ) -> windows::core::Result<()> {
        if moves_to_recycle_bin(dwflags) {
            Ok(())
        } else {
            self.outcome.refused.store(true, Ordering::Relaxed);
            Err(windows::core::Error::from(E_ABORT))
        }
    }

    fn PostDeleteItem(
        &self,
        _dwflags: u32,
        _psiitem: Ref<'_, IShellItem>,
        hrdelete: HRESULT,
        psinewlycreated: Ref<'_, IShellItem>,
    ) -> windows::core::Result<()> {
        if deleted_permanently(hrdelete.is_ok(), !psinewlycreated.is_null()) {
            self.outcome.permanent.store(true, Ordering::Relaxed);
        }
        Ok(())
    }

    fn PreNewItem(
        &self,
        _dwflags: u32,
        _psidestinationfolder: Ref<'_, IShellItem>,
        _psznewname: &windows::core::PCWSTR,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn PostNewItem(
        &self,
        _dwflags: u32,
        _psidestinationfolder: Ref<'_, IShellItem>,
        _psznewname: &windows::core::PCWSTR,
        _psztemplatename: &windows::core::PCWSTR,
        _dwfileattributes: u32,
        _hrnew: HRESULT,
        _psinewitem: Ref<'_, IShellItem>,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn UpdateProgress(&self, _iworktotal: u32, _iworksofar: u32) -> windows::core::Result<()> {
        Ok(())
    }

    fn ResetTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }

    fn PauseTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }

    fn ResumeTimer(&self) -> windows::core::Result<()> {
        Ok(())
    }
}

/// Whether the shell passes `TSF_DELETE_RECYCLE_IF_POSSIBLE`, the only signal that the item goes to
/// the recycle bin. Without it the shell would delete the item permanently (D-141, D-142).
fn moves_to_recycle_bin(dwflags: u32) -> bool {
    (dwflags & TSF_DELETE_RECYCLE_IF_POSSIBLE.0.cast_unsigned()) != 0
}

/// Whether a successful delete produced no item in the recycle bin, so it deleted permanently.
fn deleted_permanently(succeeded: bool, recycled_copy_exists: bool) -> bool {
    succeeded && !recycled_copy_exists
}

/// Opens the folder that contains `path` without `FILE_SHARE_DELETE` (SECURITY.md 6).
///
/// The handle blocks renaming and replacing that folder and its ancestors until it is dropped.
fn pin_parent(path: &crate::NormalizedPath) -> Result<File, FsError> {
    let parent = parent_path(path)?;
    Ok(handle::open_pinned_dir(&parent)?)
}

/// Returns the folder above a path; a drive root is its own parent.
fn parent_path(path: &crate::NormalizedPath) -> Result<crate::NormalizedPath, FsError> {
    let text = path.as_str();
    let (parent, _) = text.rsplit_once('\\').ok_or(FsError::NotADirectory)?;
    let parent = if parent.len() == 2 {
        format!("{parent}\\")
    } else {
        parent.to_owned()
    };
    Ok(crate::NormalizedPath::parse(&parent)?)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_recycle_flag_is_required() {
        let recycle = TSF_DELETE_RECYCLE_IF_POSSIBLE.0.cast_unsigned();
        assert!(moves_to_recycle_bin(recycle));
        assert!(moves_to_recycle_bin(recycle | 0x0000_0001));
        assert!(!moves_to_recycle_bin(0));
        assert!(!moves_to_recycle_bin(0x0000_007F));
    }

    #[test]
    fn a_missing_copy_in_the_recycle_bin_means_permanent_delete() {
        assert!(deleted_permanently(true, false));
        assert!(!deleted_permanently(true, true));
        assert!(!deleted_permanently(false, false));
        assert!(!deleted_permanently(false, true));
    }

    #[test]
    fn an_item_that_moved_after_pinning_is_not_recycled() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("folder");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("file.txt"), "CONTENT").unwrap();
        let root = crate::RootHandle::open(
            &crate::NormalizedPath::parse(folder.to_str().unwrap()).unwrap(),
        )
        .unwrap();
        let file = root.scope("file.txt", crate::Links::Deny).unwrap();
        let moved = folder.join("moved.txt");

        let result = recycle_checked(&file, || {
            std::fs::rename(folder.join("file.txt"), &moved).unwrap();
        });
        assert!(result.is_err(), "{result:?}");
        assert!(moved.exists(), "the file must still be there");
        assert!(!folder.join("file.txt").exists());
    }

    #[test]
    fn the_pinned_parent_cannot_be_renamed() {
        let temp = tempfile::tempdir().unwrap();
        let folder = temp.path().join("folder");
        std::fs::create_dir(&folder).unwrap();
        std::fs::write(folder.join("file.txt"), "CONTENT").unwrap();
        let element =
            crate::NormalizedPath::parse(folder.join("file.txt").to_str().unwrap()).unwrap();

        let pinned = pin_parent(&element).unwrap();
        let renamed = temp.path().join("renamed");
        let error = std::fs::rename(&folder, &renamed).unwrap_err();
        assert!(
            matches!(error.raw_os_error(), Some(5 | 32)),
            "unexpected error: {error:?}"
        );
        drop(pinned);
        // Without the pinned handle the rename works, so the handle itself was the reason.
        std::fs::rename(&folder, &renamed).unwrap();
        assert!(renamed.join("file.txt").exists());
    }
}
