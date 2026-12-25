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
            let dc = GetDC(self.windows[index]);
            let rect = RECT {
                left: 0,
                top: 0,
                right: 1080,
                bottom: 660,
            };
            let brush = CreateSolidBrush(if index == 0 { 0 } else { 0xffffff });
            FillRect(dc, &rect, brush);
            DeleteObject(brush);
            ReleaseDC(self.windows[index], dc);
            GdiFlush();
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
    pub fn read(&self) -> [u32; 2] {
        let mut samples = [u32::MAX; 2];
        for h in panes::children(self.frame) {
            if let Some(k) = panes::pane(self.frame, h) {
                let mut r = RECT::default();
                // SAFETY: Sample only known interior points on the disposable
                // client. Do not sample anything if another window covers it.
                unsafe {
                    if GetClientRect(h, &mut r) == 0 {
                        continue;
                    }
                    let mut p = POINT {
                        x: r.right * 3 / 4,
                        y: r.bottom * 3 / 4,
                    };
                    let converted = ClientToScreen(h, &mut p);
                    let root = GetAncestor(WindowFromPoint(p), GA_ROOT);
                    if converted == 0 || root != self.frame {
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
                        continue;
                    }
                    let dc = GetDC(null_mut());
                    samples[k] = GetPixel(dc, p.x, p.y);
                    ReleaseDC(null_mut(), dc);
                }
            }
        }
        samples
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
