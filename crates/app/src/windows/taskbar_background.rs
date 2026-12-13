use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::Arc;

use customize_windows_core::taskbar::WindowsBuild;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Com::CoCreateGuid;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::System::SystemInformation::GetWindowsDirectoryW;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::{GUID, HRESULT, w};

use super::taskbar_xaml_protocol as protocol;

pub(super) const UPDATE: u32 = WM_APP + 20;
pub(super) const TOGGLE: usize = 209;
const APPLIED: usize = 1;
const RESTORING: usize = 2;
const RESTORED: usize = 3;
const UNAVAILABLE: usize = 4;
const RESTORE_FAILED: usize = 5;
const EXPLORER_EXITED: usize = 6;
const WATCH_REJECTED: usize = 7;
const DLL: &str = "customize_taskbar_xaml.dll";

// Each entry requires TA-01 and the restore paths in TA-03 on the exact build.
const VERIFIED: &[WindowsBuild] = &[WindowsBuild {
    build: 26300,
    revision: 10248,
}];

fn supports(build: WindowsBuild) -> bool {
    VERIFIED.contains(&build)
        || (cfg!(debug_assertions)
            && build.is_lab_target()
            && std::env::var("CUSTOMIZE_WINDOWS_TASKBAR_XAML_LAB")
                .ok()
                .and_then(|value| WindowsBuild::parse(&value))
                == Some(build))
}

#[derive(Default, PartialEq, Eq)]
enum State {
    #[default]
    Off,
    Applying,
    On,
    Restoring,
    Retry,
}

pub(super) struct Background {
    dll: Option<PathBuf>,
    events: Option<Arc<Events>>,
    state: State,
    note: &'static str,
}

impl Background {
    pub(super) fn new(build: Option<WindowsBuild>) -> Self {
        let supported = build.is_some_and(supports) && super::native_x64().unwrap_or(false);
        let dll = supported
            .then(|| {
                std::env::current_exe()
                    .ok()
                    .map(|path| path.with_file_name(DLL))
            })
            .flatten()
            .filter(|path| path.is_file());
        let note = if !supported {
            "Bản dựng Windows này chưa được xác nhận."
        } else if dll.is_none() {
            "Thiếu customize_taskbar_xaml.dll."
        } else {
            "Làm trong suốt nền thanh tác vụ trong phiên này."
        };
        Self {
            dll,
            events: None,
            state: State::Off,
            note,
        }
    }

    pub(super) fn available(&self) -> bool {
        match self.state {
            State::Off => self.dll.is_some(),
            State::On | State::Retry => true,
            State::Applying | State::Restoring => false,
        }
    }

    pub(super) fn on(&self) -> bool {
        matches!(self.state, State::On | State::Restoring | State::Retry)
    }

    pub(super) fn note(&self) -> &'static str {
        self.note
    }

    pub(super) fn can_restore(&self) -> bool {
        matches!(self.state, State::On | State::Retry)
    }

    pub(super) fn toggle(&mut self, window: HWND) {
        match self.state {
            State::On | State::Retry => self.restore(),
            State::Off => {
                let Some(dll) = self.dll.clone() else { return };
                match self.start(window, dll) {
                    Ok(()) => {
                        self.state = State::Applying;
                        self.note = "Đang kiểm tra và áp dụng nền Taskbar…";
                    }
                    Err(_) => self.update(UNAVAILABLE),
                }
            }
            State::Applying | State::Restoring => {}
        }
    }

    fn start(&mut self, window: HWND, dll: PathBuf) -> io::Result<()> {
        let (pid, explorer) = explorer()?;
        let events = Arc::new(Events::create()?);
        let worker_events = events.clone();
        let target = window as usize;
        std::thread::Builder::new()
            .name("taskbar-background".into())
            .spawn(move || {
                let notify = |status| {
                    // SAFETY: This is the application's private window message.
                    // The message carries only a status code, with no borrowed data.
                    unsafe { PostMessageW(target as HWND, UPDATE, status, 0) };
                };
                run(pid, &explorer, &dll, &worker_events, notify);
            })?;
        self.events = Some(events);
        Ok(())
    }

    pub(super) fn update(&mut self, status: usize) {
        let (state, note) = match status {
            APPLIED => (
                State::On,
                "Đang trong suốt. Tắt để trả nền về trước khi bật.",
            ),
            RESTORING => (State::Restoring, "Đang khôi phục nền Taskbar…"),
            RESTORED => (State::Off, "Đã khôi phục nền Taskbar."),
            UNAVAILABLE => (
                State::Off,
                "Explorer không áp dụng được hiệu ứng trên Taskbar này.",
            ),
            WATCH_REJECTED => (
                State::Off,
                "Explorer từ chối đăng ký theo dõi XAML (0x8000FFFF).",
            ),
            RESTORE_FAILED => (
                State::Retry,
                "Chưa khôi phục nền hoặc ngắt theo dõi XAML. Bấm để thử lại.",
            ),
            EXPLORER_EXITED => (
                State::Off,
                "Explorer đã tạo lại Taskbar. Có thể bật lại hiệu ứng.",
            ),
            _ => return,
        };
        if state == State::Off {
            self.events = None;
        }
        self.state = state;
        self.note = note;
    }

    pub(super) fn stop(&self) {
        if let Some(events) = &self.events {
            signal(&events.stop);
            if self.state == State::Retry {
                signal(&events.retry);
            }
        }
    }

    pub(super) fn restore(&mut self) {
        if self.can_restore() {
            self.stop();
            self.update(RESTORING);
        }
    }
}

impl Drop for Background {
    fn drop(&mut self) {
        self.stop();
    }
}

fn explorer() -> io::Result<(u32, OwnedHandle)> {
    // SAFETY: Window identity is queried in the current interactive session.
    let mut tray_pid = 0;
    let mut shell_pid = 0;
    unsafe {
        GetWindowThreadProcessId(super::reveal::taskbar(), &mut tray_pid);
        GetWindowThreadProcessId(GetShellWindow(), &mut shell_pid);
    }
    if tray_pid == 0 || tray_pid != shell_pid {
        return Err(io::Error::other("Taskbar Explorer chưa sẵn sàng"));
    }
    // SAFETY: Only wait and image identity access are requested.
    let process = own(unsafe {
        OpenProcess(
            PROCESS_SYNCHRONIZE | PROCESS_QUERY_LIMITED_INFORMATION,
            0,
            tray_pid,
        )
    })?;
    let mut path = vec![0; 32768];
    let mut length = path.len() as u32;
    let mut windows = vec![0; 32768];
    // SAFETY: Both outputs point to appropriately sized, initialized buffers.
    unsafe {
        if QueryFullProcessImageNameW(process.as_raw_handle(), 0, path.as_mut_ptr(), &mut length)
            == 0
        {
            return Err(io::Error::last_os_error());
        }
        let windows_length =
            GetWindowsDirectoryW(windows.as_mut_ptr(), windows.len() as u32) as usize;
        if windows_length == 0 || windows_length >= windows.len() {
            return Err(io::Error::last_os_error());
        }
        windows.truncate(windows_length);
    }
    let expected = PathBuf::from(OsString::from_wide(&windows)).join("explorer.exe");
    if !expected
        .to_string_lossy()
        .eq_ignore_ascii_case(&String::from_utf16_lossy(&path[..length as usize]))
    {
        return Err(io::Error::other("Không nhận diện được tiến trình Explorer"));
    }
    Ok((tray_pid, process))
}

struct Events {
    session: String,
    stop: OwnedHandle,
    ready: OwnedHandle,
    restored: OwnedHandle,
    failed: OwnedHandle,
    watch_rejected: OwnedHandle,
    restore_failed: OwnedHandle,
    retry: OwnedHandle,
}

impl Events {
    fn create() -> io::Result<Self> {
        let mut guid = GUID::from_u128(0);
        // SAFETY: The GUID output is writable. The process ID is for this controller.
        let (hr, pid) = unsafe { (CoCreateGuid(&mut guid), GetCurrentProcessId()) };
        if hr < 0 {
            return Err(io::Error::other(format!("CoCreateGuid: {hr:#010x}")));
        }
        let mut session = format!(
            "{pid}-{:08x}{:04x}{:04x}",
            guid.data1, guid.data2, guid.data3
        );
        for byte in guid.data4 {
            use std::fmt::Write;
            let _ = write!(session, "{byte:02x}");
        }
        let create = |event, manual| {
            // SAFETY: Named events are local to the logon session. The lifetime
            // of the terminated name covers CreateEventW.
            own(unsafe {
                CreateEventW(
                    null(),
                    manual,
                    0,
                    protocol::event_name(&session, event).as_ptr(),
                )
            })
        };
        Ok(Self {
            stop: create(protocol::STOP, 1)?,
            ready: create(protocol::READY, 1)?,
            restored: create(protocol::RESTORED, 1)?,
            failed: create(protocol::FAILED, 1)?,
            watch_rejected: create(protocol::WATCH_REJECTED, 1)?,
            restore_failed: create(protocol::RESTORE_FAILED, 0)?,
            retry: create(protocol::RETRY, 0)?,
            session,
        })
    }
}

fn own(raw: HANDLE) -> io::Result<OwnedHandle> {
    if raw.is_null() {
        Err(io::Error::last_os_error())
    } else {
        // SAFETY: The caller passes a newly opened process or event handle.
        Ok(unsafe { OwnedHandle::from_raw_handle(raw) })
    }
}

fn signal(event: &OwnedHandle) {
    // SAFETY: The event is valid for the duration of this call.
    unsafe { SetEvent(event.as_raw_handle()) };
}

fn wait(handles: &[&OwnedHandle], timeout: u32) -> u32 {
    let handles: Vec<_> = handles
        .iter()
        .map(|handle| handle.as_raw_handle())
        .collect();
    // SAFETY: Each handle stays open for the entire wait and count is within
    // MAXIMUM_WAIT_OBJECTS. All waits here are on the background worker.
    unsafe { WaitForMultipleObjects(handles.len() as u32, handles.as_ptr(), 0, timeout) }
}

fn run(pid: u32, explorer: &OwnedHandle, dll: &Path, events: &Events, notify: impl Fn(usize)) {
    if attach(pid, explorer, dll, &events.session).is_err() {
        signal(&events.stop);
        notify(UNAVAILABLE);
        return;
    }
    let outcome = wait(
        &[explorer, &events.failed, &events.ready, &events.stop],
        8000,
    );
    if outcome == WAIT_OBJECT_0 {
        notify(EXPLORER_EXITED);
        return;
    }
    let applied = outcome == WAIT_OBJECT_0 + 2;
    let mut failed = !applied && outcome != WAIT_OBJECT_0 + 3;
    if applied {
        notify(APPLIED);
        match wait(&[explorer, &events.failed, &events.stop], INFINITE) {
            WAIT_OBJECT_0 => {
                notify(EXPLORER_EXITED);
                return;
            }
            outcome => failed = outcome != WAIT_OBJECT_0 + 2,
        }
    }
    signal(&events.stop);
    notify(RESTORING);
    let mut timeout = 8000;
    loop {
        match wait(
            &[explorer, &events.restored, &events.restore_failed],
            timeout,
        ) {
            WAIT_OBJECT_0 => {
                notify(EXPLORER_EXITED);
                return;
            }
            outcome if outcome == WAIT_OBJECT_0 + 1 => {
                notify(if !failed {
                    RESTORED
                } else if wait(&[&events.watch_rejected], 0) == WAIT_OBJECT_0 {
                    WATCH_REJECTED
                } else {
                    UNAVAILABLE
                });
                return;
            }
            WAIT_FAILED => {
                notify(RESTORE_FAILED);
                return;
            }
            _ => {
                notify(RESTORE_FAILED);
                timeout = INFINITE;
            }
        }
    }
}

struct Library(HMODULE);

impl Drop for Library {
    fn drop(&mut self) {
        // SAFETY: This guard owns the caller's reference from LoadLibraryExW.
        unsafe { FreeLibrary(self.0) };
    }
}

fn attach(pid: u32, process: &OwnedHandle, dll: &Path, session: &str) -> io::Result<()> {
    let dll: Vec<_> = dll.as_os_str().encode_wide().chain([0]).collect();
    let data: Vec<_> = session.encode_utf16().chain([0]).collect();
    // SAFETY: Resolve this documented entry point only from the system directory.
    let module = unsafe {
        LoadLibraryExW(
            w!("Windows.UI.Xaml.dll"),
            null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    };
    if module.is_null() {
        return Err(io::Error::last_os_error());
    }
    let module = Library(module);
    // SAFETY: module owns a live DLL reference and the name is terminated.
    let Some(address) =
        (unsafe { GetProcAddress(module.0, c"InitializeXamlDiagnosticsEx".as_ptr().cast()) })
    else {
        return Err(io::Error::last_os_error());
    };
    type Initialize = unsafe extern "system" fn(
        *const u16,
        u32,
        *const u16,
        *const u16,
        GUID,
        *const u16,
    ) -> HRESULT;
    // SAFETY: The export uses the signature in xamlOM.h. The module lives
    // until all synchronous calls return.
    let initialize: Initialize = unsafe { std::mem::transmute(address) };
    let mut result = E_FAIL;
    for endpoint in 1..=128 {
        if wait(&[process], 0) == WAIT_OBJECT_0 {
            break;
        }
        let endpoint: Vec<_> = format!("VisualDiagConnection{endpoint}")
            .encode_utf16()
            .chain([0])
            .collect();
        // SAFETY: Explorer was identified by handle, shell HWND and image
        // path. All strings are UTF-16 terminated and live for the call.
        result = unsafe {
            initialize(
                endpoint.as_ptr(),
                pid,
                w!(""),
                dll.as_ptr(),
                protocol::CLSID,
                data.as_ptr(),
            )
        };
        if result >= 0 {
            return Ok(());
        }
        if result as u32 != 0x8007_0490 {
            // HRESULT_FROM_WIN32(ERROR_NOT_FOUND)
            break;
        }
    }
    Err(io::Error::other(format!(
        "XAML Diagnostics: {result:#010x}"
    )))
}

#[cfg(test)]
mod live_qa {
    use super::*;
    use std::io::{BufRead, BufReader, Read};
    use std::process::{Command, Stdio};

    const DEATH_FIXTURE: &str = "CUSTOMIZE_WINDOWS_TASKBAR_QA_DEATH_FIXTURE";

    #[test]
    #[ignore = "requires interactive Explorer and an explicit laboratory build"]
    fn xaml_background_applies_and_restores() {
        let build = crate::windows::reveal::windows_build().unwrap();
        assert!(supports(build));
        let (pid, explorer) = explorer().unwrap();
        let dll = PathBuf::from(std::env::var_os("CUSTOMIZE_WINDOWS_TASKBAR_QA_DLL").unwrap());
        for _ in 0..2 {
            let events = Events::create().unwrap();
            attach(pid, &explorer, &dll, &events.session).unwrap();
            let apply = wait(&[&explorer, &events.failed, &events.ready], 8000);
            signal(&events.stop);
            let restore = wait(&[&explorer, &events.restored, &events.restore_failed], 8000);
            let watch_rejected = wait(&[&events.watch_rejected], 0) == WAIT_OBJECT_0;
            assert_eq!(
                apply,
                WAIT_OBJECT_0 + 2,
                "XAML did not confirm the transparent background (registration rejected: {watch_rejected})"
            );
            assert_eq!(
                restore,
                WAIT_OBJECT_0 + 1,
                "XAML did not confirm restoration"
            );
        }
    }

    #[test]
    #[ignore = "requires interactive Explorer and an explicit laboratory build"]
    fn xaml_background_restores_after_controller_exit() {
        if std::env::var_os(DEATH_FIXTURE).is_some() {
            let build = crate::windows::reveal::windows_build().unwrap();
            assert!(supports(build));
            let (pid, explorer) = explorer().unwrap();
            let dll = PathBuf::from(std::env::var_os("CUSTOMIZE_WINDOWS_TASKBAR_QA_DLL").unwrap());
            let events = Events::create().unwrap();
            attach(pid, &explorer, &dll, &events.session).unwrap();
            assert_eq!(
                wait(&[&explorer, &events.failed, &events.ready], 8000),
                WAIT_OBJECT_0 + 2
            );
            println!("\nREADY={}", events.session);
            let mut release = [0];
            let _ = io::stdin().read(&mut release);
            // Exit without setting the stop event or running a controller destructor.
            std::process::exit(0);
        }

        let mut child = Command::new(std::env::current_exe().unwrap())
            .args([
                "xaml_background_restores_after_controller_exit",
                "--ignored",
                "--nocapture",
            ])
            .env(DEATH_FIXTURE, "1")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let ready = BufReader::new(child.stdout.take().unwrap())
            .lines()
            .map_while(Result::ok)
            .find_map(|line| line.strip_prefix("READY=").map(str::to_owned));
        let restored = ready.map(|session| {
            let name = protocol::event_name(&session, protocol::RESTORED);
            // SAFETY: The event name came from our child and remains terminated.
            own(unsafe { OpenEventW(PROCESS_SYNCHRONIZE, 0, name.as_ptr()) })
        });
        drop(child.stdin.take());
        assert!(child.wait().unwrap().success());
        let restored = restored.expect("child never applied the effect").unwrap();
        assert_eq!(wait(&[&restored], 8000), WAIT_OBJECT_0);
    }
}
