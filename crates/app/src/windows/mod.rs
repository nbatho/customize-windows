mod advanced_events;
mod desktop;
mod journal;
mod reveal;
mod taskbar_settings;

use std::cell::RefCell;
use std::io;
use std::ptr::{null, null_mut};

use customize_windows_core::taskbar::WindowsBuild;
use windows_sys::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{COLOR_WINDOW, GetSysColorBrush};
use windows_sys::Win32::System::Console::{
    ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::SystemInformation::IMAGE_FILE_MACHINE_AMD64;
use windows_sys::Win32::System::Threading::{GetCurrentProcess, IsWow64Process2};
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows_sys::Win32::UI::HiDpi::{
    AreDpiAwarenessContextsEqual, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
    GetThreadDpiAwarenessContext, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::EnableWindow;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    BM_SETCHECK, BN_CLICKED, BS_AUTOCHECKBOX, BS_PUSHBUTTON, CREATESTRUCTW, CW_USEDEFAULT,
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, EVENT_SYSTEM_SWITCHEND,
    GetMessageW, IDC_ARROW, LoadCursorW, MB_ICONERROR, MB_OK, MSG, MessageBoxW, PostMessageW,
    PostQuitMessage, RegisterClassW, RegisterWindowMessageW, SW_SHOWNORMAL, SendMessageW,
    SetWindowTextW, ShowWindow, TranslateMessage, WINEVENT_OUTOFCONTEXT, WM_APP, WM_CLOSE,
    WM_COMMAND, WM_CREATE, WM_DESTROY, WM_DISPLAYCHANGE, WM_INPUT, WNDCLASSW, WS_CAPTION, WS_CHILD,
    WS_MINIMIZEBOX, WS_SYSMENU, WS_TABSTOP, WS_VISIBLE,
};
use windows_sys::w;

use self::reveal::Reveal;

const WINDOW_CLASS: *const u16 = w!("CustomizeWindows.FastReveal.Prototype");
const ENABLE_BUTTON: usize = 100;
const SWITCH_CHECKBOX: usize = 101;
const SAMPLE_POINTER: u32 = WM_APP + 1;
const SWITCH_COMPLETE: u32 = WM_APP + 2;

thread_local! {
    static SESSION: RefCell<Option<Session>> = const { RefCell::new(None) };
}

#[derive(Default)]
struct Options {
    lab_build: Option<WindowsBuild>,
    enable: bool,
    probe: bool,
    diagnostic_input: bool,
}

impl Options {
    fn parse() -> io::Result<Option<Self>> {
        let mut options = Self::default();
        let mut args = std::env::args().skip(1);
        while let Some(argument) = args.next() {
            match argument.as_str() {
                "--help" | "-h" => {
                    println!(
                        "customize-windows [--probe | --lab-build BUILD.REVISION [--enable] [--diagnostic-input]]"
                    );
                    return Ok(None);
                }
                "--probe" => options.probe = true,
                "--enable" => options.enable = true,
                "--diagnostic-input" => options.diagnostic_input = true,
                "--lab-build" => {
                    options.lab_build = Some(
                        args.next()
                            .as_deref()
                            .and_then(WindowsBuild::parse)
                            .ok_or_else(|| invalid("--lab-build requires BUILD.REVISION"))?,
                    );
                }
                _ => return Err(invalid(format!("Unknown argument: {argument}"))),
            }
        }
        if (options.enable || options.diagnostic_input) && options.lab_build.is_none() {
            return Err(invalid(
                "Activation and diagnostics require an exact --lab-build",
            ));
        }
        if options.probe && options.lab_build.is_some() {
            return Err(invalid("--probe cannot be combined with --lab-build"));
        }
        Ok(Some(options))
    }
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}

struct Session {
    build: WindowsBuild,
    permitted: bool,
    activate: bool,
    diagnostic_input: bool,
    shell_created: u32,
    window: HWND,
    status: HWND,
    button: HWND,
    switch_checkbox: HWND,
    reveal: Option<Reveal>,
    switch_event: Option<SwitchEvent>,
}

struct SwitchEvent(HWINEVENTHOOK);

impl Drop for SwitchEvent {
    fn drop(&mut self) {
        // SAFETY: The non-null subscription belongs to the owning UI thread.
        unsafe { UnhookWinEvent(self.0) };
    }
}

unsafe extern "system" fn on_switch_end(
    hook: HWINEVENTHOOK,
    event: u32,
    target: HWND,
    _object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if event != EVENT_SYSTEM_SWITCHEND || target.is_null() {
        return;
    }
    SESSION.with(|local| {
        let Ok(slot) = local.try_borrow() else {
            return;
        };
        let Some(session) = slot.as_ref() else {
            return;
        };
        if session
            .switch_event
            .as_ref()
            .is_some_and(|active| active.0 == hook)
        {
            // SAFETY: The destination HWND belongs to this UI thread. We queue
            // opaque handles and leave all shell operations to window_proc.
            unsafe {
                PostMessageW(
                    session.window,
                    SWITCH_COMPLETE,
                    hook as usize,
                    target as isize,
                )
            };
        }
    });
}

impl Session {
    fn status(&self, message: &str) {
        let text: Vec<u16> = message.encode_utf16().chain([0]).collect();
        // SAFETY: status is the window's owned static text control. The buffer
        // remains live and NUL-terminated through the call.
        unsafe { SetWindowTextW(self.status, text.as_ptr()) };
    }

    fn disable(&mut self, message: &str) {
        self.reveal = None;
        // SAFETY: button is the owned child window created at WM_CREATE.
        unsafe { SetWindowTextW(self.button, w!("Bật Hiện nhanh")) };
        self.status(message);
    }

    fn toggle(&mut self, window: HWND) {
        if self.reveal.is_some() {
            self.stop_switch();
            self.disable("Đã tắt Hiện nhanh. Taskbar dùng chế độ tự ẩn của Windows.");
            return;
        }
        if !self.permitted {
            return;
        }
        if !reveal::auto_hide(reveal::taskbar()) {
            self.status("Bật tự ẩn taskbar trong Windows Settings trước khi thử Hiện nhanh.");
            return;
        }
        match Reveal::start(window) {
            Ok(reveal) => {
                self.reveal = Some(reveal);
                // SAFETY: button is live, and the static text is NUL-terminated.
                unsafe { SetWindowTextW(self.button, w!("Tắt và khôi phục")) };
                self.status("Hiện nhanh đang thử nghiệm. Rê chuột vào cạnh có taskbar.");
            }
            Err(error) => self.status(&format!("Không thể bật Hiện nhanh: {error}")),
        }
    }

    fn stop_switch(&mut self) {
        self.switch_event = None;
        // SAFETY: This resets an owned Win32 checkbox.
        unsafe { SendMessageW(self.switch_checkbox, BM_SETCHECK, 0, 0) };
    }

    fn toggle_switch(&mut self) {
        if self.switch_event.is_some() {
            self.stop_switch();
            self.status("Đã tắt hiện Taskbar sau Alt+Tab.");
            return;
        }
        if !self.permitted || !reveal::auto_hide(reveal::taskbar()) {
            self.stop_switch();
            self.status("Cần bật tự ẩn Taskbar trên bản dựng thử nghiệm trước.");
            return;
        }
        // SAFETY: The callback has the WinEvent ABI and uses the same thread's
        // message loop. OUTOFCONTEXT keeps it in this process.
        let handle = unsafe {
            SetWinEventHook(
                EVENT_SYSTEM_SWITCHEND,
                EVENT_SYSTEM_SWITCHEND,
                null_mut(),
                Some(on_switch_end),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            )
        };
        if handle.is_null() {
            let error = io::Error::last_os_error();
            self.stop_switch();
            self.status(&format!("Không thể theo dõi Alt+Tab: {error}"));
            return;
        }
        self.switch_event = Some(SwitchEvent(handle));
        // SAFETY: This sets the owned Win32 checkbox to the checked state.
        unsafe { SendMessageW(self.switch_checkbox, BM_SETCHECK, 1, 0) };
        self.status("Taskbar sẽ thử hiện sau khi bạn thả Alt để chuyển ứng dụng.");
    }

    fn process_switch(&mut self, hook: usize, target: HWND) {
        if !self
            .switch_event
            .as_ref()
            .is_some_and(|active| active.0 as usize == hook)
        {
            return;
        }
        match reveal::after_switch(target) {
            Ok(attempt) if self.diagnostic_input => eprintln!("alt_tab_reveal={attempt:?}"),
            Ok(_) => {}
            Err(error) => {
                self.stop_switch();
                self.status(&format!("Đã tắt hiện Taskbar sau Alt+Tab: {error}"));
            }
        }
    }

    fn process_cursor(&mut self, diagnostic: bool) {
        if let Some(reveal) = self.reveal.as_mut() {
            match reveal.on_mouse() {
                Ok(attempt) if diagnostic => {
                    eprintln!("edge_sample={attempt:?}");
                }
                Ok(_) => {}
                Err(error) => {
                    if diagnostic {
                        eprintln!("edge_sample_error={error}");
                    }
                    self.disable(&format!(
                        "Hiện nhanh đã tắt. Windows từ chối yêu cầu: {error}"
                    ));
                }
            }
        }
    }

    fn create_controls(&mut self, window: HWND, instance: HINSTANCE) -> bool {
        self.window = window;
        // SAFETY: The controls are children of this window and use system
        // classes with NUL-terminated names. The button ID is within Win32's
        // integer control ID range.
        unsafe {
            self.status = CreateWindowExW(
                0,
                w!("STATIC"),
                w!(""),
                WS_CHILD | WS_VISIBLE,
                16,
                18,
                490,
                62,
                window,
                null_mut(),
                instance,
                null(),
            );
            self.button = CreateWindowExW(
                0,
                w!("BUTTON"),
                w!("Bật Hiện nhanh"),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON as u32,
                16,
                94,
                190,
                36,
                window,
                ENABLE_BUTTON as _,
                instance,
                null(),
            );
            self.switch_checkbox = CreateWindowExW(
                0,
                w!("BUTTON"),
                w!("Hiện Taskbar sau Alt+Tab"),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_AUTOCHECKBOX as u32,
                16,
                142,
                360,
                26,
                window,
                SWITCH_CHECKBOX as _,
                instance,
                null(),
            );
        }
        if self.button.is_null() || self.status.is_null() || self.switch_checkbox.is_null() {
            return false;
        }
        if self.permitted {
            self.status(&format!(
                "Bản dựng {}.{}. Cần bật tự ẩn taskbar trong Windows để thử.",
                self.build.build, self.build.revision,
            ));
            if self.activate {
                self.toggle(window);
            }
        } else {
            // SAFETY: These controls belong to the session.
            unsafe {
                EnableWindow(self.button, 0);
                EnableWindow(self.switch_checkbox, 0);
            }
            self.status(&format!(
                "Bản dựng {}.{}. Hành vi Windows đang dùng. Hiện nhanh cần bản lab được chỉ định.",
                self.build.build, self.build.revision,
            ));
        }
        true
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let handled = SESSION.with(|local| {
        // Calling into the shell or updating controls can dispatch other window
        // messages. Defer any reentrant messages to the default window procedure.
        let mut slot = local.try_borrow_mut().ok()?;
        let session = slot.as_mut()?;
        match message {
            WM_CREATE => {
                // SAFETY: Win32 passes a CREATESTRUCTW valid for this message.
                let create = unsafe { &*(lparam as *const CREATESTRUCTW) };
                Some(if session.create_controls(window, create.hInstance) {
                    0
                } else {
                    -1
                })
            }
            WM_COMMAND
                if wparam & 0xffff == ENABLE_BUTTON && (wparam >> 16) as u32 == BN_CLICKED =>
            {
                session.toggle(window);
                Some(0)
            }
            WM_COMMAND
                if wparam & 0xffff == SWITCH_CHECKBOX && (wparam >> 16) as u32 == BN_CLICKED =>
            {
                session.toggle_switch();
                Some(0)
            }
            SWITCH_COMPLETE => {
                session.process_switch(wparam, lparam as HWND);
                Some(0)
            }
            WM_INPUT => {
                session.process_cursor(false);
                // DefWindowProcW releases foreground raw-input resources.
                None
            }
            SAMPLE_POINTER if session.diagnostic_input => {
                // The laboratory can exercise the shell path on desktops that
                // do not deliver Raw Input for programmatic cursor movement.
                session.process_cursor(true);
                Some(0)
            }
            WM_DISPLAYCHANGE => {
                if let Some(reveal) = session.reveal.as_mut() {
                    reveal.reset_contact();
                }
                None
            }
            WM_CLOSE => None, // DefWindowProcW destroys this window.
            WM_DESTROY => {
                session.reveal = None;
                session.switch_event = None;
                // SAFETY: The owning UI thread is handling its window teardown.
                unsafe { PostQuitMessage(0) };
                Some(0)
            }
            registered if registered != 0 && registered == session.shell_created => {
                if let Some(reveal) = session.reveal.as_mut() {
                    // Handles are looked up again on the next edge contact.
                    reveal.reset_contact();
                }
                Some(0)
            }
            _ => None,
        }
    });
    // SAFETY: Unhandled messages retain their original documented parameters.
    handled.unwrap_or_else(|| unsafe { DefWindowProcW(window, message, wparam, lparam) })
}

pub(super) fn native_x64() -> io::Result<bool> {
    let mut process_machine = 0;
    let mut native_machine = 0;
    // SAFETY: Both architecture outputs are writable. The current-process
    // pseudo-handle remains valid for the call.
    if unsafe {
        IsWow64Process2(
            GetCurrentProcess(),
            &mut process_machine,
            &mut native_machine,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(process_machine == 0 && native_machine == IMAGE_FILE_MACHINE_AMD64)
}

pub fn show_startup_error(error: &io::Error) {
    let description: Vec<_> = format!("Không thể mở CustomizeWindows. {error}")
        .encode_utf16()
        .chain([0])
        .collect();
    // SAFETY: Both UTF-16 strings stay valid and terminated during the dialog.
    unsafe {
        MessageBoxW(
            null_mut(),
            description.as_ptr(),
            w!("CustomizeWindows"),
            MB_OK | MB_ICONERROR,
        )
    };
}

pub fn run() -> io::Result<()> {
    if std::env::args_os().nth(1).is_none() {
        return desktop::run();
    }
    // SAFETY: Explicit lab arguments may use an existing terminal. Keep
    // inherited output/error pipes, and never create a new console window.
    unsafe {
        if GetStdHandle(STD_OUTPUT_HANDLE).is_null() && GetStdHandle(STD_ERROR_HANDLE).is_null() {
            AttachConsole(ATTACH_PARENT_PROCESS);
        }
    }
    let Some(options) = Options::parse()? else {
        return Ok(());
    };
    let build = reveal::windows_build()?;
    if options.probe {
        let tray = reveal::taskbar();
        println!("build={}.{}", build.build, build.revision);
        println!("taskbar_detected={}", !tray.is_null());
        println!("auto_hide={}", reveal::auto_hide(tray));
        return Ok(());
    }
    if let Some(expected) = options.lab_build {
        if expected != build || !build.is_lab_target() {
            return Err(invalid(format!(
                "Lab build does not match Windows {}.{}",
                build.build, build.revision
            )));
        }
        if !native_x64()? {
            return Err(invalid("The laboratory mode requires native x64 Windows."));
        }
    }
    // SAFETY: DPI awareness is configured before this process creates any windows.
    let dpi_aware = unsafe {
        let wanted = DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2;
        SetProcessDpiAwarenessContext(wanted) != 0
            || AreDpiAwarenessContextsEqual(GetThreadDpiAwarenessContext(), wanted) != 0
    };
    if !dpi_aware {
        return Err(io::Error::last_os_error());
    }

    // SAFETY: These are program-lifetime resources or read-only system queries.
    let (instance, shell_created, cursor, background) = unsafe {
        (
            GetModuleHandleW(null()),
            RegisterWindowMessageW(w!("TaskbarCreated")),
            LoadCursorW(null_mut(), IDC_ARROW),
            GetSysColorBrush(COLOR_WINDOW),
        )
    };
    let class = WNDCLASSW {
        lpfnWndProc: Some(window_proc),
        hInstance: instance,
        hCursor: cursor,
        hbrBackground: background,
        lpszClassName: WINDOW_CLASS,
        ..WNDCLASSW::default()
    };
    // SAFETY: The class and callback have the Win32 ABI in this process.
    if unsafe { RegisterClassW(&class) } == 0 {
        return Err(io::Error::last_os_error());
    }
    SESSION.with(|slot| {
        *slot.borrow_mut() = Some(Session {
            build,
            permitted: options.lab_build.is_some(),
            activate: options.enable,
            diagnostic_input: options.diagnostic_input,
            shell_created,
            window: null_mut(),
            status: null_mut(),
            button: null_mut(),
            switch_checkbox: null_mut(),
            reveal: None,
            switch_event: None,
        });
    });
    // SAFETY: WINDOW_CLASS is registered with the same instance and the string
    // parameters are process-lifetime UTF-16 literals.
    let window = unsafe {
        CreateWindowExW(
            0,
            WINDOW_CLASS,
            w!("CustomizeWindows · Taskbar Hiện nhanh"),
            WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            540,
            225,
            null_mut(),
            null_mut(),
            instance,
            null(),
        )
    };
    if window.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: window was created on this thread and is non-null.
    unsafe { ShowWindow(window, SW_SHOWNORMAL) };
    loop {
        let mut message = MSG::default();
        // SAFETY: For this thread, Win32 writes into the initialized MSG.
        let received = unsafe { GetMessageW(&mut message, null_mut(), 0, 0) };
        if received == -1 {
            let error = io::Error::last_os_error();
            // SAFETY: This thread owns the top-level window.
            unsafe { DestroyWindow(window) };
            return Err(error);
        }
        if received == 0 {
            return Ok(());
        }
        // SAFETY: This MSG came from GetMessageW and remains valid until dispatch returns.
        unsafe {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
}
