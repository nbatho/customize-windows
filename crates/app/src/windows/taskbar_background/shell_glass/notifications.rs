//! The shell owns the foreground and its native Acrylic. A click-through
//! tint behind just the Win+N cards is owned and removed by this UI thread.
pub(super) mod blur;
mod cards;
#[cfg(test)]
mod live;
use super::*;
use ::windows::UI::Composition::Desktop::DesktopWindowTarget;
use customize_windows_core::glass::notification_sigma;
use std::sync::mpsc::{Receiver, sync_channel};
use std::time::{Duration, Instant};
pub(in crate::windows) const READY: u32 = WM_APP + 25;
use std::cell::Cell;
use windows_sys::Win32::Graphics::Gdi::*;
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
        || (object != 0 && event != EVENT_OBJECT_LOCATIONCHANGE)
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
                if event != EVENT_OBJECT_LOCATIONCHANGE {
                    15
                } else {
                    120
                },
                None,
            );
        }
    }
}
struct Card {
    hwnd: HWND,
    target: Option<DesktopWindowTarget>,
}

// STATIC's SS_BLACKRECT and SS_WHITERECT actually use theme-dependent
// system colors. Match the exact neutral endpoints of the composition tint.
fn tint_class(dark: bool) -> Option<(*const u16, HINSTANCE)> {
    static BLACK: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    static WHITE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    let (registered, name, brush) = if dark {
        (&BLACK, w!("CustomizeWindows.WinN.Black"), BLACK_BRUSH)
    } else {
        (&WHITE, w!("CustomizeWindows.WinN.White"), WHITE_BRUSH)
    };
    // SAFETY: Static names, the process module, stock brushes and the
    // system window procedure all outlive these owner-thread popups.
    unsafe {
        let instance = GetModuleHandleW(null());
        if instance.is_null() {
            return None;
        }
        registered
            .get_or_init(|| {
                let class = WNDCLASSW {
                    hInstance: instance,
                    lpszClassName: name,
                    lpfnWndProc: Some(DefWindowProcW),
                    hbrBackground: GetStockObject(brush),
                    ..Default::default()
                };
                !class.hbrBackground.is_null() && RegisterClassW(&class) != 0
            })
            .then_some((name, instance))
    }
}
impl Drop for Card {
    fn drop(&mut self) {
        if let Some(target) = self.target.take() {
            let _ = target.Close();
        }
        // SAFETY: Release our popup after its composition target on the
        // same GUI thread, including on partial setup or verification failure.
        unsafe {
            DestroyWindow(self.hwnd);
        }
    }
}

impl Card {
    fn create(r: RECT, dark: bool) -> Result<Self, &'static str> {
        let (class, instance) = tint_class(dark).ok_or("Không tạo được lớp màu.")?;
        // SAFETY: Create a hidden popup on the GUI thread, with no owner,
        // menu or borrowed initialization data. Drop runs on this thread.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TRANSPARENT,
                class,
                null(),
                WS_POPUP,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                null_mut(),
                null_mut(),
                instance,
                null(),
            )
        };
        if hwnd.is_null() {
            return Err("Không tạo được lớp màu.");
        }
        Ok(Self { hwnd, target: None })
    }
}
pub(super) struct Backing {
    owner: HWND,
    hooks: Vec<HWINEVENTHOOK>,
    cards: Vec<Card>,
    radius: u8,
    blur: Option<blur::Blur>,
    tint: u8,
    settle: Option<Instant>,
    appearance: Option<(bool, u32)>,
    retries: u8,
    remeasure: bool,
    pending: Option<Receiver<(usize, Vec<RECT>)>>,
}
impl Backing {
    pub fn start(
        owner: HWND,
        tint: u8,
        radius: u8,
        dispatcher: Option<&blur::Dispatcher>,
    ) -> Option<Self> {
        if owner.is_null() || !OWNER.get().is_null() {
            return None;
        }
        let mut result = Self {
            owner,
            hooks: Vec::new(),
            cards: Vec::new(),
            radius,
            blur: if radius == 0 {
                None
            } else {
                Some(blur::Blur::new(dispatcher?).ok()?)
            },
            tint,
            settle: None,
            appearance: None,
            retries: 0,
            remeasure: false,
            pending: None,
        };
        OWNER.set(owner);
        if radius == 0 && tint == 0 {
            // Native glass needs neither a fully transparent HWND nor UIA.
            return Some(result);
        }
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
        self.cards.clear();
        self.appearance = None;
        self.remeasure = false;
    }
    pub(super) fn environment_changed(&self) {
        if !HOST.get().is_null() {
            // SAFETY: Coalesce system theme and display notifications on
            // the owner thread, as for a change in the panel's geometry.
            unsafe {
                SetTimer(self.owner, TIMER, 120, None);
            }
        }
    }
    fn leave(&mut self) {
        HOST.set(null_mut());
        self.clear();
        self.settle = None;
        self.retries = 0;
    }
    fn retry_bounds(&mut self) -> Option<&'static str> {
        self.cards.clear();
        // SAFETY: This owner-thread timer is consumed by update or Drop.
        if self.retries < 2 && unsafe { SetTimer(self.owner, TIMER, 160, None) } != 0 {
            self.retries += 1;
            return None;
        }
        Some("Không xác định được kích thước bảng Win+N.")
    }
    pub fn update(&mut self) -> Option<&'static str> {
        if self.hooks.is_empty() {
            return None;
        }
        // SAFETY: Borrow the foreground HWND. A window may already have
        // disappeared, so require identity, visibility and bounds every time.
        unsafe {
            KillTimer(self.owner, TIMER);
            let h = GetForegroundWindow();
            let mut class = [0; 96];
            let n = GetClassNameW(h, class.as_mut_ptr(), 96);
            if n <= 0
                || !class[..n as usize]
                    .iter()
                    .copied()
                    .eq("Windows.UI.Core.CoreWindow".encode_utf16())
            {
                self.leave();
                return None;
            }
            let mut pid = 0;
            GetWindowThreadProcessId(h, &mut pid);
            if !host(Surface::Notifications).is_ok_and(|(id, _)| id == pid)
                || IsWindowVisible(h) == 0
            {
                self.leave();
                return None;
            }
            if HOST.get() != h {
                self.leave();
                HOST.set(h);
                self.settle = Some(Instant::now() + Duration::from_millis(550));
            }
            // Location events during slide-in can replace the 550 ms timer
            // with a much shorter one. Don't measure a partly clipped panel.
            let now = Instant::now();
            if let Some(deadline) = self.settle
                && now < deadline
            {
                if SetTimer(
                    self.owner,
                    TIMER,
                    (deadline - now).as_millis().max(10) as u32,
                    None,
                ) == 0
                {
                    self.leave();
                    return Some("Không chờ được bố cục Win+N.");
                }
                return None;
            }
            self.settle = None;
            if self.pending.is_some() {
                self.remeasure = true;
                return None;
            }
            self.remeasure = false;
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
                self.clear();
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
            if h != HOST.get() || h != GetForegroundWindow() || IsWindowVisible(h) == 0 {
                self.leave();
                return None;
            }
            if self.remeasure {
                return self.update();
            }
            if rects.is_empty() {
                return self.retry_bounds();
            }
            self.retries = 0;
            let appearance = (crate::windows::registry::system_dark(), GetDpiForWindow(h));
            if self.appearance == Some(appearance)
                && self.cards.len() == rects.len()
                && self.cards.iter().zip(&rects).all(|(card, r)| {
                    let mut current = RECT::default();
                    IsWindowVisible(card.hwnd) != 0
                        && GetWindowRect(card.hwnd, &mut current) != 0
                        && EqualRect(&current, r) != 0
                        && above(h, card.hwnd)
                })
            {
                return None;
            }
            self.cards.clear();
            self.appearance = Some(appearance);
            for r in rects {
                if GetForegroundWindow() != h {
                    self.clear();
                    return None;
                }
                match self.add(h, r, appearance) {
                    Ok(card) => self.cards.push(card),
                    Err(note) => {
                        self.clear();
                        return Some(note);
                    }
                }
            }
            Some(if self.tint == 0 {
                "Đã thêm nhòe, giữ màu gốc của Win+N."
            } else if self.blur.is_some() {
                "Đã đặt màu và nhòe thêm sau Win+N."
            } else {
                "Đã đặt lớp màu phía sau Win+N."
            })
        }
    }
    fn add(&self, host: HWND, r: RECT, (dark, dpi): (bool, u32)) -> Result<Card, &'static str> {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let a = (u32::from(self.tint) * 255 / 100) as u8;
        let mut layer = Card::create(r, dark)?;
        let card = layer.hwnd;
        // SAFETY: Solid popup, hidden until the layer and clipping
        // region are ready. No changes to any shell HWND. Windows takes
        // ownership of the region only if SetWindowRgn succeeds.
        unsafe {
            let corner = (dpi.max(96) * 16 / 96) as i32;
            let clip = CreateRoundRectRgn(0, 0, w + 1, h + 1, corner, corner);
            if clip.is_null() || SetWindowRgn(card, clip, 0) == 0 {
                if !clip.is_null() {
                    DeleteObject(clip);
                }
                return Err("Không định hình được lớp màu.");
            }
            let mut check = 0;
            let mut flags = 0;
            // When compositing, tint only the sprite above the blur. Applying
            // this alpha to the entire HWND would also attenuate the blur.
            let opacity = if self.blur.is_some() { 255 } else { a };
            if SetLayeredWindowAttributes(card, 0, opacity, LWA_ALPHA) == 0
                || GetLayeredWindowAttributes(card, null_mut(), &mut check, &mut flags) == 0
                || check != opacity
                || flags & LWA_ALPHA == 0
            {
                return Err("Không xác minh được độ đậm.");
            }
            if let Some(blur) = &self.blur {
                let sigma =
                    notification_sigma(self.radius, dpi).ok_or("Không đọc được DPI Win+N.")?;
                layer.target = Some(
                    blur.attach(card, (w, h), sigma, a, dark)
                        .map_err(|_| "Không tạo được nền nhòe. Thử mức Gốc.")?,
                );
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
                return Err("Windows không cho hiển thị lớp màu.");
            }
            if !above(host, card) {
                return Err("Không xác nhận được thứ tự lớp màu.");
            }
            Ok(layer)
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
