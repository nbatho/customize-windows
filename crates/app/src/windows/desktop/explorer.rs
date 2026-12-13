use std::ptr::null_mut;
use std::thread::{self, JoinHandle};

use customize_windows_core::explorer_settings::{SETTING_COUNT, Setting, Value};
use customize_windows_core::taskbar::WindowsBuild;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetWindowRect, IDYES, MB_DEFBUTTON2,
    MB_ICONINFORMATION, MB_ICONWARNING, MB_OK, MB_YESNO, MF_CHECKED, MF_STRING, MessageBoxW,
    PostMessageW, TPM_NONOTIFY, TPM_RETURNCMD, TrackPopupMenu,
};
use windows_sys::w;

use crate::windows::explorer_settings::{self, Conflict, Job, Outcome, Row, View};

use super::{EXPLORER_FINISHED, wide};

pub(super) const SHOW_HIDDEN: usize = 260;
pub(super) const SHOW_EXTENSIONS: usize = 261;
pub(super) const COMPACT_VIEW: usize = 262;
pub(super) const LAUNCH_TO: usize = 263;
pub(super) const HIDE_DESKTOP_ICONS: usize = 264;
pub(super) const APPLY: usize = 265;
pub(super) const RESTORE: usize = 266;
pub(super) const DETAILS: usize = 267;
pub(super) const COMMANDS: std::ops::RangeInclusive<usize> = SHOW_HIDDEN..=DETAILS;

pub(super) struct Panel {
    build: Option<WindowsBuild>,
    pub supported: bool,
    pub view: Option<View>,
    pub draft: [Option<Value>; SETTING_COUNT],
    pub message: String,
    pub failed: bool,
    operation: Option<(bool, JoinHandle<Outcome>)>,
}

impl Panel {
    pub(super) fn new(build: Option<WindowsBuild>) -> Self {
        let supported = explorer_settings::Settings::new(build).supported();
        Self {
            build,
            supported,
            view: None,
            draft: [None; SETTING_COUNT],
            message: if supported {
                String::new()
            } else {
                "Cài đặt File Explorer yêu cầu Windows 11 25H2 hoặc 26H2 x64.".into()
            },
            failed: false,
            operation: None,
        }
    }

    pub(super) fn busy(&self) -> bool {
        self.operation.is_some()
    }

    pub(super) fn row(&self, setting: Setting) -> Option<&Row> {
        self.view.as_ref().map(|view| &view.rows[setting as usize])
    }

    pub(super) fn current(&self, setting: Setting) -> Option<Value> {
        self.row(setting)?.value
    }

    pub(super) fn shown(&self, setting: Setting) -> Option<Value> {
        self.draft[setting as usize].or_else(|| self.current(setting))
    }

    pub(super) fn editable(&self, setting: Setting) -> bool {
        self.supported
            && !self.busy()
            && self
                .row(setting)
                .is_some_and(|row| row.unavailable.is_none() && row.value.is_some())
    }

    pub(super) fn switch_on(&self, setting: Setting) -> bool {
        match self.shown(setting) {
            Some(Value::On) => true,
            Some(Value::Off) | Some(Value::Missing) | None => false,
            Some(Value::Number(n)) => n != 0,
        }
    }

    pub(super) fn can_apply(&self) -> bool {
        !self.busy() && !self.pending_changes().is_empty()
    }

    pub(super) fn can_restore(&self) -> bool {
        self.supported
            && !self.busy()
            && self
                .view
                .as_ref()
                .is_some_and(|view| view.rows.iter().any(|row| row.restore))
    }

    pub(super) fn pending_changes(&self) -> Vec<(Setting, Value, Value)> {
        Setting::ALL
            .into_iter()
            .filter_map(|setting| {
                let desired = self.draft[setting as usize]?;
                let current = self.current(setting)?;
                (desired != current).then_some((setting, current, desired))
            })
            .collect()
    }

    pub(super) fn saved_count(&self) -> usize {
        self.view
            .as_ref()
            .map_or(0, |view| view.rows.iter().filter(|row| row.restore).count())
    }

    pub(super) fn details_text(&self) -> String {
        let mut lines = Vec::new();
        if !self.message.is_empty() {
            lines.push(self.message.clone());
        }
        if let Some(view) = &self.view {
            for setting in Setting::ALL {
                let row = &view.rows[setting as usize];
                if let Some(reason) = &row.unavailable {
                    lines.push(format!("{}: {reason}", setting.label()));
                } else if row.conflict {
                    lines.push(format!(
                        "{}: Đã thay đổi bên ngoài. Mốc vẫn được giữ.",
                        setting.label()
                    ));
                } else if row.pending {
                    lines.push(format!(
                        "{}: Lần ghi trước chưa hoàn tất. Có thể thử khôi phục.",
                        setting.label()
                    ));
                }
            }
        }
        lines.join("\n")
    }

    pub(super) fn has_details(&self) -> bool {
        !self.details_text().is_empty()
    }

    pub(super) fn refresh(&mut self, window: HWND) -> bool {
        self.start(window, Job::Read, false)
    }

    fn start(&mut self, window: HWND, job: Job, clear_draft_on_ok: bool) -> bool {
        if !self.supported || self.busy() {
            return false;
        }
        let build = self.build;
        let owner = window as usize;
        match thread::Builder::new().spawn(move || {
            let result = explorer_settings::execute(build, job);
            // SAFETY: The owning desktop window stays live until the worker completes.
            unsafe { PostMessageW(owner as HWND, EXPLORER_FINISHED, 0, 0) };
            result
        }) {
            Ok(worker) => self.operation = Some((clear_draft_on_ok, worker)),
            Err(error) => {
                self.message = error.to_string();
                self.failed = true;
            }
        }
        true
    }

    pub(super) fn finish(&mut self) -> Option<Conflict> {
        let (clear_draft, worker) = self.operation.take()?;
        match worker.join() {
            Ok(result) => {
                self.view = result.view;
                if !result.message.is_empty() {
                    self.message = result.message;
                    self.failed = result.failed;
                } else if clear_draft {
                    self.message.clear();
                    self.failed = false;
                }
                if clear_draft && !result.failed {
                    self.draft = [None; SETTING_COUNT];
                }
                result.conflict
            }
            Err(_) => {
                self.view = None;
                self.message =
                    "Thao tác cài đặt File Explorer bị gián đoạn. Làm mới để kiểm tra mốc.".into();
                self.failed = true;
                None
            }
        }
    }

    pub(super) fn continue_conflict(&mut self, window: HWND, conflict: Conflict) -> bool {
        let job = match conflict {
            Conflict::Apply { changes, .. } => Job::ApplyConfirmed(changes),
            Conflict::Restore { setting, observed } => Job::RestoreConfirmed(setting, observed),
        };
        self.start(window, job, true)
    }

    pub(super) fn command(&mut self, window: HWND, button: HWND, id: usize) {
        match id {
            LAUNCH_TO if self.editable(Setting::LaunchTo) => {
                if let Some(choice) = pick_launch_to(window, button, self.shown(Setting::LaunchTo))
                {
                    let current = self.current(Setting::LaunchTo);
                    self.draft[Setting::LaunchTo as usize] =
                        (Some(choice) != current).then_some(choice);
                    if self.failed {
                        self.message.clear();
                        self.failed = false;
                    }
                }
            }
            SHOW_HIDDEN | SHOW_EXTENSIONS | COMPACT_VIEW | HIDE_DESKTOP_ICONS => {
                let setting = match id {
                    SHOW_HIDDEN => Setting::ShowHidden,
                    SHOW_EXTENSIONS => Setting::ShowExtensions,
                    COMPACT_VIEW => Setting::CompactView,
                    _ => Setting::HideDesktopIcons,
                };
                if !self.editable(setting) {
                    return;
                }
                let next = if self.switch_on(setting) {
                    Value::Off
                } else {
                    Value::On
                };
                let current = self.current(setting);
                self.draft[setting as usize] = (Some(next) != current).then_some(next);
                if self.failed {
                    self.message.clear();
                    self.failed = false;
                }
            }
            APPLY => {
                let changes = self.pending_changes();
                if !changes.is_empty() {
                    self.start(window, Job::Apply(changes), true);
                }
            }
            RESTORE => {
                if self.can_restore() {
                    self.start(window, Job::Restore, true);
                }
            }
            DETAILS => {
                let text = wide(&self.details_text());
                // SAFETY: The window and UTF-16 buffers stay live until MessageBoxW returns.
                unsafe {
                    MessageBoxW(
                        window,
                        text.as_ptr(),
                        w!("Chi tiết cài đặt File Explorer"),
                        MB_OK | MB_ICONINFORMATION,
                    )
                };
            }
            _ => {}
        }
    }
}

pub(super) fn launch_to_label(value: Option<Value>) -> &'static str {
    match value {
        Some(Value::Number(1)) => "This PC",
        Some(Value::Number(2)) => "Trang chủ (Home)",
        Some(Value::Missing) => "Mặc định Windows",
        Some(Value::Number(_)) => "Giá trị tùy chỉnh",
        _ => "Không khả dụng",
    }
}

pub(super) fn confirm_conflict(window: HWND, conflict: &Conflict) -> bool {
    let (title, body) = match conflict {
        Conflict::Apply { setting, .. } => (
            w!("Xác nhận ghi đè cài đặt File Explorer"),
            format!(
                "{} đã thay đổi bên ngoài kể từ lần đọc hoặc áp dụng trước. Bạn có muốn ghi đè giá trị hiện tại của Windows không?",
                setting.label()
            ),
        ),
        Conflict::Restore { setting, .. } => (
            w!("Xác nhận khôi phục cài đặt File Explorer"),
            format!(
                "{} đã thay đổi bên ngoài kể từ lần áp dụng trước. Bạn có muốn ghi đè giá trị hiện tại của Windows để đưa về mốc gốc không?",
                setting.label()
            ),
        ),
    };
    let text = wide(&body);
    // SAFETY: UTF-16 text and static title stay live until MessageBoxW returns.
    unsafe {
        MessageBoxW(
            window,
            text.as_ptr(),
            title,
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
        ) == IDYES
    }
}

fn pick_launch_to(window: HWND, button: HWND, current: Option<Value>) -> Option<Value> {
    let options = [
        (Value::Number(2), "Trang chủ (Home)"),
        (Value::Number(1), "This PC"),
    ];
    // SAFETY: Temporary popup menu resources are created and destroyed on this UI thread.
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        for (index, &(value, label)) in options.iter().enumerate() {
            let mut flags = MF_STRING;
            if current == Some(value) || (current == Some(Value::Missing) && index == 0) {
                flags |= MF_CHECKED;
            }
            let text = wide(label);
            AppendMenuW(menu, flags, index + 1, text.as_ptr());
        }
        let mut anchor = RECT::default();
        let chosen = if GetWindowRect(button, &mut anchor) != 0 {
            TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY,
                anchor.left,
                anchor.bottom,
                0,
                window,
                null_mut(),
            )
        } else {
            0
        };
        DestroyMenu(menu);
        (chosen as usize)
            .checked_sub(1)
            .and_then(|index| options.get(index).map(|&(value, _)| value))
    }
}
