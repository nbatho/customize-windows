//! One control inside a glass frame. A paint is caught between BeginPaint and
//! EndPaint, finished in memory and written to the window once. If a control
//! paints another way, the result is corrected on the window right after its
//! WM_PAINT, still on the same thread.
use std::cell::{Cell, RefCell};
use std::ptr::null_mut;
use std::rc::Rc;

use customize_windows_core::glass_ink::{Backdrop, Ink, clear_alpha, compose, header_rows, opaque};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::canvas::Canvas;
use crate::frame::{Frame, ID, Role};
use crate::guard;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Glass,
    /// Column headers in a window of their own. They never contain pictures,
    /// so their alpha says nothing.
    Plain,
    /// Draws text outside WM_PAINT, such as the box for renaming a file. Keep
    /// it readable instead of transparent.
    Solid,
    /// Contains panes. Reports when it is shown or moved, and never leaves its
    /// own background below a clear command bar.
    Container,
}

// A narrower strip can't show whether there are headers.
const WIDE: usize = 32;

pub(crate) struct Pane {
    hwnd: HWND,
    kind: Kind,
    role: Role,
    frame: Rc<Frame>,
    backdrop: Cell<Backdrop>,
    // Rows of column headers at the top of a file list, as last painted.
    header: Cell<usize>,
    // Their own background. Explorer can change it before that of the list.
    top: Cell<Backdrop>,
    // The list or its headers belong to the other theme.
    mixed: Cell<[bool; 2]>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Stage {
    Waiting,
    // Inside the real BeginPaint, which can ask the control to erase itself.
    Opening { erase: bool },
    Open,
    Captured,
    // The control is painting to its window, correct it afterwards.
    Direct,
}

struct Paint {
    pane: Rc<Pane>,
    stage: Cell<Stage>,
    region: HRGN,
    window_dc: Cell<HDC>,
    saved: Cell<i32>,
    bounds: Cell<RECT>,
    canvas: RefCell<Option<Canvas>>,
}

impl Drop for Paint {
    fn drop(&mut self) {
        // SAFETY: Created in start and owned by this value.
        unsafe { DeleteObject(self.region) };
    }
}

thread_local! {
    static CURRENT: RefCell<Option<Rc<Paint>>> = const { RefCell::new(None) };
    static INK: RefCell<Option<Ink>> = const { RefCell::new(None) };
}

fn current(hwnd: HWND) -> Option<Rc<Paint>> {
    CURRENT
        .try_with(|current| {
            current
                .try_borrow()
                .ok()?
                .as_ref()
                .filter(|paint| paint.pane.hwnd == hwnd)
                .cloned()
        })
        .ok()?
}

fn width(r: &RECT) -> i32 {
    r.right - r.left
}
fn height(r: &RECT) -> i32 {
    r.bottom - r.top
}

impl Pane {
    pub fn new(hwnd: HWND, kind: Kind, role: Role, frame: Rc<Frame>) -> Rc<Self> {
        Rc::new(Self {
            hwnd,
            kind,
            role,
            frame,
            backdrop: Cell::default(),
            header: Cell::new(0),
            top: Cell::default(),
            mixed: Cell::default(),
        })
    }

    /// The theme may have changed. Look at the next paint again.
    pub fn renew(&self) {
        self.backdrop.set(Backdrop::Unknown);
        self.top.set(Backdrop::Unknown);
    }

    pub fn contains_panes(&self) -> bool {
        self.kind == Kind::Container
    }

    /// Left in the other theme when it was last painted.
    pub fn mixed(&self) -> bool {
        self.mixed.get() != [false; 2]
    }

    /// Something was painted that can reach below WinUI content.
    fn uncover(&self) {
        if self.role == Role::Other {
            self.frame.clear_pages();
        }
    }

    fn client(&self) -> RECT {
        let mut client = RECT::default();
        // SAFETY: Writes to a local. A failure leaves an empty rectangle.
        unsafe { GetClientRect(self.hwnd, &mut client) };
        client
    }

    /// Finishes the first `height(bounds)` rows of the canvas. `bounds` is
    /// their place in client coordinates.
    fn finish(&self, canvas: &mut Canvas, bounds: &RECT) {
        // Above this line DWM ignores alpha, so the native pixels stay.
        let cut = self.frame.cut_in(self.hwnd).unwrap_or(i32::MAX);
        let skip = cut.saturating_sub(bounds.top).clamp(0, height(bounds));
        let w = width(bounds) as usize;
        let pixels = &mut canvas.pixels(height(bounds))[skip as usize * w..];
        if pixels.is_empty() {
            return;
        }
        if self.kind == Kind::Solid {
            opaque(pixels);
            return;
        }
        let bounds = &RECT {
            top: bounds.top + skip,
            ..*bounds
        };
        let rows = height(bounds) as usize;
        if self.kind == Kind::Plain {
            clear_alpha(pixels, w, [0, w], [0, rows]);
        }
        let client = self.client();
        let area = |r: &RECT| i64::from(width(r)) * i64::from(height(r));
        let backdrop = self
            .backdrop
            .get()
            .observe(pixels, area(bounds) * 2 >= area(&client));
        self.backdrop.set(backdrop);
        if let Backdrop::Native(bg) | Backdrop::Flat(bg) = backdrop {
            self.frame.set_ground(self.role, bg & 0xffffff);
        }
        let mut top = 0;
        match backdrop {
            Backdrop::Unknown => self.frame.note_opaque(),
            Backdrop::Flat(_) => self.frame.note_flat(),
            Backdrop::Native(_) => top = self.flatten(pixels, bounds).min(rows),
        }
        let (head, body) = pixels.split_at_mut(top * w);
        let mut mixed = self.mixed.get();
        if !body.is_empty() {
            mixed[0] = self.cover(body, w, backdrop);
        }
        if !head.is_empty() {
            let full = w as i32 * 2 >= width(&client) && bounds.top <= 0;
            let known = match self.top.get() {
                Backdrop::Unknown if !full => backdrop,
                known => known.observe(head, full),
            };
            // Hardly any headers are visible. They look like the list then.
            let own = if known == Backdrop::Unknown {
                backdrop
            } else {
                known
            };
            self.top.set(own);
            mixed[1] = self.cover(head, w, own);
        } else if self.header.get() == 0 {
            mixed[1] = false;
        }
        if self.mixed.replace(mixed) != mixed {
            self.frame.queue_scan();
        }
        if self.mixed() {
            self.frame.note_mixed();
        }
    }

    /// Turns one area into glass. If Explorer has painted it in the other
    /// theme, its text can't be read on this window's material: keep what
    /// Explorer has drawn, and return true.
    fn cover(&self, pixels: &mut [u32], width: usize, backdrop: Backdrop) -> bool {
        if let Backdrop::Native(bg) | Backdrop::Flat(bg) = backdrop
            && !self.frame.fits(bg)
        {
            opaque(pixels);
            return true;
        }
        INK.with_borrow_mut(|ink| compose(pixels, width, backdrop, self.frame.tint(), ink));
        false
    }

    /// Returns the rows of column headers at the top of `pixels`. Explorer draws headers and the divider as opaque images. Find them by
    /// their place, because their pixels look the same as a white thumbnail.
    fn flatten(&self, pixels: &mut [u32], bounds: &RECT) -> usize {
        let w = width(bounds) as usize;
        match self.role {
            Role::List => {
                if bounds.left <= 0 && bounds.top <= 0 && w >= WIDE {
                    let found = header_rows(pixels, w);
                    // It may continue below a paint of the headers alone.
                    let cropped = found == height(bounds) as usize;
                    let known = if cropped { self.header.get() } else { 0 };
                    self.header.set(found.max(known));
                }
                // A row under the pointer is painted without the corner.
                let rows = self.header.get().saturating_sub(bounds.top.max(0) as usize);
                clear_alpha(pixels, w, [0, w], [0, rows]);
                return rows;
            }
            Role::Other if self.kind == Kind::Glass => {
                let Some(line) = self.frame.divider_in(self.hwnd) else {
                    return 0;
                };
                let inside = |v: i32, from: i32| (v - from).max(0) as usize;
                clear_alpha(
                    pixels,
                    w,
                    [line.left, line.right].map(|x| inside(x, bounds.left)),
                    [line.top, line.bottom].map(|y| inside(y, bounds.top)),
                );
            }
            _ => {}
        }
        0
    }

    /// Reads back what is on the window inside `region`, or all of the client.
    fn correct(&self, region: Option<HRGN>) {
        let mut bounds = self.client();
        // SAFETY: The window belongs to this thread. The region is in client
        // coordinates, which are device coordinates of this DC, and is copied
        // by GDI. The DC is released on every path.
        unsafe {
            if let Some(region) = region {
                let mut r = RECT::default();
                GetRgnBox(region, &mut r);
                bounds = RECT {
                    left: r.left.max(0),
                    top: r.top.max(0),
                    right: r.right.min(bounds.right),
                    bottom: r.bottom.min(bounds.bottom),
                };
            }
            let (w, h) = (width(&bounds), height(&bounds));
            let Some(mut canvas) = Canvas::take(w, h) else {
                return;
            };
            let dc = GetDCEx(
                self.hwnd,
                null_mut(),
                DCX_CACHE | DCX_CLIPCHILDREN | DCX_CLIPSIBLINGS,
            );
            if !dc.is_null() {
                if let Some(region) = region {
                    SelectClipRgn(dc, region);
                }
                if BitBlt(canvas.dc, 0, 0, w, h, dc, bounds.left, bounds.top, SRCCOPY) != 0 {
                    self.finish(&mut canvas, &bounds);
                    BitBlt(dc, bounds.left, bounds.top, w, h, canvas.dc, 0, 0, SRCCOPY);
                }
                ReleaseDC(self.hwnd, dc);
            }
            canvas.give_back();
        }
    }
}

impl Paint {
    fn start(pane: Rc<Pane>) -> Option<(Rc<Self>, Option<Rc<Self>>)> {
        // SAFETY: Region object owned by Paint from here on. The update region
        // is copied without validating it, BeginPaint still sees all of it.
        let region = unsafe { CreateRectRgn(0, 0, 0, 0) };
        if region.is_null() {
            return None;
        }
        let paint = Rc::new(Self {
            stage: Cell::new(if pane.frame.captures() {
                Stage::Waiting
            } else {
                Stage::Direct
            }),
            pane,
            region,
            window_dc: Cell::new(null_mut()),
            saved: Cell::new(0),
            bounds: Cell::default(),
            canvas: RefCell::new(None),
        });
        // SAFETY: Both handles are valid for this synchronous call.
        if unsafe { GetUpdateRgn(paint.pane.hwnd, region, 0) } <= NULLREGION {
            return None;
        }
        let outer = CURRENT.with_borrow_mut(|current| current.replace(paint.clone()));
        Some((paint, outer))
    }

    // Called with the DC that BeginPaint returned. None keeps it in use.
    fn open(&self, dc: HDC, ps: &PAINTSTRUCT) -> Option<HDC> {
        let bounds = ps.rcPaint;
        let (w, h) = (width(&bounds), height(&bounds));
        // SAFETY: Scalar query on the live paint DC. Mirrored layouts flip
        // coordinates between DCs, correct those afterwards instead.
        if dc.is_null() || unsafe { GetLayout(dc) } != 0 {
            return None;
        }
        let mut canvas = Canvas::take(w, h)?;
        match self.pane.backdrop.get() {
            // A control may leave parts of its background to the erase above.
            Backdrop::Native(bg) if self.pane.kind != Kind::Solid => canvas.pixels(h).fill(bg),
            // SAFETY: Same-thread DCs, copies the area that is about to be
            // painted, including anything already erased.
            _ => unsafe {
                BitBlt(canvas.dc, 0, 0, w, h, dc, bounds.left, bounds.top, SRCCOPY);
            },
        }
        // SAFETY: The saved state is restored in close, which also drops any
        // object the control leaves selected. The origin makes the control's
        // client coordinates land inside the smaller bitmap.
        let mem = unsafe {
            self.saved.set(SaveDC(canvas.dc));
            SetViewportOrgEx(canvas.dc, -bounds.left, -bounds.top, null_mut());
            canvas.dc
        };
        self.bounds.set(bounds);
        self.window_dc.set(dc);
        *self.canvas.borrow_mut() = Some(canvas);
        Some(mem)
    }

    // The only write to the window during a captured paint.
    fn close(&self, dc: HDC) -> bool {
        let Some(mut canvas) = self.canvas.borrow_mut().take() else {
            return false;
        };
        let bounds = self.bounds.get();
        // SAFETY: Restores the state from open. Windows still clips `dc` to
        // the update region, so rows between two dirty areas are not touched.
        unsafe { RestoreDC(canvas.dc, self.saved.get()) };
        self.pane.finish(&mut canvas, &bounds);
        let written = unsafe {
            BitBlt(
                dc,
                bounds.left,
                bounds.top,
                width(&bounds),
                height(&bounds),
                canvas.dc,
                0,
                0,
                SRCCOPY,
            )
        };
        canvas.give_back();
        written != 0
    }

    fn end(&self, outer: Option<Rc<Self>>) {
        CURRENT.with_borrow_mut(|current| *current = outer);
        let frame = &self.pane.frame;
        match self.stage.get() {
            Stage::Captured => frame.note_captured(),
            Stage::Open => {
                // The control ended this paint through another module. Its
                // pixels are still in our canvas. Don't capture here again.
                frame.stop_capturing();
                // SAFETY: Window of this thread. Clip to the original region.
                unsafe {
                    let dc = GetDC(self.pane.hwnd);
                    if !dc.is_null() {
                        SelectClipRgn(dc, self.region);
                        self.close(dc);
                        ReleaseDC(self.pane.hwnd, dc);
                    }
                }
                frame.note_corrected();
            }
            _ => {
                self.pane.correct(Some(self.region));
                frame.note_corrected();
            }
        }
    }
}

pub(crate) unsafe extern "system" fn begin_paint(hwnd: HWND, ps: *mut PAINTSTRUCT) -> HDC {
    let paint = guard(|| current(hwnd).filter(|p| p.stage.get() == Stage::Waiting)).flatten();
    if let Some(paint) = &paint {
        paint.stage.set(Stage::Opening { erase: false });
    }
    // SAFETY: Forwards the caller's own arguments.
    let dc = unsafe { BeginPaint(hwnd, ps) };
    let Some(paint) = paint else { return dc };
    let erase = paint.stage.get() == Stage::Opening { erase: true };
    // SAFETY: BeginPaint accepted this pointer. No other reference exists
    // while the control waits for our return value.
    let opened = guard(|| paint.open(dc, unsafe { &*ps })).flatten();
    paint.stage.set(if opened.is_some() {
        Stage::Open
    } else {
        Stage::Direct
    });
    let result = opened.unwrap_or(dc);
    if erase && !result.is_null() {
        // The background belongs on the surface that is painted next.
        // SAFETY: Same request BeginPaint made, with the final DC.
        unsafe {
            let erased = SendMessageW(hwnd, WM_ERASEBKGND, result as usize, 0);
            (*ps).fErase = i32::from(erased == 0);
        }
    }
    if opened.is_some() {
        // SAFETY: See above. EndPaint finds the original again through us.
        unsafe { (*ps).hdc = result };
    }
    result
}

pub(crate) unsafe extern "system" fn end_paint(hwnd: HWND, ps: *const PAINTSTRUCT) -> i32 {
    let paint = guard(|| current(hwnd).filter(|p| p.stage.get() == Stage::Open)).flatten();
    if let Some(paint) = paint {
        let dc = paint.window_dc.get();
        if guard(|| paint.close(dc)).is_some() {
            paint.stage.set(Stage::Captured);
        }
        // SAFETY: The structure is the caller's writable local that BeginPaint
        // filled. Give Windows its own DC back whatever happened above.
        unsafe {
            let mut original = *ps;
            original.hdc = dc;
            return EndPaint(hwnd, &original);
        }
    }
    // SAFETY: Forwards the caller's own arguments.
    unsafe { EndPaint(hwnd, ps) }
}

pub(crate) unsafe extern "system" fn procedure(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    data: usize,
) -> LRESULT {
    // SAFETY: Unhandled messages and all native work go down the chain with
    // the original parameters.
    let default = || unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
    let pointer = data as *const Pane;
    if msg == WM_NCDESTROY {
        // SAFETY: Last message of this HWND. The subclass owned one reference.
        unsafe {
            RemoveWindowSubclass(hwnd, Some(procedure), ID);
            let pane = Rc::from_raw(pointer);
            guard(|| pane.frame.queue_scan());
        }
        return default();
    }
    // SAFETY: The subclass holds a reference until it is removed. Take another
    // one, because the control may be destroyed while it handles the message.
    let pane = unsafe {
        Rc::increment_strong_count(pointer);
        Rc::from_raw(pointer)
    };
    match msg {
        // A DC in wParam asks for a picture of the control, not for the window.
        WM_PAINT if wparam == 0 && pane.kind != Kind::Container => {
            let started = guard(|| Paint::start(pane.clone())).flatten();
            let result = default();
            if let Some((paint, outer)) = started {
                // Also restores the outer paint if an earlier step failed.
                if guard(|| paint.end(outer.clone())).is_none() {
                    let _ = CURRENT.try_with(|current| {
                        if let Ok(mut current) = current.try_borrow_mut() {
                            *current = outer;
                        }
                    });
                }
            }
            guard(|| pane.uncover());
            result
        }
        WM_ERASEBKGND | WM_PAINT if pane.kind == Kind::Container => {
            let result = default();
            guard(|| {
                pane.frame.clear_under(hwnd);
                pane.frame.clear_pages();
            });
            result
        }
        WM_ERASEBKGND => {
            if let Some(paint) = guard(|| current(hwnd)).flatten()
                && matches!(paint.stage.get(), Stage::Opening { .. })
            {
                paint.stage.set(Stage::Opening { erase: true });
                return 1;
            }
            default()
        }
        WM_THEMECHANGED | WM_SYSCOLORCHANGE | WM_SETTINGCHANGE => {
            pane.renew();
            default()
        }
        WM_SHOWWINDOW | WM_WINDOWPOSCHANGED => {
            let result = default();
            guard(|| pane.frame.queue_scan());
            result
        }
        WM_CHAR | WM_KEYDOWN | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_SETFOCUS | WM_KILLFOCUS
        | WM_SETTEXT | WM_PASTE | WM_CUT | WM_UNDO | WM_IME_COMPOSITION
            if pane.kind == Kind::Solid =>
        {
            let result = default();
            // SAFETY: Only query a window that can be gone by now.
            if unsafe { IsWindowVisible(hwnd) } != 0 {
                guard(|| pane.correct(None));
            }
            result
        }
        WM_MOUSEMOVE if pane.kind == Kind::Solid && wparam & 1 != 0 => {
            let result = default();
            guard(|| pane.correct(None));
            result
        }
        _ => default(),
    }
}
