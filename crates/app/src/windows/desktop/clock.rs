//! A non-activating desktop clock owned by the desktop application's GUI thread.
use std::io;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, RECT, SYSTEMTIME, WPARAM,
};
use windows_sys::Win32::Globalization::{
    DATE_SHORTDATE, GetDateFormatEx, GetTimeFormatEx, TIME_NOSECONDS,
};
use windows_sys::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

const CLASS: *const u16 = w!("CustomizeWindows.DesktopClock");
const CLOCK_TIMER: usize = 1;
const REFLOW: u32 = WM_APP + 1;
pub(super) const WIDTH: i32 = 268;
pub(super) const HEIGHT: i32 = 111;

pub(super) struct Clock(HWND);

impl Clock {
    pub(super) fn show() -> io::Result<Self> {
        let area = work_area()?;
        // SAFETY: The class and window title are static UTF-16 strings, and the
        // window procedure and module handle live for the current process.
        let window = unsafe {
            let instance = GetModuleHandleW(null());
            if instance.is_null() {
                return Err(io::Error::last_os_error());
            }
            let class = WNDCLASSW {
                lpfnWndProc: Some(window_proc),
                hInstance: instance,
                lpszClassName: CLASS,
                ..WNDCLASSW::default()
            };
            if RegisterClassW(&class) == 0 {
                let error = io::Error::last_os_error();
                if error.raw_os_error() != Some(ERROR_CLASS_ALREADY_EXISTS as i32) {
                    return Err(error);
                }
            }
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT,
                CLASS,
                w!("Đồng hồ desktop"),
                WS_POPUP,
                area.left,
                area.top,
                1,
                1,
                null_mut(),
                null_mut(),
                instance,
                null(),
            )
        };
        if window.is_null() {
            return Err(io::Error::last_os_error());
        }
        let clock = Self(window);
        // SAFETY: The handle belongs to this thread and is a hidden layered window.
        if unsafe { SetLayeredWindowAttributes(window, 0, 255, LWA_ALPHA) } == 0 {
            return Err(io::Error::last_os_error());
        }
        arm_timer(window)?;
        position(window, area, SWP_SHOWWINDOW)?;
        // SAFETY: The widget owns the live HWND and has just requested visibility.
        if unsafe { IsWindowVisible(window) } == 0 {
            return Err(io::Error::other("Cửa sổ đồng hồ chưa hiển thị."));
        }
        Ok(clock)
    }
}

impl Drop for Clock {
    fn drop(&mut self) {
        // SAFETY: The window and its timer were created on this GUI thread.
        unsafe {
            KillTimer(self.0, CLOCK_TIMER);
            DestroyWindow(self.0);
        }
    }
}

fn work_area() -> io::Result<RECT> {
    let mut rect = RECT::default();
    // SAFETY: SPI_GETWORKAREA writes a RECT for the primary monitor in physical pixels.
    if unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut rect as *mut RECT).cast(), 0) } == 0
    {
        return Err(io::Error::last_os_error());
    }
    if rect.right <= rect.left || rect.bottom <= rect.top {
        return Err(io::Error::other(
            "Không xác định được vùng làm việc của màn hình chính.",
        ));
    }
    Ok(rect)
}

fn position(window: HWND, area: RECT, flags: u32) -> io::Result<()> {
    // SAFETY: The GUI thread owns the widget. Coordinates fit within the work area.
    let positioned = unsafe {
        let dpi = GetDpiForWindow(window).max(96);
        let pixels = |value: i32| (f64::from(value) * f64::from(dpi) / 96.0).round() as i32;
        let margin = pixels(24);
        let width = pixels(WIDTH).min(area.right - area.left);
        let height = pixels(HEIGHT).min(area.bottom - area.top);
        SetWindowPos(
            window,
            HWND_BOTTOM,
            (area.right - margin - width).max(area.left),
            (area.top + margin).min(area.bottom - height),
            width,
            height,
            flags | SWP_NOACTIVATE,
        )
    };
    if positioned == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn local_time() -> SYSTEMTIME {
    let mut time = SYSTEMTIME::default();
    // SAFETY: GetLocalTime fills this writable SYSTEMTIME synchronously.
    unsafe { GetLocalTime(&mut time) };
    time
}

fn arm_timer(window: HWND) -> io::Result<()> {
    let now = local_time();
    let elapsed = u32::from(now.wSecond) * 1000 + u32::from(now.wMilliseconds);
    let delay = 60_000_u32.saturating_sub(elapsed).max(USER_TIMER_MINIMUM);
    // SAFETY: The timer belongs to the widget window and replaces its own ID.
    if unsafe { SetTimer(window, CLOCK_TIMER, delay, None) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn clock_text() -> (String, String) {
    let time = local_time();
    let mut clock = [0u16; 128];
    let mut date = [0u16; 128];
    // SAFETY: The buffers have the announced capacities in UTF-16 units. A null
    // locale and format use the current user's settings on both calls.
    let (clock_len, date_len) = unsafe {
        (
            GetTimeFormatEx(
                null(),
                TIME_NOSECONDS,
                &time,
                null(),
                clock.as_mut_ptr(),
                clock.len() as i32,
            ),
            GetDateFormatEx(
                null(),
                DATE_SHORTDATE,
                &time,
                null(),
                date.as_mut_ptr(),
                date.len() as i32,
                null(),
            ),
        )
    };
    let clock = if clock_len > 0 {
        String::from_utf16_lossy(&clock[..clock_len as usize - 1])
    } else {
        format!("{:02}:{:02}", time.wHour, time.wMinute)
    };
    let date = if date_len > 0 {
        String::from_utf16_lossy(&date[..date_len as usize - 1])
    } else {
        format!("{:04}-{:02}-{:02}", time.wYear, time.wMonth, time.wDay)
    };
    (clock, date)
}

unsafe extern "system" fn window_proc(
    window: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CLOSE => 0,
        WM_DPICHANGED => {
            // SAFETY: Defer repositioning until the DPI transition returns.
            unsafe { PostMessageW(window, REFLOW, 0, 0) };
            0
        }
        WM_TIMECHANGE | WM_SETTINGCHANGE | WM_DISPLAYCHANGE | WM_SYSCOLORCHANGE | REFLOW
        | WM_TIMER
            if msg != WM_TIMER || wparam == CLOCK_TIMER =>
        {
            if matches!(msg, WM_SETTINGCHANGE | WM_DISPLAYCHANGE | REFLOW) {
                if let Ok(area) = work_area() {
                    let _ = position(window, area, SWP_NOZORDER);
                }
            }
            let _ = arm_timer(window);
            // SAFETY: This invalidates only the widget's own client area.
            unsafe { InvalidateRect(window, null(), 0) };
            0
        }
        WM_PAINT => {
            let (clock, date) = clock_text();
            // SAFETY: The paint struct and client rect live until EndPaint on
            // the GUI thread. The HDC is borrowed only for that paint cycle.
            unsafe {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(window, &mut paint);
                let mut rect = RECT::default();
                if !dc.is_null() && GetClientRect(window, &mut rect) != 0 {
                    super::paint::draw_clock(dc, rect, &clock, &date);
                }
                EndPaint(window, &paint);
            }
            0
        }
        // SAFETY: The native default procedure gets the original message parameters.
        _ => unsafe { DefWindowProcW(window, msg, wparam, lparam) },
    }
}
