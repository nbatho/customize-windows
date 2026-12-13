//! A non-activating desktop clock owned by the desktop application's GUI thread.
use std::cell::Cell;
use std::fs;
use std::io;
use std::ptr::{null, null_mut};

use customize_windows_core::clock::{ClockConfig, decode_config, encode_config};
use windows_sys::Win32::Foundation::{
    ERROR_CLASS_ALREADY_EXISTS, HWND, LPARAM, LRESULT, RECT, SYSTEMTIME, WPARAM,
};
use windows_sys::Win32::Globalization::{
    DATE_SHORTDATE, GetDateFormatEx, GetLocaleInfoEx, GetTimeFormatEx, LOCALE_SSHORTTIME,
    TIME_NOSECONDS,
};
use windows_sys::Win32::Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use crate::windows::journal::{directory, write_verified};

const CLASS: *const u16 = w!("CustomizeWindows.DesktopClock");
const CONFIG_FILE: &str = "clock-widget-v1.txt";
const CLOCK_TIMER: usize = 1;
const MINUTE_BOUNDARY_MARGIN_MS: u32 = 100;
const REFLOW: u32 = WM_APP + 1;

thread_local! {
    static CLOCK_CONFIG: Cell<ClockConfig> = Cell::new(ClockConfig::default());
}

pub(super) fn load_config() -> ClockConfig {
    let Ok(dir) = directory() else {
        return ClockConfig::default();
    };
    match fs::read_to_string(dir.join(CONFIG_FILE)) {
        Ok(text) => decode_config(&text).unwrap_or_default(),
        Err(_) => ClockConfig::default(),
    }
}

pub(super) fn save_config(config: &ClockConfig) -> io::Result<()> {
    let dir = directory()?;
    fs::create_dir_all(&dir)?;
    write_verified(&dir.join(CONFIG_FILE), encode_config(config).as_bytes())
}

pub(super) struct Clock(HWND);

impl Clock {
    pub(super) fn show(owner: HWND, config: ClockConfig) -> io::Result<Self> {
        CLOCK_CONFIG.set(config);
        Self::show_with_timer(owner, arm_timer)
    }

    pub(super) fn update_config(&self, config: ClockConfig) -> io::Result<()> {
        CLOCK_CONFIG.set(config);
        let area = work_area()?;
        position(self.0, area, SWP_NOZORDER)?;
        // SAFETY: Invalidating the widget's own client rect repaints immediately with new style.
        unsafe { InvalidateRect(self.0, null(), 1) };
        Ok(())
    }

    fn show_with_timer(owner: HWND, arm: impl FnOnce(HWND) -> io::Result<()>) -> io::Result<Self> {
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
        // Store the notification target without creating a Win32 ownership
        // relationship, so hiding Settings leaves the clock visible.
        unsafe { SetWindowLongPtrW(window, GWLP_USERDATA, owner as isize) };
        if unsafe { SetLayeredWindowAttributes(window, 0, 255, LWA_ALPHA) } == 0 {
            return Err(io::Error::last_os_error());
        }
        arm(window)?;
        position(window, area, SWP_SHOWWINDOW)?;
        // SAFETY: The widget owns the live HWND and has just requested visibility.
        if unsafe { IsWindowVisible(window) } == 0 {
            return Err(io::Error::other("Cửa sổ đồng hồ chưa hiển thị."));
        }
        Ok(clock)
    }

    pub(super) fn handle(&self) -> HWND {
        self.0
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
    let config = CLOCK_CONFIG.get();
    let (dip_w, dip_h) = config.dimensions();
    // SAFETY: The GUI thread owns the widget. Coordinates fit within the work area.
    let positioned = unsafe {
        let dpi = GetDpiForWindow(window).max(96);
        let pixels = |value: i32| (f64::from(value) * f64::from(dpi) / 96.0).round() as i32;
        let margin = pixels(24);
        let width = pixels(dip_w).min(area.right - area.left);
        let height = pixels(dip_h).min(area.bottom - area.top);
        let (x, y) = config.compute_origin(
            [area.left, area.top, area.right, area.bottom],
            (width, height),
            margin,
        );
        SetWindowPos(
            window,
            HWND_BOTTOM,
            x,
            y,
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

fn minute_delay(now: SYSTEMTIME) -> u32 {
    let elapsed = u32::from(now.wSecond) * 1000 + u32::from(now.wMilliseconds);
    // User timers and the local clock can round to different ticks. Cross the
    // minute boundary before repainting so an early message cannot trigger
    // another wakeup for the same minute.
    (60_000_u32.saturating_sub(elapsed) + MINUTE_BOUNDARY_MARGIN_MS).max(1000)
}

fn arm_timer(window: HWND) -> io::Result<()> {
    // SAFETY: The timer belongs to the widget window and replaces its own ID.
    if unsafe { SetTimer(window, CLOCK_TIMER, minute_delay(local_time()), None) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn clock_text() -> (String, String) {
    let time = local_time();
    let mut short_time = [0u16; 128];
    // SAFETY: The buffer has the announced UTF-16 capacity. Null selects the
    // current user's locale including the Short time override.
    let has_format = unsafe {
        GetLocaleInfoEx(
            null(),
            LOCALE_SSHORTTIME,
            short_time.as_mut_ptr(),
            short_time.len() as i32,
        )
    } > 0;
    let format = has_format.then_some(short_time.as_slice());
    format_clock(time, format)
}

fn format_clock(time: SYSTEMTIME, format: Option<&[u16]>) -> (String, String) {
    let mut clock = [0u16; 128];
    let mut date = [0u16; 128];
    let format = format.and_then(|value| (value.last() == Some(&0)).then_some(value.as_ptr()));
    let flags = if format.is_some() { 0 } else { TIME_NOSECONDS };
    // SAFETY: The buffers have the announced capacities in UTF-16 units. The
    // optional format string is terminated and valid for the call. The date
    // format is the current user's short date.
    let (clock_len, date_len) = unsafe {
        (
            GetTimeFormatEx(
                null(),
                flags,
                &time,
                format.unwrap_or(null()),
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
        WM_POWERBROADCAST if wparam == PBT_APMRESUMEAUTOMATIC as usize => {
            refresh(window);
            1
        }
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
            refresh(window);
            0
        }
        WM_PAINT => {
            let (clock, date) = clock_text();
            let config = CLOCK_CONFIG.get();
            // SAFETY: The paint struct and client rect live until EndPaint on
            // the GUI thread. The HDC is borrowed only for that paint cycle.
            unsafe {
                let mut paint = PAINTSTRUCT::default();
                let dc = BeginPaint(window, &mut paint);
                let mut rect = RECT::default();
                if !dc.is_null() && GetClientRect(window, &mut rect) != 0 {
                    super::paint::draw_clock(dc, rect, &clock, &date, config);
                }
                EndPaint(window, &paint);
            }
            0
        }
        // SAFETY: The native default procedure gets the original message parameters.
        _ => unsafe { DefWindowProcW(window, msg, wparam, lparam) },
    }
}

fn refresh(window: HWND) {
    // SAFETY: The callback runs on the timer's owning GUI thread. Clearing
    // the old timer first prevents repeated wakeups if rescheduling fails.
    unsafe { KillTimer(window, CLOCK_TIMER) };
    if arm_timer(window).is_err() {
        // SAFETY: GWLP_USERDATA contains the Settings HWND while the clock is
        // alive. Posting lets Settings destroy the widget after this callback.
        unsafe {
            let owner = GetWindowLongPtrW(window, GWLP_USERDATA) as HWND;
            if !owner.is_null() {
                PostMessageW(owner, super::CLOCK_TIMER_FAILED, window as usize, 0);
            }
        }
    }
    // SAFETY: This invalidates only the widget's own client area.
    unsafe { InvalidateRect(window, null(), 0) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};
    use windows_sys::Win32::Foundation::{FILETIME, WAIT_FAILED};
    use windows_sys::Win32::System::StationsAndDesktops::{
        CloseDesktop, CreateDesktopW, DESKTOP_CREATEWINDOW, DESKTOP_READOBJECTS,
        DESKTOP_WRITEOBJECTS, GetThreadDesktop, HDESK, SetThreadDesktop,
    };
    use windows_sys::Win32::System::Threading::{
        GetCurrentProcess, GetCurrentThreadId, GetProcessTimes,
    };

    struct TestDesktop {
        original: HDESK,
        isolated: HDESK,
    }

    impl TestDesktop {
        fn attach(suffix: &str) -> io::Result<Self> {
            let name = super::super::wide(&format!(
                "CustomizeWindows.Clock.{}.{}",
                std::process::id(),
                suffix
            ));
            // SAFETY: The name is terminated. This test thread owns no windows
            // yet. SetThreadDesktop leaves the interactive desktop selected.
            unsafe {
                let original = GetThreadDesktop(GetCurrentThreadId());
                if original.is_null() {
                    return Err(io::Error::last_os_error());
                }
                let isolated = CreateDesktopW(
                    name.as_ptr(),
                    null(),
                    null(),
                    0,
                    DESKTOP_CREATEWINDOW | DESKTOP_READOBJECTS | DESKTOP_WRITEOBJECTS,
                    null(),
                );
                if isolated.is_null() {
                    return Err(io::Error::last_os_error());
                }
                if SetThreadDesktop(isolated) == 0 {
                    let error = io::Error::last_os_error();
                    CloseDesktop(isolated);
                    return Err(error);
                }
                Ok(Self { original, isolated })
            }
        }
    }

    impl Drop for TestDesktop {
        fn drop(&mut self) {
            // SAFETY: The test drops its windows before restoring its borrowed
            // original desktop and closing the isolated desktop it created.
            unsafe {
                SetThreadDesktop(self.original);
                CloseDesktop(self.isolated);
            }
        }
    }

    #[test]
    fn clock_honors_short_time_picture_and_changes_date_at_midnight() {
        let evening = SYSTEMTIME {
            wYear: 2026,
            wMonth: 12,
            wDay: 11,
            wHour: 21,
            wMinute: 7,
            ..SYSTEMTIME::default()
        };
        let midnight = SYSTEMTIME {
            wDay: 12,
            wHour: 0,
            wMinute: 0,
            ..evening
        };
        let use_24_hour = super::super::wide("HH':'mm");
        let use_12_hour = super::super::wide("h':'mm tt");
        let (time, evening_date) = format_clock(evening, Some(&use_24_hour));
        assert_eq!(time, "21:07");
        let (time, _) = format_clock(evening, Some(&use_12_hour));
        assert!(time.starts_with("9:07"));
        let (time, midnight_date) = format_clock(midnight, Some(&use_24_hour));
        assert_eq!(time, "00:00");
        assert_ne!(evening_date, midnight_date);
    }

    #[test]
    fn minute_timer_never_uses_a_subsecond_delay() {
        for (seconds, millis, expected) in [(0, 0, 60_100), (23, 120, 36_980), (59, 999, 1000)] {
            assert_eq!(
                minute_delay(SYSTEMTIME {
                    wSecond: seconds,
                    wMilliseconds: millis,
                    ..SYSTEMTIME::default()
                }),
                expected
            );
        }
    }

    #[test]
    #[ignore = "requires permission to create an isolated Win32 desktop"]
    fn isolated_clock_startup_rolls_back_and_retries() -> io::Result<()> {
        let _desktop = TestDesktop::attach("lifecycle")?;
        let failed_window = std::cell::Cell::new(null_mut());
        let failed = Clock::show_with_timer(null_mut(), |window| {
            failed_window.set(window);
            Err(io::Error::other("injected timer error"))
        });
        assert_eq!(failed.err().unwrap().to_string(), "injected timer error");
        // SAFETY: IsWindow accepts a previously destroyed HWND for validation.
        assert_eq!(unsafe { IsWindow(failed_window.get()) }, 0);
        for _ in 0..2 {
            let clock = Clock::show(null_mut(), ClockConfig::default())?;
            let window = clock.handle();
            // SAFETY: The clock belongs to the isolated desktop on this test thread.
            unsafe {
                let style = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
                let expected =
                    WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT;
                assert_eq!(style & expected, expected);
                assert_ne!(IsWindowVisible(window), 0);
                assert!(GetWindow(window, GW_OWNER).is_null());
                let area = work_area()?;
                let mut bounds = RECT::default();
                assert_ne!(GetWindowRect(window, &mut bounds), 0);
                assert!(area.left <= bounds.left && bounds.right <= area.right);
                assert!(area.top <= bounds.top && bounds.bottom <= area.bottom);
                println!(
                    "dpi={}, work_area={}x{}, widget={}x{}, right_margin={}, top_margin={}",
                    GetDpiForWindow(window),
                    area.right - area.left,
                    area.bottom - area.top,
                    bounds.right - bounds.left,
                    bounds.bottom - bounds.top,
                    area.right - bounds.right,
                    bounds.top - area.top
                );
                SendMessageW(
                    window,
                    WM_POWERBROADCAST,
                    PBT_APMRESUMEAUTOMATIC as usize,
                    0,
                );
                SendMessageW(window, WM_TIMECHANGE, 0, 0);
            }
            drop(clock);
            // SAFETY: IsWindow accepts a previously destroyed HWND for validation.
            assert_eq!(unsafe { IsWindow(window) }, 0);
        }
        Ok(())
    }

    #[test]
    #[ignore = "requires permission to create an isolated Win32 desktop"]
    fn isolated_clock_hit_test_reaches_window_beneath() -> io::Result<()> {
        use windows_sys::Win32::Foundation::POINT;

        let _desktop = TestDesktop::attach("hit-test")?;
        let clock = Clock::show(null_mut(), ClockConfig::default())?;
        // SAFETY: All HWNDs are local to the test thread and its isolated
        // desktop. The sentinel is destroyed before leaving the test.
        let (beneath, hit) = unsafe {
            let mut bounds = RECT::default();
            if GetWindowRect(clock.handle(), &mut bounds) == 0 {
                return Err(io::Error::last_os_error());
            }
            let beneath = CreateWindowExW(
                WS_EX_NOACTIVATE,
                w!("BUTTON"),
                null(),
                WS_POPUP,
                bounds.left,
                bounds.top,
                bounds.right - bounds.left,
                bounds.bottom - bounds.top,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            if beneath.is_null() {
                return Err(io::Error::last_os_error());
            }
            let positioned = SetWindowPos(
                beneath,
                HWND_BOTTOM,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW | SWP_NOACTIVATE,
            );
            let point = POINT {
                x: (bounds.left + bounds.right) / 2,
                y: (bounds.top + bounds.bottom) / 2,
            };
            let hit = WindowFromPoint(point);
            let mut next = GetWindow(clock.handle(), GW_HWNDNEXT);
            while !next.is_null() && next != beneath {
                next = GetWindow(next, GW_HWNDNEXT);
            }
            DestroyWindow(beneath);
            assert_ne!(positioned, 0);
            assert_eq!(next, beneath);
            (beneath, hit)
        };
        assert_eq!(beneath, hit);
        Ok(())
    }

    fn process_cpu_ticks() -> io::Result<u64> {
        let [mut creation, mut exit, mut kernel, mut user] = [FILETIME::default(); 4];
        // SAFETY: This queries the current process and writes four FILETIMEs.
        let ok = unsafe {
            GetProcessTimes(
                GetCurrentProcess(),
                &mut creation,
                &mut exit,
                &mut kernel,
                &mut user,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let ticks = |value: FILETIME| {
            (u64::from(value.dwHighDateTime) << 32) | u64::from(value.dwLowDateTime)
        };
        Ok(ticks(kernel) + ticks(user))
    }

    fn sample_clock(visible: bool) -> io::Result<()> {
        let _desktop = TestDesktop::attach(if visible { "visible" } else { "hidden" })?;
        let clock = Clock::show(null_mut(), ClockConfig::default())?;
        let window = clock.handle();
        let _clock = if visible {
            Some(clock)
        } else {
            drop(clock);
            None
        };
        let start = Instant::now();
        let duration = Duration::from_secs(600);
        let before = process_cpu_ticks()?;
        let mut timer_offsets = Vec::new();
        while let Some(remaining) = duration.checked_sub(start.elapsed()) {
            let mut msg = MSG::default();
            // SAFETY: This drains only the test thread's own queue. No input
            // or desktop switch is generated for the user's desktop.
            unsafe {
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                    if msg.hwnd == window && msg.message == WM_TIMER && msg.wParam == CLOCK_TIMER {
                        timer_offsets.push(start.elapsed().as_millis());
                    }
                    DispatchMessageW(&msg);
                }
                if MsgWaitForMultipleObjectsEx(
                    0,
                    null(),
                    remaining.as_millis().max(1) as u32,
                    QS_ALLINPUT,
                    MWMO_INPUTAVAILABLE,
                ) == WAIT_FAILED
                {
                    return Err(io::Error::last_os_error());
                }
            }
        }
        let cpu_ms = (process_cpu_ticks()? - before) as f64 / 10_000.0;
        let timers = timer_offsets.len();
        println!(
            "visible={visible}, elapsed_ms={}, cpu_ms={cpu_ms:.3}, clock_timers={timers}, timer_offsets_ms={timer_offsets:?}",
            start.elapsed().as_millis()
        );
        if visible {
            assert!((9..=11).contains(&timers));
        } else {
            assert_eq!(timers, 0);
        }
        Ok(())
    }

    #[test]
    #[ignore = "10-minute CPU sample on an isolated Win32 desktop"]
    fn isolated_clock_cpu_off() -> io::Result<()> {
        sample_clock(false)
    }

    #[test]
    #[ignore = "10-minute CPU sample on an isolated Win32 desktop"]
    fn isolated_clock_cpu_on() -> io::Result<()> {
        sample_clock(true)
    }
}
