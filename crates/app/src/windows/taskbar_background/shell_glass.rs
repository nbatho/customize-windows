//! The same XAML diagnostics lifecycle as Taskbar, restricted to the three
//! system UI hosts. Each has an independent checkpoint, stop and retry event.
mod notifications;
use super::*;
use crate::windows::{glass, registry::high_contrast, taskbar_settings::Settings};
use customize_windows_core::taskbar_settings::{Setting, Value};
pub(in crate::windows) use notifications::{READY as CARDS_READY, TIMER};
pub(in crate::windows) const UPDATE: u32 = WM_APP + 24;

fn host(surface: Surface) -> io::Result<(u32, OwnedHandle)> {
    let mut root = [0u16; 512];
    // SAFETY: Windows writes into a bounded UTF-16 buffer.
    let n = unsafe { GetWindowsDirectoryW(root.as_mut_ptr(), root.len() as u32) } as usize;
    if n == 0 || n >= root.len() {
        return Err(io::Error::last_os_error());
    }
    let expected = PathBuf::from(OsString::from_wide(&root[..n])).join(surface.image());
    // EnumWindows excludes packaged windows. Query top-level HWNDs only
    // on this desktop, without opening or reading any window content.
    let mut checked = std::collections::HashSet::new();
    let mut seen = std::collections::HashSet::new();
    let mut hwnd = null_mut();
    loop {
        // SAFETY: No class/title filter, the previous HWND is borrowed.
        hwnd = unsafe { FindWindowExW(null_mut(), hwnd, std::ptr::null(), std::ptr::null()) };
        if hwnd.is_null() || !seen.insert(hwnd) {
            break;
        }
        let mut pid = 0;
        // SAFETY: Read the owning PID of top-level windows on this desktop.
        // Open only for limited path verification and process-exit notification.
        unsafe {
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == 0 || !checked.insert(pid) {
                continue;
            }
            let Ok(process) = own(OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                0,
                pid,
            )) else {
                continue;
            };
            let mut path = [0u16; 512];
            let mut len = path.len() as u32;
            if QueryFullProcessImageNameW(process.as_raw_handle(), 0, path.as_mut_ptr(), &mut len)
                != 0
                && expected
                    .to_string_lossy()
                    .eq_ignore_ascii_case(&String::from_utf16_lossy(&path[..len as usize]))
            {
                return Ok((pid, process));
            }
        }
    }
    Err(io::Error::other("Mở bảng Windows tương ứng rồi thử lại."))
}

#[derive(Default)]
pub(in crate::windows) struct Session {
    events: Option<Arc<Events>>,
    backing: Option<notifications::Backing>,
    dispatcher: Option<notifications::blur::Dispatcher>,
    state: State,
    pub note: &'static str,
}

impl Session {
    pub fn active(&self) -> bool {
        self.events.is_some() || self.backing.is_some()
    }
    pub fn retry(&self) -> bool {
        self.state == State::Retry
    }
    pub fn label(&self) -> &'static str {
        match self.state {
            State::Off => "Áp dụng",
            State::Applying => "Hủy",
            State::On => "Khôi phục",
            State::Restoring => "Đang trả…",
            State::Retry => "Thử lại",
        }
    }
    pub fn toggle(
        &mut self,
        owner: HWND,
        build: Option<WindowsBuild>,
        surface: Surface,
        tint: u8,
        radius: u8,
    ) {
        if self.active() {
            self.stop();
            return;
        }

        if !glass::panel_supported(build, surface)
            || !matches!(high_contrast(), Ok(false))
            || !matches!(
                Settings::new(build).read(Setting::Transparency),
                Ok(Value::On)
            )
            || Surface::decode(surface.encode(tint)).is_none()
        {
            self.note = "Kiểm tra bản dựng, tương phản cao và hiệu ứng Windows.";
            return;
        }
        if !surface.uses_xaml() {
            if !customize_windows_core::glass::NOTIFICATION_RADII.contains(&radius) {
                self.note = "Bán kính Win+N không hợp lệ.";
                return;
            }
            if radius > 0 && self.dispatcher.is_none() {
                self.dispatcher = notifications::blur::Dispatcher::new().ok();
            }
            self.backing =
                notifications::Backing::start(owner, tint, radius, self.dispatcher.as_ref());
            if self.backing.is_some() {
                self.state = State::On;
                self.note = if radius == 0 && tint == 0 {
                    "Giữ nguyên nền Win+N của Windows."
                } else {
                    "Mở Win+N để áp dụng nền riêng."
                };
            } else {
                self.note = "Không bật được nền Win+N. Thử mức Gốc.";
            }
            return;
        }
        let Some(dll) = std::env::current_exe()
            .ok()
            .map(|p| p.with_file_name(DLL))
            .filter(|p| p.is_file())
        else {
            self.note = "Không tìm thấy DLL XAML đi cùng ứng dụng.";
            return;
        };
        let Ok((pid, process)) = host(surface) else {
            self.note = "Mở bảng tương ứng trước, rồi thử lại.";
            return;
        };
        match Events::launch(owner, dll, pid, process, surface.encode(tint)) {
            Ok(events) => {
                self.events = Some(events);
                self.state = State::Applying;
                self.note = "Mở bảng trong 20 giây để nhận diện nền.";
            }
            Err(_) => self.note = "Không khởi tạo được phiên XAML.",
        }
    }
    pub fn environment_changed(&self) {
        if let Some(backing) = &self.backing {
            backing.environment_changed();
        }
    }
    pub fn refresh_notifications(&mut self, ready: bool) {
        if let Some(backing) = self.backing.as_mut()
            && let Some(note) = (if ready {
                backing.show()
            } else {
                backing.update()
            })
        {
            self.note = note;
        }
    }
    pub fn stop(&mut self) {
        if self.backing.take().is_some() {
            self.state = State::Off;
            self.note = "Đã trả nền gốc.";
        }
        if let Some(events) = &self.events {
            signal(&events.stop);
            if self.retry() {
                signal(&events.retry)
            }
            self.update(RESTORING);
        }
    }
    pub fn update(&mut self, status: usize) {
        if !self.active() {
            return;
        }
        let (state, note) = match status {
            APPLIED if self.state == State::Applying => (
                State::On,
                "Đã xác minh cọ nền. Khôi phục trước khi đổi mức.",
            ),
            RESTORING => (State::Restoring, "Đang trả nền gốc…"),
            RESTORED => (State::Off, "Đã trả nền gốc."),
            RESTORE_FAILED => (State::Retry, "Chưa khôi phục xong. Chọn Thử lại."),
            WATCH_REJECTED => (State::Off, "Windows từ chối phiên XAML."),
            CHECKPOINT_FAILED => (State::Off, "Không ghi hoặc dọn được mốc khôi phục."),
            PREVIOUS_SESSION => (
                State::Off,
                "Có mốc dở dang. Hãy đăng xuất rồi đăng nhập lại.",
            ),
            EXPLORER_EXITED => (State::Off, "Windows đã đóng bảng này."),
            UNAVAILABLE => (
                State::Off,
                "Không nhận diện được nền hoặc Windows từ chối XAML.",
            ),
            _ => return,
        };
        self.note = note;
        self.state = state;
        if self.state == State::Off {
            self.events = None;
        }
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        self.stop()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "interactive Windows shell, explicit CW_GLASS_LAB surface and isolated LOCALAPPDATA"]
    fn shell_glass_live_round_trip() {
        let target = match std::env::var("CW_GLASS_LAB").unwrap().as_str() {
            "Start" => Surface::Start,
            "Quick" => Surface::Quick,

            _ => panic!("unknown surface"),
        };
        let build = crate::windows::reveal::windows_build().unwrap();
        assert!(glass::panel_supported(Some(build), target));
        assert!(matches!(high_contrast(), Ok(false)));
        assert!(matches!(
            Settings::new(Some(build)).read(Setting::Transparency),
            Ok(Value::On)
        ));
        let dll = PathBuf::from(std::env::var_os("CARGO_TARGET_DIR").unwrap())
            .join("x86_64-pc-windows-msvc")
            .join(if cfg!(debug_assertions) {
                "debug"
            } else {
                "release"
            })
            .join(DLL);
        assert!(dll.is_file());
        let (pid, process) = host(target).unwrap();
        let events = Events::create().unwrap();
        let word = target.encode(0);
        events.levels.word().store(word, Ordering::Release);
        let (path, _guard) = checkpoint(pid, &process, word).unwrap();
        let applied = std::cell::Cell::new(false);
        let retried = std::cell::Cell::new(false);
        let result = run(pid, &process, &dll, &events, |status| {
            eprintln!("{target:?} status {status}");
            if status == APPLIED {
                applied.set(true);
                std::thread::sleep(std::time::Duration::from_millis(600));
                signal(&events.stop);
            } else if status == RESTORE_FAILED {
                assert!(!retried.replace(true), "restore timed out twice");
                signal(&events.retry);
            }
        });
        eprintln!("{target:?} result {result}");
        if matches!(
            result,
            RESTORED | UNAVAILABLE | WATCH_REJECTED | EXPLORER_EXITED
        ) {
            fs::remove_file(path).unwrap();
        }
        assert!(applied.get() && result == RESTORED);
    }
}
