//! Isolated, explicitly supplied disposable frame only. No screenshots.
use super::*;
use std::ptr::null;
use windows_sys::Win32::Foundation::{POINT, RECT};
use windows_sys::Win32::Graphics::Dwm::DwmFlush;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::SystemServices::{SS_BLACKRECT, SS_WHITERECT};

#[test]
#[ignore = "Read only frame geometry and glass markers on the test desktop"]
fn inspect_glass_layout() {
    for frame in frames().into_iter().filter(|h| explorer(*h) && visible(*h)) {
        let mut client = RECT::default();
        let mut origin = POINT::default();
        // SAFETY: Read scalar geometry of visible Explorer frames only. No
        // titles, text, pixel data or handles are stored by this probe.
        unsafe {
            assert_ne!(GetClientRect(frame, &mut client), 0);
            assert_ne!(ClientToScreen(frame, &mut origin), 0);
            eprintln!(
                "{} x {} backdrop={:?} saved={:?} panes={} focus={}",
                client.right,
                client.bottom,
                read(frame),
                baseline(marker(frame)),
                panes::pending(frame),
                GetForegroundWindow() == frame
            );
            for child in panes::children(frame) {
                let mut bounds = RECT::default();
                if IsWindowVisible(child) == 0
                    || GetWindowRect(child, &mut bounds) == 0
                    || (bounds.right - bounds.left < client.right / 2
                        && panes::pane(frame, child).is_none())
                {
                    continue;
                }
                let mut buf = [0; 96];
                let len = GetClassNameW(child, buf.as_mut_ptr(), 96);
                eprintln!(
                    "{} x={} y={} w={} h={}",
                    String::from_utf16_lossy(&buf[..len.max(0) as usize]),
                    bounds.left - origin.x,
                    bounds.top - origin.y,
                    bounds.right - bounds.left,
                    bounds.bottom - bounds.top
                );
            }
        }
    }
}

pub(super) struct Scene {
    windows: [HWND; 2],
    frame: HWND,
    pub valid: std::cell::Cell<bool>,
}
fn settle() {
    // SAFETY: Wait for the lab redraw before sampling a few color values.
    unsafe {
        DwmFlush();
    }
    std::thread::sleep(std::time::Duration::from_millis(540));
}
impl Scene {
    pub fn new(frame: HWND) -> Self {
        let mut windows = [null_mut(); 2];
        // SAFETY: Test owns both temporary static controls. Only reposition
        // the caller's dedicated lab window, closed by the test harness.
        unsafe {
            ShowWindow(frame, SW_RESTORE);
            SetWindowPos(frame, HWND_TOPMOST, 20, 20, 980, 620, SWP_SHOWWINDOW);
            for (i, style) in [SS_BLACKRECT, SS_WHITERECT].into_iter().enumerate() {
                windows[i] = CreateWindowExW(
                    WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
                    w!("STATIC"),
                    null(),
                    WS_POPUP | style | windows_sys::Win32::System::SystemServices::SS_NOTIFY,
                    20,
                    20,
                    980,
                    620,
                    null_mut(),
                    null_mut(),
                    null_mut(),
                    null(),
                );
                assert!(!windows[i].is_null());
            }
        }
        let scene = Self {
            windows,
            frame,
            valid: std::cell::Cell::new(true),
        };
        scene.show(0);
        scene
    }
    fn fill(&self, index: usize) {
        let rect = RECT {
            left: 0,
            top: 0,
            right: 1080,
            bottom: 660,
        };
        // SAFETY: Paints one test window of this thread, frees what it made.
        unsafe {
            let dc = GetDC(self.windows[index]);
            let brush = CreateSolidBrush(if index == 0 { 0 } else { 0xffffff });
            FillRect(dc, &rect, brush);
            DeleteObject(brush);
            ReleaseDC(self.windows[index], dc);
            GdiFlush();
        }
    }
    pub fn show(&self, index: usize) {
        // SAFETY: Both test windows are owned by this thread and placed
        // immediately below the disposable frame, never above the shell.
        unsafe {
            SetWindowPos(
                self.windows[index],
                HWND_TOPMOST,
                20,
                20,
                1080,
                660,
                SWP_SHOWWINDOW | SWP_NOACTIVATE,
            );
            ShowWindow(self.windows[1 - index], SW_HIDE);
            UpdateWindow(self.windows[index]);
            self.fill(index);
            SetForegroundWindow(self.frame);
            SetWindowPos(
                self.frame,
                HWND_TOPMOST,
                0,
                0,
                0,
                0,
                SWP_NOSIZE | SWP_NOMOVE | SWP_SHOWWINDOW,
            );
        }
        settle();
        // The control paints itself in a system gray when the frame has moved.
        self.fill(index);
        // SAFETY: Waits for the desktop to show it.
        unsafe { DwmFlush() };
        std::thread::sleep(std::time::Duration::from_millis(120));
        // SAFETY: Verify the test swatch in its own exposed right margin only.
        unsafe {
            let mut color = u32::MAX;

            if WindowFromPoint(POINT { x: 1050, y: 340 }) == self.windows[index] {
                let dc = GetDC(null_mut());
                color = GetPixel(dc, 1050, 340);
                ReleaseDC(null_mut(), dc);
            }
            eprintln!("mat {index} visible={color:08x}");
            self.valid
                .set(self.valid.get() && color == if index == 0 { 0 } else { 0xffffff });
        }
    }
    pub fn resize(&self, width: i32, height: i32) {
        // SAFETY: Only the size of the caller's dedicated lab window.
        unsafe {
            SetWindowPos(
                self.frame,
                null_mut(),
                20,
                20,
                width,
                height,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        std::thread::sleep(std::time::Duration::from_millis(1000));
    }

    /// Windows turns the glass of every other window off, so a window without
    /// the focus says nothing.
    fn active(&self) -> bool {
        for _ in 0..3 {
            // SAFETY: Asks for the focus of the disposable frame. The class of
            // the window that has it instead is read, never its title.
            unsafe {
                let front = GetForegroundWindow();
                if front == self.frame {
                    return true;
                }
                let mut name = [0u16; 96];
                let n = GetClassNameW(front, name.as_mut_ptr(), 96).max(0) as usize;
                eprintln!("In front instead: {}", String::from_utf16_lossy(&name[..n]));
                SetForegroundWindow(self.frame);
            }
            settle();
        }
        false
    }

    /// Compares the bar and the page on black and on white.
    pub fn look(&self, when: &str) -> Look {
        let mut look = Look::default();
        for _ in 0..3 {
            look = Look::default();
            self.valid.set(true);
            let mut active = true;
            for index in 0..2 {
                self.show(index);
                active &= self.active();
                look.bar[index] = bar_colors(self.frame);
                look.page[index] = page_colors(self.frame);
                // SAFETY: Read the foreground HWND again after sampling.
                active &= unsafe { GetForegroundWindow() } == self.frame;
            }
            look.fair = active && self.valid.get();
            eprintln!(
                "Page {when}: active={active} mats={} bar={:06x?}",
                self.valid.get(),
                look.bar
            );
            if look.complete() && follows(&look.bar).contains(&true) {
                break;
            }
        }
        let points = follows(&look.page);
        eprintln!(
            "{} of {} points follow the background",
            count(&points),
            points.len()
        );
        for row in points.chunks(12) {
            let row = row.iter().map(|&clear| if clear { '.' } else { '#' });
            eprintln!("  {}", row.collect::<String>());
        }
        // The most common colors that stay. Only a few, some are pictures.
        let mut solid: Vec<(usize, usize, u32)> = Vec::new();
        for (i, _) in points.iter().enumerate().filter(|(_, clear)| !**clear) {
            let color = look.page[0][i];
            match solid.iter_mut().find(|entry| entry.2 == color) {
                Some(entry) => entry.0 += 1,
                None => solid.push((1, i, color)),
            }
        }
        solid.sort_by_key(|entry| std::cmp::Reverse(entry.0));
        for (times, point, color) in solid.into_iter().take(3) {
            eprintln!("Point {point} and {times} in all are {color:06x}, layers below:");
            page_layers(self.frame, point);
        }
        look
    }

    pub fn read(&self) -> [u32; 2] {
        let mut samples = [u32::MAX; 2];
        for h in panes::children(self.frame) {
            if let Some(k) = panes::pane(self.frame, h) {
                let mut r = RECT::default();
                // SAFETY: Writes one local rectangle.
                if unsafe { GetClientRect(h, &mut r) } == 0 {
                    continue;
                }
                let mut colors = Vec::new();
                for (x, y) in panes::lab_points(r.right, r.bottom) {
                    // SAFETY: Sample only known interior points on the
                    // disposable client, none that another window covers.
                    unsafe {
                        let mut p = POINT { x, y };
                        let converted = ClientToScreen(h, &mut p);
                        let root = GetAncestor(WindowFromPoint(p), GA_ROOT);
                        if converted != 0 && root == self.frame {
                            let dc = GetDC(null_mut());
                            colors.push(GetPixel(dc, p.x, p.y));
                            ReleaseDC(null_mut(), dc);
                            continue;
                        }
                        let mut b = [0u16; 64];
                        let n = GetClassNameW(root, b.as_mut_ptr(), 64);
                        eprintln!(
                            "Point {},{} mapped={converted} root={} mat={} fg={}",
                            p.x,
                            p.y,
                            String::from_utf16_lossy(&b[..n as usize]),
                            self.windows.contains(&root),
                            GetForegroundWindow() == self.frame
                        );
                    }
                }
                if let Some(color) = panes::lab_common(&colors) {
                    samples[k] = color;
                }
            }
        }
        samples
    }
}
/// Colors on black and on white, at the same points.
#[derive(Default)]
pub(super) struct Look {
    bar: [Vec<u32>; 2],
    page: [Vec<u32>; 2],
    // The window had the focus and the right color behind it.
    fair: bool,
}

impl Look {
    fn complete(&self) -> bool {
        self.fair
            && self.page.iter().all(|samples| samples.len() == 144)
            && self.bar.iter().all(|samples| samples.len() == 3)
    }
}

/// On a white backing the same pixel must brighten. A failed GetPixel
/// yields CLR_INVALID, which would otherwise look like pure white.
pub(super) fn brightening(dark: u32, light: u32) -> u32 {
    if dark == u32::MAX || light == u32::MAX {
        return 0;
    }
    (light & 255).saturating_sub(dark & 255)
}

fn follows([dark, light]: &[Vec<u32>; 2]) -> Vec<bool> {
    dark.iter()
        .zip(light)
        .map(|(&a, &b)| brightening(a, b) > 4)
        .collect()
}

fn count(points: &[bool]) -> usize {
    points.iter().filter(|&&clear| clear).count()
}

/// A page is only at fault while the command bar above it shows glass.
pub(super) fn verdict(opened: &Look, grown: &Look) -> Result<(), &'static str> {
    let points = [opened, grown].map(|look| {
        let points = follows(&look.page);
        (count(&points), points.len())
    });
    // Cards, pictures and text may stay solid, not the space around them.
    let clear = points.map(|(clear, total)| total > 0 && clear * 3 > total);
    for (look, clear) in [opened, grown].into_iter().zip(clear) {
        if !look.complete() || (!clear && !follows(&look.bar).contains(&true)) {
            return Err(
                "INCONCLUSIVE: the window was covered, lost the focus or shows no glass at all",
            );
        }
    }
    if !clear[0] {
        return Err("the page is still solid");
    }
    // Pictures can load in between. A strip along two edges is more.
    if !clear[1] || points[1].0 + points[1].1 / 8 < points[0].0 {
        return Err("a part of the page is solid after the window was made larger");
    }
    Ok(())
}

#[test]
fn a_darker_page_on_white_does_not_prove_glass() {
    assert_eq!(brightening(32, u32::MAX), 0);
    assert_eq!(brightening(u32::MAX, 224), 0);
    assert_eq!(
        follows(&[vec![32; 3], vec![36, 37, 0]]),
        [false, true, false]
    );
    let mut reversed = Look {
        fair: true,
        bar: [vec![32; 3], vec![224; 3]],
        page: [vec![224; 144], vec![32; 144]],
    };
    assert_eq!(
        verdict(&reversed, &reversed),
        Err("the page is still solid")
    );
    reversed.bar.swap(0, 1);
    assert!(
        verdict(&reversed, &reversed)
            .unwrap_err()
            .starts_with("INCONCLUSIVE")
    );
}

#[test]
fn a_window_without_the_focus_says_nothing_about_its_page() {
    let look = |bar: bool, page: usize, fair: bool| Look {
        bar: [vec![0x80; 3], vec![if bar { 0xe0 } else { 0x80 }; 3]],
        page: [
            vec![0x80; 144],
            (0..144)
                .map(|i| if i < page { 0xe0 } else { 0x80 })
                .collect(),
        ],
        fair,
    };
    let good = look(true, 144, true);
    let gallery = look(true, 96, true);
    assert_eq!(verdict(&good, &good), Ok(()));
    assert_eq!(verdict(&gallery, &look(true, 90, true)), Ok(()));
    let mut missing = look(true, 144, true);
    missing.page[0].clear();
    let mut partial = look(true, 144, true);
    partial.page[1].pop();
    for lost in [
        look(false, 0, true),
        look(true, 0, false),
        look(true, 144, false),
        missing,
        partial,
    ] {
        assert!(
            verdict(&lost, &good)
                .unwrap_err()
                .starts_with("INCONCLUSIVE")
        );
        assert!(
            verdict(&good, &lost)
                .unwrap_err()
                .starts_with("INCONCLUSIVE")
        );
    }
    let solid = look(true, 0, true);
    assert!(verdict(&look(true, 48, true), &gallery).is_err());
    assert_eq!(verdict(&look(true, 49, true), &gallery), Ok(()));
    assert_eq!(verdict(&gallery, &look(true, 78, true)), Ok(()));
    assert!(verdict(&gallery, &look(true, 77, true)).is_err());
    assert_eq!(verdict(&solid, &solid), Err("the page is still solid"));
    // Reported on 26300.9974 for Home and Gallery.
    assert!(verdict(&good, &look(true, 94, true)).is_err());
    assert!(verdict(&gallery, &look(true, 31, true)).is_err());
    let covered = Look::default();
    assert!(
        verdict(&covered, &good)
            .unwrap_err()
            .starts_with("INCONCLUSIVE")
    );
}

/// Three points between the last button and Details, just above the panes.
fn bar_points(frame: HWND) -> Vec<POINT> {
    let mut client = RECT::default();
    let mut top = i32::MAX;
    // SAFETY: Geometry of the disposable frame and its children only.
    unsafe {
        GetClientRect(frame, &mut client);
        for h in panes::children(frame) {
            if panes::pane(frame, h).is_some() {
                let mut origin = POINT::default();
                ClientToScreen(h, &mut origin);
                top = top.min(origin.y);
            }
        }
        let mut origin = POINT::default();
        ClientToScreen(frame, &mut origin);
        [62, 70, 78]
            .map(|share| POINT {
                x: origin.x + client.right * share / 100,
                y: top - 12,
            })
            .to_vec()
    }
}

/// Points across Home or Gallery. Text, pictures and cards cover some of them.
fn page_points(frame: HWND) -> Vec<POINT> {
    let mut client = RECT::default();
    let mut best = RECT::default();
    // SAFETY: Class and geometry of the disposable frame's children only.
    unsafe {
        GetClientRect(frame, &mut client);
        for h in panes::children(frame) {
            let mut r = RECT::default();
            let mut name = [0u16; 96];
            let n = GetClassNameW(h, name.as_mut_ptr(), 96).max(0) as usize;
            let island = String::from_utf16_lossy(&name[..n])
                == "Microsoft.UI.Content.DesktopChildSiteBridge";
            if island
                && IsWindowVisible(h) != 0
                && GetWindowRect(h, &mut r) != 0
                && r.bottom - r.top > best.bottom - best.top
            {
                best = r;
            }
        }
    }
    let [w, h] = [best.right - best.left, best.bottom - best.top];
    // The command bar alone is one of these windows, too.
    if h * 2 < client.bottom {
        return Vec::new();
    }
    let share = |size: i32, i: i32| size * (2 * i + 1) / 24;
    (0..144)
        .map(|i| POINT {
            x: best.left + share(w, i % 12),
            y: best.top + share(h, i / 12),
        })
        .collect()
}

pub(super) fn page_colors(frame: HWND) -> Vec<u32> {
    colors(frame, page_points(frame))
}

/// What is visible on the command bar. Empty if something covers the window.
pub(super) fn bar_colors(frame: HWND) -> Vec<u32> {
    colors(frame, bar_points(frame))
}

fn colors(frame: HWND, points: Vec<POINT>) -> Vec<u32> {
    let mut colors = Vec::new();
    for p in points {
        // SAFETY: Reads one pixel of the screen where the frame is on top.
        unsafe {
            if GetAncestor(WindowFromPoint(p), GA_ROOT) != frame {
                return Vec::new();
            }
            let dc = GetDC(null_mut());
            if dc.is_null() {
                return Vec::new();
            }
            let color = GetPixel(dc, p.x, p.y);
            ReleaseDC(null_mut(), dc);
            if color == u32::MAX {
                return Vec::new();
            }
            colors.push(color);
        }
    }
    colors
}

pub(super) fn bar_layers(frame: HWND) {
    if let Some(p) = bar_points(frame).first() {
        layers(frame, *p);
    }
}

pub(super) fn page_layers(frame: HWND, index: usize) {
    if let Some(p) = page_points(frame).get(index) {
        layers(frame, *p);
    }
}

/// Every window below this point, with its class, place and own pixel. The
/// pixel includes the alpha that DWM uses.
fn layers(frame: HWND, p: POINT) {
    for h in std::iter::once(frame).chain(panes::children(frame)) {
        let mut r = RECT::default();
        let mut name = [0u16; 96];
        let mut pixel = 0u32;
        // SAFETY: Reads one pixel per window into a local 1 x 1 bitmap.
        unsafe {
            if IsWindowVisible(h) == 0
                || GetWindowRect(h, &mut r) == 0
                || !(r.left..r.right).contains(&p.x)
                || !(r.top..r.bottom).contains(&p.y)
            {
                continue;
            }
            let mut own = p;
            ScreenToClient(h, &mut own);
            let dc = GetDCEx(h, null_mut(), DCX_CACHE);
            let mem = CreateCompatibleDC(dc);
            let mut info = BITMAPINFO::default();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = 1;
            info.bmiHeader.biHeight = -1;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(mem, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if !bitmap.is_null() {
                let old = SelectObject(mem, bitmap);
                BitBlt(mem, 0, 0, 1, 1, dc, own.x, own.y, SRCCOPY);
                GdiFlush();
                pixel = bits.cast::<u32>().read();
                SelectObject(mem, old);
                DeleteObject(bitmap);
            }
            DeleteDC(mem);
            ReleaseDC(h, dc);
            let n = GetClassNameW(h, name.as_mut_ptr(), 96).max(0) as usize;
            let mut origin = POINT::default();
            ClientToScreen(frame, &mut origin);
            eprintln!(
                "  {} y={}..{} pixel={pixel:08x}",
                String::from_utf16_lossy(&name[..n]),
                r.top - origin.y,
                r.bottom - origin.y
            );
        }
    }
}

impl Drop for Scene {
    fn drop(&mut self) {
        // SAFETY: Test owns both windows on this thread.
        unsafe {
            for h in self.windows {
                DestroyWindow(h);
            }
        }
    }
}
