//! Shared Windows shell notification helpers.
use std::ptr::{null, null_mut};

use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    HWND_BROADCAST, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_SETTINGCHANGE,
};

pub(in crate::windows) fn notify_shell(section: *const u16) {
    // SAFETY: All callers pass a static, NUL-terminated UTF-16 section name.
    // Transactions run on worker threads so listeners can be waited on safely.
    unsafe {
        SendMessageTimeoutW(
            HWND_BROADCAST,
            WM_SETTINGCHANGE,
            0,
            section as isize,
            SMTO_ABORTIFHUNG,
            100,
            null_mut(),
        );
    }
}

pub(in crate::windows) fn notify_associations_changed() {
    // SAFETY: Null pointers are valid for SHCNE_ASSOCCHANGED with SHCNF_IDLIST.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, null(), null()) };
}
