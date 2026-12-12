mod baseline;
mod process;
mod signals;

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read};
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use customize_windows_core::live_wallpaper::{PROTOCOL, Rules, supports_build};
use customize_windows_core::taskbar::WindowsBuild;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use self::process::{Event, Renderer};
use crate::windows::journal::{directory, write_verified};

pub(super) const LIVE_TIMER: usize = 531;

struct Checkpoint {
    path: PathBuf,
    _lock: File,
}

impl Checkpoint {
    fn open() -> io::Result<Self> {
        let folder = directory()?;
        fs::create_dir_all(&folder)?;
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(folder.join("live-wallpaper.lock"))?;
        Ok(Self {
            path: folder.join("live-wallpaper.bin"),
            _lock: lock,
        })
    }

    fn save(&self, path: &Path, build: WindowsBuild) -> io::Result<()> {
        if self.path.try_exists()? {
            return Err(io::Error::other(
                "Có mốc hình nền động từ phiên trước. Hãy chọn DỌN MỐC.",
            ));
        }
        let baseline = baseline::snapshot()?;
        write_verified(&self.path, format!(
            "CWL1\nprotocol={PROTOCOL}\nbuild={}.{}\nsource={:?}\nrestore=close-renderer\n{baseline}",
            build.build, build.revision, path
        ).as_bytes())
    }

    fn clear(&self) -> io::Result<()> {
        let mut header = [0; 5];
        File::open(&self.path)?.read_exact(&mut header)?;
        if &header != b"CWL1\n" {
            return Err(io::Error::other("Không nhận diện được mốc hình nền động."));
        }
        fs::remove_file(&self.path)
    }
}

struct Session {
    _signals: signals::Signals,
    journal: Checkpoint,
    source: PathBuf,
}

pub(super) struct Controller {
    pub supported: bool,
    build: Option<WindowsBuild>,
    pub source: Option<PathBuf>,
    pub rules: Rules,
    pub stale: bool,
    pub message: String,
    session: Option<Session>,
    renderer: Option<Renderer>,
    stop_message: Option<String>,
    shell: HWND,
    rebind: bool,
}

impl Controller {
    pub(super) fn new(build: Option<WindowsBuild>) -> Self {
        let supported = supports_build(build) && super::native_x64().unwrap_or(false);
        Self {
            supported,
            build,
            source: None,
            rules: Rules::default(),
            stale: false,
            message: String::new(),
            session: None,
            renderer: None,
            stop_message: None,
            shell: null_mut(),
            rebind: false,
        }
    }

    pub(super) fn active(&self) -> bool {
        self.session.is_some()
    }

    pub(super) fn teardown(&mut self) {
        // An unexpected WM_DESTROY still kills the child; retain the marker if
        // there was no opportunity to confirm the exit and remove it normally.
        self.renderer = None;
        self.session = None;
    }

    pub(super) fn inspect(&mut self) {
        if !self.active() {
            self.stale = directory()
                .and_then(|dir| dir.join("live-wallpaper.bin").try_exists())
                .unwrap_or(false);
        }
    }

    pub(super) fn recover(&mut self) {
        if self.active() {
            return;
        }
        // Acquiring this exclusive lock also excludes a live session owned by
        // another app instance. Its job was closed before a stale marker can
        // be recovered; the retained native wallpaper is already visible.
        match Checkpoint::open().and_then(|checkpoint| checkpoint.clear()) {
            Ok(()) => {
                self.stale = false;
                self.message = "Đã dọn mốc phiên trước. Có thể bật lại hình nền động.".into();
            }
            Err(error) => self.message = error.to_string(),
        }
    }

    pub(super) fn start(&mut self, window: HWND) {
        let result = (|| -> io::Result<()> {
            if !self.supported || self.active() {
                return Ok(());
            }
            let source = self
                .source
                .clone()
                .ok_or_else(|| io::Error::other("Chọn nội dung trước khi bật."))?;
            process::executable()?;
            let build = self
                .build
                .ok_or_else(|| io::Error::other("Không xác định được bản dựng Windows."))?;
            let shell = shell_window()?;
            let journal = Checkpoint::open()?;
            journal.save(&source, build)?;
            let signals = match signals::Signals::start(window) {
                Ok(signals) => signals,
                Err(error) => {
                    journal.clear()?;
                    return Err(io::Error::other(format!(
                        "Không đăng ký được thông báo Windows. {error}"
                    )));
                }
            };
            self.shell = shell;
            self.session = Some(Session {
                _signals: signals,
                journal,
                source,
            });
            self.recheck(window);
            Ok(())
        })();
        if let Err(error) = result {
            self.message = error.to_string();
            self.inspect();
        }
    }

    pub(super) fn recheck(&mut self, window: HWND) {
        signals::acknowledge();
        let Some(session) = &self.session else {
            return;
        };
        if self.stop_message.is_some() {
            return;
        }
        if let Some(rule) = signals::reason(self.rules) {
            if let Some(renderer) = &mut self.renderer {
                renderer.stop();
                timer_off(window);
            }
            self.message = format!("Đã tạm dừng · {}", rule.label());
            return;
        }
        if self.renderer.is_some() {
            return;
        }
        let shell = match shell_window() {
            Ok(shell) => shell,
            Err(error) if self.rebind => {
                self.message = format!("Đang chờ Explorer. {error}");
                return;
            }
            Err(error) => {
                self.stop(window, &error.to_string());
                return;
            }
        };
        if let Err(error) = prepare_shell(shell) {
            if self.rebind {
                self.message = format!("Đang chờ Explorer. {error}");
            } else {
                self.stop(window, &error.to_string());
            }
            return;
        }
        match Renderer::start(window, &session.source).and_then(|renderer| {
            start_timer(window, 10000)?;
            Ok(renderer)
        }) {
            Ok(renderer) => {
                self.shell = shell;
                self.rebind = false;
                self.renderer = Some(renderer);
                self.message = "Đang mở tiến trình kết xuất…".into();
            }
            Err(error) => self.stop(
                window,
                &format!("Không khởi động được hình nền động. {error}"),
            ),
        }
    }

    pub(super) fn shell_restart(&mut self, window: HWND) {
        if !self.active() || self.stop_message.is_some() {
            return;
        }
        // TaskbarCreated can be broadcast for ordinary display changes.
        // Keep the existing player if the same Progman still owns it.
        if !self.rebind && shell_window().ok() == Some(self.shell) {
            return;
        }
        self.await_shell(window);
        self.recheck(window);
    }

    fn await_shell(&mut self, window: HWND) {
        self.rebind = true;
        if let Some(renderer) = &mut self.renderer {
            renderer.stop();
        }
        if start_timer(window, 5000).is_err() {
            self.stop(window, "Không hẹn được thời gian chờ Explorer.");
        }
    }

    pub(super) fn event(&mut self, window: HWND) {
        while let Some(event) = self
            .renderer
            .as_ref()
            .and_then(|renderer| renderer.events.try_recv().ok())
        {
            match event {
                Event::Ready(handle) => {
                    let renderer = self.renderer.as_mut().unwrap();
                    if renderer.stopping() {
                        continue;
                    }
                    if !verified_child(self.shell, handle as HWND, renderer.pid) {
                        self.stop(window, "Lớp kết xuất không khớp Explorer.");
                        continue;
                    }
                    renderer.starting = false;
                    timer_off(window);
                    self.message = "Đang phát ở lớp phía sau biểu tượng desktop.".into();
                    self.recheck(window);
                }
                Event::Exited(detail) => {
                    let renderer = self.renderer.take().unwrap();
                    let stopping = renderer.stopping();
                    if self.stop_message.is_some() {
                        self.finish(window);
                    } else if !stopping && shell_window().ok() == Some(self.shell) {
                        self.stop(window, &detail);
                    } else {
                        if !stopping {
                            self.await_shell(window);
                        }
                        self.recheck(window);
                    }
                }
            }
        }
    }

    pub(super) fn timeout(&mut self, window: HWND) {
        timer_off(window);
        if self.rebind {
            self.stop(window, "Không gắn lại được sau khi Explorer khởi động lại.");
        } else if self
            .renderer
            .as_ref()
            .is_some_and(|renderer| renderer.starting)
        {
            self.stop(window, "Tiến trình kết xuất không trả trạng thái sẵn sàng.");
        }
    }

    pub(super) fn stop(&mut self, window: HWND, message: &str) {
        if !self.active() {
            return;
        }
        timer_off(window);
        self.stop_message = Some(message.into());
        if let Some(renderer) = &mut self.renderer {
            renderer.stop();
            self.message = "Đang dừng tiến trình kết xuất…".into();
        } else {
            self.finish(window);
        }
    }

    fn finish(&mut self, window: HWND) {
        timer_off(window);
        self.rebind = false;
        let message = self.stop_message.take().unwrap_or_default();
        if let Some(session) = self.session.take() {
            match session.journal.clear() {
                Ok(()) => {
                    self.stale = false;
                    self.message = format!("{message} Desktop dùng lại nền Windows.");
                }
                Err(error) => {
                    self.stale = true;
                    self.message = format!("{message} Không dọn được mốc. {error}");
                }
            }
        }
    }
}

fn shell_window() -> io::Result<HWND> {
    // SAFETY: Read-only lookup of the raised desktop window and its icons.
    unsafe {
        let parent = FindWindowW(w!("Progman"), null());
        let layer = FindWindowExW(parent, null_mut(), w!("SHELLDLL_DefView"), null());
        if parent.is_null()
            || layer.is_null()
            || GetWindowLongW(parent, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP == 0
        {
            return Err(io::Error::other("Không thấy lớp desktop tương thích."));
        }
        Ok(parent)
    }
}

fn prepare_shell(shell: HWND) -> io::Result<()> {
    // SAFETY: The caller has verified the exact experimental build and saved
    // the recovery marker. Verify Explorer owns the recipient before asking
    // it to create its own wallpaper WorkerW. No foreign HWND is moved.
    unsafe {
        let tray = FindWindowW(w!("Shell_TrayWnd"), null());
        let icons = FindWindowExW(shell, null_mut(), w!("SHELLDLL_DefView"), null());
        let mut tray_pid = 0;
        let mut shell_pid = 0;
        GetWindowThreadProcessId(tray, &mut tray_pid);
        GetWindowThreadProcessId(shell, &mut shell_pid);
        if tray_pid == 0 || tray_pid != shell_pid || icons.is_null() {
            return Err(io::Error::other(
                "Explorer đã đổi trong lúc chuẩn bị lớp hình nền.",
            ));
        }
        if FindWindowExW(shell, icons, w!("WorkerW"), null()).is_null() {
            SendMessageTimeoutW(
                shell,
                0x052c,
                0x0d,
                1,
                SMTO_ABORTIFHUNG | SMTO_BLOCK,
                500,
                null_mut(),
            );
        }
        if FindWindowExW(shell, icons, w!("WorkerW"), null()).is_null() {
            return Err(io::Error::other(
                "Explorer chưa tạo lớp WorkerW phía sau biểu tượng.",
            ));
        }
    }
    Ok(())
}

fn verified_child(shell: HWND, hwnd: HWND, pid: u32) -> bool {
    if shell.is_null() || hwnd.is_null() || pid == 0 {
        return false;
    }
    let mut owner = 0;
    // SAFETY: These are read-only queries. The actual renderer PID comes from Child.
    unsafe {
        let icons = FindWindowExW(shell, null_mut(), w!("SHELLDLL_DefView"), null());
        GetWindowThreadProcessId(hwnd, &mut owner);
        owner == pid
            && !icons.is_null()
            && GetParent(hwnd) == shell
            && GetWindow(icons, GW_HWNDNEXT) == hwnd
            && GetWindowLongW(hwnd, GWL_STYLE) as u32 & WS_CHILD != 0
    }
}

fn start_timer(window: HWND, delay: u32) -> io::Result<()> {
    // SAFETY: The timer belongs to the owning desktop window.
    if unsafe { SetTimer(window, LIVE_TIMER, delay, None) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn timer_off(window: HWND) {
    // SAFETY: This stops only our reserved timer on the owning window.
    unsafe { KillTimer(window, LIVE_TIMER) };
}

pub(super) fn dialog_com() -> io::Result<(
    baseline::Apartment,
    baseline::TaskMem<windows_sys::Win32::UI::Shell::Common::ITEMIDLIST>,
)> {
    Ok((baseline::Apartment::open()?, baseline::TaskMem(null_mut())))
}
