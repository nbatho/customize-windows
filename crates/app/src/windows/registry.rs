//! Shared Win32 Registry and system appearance helpers used across personalization adapters.
use std::io;
use std::mem::size_of;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RegDeleteKeyValueW,
    RegGetValueW, RegSetKeyValueW,
};
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETHIGHCONTRAST, SystemParametersInfoW};
use windows_sys::w;

const PERSONALIZE: *const u16 =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
const SHELL_ACCENT: *const u16 =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent");
const APPS_LIGHT_THEME: *const u16 = w!("AppsUseLightTheme");
const ACCENT_PALETTE: *const u16 = w!("AccentPalette");

pub(in crate::windows) fn system_dark() -> bool {
    read_dword(HKEY_CURRENT_USER, PERSONALIZE, w!("SystemUsesLightTheme"))
        .ok()
        .flatten()
        == Some(0)
}

pub(in crate::windows) fn apps_dark() -> bool {
    read_dword(HKEY_CURRENT_USER, PERSONALIZE, APPS_LIGHT_THEME)
        .ok()
        .flatten()
        == Some(0)
}

/// The accent ramp Windows keeps for the shell, or `None` when the value is
/// missing or unreadable. Callers that only tint a window treat either as
/// "use the built-in accent" instead of surfacing an error.
pub(in crate::windows) fn accent_ramp() -> Option<[u8; 32]> {
    let mut data = [0u8; 32];
    let mut bytes = data.len() as u32;
    // SAFETY: Static NUL-terminated names and exact binary buffer length.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            SHELL_ACCENT,
            ACCENT_PALETTE,
            RRF_RT_REG_BINARY,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    (status == ERROR_SUCCESS && bytes == data.len() as u32).then_some(data)
}

pub(in crate::windows) fn high_contrast() -> io::Result<bool> {
    let size = size_of::<HIGHCONTRASTW>() as u32;
    let mut contrast = HIGHCONTRASTW {
        cbSize: size,
        ..HIGHCONTRASTW::default()
    };
    // SAFETY: The structure and advertised byte size match. Only dwFlags is
    // read; User32 retains ownership of the optional scheme pointer.
    if unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            size,
            (&mut contrast as *mut HIGHCONTRASTW).cast(),
            0,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(contrast.dwFlags & HCF_HIGHCONTRASTON != 0)
}

pub(in crate::windows) fn registry_result(status: u32) -> io::Result<()> {
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(io::Error::from_raw_os_error(status as i32))
    }
}

pub(in crate::windows) fn read_dword(
    root: HKEY,
    path: *const u16,
    name: *const u16,
) -> io::Result<Option<u32>> {
    let mut data = 0u32;
    let mut bytes = size_of::<u32>() as u32;
    // SAFETY: All names are NUL-terminated UTF-16 buffers live through the call and the initialized
    // DWORD buffer has its exact byte size. The predefined root handle requires no close.
    let status = unsafe {
        RegGetValueW(
            root,
            path,
            name,
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut data as *mut u32).cast(),
            &mut bytes,
        )
    };
    if matches!(status, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
        return Ok(None);
    }
    registry_result(status)?;
    Ok(Some(data))
}

pub(in crate::windows) fn write_or_delete_dword(
    path: *const u16,
    name: *const u16,
    data: Option<u32>,
) -> io::Result<()> {
    // SAFETY: HKCU subkey and value names are live NUL-terminated UTF-16 buffers; when writing,
    // `data` lives for the synchronous Win32 call with exact REG_DWORD byte length.
    let status = unsafe {
        match data {
            None => {
                return match RegDeleteKeyValueW(HKEY_CURRENT_USER, path, name) {
                    ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(()),
                    status => registry_result(status),
                };
            }
            Some(value) => RegSetKeyValueW(
                HKEY_CURRENT_USER,
                path,
                name,
                REG_DWORD,
                (&value as *const u32).cast(),
                size_of::<u32>() as u32,
            ),
        }
    };
    registry_result(status)
}
