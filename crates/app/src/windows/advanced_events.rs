use std::cell::Cell;
use std::io;
use std::ptr::null_mut;
use std::rc::{Rc, Weak};

use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey, VK_F9,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::desktop::ADVANCED_RECHECK;

pub(super) const HOTKEY_ID: usize = 549;
pub(super) const RECHECK_TIMER: usize = 550;
pub(super) const FULLSCREEN_TIMER: usize = 551;
pub(super) const CHORD: &str = "Ctrl+Alt+Shift+F9";

thread_local! {
    static SHARED: Cell<Weak<Watch>> = const { Cell::new(Weak::new()) };
    static OWNER: Cell<HWND> = const { Cell::new(null_mut()) };
    static QUEUED: Cell<bool> = const { Cell::new(false) };
    static FULLSCREEN_PENDING: Cell<bool> = const { Cell::new(false) };
}

pub(super) struct Shortcut {
    window: HWND,
    registered: bool,
}

impl Shortcut {
    pub(super) fn register(window: HWND) -> io::Result<Self> {
        // SAFETY: window is owned by the calling window thread and ID is in
        // the application-defined range. MOD_NOREPEAT yields one toggle per press.
        if unsafe {
            RegisterHotKey(
                window,
                HOTKEY_ID as i32,
                MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT,
                u32::from(VK_F9),
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        Ok(Self {
            window,
            registered: true,
        })
    }

    pub(super) fn unregister(&mut self) -> io::Result<()> {
        if self.registered {
            // SAFETY: The same window thread is releasing its own registration.
            if unsafe { UnregisterHotKey(self.window, HOTKEY_ID as i32) } == 0 {
                return Err(io::Error::last_os_error());
            }
            self.registered = false;
        }
        Ok(())
    }
}

impl Drop for Shortcut {
    fn drop(&mut self) {
        let _ = self.unregister();
    }
}

pub(super) struct Watch {
    hooks: Vec<HWINEVENTHOOK>,
}

impl Watch {
    pub(super) fn start(window: HWND) -> io::Result<Rc<Self>> {
        // Auto-hide and adaptive appearance share the desktop message loop.
        // Only the last consumer tears down hooks and debounce timers.
        if let Some(watch) = SHARED.take().upgrade() {
            SHARED.set(Rc::downgrade(&watch));
            return Ok(watch);
        }
        let mut watch = Self { hooks: Vec::new() };
        for (start, end) in [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
            (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
            (EVENT_OBJECT_STATECHANGE, EVENT_OBJECT_STATECHANGE),
        ] {
            // SAFETY: OUTOFCONTEXT invokes the callback on the registering
            // thread, whose message loop and window outlive the handles.
            let handle = unsafe {
                SetWinEventHook(
                    start,
                    end,
                    null_mut(),
                    Some(on_event),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                )
            };
            if handle.is_null() {
                return Err(io::Error::last_os_error());
            }
            watch.hooks.push(handle);
        }
        OWNER.set(window);
        let watch = Rc::new(watch);
        SHARED.set(Rc::downgrade(&watch));
        Ok(watch)
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let window = OWNER.replace(null_mut());
        QUEUED.set(false);
        FULLSCREEN_PENDING.set(false);
        // SAFETY: These handles belong to the current window thread. Kill
        // only the timer reserved for its advanced Taskbar event callback.
        unsafe {
            if !window.is_null() {
                KillTimer(window, RECHECK_TIMER);
                KillTimer(window, FULLSCREEN_TIMER);
            }
            for hook in &self.hooks {
                UnhookWinEvent(*hook);
            }
        }
    }
}

unsafe extern "system" fn on_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _thread: u32,
    _time: u32,
) {
    if hwnd.is_null() || object != 0 || child != 0 {
        return;
    }
    // SAFETY: Ignore geometry and state for unrelated windows, including the
    // taskbar itself as it moves in response to auto-hide.
    if matches!(
        event,
        EVENT_OBJECT_LOCATIONCHANGE | EVENT_OBJECT_STATECHANGE
    ) && unsafe { GetForegroundWindow() } != hwnd
    {
        return;
    }
    let owner = OWNER.get();
    if !owner.is_null() && !QUEUED.replace(true) {
        // SAFETY: The owner is cleared before the watch or its window is destroyed.
        if unsafe { PostMessageW(owner, ADVANCED_RECHECK, 0, 0) } == 0 {
            QUEUED.set(false);
        }
    }
}

pub(super) fn debounce(window: HWND) -> bool {
    QUEUED.set(false);
    // SAFETY: The GUI thread owns the window and this reserved one-shot timer.
    unsafe { SetTimer(window, RECHECK_TIMER, 125, None) != 0 }
}

pub(super) fn fullscreen_pending() -> bool {
    FULLSCREEN_PENDING.get()
}

pub(super) fn allow_native_fullscreen(window: HWND) -> bool {
    if !fullscreen_pending() {
        // SAFETY: The watch owns this timer on the desktop window thread. It
        // starts once per burst so repeated location events cannot extend it.
        FULLSCREEN_PENDING.set(unsafe { SetTimer(window, FULLSCREEN_TIMER, 40, None) != 0 });
    }
    fullscreen_pending()
}

pub(super) fn finish_native_fullscreen_wait(window: HWND) -> bool {
    // SAFETY: Stop only the one-shot timer reserved by the active watch.
    unsafe { KillTimer(window, FULLSCREEN_TIMER) };
    FULLSCREEN_PENDING.replace(false)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Foreground {
    Ordinary,
    Window {
        hwnd: HWND,
        maximized: bool,
        fullscreen: bool,
        overlaps_taskbar: bool,
    },
    Taskbar {
        source_unavailable: bool,
    },
}

impl Foreground {
    pub(super) fn window(self) -> Option<HWND> {
        match self {
            Self::Window { hwnd, .. } => Some(hwnd),
            _ => None,
        }
    }
}

pub(super) fn foreground(
    owner: HWND,
    check_overlap: bool,
    fullscreen_only: bool,
    hidden_for: Option<HWND>,
) -> Foreground {
    // SAFETY: The reads do not reparent or activate any window.
    unsafe {
        let target = GetForegroundWindow();
        if target.is_null()
            || target == owner
            || IsIconic(target) != 0
            || IsWindowVisible(target) == 0
        {
            return Foreground::Ordinary;
        }
        let mut class = [0u16; 64];
        let length = GetClassNameW(target, class.as_mut_ptr(), class.len() as i32);
        let class = &class[..length.max(0) as usize];
        let is_class = |name: &str| name.encode_utf16().eq(class.iter().copied());
        if ["Shell_TrayWnd", "Shell_SecondaryTrayWnd"]
            .into_iter()
            .any(is_class)
        {
            return Foreground::Taskbar {
                source_unavailable: hidden_for
                    .is_some_and(|window| IsIconic(window) != 0 || IsWindowVisible(window) == 0),
            };
        }
        if ["Progman", "WorkerW"].into_iter().any(is_class) {
            return Foreground::Ordinary;
        }
        let fullscreen = super::reveal::is_fullscreen(target);
        if fullscreen_only && !fullscreen {
            return Foreground::Ordinary;
        }
        Foreground::Window {
            hwnd: target,
            maximized: IsZoomed(target) != 0,
            fullscreen,
            overlaps_taskbar: check_overlap && super::reveal::overlaps_taskbar(target),
        }
    }
}
