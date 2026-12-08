use std::cell::Cell;
use std::io;
use std::mem::size_of;
use std::ptr::null_mut;

use customize_windows_core::live_wallpaper::{Rect, Rule, Rules, covered};
use windows_sys::Win32::Foundation::{HWND, LPARAM, RECT};
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Power::*;
use windows_sys::Win32::System::RemoteDesktop::*;
use windows_sys::Win32::System::StationsAndDesktops::*;
use windows_sys::Win32::System::SystemServices::{
    GUID_ACDC_POWER_SOURCE, GUID_POWER_SAVING_STATUS,
};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::BOOL;

use crate::windows::desktop::LIVE_RECHECK;

thread_local! {
    static TARGET: Cell<HWND> = const { Cell::new(null_mut()) };
    static POSTED: Cell<bool> = const { Cell::new(false) };
}

pub(super) struct Signals {
    window: HWND,
    hooks: Vec<HWINEVENTHOOK>,
    power: Vec<HPOWERNOTIFY>,
    sessions: bool,
}

impl Signals {
    pub(super) fn start(window: HWND) -> io::Result<Self> {
        let mut signals = Self {
            window,
            hooks: Vec::new(),
            power: Vec::new(),
            sessions: false,
        };
        // SAFETY: window belongs to the registering GUI thread and remains
        // valid until Signals is dropped.
        unsafe {
            if WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION) == 0 {
                return Err(io::Error::last_os_error());
            }
            signals.sessions = true;
            for guid in [&GUID_ACDC_POWER_SOURCE, &GUID_POWER_SAVING_STATUS] {
                let handle =
                    RegisterPowerSettingNotification(window, guid, DEVICE_NOTIFY_WINDOW_HANDLE);
                if handle == 0 {
                    return Err(io::Error::last_os_error());
                }
                signals.power.push(handle);
            }
            for (first, last) in [
                (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
                (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
                (EVENT_SYSTEM_DESKTOPSWITCH, EVENT_SYSTEM_DESKTOPSWITCH),
                (EVENT_OBJECT_SHOW, EVENT_OBJECT_HIDE),
                (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
            ] {
                let handle = SetWinEventHook(
                    first,
                    last,
                    null_mut(),
                    Some(event),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                );
                if handle.is_null() {
                    return Err(io::Error::last_os_error());
                }
                signals.hooks.push(handle);
            }
        }
        TARGET.set(window);
        Ok(signals)
    }
}

impl Drop for Signals {
    fn drop(&mut self) {
        TARGET.set(null_mut());
        POSTED.set(false);
        // SAFETY: Each handle is owned by self and unregisters on the GUI thread.
        unsafe {
            for handle in &self.hooks {
                UnhookWinEvent(*handle);
            }
            for handle in &self.power {
                UnregisterPowerSettingNotification(*handle);
            }
            if self.sessions {
                WTSUnRegisterSessionNotification(self.window);
            }
        }
    }
}

pub(super) fn acknowledge() {
    POSTED.set(false);
}

unsafe extern "system" fn event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _tid: u32,
    _time: u32,
) {
    if matches!(
        event,
        EVENT_OBJECT_SHOW | EVENT_OBJECT_HIDE | EVENT_OBJECT_LOCATIONCHANGE
    ) {
        if hwnd.is_null() || object != 0 || child != 0 {
            return;
        }
        // SAFETY: Restrict potentially high-volume events to top-level windows,
        // and geometry changes to the current foreground window.
        unsafe {
            if GetAncestor(hwnd, GA_ROOT) != hwnd
                || (event == EVENT_OBJECT_LOCATIONCHANGE && GetForegroundWindow() != hwnd)
            {
                return;
            }
        }
    }
    let window = TARGET.get();
    if !window.is_null() && !POSTED.replace(true) {
        // SAFETY: TARGET is cleared synchronously before the owning window is destroyed.
        if unsafe { PostMessageW(window, LIVE_RECHECK, 0, 0) } == 0 {
            POSTED.set(false);
        }
    }
}

pub(super) fn reason(rules: Rules) -> Option<Rule> {
    let mut power = SYSTEM_POWER_STATUS::default();
    let has_power = if rules.enabled(Rule::Battery) || rules.enabled(Rule::Saver) {
        // SAFETY: GetSystemPowerStatus fills this live output structure.
        unsafe { GetSystemPowerStatus(&mut power) != 0 }
    } else {
        false
    };
    // Check cheap and session-level rules before enumerating visible windows.
    let order = [
        Rule::Locked,
        Rule::Remote,
        Rule::Battery,
        Rule::Saver,
        Rule::Exclusive,
        Rule::Fullscreen,
        Rule::Covered,
    ];
    order
        .into_iter()
        .filter(|&rule| rules.enabled(rule))
        .find(|rule| match rule {
            Rule::Locked => locked(),
            Rule::Remote => remote(),
            Rule::Battery => has_power && power.ACLineStatus == 0 && power.BatteryFlag & 128 == 0,
            Rule::Saver => has_power && power.SystemStatusFlag != 0,
            Rule::Fullscreen => super::super::reveal::foreground_fullscreen(),
            Rule::Exclusive => {
                let mut state = 0;
                // SAFETY: The shell writes a QUERY_USER_NOTIFICATION_STATE into state.
                (unsafe { SHQueryUserNotificationState(&mut state) }) >= 0
                    && state == QUNS_RUNNING_D3D_FULL_SCREEN
            }
            Rule::Covered => desktop_covered(),
        })
}

fn locked() -> bool {
    let mut name = [0u16; 128];
    // SAFETY: This handle has no inheritance and is closed after the size-bounded query.
    unsafe {
        let input = OpenInputDesktop(0, 0, DESKTOP_READOBJECTS);
        if input.is_null() {
            return true;
        }
        let result = GetUserObjectInformationW(
            input,
            UOI_NAME,
            name.as_mut_ptr().cast(),
            size_of::<[u16; 128]>() as u32,
            null_mut(),
        );
        CloseDesktop(input);
        if result == 0 {
            return true;
        }
    }
    let end = name
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(name.len());
    !String::from_utf16_lossy(&name[..end]).eq_ignore_ascii_case("Default")
}

fn remote() -> bool {
    // SAFETY: SM_REMOTESESSION is a read-only metric for this process's session.
    if unsafe { GetSystemMetrics(SM_REMOTESESSION) } != 0 {
        return true;
    }
    let mut buffer = null_mut();
    let mut bytes = 0;
    // SAFETY: WTS returns an allocated USHORT for the requested protocol.
    unsafe {
        if WTSQuerySessionInformationW(
            WTS_CURRENT_SERVER_HANDLE,
            WTS_CURRENT_SESSION,
            WTSClientProtocolType,
            &mut buffer,
            &mut bytes,
        ) == 0
        {
            return false;
        }
        let remote = !buffer.is_null() && bytes >= 2 && *buffer != 0;
        WTSFreeMemory(buffer.cast());
        remote
    }
}

fn rect(value: RECT) -> Rect {
    Rect {
        left: value.left,
        top: value.top,
        right: value.right,
        bottom: value.bottom,
    }
}

fn desktop_covered() -> bool {
    let mut windows = Vec::<Rect>::new();
    let mut monitors = Vec::<Rect>::new();
    // SAFETY: Both enumerations run synchronously with a pointer to the
    // corresponding Vec, and do not retain the callbacks or pointers.
    let complete = unsafe {
        EnumWindows(
            Some(window_rect),
            (&mut windows as *mut Vec<Rect>) as LPARAM,
        ) != 0
            && EnumDisplayMonitors(
                null_mut(),
                std::ptr::null(),
                Some(monitor_rect),
                (&mut monitors as *mut Vec<Rect>) as LPARAM,
            ) != 0
    };
    complete && !monitors.is_empty() && monitors.iter().all(|&area| covered(area, &windows))
}

unsafe extern "system" fn window_rect(hwnd: HWND, data: LPARAM) -> BOOL {
    // SAFETY: All HWND queries are read-only. The pointers are writable local outputs.
    unsafe {
        if IsWindowVisible(hwnd) == 0
            || IsIconic(hwnd) != 0
            || hwnd == GetShellWindow()
            || GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 & (WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) != 0
        {
            return 1;
        }
        let mut class = [0u16; 48];
        let len = GetClassNameW(hwnd, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
        if [
            "Progman",
            "WorkerW",
            "Shell_TrayWnd",
            "Shell_SecondaryTrayWnd",
        ]
        .iter()
        .any(|name| name.encode_utf16().eq(class[..len].iter().copied()))
        {
            return 1;
        }
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED as u32,
            (&mut cloaked as *mut u32).cast(),
            4,
        );
        if cloaked != 0 {
            return 1;
        }
        let mut bounds = RECT::default();
        if DwmGetWindowAttribute(
            hwnd,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            (&mut bounds as *mut RECT).cast(),
            size_of::<RECT>() as u32,
        ) >= 0
        {
            let output = &mut *(data as *mut Vec<Rect>);
            if output.len() == 256 {
                return 0;
            }
            output.push(rect(bounds));
        }
    }
    1
}

unsafe extern "system" fn monitor_rect(
    monitor: HMONITOR,
    _dc: HDC,
    _rect: *mut RECT,
    data: LPARAM,
) -> BOOL {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..MONITORINFO::default()
    };
    // SAFETY: monitor and data are supplied by our synchronous enumeration.
    unsafe {
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return 0;
        }
        (&mut *(data as *mut Vec<Rect>)).push(rect(info.rcWork));
    }
    1
}
