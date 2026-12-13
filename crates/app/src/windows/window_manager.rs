//! Event-driven Win32 Smart Window Manager (Auto Resize/Center, Always on Top, Smart Maximize).
use std::cell::RefCell;
use std::collections::HashSet;
use std::fs;
use std::io;
use std::mem::size_of;
use std::path::PathBuf;
use std::ptr::null_mut;

use customize_windows_core::window_manager::{
    Config, Rect, WindowCandidate, compute_centered_rect, compute_smart_maximize_rect,
    decode_config, encode_config, should_manage,
};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow,
};
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EVENT_OBJECT_DESTROY, EVENT_OBJECT_SHOW, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetForegroundWindow,
    GetWindow, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId, HWND_NOTOPMOST,
    HWND_TOPMOST, IsIconic, IsWindow, IsWindowVisible, IsZoomed, OBJID_WINDOW, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, WS_CHILD, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_THICKFRAME,
};

use super::journal::{directory, write_verified};

const CONFIG_FILE: &str = "window-manager-v1.txt";
pub(super) const HOTKEY_ALWAYS_ON_TOP: i32 = 0x4357;
pub(super) const HOTKEY_SMART_MAXIMIZE: i32 = 0x4358;
const MAX_HANDLED_CACHE: usize = 512;

thread_local! {
    static RUNTIME: RefCell<Runtime> = RefCell::new(Runtime::default());
}

#[derive(Default)]
struct Runtime {
    config: Config,
    handled: HashSet<usize>,
    pinned: HashSet<usize>,
    managed_count: usize,
}

fn config_path() -> io::Result<PathBuf> {
    Ok(directory()?.join(CONFIG_FILE))
}

pub(super) fn load_config() -> Config {
    let Ok(path) = config_path() else {
        return Config::default();
    };
    match fs::read_to_string(path) {
        Ok(text) => decode_config(&text).unwrap_or_default(),
        Err(_) => Config::default(),
    }
}

pub(super) fn save_config(config: &Config) -> io::Result<()> {
    let dir = directory()?;
    fs::create_dir_all(&dir)?;
    let path = dir.join(CONFIG_FILE);
    let encoded = encode_config(config);
    write_verified(&path, encoded.as_bytes())
}

pub(super) struct Manager {
    owner: HWND,
    show_hook: HWINEVENTHOOK,
    destroy_hook: HWINEVENTHOOK,
    topmost_registered: bool,
    smart_max_registered: bool,
}

impl Manager {
    pub(super) fn new(owner: HWND, config: Config) -> Self {
        let mut manager = Self {
            owner,
            show_hook: null_mut(),
            destroy_hook: null_mut(),
            topmost_registered: false,
            smart_max_registered: false,
        };
        manager.apply(config);
        manager
    }

    pub(super) fn apply(&mut self, config: Config) -> String {
        let normalized = config.normalized();
        let mut warnings = Vec::new();

        if normalized.auto_resize_center {
            if self.show_hook.is_null() {
                // SAFETY: Out-of-context WinEvent hooks run on this UI thread's message loop
                // and are unhooked before the owner window is destroyed.
                self.show_hook = unsafe {
                    SetWinEventHook(
                        EVENT_OBJECT_SHOW,
                        EVENT_OBJECT_SHOW,
                        null_mut(),
                        Some(on_win_event),
                        0,
                        0,
                        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                    )
                };
                if self.show_hook.is_null() {
                    warnings.push("Không đăng ký được hook theo dõi cửa sổ mới.");
                }
            }
            if self.destroy_hook.is_null() && !self.show_hook.is_null() {
                // SAFETY: Same thread lifetime as `show_hook`.
                self.destroy_hook = unsafe {
                    SetWinEventHook(
                        EVENT_OBJECT_DESTROY,
                        EVENT_OBJECT_DESTROY,
                        null_mut(),
                        Some(on_win_event),
                        0,
                        0,
                        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                    )
                };
            }
        } else {
            self.unhook_events();
        }

        if normalized.always_on_top_hotkey {
            if !self.topmost_registered {
                // SAFETY: `self.owner` is the live desktop window receiving WM_HOTKEY.
                let ok = unsafe {
                    RegisterHotKey(
                        self.owner,
                        HOTKEY_ALWAYS_ON_TOP,
                        MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                        b'T' as u32,
                    )
                };
                if ok != 0 {
                    self.topmost_registered = true;
                } else {
                    warnings.push("Phím tắt Ctrl+Alt+T đang bị ứng dụng khác chiếm.");
                }
            }
        } else {
            self.unregister_topmost();
            unpin_all_managed();
        }

        if normalized.smart_maximize_hotkey {
            if !self.smart_max_registered {
                // SAFETY: `self.owner` is the live desktop window receiving WM_HOTKEY.
                let ok = unsafe {
                    RegisterHotKey(
                        self.owner,
                        HOTKEY_SMART_MAXIMIZE,
                        MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
                        b'M' as u32,
                    )
                };
                if ok != 0 {
                    self.smart_max_registered = true;
                } else {
                    warnings.push("Phím tắt Ctrl+Alt+M đang bị ứng dụng khác chiếm.");
                }
            }
        } else {
            self.unregister_smart_max();
        }

        RUNTIME.with(|cell| {
            let mut rt = cell.borrow_mut();
            rt.config = normalized;
            if !rt.config.auto_resize_center {
                rt.handled.clear();
            }
        });

        warnings.join(" ")
    }

    pub(super) fn handle_hotkey(&mut self, hotkey_id: i32) -> Option<String> {
        match hotkey_id {
            HOTKEY_ALWAYS_ON_TOP => Some(toggle_foreground_always_on_top()),
            HOTKEY_SMART_MAXIMIZE => Some(smart_maximize_foreground()),
            _ => None,
        }
    }

    pub(super) fn stats(&self) -> (usize, usize) {
        RUNTIME.with(|cell| {
            let rt = cell.borrow();
            (rt.managed_count, rt.pinned.len())
        })
    }

    pub(super) fn unpin_all(&mut self) {
        unpin_all_managed();
    }

    fn unhook_events(&mut self) {
        if !self.show_hook.is_null() {
            // SAFETY: Valid hook handle created on this UI thread.
            unsafe { UnhookWinEvent(self.show_hook) };
            self.show_hook = null_mut();
        }
        if !self.destroy_hook.is_null() {
            // SAFETY: Valid hook handle created on this UI thread.
            unsafe { UnhookWinEvent(self.destroy_hook) };
            self.destroy_hook = null_mut();
        }
    }

    fn unregister_topmost(&mut self) {
        if self.topmost_registered {
            // SAFETY: Unregisters hotkey owned by `self.owner`.
            unsafe { UnregisterHotKey(self.owner, HOTKEY_ALWAYS_ON_TOP) };
            self.topmost_registered = false;
        }
    }

    fn unregister_smart_max(&mut self) {
        if self.smart_max_registered {
            // SAFETY: Unregisters hotkey owned by `self.owner`.
            unsafe { UnregisterHotKey(self.owner, HOTKEY_SMART_MAXIMIZE) };
            self.smart_max_registered = false;
        }
    }
}

impl Drop for Manager {
    fn drop(&mut self) {
        self.unhook_events();
        self.unregister_topmost();
        self.unregister_smart_max();
        unpin_all_managed();
    }
}

unsafe extern "system" fn on_win_event(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    if hwnd.is_null() || id_object != OBJID_WINDOW || id_child != 0 {
        return;
    }
    let key = hwnd as usize;
    if event == EVENT_OBJECT_DESTROY {
        RUNTIME.with(|cell| {
            let mut rt = cell.borrow_mut();
            rt.handled.remove(&key);
            rt.pinned.remove(&key);
        });
        return;
    }
    if event != EVENT_OBJECT_SHOW {
        return;
    }

    let Some((work_area, target_rect)) = RUNTIME.with(|cell| {
        let rt = cell.borrow();
        if !rt.config.auto_resize_center || rt.handled.contains(&key) {
            return None;
        }
        let process_name = process_basename(hwnd);
        let (candidate, work_area) = inspect_window(hwnd, &process_name)?;
        if !should_manage(&candidate, &rt.config, &rt.handled) {
            return None;
        }
        let target = compute_centered_rect(work_area, &rt.config)?;
        Some((work_area, target))
    }) else {
        return;
    };

    let _ = work_area;
    // SAFETY: `hwnd` is a valid top-level window handle on the desktop; SWP_NOZORDER
    // and SWP_NOACTIVATE keep focus order untouched while applying the centered size.
    let ok = unsafe {
        SetWindowPos(
            hwnd,
            null_mut(),
            target_rect.left,
            target_rect.top,
            target_rect.width(),
            target_rect.height(),
            SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
    if ok != 0 {
        RUNTIME.with(|cell| {
            let mut rt = cell.borrow_mut();
            if rt.handled.len() >= MAX_HANDLED_CACHE {
                rt.handled.clear();
            }
            rt.handled.insert(key);
            rt.managed_count = rt.managed_count.saturating_add(1);
        });
    }
}

fn toggle_foreground_always_on_top() -> String {
    // SAFETY: Queries the active foreground window handle.
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return "Không có cửa sổ đang chọn để ghim trên cùng.".into();
    }
    // SAFETY: Reads extended window style of the live foreground window.
    let ex_style = unsafe { GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 };
    let is_topmost = ex_style & WS_EX_TOPMOST != 0;
    let insert_after = if is_topmost {
        HWND_NOTOPMOST
    } else {
        HWND_TOPMOST
    };
    // SAFETY: Changes only Z-order topmost state on the foreground window.
    let ok = unsafe {
        SetWindowPos(
            hwnd,
            insert_after,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        )
    };
    if ok == 0 {
        return "Không thể đổi trạng thái ghim trên cùng cho cửa sổ hiện tại.".into();
    }
    let key = hwnd as usize;
    RUNTIME.with(|cell| {
        let mut rt = cell.borrow_mut();
        if is_topmost {
            rt.pinned.remove(&key);
        } else {
            rt.pinned.insert(key);
        }
    });
    if is_topmost {
        "Đã gỡ ghim trên cùng cho cửa sổ hiện tại (Ctrl+Alt+T).".into()
    } else {
        "Đã ghim cửa sổ hiện tại luôn nổi trên cùng (Ctrl+Alt+T).".into()
    }
}

fn smart_maximize_foreground() -> String {
    // SAFETY: Queries the active foreground window handle.
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return "Không có cửa sổ đang chọn để mở rộng có lề.".into();
    }
    let process_name = process_basename(hwnd);
    let Some((candidate, work_area)) = inspect_window(hwnd, &process_name) else {
        return "Không đọc được vùng làm việc của cửa sổ hiện tại.".into();
    };
    if !candidate.resizable || candidate.popup_or_dialog || candidate.is_fullscreen() {
        return "Cửa sổ hiện tại không hỗ trợ mở rộng có lề.".into();
    }
    let gap_px = RUNTIME.with(|cell| cell.borrow().config.gap_px);
    let Some(target) = compute_smart_maximize_rect(work_area, gap_px) else {
        return "Vùng làm việc không hợp lệ.".into();
    };
    // SAFETY: Repositions the foreground resizable window inside the monitor work area.
    let ok = unsafe {
        SetWindowPos(
            hwnd,
            null_mut(),
            target.left,
            target.top,
            target.width(),
            target.height(),
            SWP_NOZORDER,
        )
    };
    if ok != 0 {
        RUNTIME.with(|cell| {
            cell.borrow_mut().handled.insert(hwnd as usize);
        });
        "Đã mở rộng cửa sổ hiện tại có lề an toàn (Ctrl+Alt+M).".into()
    } else {
        "Không thể thay đổi kích thước cửa sổ hiện tại.".into()
    }
}

fn unpin_all_managed() {
    let handles: Vec<usize> = RUNTIME.with(|cell| cell.borrow_mut().pinned.drain().collect());
    for raw in handles {
        let hwnd = raw as HWND;
        // SAFETY: Validates that the window still exists before clearing HWND_TOPMOST.
        unsafe {
            if IsWindow(hwnd) != 0 {
                SetWindowPos(
                    hwnd,
                    HWND_NOTOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }
}

fn inspect_window<'a>(hwnd: HWND, process_name: &'a str) -> Option<(WindowCandidate<'a>, Rect)> {
    // SAFETY: Queries geometry, styles, and monitor info for a live Win32 window handle.
    unsafe {
        if IsWindow(hwnd) == 0 {
            return None;
        }
        let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
        let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        if style & WS_CHILD != 0 {
            return None;
        }
        let mut rect = RECT::default();
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return None;
        }
        let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
        if monitor.is_null() {
            return None;
        }
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..MONITORINFO::default()
        };
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        let work_area = Rect::new(
            info.rcWork.left,
            info.rcWork.top,
            info.rcWork.right,
            info.rcWork.bottom,
        );
        let monitor_rect = Rect::new(
            info.rcMonitor.left,
            info.rcMonitor.top,
            info.rcMonitor.right,
            info.rcMonitor.bottom,
        );
        let candidate = WindowCandidate {
            hwnd: hwnd as usize,
            visible: IsWindowVisible(hwnd) != 0,
            minimized: IsIconic(hwnd) != 0,
            maximized: IsZoomed(hwnd) != 0,
            resizable: style & WS_THICKFRAME != 0,
            popup_or_dialog: style & WS_POPUP != 0,
            tool_window: ex_style & WS_EX_TOOLWINDOW != 0,
            has_owner: !GetWindow(hwnd, GW_OWNER).is_null(),
            rect: Rect::new(rect.left, rect.top, rect.right, rect.bottom),
            monitor_rect,
            process_name,
        };
        Some((candidate, work_area))
    }
}

fn process_basename(hwnd: HWND) -> String {
    let mut pid = 0u32;
    // SAFETY: Queries process ID and opens a limited-query handle closed immediately after read.
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return String::new();
        }
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if process.is_null() {
            return String::new();
        }
        let mut buffer = [0u16; 260];
        let mut len = buffer.len() as u32;
        let ok = QueryFullProcessImageNameW(process, 0, buffer.as_mut_ptr(), &mut len);
        CloseHandle(process);
        if ok == 0 || len == 0 {
            return String::new();
        }
        let full = String::from_utf16_lossy(&buffer[..len as usize]);
        full.rsplit(['\\', '/']).next().unwrap_or("").to_string()
    }
}
