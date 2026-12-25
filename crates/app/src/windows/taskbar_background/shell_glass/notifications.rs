//! The shell owns the foreground and its native Acrylic. A click-through
//! tint behind just the Win+N cards is owned and removed by this UI thread.
mod cards;
use super::*;
use std::sync::mpsc::{Receiver, sync_channel};
pub(in crate::windows) const READY: u32 = WM_APP + 25;
use std::cell::Cell;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::SystemServices::{SS_BLACKRECT, SS_WHITERECT};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;

pub(in crate::windows) const TIMER: usize = 554;
thread_local! {
    static OWNER:Cell<HWND>=const{Cell::new(null_mut())};
    static HOST:Cell<HWND>=const{Cell::new(null_mut())};
}

unsafe extern "system" fn changed(
    _: HWINEVENTHOOK,
    event: u32,
    h: HWND,
    object: i32,
    _: i32,
    _: u32,
    _: u32,
) {
    let owner = OWNER.get();
    if owner.is_null()
        || object != 0
        || h.is_null()
        || (event != EVENT_SYSTEM_FOREGROUND && h != HOST.get())
    {
        return;
    }
    // SAFETY: Out-of-context callbacks run on the UI thread. The timer
    // belongs to our window and carries no pointer to Rust state.
    unsafe {
        if event == EVENT_SYSTEM_FOREGROUND
            || event == EVENT_OBJECT_HIDE
            || h == GetForegroundWindow()
        {
            SetTimer(
                owner,
                TIMER,
                if event == EVENT_SYSTEM_FOREGROUND {
                    15
                } else {
                    120
                },
                None,
            );
        }
    }
}
pub(super) struct Backing {
    owner: HWND,
    hooks: Vec<HWINEVENTHOOK>,
    cards: Vec<HWND>,
    tint: u8,
    settle: bool,
    pending: Option<Receiver<(usize, Vec<RECT>)>>,
}
impl Backing {
    pub fn start(owner: HWND, tint: u8) -> Option<Self> {
        if owner.is_null() || !OWNER.get().is_null() {
            return None;
        }
        let mut result = Self {
            owner,
            hooks: Vec::new(),
            cards: Vec::new(),
            tint,
            settle: false,
            pending: None,
        };
        OWNER.set(owner);
        // SAFETY: This thread keeps all handles and unhooks on Drop. We
        // need foreground events even when Windows starts the host later.
        unsafe {
            for event in [
                EVENT_SYSTEM_FOREGROUND,
                EVENT_OBJECT_LOCATIONCHANGE,
                EVENT_OBJECT_HIDE,
            ] {
                let hook = SetWinEventHook(
                    event,
                    event,
                    null_mut(),
                    Some(changed),
                    0,
                    0,
                    // A click back into CustomizeWindows must also retire
                    // the cards, even though we ignore our own move events.
                    if event == EVENT_SYSTEM_FOREGROUND {
                        WINEVENT_OUTOFCONTEXT
                    } else {
                        WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS
                    },
                );
                if hook.is_null() {
                    return None;
                }
                result.hooks.push(hook);
            }
            if SetTimer(owner, TIMER, 15, None) == 0 {
                return None;
            }
        }
        Some(result)
    }
    fn clear(&mut self) {
        self.pending = None;
        for hwnd in self.cards.drain(..) {
            // SAFETY: Only our own temporary windows, on their creating thread.
            unsafe {
                DestroyWindow(hwnd);
            }
        }
    }
    pub fn update(&mut self) -> Option<&'static str> {
        // SAFETY: Borrow the foreground HWND. A window may already have
        // disappeared, so require identity, visibility and bounds every time.
        unsafe {
            KillTimer(self.owner, TIMER);
            let h = GetForegroundWindow();
            HOST.set(null_mut());
            let mut class = [0; 96];
            let n = GetClassNameW(h, class.as_mut_ptr(), 96);
            if n <= 0
                || !class[..n as usize]
                    .iter()
                    .copied()
                    .eq("Windows.UI.Core.CoreWindow".encode_utf16())
            {
                self.clear();
                self.settle = false;
                return None;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(h, &mut pid);
            if !host(Surface::Notifications).is_ok_and(|(id, _)| id == pid)
                || IsWindowVisible(h) == 0
            {
                self.clear();
                self.settle = false;
                return None;
            }
            HOST.set(h);
            if !self.settle {
                self.settle = true;
                SetTimer(self.owner, TIMER, 550, None);
                return None;
            }
            self.settle = false;
            self.clear();
            let (send, receive) = sync_channel(1);
            let (owner, target) = (self.owner as usize, h as usize);
            if std::thread::Builder::new()
                .name("win-n-bounds".into())
                .spawn(move || {
                    let rects = cards::regions(target as HWND).unwrap_or_default();
                    if send.send((target, rects)).is_ok() {
                        // A scalar wake-up only. A stale receiver never owns a HWND.
                        PostMessageW(owner as HWND, READY, 0, 0);
                    }
                })
                .is_err()
            {
                return Some("Không đọc được bố cục Win+N.");
            }
            self.pending = Some(receive);
            None
        }
    }
    pub fn show(&mut self) -> Option<&'static str> {
        let (target, rects) = self.pending.as_ref()?.try_recv().ok()?;
        self.pending = None;
        let h = target as HWND;
        // SAFETY: Reject stale responses after focus changed or host closed.
        unsafe {
            if h != GetForegroundWindow() || IsWindowVisible(h) == 0 {
                return None;
            }
            if rects.is_empty() {
                return Some("Không xác định được kích thước bảng Win+N.");
            }
            for r in rects {
                if GetForegroundWindow() != h {
                    self.clear();
                    return None;
                }
                match self.add(h, r) {
                    Ok(card) => self.cards.push(card),
                    Err(note) => {
                        self.clear();
                        return Some(note);
                    }
                }
            }
            Some("Đã đặt lớp màu phía sau Win+N.")
        }
    }
    fn add(&self, host: HWND, r: RECT) -> Result<HWND, &'static str> {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let a = (u32::from(self.tint) * 255 / 100) as u8;
        // SAFETY: Built-in solid static, hidden until the layer and clipping
        // region are ready. No changes to any shell HWND. Windows takes
        // ownership of the region only if SetWindowRgn succeeds.
        unsafe {
            let card = CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TRANSPARENT,
                w!("STATIC"),
                null(),
                WS_POPUP
                    | if crate::windows::registry::system_dark() {
                        SS_BLACKRECT
                    } else {
                        SS_WHITERECT
                    },
                r.left,
                r.top,
                w,
                h,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            );
            if card.is_null() {
                return Err("Không tạo được lớp màu.");
            }
            let corner = (GetDpiForWindow(host).max(96) * 16 / 96) as i32;
            let clip = CreateRoundRectRgn(0, 0, w + 1, h + 1, corner, corner);
            if clip.is_null() || SetWindowRgn(card, clip, 0) == 0 {
                if !clip.is_null() {
                    DeleteObject(clip);
                }
                DestroyWindow(card);
                return Err("Không định hình được lớp màu.");
            }
            let mut check = 0;
            let mut flags = 0;
            if SetLayeredWindowAttributes(card, 0, a, LWA_ALPHA) == 0
                || GetLayeredWindowAttributes(card, null_mut(), &mut check, &mut flags) == 0
                || check != a
                || flags & LWA_ALPHA == 0
            {
                DestroyWindow(card);
                return Err("Không xác minh được độ đậm.");
            }
            if SetWindowPos(
                card,
                HWND_TOP,
                r.left,
                r.top,
                w,
                h,
                SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_NOOWNERZORDER,
            ) == 0
                || IsWindowVisible(card) == 0
                || GetForegroundWindow() != host
            {
                DestroyWindow(card);
                return Err("Windows không cho hiển thị lớp màu.");
            }
            if !above(host, card) {
                DestroyWindow(card);
                return Err("Không xác nhận được thứ tự lớp màu.");
            }
            Ok(card)
        }
    }
}
fn above(host: HWND, card: HWND) -> bool {
    // GetWindow skips packaged CoreWindows for some desktop callers.
    // Enumerate top-level windows from the host in their desktop Z order.
    let mut current = host;
    for _ in 0..1024 {
        // SAFETY: No filters or borrowed buffers. Stop on stale handles.
        let next = unsafe { FindWindowExW(null_mut(), current, null(), null()) };
        if next.is_null() || next == current || next == host {
            return false;
        }
        if next == card {
            return true;
        }
        current = next;
    }
    false
}

impl Drop for Backing {
    fn drop(&mut self) {
        OWNER.set(null_mut());
        HOST.set(null_mut());
        // SAFETY: Owner thread releases exactly its hooks and timer.
        unsafe {
            for h in self.hooks.drain(..) {
                UnhookWinEvent(h);
            }
            KillTimer(self.owner, TIMER);
        }
        self.clear();
    }
}
