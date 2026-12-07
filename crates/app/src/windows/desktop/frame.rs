//! Client geometry and the custom Win32 title bar.
use std::mem::size_of;

use windows_sys::Win32::Foundation::{HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow, ScreenToClient,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use super::{CAPTION_HEIGHT, HEIGHT, WIDTH};

pub(super) struct Viewport {
    pub(super) scale: f64,
    pub(super) width: i32,
    pub(super) height: i32,
}

impl Viewport {
    pub(super) fn for_window(window: HWND) -> Self {
        let bounds = client_rect(window);
        let scale = (f64::from(bounds.right) / f64::from(WIDTH))
            .min(f64::from(bounds.bottom) / f64::from(HEIGHT))
            .max(0.01);
        Self {
            scale,
            width: ((f64::from(bounds.right) / scale).round() as i32).max(WIDTH),
            height: ((f64::from(bounds.bottom) / scale).round() as i32).max(HEIGHT),
        }
    }
}

fn client_rect(window: HWND) -> RECT {
    let mut rect = RECT::default();
    // SAFETY: rect is writable and window belongs to the current GUI thread.
    unsafe { GetClientRect(window, &mut rect) };
    rect
}

pub(super) fn hit_test(window: HWND, lparam: LPARAM) -> i32 {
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
    if y < f64::from(CAPTION_HEIGHT) && x < f64::from(viewport.width - 116) {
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
    sizes.ptMinTrackSize = POINT {
        x: (820 * dpi / 96).min(width),
        y: (500 * dpi / 96).min(height),
    };
}
