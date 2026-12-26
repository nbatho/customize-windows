//! Temporary background pixels in native Explorer panes. Never copy text
//! into another window. Redraw by the original control restores its own pixels.
use super::*;
use customize_windows_core::glass_mask;
mod watch;
use std::ptr::null;
pub(in crate::windows) use watch::Watch;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;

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
const HEADER_MARK: usize = 0x43580000;
fn saved_header(raw: usize) -> Option<i32> {
    let height = raw.checked_sub(HEADER_MARK)?;
    (1..=0xffff).contains(&height).then_some(height as i32)
}
fn frame_mark(frame: HWND) -> usize {
    // SAFETY: The HWND owns this integer property, never a pointer.
    unsafe { GetPropW(frame, GLASS_KEY) as usize }
}
fn active(frame: HWND) -> bool {
    let raw = frame_mark(frame);
    raw == MARK || saved_header(raw).is_some()
}
fn mark_frame(frame: HWND, top: i32) -> bool {
    let raw = HEADER_MARK + top as usize;
    if saved_header(raw) != Some(top) {
        return false;
    }
    // SAFETY: Verify the scalar mark on this HWND before either pane
    // changes or DWM receives the client margin.
    unsafe {
        frame_mark(frame) == raw
            || ((active(frame) || frame_mark(frame) == 0)
                && SetPropW(frame, GLASS_KEY, raw as _) != 0
                && frame_mark(frame) == raw)
    }
}

// DwmExtendFrameIntoClientArea replaces *all* four edges. Explorer's XAML
// title and address bars already need the top edge, even after we disable
// the pane effect. Use the actual tab boundary, independent of scale.
fn header_height(frame: HWND) -> Option<i32> {
    // SAFETY: Only read the geometry of a visible child of this frame.
    // No cross-process pointers or titles are involved.
    unsafe {
        let mut client = RECT::default();
        if IsIconic(frame) != 0 || GetClientRect(frame, &mut client) == 0 {
            return None;
        }
        let mut tab = null_mut();
        loop {
            tab = FindWindowExW(frame, tab, w!("ShellTabWindowClass"), null());
            if tab.is_null() {
                return None;
            }
            let mut point = windows_sys::Win32::Foundation::POINT::default();
            if IsWindowVisible(tab) != 0
                && ClientToScreen(tab, &mut point) != 0
                && ScreenToClient(frame, &mut point) != 0
                && (1..client.bottom).contains(&point.y)
            {
                return Some(point.y);
            }
        }
    }
}

fn composition(frame: HWND, height: i32) -> bool {
    let enable = height > 0;
    if !enable && !active(frame) {
        return true;
    }
    // SAFETY: Mark before changing composition. DWM copies the typed
    // structure synchronously. No style, global alpha or input region changes.
    unsafe {
        if enable && !active(frame) {
            return false;
        }
        let raw = frame_mark(frame);
        let Some(top) = header_height(frame).or_else(|| saved_header(raw)) else {
            return false;
        };
        let margins = windows_sys::Win32::UI::Controls::MARGINS {
            cyTopHeight: top,
            cyBottomHeight: height,
            ..Default::default()
        };
        let result = DwmExtendFrameIntoClientArea(frame, &margins);
        #[cfg(test)]
        eprintln!("composition {enable}: {result:#x}");
        if result != 0 {
            return false;
        }
        enable
            || (frame_mark(frame) == raw
                && RemovePropW(frame, GLASS_KEY) as usize == raw
                && frame_mark(frame) == 0)
    }
}

pub(super) fn restore(frame: HWND) -> bool {
    let mut ok = composition(frame, 0);
    for child in children(frame) {
        ok &= reset(child);
    }
    ok
}

/// Points in different rows and columns of a pane. The mouse may rest on any
/// row, and Explorer then highlights that row across the whole list.
#[cfg(test)]
pub(super) fn lab_points(width: i32, height: i32) -> impl Iterator<Item = (i32, i32)> {
    let rows = [36, 47, 58, 69, 80, 91];
    let columns = [15, 35, 55, 75, 95];
    let share = |size: i32, part: i32| size * part / 100;
    rows.into_iter()
        .flat_map(move |y| columns.map(|x| (share(width, x), share(height, y))))
}

/// The color of most points: the background, not a highlight, text or icon.
#[cfg(test)]
pub(super) fn lab_common(colors: &[u32]) -> Option<u32> {
    let count = |color: u32| colors.iter().filter(|&&c| c == color).count();
    colors.iter().copied().max_by_key(|&color| count(color))
}

#[test]
fn a_highlighted_row_is_not_the_background() {
    // 26300.9974, light, 50%: the list below the mouse and everywhere else.
    let (row, own) = (0x8c8072, 0x7f7f7f);
    for hovered in 0..6 {
        let colors: Vec<u32> = lab_points(700, 450)
            .enumerate()
            .map(|(i, _)| match i {
                i if i / 5 == hovered => row,
                i if i % 7 == 0 => 0x112233 + i as u32,
                _ => own,
            })
            .collect();
        assert_eq!(lab_common(&colors), Some(own), "{hovered}");
    }
    // Rows are at most 40 pixels high at 100%, so one covers one row of points.
    let mut rows: Vec<i32> = lab_points(700, 450).map(|p| p.1).collect();
    rows.dedup();
    assert!(rows.windows(2).all(|two| two[1] - two[0] > 40));
    assert_eq!(lab_common(&[]), None);
}

#[cfg(test)]
pub(super) fn lab_backgrounds(frame: HWND) -> Vec<(usize, u32)> {
    let mut values = Vec::new();
    for hwnd in children(frame) {
        if let Some(kind) = pane(frame, hwnd) {
            // SAFETY: Sample the same interior points of the test control
            // before writing and after the synchronous native repaint.
            unsafe {
                let mut rect = RECT::default();
                if GetClientRect(hwnd, &mut rect) == 0 {
                    continue;
                }
                let dc = GetDC(hwnd);
                if !dc.is_null() {
                    let points = lab_points(rect.right, rect.bottom);
                    let colors: Vec<u32> = points.map(|(x, y)| GetPixel(dc, x, y)).collect();
                    ReleaseDC(hwnd, dc);
                    values.extend(lab_common(&colors).map(|color| (kind, color)));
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

#[derive(Clone)]
struct Pane {
    hwnd: HWND,
    kind: usize,
    size: (i32, i32),
    background: Option<u32>,
    // Fingerprint of our last complete output, never the pixels themselves.
    digest: Option<u64>,
}

fn dimensions(hwnd: HWND) -> Option<(i32, i32)> {
    let mut rect = RECT::default();
    // SAFETY: GetClientRect fills the local RECT synchronously.
    if unsafe { GetClientRect(hwnd, &mut rect) } == 0 {
        return None;
    }
    let (w, h) = (rect.right, rect.bottom);
    (w >= 90 && h >= 100 && i64::from(w) * i64::from(h) <= 9_000_000).then_some((w, h))
}

#[derive(Clone, Copy)]
struct Look {
    tint: u8,
    // Background confirmed on the other pane, for folders full of pictures.
    hint: Option<u32>,
    // Last retry: areas that are still black belong to the content.
    settled: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Painted {
    Done,
    // Glass is up, but part of the pane has not been drawn by Explorer yet.
    Settling,
    Missing,
}

fn paint(frame: HWND, region: &mut Pane, look: Look) -> Painted {
    let hwnd = region.hwnd;
    let (w, h) = region.size;
    // SAFETY: dimensions bounds a top-down 32-bit DIB. Flush before CPU
    // access, deselect before deletion, release both DCs on this UI thread.
    unsafe {
        let dc = GetDC(hwnd);
        if dc.is_null() {
            return Painted::Missing;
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
        let mut result = Painted::Missing;
        if !mem.is_null() && !bitmap.is_null() && !bits.is_null() {
            let prev = SelectObject(mem, bitmap);
            if !prev.is_null() {
                // A scroll can land between the two reads inside blend. Read
                // the new contents once more before giving up this turn.
                result = blend(frame, region, look, dc, mem, bits.cast())
                    .or_else(|| blend(frame, region, look, dc, mem, bits.cast()))
                    .unwrap_or(Painted::Missing);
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
        result
    }
}

/// `None` means the contents moved between the two reads.
///
/// # Safety
/// `bits` is the DIB selected into `mem`, sized for `region`. Both DCs belong
/// to the calling thread and stay valid for the call.
unsafe fn blend(
    frame: HWND,
    region: &mut Pane,
    look: Look,
    dc: HDC,
    mem: HDC,
    bits: *mut u32,
) -> Option<Painted> {
    let hwnd = region.hwnd;
    let (w, h) = region.size;
    let len = (w * h) as usize;
    // SAFETY: The caller bounds the DIB. Every slice ends before the next GDI
    // call that writes to it, and each GDI batch is flushed before CPU access.
    unsafe {
        let read_pane = || BitBlt(mem, 0, 0, w, h, dc, 0, 0, SRCCOPY) != 0 && GdiFlush() != 0;
        if !read_pane() {
            return Some(Painted::Missing);
        }
        let pixels = std::slice::from_raw_parts(bits, len);
        let ours = marked(hwnd);
        if ours && region.digest == Some(glass_mask::digest(pixels)) {
            return Some(Painted::Done);
        }
        region.digest = None;
        let previous = region.background.filter(|_| ours);
        let Some(bg) = previous.or_else(|| glass_mask::background(pixels, look.hint)) else {
            return Some(Painted::Missing);
        };
        let Some(mask) = glass_mask::Mask::prepare(
            pixels,
            w as usize,
            bg,
            look.tint,
            previous.is_some(),
            look.settled,
        ) else {
            // A different majority means Explorer switched its theme below
            // our material. Only this pane has to be drawn natively again.
            if previous.is_some()
                && glass_mask::background(pixels, None).is_some_and(|now| now != bg)
                && reset(hwnd)
            {
                region.background = None;
            }
            return Some(Painted::Missing);
        };
        let done = if mask.blank {
            Painted::Settling
        } else {
            Painted::Done
        };
        let fill = glass_mask::material(bg as u8, look.tint);
        let i = mask.sample;
        let (x, y) = (i as i32 % w, i as i32 / w);
        let expected = fill.swap_bytes() >> 8;
        if mask.unchanged {
            if !ours || GetPixel(dc, x, y) != expected {
                return Some(Painted::Missing);
            }
            region.background = Some(bg);
            region.digest = (!mask.blank).then(|| glass_mask::digest(pixels));
            return Some(done);
        }
        if dimensions(hwnd) != Some(region.size)
            || pane(frame, hwnd) != Some(region.kind)
            || !active(frame)
            || !(marked(hwnd)
                || (GetPropW(hwnd, PANE_KEY).is_null()
                    && SetPropW(hwnd, PANE_KEY, MARK as _) != 0
                    && marked(hwnd)))
            // Reuse the DIB. No slice of the first read survives
            // the GDI call and no window pixels persist in Watch.
            || !read_pane()
        {
            return Some(Painted::Missing);
        }
        let pixels = std::slice::from_raw_parts_mut(bits, len);
        #[cfg(test)]
        let samples: Vec<_> = pixels
            .iter()
            .copied()
            .enumerate()
            .step_by(17)
            .filter(|(_, c)| !glass_mask::native(*c, bg) && *c != fill)
            .take(64)
            .collect();
        let [left, top, right, bottom] = mask.apply(pixels)?.map(|n| n as i32);
        if !marked(hwnd)
            || dimensions(hwnd) != Some(region.size)
            || pane(frame, hwnd) != Some(region.kind)
            || !visible(frame)
            || !active(frame)
            || read(frame) != Some(ACRYLIC)
            || GetUpdateRect(hwnd, null_mut(), 0) != 0
        {
            return Some(Painted::Missing);
        }
        let digest = glass_mask::digest(pixels);
        // Keep the color even if verification fails. The next turn must be
        // able to tell our own material from a native repaint.
        region.background = Some(bg);
        // Write back only what changed. Copying the whole pane could undo
        // something Explorer drew elsewhere after the second read.
        // The RGB value alone cannot distinguish an opaque
        // dark fill from a real premultiplied DWM pixel.
        let written = BitBlt(
            dc,
            left,
            top,
            right - left,
            bottom - top,
            mem,
            left,
            top,
            SRCCOPY,
        ) != 0
            && GdiFlush() != 0
            && GetPixel(dc, x, y) == expected
            && BitBlt(mem, 0, 0, 1, 1, dc, x, y, SRCCOPY) != 0
            && GdiFlush() != 0;
        // GDI wrote the first DWORD. Read it only after
        // flushing, after the original slice's last use.
        let ok = written && bits.read() == fill;
        #[cfg(test)]
        let ok = {
            let mut ok = ok;
            let same = samples
                .iter()
                .filter(|&&(j, c)| GetPixel(dc, j as i32 % w, j as i32 / w) == c.swap_bytes() >> 8)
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
                            && GetAncestor(WindowFromPoint(point), GA_ROOT) == root
                            && GetPixel(screen, point.x, point.y) == c.swap_bytes() >> 8
                    })
                    .count();
                ReleaseDC(null_mut(), screen);
                eprintln!("Visible foreground unchanged {visible}/{}", samples.len());
                ok &= !samples.is_empty() && visible == samples.len();
            }
            eprintln!(
                "{} {w}x{h} bg={bg:08x} material={fill:08x} ok={ok}",
                class(hwnd)
            );
            ok
        };
        if !ok {
            return Some(Painted::Missing);
        }
        region.digest = (!mask.blank).then_some(digest);
        Some(done)
    }
}

#[derive(Clone, Default)]
pub(super) struct Layout {
    panes: Vec<Pane>,
    dpi: u32,
    margin: i32,
}

impl Layout {
    pub(super) fn counts(&self) -> [usize; 2] {
        let mut counts = [0; 2];
        for region in &self.panes {
            counts[region.kind] += 1;
        }
        counts
    }

    fn discover(frame: HWND) -> Option<Self> {
        let mut layout = Self::default();
        let mut client = RECT::default();
        // SAFETY: Convert each visible child's origin to this frame's client
        // coordinates, including negative monitor origins. No HWND is owned.
        unsafe {
            layout.dpi = GetDpiForWindow(frame);
            if layout.dpi == 0 || GetClientRect(frame, &mut client) == 0 {
                return None;
            }
            for hwnd in children(frame) {
                let Some(kind) = pane(frame, hwnd) else {
                    // Hidden tabs may return later. Don't leave a mark or
                    // old material on a superseded control.
                    if marked(hwnd) && !reset(hwnd) {
                        return None;
                    }
                    continue;
                };
                let mut origin = windows_sys::Win32::Foundation::POINT::default();
                if ClientToScreen(hwnd, &mut origin) == 0
                    || ScreenToClient(frame, &mut origin) == 0
                    || !(0..client.bottom).contains(&origin.y)
                {
                    return None;
                }
                layout.margin = layout.margin.max(client.bottom - origin.y);
                layout.panes.push(Pane {
                    hwnd,
                    kind,
                    size: dimensions(hwnd)?,
                    background: None,
                    digest: None,
                });
            }
        }
        // The sidebar is almost entirely background. Confirm its color first
        // so it can stand in for a list that is covered by thumbnails.
        layout.panes.sort_by_key(|p| std::cmp::Reverse(p.kind));
        (!layout.counts().contains(&0)).then_some(layout)
    }
}

// A missing pane during navigation is transient, and so is a pane that keeps
// moving below us during a scroll. Err carries what is still on screen, so the
// watcher can try again without flashing the whole window back to opaque. It
// owns the bounded retries and restores both regions if they run out.
fn refresh(
    frame: HWND,
    tint: u8,
    old: &Layout,
    dirty: Option<HWND>,
    settled: bool,
) -> Result<Layout, Layout> {
    // A new theme, restore from minimized, or a change of tint invalidates
    // all previously painted colors. Remove the old extension before asking
    // Explorer to draw its native (often zero-alpha) pixels again.
    if old.panes.is_empty() && active(frame) && !restore(frame) {
        return Err(Layout::default());
    }
    // Only an extended margin makes our alpha visible. Before that, partial
    // work would show up as a dark block and has to be taken back.
    let live = active(frame) && old.margin > 0;
    let give_up = |mut layout: Layout| -> Result<Layout, Layout> {
        if live {
            // Zero never matches a real DPI, so the next turn sets the margins.
            layout.dpi = 0;
            return Err(layout);
        }
        restore(frame);
        Err(Layout::default())
    };
    let Some(mut layout) = Layout::discover(frame) else {
        return give_up(old.clone());
    };
    let moved = old.margin != layout.margin || old.dpi != layout.dpi;
    // A fresh DWM margin exposes zero-alpha GDI content. First mark and
    // repaint both controls while the native frame still protects them.
    let extend = moved || !active(frame);
    if !header_height(frame).is_some_and(|top| mark_frame(frame, top)) {
        return give_up(old.clone());
    }
    let mut hint = old.panes.iter().find_map(|p| p.background);
    let mut result = Painted::Done;
    for region in &mut layout.panes {
        let previous = old
            .panes
            .iter()
            .find(|p| p.hwnd == region.hwnd && p.kind == region.kind);
        if let Some(p) = previous.filter(|_| marked(region.hwnd)) {
            region.background = p.background;
            if p.size == region.size {
                region.digest = p.digest;
                if !moved && p.digest.is_some() && dirty.is_some_and(|h| h != region.hwnd) {
                    continue;
                }
            }
        } else if !reset(region.hwnd) {
            return give_up(old.clone());
        }
        let look = Look {
            tint,
            hint,
            settled,
        };
        match paint(frame, region, look) {
            Painted::Done => {}
            Painted::Settling if result == Painted::Done => result = Painted::Settling,
            Painted::Settling => {}
            Painted::Missing => {
                result = Painted::Missing;
                if !live {
                    break;
                }
            }
        }
        hint = region.background.or(hint);
    }
    if result == Painted::Missing {
        return give_up(layout);
    }
    if extend && !composition(frame, layout.margin) {
        restore(frame);
        return Err(Layout::default());
    }
    if result == Painted::Settling {
        Err(layout)
    } else {
        Ok(layout)
    }
}

pub(super) fn draw(frame: HWND, tint: u8) -> Option<Layout> {
    if !explorer(frame)
        || read(frame) != Some(ACRYLIC)
        || baseline(marker(frame)) != Some(DWMSBT_TABBEDWINDOW)
    {
        return None;
    }
    // A folder with dark pictures is already usable here. The watcher settles
    // those areas, so don't take the glass away again in between.
    let (Ok(layout) | Err(layout)) = refresh(frame, tint, &Layout::default(), None, false);
    if layout.panes.is_empty() {
        restore(frame);
        return None;
    }
    Some(layout)
}

#[cfg(test)]
pub(super) fn lab_repaint(frame: HWND, tint: u8, layout: Layout) -> Option<Layout> {
    for region in &layout.panes {
        // SAFETY: Force a native redraw only on marked panes of the supplied
        // disposable frame. No timing or pixel data is retained across runs.
        if !marked(region.hwnd)
            || unsafe {
                RedrawWindow(
                    region.hwnd,
                    null(),
                    null_mut(),
                    RDW_INVALIDATE | RDW_ERASE | RDW_UPDATENOW,
                )
            } == 0
        {
            return None;
        }
    }
    refresh(frame, tint, &layout, None, false).ok()
}
