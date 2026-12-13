//! Shared Win32 Registry helpers used across personalization adapters.
use std::io;
use std::mem::size_of;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS};
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD, RegDeleteKeyValueW, RegGetValueW,
    RegSetKeyValueW,
};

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
    // SAFETY: All names are static NUL-terminated UTF-16 literals and the initialized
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
    // SAFETY: HKCU subkey and value names are static UTF-16 literals; when writing,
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
