//! Session-only opacity for ordinary top-level windows. No Explorer injection.
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::ptr::{null, null_mut};

use customize_windows_core::taskbar::WindowsBuild;
use customize_windows_core::window_manager::Config;
use customize_windows_core::window_opacity::{MIN, Rules, alpha, eligible, step};
use windows_sys::Win32::Foundation::{GetLastError, HWND, SetLastError};
use windows_sys::Win32::Graphics::Gdi::{RDW_ALLCHILDREN, RDW_FRAME, RDW_INVALIDATE, RedrawWindow};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_CONTROL, VK_MENU, VK_SHIFT,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use super::{inspect_window, process_basename};
use crate::windows::registry::high_contrast;

pub(in crate::windows) const TIMER: usize = 552;
const PROPERTY: *const u16 = w!("CustomizeWindows.WindowOpacity.v1");

// SetProp stores an integer, never a pointer. Only originally non-layered
// windows receive this mark. It survives a controller crash, but not HWND
// destruction/reuse. Both sides of an interrupted alpha change are recoverable.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Mark {
    level: u8,
    previous: u8,
    manual: bool,
}

impl Mark {
    fn encode(self) -> usize {
        0x4356_0000
            | (usize::from(self.manual) << 15)
            | (usize::from(self.previous) << 8)
            | usize::from(self.level)
    }

    fn decode(raw: usize) -> Option<Self> {
        let mark = Self {
            level: raw as u8,
            previous: ((raw >> 8) & 127) as u8,
            manual: raw & 0x8000 != 0,
        };
        (mark.encode() == raw
            && (MIN..=100).contains(&mark.level)
            && (MIN..=100).contains(&mark.previous))
        .then_some(mark)
    }

    fn save(self, hwnd: HWND) -> bool {
        // SAFETY: Static property name, opaque integer and borrowed HWND.
        unsafe {
            SetPropW(hwnd, PROPERTY, self.encode() as _) != 0 && property(hwnd) == self.encode()
        }
    }
}

fn property(hwnd: HWND) -> usize {
    // SAFETY: The property key is static and the result is never dereferenced.
    unsafe { GetPropW(hwnd, PROPERTY) as usize }
}

fn style(hwnd: HWND) -> Option<u32> {
    // SAFETY: Scalar style query. Zero can also be a valid style.
    unsafe {
        SetLastError(0);
        let value = GetWindowLongW(hwnd, GWL_EXSTYLE);
        (value != 0 || GetLastError() == 0).then_some(value as u32)
    }
}

fn set_layered(hwnd: HWND, enabled: bool, mark: Mark) -> bool {
    let Some(current) = style(hwnd) else {
        return false;
    };
    if property(hwnd) != mark.encode() {
        return false;
    }
    let next = if enabled {
        current | WS_EX_LAYERED
    } else {
        current & !WS_EX_LAYERED
    };
    if next == current {
        return true;
    }
    // SAFETY: Only flip our layered bit, preserving unrelated current style
    // flags. No pointer or window procedure is exchanged with another process.
    unsafe {
        SetLastError(0);
        if SetWindowLongW(hwnd, GWL_EXSTYLE, next as i32) == 0 && GetLastError() != 0 {
            return false;
        }
        if !enabled {
            RedrawWindow(
                hwnd,
                null(),
                null_mut(),
                RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN,
            );
        }
    }
    style(hwnd).is_some_and(|s| (s & WS_EX_LAYERED != 0) == enabled)
}

fn attributes(hwnd: HWND) -> Option<(u8, u32)> {
    let mut value = 0;
    let mut flags = 0;
    // SAFETY: Both output values live through the call, color key is optional.
    unsafe {
        (GetLayeredWindowAttributes(hwnd, null_mut(), &mut value, &mut flags) != 0)
            .then_some((value, flags))
    }
}

fn matches_mark(hwnd: HWND, mark: Mark) -> bool {
    if style(hwnd).is_some_and(|s| s & WS_EX_LAYERED == 0) {
        return mark.level == 100 || mark.previous == 100;
    }
    if mark.level == 100 && mark.previous == 100 {
        return false;
    }
    match attributes(hwnd) {
        Some((value, LWA_ALPHA)) => value == alpha(mark.level) || value == alpha(mark.previous),
        // A crash between adding WS_EX_LAYERED and setting the first alpha.
        None => mark.previous == 100 && mark.level != 100,
        _ => false,
    }
}

fn forget(hwnd: HWND, mark: Mark) -> bool {
    // SAFETY: Remove only this session's exact key/value, never free its value.
    unsafe {
        property(hwnd) == mark.encode()
            && RemovePropW(hwnd, PROPERTY) as usize == mark.encode()
            && property(hwnd) == 0
    }
}

fn restore(hwnd: HWND, mark: Mark) -> bool {
    // SAFETY: IsWindow and IsHungAppWindow accept a borrowed, possibly stale HWND.
    if unsafe { IsWindow(hwnd) == 0 } {
        return true;
    }
    if unsafe { IsHungAppWindow(hwnd) != 0 } || style(hwnd).is_none() {
        return false;
    }
    if !matches_mark(hwnd, mark) {
        // Another program has taken over. Never reset its color key or alpha.
        if attributes(hwnd).is_some() || style(hwnd).is_some_and(|s| s & WS_EX_LAYERED == 0) {
            forget(hwnd, mark);
        }
        return false;
    }
    set_layered(hwnd, false, mark) && forget(hwnd, mark)
}

fn change(hwnd: HWND, old: Option<Mark>, level: u8, manual: bool) -> bool {
    if level == 100 && !manual {
        return old.is_none_or(|mark| restore(hwnd, mark));
    }
    let previous = old.map_or(100, |mark| mark.level);
    let pending = Mark {
        level,
        previous,
        manual,
    };
    let done = Mark {
        previous: level,
        ..pending
    };
    if old == Some(done) {
        return true;
    }
    if old.is_none() && !style(hwnd).is_some_and(|s| s & WS_EX_LAYERED == 0) {
        return false;
    }
    if property(hwnd) != old.map_or(0, Mark::encode) || !pending.save(hwnd) {
        return false;
    }
    let ok = set_layered(hwnd, level != 100, pending)
        && (level == 100 || {
            // SAFETY: Only a marked, verified layered window receives uniform alpha.
            let value = alpha(level);
            property(hwnd) == pending.encode()
                && unsafe { SetLayeredWindowAttributes(hwnd, 0, value, LWA_ALPHA) != 0 }
                && attributes(hwnd) == Some((value, LWA_ALPHA))
        });
    if ok && property(hwnd) == pending.encode() && done.save(hwnd) {
        return true;
    }
    // Keep the pending mark if rollback itself cannot be completed.
    restore(hwnd, pending);
    false
}

fn candidate(hwnd: HWND, config: &Config) -> Option<(String, bool)> {
    let mut pid = 0;
    // SAFETY: The ID output is writable. Query scalar metadata only, without
    // sending messages to shell windows or processes with incompatible DCs.
    unsafe {
        if GetWindowThreadProcessId(hwnd, &mut pid) == 0
            || pid == GetCurrentProcessId()
            || IsWindowVisible(hwnd) == 0
            || IsIconic(hwnd) != 0
            || GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CAPTION != WS_CAPTION
            || GetClassLongW(hwnd, GCL_STYLE) & (CS_CLASSDC | CS_OWNDC) != 0
            || IsHungAppWindow(hwnd) != 0
        {
            return None;
        }
    }
    let name = process_basename(hwnd);
    let (window, _) = inspect_window(hwnd, &name)?;
    let maximized = window.maximized;
    eligible(&window, config).then_some((name, maximized))
}

fn all_windows() -> Option<Vec<HWND>> {
    unsafe extern "system" fn collect(hwnd: HWND, data: isize) -> i32 {
        // SAFETY: EnumWindows calls back synchronously on the caller thread.
        unsafe {
            (&mut *(data as *mut Vec<HWND>)).push(hwnd);
        }
        1
    }
    let mut windows = Vec::<HWND>::new();
    // SAFETY: Vector lives until enumeration returns, and is not otherwise accessed.
    unsafe {
        (EnumWindows(Some(collect), (&mut windows as *mut Vec<HWND>) as isize) != 0)
            .then_some(windows)
    }
}

// Both out-of-context WinEvent and low-level mouse callbacks run on the
// installing GUI thread. Queue only scalar values, never borrow Desktop here.
#[derive(Default)]
struct Pending {
    windows: HashSet<HWND>,
    all: bool,
    scheduled: bool,
    wheel_target: HWND,
    delta: i32,
}

pub(super) fn exceptions_changed() {
    if !OWNER.get().is_null() {
        PENDING.with(|cell| {
            let mut queue = cell.borrow_mut();
            queue.all = true;
            queue.schedule();
        });
    }
}
thread_local! {
    static OWNER: Cell<HWND> = const { Cell::new(null_mut()) };
    static PENDING: RefCell<Pending> = RefCell::new(Pending::default());
}

impl Pending {
    fn schedule(&mut self) -> bool {
        if !self.scheduled && !OWNER.get().is_null() {
            // SAFETY: The UI thread owns the timer and kills it on delivery or detach.
            self.scheduled = unsafe { SetTimer(OWNER.get(), TIMER, 60, None) != 0 };
        }
        self.scheduled
    }
}

unsafe extern "system" fn event(
    _: HWINEVENTHOOK,
    kind: u32,
    hwnd: HWND,
    object: i32,
    child: i32,
    _: u32,
    _: u32,
) {
    if hwnd.is_null() || object != OBJID_WINDOW || child != 0 || OWNER.get().is_null() {
        return;
    }
    // SAFETY: Ignore child layout events. Handles are checked again at dispatch.
    if kind != EVENT_SYSTEM_FOREGROUND && unsafe { GetAncestor(hwnd, GA_ROOT) != hwnd } {
        return;
    }
    PENDING.with(|cell| {
        if let Ok(mut queue) = cell.try_borrow_mut() {
            if queue.windows.len() < 512 {
                queue.windows.insert(hwnd);
            } else {
                queue.all = true;
            }
            queue.schedule();
        }
    });
}

unsafe extern "system" fn mouse(code: i32, msg: usize, data: isize) -> isize {
    // SAFETY: Windows supplies a live MSLLHOOKSTRUCT only for HC_ACTION.
    // Never retain the pointer. Pass other gestures down the hook chain.
    unsafe {
        if code == HC_ACTION as i32
            && msg == WM_MOUSEWHEEL as usize
            && data != 0
            && GetAsyncKeyState(VK_MENU as i32) < 0
            && GetAsyncKeyState(VK_CONTROL as i32) >= 0
            && GetAsyncKeyState(VK_SHIFT as i32) >= 0
        {
            let info = &*(data as *const MSLLHOOKSTRUCT);
            let target = GetForegroundWindow();
            if info.flags & LLMHF_INJECTED == 0
                && !target.is_null()
                && PENDING.with(|cell| {
                    let Ok(mut q) = cell.try_borrow_mut() else {
                        return false;
                    };
                    if q.wheel_target != target || !q.schedule() {
                        return false;
                    }
                    q.delta = q
                        .delta
                        .saturating_add(i32::from((info.mouseData >> 16) as i16));
                    true
                })
            {
                return 1;
            }
        }
        CallNextHookEx(null_mut(), code, msg, data)
    }
}

#[derive(Default)]
pub(in crate::windows) struct Session {
    hooks: Vec<HWINEVENTHOOK>,
    mouse: HHOOK,
    focused: HWND,
    rules: Option<Rules>,
    pub note: String,
    pub failed: bool,
}

impl Session {
    pub fn active(&self) -> bool {
        self.rules.is_some()
    }

    pub fn dirty(&self, draft: &Rules) -> bool {
        self.rules.as_ref().is_some_and(|active| active != draft)
    }

    fn hook(&mut self, owner: HWND, wheel: bool) -> bool {
        OWNER.set(owner);
        for (from, to) in [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_OBJECT_SHOW, EVENT_OBJECT_HIDE),
            (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
            (EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
        ] {
            // SAFETY: Out-of-context callback in this executable, no DLL or
            // client pointer. Handles are released on this same UI thread.
            let hook = unsafe {
                SetWinEventHook(
                    from,
                    to,
                    null_mut(),
                    Some(event),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                )
            };
            if hook.is_null() {
                return false;
            }
            self.hooks.push(hook);
        }
        if wheel {
            // SAFETY: The executable and callback live for the entire hook lifetime.
            self.mouse =
                unsafe { SetWindowsHookExW(WH_MOUSE_LL, Some(mouse), GetModuleHandleW(null()), 0) };
            if self.mouse.is_null() {
                return false;
            }
        }
        true
    }

    fn unhook(&mut self) {
        let owner = OWNER.replace(null_mut());
        // SAFETY: The registering UI thread owns all hook and timer handles.
        unsafe {
            for hook in self.hooks.drain(..) {
                UnhookWinEvent(hook);
            }
            if !self.mouse.is_null() {
                UnhookWindowsHookEx(self.mouse);
                self.mouse = null_mut();
            }
            if !owner.is_null() {
                KillTimer(owner, TIMER);
            }
        }
        PENDING.with(|cell| *cell.borrow_mut() = Pending::default());
        self.rules = None;
        self.focused = null_mut();
    }

    pub fn error(&mut self, message: &str) {
        self.failed = true;
        self.note = message.to_owned();
    }

    pub fn stop(&mut self) {
        self.unhook();
        let Some(windows) = all_windows() else {
            self.error("Không đọc được danh sách cửa sổ. Hãy thử khôi phục lại.");
            return;
        };
        let mut errors = 0;
        for hwnd in windows {
            if let Some(mark) = Mark::decode(property(hwnd)) {
                errors += usize::from(!restore(hwnd, mark));
            }
        }
        self.failed = errors != 0;
        self.note = if self.failed {
            format!("{errors} cửa sổ có xung đột hoặc lỗi. Hãy kiểm tra và thử khôi phục lại.")
        } else {
            "Đã tắt và khôi phục các cửa sổ.".into()
        };
    }

    pub fn apply(
        &mut self,
        owner: HWND,
        build: Option<WindowsBuild>,
        rules: &Rules,
        config: &Config,
    ) {
        if !build.is_some_and(WindowsBuild::is_lab_target) || !matches!(high_contrast(), Ok(false))
        {
            if self.active() {
                self.stop();
            }
            self.error("Cần bản Windows được hỗ trợ và tắt chế độ tương phản cao.");
            return;
        }
        let Some(windows) = all_windows() else {
            self.error("Không đọc được danh sách cửa sổ.");
            return;
        };
        self.unhook();
        if !self.hook(owner, rules.wheel) {
            self.stop();
            if !self.failed {
                self.error("Không đăng ký được theo dõi cửa sổ hoặc con lăn.");
            }
            return;
        }
        self.rules = Some(rules.clone());
        self.failed = false;
        self.note = "Đang áp dụng trong phiên. Thu về khay để tiếp tục.".into();
        self.refresh(windows, config, true);
    }

    pub fn check_contrast(&mut self) {
        if self.active() && !matches!(high_contrast(), Ok(false)) {
            self.stop();
            if !self.failed {
                self.error("Đã tắt hiệu ứng do cài đặt tương phản cao.");
            }
        }
    }

    pub fn dispatch(&mut self, owner: HWND, config: &Config) {
        // SAFETY: Kill only our one-shot timer on the owner GUI thread.
        unsafe {
            KillTimer(owner, TIMER);
        }
        if !self.active() {
            return;
        }
        let (windows, all) = PENDING.with(|cell| {
            let mut q = cell.borrow_mut();
            q.scheduled = false;
            (std::mem::take(&mut q.windows), std::mem::take(&mut q.all))
        });
        if all {
            if let Some(windows) = all_windows() {
                self.refresh(windows, config, false);
            } else {
                self.error("Không cập nhật được ngoại lệ. Hãy thử lại.");
            }
        } else {
            self.refresh(windows, config, false);
        }
    }

    fn refresh(&mut self, windows: impl IntoIterator<Item = HWND>, config: &Config, reset: bool) {
        // SAFETY: This is a snapshot. All candidate metadata is rechecked below.
        let focused = unsafe { GetForegroundWindow() };
        let previous = std::mem::replace(&mut self.focused, focused);
        let ticks = PENDING.with(|cell| {
            let mut q = cell.borrow_mut();
            if q.wheel_target != focused {
                q.delta = 0;
            }
            let ticks = q.delta / WHEEL_DELTA as i32;
            q.delta %= WHEEL_DELTA as i32;
            ticks
        });
        let Some(rules) = &self.rules else { return };
        let mut wheel_target = null_mut();
        let mut failed = false;
        for hwnd in windows
            .into_iter()
            .filter(|&h| h != previous && h != focused)
            .chain([previous].into_iter().filter(|&h| h != focused))
            .chain([focused])
            .filter(|h| !h.is_null())
        {
            let raw = property(hwnd);
            let mark = Mark::decode(raw);
            let Some(ex) = style(hwnd) else { continue };
            if let Some(old) = mark {
                if !matches_mark(hwnd, old) {
                    failed = true;
                    continue;
                }
            } else if raw != 0 || ex & WS_EX_LAYERED != 0 {
                continue;
            }
            let Some((name, maximized)) = candidate(hwnd, config) else {
                if let Some(old) = mark {
                    failed |= !restore(hwnd, old);
                }
                continue;
            };
            let active = hwnd == focused;
            let manual = mark.filter(|m| m.manual && !reset);
            let level = manual.map_or_else(|| rules.level(&name, active, maximized), |m| m.level);
            let delta = if active { ticks } else { 0 };
            if !change(
                hwnd,
                mark,
                step(level, delta),
                manual.is_some() || delta != 0,
            ) {
                failed = true;
            } else if active && rules.wheel {
                wheel_target = hwnd;
            }
        }
        PENDING.with(|cell| cell.borrow_mut().wheel_target = wheel_target);
        if failed {
            self.error("Có cửa sổ bị chặn hoặc thay đổi bên ngoài. Hãy kiểm tra và khôi phục.");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opacity_mark_rejects_unknown_data() {
        assert_eq!(Mark::decode(0), None);
        assert_eq!(Mark::decode(0x4356_0000), None);
        for level in MIN..=100 {
            let mark = Mark {
                level,
                previous: 100,
                manual: true,
            };
            assert_eq!(Mark::decode(mark.encode()), Some(mark));
        }
    }

    #[test]
    fn hidden_window_recovers_partial_changes_and_preserves_external_alpha() {
        // SAFETY: This test owns one invisible top-level static control on its
        // thread. It never enumerates other windows or installs system hooks.
        unsafe {
            let hwnd = CreateWindowExW(
                WS_EX_TOOLWINDOW,
                w!("STATIC"),
                null(),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                400,
                300,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!hwnd.is_null());
            let original = style(hwnd).unwrap();
            assert!(change(hwnd, None, 85, false));
            assert_eq!(attributes(hwnd), Some((alpha(85), LWA_ALPHA)));
            let saved = Mark::decode(property(hwnd)).unwrap();
            assert!(change(hwnd, Some(saved), 65, true));
            let manual = Mark::decode(property(hwnd)).unwrap();
            assert!(manual.manual);
            assert!(restore(hwnd, manual));
            assert_eq!(property(hwnd), 0);
            assert_eq!(style(hwnd), Some(original));

            let pending = Mark {
                level: 60,
                previous: 100,
                manual: false,
            };
            assert!(pending.save(hwnd));
            assert!(set_layered(hwnd, true, pending));
            assert!(restore(hwnd, pending));
            assert_eq!(style(hwnd), Some(original));

            assert!(change(hwnd, None, 85, false));
            assert_ne!(SetLayeredWindowAttributes(hwnd, 0, 101, LWA_ALPHA), 0);
            assert!(!restore(hwnd, saved));
            assert_eq!(property(hwnd), 0);
            assert!(!change(hwnd, None, 80, false));
            assert_eq!(attributes(hwnd), Some((101, LWA_ALPHA)));
            DestroyWindow(hwnd);
        }
    }
}
