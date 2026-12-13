use std::ops::{Deref, DerefMut};

use customize_windows_core::explorer_settings::{SETTING_COUNT, Setting, Value};
use customize_windows_core::taskbar::WindowsBuild;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::w;

use crate::windows::explorer_settings::{self, Conflict, Job, Row};

use super::EXPLORER_FINISHED;
use super::registry_panel::{
    OutcomeParts, PanelState, Row as PanelRow, Spec, confirm_warning, pick_option, show_details,
};

pub(super) const SHOW_HIDDEN: usize = 260;
pub(super) const SHOW_EXTENSIONS: usize = 261;
pub(super) const COMPACT_VIEW: usize = 262;
pub(super) const LAUNCH_TO: usize = 263;
pub(super) const HIDE_DESKTOP_ICONS: usize = 264;
pub(super) const APPLY: usize = 265;
pub(super) const RESTORE: usize = 266;
pub(super) const DETAILS: usize = 267;
pub(super) const LAUNCH_HOME: usize = 268;
pub(super) const LAUNCH_THIS_PC: usize = 269;
pub(super) const COMMANDS: std::ops::RangeInclusive<usize> = SHOW_HIDDEN..=LAUNCH_THIS_PC;

impl PanelRow<Value> for Row {
    fn value(&self) -> Option<Value> {
        self.value
    }
    fn unavailable(&self) -> Option<&str> {
        self.unavailable.as_deref()
    }
    fn restore(&self) -> bool {
        self.restore
    }
    fn conflict(&self) -> bool {
        self.conflict
    }
    fn pending(&self) -> bool {
        self.pending
    }
}

pub(super) struct ExplorerSpec;

impl Spec<SETTING_COUNT> for ExplorerSpec {
    type Setting = Setting;
    type Value = Value;
    type Row = Row;
    type Job = Job;
    type Conflict = Conflict;

    const ALL: [Setting; SETTING_COUNT] = Setting::ALL;
    const FINISHED_MESSAGE: u32 = EXPLORER_FINISHED;
    const UNSUPPORTED_MESSAGE: &'static str =
        "Cài đặt File Explorer yêu cầu Windows 11 25H2 hoặc 26H2 x64.";
    const INTERRUPTED_MESSAGE: &'static str =
        "Thao tác cài đặt File Explorer bị gián đoạn. Làm mới để kiểm tra mốc.";

    fn index(setting: Setting) -> usize {
        setting as usize
    }

    fn label(setting: Setting) -> &'static str {
        setting.label()
    }

    fn supported(build: Option<WindowsBuild>) -> bool {
        explorer_settings::Settings::new(build).supported()
    }

    fn execute(
        build: Option<WindowsBuild>,
        job: Job,
    ) -> OutcomeParts<SETTING_COUNT, Row, Conflict> {
        let outcome = explorer_settings::execute(build, job);
        OutcomeParts {
            rows: outcome.view.map(|view| view.rows),
            message: outcome.message,
            failed: outcome.failed,
            conflict: outcome.conflict,
        }
    }

    fn read_job() -> Job {
        Job::Read
    }

    fn apply_job(changes: Vec<(Setting, Value, Value)>) -> Job {
        Job::Apply(changes)
    }

    fn restore_job() -> Job {
        Job::Restore
    }

    fn conflict_job(conflict: Conflict) -> Job {
        match conflict {
            Conflict::Apply { changes, .. } => Job::ApplyConfirmed(changes),
            Conflict::Restore { setting, observed } => Job::RestoreConfirmed(setting, observed),
        }
    }
}

pub(super) struct Panel(PanelState<SETTING_COUNT, ExplorerSpec>);

impl Deref for Panel {
    type Target = PanelState<SETTING_COUNT, ExplorerSpec>;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for Panel {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl Panel {
    pub(super) fn new(build: Option<WindowsBuild>) -> Self {
        Self(PanelState::new(build))
    }

    pub(super) fn switch_on(&self, setting: Setting) -> bool {
        match self.shown(setting) {
            Some(Value::On) => true,
            Some(Value::Off) | Some(Value::Missing) | None => false,
            Some(Value::Number(n)) => n != 0,
        }
    }

    pub(super) fn command(&mut self, window: HWND, button: HWND, id: usize) {
        match id {
            LAUNCH_TO if self.editable(Setting::LaunchTo) => {
                if let Some(choice) = pick_launch_to(window, button, self.shown(Setting::LaunchTo))
                {
                    self.set_draft(Setting::LaunchTo, choice);
                }
            }
            LAUNCH_HOME | LAUNCH_THIS_PC if self.editable(Setting::LaunchTo) => {
                let choice = if id == LAUNCH_THIS_PC {
                    Value::Number(1)
                } else {
                    Value::Number(2)
                };
                self.set_draft(Setting::LaunchTo, choice);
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
                self.set_draft(setting, next);
            }
            APPLY => {
                self.apply_pending(window);
            }
            RESTORE => {
                self.restore_saved(window);
            }
            DETAILS => {
                show_details(
                    window,
                    w!("Chi tiết cài đặt File Explorer"),
                    &self.details_text(),
                );
            }
            _ => {}
        }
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
    confirm_warning(window, title, &body)
}

fn pick_launch_to(window: HWND, button: HWND, current: Option<Value>) -> Option<Value> {
    let options = [
        (Value::Number(2), "Trang chủ (Home)"),
        (Value::Number(1), "This PC"),
    ];
    pick_option(
        window,
        button,
        &options,
        current,
        current == Some(Value::Missing),
    )
}
