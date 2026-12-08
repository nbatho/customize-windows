use std::ffi::OsString;
use std::io;
use std::mem::size_of;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::ptr::null;

use windows_sys::Win32::Foundation::{HWND, MAX_PATH};
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Shell::{
    BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, SHBrowseForFolderW,
    SHGetPathFromIDListEx, ShellExecuteW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows_sys::w;

use crate::windows::live_wallpaper::dialog_com;

pub(super) const FILE: usize = 190;
pub(super) const FOLDER: usize = 191;
pub(super) const START: usize = 192;
pub(super) const STOP: usize = 193;
pub(super) const RECOVER: usize = 194;
pub(super) const SETTINGS: usize = 195;
pub(super) const FIRST_RULE: usize = 196;

pub(super) fn pick_file(owner: HWND) -> io::Result<Option<PathBuf>> {
    let mut path = [0u16; MAX_PATH as usize];
    let mut options = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: w!("Video và GIF\0*.mp4;*.m4v;*.mov;*.wmv;*.avi;*.gif\0"),
        nFilterIndex: 1,
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..OPENFILENAMEW::default()
    };
    // SAFETY: The HWND, filter and output buffer stay live throughout the dialog.
    if unsafe { GetOpenFileNameW(&mut options) } != 0 {
        return Ok(Some(as_path(&path)));
    }
    // SAFETY: This returns the owning thread's common dialog status.
    let error = unsafe { CommDlgExtendedError() };
    if error != 0 {
        return Err(io::Error::other(format!(
            "Không mở được hộp chọn tệp Windows ({error:#x})."
        )));
    }
    Ok(None)
}

pub(super) fn pick_folder(owner: HWND) -> io::Result<Option<PathBuf>> {
    let (_apartment, mut result) = dialog_com()?;
    let mut label = [0u16; MAX_PATH as usize];
    let options = BROWSEINFOW {
        hwndOwner: owner,
        lpszTitle: w!("Chọn thư mục ảnh cho hình nền động"),
        pszDisplayName: label.as_mut_ptr(),
        ulFlags: BIF_NEWDIALOGSTYLE | BIF_RETURNONLYFSDIRS,
        ..BROWSEINFOW::default()
    };
    // SAFETY: The STA and buffers stay alive, and result owns the returned PIDL.
    result.0 = unsafe { SHBrowseForFolderW(&options) };
    if result.0.is_null() {
        return Ok(None);
    }
    let mut path = [0u16; MAX_PATH as usize];
    // SAFETY: The PIDL is live and the buffer has the advertised UTF-16 capacity.
    if unsafe { SHGetPathFromIDListEx(result.0, path.as_mut_ptr(), path.len() as u32, 0) } == 0 {
        return Err(io::Error::other("Chọn thư mục ảnh trên ổ cục bộ."));
    }
    Ok(Some(as_path(&path)))
}

fn as_path(path: &[u16]) -> PathBuf {
    let end = path
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(path.len());
    PathBuf::from(OsString::from_wide(&path[..end]))
}

pub(super) fn open_settings(owner: HWND) -> io::Result<()> {
    // SAFETY: URI and verb are static strings. The Shell borrows the owner HWND.
    let result = unsafe {
        ShellExecuteW(
            owner,
            w!("open"),
            w!("ms-settings:personalization-background"),
            null(),
            null(),
            SW_SHOWNORMAL,
        )
    };
    if result as isize <= 32 {
        return Err(io::Error::other("Không mở được cài đặt hình nền Windows."));
    }
    Ok(())
}
