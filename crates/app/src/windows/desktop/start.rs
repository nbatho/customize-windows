use std::ops::{Deref, DerefMut};

use customize_windows_core::start_settings::{SETTING_COUNT, Setting, Value};
use customize_windows_core::taskbar::WindowsBuild;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::w;

use crate::windows::start_settings::{self, Conflict, Job, Row};

use super::START_FINISHED;
use super::registry_panel::{
    OutcomeParts, PanelState, Row as PanelRow, Spec, confirm_warning, pick_option, show_details,
};

pub(super) const LAYOUT: usize = 230;
pub(super) const TRACK_PROGS: usize = 231;
pub(super) const TRACK_DOCS: usize = 232;
pub(super) const SHOW_RECENT: usize = 233;
pub(super) const APPLY: usize = 234;
pub(super) const RESTORE: usize = 235;
pub(super) const DETAILS: usize = 236;
pub(super) const LAYOUT_MORE_PINS: usize = 237;
pub(super) const LAYOUT_DEFAULT: usize = 238;
pub(super) const LAYOUT_MORE_RECS: usize = 239;
pub(super) const COMMANDS: std::ops::RangeInclusive<usize> = LAYOUT..=LAYOUT_MORE_RECS;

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

pub(super) struct StartSpec;

impl Spec<SETTING_COUNT> for StartSpec {
    type Setting = Setting;
    type Value = Value;
    type Row = Row;
    type Job = Job;
    type Conflict = Conflict;

    const ALL: [Setting; SETTING_COUNT] = Setting::ALL;
    const FINISHED_MESSAGE: u32 = START_FINISHED;
    const UNSUPPORTED_MESSAGE: &'static str =
        "Cài đặt Start yêu cầu Windows 11 25H2 hoặc 26H2 x64.";
    const INTERRUPTED_MESSAGE: &'static str =
        "Thao tác cài đặt Start bị gián đoạn. Làm mới để kiểm tra mốc.";

    fn index(setting: Setting) -> usize {
        setting as usize
    }

    fn label(setting: Setting) -> &'static str {
        setting.label()
    }

    fn supported(build: Option<WindowsBuild>) -> bool {
        start_settings::Settings::new(build).supported()
    }

    fn execute(
        build: Option<WindowsBuild>,
        job: Job,
    ) -> OutcomeParts<SETTING_COUNT, Row, Conflict> {
        let outcome = start_settings::execute(build, job);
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

pub(super) struct Panel(PanelState<SETTING_COUNT, StartSpec>);

impl Deref for Panel {
    type Target = PanelState<SETTING_COUNT, StartSpec>;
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
            Some(Value::Off) => false,
            // Windows defaults Start_TrackProgs, Start_TrackDocs, Start_ShowRecentList to enabled when unset.
            Some(Value::Missing) => true,
            Some(Value::Number(n)) => n != 0,
            None => false,
        }
    }

    pub(super) fn command(&mut self, window: HWND, button: HWND, id: usize) {
        match id {
            LAYOUT if self.editable(Setting::Layout) => {
                if let Some(choice) = pick_layout(window, button, self.shown(Setting::Layout)) {
                    self.set_draft(Setting::Layout, choice);
                }
            }
            LAYOUT_MORE_PINS | LAYOUT_DEFAULT | LAYOUT_MORE_RECS
                if self.editable(Setting::Layout) =>
            {
                let choice = match id {
                    LAYOUT_MORE_PINS => Value::Number(1),
                    LAYOUT_MORE_RECS => Value::Number(2),
                    _ => Value::Number(0),
                };
                self.set_draft(Setting::Layout, choice);
            }
            TRACK_PROGS | TRACK_DOCS | SHOW_RECENT => {
                let setting = match id {
                    TRACK_PROGS => Setting::TrackProgs,
                    TRACK_DOCS => Setting::TrackDocs,
                    _ => Setting::ShowRecentList,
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
                show_details(window, w!("Chi tiết cài đặt Start"), &self.details_text());
            }
            _ => {}
        }
    }
}

pub(super) fn confirm_conflict(window: HWND, conflict: &Conflict) -> bool {
    let (title, body) = match conflict {
        Conflict::Apply { setting, .. } => (
            w!("Xác nhận ghi đè cài đặt Start"),
            format!(
                "{} đã thay đổi bên ngoài kể từ lần đọc hoặc áp dụng trước. Bạn có muốn ghi đè giá trị hiện tại của Windows không?",
                setting.label()
            ),
        ),
        Conflict::Restore { setting, .. } => (
            w!("Xác nhận khôi phục cài đặt Start"),
            format!(
                "{} đã thay đổi bên ngoài kể từ lần áp dụng trước. Bạn có muốn ghi đè giá trị hiện tại của Windows để đưa về mốc gốc không?",
                setting.label()
            ),
        ),
    };
    confirm_warning(window, title, &body)
}

fn pick_layout(window: HWND, button: HWND, current: Option<Value>) -> Option<Value> {
    let options = [
        (Value::Number(0), "Mặc định"),
        (Value::Number(1), "Nhiều ghim hơn"),
        (Value::Number(2), "Nhiều đề xuất hơn"),
    ];
    pick_option(
        window,
        button,
        &options,
        current,
        current == Some(Value::Missing),
    )
}
