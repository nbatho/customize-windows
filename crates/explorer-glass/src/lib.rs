//! Draws glass from inside Explorer. The application loads this DLL into the
//! thread of one folder window at a time through a short-lived message hook.
//! Everything afterwards runs on that thread: subclass procedures on the frame
//! and its panes, and two import table entries that let a paint finish in
//! memory before it reaches the window. No Explorer code or file is modified.
//! The command bar is optional and goes through WinUI instead, see `bar`.
#![cfg(all(windows, target_arch = "x86_64"))]

mod bar;
mod canvas;
mod frame;
mod imports;
mod pane;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

use customize_windows_core::explorer_glass::{Command, MAGIC, MESSAGE};
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn message() -> u32 {
    static MESSAGE_ID: OnceLock<u32> = OnceLock::new();
    *MESSAGE_ID.get_or_init(|| {
        let name = wide(MESSAGE);
        // SAFETY: The terminated name outlives the call.
        unsafe { RegisterWindowMessageW(name.as_ptr()) }
    })
}

fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

// A panic must not cross into Explorer, where it would end the process. After
// the first one every entry point only forwards to the original code.
fn guard<T>(work: impl FnOnce() -> T) -> Option<T> {
    static BROKEN: AtomicBool = AtomicBool::new(false);
    guard_with(&BROKEN, work)
}

fn guard_with<T>(broken: &AtomicBool, work: impl FnOnce() -> T) -> Option<T> {
    if broken.load(Relaxed) {
        return None;
    }
    catch_unwind(AssertUnwindSafe(work))
        .inspect_err(|_| broken.store(true, Relaxed))
        .ok()
}

/// # Safety
/// Only for `SetWindowsHookExW` with `WH_CALLWNDPROC` on the thread that owns
/// the target frame. Windows passes a valid `CWPSTRUCT` for non-negative codes.
#[unsafe(no_mangle)]
#[allow(non_snake_case)]
pub unsafe extern "system" fn ExplorerGlassHook(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code >= 0 && lparam != 0 {
        // SAFETY: Guaranteed by the hook contract above, read only.
        let sent = unsafe { &*(lparam as *const CWPSTRUCT) };
        if sent.lParam == MAGIC
            && sent.message == message()
            && let Some(Command::Attach { tint, owner, bar }) = Command::decode(sent.wParam)
        {
            let target: HWND = sent.hwnd;
            guard(|| frame::attach(target, tint, owner, bar));
        }
    }
    // SAFETY: Forward the unchanged parameters. The handle is ignored.
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_panic_turns_every_entry_point_into_a_pass_through() {
        // This intentional panic must not disable parallel XAML callback tests.
        let broken = AtomicBool::new(false);
        assert_eq!(guard_with(&broken, || 1), Some(1));
        assert_eq!(
            guard_with(&broken, || -> i32 { panic!("expected by this test") }),
            None
        );
        assert_eq!(guard_with(&broken, || 1), None);
        assert_eq!(guard(|| 1), Some(1));
    }
}
