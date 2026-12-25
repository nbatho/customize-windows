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
    EVENT_OBJECT_CREATE, EVENT_OBJECT_DESTROY, EVENT_OBJECT_SHOW, GW_OWNER, GWL_EXSTYLE, GWL_STYLE,
    GetForegroundWindow, GetWindow, GetWindowLongW, GetWindowRect, GetWindowThreadProcessId,
    HWND_NOTOPMOST, HWND_TOPMOST, IsIconic, IsWindow, IsWindowVisible, IsZoomed, OBJID_WINDOW,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, WS_CHILD, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_THICKFRAME,
};

use super::journal::{directory, write_verified};

pub(super) mod opacity;

const CONFIG_FILE: &str = "window-manager-v1.txt";
pub(super) const HOTKEY_ALWAYS_ON_TOP: i32 = 0x4357;
pub(super) const HOTKEY_SMART_MAXIMIZE: i32 = 0x4358;
const MAX_PENDING_WINDOWS: usize = 512;

thread_local! {
    static RUNTIME: RefCell<Runtime> = RefCell::new(Runtime::default());
}

#[derive(Default)]
struct Runtime {
    config: Config,
    pending_windows: HashSet<usize>,
    pinned: HashSet<usize>,
    managed_count: usize,
}

impl Runtime {
    fn record_creation(&mut self, hwnd: usize) {
        if self.config.auto_resize_center && self.pending_windows.len() < MAX_PENDING_WINDOWS {
            self.pending_windows.insert(hwnd);
        }
    }

    fn take_first_show(&mut self, hwnd: usize) -> bool {
        self.config.auto_resize_center && self.pending_windows.remove(&hwnd)
    }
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
    window_hook: HWINEVENTHOOK,
    topmost_registered: bool,
    smart_max_registered: bool,
}

impl Manager {
    pub(super) fn new(owner: HWND, config: Config) -> Self {
        let mut manager = Self {
            owner,
            window_hook: null_mut(),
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
            if self.window_hook.is_null() {
                // SAFETY: This out-of-context hook runs on the owner's UI thread.
                // The contiguous range delivers create, destroy and show in order.
                self.window_hook = unsafe {
                    SetWinEventHook(
                        EVENT_OBJECT_CREATE,
                        EVENT_OBJECT_SHOW,
                        null_mut(),
                        Some(on_win_event),
                        0,
                        0,
                        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
                    )
                };
                if self.window_hook.is_null() {
                    warnings.push("Không đăng ký được hook theo dõi cửa sổ mới.");
                }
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
            if rt.config.exceptions != normalized.exceptions {
                opacity::exceptions_changed();
            }
            rt.config = normalized;
            if !rt.config.auto_resize_center {
                rt.pending_windows.clear();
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
        if !self.window_hook.is_null() {
            // SAFETY: Valid hook handle created on this UI thread.
            unsafe { UnhookWinEvent(self.window_hook) };
            self.window_hook = null_mut();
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
    if event == EVENT_OBJECT_CREATE {
        // SAFETY: Read the style only for a live HWND from this hook. Child
        // controls are never candidates and should not occupy the pending set.
        if unsafe { IsWindow(hwnd) != 0 && GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CHILD == 0 }
        {
            RUNTIME.with(|cell| cell.borrow_mut().record_creation(key));
        }
        return;
    }
    if event == EVENT_OBJECT_DESTROY {
        RUNTIME.with(|cell| {
            let mut rt = cell.borrow_mut();
            rt.pending_windows.remove(&key);
            rt.pinned.remove(&key);
        });
        return;
    }
    if event != EVENT_OBJECT_SHOW || !RUNTIME.with(|cell| cell.borrow_mut().take_first_show(key)) {
        return;
    }

    let Some(target_rect) = RUNTIME.with(|cell| {
        let rt = cell.borrow();
        let process_name = process_basename(hwnd);
        let (candidate, work_area) = inspect_window(hwnd, &process_name)?;
        if !should_manage(&candidate, &rt.config) {
            return None;
        }
        compute_centered_rect(work_area, &rt.config)
    }) else {
        return;
    };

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
            cell.borrow_mut().pending_windows.remove(&(hwnd as usize));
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

pub(super) fn process_basename(hwnd: HWND) -> String {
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

pub(super) mod border {
    use std::fs::{self, File};
    use std::io;
    use std::path::{Path, PathBuf};

    use customize_windows_core::setting_tx::{self, Backend, Error, Record, Value, conflicts};
    use customize_windows_core::taskbar::WindowsBuild;
    use customize_windows_core::window_manager::BorderSetting;
    use windows_sys::Win32::System::Registry::HKEY_CURRENT_USER;
    use windows_sys::w;

    use crate::windows::journal::{open_lock, write_verified};
    use crate::windows::registry::{high_contrast, read_dword, write_or_delete_dword};
    use crate::windows::shell::notify_shell;

    const DWM: *const u16 = w!("Software\\Microsoft\\Windows\\DWM");
    const COLOR_PREVALENCE: *const u16 = w!("ColorPrevalence");
    const FILE: &str = "window-border-restore-v1.bin";
    const LOCK: &str = "window-border-restore.lock";
    const MAGIC: &[u8; 4] = b"CWB1";
    const VALUE_BYTES: usize = 5;
    const JOURNAL_BYTES: usize = 4 + 1 + 3 * VALUE_BYTES;

    #[derive(Clone)]
    pub(in crate::windows) struct View {
        pub value: Option<Value>,
        pub original: Option<Value>,
        pub unavailable: Option<String>,
        pub restore: bool,
        pub pending: bool,
        pub conflict: bool,
    }

    pub(in crate::windows) enum Job {
        Read,
        Apply {
            expected: Value,
            desired: Value,
            confirmed: bool,
        },
        Restore {
            confirmed: Option<Value>,
        },
    }

    #[derive(Clone, Copy)]
    pub(in crate::windows) enum Conflict {
        Apply { observed: Value, desired: Value },
        Restore { observed: Value },
    }

    pub(in crate::windows) struct Outcome {
        pub view: Option<View>,
        pub message: String,
        pub failed: bool,
        pub conflict: Option<Conflict>,
    }

    pub(in crate::windows) fn supported(build: Option<WindowsBuild>) -> bool {
        build.is_some_and(WindowsBuild::is_lab_target)
            && crate::windows::native_x64().unwrap_or(false)
    }

    fn check(build: Option<WindowsBuild>) -> io::Result<()> {
        if !supported(build) {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Viền cửa sổ ứng dụng yêu cầu Windows 11 25H2 hoặc 26H2 x64.",
            ));
        }
        if high_contrast()? {
            return Err(io::Error::other(
                "Đang bật chế độ tương phản cao (High Contrast).",
            ));
        }
        Ok(())
    }

    fn decode_dword(data: Option<u32>) -> Value {
        match data {
            None => Value::Missing,
            Some(0) => Value::Off,
            Some(1) => Value::On,
            Some(other) => Value::Number(other),
        }
    }

    fn encode_dword(value: Value) -> Option<u32> {
        match value {
            Value::Missing => None,
            Value::Off => Some(0),
            Value::On => Some(1),
            Value::Number(other) => Some(other),
        }
    }

    fn invalid() -> io::Error {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "Mốc khôi phục Viền cửa sổ ứng dụng không hợp lệ.",
        )
    }

    fn encode_value(value: Value) -> [u8; VALUE_BYTES] {
        let (tag, number) = match value {
            Value::Off => (0, 0),
            Value::On => (1, 0),
            Value::Missing => (2, 0),
            Value::Number(number) => (3, number),
        };
        let [a, b, c, d] = number.to_le_bytes();
        [tag, a, b, c, d]
    }

    fn decode_value(bytes: &[u8]) -> io::Result<Value> {
        match bytes {
            [0, 0, 0, 0, 0] => Ok(Value::Off),
            [1, 0, 0, 0, 0] => Ok(Value::On),
            [2, 0, 0, 0, 0] => Ok(Value::Missing),
            [3, a, b, c, d] => Ok(Value::Number(u32::from_le_bytes([*a, *b, *c, *d]))),
            _ => Err(invalid()),
        }
    }

    fn encode_record(record: Record) -> [u8; JOURNAL_BYTES] {
        let mut bytes = [0u8; JOURNAL_BYTES];
        bytes[..4].copy_from_slice(MAGIC);
        bytes[4] = if record.pending { 2 } else { 1 };
        for (value, slot) in [record.original, record.previous, record.intended]
            .into_iter()
            .zip(bytes[5..].chunks_exact_mut(VALUE_BYTES))
        {
            slot.copy_from_slice(&encode_value(value));
        }
        bytes
    }

    fn decode_record(bytes: &[u8]) -> io::Result<Option<Record>> {
        if bytes.get(..4) != Some(MAGIC) || bytes.len() != JOURNAL_BYTES {
            return Err(invalid());
        }
        if !matches!(bytes[4], 1 | 2) {
            return Err(invalid());
        }
        Ok(Some(Record {
            original: decode_value(&bytes[5..10])?,
            previous: decode_value(&bytes[10..15])?,
            intended: decode_value(&bytes[15..20])?,
            pending: bytes[4] == 2,
        }))
    }

    fn read_record(path: &Path) -> io::Result<Option<Record>> {
        match fs::read(path) {
            Ok(bytes) => decode_record(&bytes),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    struct Locked {
        build: Option<WindowsBuild>,
        path: PathBuf,
        _lock: File,
    }

    impl Backend<BorderSetting, 1> for Locked {
        fn read(&self, _: BorderSetting) -> io::Result<Value> {
            check(self.build)?;
            Ok(decode_dword(read_dword(
                HKEY_CURRENT_USER,
                DWM,
                COLOR_PREVALENCE,
            )?))
        }

        fn write(&self, _: BorderSetting, value: Value) -> io::Result<()> {
            check(self.build)?;
            write_or_delete_dword(DWM, COLOR_PREVALENCE, encode_dword(value))?;
            notify_shell(w!("ImmersiveColorSet"));
            Ok(())
        }

        fn save(&self, records: &[Option<Record>; 1]) -> io::Result<()> {
            match records[0] {
                None => match fs::remove_file(&self.path) {
                    Ok(()) => Ok(()),
                    Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                    Err(error) => Err(error),
                },
                Some(record) => write_verified(&self.path, &encode_record(record)),
            }
        }
    }

    pub(in crate::windows) fn execute(build: Option<WindowsBuild>, job: Job) -> Outcome {
        let run = || -> io::Result<Outcome> {
            let (dir, lock) = open_lock(LOCK)?;
            let path = dir.join(FILE);
            let mut records = [read_record(&path)?];
            let locked = Locked {
                build,
                path: path.clone(),
                _lock: lock,
            };
            let mut conflict = None;
            let result: Result<String, Error> = match job {
                Job::Read => Ok(String::new()),
                Job::Apply {
                    expected,
                    desired,
                    confirmed,
                } => setting_tx::apply(
                    &locked,
                    &mut records,
                    BorderSetting,
                    expected,
                    desired,
                    confirmed,
                )
                .map(|()| "Đã cập nhật Viền cửa sổ ứng dụng.".into())
                .map_err(|error| {
                    if let Error::Conflict(observed) = error {
                        conflict = Some(Conflict::Apply { observed, desired });
                    }
                    error
                }),
                Job::Restore { confirmed } => {
                    setting_tx::restore(&locked, &mut records, BorderSetting, confirmed)
                        .map(|()| "Đã khôi phục Viền cửa sổ ứng dụng.".into())
                        .map_err(|error| {
                            if let Error::Conflict(observed) = error {
                                conflict = Some(Conflict::Restore { observed });
                            }
                            error
                        })
                }
            };
            let record = read_record(&path)?;
            let availability = check(build);
            let snapshot = locked.read(BorderSetting);
            let value = snapshot.as_ref().ok().copied();
            let view = View {
                value,
                original: record.map(|item| item.original),
                unavailable: availability
                    .err()
                    .or_else(|| snapshot.err())
                    .map(|error| error.to_string()),
                restore: record.is_some(),
                pending: record.is_some_and(|item| item.pending),
                conflict: record
                    .zip(value)
                    .is_some_and(|(item, current)| conflicts(item, current)),
            };
            let (failed, message) = match result {
                Ok(text) => (false, text),
                Err(Error::Conflict(_)) => (
                    true,
                    "Viền cửa sổ ứng dụng đã thay đổi bên ngoài. Xác nhận trước khi ghi đè.".into(),
                ),
                Err(Error::Verification) => (
                    true,
                    "Đọc lại Viền cửa sổ ứng dụng không khớp sau khi ghi. Mốc vẫn được giữ.".into(),
                ),
                Err(Error::Io(error)) => (true, error.to_string()),
            };
            Ok(Outcome {
                view: Some(view),
                message,
                failed,
                conflict,
            })
        };
        run().unwrap_or_else(|error| Outcome {
            view: None,
            message: format!("Không đọc được trạng thái Viền cửa sổ ứng dụng: {error}"),
            failed: true,
            conflict: None,
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn border_record_round_trips() {
            let record = Record {
                original: Value::Off,
                previous: Value::Off,
                intended: Value::On,
                pending: false,
            };
            let encoded = encode_record(record);
            assert_eq!(decode_record(&encoded).unwrap(), Some(record));
            assert!(decode_record(b"BAD!").is_err());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Config, Runtime};

    #[test]
    fn existing_or_reshown_windows_do_not_get_another_resize() {
        let mut runtime = Runtime {
            config: Config {
                auto_resize_center: true,
                ..Config::default()
            },
            ..Runtime::default()
        };
        assert!(!runtime.take_first_show(1));
        runtime.record_creation(2);
        assert!(runtime.take_first_show(2));
        assert!(!runtime.take_first_show(2));
        runtime.record_creation(2);
        assert!(runtime.take_first_show(2));
    }
}
