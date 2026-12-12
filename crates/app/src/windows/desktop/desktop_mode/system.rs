use std::mem::size_of;
use std::ptr::null_mut;

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows_sys::Win32::Graphics::Gdi::HDC;
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::SystemInformation::{
    GetLocalTime, GlobalMemoryStatusEx, MEMORYSTATUSEX,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcessId, GetSystemTimes};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::BOOL;

pub(super) const WINDOW_LIMIT: usize = 3;

#[derive(Clone, PartialEq, Eq)]
pub(super) struct AppWindow {
    pub window: HWND,
    process: u32,
    pub caption: String,
    pub active: bool,
}

struct WindowScan {
    own_process: u32,
    foreground: HWND,
    windows: Vec<AppWindow>,
}

pub(super) fn app_windows() -> Vec<AppWindow> {
    // SAFETY: Win32 provides the foreground HWND and the callback runs synchronously
    // while this stack-owned context is valid on the calling UI thread.
    unsafe {
        let mut scan = WindowScan {
            own_process: GetCurrentProcessId(),
            foreground: GetForegroundWindow(),
            windows: Vec::with_capacity(WINDOW_LIMIT),
        };
        EnumWindows(
            Some(collect_window),
            (&mut scan as *mut WindowScan) as LPARAM,
        );
        scan.windows
    }
}

unsafe extern "system" fn collect_window(window: HWND, state: LPARAM) -> BOOL {
    // SAFETY: app_windows supplies its own WindowScan to this synchronous callback.
    let scan = unsafe { &mut *(state as *mut WindowScan) };
    let mut process = 0;
    let mut cloaked = 0u32;
    let mut caption = [0u16; 128];
    // SAFETY: All output buffers are live and sized for their respective Win32 calls.
    // Each queried HWND comes from EnumWindows and can disappear between calls.
    let len = unsafe {
        if IsWindowVisible(window) == 0 || GetWindowLongW(window, GWL_STYLE) as u32 & WS_CHILD != 0
        {
            return 1;
        }
        let style = GetWindowLongW(window, GWL_EXSTYLE) as u32;
        if style & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) != 0
            || (style & WS_EX_APPWINDOW == 0 && !GetWindow(window, GW_OWNER).is_null())
            || GetWindowThreadProcessId(window, &mut process) == 0
            || process == scan.own_process
            || (DwmGetWindowAttribute(
                window,
                DWMWA_CLOAKED as u32,
                (&mut cloaked as *mut u32).cast(),
                size_of::<u32>() as u32,
            ) >= 0
                && cloaked != 0)
        {
            return 1;
        }
        GetWindowTextW(window, caption.as_mut_ptr(), caption.len() as i32)
    };
    if len <= 0 {
        return 1;
    }
    let active = window == scan.foreground;
    if let Some(existing) = scan.windows.iter().position(|item| item.process == process) {
        if !active {
            return 1;
        }
        scan.windows.remove(existing);
    } else if scan.windows.len() == WINDOW_LIMIT {
        if !active {
            return 1;
        }
        scan.windows.pop();
    }
    let item = AppWindow {
        window,
        process,
        caption: String::from_utf16_lossy(&caption[..len as usize]),
        active,
    };
    if active {
        scan.windows.insert(0, item);
    } else {
        scan.windows.push(item);
    }
    1
}

impl AppWindow {
    fn still_exists(&self) -> bool {
        let mut process = 0;
        // SAFETY: This only queries the HWND and writes one process ID to our stack.
        (unsafe { GetWindowThreadProcessId(self.window, &mut process) } != 0)
            && process == self.process
    }

    pub fn activate(&self) {
        if self.still_exists() {
            // SAFETY: Activation is in response to the user's click. ShowWindowAsync
            // posts to a minimized window's owner without waiting on its GUI thread.
            unsafe {
                if IsIconic(self.window) != 0 {
                    ShowWindowAsync(self.window, SW_RESTORE);
                }
                SetForegroundWindow(self.window);
            }
        }
    }

    pub fn draw_icon(&self, dc: HDC, x: i32, y: i32, size: i32) {
        // SAFETY: The caller supplies its paint DC. Class and default icons are borrowed
        // from User32 or the window class and are never deleted by this code.
        unsafe {
            let mut icon = null_mut();
            if self.still_exists() {
                icon = GetClassLongPtrW(self.window, GCLP_HICONSM) as HICON;
                if icon.is_null() {
                    icon = GetClassLongPtrW(self.window, GCLP_HICON) as HICON;
                }
            }
            if icon.is_null() {
                icon = LoadIconW(null_mut(), IDI_APPLICATION);
            }
            if !icon.is_null() {
                DrawIconEx(dc, x, y, icon, size, size, 0, null_mut(), DI_NORMAL);
            }
        }
    }
}

pub(super) fn battery() -> Option<u8> {
    let mut status: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    // SAFETY: status is writable for the duration of GetSystemPowerStatus.
    (unsafe { GetSystemPowerStatus(&mut status) } != 0
        && status.BatteryFlag != 255
        && status.BatteryFlag & 128 == 0
        && status.BatteryLifePercent <= 100)
        .then_some(status.BatteryLifePercent)
}

pub(super) fn local_date() -> SYSTEMTIME {
    let mut time = SYSTEMTIME::default();
    // SAFETY: GetLocalTime writes a SYSTEMTIME to this live output buffer.
    unsafe { GetLocalTime(&mut time) };
    time
}

#[derive(Default)]
pub(super) struct Usage {
    previous_cpu: Option<(u64, u64)>,
    pub cpu: Option<u8>,
    pub memory: Option<(u64, u64)>,
}

impl Usage {
    pub fn refresh(&mut self) {
        let [mut idle, mut kernel, mut user] = [FILETIME::default(); 3];
        let ticks = |t: FILETIME| u64::from(t.dwHighDateTime) << 32 | u64::from(t.dwLowDateTime);
        // SAFETY: GetSystemTimes writes to three separate live FILETIME buffers.
        if unsafe { GetSystemTimes(&mut idle, &mut kernel, &mut user) } != 0 {
            let (idle, total) = (ticks(idle), ticks(kernel).saturating_add(ticks(user)));
            self.cpu = self.previous_cpu.and_then(|(before_idle, before_total)| {
                let span = total.checked_sub(before_total)?;
                let busy = span.saturating_sub(idle.saturating_sub(before_idle));
                (span != 0).then(|| (busy.saturating_mul(100) / span) as u8)
            });
            self.previous_cpu = Some((idle, total));
        } else {
            self.cpu = None;
            self.previous_cpu = None;
        }
        // SAFETY: All-zero MEMORYSTATUSEX is a valid initial output buffer. The API
        // reads the size field and fills the remaining fields on success.
        let mut memory: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
        memory.dwLength = size_of::<MEMORYSTATUSEX>() as u32;
        self.memory = (unsafe { GlobalMemoryStatusEx(&mut memory) } != 0
            && memory.ullTotalPhys != 0)
            .then(|| {
                (
                    memory.ullTotalPhys.saturating_sub(memory.ullAvailPhys),
                    memory.ullTotalPhys,
                )
            });
    }
}
