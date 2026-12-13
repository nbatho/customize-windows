//! Transaction policy for settings edited by the Taskbar page.
use std::io;

use crate::setting_tx::{self, Backend, SettingSpec};
pub use crate::setting_tx::{Record, Value, conflicts};

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Setting {
    AutoHide,
    Transparency,
    Alignment,
    Combine,
    CombineSecondary,
    Search,
    Widgets,
    TaskView,
    ClockSeconds,
    AccentOnTaskbar,
    Animations,
    Badges,
    ShowDesktopButton,
    AeroPeek,
    EndTask,
    MultiMonitorEnabled,
    MultiMonitorMode,
    ThumbnailHoverDelay,
    JumpListMax,
}

impl Setting {
    pub const ALL: [Self; Self::JumpListMax as usize + 1] = [
        Self::AutoHide,
        Self::Transparency,
        Self::Alignment,
        Self::Combine,
        Self::CombineSecondary,
        Self::Search,
        Self::Widgets,
        Self::TaskView,
        Self::ClockSeconds,
        Self::AccentOnTaskbar,
        Self::Animations,
        Self::Badges,
        Self::ShowDesktopButton,
        Self::AeroPeek,
        Self::EndTask,
        Self::MultiMonitorEnabled,
        Self::MultiMonitorMode,
        Self::ThumbnailHoverDelay,
        Self::JumpListMax,
    ];

    pub const fn key_name(self) -> &'static str {
        match self {
            Self::AutoHide => "auto_hide",
            Self::Transparency => "transparency",
            Self::Alignment => "alignment",
            Self::Combine => "combine",
            Self::CombineSecondary => "combine_secondary",
            Self::Search => "search",
            Self::Widgets => "widgets",
            Self::TaskView => "task_view",
            Self::ClockSeconds => "clock_seconds",
            Self::AccentOnTaskbar => "accent_on_taskbar",
            Self::Animations => "animations",
            Self::Badges => "badges",
            Self::ShowDesktopButton => "show_desktop_button",
            Self::AeroPeek => "aero_peek",
            Self::EndTask => "end_task",
            Self::MultiMonitorEnabled => "multi_monitor_enabled",
            Self::MultiMonitorMode => "multi_monitor_mode",
            Self::ThumbnailHoverDelay => "thumbnail_hover_delay",
            Self::JumpListMax => "jump_list_max",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key_name() == key)
    }

    pub const fn choices(self) -> &'static [Value] {
        match self {
            Self::Alignment => &[Value::Number(0), Value::Number(1)],
            Self::Combine | Self::CombineSecondary | Self::MultiMonitorMode => {
                &[Value::Number(0), Value::Number(1), Value::Number(2)]
            }
            Self::Search => &[
                Value::Number(0),
                Value::Number(1),
                Value::Number(2),
                Value::Number(3),
            ],
            Self::ThumbnailHoverDelay => &[
                Value::Number(0),
                Value::Number(100),
                Value::Number(400),
                Value::Number(1000),
            ],
            Self::JumpListMax => &[
                Value::Number(5),
                Value::Number(10),
                Value::Number(15),
                Value::Number(20),
            ],
            _ => &[Value::Off, Value::On],
        }
    }

    pub fn accepts(self, value: Value) -> bool {
        (value == Value::Missing && self != Self::AutoHide) || self.choices().contains(&value)
    }
}

#[derive(Clone, Copy)]
pub enum Preset {
    Compact,
    Work,
}

impl Preset {
    pub const fn changes(self) -> &'static [(Setting, Value)] {
        match self {
            Self::Compact => &[
                (Setting::Combine, Value::Number(0)),
                (Setting::Search, Value::Number(1)),
                (Setting::Widgets, Value::Off),
            ],
            Self::Work => &[
                (Setting::Combine, Value::Number(1)),
                (Setting::TaskView, Value::On),
            ],
        }
    }
}

impl SettingSpec for Setting {
    fn index(self) -> usize {
        self as usize
    }

    fn accepts(self, value: Value) -> bool {
        Setting::accepts(self, value)
    }

    fn invalid_message() -> &'static str {
        "Giá trị Taskbar không hợp lệ"
    }
}

pub const SETTING_COUNT: usize = Setting::ALL.len();
pub type Records = [Option<Record>; SETTING_COUNT];

pub trait Transaction {
    fn read(&self, setting: Setting) -> io::Result<Value>;
    fn write(&self, setting: Setting, value: Value) -> io::Result<()>;
    fn save(&self, records: &Records) -> io::Result<()>;
}

#[derive(Debug)]
pub enum Error {
    Io(io::Error),
    Conflict,
    Verification,
}

impl From<io::Error> for Error {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl From<setting_tx::Error> for Error {
    fn from(error: setting_tx::Error) -> Self {
        match error {
            setting_tx::Error::Io(err) => Self::Io(err),
            setting_tx::Error::Conflict(_) => Self::Conflict,
            setting_tx::Error::Verification => Self::Verification,
        }
    }
}

struct Adapter<'a, T>(&'a T);

impl<T: Transaction> Backend<Setting, SETTING_COUNT> for Adapter<'_, T> {
    fn read(&self, setting: Setting) -> io::Result<Value> {
        self.0.read(setting)
    }

    fn write(&self, setting: Setting, value: Value) -> io::Result<()> {
        self.0.write(setting, value)
    }

    fn save(&self, records: &Records) -> io::Result<()> {
        self.0.save(records)
    }
}

pub fn apply(
    backend: &impl Transaction,
    records: &mut Records,
    setting: Setting,
    expected: Value,
    desired: Value,
) -> Result<(), Error> {
    setting_tx::apply(
        &Adapter(backend),
        records,
        setting,
        expected,
        desired,
        false,
    )
    .map_err(Error::from)
}

pub fn restore(
    backend: &impl Transaction,
    records: &mut Records,
    setting: Setting,
) -> Result<(), Error> {
    setting_tx::restore(&Adapter(backend), records, setting, None).map_err(Error::from)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    struct Fake {
        value: Cell<Value>,
        saved: Cell<Records>,
        ignore_write: Cell<bool>,
        fail_save: Cell<bool>,
        mutate_on_save: Cell<Option<Value>>,
    }

    impl Fake {
        fn new(value: Value) -> Self {
            Self {
                value: Cell::new(value),
                saved: Cell::new([None; SETTING_COUNT]),
                ignore_write: Cell::new(false),
                fail_save: Cell::new(false),
                mutate_on_save: Cell::new(None),
            }
        }
    }

    impl Transaction for Fake {
        fn read(&self, _: Setting) -> io::Result<Value> {
            Ok(self.value.get())
        }

        fn write(&self, setting: Setting, value: Value) -> io::Result<()> {
            assert!(self.saved.get()[setting as usize].unwrap().pending);
            if !self.ignore_write.get() {
                self.value.set(value);
            }
            Ok(())
        }

        fn save(&self, records: &Records) -> io::Result<()> {
            if self.fail_save.get() {
                return Err(io::Error::other("disk unavailable"));
            }
            self.saved.set(*records);
            if let Some(next) = self.mutate_on_save.take() {
                self.value.set(next);
            }
            Ok(())
        }
    }

    #[test]
    fn keeps_missing_baseline_across_changes_and_restores_it() {
        let backend = Fake::new(Value::Missing);
        let mut records = [None; SETTING_COUNT];
        let setting = Setting::Transparency;
        apply(&backend, &mut records, setting, Value::Missing, Value::On).unwrap();
        apply(&backend, &mut records, setting, Value::On, Value::Off).unwrap();
        assert_eq!(records[setting as usize].unwrap().original, Value::Missing);
        restore(&backend, &mut records, setting).unwrap();
        assert_eq!(backend.value.get(), Value::Missing);
        assert_eq!(backend.saved.get(), [None; SETTING_COUNT]);
    }

    #[test]
    fn failed_verification_leaves_a_record_readable_after_restart() {
        let backend = Fake::new(Value::Off);
        let setting = Setting::AutoHide;
        backend.ignore_write.set(true);
        assert!(matches!(
            apply(
                &backend,
                &mut [None; SETTING_COUNT],
                setting,
                Value::Off,
                Value::On
            ),
            Err(Error::Verification)
        ));
        let mut reloaded = backend.saved.get();
        assert!(reloaded[setting as usize].unwrap().pending);
        backend.value.set(Value::On);
        backend.ignore_write.set(false);
        restore(&backend, &mut reloaded, setting).unwrap();
        assert_eq!(backend.value.get(), Value::Off);
        assert_eq!(reloaded, [None; SETTING_COUNT]);
    }

    #[test]
    fn saving_is_required_before_any_write() {
        let backend = Fake::new(Value::Off);
        backend.fail_save.set(true);
        let mut records = [None; SETTING_COUNT];
        assert!(
            apply(
                &backend,
                &mut records,
                Setting::AutoHide,
                Value::Off,
                Value::On
            )
            .is_err()
        );
        assert_eq!(backend.value.get(), Value::Off);
        assert_eq!(records, [None; SETTING_COUNT]);
    }

    #[test]
    fn external_change_is_preserved() {
        let backend = Fake::new(Value::Missing);
        let setting = Setting::Transparency;
        let mut records = [None; SETTING_COUNT];
        apply(&backend, &mut records, setting, Value::Missing, Value::On).unwrap();
        backend.value.set(Value::Off);
        assert!(matches!(
            restore(&backend, &mut records, setting),
            Err(Error::Conflict)
        ));
        assert_eq!(backend.value.get(), Value::Off);
        assert!(records[setting as usize].is_some());
    }

    #[test]
    fn detects_external_edit_before_first_apply() {
        let backend = Fake::new(Value::Off);
        let mut records = [None; SETTING_COUNT];
        let result = apply(
            &backend,
            &mut records,
            Setting::Transparency,
            Value::Missing,
            Value::On,
        );
        assert!(matches!(result, Err(Error::Conflict)));
        assert_eq!(records, [None; SETTING_COUNT]);
        assert_eq!(backend.value.get(), Value::Off);
    }

    #[test]
    fn pre_write_race_rolls_back_pending_record() {
        let backend = Fake::new(Value::Off);
        backend.mutate_on_save.set(Some(Value::On));
        let mut records = [None; SETTING_COUNT];
        let result = apply(
            &backend,
            &mut records,
            Setting::AutoHide,
            Value::Off,
            Value::On,
        );
        assert!(matches!(result, Err(Error::Conflict)));
        assert_eq!(records, [None; SETTING_COUNT]);
        assert_eq!(backend.saved.get(), [None; SETTING_COUNT]);
    }

    #[test]
    fn restore_clears_record_when_windows_already_returned_to_original() {
        let backend = Fake::new(Value::Off);
        let setting = Setting::AutoHide;
        let mut records = [None; SETTING_COUNT];
        apply(&backend, &mut records, setting, Value::Off, Value::On).unwrap();
        backend.value.set(Value::Off);
        restore(&backend, &mut records, setting).unwrap();
        assert_eq!(records, [None; SETTING_COUNT]);
        assert_eq!(backend.saved.get(), [None; SETTING_COUNT]);
    }
}
