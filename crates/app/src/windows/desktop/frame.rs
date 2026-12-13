//! Client geometry and the custom Win32 title bar.
use std::mem::size_of;

use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, ScreenToClient,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::paint::Rect;
use super::{CAPTION_HEIGHT, HEIGHT, WIDTH};

pub(super) struct Viewport {
    pub(super) scale: f64,
    pub(super) width: i32,
    pub(super) height: i32,
    dpi: u32,
}

impl Viewport {
    pub(super) fn for_window(window: HWND) -> Self {
        let bounds = client_rect(window);
        // SAFETY: The layout is for the current GUI window.
        let dpi = unsafe { GetDpiForWindow(window) }.max(96);
        Self::from_client(bounds.right, bounds.bottom, dpi)
    }

    fn from_client(width: i32, height: i32, dpi: u32) -> Self {
        let scale = (f64::from(width) / f64::from(WIDTH))
            .min(f64::from(height) / f64::from(HEIGHT))
            .max(0.01);
        Self {
            scale,
            width: ((f64::from(width) / scale).round() as i32).max(WIDTH),
            height: ((f64::from(height) / scale).round() as i32).max(HEIGHT),
            dpi,
        }
    }

    pub(super) fn dip_to_px(&self, dip: i32) -> i32 {
        (f64::from(dip) * f64::from(self.dpi) / 96.0).round() as i32
    }

    pub(super) fn px_to_layout(&self, px: i32) -> i32 {
        (f64::from(px) / self.scale).round() as i32
    }
}

fn client_rect(window: HWND) -> RECT {
    let mut rect = RECT::default();
    // SAFETY: rect is writable and window belongs to the current GUI thread.
    unsafe { GetClientRect(window, &mut rect) };
    rect
}

pub(super) fn hit_test(window: HWND, lparam: LPARAM, rail_px: i32, maximize: Rect) -> i32 {
    let mut cursor = POINT {
        x: lparam as i16 as i32,
        y: (lparam >> 16) as i16 as i32,
    };
    let bounds = client_rect(window);
    // SAFETY: cursor is writable and the HWND is the current hit-test target.
    let (maximized, edge) = unsafe {
        ScreenToClient(window, &mut cursor);
        (
            IsZoomed(window) != 0,
            (GetDpiForWindow(window).max(96) as i32 * 6) / 96,
        )
    };
    if cursor.x < 0 || cursor.y < 0 || cursor.x >= bounds.right || cursor.y >= bounds.bottom {
        return HTNOWHERE as i32;
    }
    if !maximized {
        let horizontal = if cursor.x < edge {
            -1
        } else if cursor.x >= bounds.right - edge {
            1
        } else {
            0
        };
        let vertical = if cursor.y < edge {
            -1
        } else if cursor.y >= bounds.bottom - edge {
            1
        } else {
            0
        };
        match (horizontal, vertical) {
            (-1, -1) => return HTTOPLEFT as i32,
            (1, -1) => return HTTOPRIGHT as i32,
            (-1, 1) => return HTBOTTOMLEFT as i32,
            (1, 1) => return HTBOTTOMRIGHT as i32,
            (-1, _) => return HTLEFT as i32,
            (1, _) => return HTRIGHT as i32,
            (_, -1) => return HTTOP as i32,
            (_, 1) => return HTBOTTOM as i32,
            _ => {}
        }
    }
    let viewport = Viewport::for_window(window);
    let x = f64::from(cursor.x) / viewport.scale;
    let y = f64::from(cursor.y) / viewport.scale;
    // Windows 11 shows its Snap Layouts flyout when the top-level window claims
    // the cursor is over the maximize button, so report it over the same box the
    // caption button paints. The button itself returns HTTRANSPARENT to get here.
    let Rect(bx, by, bw, bh) = maximize;
    if (f64::from(bx)..f64::from(bx + bw)).contains(&x)
        && (f64::from(by)..f64::from(by + bh)).contains(&y)
    {
        return HTMAXBUTTON as i32;
    }
    if cursor.x >= rail_px && y < f64::from(CAPTION_HEIGHT) && x < f64::from(viewport.width - 118) {
        HTCAPTION as i32
    } else {
        HTCLIENT as i32
    }
}

pub(super) fn track_sizes(window: HWND, sizes: &mut MINMAXINFO) {
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..MONITORINFO::default()
    };
    // SAFETY: The initialized MONITORINFO is writable and the nearest monitor
    // handle is used immediately. The DPI query uses the current window.
    let (valid, dpi) = unsafe {
        let monitor = MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST);
        (
            GetMonitorInfoW(monitor, &mut info) != 0,
            GetDpiForWindow(window).max(96) as i32,
        )
    };
    if !valid {
        return;
    }
    let width = info.rcWork.right - info.rcWork.left;
    let height = info.rcWork.bottom - info.rcWork.top;
    sizes.ptMaxPosition = POINT {
        x: info.rcWork.left - info.rcMonitor.left,
        y: info.rcWork.top - info.rcMonitor.top,
    };
    sizes.ptMaxSize = POINT {
        x: width,
        y: height,
    };
    // The whole UI is one uniformly scaled 1200x680 DIP layout, so a smaller
    // window shrinks every glyph instead of reflowing. Keep the floor at the
    // design size (clamped to the work area) so 11 DIP text never drops below
    // 11 px; a monitor too small for it still scales down as before.
    sizes.ptMinTrackSize = POINT {
        x: (WIDTH * dpi / 96).min(width),
        y: (HEIGHT * dpi / 96).min(height),
    };
}

#[cfg(test)]
mod tests {
    use super::Viewport;
    use crate::windows::desktop::{SIDEBAR_COLLAPSED, SIDEBAR_EXPANDED};

    #[test]
    fn sidebar_dips_follow_monitor_dpi_when_window_is_resized() {
        for (dpi, expanded, collapsed) in [(96, 252, 64), (144, 378, 96), (192, 504, 128)] {
            for (width, height) in [(820, 500), (1200, 680), (1920, 1080)] {
                let viewport = Viewport::from_client(width, height, dpi);
                assert_eq!(viewport.dip_to_px(SIDEBAR_EXPANDED), expanded);
                assert_eq!(viewport.dip_to_px(SIDEBAR_COLLAPSED), collapsed);
            }
        }
    }
}
