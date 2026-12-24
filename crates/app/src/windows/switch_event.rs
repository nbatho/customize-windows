use std::cell::Cell;
use std::io;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EVENT_SYSTEM_SWITCHEND, GetForegroundWindow, PostMessageW, WINEVENT_OUTOFCONTEXT, WM_APP,
};

pub(super) const SWITCH_COMPLETE: u32 = WM_APP + 7;

#[derive(Clone, Copy)]
struct Route {
    hook: HWINEVENTHOOK,
    window: HWND,
    generation: usize,
}

thread_local! {
    static ROUTE: Cell<Option<Route>> = const { Cell::new(None) };
    static GENERATION: Cell<usize> = const { Cell::new(0) };
}

pub(super) struct SwitchEvent(Route);

impl SwitchEvent {
    pub(super) fn start(window: HWND) -> io::Result<Self> {
        if ROUTE.get().is_some() {
            return Err(io::Error::other("Đã theo dõi Alt+Tab trên luồng này."));
        }
        // SAFETY: The callback uses the WinEvent ABI. OUTOFCONTEXT delivers
        // callbacks on the registering GUI thread, which owns the live HWND.
        let hook = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_SWITCHEND,
                EVENT_SYSTEM_SWITCHEND,
                null_mut(),
                Some(on_switch_end),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if hook.is_null() {
            return Err(io::Error::last_os_error());
        }
        let generation = GENERATION.get().wrapping_add(1);
        GENERATION.set(generation);
        let route = Route {
            hook,
            window,
            generation,
        };
        ROUTE.set(Some(route));
        Ok(Self(route))
    }

    pub(super) fn accepts(&self, generation: usize) -> bool {
        // Ignore events already queued by a subscription that was turned off.
        self.0.generation == generation
    }
}

impl Drop for SwitchEvent {
    fn drop(&mut self) {
        ROUTE.set(None);
        // SAFETY: The non-null handle is owned by this subscription and is
        // unhooked on the registering GUI thread before its window is destroyed.
        unsafe { UnhookWinEvent(self.0.hook) };
    }
}

unsafe extern "system" fn on_switch_end(
    hook: HWINEVENTHOOK,
    event: u32,
    target: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if event != EVENT_SYSTEM_SWITCHEND {
        return;
    }
    if let Some(route) = ROUTE.get().filter(|route| route.hook == hook) {
        // A switch notification may omit the target. Capture the foreground
        // now, then recheck it when the GUI thread processes the message.
        let target = if target.is_null() {
            // SAFETY: This reads a borrowed HWND without changing activation.
            unsafe { GetForegroundWindow() }
        } else {
            target
        };
        if target.is_null() {
            return;
        }
        // SAFETY: The route points to the owning thread's live window. Pass
        // the opaque target handle by value and leave shell work to the receiver.
        unsafe {
            PostMessageW(
                route.window,
                SWITCH_COMPLETE,
                route.generation,
                target as isize,
            )
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::null;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, HWND_MESSAGE, MSG, PM_REMOVE, PeekMessageW,
    };
    use windows_sys::w;

    struct MessageWindow(HWND);

    impl Drop for MessageWindow {
        fn drop(&mut self) {
            // SAFETY: The test created this window on the same thread.
            unsafe { DestroyWindow(self.0) };
        }
    }

    #[test]
    fn queued_event_from_a_disabled_subscription_is_ignored_after_reenabling() -> io::Result<()> {
        // SAFETY: STATIC is a built-in class and HWND_MESSAGE creates a
        // message-only window on this test thread without activating it.
        let window = unsafe {
            CreateWindowExW(
                0,
                w!("STATIC"),
                null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                null_mut(),
                null(),
            )
        };
        if window.is_null() {
            return Err(io::Error::last_os_error());
        }
        let window = MessageWindow(window);
        let first = SwitchEvent::start(window.0)?;
        assert!(SwitchEvent::start(window.0).is_err());
        // SAFETY: The callback is invoked synchronously with the registered
        // hook and owned window to queue a test event without switching apps.
        unsafe { on_switch_end(first.0.hook, EVENT_SYSTEM_SWITCHEND, window.0, 0, 0, 0, 0) };
        drop(first);
        assert!(ROUTE.get().is_none());
        let second = SwitchEvent::start(window.0)?;
        let mut message = MSG::default();
        // SAFETY: This buffer and HWND belong to the calling test thread.
        assert_ne!(
            unsafe {
                PeekMessageW(
                    &mut message,
                    window.0,
                    SWITCH_COMPLETE,
                    SWITCH_COMPLETE,
                    PM_REMOVE,
                )
            },
            0
        );
        assert_eq!(message.lParam as HWND, window.0);
        assert!(!second.accepts(message.wParam));
        assert!(second.accepts(second.0.generation));
        let route = second.0;
        drop(second);
        assert!(ROUTE.get().is_none());
        // SAFETY: A late notification uses the old handle as an opaque value.
        // The callback must not queue work once the route has been removed.
        unsafe { on_switch_end(route.hook, EVENT_SYSTEM_SWITCHEND, window.0, 0, 0, 0, 0) };
        // SAFETY: message and the message-only window are still live on this thread.
        let queued = unsafe {
            PeekMessageW(
                &mut message,
                window.0,
                SWITCH_COMPLETE,
                SWITCH_COMPLETE,
                PM_REMOVE,
            )
        };
        assert_eq!(queued, 0);
        Ok(())
    }
}
