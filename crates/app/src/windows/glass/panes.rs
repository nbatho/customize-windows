//! Temporary background pixels in native Explorer panes. Never copy text
//! into another window. Redraw by the original control restores its own pixels.
use super::*;
use customize_windows_core::glass_mask;
use std::cell::Cell;
use std::ptr::null;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};

const PANE_KEY: *const u16 = w!("CustomizeWindows.PaneBackground.v1");
const MARK: usize = 0x43575001;
pub(in crate::windows) const TIMER: usize = 553;

fn class(hwnd: HWND) -> String {
    let mut buf = [0u16; 96];
    // SAFETY: The output length is in UTF-16 units.
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

pub(super) fn children(frame: HWND) -> Vec<HWND> {
    unsafe extern "system" fn collect(h: HWND, ctx: isize) -> i32 {
        // SAFETY: Synchronous callback borrows a live vector on this thread.
        unsafe { (&mut *(ctx as *mut Vec<HWND>)).push(h) };
        1
    }
    let mut children = Vec::<HWND>::new();
    // SAFETY: EnumChildWindows never retains the callback context.
    unsafe {
        EnumChildWindows(
            frame,
            Some(collect),
            (&mut children as *mut Vec<HWND>) as isize,
        );
    }
    children
}

pub(super) fn pane(frame: HWND, hwnd: HWND) -> Option<usize> {
    // SAFETY: Borrowed child handles only, limited parent walk stops at the frame.
    unsafe {
        if IsChild(frame, hwnd) == 0 || IsWindowVisible(hwnd) == 0 {
            return None;
        }
        let kind = class(hwnd);
        let (mut pid, mut owner) = (0, 0);
        GetWindowThreadProcessId(hwnd, &mut pid);
        GetWindowThreadProcessId(frame, &mut owner);
        if pid == 0 || pid != owner {
            return None;
        }
        if kind == "SysTreeView32" && class(GetParent(hwnd)) == "NamespaceTreeControl" {
            return Some(1);
        }
        if kind != "DirectUIHWND" && kind != "SysListView32" {
            return None;
        }
        let mut p = GetParent(hwnd);
        while !p.is_null() && p != frame {
            if class(p) == "SHELLDLL_DefView" {
                return Some(0);
            }
            p = GetParent(p);
        }
    }
    None
}

fn marked(hwnd: HWND) -> bool {
    // SAFETY: Static key, opaque scalar, no dereference.
    unsafe { GetPropW(hwnd, PANE_KEY) as usize == MARK }
}

fn reset(hwnd: HWND) -> bool {
    if !marked(hwnd) {
        return true;
    }
    // SAFETY: Invalidate only our marked client so Explorer redraws the
    // current contents, even if the user navigated to another directory.
    unsafe {
        RedrawWindow(
            hwnd,
            null(),
            null_mut(),
            RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_UPDATENOW,
        ) != 0
            && RemovePropW(hwnd, PANE_KEY) as usize == MARK
            && !marked(hwnd)
    }
}

const GLASS_KEY: *const u16 = w!("CustomizeWindows.PaneGlass.v1");
fn active(frame: HWND) -> bool {
    // SAFETY: Scalar marker tied to this top-level HWND's lifetime.
    unsafe { GetPropW(frame, GLASS_KEY) as usize == MARK }
}
fn composition(frame: HWND, enable: bool) -> bool {
    if !enable && !active(frame) {
        return true;
    }
    // SAFETY: Mark before changing composition. DWM copies the typed
    // structure synchronously. No style, global alpha or input region changes.
    unsafe {
        if enable
            && !active(frame)
            && (!GetPropW(frame, GLASS_KEY).is_null()
                || SetPropW(frame, GLASS_KEY, MARK as _) == 0
                || !active(frame))
        {
            return false;
        }
        // Native Tabbed Explorer on the verified build restores with no
        // additional client margins. Extend only below the command bar.
        let mut margins = windows_sys::Win32::UI::Controls::MARGINS::default();
        if enable {
            let mut client = RECT::default();
            if GetClientRect(frame, &mut client) == 0 {
                return false;
            }
            for child in children(frame) {
                if pane(frame, child).is_some() {
                    let mut top = windows_sys::Win32::Foundation::POINT::default();
                    if ClientToScreen(child, &mut top) == 0 || ScreenToClient(frame, &mut top) == 0
                    {
                        return false;
                    }
                    margins.cyBottomHeight = margins.cyBottomHeight.max(client.bottom - top.y);
                }
            }
            if margins.cyBottomHeight <= 0 || margins.cyBottomHeight > client.bottom {
                return false;
            }
        }
        let result = DwmExtendFrameIntoClientArea(frame, &margins);
        #[cfg(test)]
        eprintln!("composition {enable}: {result:#x}");
        if result != 0 {
            return false;
        }
        enable || (RemovePropW(frame, GLASS_KEY) as usize == MARK && !active(frame))
    }
}

pub(super) fn restore(frame: HWND) -> bool {
    let mut ok = composition(frame, false);
    for child in children(frame) {
        ok &= reset(child);
    }
    ok
}

#[cfg(test)]
pub(super) fn lab_backgrounds(frame: HWND) -> Vec<(usize, u32)> {
    let mut values = Vec::new();
    for hwnd in children(frame) {
        if let Some(kind) = pane(frame, hwnd) {
            // SAFETY: Sample the same interior point of the test control
            // before writing and after the synchronous native repaint.
            unsafe {
                let mut rect = RECT::default();
                if GetClientRect(hwnd, &mut rect) == 0 {
                    continue;
                }
                let dc = GetDC(hwnd);
                if !dc.is_null() {
                    let sample = GetPixel(dc, rect.right * 3 / 4, rect.bottom * 3 / 4);
                    ReleaseDC(hwnd, dc);
                    values.push((kind, sample));
                }
            }
        }
    }
    values.sort_unstable();
    values
}

pub(super) fn pending(frame: HWND) -> bool {
    active(frame) || children(frame).into_iter().any(marked)
}

fn paint(hwnd: HWND, tint: u8) -> bool {
    let mut rect = RECT::default();
    // SAFETY: Use a bounded top-down 32-bit DIB and a private memory DC.
    // Flush GDI before accessing the slice, restore selection before deletion
    // and release the borrowed client DC on this thread. Never read the screen.
    unsafe {
        if GetClientRect(hwnd, &mut rect) == 0 {
            return false;
        }
        let (w, h) = (rect.right, rect.bottom);
        if w < 90 || h < 100 || i64::from(w) * i64::from(h) > 9_000_000 {
            return false;
        }
        let dc = GetDC(hwnd);
        if dc.is_null() {
            return false;
        }
        let mem = CreateCompatibleDC(dc);
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
        bmi.bmiHeader.biWidth = w;
        bmi.bmiHeader.biHeight = -h;
        bmi.bmiHeader.biPlanes = 1;
        bmi.bmiHeader.biBitCount = 32;
        let mut bits = null_mut();
        let bitmap = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        let mut ok = false;
        if !mem.is_null() && !bitmap.is_null() && !bits.is_null() {
            let prev = SelectObject(mem, bitmap);
            if !prev.is_null() && BitBlt(mem, 0, 0, w, h, dc, 0, 0, SRCCOPY) != 0 && GdiFlush() != 0
            {
                let pixels = std::slice::from_raw_parts_mut(bits.cast::<u32>(), (w * h) as usize);
                if let Some(bg) = glass_mask::background(pixels) {
                    #[cfg(test)]
                    let samples: Vec<_> = pixels
                        .iter()
                        .copied()
                        .enumerate()
                        .step_by(17)
                        .filter(|(_, c)| *c != bg)
                        .take(64)
                        .collect();
                    let sample = pixels.len() * 3 / 4 + w as usize / 2;
                    let fill = glass_mask::material(bg as u8, tint);
                    let count = glass_mask::mask(pixels, w as usize, bg, |_, _| fill);
                    let check = pixels
                        .iter()
                        .enumerate()
                        .skip(sample)
                        .find_map(|(i, &p)| (p == fill).then_some(i));
                    if count > pixels.len() / 3
                        && let Some(i) = check
                    {
                        let (x, y) = (i as i32 % w, i as i32 / w);
                        let expected = pixels[i].swap_bytes() >> 8;
                        if GetPixel(dc, x, y) == bg & 0xffffff
                            && (marked(hwnd)
                                || (GetPropW(hwnd, PANE_KEY).is_null()
                                    && SetPropW(hwnd, PANE_KEY, MARK as _) != 0
                                    && marked(hwnd)))
                        {
                            // The RGB value alone cannot distinguish an opaque
                            // dark fill from a real premultiplied DWM pixel.
                            ok = BitBlt(dc, 0, 0, w, h, mem, 0, 0, SRCCOPY) != 0
                                && GdiFlush() != 0
                                && GetPixel(dc, x, y) == expected
                                && BitBlt(mem, 0, 0, 1, 1, dc, x, y, SRCCOPY) != 0
                                && GdiFlush() != 0;
                            // GDI wrote the first DWORD. Read it only after
                            // flushing, after the original slice's last use.
                            if ok {
                                let observed = bits.cast::<u32>().read();
                                #[cfg(test)]
                                eprintln!("BGRA readback {observed:08x}");
                                ok = observed == fill;
                            }
                            #[cfg(test)]
                            {
                                let same = samples
                                    .iter()
                                    .filter(|&&(j, c)| {
                                        GetPixel(dc, j as i32 % w, j as i32 / w)
                                            == c.swap_bytes() >> 8
                                    })
                                    .count();
                                eprintln!("Foreground samples unchanged {same}/{}", samples.len());
                                ok &= same == samples.len();
                                if std::env::var_os("CW_VISUAL").is_some() {
                                    // Only known lab pixels in the unobstructed test
                                    // frame, after desktop composition. Store no image.
                                    DwmFlush();
                                    let root = GetAncestor(hwnd, GA_ROOT);
                                    let screen = GetDC(null_mut());
                                    let visible = samples
                                        .iter()
                                        .filter(|&&(j, c)| {
                                            let mut point = windows_sys::Win32::Foundation::POINT {
                                                x: j as i32 % w,
                                                y: j as i32 / w,
                                            };
                                            ClientToScreen(hwnd, &mut point) != 0
                                                && GetAncestor(WindowFromPoint(point), GA_ROOT)
                                                    == root
                                                && GetPixel(screen, point.x, point.y)
                                                    == c.swap_bytes() >> 8
                                        })
                                        .count();
                                    ReleaseDC(null_mut(), screen);
                                    eprintln!(
                                        "Visible foreground unchanged {visible}/{}",
                                        samples.len()
                                    );
                                    ok &= !samples.is_empty() && visible == samples.len();
                                }
                            }
                            #[cfg(test)]
                            eprintln!(
                                "{} {}x{} bg={bg:08x} material={fill:08x} changed={count} ok={ok}",
                                class(hwnd),
                                w,
                                h
                            );
                        }
                    }
                }
            }
            if !prev.is_null() {
                SelectObject(mem, prev);
            }
        }
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
        if !mem.is_null() {
            DeleteDC(mem);
        }
        ReleaseDC(hwnd, dc);
        if !ok {
            reset(hwnd);
        }
        ok
    }
}

pub(super) fn draw(frame: HWND, tint: u8) -> [usize; 2] {
    let mut counts = [0; 2];
    if !explorer(frame) || read(frame) != Some(ACRYLIC) {
        return counts;
    }
    if baseline(marker(frame)) != Some(DWMSBT_TABBEDWINDOW) {
        return counts;
    }
    if !composition(frame, true) {
        restore(frame);
        return counts;
    }
    for child in children(frame) {
        // Both descendants must belong to this frame's Explorer process.
        if let Some(kind) = pane(frame, child)
            && reset(child)
            && paint(child, tint)
        {
            counts[kind] += 1;
        }
    }
    if counts.contains(&0) {
        restore(frame);
        return [0, 0];
    }
    counts
}

thread_local! {
    static OWNER:Cell<HWND>=const{Cell::new(null_mut())};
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
    if h.is_null() || owner.is_null() {
        return;
    }
    // SAFETY: Callback runs on the owner thread. Only schedule one repaint
    // after Explorer has settled. Do not read or forward accessibility data.
    unsafe {
        if event == EVENT_OBJECT_DESTROY {
            if object == 0 && GetForegroundWindow() != h {
                SetTimer(owner, TIMER, 125, None);
            }
            return;
        }
        let root = GetAncestor(h, GA_ROOT);
        if root == GetForegroundWindow() && class(root) == "CabinetWClass" {
            SetTimer(owner, TIMER, 125, None);
        }
    }
}

#[derive(Default)]
pub(in crate::windows) struct Watch {
    hooks: Vec<HWINEVENTHOOK>,
    tint: u8,
}

impl Watch {
    pub fn start(&mut self, owner: HWND, tint: u8) -> bool {
        self.tint = tint;
        // SAFETY: Only subscribe out of context to the shell PID. No remote
        // callback or data pointer. Hooks and timer belong to the UI thread.
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(GetShellWindow(), &mut pid);
            if pid == 0 {
                return false;
            }
            OWNER.set(owner);
            for (first, last) in [
                (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
                (EVENT_OBJECT_DESTROY, EVENT_OBJECT_DESTROY),
                (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
                (EVENT_SYSTEM_SCROLLINGEND, EVENT_SYSTEM_SCROLLINGEND),
                (EVENT_OBJECT_REORDER, EVENT_OBJECT_SELECTIONWITHIN),
                (EVENT_OBJECT_VALUECHANGE, EVENT_OBJECT_VALUECHANGE),
                (EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE),
            ] {
                let hook = SetWinEventHook(
                    first,
                    last,
                    null_mut(),
                    Some(changed),
                    pid,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                );
                if hook.is_null() {
                    self.stop();
                    return false;
                }
                self.hooks.push(hook);
            }
        }
        true
    }

    pub fn stop(&mut self) {
        // SAFETY: Release only the handles registered by start on this thread.
        unsafe {
            for hook in self.hooks.drain(..) {
                UnhookWinEvent(hook);
            }
            let owner = OWNER.replace(null_mut());
            if !owner.is_null() {
                KillTimer(owner, TIMER);
            }
        }
    }

    pub fn dispatch(&self, window: HWND) {
        // SAFETY: One-shot owner timer. Borrow the current foreground HWND.
        let frame = unsafe {
            KillTimer(window, TIMER);
            GetForegroundWindow()
        };
        if !frame.is_null() && !self.hooks.is_empty() && explorer(frame) && active(frame) {
            draw(frame, self.tint);
        }
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        self.stop();
    }
}
