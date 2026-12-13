//! Transaction policy for settings edited by the Taskbar page.
use std::io;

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
}

impl Setting {
    pub const ALL: [Self; Self::ClockSeconds as usize + 1] = [
        Self::AutoHide,
        Self::Transparency,
        Self::Alignment,
        Self::Combine,
        Self::CombineSecondary,
        Self::Search,
        Self::Widgets,
        Self::TaskView,
        Self::ClockSeconds,
    ];

    pub const fn choices(self) -> &'static [Value] {
        match self {
            Self::Alignment => &[Value::Number(0), Value::Number(1)],
            Self::Combine | Self::CombineSecondary => {
                &[Value::Number(0), Value::Number(1), Value::Number(2)]
            }
            Self::Search => &[
                Value::Number(0),
                Value::Number(1),
                Value::Number(2),
                Value::Number(3),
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

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Value {
    Off,
    On,
    Missing,
    Number(u32),
}

impl Value {
    pub fn enabled(self) -> bool {
        self == Self::On
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Record {
    pub original: Value,
    pub previous: Value,
    pub intended: Value,
    pub pending: bool,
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

fn persist(
    backend: &impl Transaction,
    records: &mut Records,
    setting: Setting,
    record: Option<Record>,
) -> Result<(), Error> {
    let mut updated = *records;
    updated[setting as usize] = record;
    backend.save(&updated)?;
    *records = updated;
    Ok(())
}

pub fn conflicts(record: Record, current: Value) -> bool {
    current != record.intended && (!record.pending || current != record.previous)
}

pub fn apply(
    backend: &impl Transaction,
    records: &mut Records,
    setting: Setting,
    expected: Value,
    desired: Value,
) -> Result<(), Error> {
    if !setting.accepts(desired) {
        return Err(
            io::Error::new(io::ErrorKind::InvalidInput, "Giá trị Taskbar không hợp lệ").into(),
        );
    }
    let current = backend.read(setting)?;
    let record = records[setting as usize];
    if (current != expected && current != desired)
        || record.is_some_and(|record| conflicts(record, current))
    {
        return Err(Error::Conflict);
    }
    if current != desired {
        let pending = Record {
            original: record.map_or(current, |record| record.original),
            previous: current,
            intended: desired,
            pending: true,
        };
        persist(backend, records, setting, Some(pending))?;
        if backend.read(setting)? != current {
            return Err(Error::Conflict);
        }
        backend.write(setting, desired)?;
        if backend.read(setting)? != desired {
            return Err(Error::Verification);
        }
    }
    if let Some(mut record) = records[setting as usize] {
        record.pending = false;
        record.previous = desired;
        record.intended = desired;
        if desired == record.original {
            persist(backend, records, setting, None)?;
        } else {
            persist(backend, records, setting, Some(record))?;
        }
    }
    Ok(())
}

pub fn restore(
    backend: &impl Transaction,
    records: &mut Records,
    setting: Setting,
) -> Result<(), Error> {
    let Some(record) = records[setting as usize] else {
        return Ok(());
    };
    let current = backend.read(setting)?;
    if current == record.original {
        return persist(backend, records, setting, None);
    }
    if conflicts(record, current) {
        return Err(Error::Conflict);
    }
    persist(
        backend,
        records,
        setting,
        Some(Record {
            original: record.original,
            previous: current,
            intended: record.original,
            pending: true,
        }),
    )?;
    if backend.read(setting)? != current {
        return Err(Error::Conflict);
    }
    backend.write(setting, record.original)?;
    if backend.read(setting)? != record.original {
        return Err(Error::Verification);
    }
    persist(backend, records, setting, None)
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
    }

    impl Fake {
        fn new(value: Value) -> Self {
            Self {
                value: Cell::new(value),
                saved: Cell::new([None; SETTING_COUNT]),
                ignore_write: Cell::new(false),
                fail_save: Cell::new(false),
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
}
