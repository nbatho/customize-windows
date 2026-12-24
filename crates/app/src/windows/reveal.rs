use std::io;
use std::mem::size_of;
use std::ptr::{null, null_mut};

use customize_windows_core::taskbar::{
    EdgeContact, Point, Rect, WindowsBuild, hidden_taskbar_at, hidden_taskbar_edge,
    taskbar_footprint,
};
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromPoint,
    MonitorFromWindow,
};
use windows_sys::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegGetValueW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_LBUTTON, VK_MBUTTON, VK_RBUTTON,
};
use windows_sys::Win32::UI::Input::{
    GetRegisteredRawInputDevices, RAWINPUTDEVICE, RIDEV_INPUTSINK, RIDEV_REMOVE,
    RegisterRawInputDevices,
};
use windows_sys::Win32::UI::Shell::{
    ABM_GETSTATE, ABM_GETTASKBARPOS, ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GA_ROOT, GWL_STYLE, GetAncestor, GetClassNameW,
    GetForegroundWindow, GetPhysicalCursorPos, GetWindowLongW, GetWindowRect,
    GetWindowThreadProcessId, IsZoomed, PostMessageW, WM_TIMER, WS_CAPTION, WindowFromPoint,
};
use windows_sys::w;

const TRAY_CLASS: *const u16 = w!("Shell_TrayWnd");
const SECONDARY_TRAY_CLASS: *const u16 = w!("Shell_SecondaryTrayWnd");
const CURRENT_VERSION: *const u16 = w!("SOFTWARE\\Microsoft\\Windows NT\\CurrentVersion");

pub fn windows_build() -> io::Result<WindowsBuild> {
    let mut name = [0u16; 24];
    let mut name_bytes = size_of::<[u16; 24]>() as u32;
    let mut revision = 0u32;
    let mut revision_bytes = size_of::<u32>() as u32;
    // SAFETY: All names are NUL-terminated and each registry buffer has its
    // matching byte capacity. The predefined HKEY requires no CloseHandle.
    let (build_result, revision_result) = unsafe {
        (
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                CURRENT_VERSION,
                w!("CurrentBuildNumber"),
                RRF_RT_REG_SZ,
                null_mut(),
                name.as_mut_ptr().cast(),
                &mut name_bytes,
            ),
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                CURRENT_VERSION,
                w!("UBR"),
                RRF_RT_REG_DWORD,
                null_mut(),
                (&mut revision as *mut u32).cast(),
                &mut revision_bytes,
            ),
        )
    };
    let status = if build_result != 0 {
        build_result
    } else {
        revision_result
    };
    if status != 0 {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    let end = name
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(name.len());
    let build = String::from_utf16_lossy(&name[..end])
        .parse()
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidData, "Invalid Windows build number"))?;
    Ok(WindowsBuild { build, revision })
}

pub fn taskbar() -> HWND {
    // SAFETY: This is a lookup with a NUL-terminated class name and no title filter.
    unsafe { FindWindowW(TRAY_CLASS, null()) }
}

pub fn auto_hide(tray: HWND) -> bool {
    if tray.is_null() {
        return false;
    }
    taskbar_state(tray) & ABS_AUTOHIDE as usize != 0
}

pub(super) fn taskbar_state(tray: HWND) -> usize {
    let mut info = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: tray,
        ..APPBARDATA::default()
    };
    // SAFETY: APPBARDATA is initialized, includes its size and is valid for the call.
    unsafe { SHAppBarMessage(ABM_GETSTATE, &mut info) }
}

fn window_rect(window: HWND) -> Option<Rect> {
    let mut bounds = RECT::default();
    // SAFETY: The caller passes a window handle from a current shell or foreground
    // lookup. GetWindowRect checks the handle and writes into initialized storage.
    (unsafe { GetWindowRect(window, &mut bounds) } != 0).then(|| from_rect(bounds))
}

fn from_rect(bounds: RECT) -> Rect {
    Rect {
        left: bounds.left,
        top: bounds.top,
        right: bounds.right,
        bottom: bounds.bottom,
    }
}

fn process_id(window: HWND) -> u32 {
    let mut process = 0;
    // SAFETY: process is a writable PID destination for the duration of the call.
    unsafe { GetWindowThreadProcessId(window, &mut process) };
    process
}

fn fullscreen_window(foreground: HWND, monitor: Rect, tray: HWND) -> bool {
    if foreground.is_null() || foreground == tray {
        return false;
    }
    let mut class = [0u16; 64];
    // SAFETY: The class buffer has the specified capacity.
    let length = unsafe { GetClassNameW(foreground, class.as_mut_ptr(), class.len() as i32) };
    let class = &class[..length.max(0) as usize];
    if [
        "Progman",
        "WorkerW",
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
    ]
    .iter()
    .any(|desktop| desktop.encode_utf16().eq(class.iter().copied()))
    {
        return false;
    }
    // A normal maximized window can fill the work area when auto-hide is on.
    // Keep it eligible. A borderless fullscreen window should retain focus.
    // SAFETY: These read the current window's maximized state and style.
    if unsafe {
        IsZoomed(foreground) != 0
            && (GetWindowLongW(foreground, GWL_STYLE) as u32 & WS_CAPTION) == WS_CAPTION
    } {
        return false;
    }
    window_rect(foreground).is_some_and(|bounds| bounds.covers(monitor))
}

pub(super) fn is_fullscreen(window: HWND) -> bool {
    window_monitor_bounds(window)
        .is_some_and(|monitor| fullscreen_window(window, monitor, taskbar()))
}

pub(super) fn fullscreen_already_covers_taskbar() -> bool {
    // SAFETY: This is a read of the active window on the current desktop.
    let target = unsafe { GetForegroundWindow() };
    let Some(monitor) = window_monitor_bounds(target) else {
        return false;
    };
    let tray = taskbar();
    if tray.is_null() || !fullscreen_window(target, monitor, tray) {
        return false;
    }
    let Some(area) = taskbar_area(monitor) else {
        return false;
    };
    let width = area.right - area.left;
    let height = area.bottom - area.top;
    let covers = [1, 2, 3].into_iter().all(|quarter| {
        let point = POINT {
            x: area.left + width * quarter / 4,
            y: area.top + height * quarter / 4,
        };
        // SAFETY: Hit-testing a screen point does not activate it. Query the
        // root only when hit-testing returned a window.
        let top = unsafe { WindowFromPoint(point) };
        !top.is_null() && unsafe { GetAncestor(top, GA_ROOT) } == target
    });
    // SAFETY: Reject a result sampled while the foreground window was changing.
    covers && unsafe { GetForegroundWindow() } == target
}

fn taskbar_area(monitor: Rect) -> Option<Rect> {
    let tray = taskbar();
    if tray.is_null() {
        return None;
    }
    let mut position = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: tray,
        ..APPBARDATA::default()
    };
    // SAFETY: The taskbar HWND is borrowed, and the sized AppBar structure is
    // writable until the position query returns.
    let primary = (unsafe { SHAppBarMessage(ABM_GETTASKBARPOS, &mut position) } != 0)
        .then(|| taskbar_footprint(monitor, from_rect(position.rc)))
        .flatten();
    let docked = |bar| taskbar_footprint(monitor, bar);
    primary.or_else(|| {
        matching_tray(tray, |bar| docked(bar).is_some())
            .and_then(window_rect)
            .and_then(docked)
    })
}

pub(super) fn overlaps_taskbar(window: HWND) -> bool {
    let Some(footprint) = window_monitor_bounds(window).and_then(taskbar_area) else {
        return false;
    };

    let mut frame = RECT::default();
    // SAFETY: This attribute writes exactly one RECT in physical pixels. The
    // visible frame excludes invisible resize borders that can cross the edge.
    let result = unsafe {
        DwmGetWindowAttribute(
            window,
            DWMWA_EXTENDED_FRAME_BOUNDS as u32,
            (&mut frame as *mut RECT).cast(),
            size_of::<RECT>() as u32,
        )
    };
    let frame = if result >= 0 {
        Some(from_rect(frame))
    } else {
        window_rect(window)
    };
    frame.is_some_and(|frame| frame.intersection(footprint).is_some())
}

#[cfg(test)]
#[test]
#[ignore = "requires interactive Explorer and isolated LOCALAPPDATA"]
fn dodge_keeps_the_same_footprint_during_native_auto_hide() {
    use super::taskbar_settings::{LockedSettings, Settings, temporary_auto_hide_saved};
    use customize_windows_core::taskbar_settings::{Setting, Value};

    assert_eq!(
        std::env::var_os("CUSTOMIZE_WINDOWS_TASKBAR_DODGE_QA_PROFILE"),
        std::env::var_os("LOCALAPPDATA"),
        "Pass the isolated test profile in both variables"
    );
    assert!(std::env::var_os("CUSTOMIZE_WINDOWS_TASKBAR_DODGE_QA_PROFILE").is_some());
    assert!(!temporary_auto_hide_saved().unwrap());
    let monitor = window_monitor_bounds(taskbar()).expect("interactive primary taskbar");
    let original_area = taskbar_area(monitor).expect("primary taskbar footprint");
    let settings = Settings::new(Some(windows_build().unwrap()));
    let original_value = settings.read(Setting::AutoHide).unwrap();
    let (locked, _) = LockedSettings::open(settings).unwrap();

    let applied = locked.adaptive_auto_hide(true);
    std::thread::sleep(std::time::Duration::from_millis(600));
    let hidden_value = settings.read(Setting::AutoHide);
    let hidden_area = taskbar_area(monitor);
    let restored = locked.adaptive_auto_hide(false);

    restored.unwrap();
    assert_eq!(settings.read(Setting::AutoHide).unwrap(), original_value);
    assert!(!temporary_auto_hide_saved().unwrap());
    applied.unwrap();
    assert_eq!(hidden_value.unwrap(), Value::On);
    assert_eq!(hidden_area, Some(original_area));
}

fn matching_tray(main: HWND, appears_here: impl Fn(Rect) -> bool) -> Option<HWND> {
    let owner = process_id(main);
    if owner == 0 {
        return None;
    }
    let matches = |window| window_rect(window).is_some_and(&appears_here);
    let mut selected = matches(main).then_some(main);
    let mut previous = null_mut();
    loop {
        // SAFETY: The two window handles are null or an immediately preceding
        // result from FindWindowExW; the class name is NUL-terminated.
        let secondary =
            unsafe { FindWindowExW(null_mut(), previous, SECONDARY_TRAY_CLASS, null()) };
        if secondary.is_null() || secondary == previous {
            break;
        }
        previous = secondary;
        if process_id(secondary) != owner || !matches(secondary) {
            continue;
        }
        if selected.replace(secondary).is_some() {
            return None;
        }
    }
    selected
}

fn monitor_bounds(monitor: HMONITOR) -> Option<Rect> {
    if monitor.is_null() {
        return None;
    }
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..MONITORINFO::default()
    };
    // SAFETY: The monitor came from Win32. info is sized and writable.
    (unsafe { GetMonitorInfoW(monitor, &mut info) } != 0).then(|| from_rect(info.rcMonitor))
}

fn register_mouse(target: HWND) -> io::Result<()> {
    let device = RAWINPUTDEVICE {
        usUsagePage: 1, // Generic Desktop Controls
        usUsage: 2,     // Mouse
        dwFlags: if target.is_null() {
            RIDEV_REMOVE
        } else {
            RIDEV_INPUTSINK
        },
        hwndTarget: target,
    };
    // SAFETY: This descriptor is fully initialized. RIDEV_REMOVE deliberately
    // pairs with NULL, and a non-null HWND comes from this process's window.
    if unsafe { RegisterRawInputDevices(&device, 1, size_of::<RAWINPUTDEVICE>() as u32) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub struct Reveal {
    contact: EdgeContact,
    registered: bool,
}

pub(super) fn verified_desktop_build(build: WindowsBuild) -> bool {
    // The desktop integration only enables the internal shell signal on the
    // exact revision with physical-input and disable/restore evidence.
    build
        == (WindowsBuild {
            build: 26300,
            revision: 9974,
        })
}

pub(super) fn mouse_target() -> io::Result<Option<HWND>> {
    let mut devices = [RAWINPUTDEVICE::default(); 4];
    let mut count = devices.len() as u32;
    // SAFETY: The array capacity and descriptor size match the in/out values.
    // This process has no other components that register mouse Raw Input.
    let copied = unsafe {
        GetRegisteredRawInputDevices(
            devices.as_mut_ptr(),
            &mut count,
            size_of::<RAWINPUTDEVICE>() as u32,
        )
    };
    if copied == u32::MAX {
        return Err(io::Error::last_os_error());
    }
    Ok(devices[..copied as usize]
        .iter()
        .find(|device| device.usUsagePage == 1 && device.usUsage == 2)
        .map(|device| device.hwndTarget))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attempt {
    NoContact,
    CursorUnavailable,
    MonitorUnavailable,
    Dragging,
    AutoHideUnavailable,
    Fullscreen,
    NoHiddenTaskbar,
    Posted,
}

fn request_reveal(
    foreground: HWND,
    monitor: Rect,
    matches: impl Fn(Rect) -> bool,
) -> io::Result<Attempt> {
    let tray = taskbar();
    if !auto_hide(tray) {
        return Ok(Attempt::AutoHideUnavailable);
    }
    if fullscreen_window(foreground, monitor, tray) {
        return Ok(Attempt::Fullscreen);
    }
    let Some(hidden) = matching_tray(tray, matches) else {
        return Ok(Attempt::NoHiddenTaskbar);
    };
    // The prototype uses this shell timer notification only on the selected lab build.
    // SAFETY: hidden is a just-discovered tray of the expected shell PID.
    // The payload is a timer ID and zero. PostMessageW applies normal UIPI.
    if unsafe { PostMessageW(hidden, WM_TIMER, 3, 0) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(Attempt::Posted)
}

pub fn after_switch(target: HWND) -> io::Result<Attempt> {
    // SAFETY: The queued HWND is opaque. Only the window still in the
    // foreground may request its monitor's taskbar. Never activate it here.
    if target.is_null() || unsafe { GetForegroundWindow() } != target {
        return Ok(Attempt::NoContact);
    }
    let Some(bounds) = window_monitor_bounds(target) else {
        return Ok(Attempt::MonitorUnavailable);
    };
    request_reveal(target, bounds, |bar| {
        hidden_taskbar_edge(bounds, bar).is_some()
    })
}

pub(super) fn hidden_after_minimize(window: HWND) -> bool {
    let Some(bounds) = window_monitor_bounds(window) else {
        return false;
    };
    let tray = taskbar();
    if !auto_hide(tray) {
        return false;
    }
    // SAFETY: Read the newly foreground window without changing its activation.
    let foreground = unsafe { GetForegroundWindow() };
    !fullscreen_window(foreground, bounds, tray)
        && matching_tray(tray, |bar| hidden_taskbar_edge(bounds, bar).is_some()).is_some()
}

fn window_monitor_bounds(window: HWND) -> Option<Rect> {
    if window.is_null() {
        return None;
    }
    // SAFETY: MonitorFromWindow checks the HWND without activating it. For a
    // minimized app it uses the window bounds before minimization.
    let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONULL) };
    monitor_bounds(monitor)
}

impl Reveal {
    pub fn start(window: HWND) -> io::Result<Self> {
        if window.is_null() || mouse_target()?.is_some() {
            return Err(io::Error::other(
                "Cần cửa sổ hợp lệ và đăng ký chuột chưa được sử dụng.",
            ));
        }
        register_mouse(window)?;
        let subscription = Self {
            contact: EdgeContact::default(),
            registered: true,
        };
        if mouse_target()? != Some(window) {
            return Err(io::Error::other("Windows chưa xác nhận đăng ký chuột."));
        }
        Ok(subscription)
    }

    pub(super) fn stop(&mut self) -> io::Result<()> {
        if !self.registered {
            return Ok(());
        }
        register_mouse(null_mut())?;
        if mouse_target()?.is_some() {
            return Err(io::Error::other("Windows chưa xác nhận gỡ đăng ký chuột."));
        }
        self.registered = false;
        Ok(())
    }

    pub fn reset_contact(&mut self) {
        self.contact.reset();
    }

    pub fn on_mouse(&mut self) -> io::Result<Attempt> {
        let mut cursor = POINT::default();
        // SAFETY: This process is per-monitor DPI aware. Win32 fills the output
        // point using physical screen coordinates.
        if unsafe { GetPhysicalCursorPos(&mut cursor) } == 0 {
            self.reset_contact();
            return Ok(Attempt::CursorUnavailable);
        }
        // SAFETY: The point is initialized. A null result can occur if displays
        // are currently being reconfigured.
        let monitor = unsafe { MonitorFromPoint(cursor, MONITOR_DEFAULTTONULL) };
        let Some(bounds) = monitor_bounds(monitor) else {
            self.reset_contact();
            return Ok(Attempt::MonitorUnavailable);
        };
        let point = Point {
            x: cursor.x,
            y: cursor.y,
        };
        if !self.contact.enter(monitor as isize, bounds.edges_at(point)) {
            return Ok(Attempt::NoContact);
        }

        // SAFETY: These calls only read the current pressed state of three mouse buttons.
        if [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON]
            .iter()
            .any(|key| unsafe { GetAsyncKeyState(i32::from(*key)) < 0 })
        {
            return Ok(Attempt::Dragging);
        }
        // SAFETY: Query the foreground HWND without activating any window.
        let foreground = unsafe { GetForegroundWindow() };
        request_reveal(foreground, bounds, |bar| {
            hidden_taskbar_at(bounds, bar, point)
        })
    }
}

impl Drop for Reveal {
    fn drop(&mut self) {
        if self.registered {
            let _ = register_mouse(null_mut());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fullscreen_guard_checks_only_the_target_monitor_and_excludes_the_tray() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP,
        };
        // SAFETY: STATIC is built in. This thread creates and destroys the
        // hidden popup, with no owner, menu, callback data or activation.
        let window = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                w!("STATIC"),
                null(),
                WS_POPUP,
                0,
                0,
                800,
                600,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            )
        };
        assert!(!window.is_null());
        // Feed the real HWND and synthetic monitor rectangles to the same
        // guard as Alt+Tab and fast reveal. Never send a request to Explorer.
        let bounds = window_rect(window).unwrap();
        let adjacent = Rect {
            left: bounds.right,
            right: bounds.right + 800,
            ..bounds
        };
        let partial = Rect {
            bottom: bounds.bottom + 1,
            ..bounds
        };
        let full = fullscreen_window(window, bounds, null_mut());
        let other = fullscreen_window(window, adjacent, null_mut());
        let short = fullscreen_window(window, partial, null_mut());
        let tray = fullscreen_window(window, bounds, window);
        // SAFETY: This is the hidden window created above on this thread.
        assert_ne!(unsafe { DestroyWindow(window) }, 0);
        assert!(full);
        assert!(!other && !short && !tray);
    }

    #[test]
    fn desktop_reveal_requires_the_verified_revision() {
        for (build, revision, supported) in [
            (26300, 9974, true),
            (26300, 9973, false),
            (26300, 9975, false),
            (26300, 10251, false),
            (26200, 9974, false),
        ] {
            assert_eq!(
                verified_desktop_build(WindowsBuild { build, revision }),
                supported
            );
        }
    }
}
