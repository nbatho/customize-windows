//! Win32 confirmation and information dialogs.
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    IDYES, MB_DEFBUTTON2, MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_YESNO, MessageBoxW,
};

use super::wide;

pub(super) fn confirm_warning(window: HWND, title: *const u16, body: &str) -> bool {
    let text = wide(body);
    // SAFETY: UTF-16 body buffer and static title stay live until MessageBoxW returns.
    unsafe {
        MessageBoxW(
            window,
            text.as_ptr(),
            title,
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
        ) == IDYES
    }
}

pub(super) fn show_details(window: HWND, title: *const u16, body: &str) {
    let text = wide(body);
    // SAFETY: UTF-16 body buffer and static title stay live until MessageBoxW returns.
    unsafe { MessageBoxW(window, text.as_ptr(), title, MB_OK | MB_ICONINFORMATION) };
}
