use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::{fs, io};

use super::advanced_events::{Foreground, Watch, foreground};
use customize_windows_core::taskbar::{Backdrop, TaskbarAppearance, TaskbarLayout, WindowsBuild};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::Com::CoCreateGuid;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::System::Memory::{CreateFileMappingW, PAGE_READWRITE};
use windows_sys::Win32::System::SystemInformation::GetWindowsDirectoryW;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::{GUID, HRESULT, w};

use super::taskbar_xaml_protocol as protocol;
use customize_windows_core::glass::Surface;
pub(super) mod shell_glass;

pub(super) const UPDATE: u32 = WM_APP + 20;
pub(super) const TOGGLE: usize = 209;
const APPLIED: usize = 1;
const RESTORING: usize = 2;
const RESTORED: usize = 3;
const UNAVAILABLE: usize = 4;
const RESTORE_FAILED: usize = 5;
const EXPLORER_EXITED: usize = 6;
const WATCH_REJECTED: usize = 7;
const CHECKPOINT_FAILED: usize = 8;
const PREVIOUS_SESSION: usize = 9;
const DLL: &str = "customize_taskbar_xaml.dll";

// Each entry requires TA-01 and the restore paths in TA-03 on the exact build.
const VERIFIED: &[WindowsBuild] = &[
    WindowsBuild {
        build: 26300,
        revision: 10248,
    },
    WindowsBuild {
        build: 26300,
        revision: 10251,
    },
];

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
    pub(super) appearance: TaskbarAppearance,
    pub(super) layout: TaskbarLayout,
    pub(super) selected_rule: usize,
    pub(super) layout_only: bool,
    pub(super) failed: bool,
    process: String,
    watch: Option<Rc<Watch>>,
    context: Backdrop,
    source: Option<HWND>,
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
            "Bật để áp dụng các mức bên dưới trong phiên này."
        };
        Self {
            appearance: TaskbarAppearance::default(),
            layout: TaskbarLayout::default(),
            selected_rule: 0,
            layout_only: false,
            failed: false,
            process: String::new(),
            watch: None,
            context: Backdrop::default(),
            source: None,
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

    pub(super) fn editable(&self) -> bool {
        self.configure() || (self.state == State::On && !self.layout_only)
    }

    pub(super) fn configure(&self) -> bool {
        self.dll.is_some() && self.state == State::Off
    }

    pub(super) fn watching(&self) -> bool {
        self.watch.is_some()
    }

    fn begin_watch(&mut self, window: HWND) -> bool {
        match Watch::start(window) {
            Ok(watch) => {
                self.watch = Some(watch);
                self.recheck();
                true
            }
            Err(_) => {
                self.note = "Không thể theo dõi cửa sổ đang dùng.";
                self.failed = true;
                false
            }
        }
    }

    pub(super) fn toggle_adaptive(&mut self, window: HWND) {
        if !self.editable() {
            return;
        }
        let adaptive = !self.appearance.adaptive;
        if adaptive && self.state == State::On && !self.watching() && !self.begin_watch(window) {
            return;
        }
        self.appearance.adaptive = adaptive;
        if !self.appearance.needs_watch() {
            self.watch = None;
            self.source = None;
        }
        self.publish();
    }

    pub(super) fn recheck(&mut self) {
        if !self.watching() {
            return;
        }
        // Count the settings window as an ordinary app. Taskbar focus alone
        // should not change the appearance while its source remains visible.
        let current = foreground(null_mut(), false, false, self.source);
        self.context = match current {
            Foreground::Taskbar {
                source_unavailable: false,
            } if self.source.is_some() => return,
            Foreground::Window {
                maximized: true, ..
            }
            | Foreground::Window {
                fullscreen: true, ..
            } => Backdrop::Maximized,
            Foreground::Window { .. } => Backdrop::Window,
            _ => Backdrop::Desktop,
        };
        let source = current.window();
        if self.source != source {
            self.process = source
                .filter(|_| !self.appearance.rules.is_empty())
                .map(super::window_manager::process_basename)
                .unwrap_or_default();
        }
        self.source = source;
        self.publish();
    }

    pub(super) fn sliders(&self) -> [(&'static str, u8); 4] {
        let a = &self.appearance;
        [
            if a.adaptive {
                ("Desktop", a.desktop)
            } else {
                ("Độ đậm nền", a.fixed)
            },
            ("Độ đậm viền", a.border),
            ("Cửa sổ thường", a.window),
            ("Phóng to", a.maximized),
        ]
    }

    pub(super) fn set_level(&mut self, index: usize, value: u8) -> bool {
        if !self.editable() {
            return false;
        }
        let a = &mut self.appearance;
        let target = match index {
            0 if a.adaptive => &mut a.desktop,
            0 => &mut a.fixed,
            1 => &mut a.border,
            2 if a.adaptive => &mut a.window,
            3 if a.adaptive => &mut a.maximized,
            _ => return false,
        };
        let value = value.min(100);
        if *target == value {
            return false;
        }
        *target = value;
        self.publish();
        true
    }

    fn snapshot(&self) -> u64 {
        self.layout.encode(
            (!self.layout_only).then(|| self.appearance.resolve(self.context, &self.process)),
        )
    }

    fn publish(&mut self) {
        if self.state == State::On {
            if let Some(events) = &self.events {
                events.set_levels(self.snapshot());
            }
            self.note = if self.layout_only {
                "Đang dùng bố cục và giữ nền Windows. Tắt để sửa."
            } else if !self.appearance.rules.is_empty() {
                "Đang ưu tiên quy tắc theo ứng dụng. Tắt để sửa."
            } else if self.appearance.adaptive {
                "Đang đổi nền theo cửa sổ trên tất cả màn hình."
            } else {
                "Kéo để đổi nền. Tắt để trả cả bố cục về ban đầu."
            };
        }
    }

    pub(super) fn on(&self) -> bool {
        matches!(self.state, State::On | State::Restoring | State::Retry)
    }

    pub(super) fn note(&self) -> &'static str {
        if self.configure() && !self.layout.valid() {
            return "Kiểm tra chiều cao và cỡ nút ở Dock & cỡ.";
        }
        self.note
    }

    pub(super) fn can_restore(&self) -> bool {
        matches!(self.state, State::On | State::Retry)
    }

    pub(super) fn active(&self) -> bool {
        self.events.is_some()
    }

    pub(super) fn needs_retry(&self) -> bool {
        self.state == State::Retry
    }

    pub(super) fn toggle(&mut self, window: HWND) {
        self.toggle_session(window, false);
    }

    pub(super) fn toggle_session(&mut self, window: HWND, layout_only: bool) {
        match self.state {
            State::On | State::Retry => self.restore(),
            State::Off => {
                let Some(dll) = self.dll.clone() else { return };
                if !self.layout.valid() || (layout_only && self.layout == TaskbarLayout::default())
                {
                    self.note = "Chọn bố cục phù hợp với cỡ nút và biểu tượng.";
                    return;
                }
                self.layout_only = layout_only;
                self.process.clear();
                if !layout_only && self.appearance.needs_watch() && !self.begin_watch(window) {
                    return;
                }
                match self.start(window, dll) {
                    Ok(()) => {
                        self.state = State::Applying;
                        self.note = "Đang kiểm tra và áp dụng hiệu ứng Taskbar…";
                    }
                    Err(_) => self.update(UNAVAILABLE),
                }
            }
            State::Applying | State::Restoring => {}
        }
    }

    fn start(&mut self, window: HWND, dll: PathBuf) -> io::Result<()> {
        let (pid, explorer) = explorer()?;
        self.events = Some(Events::launch(window, dll, pid, explorer, self.snapshot())?);
        Ok(())
    }
}

impl Events {
    fn launch(
        window: HWND,
        dll: PathBuf,
        pid: u32,
        explorer: OwnedHandle,
        snapshot: u64,
    ) -> io::Result<Arc<Self>> {
        let events = Arc::new(Self::create()?);
        let surface = Surface::decode(snapshot).map(|(target, _)| target);
        events.levels.word().store(snapshot, Ordering::Release);
        let worker_events = events.clone();
        let target = window as usize;
        std::thread::Builder::new()
            .name("taskbar-background".into())
            .spawn(move || {
                let notify = |status| {
                    // SAFETY: This is the application's private window message.
                    // The message carries only a status code, with no borrowed data.
                    let (msg, index) =
                        surface.map_or((UPDATE, 0), |s| (shell_glass::UPDATE, s as isize));
                    unsafe { PostMessageW(target as HWND, msg, status, index) };
                };
                let (path, lock) = match checkpoint(pid, &explorer, snapshot) {
                    Ok(checkpoint) => checkpoint,
                    Err(status) => return notify(status),
                };
                let mut status = run(pid, &explorer, &dll, &worker_events, notify);
                if matches!(
                    status,
                    RESTORED | EXPLORER_EXITED | WATCH_REJECTED | UNAVAILABLE
                ) && fs::remove_file(path).is_err()
                {
                    status = CHECKPOINT_FAILED;
                }
                drop(lock);
                notify(status);
            })?;
        Ok(events)
    }
}

impl Background {
    pub(super) fn update(&mut self, status: usize) {
        if status == APPLIED && self.state != State::Applying {
            return;
        }
        let (state, note) = match status {
            APPLIED => (State::On, ""),
            RESTORING => (State::Restoring, "Đang khôi phục nền và bố cục…"),
            RESTORED => (State::Off, "Đã khôi phục hiệu ứng Taskbar."),
            UNAVAILABLE => (
                State::Off,
                "Explorer không áp dụng được hiệu ứng trên Taskbar này.",
            ),
            WATCH_REJECTED => (
                State::Off,
                "Explorer từ chối đăng ký theo dõi XAML (0x8000FFFF).",
            ),
            RESTORE_FAILED => (State::Retry, "Chưa khôi phục xong. Bấm để thử lại."),
            CHECKPOINT_FAILED => (State::Off, "Không thể lưu, xác minh hoặc dọn mốc XAML."),
            PREVIOUS_SESSION => (
                State::Off,
                "Phiên cũ chưa xác nhận khôi phục. Hãy khởi động lại Explorer.",
            ),
            EXPLORER_EXITED => (
                State::Off,
                "Explorer đã tạo lại Taskbar. Có thể bật lại hiệu ứng.",
            ),
            _ => return,
        };
        if state == State::Off {
            self.events = None;
            self.layout_only = false;
        }
        self.state = state;
        self.failed = matches!(
            status,
            UNAVAILABLE | WATCH_REJECTED | RESTORE_FAILED | CHECKPOINT_FAILED | PREVIOUS_SESSION
        );
        self.note = note;
        if self.state == State::On {
            self.publish();
        } else {
            self.watch = None;
            self.source = None;
        }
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

// Keep ownership until the DLL confirms restoration or its Explorer exits.
// An interrupted worker leaves the marker on disk, including on process death.
fn checkpoint(
    pid: u32,
    explorer: &OwnedHandle,
    snapshot: u64,
) -> Result<(PathBuf, fs::File), usize> {
    let name = Surface::decode(snapshot).map_or_else(
        || "taskbar-xaml".to_owned(),
        |(s, _)| format!("glass-xaml-{}", s as u8),
    );
    let (dir, lock) =
        super::journal::open_lock(&format!("{name}.lock")).map_err(|_| CHECKPOINT_FAILED)?;
    let path = dir.join(format!("{name}-v1.txt"));
    let build = super::reveal::windows_build().map_err(|_| CHECKPOINT_FAILED)?;
    let [mut created, mut exited, mut kernel, mut user] = [FILETIME::default(); 4];
    // SAFETY: The worker holds the queried process handle and all four FILETIME
    // outputs are distinct and writable for this synchronous call.
    if unsafe {
        GetProcessTimes(
            explorer.as_raw_handle(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    } == 0
    {
        return Err(CHECKPOINT_FAILED);
    }
    let start = u64::from(created.dwHighDateTime) << 32 | u64::from(created.dwLowDateTime);
    save_checkpoint(&path, pid, start, build, snapshot)?;
    Ok((path, lock))
}

fn checkpoint_owner(contents: &str) -> Option<(u32, u64)> {
    // A truncated creation time may still parse as a different, valid
    // number. Verify the rest of CWX1 before allowing a new attachment.
    let mut lines = contents.lines();
    if lines.next()? != "CWX1" {
        return None;
    }
    let pid = lines.next()?.parse::<u32>().ok()?;
    let start = lines.next()?.parse::<u64>().ok()?;
    WindowsBuild::parse(lines.next()?.strip_prefix("build=")?)?;
    let version = lines.next()?.strip_prefix("version=")?;
    let layout = lines.next()?.strip_prefix("layout_and_levels=")?;
    if pid == 0
        || start == 0
        || version.trim().is_empty()
        || layout.len() != 16
        || !layout.bytes().all(|b| b.is_ascii_hexdigit())
        || lines.next()? != "recovery=restart-explorer"
        || lines.next().is_some()
    {
        return None;
    }
    let word = u64::from_str_radix(layout, 16).ok()?;
    if Surface::decode(word).is_none() {
        TaskbarLayout::decode(word)?;
    }
    Some((pid, start))
}

fn save_checkpoint(
    path: &Path,
    pid: u32,
    start: u64,
    build: WindowsBuild,
    snapshot: u64,
) -> Result<(), usize> {
    match fs::read_to_string(path) {
        Ok(previous) => {
            if checkpoint_owner(&previous).ok_or(CHECKPOINT_FAILED)? == (pid, start) {
                return Err(PREVIOUS_SESSION);
            }
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => {}
        Err(_) => return Err(CHECKPOINT_FAILED),
    }
    let contents = format!(
        "CWX1\n{pid}\n{start}\nbuild={}.{}\nversion={}\nlayout_and_levels={snapshot:016x}\nrecovery=restart-explorer\n",
        build.build,
        build.revision,
        env!("CARGO_PKG_VERSION")
    );
    super::journal::write_verified(path, contents.as_bytes()).map_err(|_| CHECKPOINT_FAILED)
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
    levels: protocol::Levels,
    change: OwnedHandle,
    session: String,
    glass_connected: OwnedHandle,
    stop: OwnedHandle,
    ready: OwnedHandle,
    restored: OwnedHandle,
    failed: OwnedHandle,
    watch_rejected: OwnedHandle,
    restore_failed: OwnedHandle,
    retry: OwnedHandle,
}

impl Events {
    fn set_levels(&self, next: u64) {
        if self.levels.word().swap(next, Ordering::Release) != next {
            signal(&self.change);
        }
    }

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
        // SAFETY: A unique, session-local paging-file mapping is zero initialized
        // and large enough for the atomic pair. The UTF-16 name outlives the call.
        let mapping = own(unsafe {
            CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                null(),
                PAGE_READWRITE,
                0,
                8,
                protocol::event_name(&session, protocol::LEVELS).as_ptr(),
            )
        })?;
        Ok(Self {
            levels: protocol::Levels::map(mapping).ok_or_else(io::Error::last_os_error)?,
            change: create(protocol::CHANGE, 0)?,
            glass_connected: create(protocol::GLASS_CONNECTED, 1)?,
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

fn run(
    pid: u32,
    explorer: &OwnedHandle,
    dll: &Path,
    events: &Events,
    notify: impl Fn(usize),
) -> usize {
    if wait(&[&events.stop], 0) == WAIT_OBJECT_0 {
        return RESTORED;
    }
    if let Err(_error) = attach(pid, explorer, dll, &events.session) {
        #[cfg(test)]
        eprintln!("XAML: {_error:?}");
        signal(&events.stop);
        return UNAVAILABLE;
    }
    let outcome = wait(
        &[explorer, &events.failed, &events.ready, &events.stop],
        if Surface::decode(events.levels.word().load(Ordering::Acquire)).is_some() {
            20000
        } else {
            8000
        },
    );
    if outcome == WAIT_OBJECT_0 {
        return EXPLORER_EXITED;
    }
    let applied = outcome == WAIT_OBJECT_0 + 2;
    let mut failed = !applied && outcome != WAIT_OBJECT_0 + 3;
    if applied {
        notify(APPLIED);
        match wait(&[explorer, &events.failed, &events.stop], INFINITE) {
            WAIT_OBJECT_0 => return EXPLORER_EXITED,
            outcome => failed = outcome != WAIT_OBJECT_0 + 2,
        }
    }
    signal(&events.stop);
    // A host can accept the diagnostic request without ever starting the
    // extension. A late peer must acknowledge first and observe our stop
    // before subscribing. Never wait for a nonexistent restore worker.
    if !applied
        && Surface::decode(events.levels.word().load(Ordering::Acquire)).is_some()
        && wait(&[&events.glass_connected], 0) == WAIT_TIMEOUT
    {
        return if failed { UNAVAILABLE } else { RESTORED };
    }
    notify(RESTORING);
    let mut timeout = 8000;
    loop {
        match wait(
            &[explorer, &events.restored, &events.restore_failed],
            timeout,
        ) {
            WAIT_OBJECT_0 => return EXPLORER_EXITED,
            outcome if outcome == WAIT_OBJECT_0 + 1 => {
                return if !failed {
                    RESTORED
                } else if wait(&[&events.watch_rejected], 0) == WAIT_OBJECT_0 {
                    WATCH_REJECTED
                } else {
                    UNAVAILABLE
                };
            }
            WAIT_FAILED => return PREVIOUS_SESSION,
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
    fn retry_keeps_xaml_events_until_restoration_is_confirmed() -> io::Result<()> {
        // Exercise the controller using private Win32 events, without attaching
        // to Explorer. The worker would normally send these status messages.
        let events = Arc::new(Events::create()?);
        let mut background = Background::new(None);
        background.events = Some(events.clone());
        background.state = State::Applying;
        background.update(APPLIED);
        background.restore();
        assert_eq!(wait(&[&events.stop], 0), WAIT_OBJECT_0);
        assert!(background.active());
        assert!(!background.can_restore());
        background.update(RESTORE_FAILED);
        assert!(background.needs_retry() && background.can_restore());
        background.restore();
        assert_eq!(wait(&[&events.retry], 0), WAIT_OBJECT_0);
        assert!(background.active());
        background.update(RESTORED);
        assert!(!background.active());
        assert!(!background.failed);
        background.update(APPLIED);
        assert!(!background.on());
        Ok(())
    }

    #[test]
    fn rejected_xaml_checkpoint_leaves_controller_off() -> io::Result<()> {
        for status in [PREVIOUS_SESSION, CHECKPOINT_FAILED] {
            let mut background = Background::new(None);
            background.state = State::Applying;
            background.events = Some(Arc::new(Events::create()?));
            background.layout_only = true;
            background.update(status);
            assert!(background.failed);
            assert!(!background.active() && !background.layout_only);
            assert!(!background.on() && !background.can_restore());
        }
        Ok(())
    }

    #[test]
    fn incomplete_or_damaged_xaml_marker_never_authorizes_replacement() -> io::Result<()> {
        let dir = std::env::temp_dir().join(format!("cw-xaml-guard-{}", std::process::id()));
        fs::create_dir(&dir)?;
        let path = dir.join("checkpoint.txt");
        let save = |start| save_checkpoint(&path, 42, start, VERIFIED[0], 0);
        save(123456).unwrap();
        let valid = fs::read_to_string(&path)?;
        assert_eq!(checkpoint_owner(&valid), Some((42, 123456)));
        for end in 0..valid.trim_end().len() {
            assert!(checkpoint_owner(&valid[..end]).is_none(), "cut at {end}");
        }
        for damaged in [
            "CWX1\n42\n123".to_string(),
            valid.replace("build=26300.10248", "build=26300."),
            valid.replace("0000000000000000", "00000000000000ff"),
            valid.replace("recovery=restart-explorer", "recovery=unknown"),
            format!("{valid}extra\n"),
        ] {
            fs::write(&path, &damaged)?;
            assert_eq!(save(654321), Err(CHECKPOINT_FAILED));
            assert_eq!(fs::read_to_string(&path)?, damaged);
        }
        fs::write(&path, &valid)?;
        let blocked = path.with_extension("tmp");
        fs::create_dir(&blocked)?;
        assert_eq!(save(654321), Err(CHECKPOINT_FAILED));
        assert_eq!(fs::read_to_string(&path)?, valid);
        fs::remove_dir(blocked)?;
        save(654321).unwrap();
        assert_eq!(
            checkpoint_owner(&fs::read_to_string(&path)?),
            Some((42, 654321))
        );
        fs::remove_file(path)?;
        fs::remove_dir(dir)
    }

    #[test]
    fn interrupted_xaml_session_blocks_reattach_until_explorer_changes() {
        let path = std::env::temp_dir().join(format!("cw-xaml-{}.txt", std::process::id()));
        let build = VERIFIED[0];
        let save = |start| save_checkpoint(&path, 42, start, build, 0);
        save(100).unwrap();
        let before = fs::read_to_string(&path).unwrap();
        assert!(before.contains("build=26300.10248"));
        assert_eq!(save(100), Err(PREVIOUS_SESSION));
        assert_eq!(fs::read_to_string(&path).unwrap(), before);
        save(200).unwrap();
        fs::write(&path, b"CWX1\n42\n").unwrap();
        assert_eq!(save(300), Err(CHECKPOINT_FAILED));
        assert_eq!(fs::read(&path).unwrap(), b"CWX1\n42\n");
        fs::remove_file(path).unwrap();
    }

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
