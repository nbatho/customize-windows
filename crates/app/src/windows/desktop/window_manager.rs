use std::ffi::OsString;
use std::mem::size_of;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::thread::{self, JoinHandle};

use customize_windows_core::setting_tx::Value;
use customize_windows_core::taskbar::WindowsBuild;
use customize_windows_core::window_manager::{Config, NEAR_FULL_PERCENT};
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::Controls::Dialogs::{
    GetOpenFileNameW, OFN_EXPLORER, OFN_FILEMUSTEXIST, OFN_NOCHANGEDIR, OFN_PATHMUSTEXIST,
    OPENFILENAMEW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetWindowRect, MF_STRING, PostMessageW,
    TPM_NONOTIFY, TPM_RETURNCMD, TrackPopupMenu,
};
use windows_sys::w;

use super::registry_panel::confirm_warning;
use super::{WINDOW_BORDER_FINISHED, wide};
use crate::windows::window_manager::{self, Manager, border};

pub(super) const AUTO_CENTER: usize = 270;
pub(super) const SIZE_PRESET: usize = 271;
pub(super) const GAP_PRESET: usize = 272;
pub(super) const ALWAYS_ON_TOP: usize = 273;
pub(super) const SMART_MAXIMIZE: usize = 274;
pub(super) const RESET: usize = 275;
pub(super) const SET_SIZE_90: usize = 276;
pub(super) const SET_SIZE_85: usize = 277;
pub(super) const SET_SIZE_80: usize = 278;
pub(super) const SET_GAP_0: usize = 279;
pub(super) const SET_GAP_12: usize = 290;
pub(super) const SET_GAP_24: usize = 291;
pub(super) const SET_SIZE_98: usize = 463;
pub(super) const WINDOW_BORDER: usize = 464;
pub(super) const SIZE_CHOICES: [(usize, u8, &str); 4] = [
    (SET_SIZE_98, NEAR_FULL_PERCENT, "98% Gần đầy"),
    (SET_SIZE_90, 90, "90% Chuẩn"),
    (SET_SIZE_85, 85, "85% Thoáng"),
    (SET_SIZE_80, 80, "80% Gọn"),
];
pub(super) const SIZE_CHOICE_WIDTH: i32 = 94;
pub(super) const SIZE_CHOICE_STEP: i32 = SIZE_CHOICE_WIDTH + 2;
pub(super) const EXC_EDIT: usize = 450;
pub(super) const EXC_ADD: usize = 451;
pub(super) const EXC_PICK_EXE: usize = 452;
pub(super) const EXC_RESET: usize = 453;
pub(super) const EXC_ALL: usize = 454;
pub(super) const EXC_CHIP_BASE: usize = 455;
pub(super) const EXC_CHIP_MAX: usize = 8;
pub(super) const EXC_CHIP_LAST: usize = EXC_CHIP_BASE + EXC_CHIP_MAX - 1;

pub(super) const COMMANDS: &[usize] = &[
    AUTO_CENTER,
    SIZE_PRESET,
    GAP_PRESET,
    ALWAYS_ON_TOP,
    SMART_MAXIMIZE,
    RESET,
    SET_SIZE_90,
    SET_SIZE_85,
    SET_SIZE_80,
    SET_SIZE_98,
    SET_GAP_0,
    SET_GAP_12,
    SET_GAP_24,
];

pub(super) fn handles_command(id: usize) -> bool {
    COMMANDS.contains(&id)
        || matches!(id, EXC_ADD | EXC_PICK_EXE | EXC_RESET | EXC_ALL)
        || (EXC_CHIP_BASE..=EXC_CHIP_LAST).contains(&id)
}

pub(super) struct Panel {
    pub config: Config,
    pub message: String,
    pub failed: bool,
    build: Option<WindowsBuild>,
    pub border_supported: bool,
    pub border_view: Option<border::View>,
    border_worker: Option<JoinHandle<border::Outcome>>,
    manager: Option<Manager>,
}

impl Panel {
    pub(super) fn new(build: Option<WindowsBuild>) -> Self {
        Self {
            config: window_manager::load_config(),
            message: String::new(),
            failed: false,
            build,
            border_supported: border::supported(build),
            border_view: None,
            border_worker: None,
            manager: None,
        }
    }

    pub(super) fn border_busy(&self) -> bool {
        self.border_worker.is_some()
    }

    pub(super) fn border_on(&self) -> bool {
        self.border_view
            .as_ref()
            .and_then(|view| view.value)
            .is_some_and(Value::enabled)
    }

    pub(super) fn border_editable(&self) -> bool {
        self.border_supported
            && !self.border_busy()
            && self
                .border_view
                .as_ref()
                .is_some_and(|view| view.unavailable.is_none() && view.value.is_some())
    }

    pub(super) fn border_can_restore(&self) -> bool {
        self.border_supported
            && !self.border_busy()
            && self.border_view.as_ref().is_some_and(|view| view.restore)
    }

    pub(super) fn border_saved_count(&self) -> usize {
        usize::from(self.border_view.as_ref().is_some_and(|view| view.restore))
    }

    pub(super) fn refresh_border(&mut self, window: HWND) -> bool {
        self.start_border(window, border::Job::Read)
    }

    pub(super) fn toggle_border(&mut self, window: HWND) {
        if !self.border_editable() {
            return;
        }
        let Some(current) = self.border_view.as_ref().and_then(|view| view.value) else {
            return;
        };
        let desired = if current.enabled() {
            Value::Off
        } else {
            Value::On
        };
        self.start_border(
            window,
            border::Job::Apply {
                expected: current,
                desired,
                confirmed: false,
            },
        );
    }

    pub(super) fn restore_border(&mut self, window: HWND) -> bool {
        if !self.border_can_restore() {
            return false;
        }
        self.start_border(window, border::Job::Restore { confirmed: None })
    }

    pub(super) fn continue_border_conflict(
        &mut self,
        window: HWND,
        conflict: border::Conflict,
    ) -> bool {
        let job = match conflict {
            border::Conflict::Apply { observed, desired } => border::Job::Apply {
                expected: observed,
                desired,
                confirmed: true,
            },
            border::Conflict::Restore { observed } => border::Job::Restore {
                confirmed: Some(observed),
            },
        };
        self.start_border(window, job)
    }

    fn start_border(&mut self, window: HWND, job: border::Job) -> bool {
        if !self.border_supported || self.border_busy() {
            return false;
        }
        let build = self.build;
        let owner = window as usize;
        match thread::Builder::new().spawn(move || {
            let outcome = border::execute(build, job);
            // SAFETY: The owning desktop window stays live until the worker completes.
            unsafe { PostMessageW(owner as HWND, WINDOW_BORDER_FINISHED, 0, 0) };
            outcome
        }) {
            Ok(handle) => {
                self.border_worker = Some(handle);
                true
            }
            Err(error) => {
                self.message = error.to_string();
                self.failed = true;
                false
            }
        }
    }

    pub(super) fn finish_border(&mut self) -> Option<border::Conflict> {
        let worker = self.border_worker.take()?;
        match worker.join() {
            Ok(outcome) => {
                self.border_view = outcome.view;
                if !outcome.message.is_empty() {
                    self.message = outcome.message;
                    self.failed = outcome.failed;
                }
                outcome.conflict
            }
            Err(_) => {
                self.border_view = None;
                self.message = "Thao tác Viền cửa sổ ứng dụng bị gián đoạn.".into();
                self.failed = true;
                None
            }
        }
    }

    pub(super) fn attach(&mut self, owner: HWND) {
        if self.manager.is_none() {
            self.manager = Some(Manager::new(owner, self.config.clone()));
        }
    }

    pub(super) fn detach(&mut self) {
        // Manager::drop needs both the live owner HWND for hotkeys and the
        // UI thread's RUNTIME for the list of windows to unpin.
        self.manager = None;
    }

    pub(super) fn handle_hotkey(&mut self, hotkey_id: i32) -> bool {
        let Some(manager) = self.manager.as_mut() else {
            return false;
        };
        let Some(note) = manager.handle_hotkey(hotkey_id) else {
            return false;
        };
        self.message = note;
        self.failed = false;
        true
    }

    pub(super) fn stats(&self) -> (usize, usize) {
        self.manager.as_ref().map_or((0, 0), Manager::stats)
    }

    pub(super) fn apply_external_config(&mut self, config: Config) {
        self.persist_and_apply(config.normalized(), None);
    }

    pub(super) fn add_exception(&mut self, raw: &str) -> bool {
        let mut config = self.config.clone();
        match config.add_exception(raw) {
            Ok(added) => {
                self.persist_and_apply(
                    config,
                    Some(format!("Đã thêm \"{added}\" vào danh sách ngoại lệ.")),
                );
                !self.failed
            }
            Err(reason) => {
                self.message = reason.into();
                self.failed = true;
                false
            }
        }
    }

    pub(super) fn remove_exception_at(&mut self, index: usize) {
        let Some(name) = self.config.exceptions.get(index).cloned() else {
            return;
        };
        let mut config = self.config.clone();
        if config.remove_exception(&name) {
            self.persist_and_apply(
                config,
                Some(format!("Đã xóa \"{name}\" khỏi danh sách ngoại lệ.")),
            );
        }
    }

    pub(super) fn pick_exe(&mut self, owner: HWND) {
        if let Some(path) = pick_executable(owner) {
            if let Some(name) = path.file_name().and_then(|s| s.to_str()) {
                self.add_exception(name);
            }
        }
    }

    pub(super) fn manage_all_popup(&mut self, owner: HWND, button: HWND) {
        if self.config.exceptions.is_empty() {
            return;
        }
        // SAFETY: Popup menu and anchor rect belong to this GUI thread.
        let picked = unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                None
            } else {
                for (idx, name) in self.config.exceptions.iter().enumerate() {
                    let label = wide(&format!("Xóa ngoại lệ: {name}"));
                    AppendMenuW(menu, MF_STRING, idx + 1, label.as_ptr());
                }
                let mut rect = RECT::default();
                let cmd = if GetWindowRect(button, &mut rect) != 0 {
                    TrackPopupMenu(
                        menu,
                        TPM_RETURNCMD | TPM_NONOTIFY,
                        rect.left,
                        rect.bottom,
                        0,
                        owner,
                        null_mut(),
                    )
                } else {
                    0
                };
                DestroyMenu(menu);
                (cmd as usize).checked_sub(1)
            }
        };
        if let Some(idx) = picked {
            self.remove_exception_at(idx);
        }
    }

    pub(super) fn command(&mut self, id: usize) {
        let mut config = self.config.clone();
        match id {
            AUTO_CENTER => {
                config.auto_resize_center = !config.auto_resize_center;
            }
            SIZE_PRESET => {
                let index = SIZE_CHOICES
                    .iter()
                    .position(|&(_, percent, _)| percent == config.width_percent);
                let next =
                    SIZE_CHOICES[index.map_or(0, |index| (index + 1) % SIZE_CHOICES.len())].1;
                config.width_percent = next;
                config.height_percent = next;
            }
            GAP_PRESET => {
                config.gap_px = match config.gap_px {
                    0 => 12,
                    12 => 24,
                    _ => 0,
                };
            }
            SET_GAP_0 | SET_GAP_12 | SET_GAP_24 => {
                config.gap_px = match id {
                    SET_GAP_0 => 0,
                    SET_GAP_24 => 24,
                    _ => 12,
                };
            }
            ALWAYS_ON_TOP => {
                config.always_on_top_hotkey = !config.always_on_top_hotkey;
            }
            SMART_MAXIMIZE => {
                config.smart_maximize_hotkey = !config.smart_maximize_hotkey;
            }
            EXC_RESET => {
                config.reset_exceptions();
                self.persist_and_apply(
                    config,
                    Some("Đã khôi phục danh sách ứng dụng ngoại lệ mặc định.".into()),
                );
                return;
            }
            EXC_CHIP_BASE..=EXC_CHIP_LAST => {
                self.remove_exception_at(id - EXC_CHIP_BASE);
                return;
            }
            RESET => {
                config = Config::default();
            }
            _ => {
                let Some(&(_, percent, _)) =
                    SIZE_CHOICES.iter().find(|&&(choice, _, _)| choice == id)
                else {
                    return;
                };
                config.width_percent = percent;
                config.height_percent = percent;
            }
        }
        if self.persist_and_apply(config, None) && id == RESET {
            if let Some(manager) = self.manager.as_mut() {
                manager.unpin_all();
            }
        }
    }

    fn persist_and_apply(&mut self, config: Config, custom_ok: Option<String>) -> bool {
        if let Err(error) = window_manager::save_config(&config) {
            self.message = format!("Không lưu được cấu hình Quản lý cửa sổ: {error}");
            self.failed = true;
            return false;
        }
        self.config = config;
        let warning = self
            .manager
            .as_mut()
            .map(|manager| manager.apply(self.config.clone()))
            .unwrap_or_default();
        self.failed = !warning.is_empty();
        self.message = if self.failed {
            warning
        } else {
            custom_ok.unwrap_or_else(|| "Đã lưu và áp dụng cài đặt Quản lý cửa sổ.".into())
        };
        true
    }
}

pub(super) fn confirm_border_conflict(window: HWND, conflict: border::Conflict) -> bool {
    let (title, body) = match conflict {
        border::Conflict::Apply { .. } => (
            w!("Xác nhận ghi đè Viền cửa sổ ứng dụng"),
            "Viền cửa sổ ứng dụng đã thay đổi bên ngoài kể từ lần đọc trước. Bạn có muốn ghi đè giá trị hiện tại của Windows không?",
        ),
        border::Conflict::Restore { .. } => (
            w!("Xác nhận khôi phục Viền cửa sổ ứng dụng"),
            "Viền cửa sổ ứng dụng đã thay đổi bên ngoài kể từ lần áp dụng trước. Bạn có muốn ghi đè để đưa về mốc gốc không?",
        ),
    };
    confirm_warning(window, title, body)
}

pub(super) fn pick_executable(owner: HWND) -> Option<PathBuf> {
    let mut path = vec![0u16; 32768];
    let filter = w!("Ứng dụng Windows (*.exe)\0*.exe\0Tất cả tệp\0*.*\0");
    let mut options = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: filter,
        nFilterIndex: 1,
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        Flags: OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR,
        ..OPENFILENAMEW::default()
    };
    // SAFETY: Filter and output buffer stay live until the modal dialog returns.
    if unsafe { GetOpenFileNameW(&mut options) } != 0 {
        let end = path.iter().position(|&c| c == 0).unwrap_or(path.len());
        Some(PathBuf::from(OsString::from_wide(&path[..end])))
    } else {
        None
    }
}
