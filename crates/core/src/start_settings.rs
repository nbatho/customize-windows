//! Transaction policy for Start menu Registry settings.
use std::io;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Setting {
    Layout,
    TrackProgs,
    TrackDocs,
    ShowRecentList,
}

impl Setting {
    pub const ALL: [Self; Self::ShowRecentList as usize + 1] = [
        Self::Layout,
        Self::TrackProgs,
        Self::TrackDocs,
        Self::ShowRecentList,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Layout => "Bố cục Start",
            Self::TrackProgs => "Theo dõi ứng dụng đã mở",
            Self::TrackDocs => "Mục mở gần đây",
            Self::ShowRecentList => "Ứng dụng mới thêm",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::Layout => "Chọn mật độ mục ghim và đề xuất trên menu Start.",
            Self::TrackProgs => "Ghi nhận ứng dụng hay dùng để cải thiện Start và tìm kiếm.",
            Self::TrackDocs => "Hiện tệp mở gần đây trong Start, Jump List và File Explorer.",
            Self::ShowRecentList => "Hiện các ứng dụng mới cài đặt trong khu vực đề xuất.",
        }
    }

    pub const fn choices(self) -> &'static [Value] {
        match self {
            Self::Layout => &[Value::Number(0), Value::Number(1), Value::Number(2)],
            Self::TrackProgs | Self::TrackDocs | Self::ShowRecentList => &[Value::Off, Value::On],
        }
    }

    pub fn accepts(self, value: Value) -> bool {
        value == Value::Missing || self.choices().contains(&value)
    }

    pub const fn is_switch(self) -> bool {
        !matches!(self, Self::Layout)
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
    Conflict(Value),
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
    apply_with(backend, records, setting, expected, desired, false)
}

pub fn apply_confirmed(
    backend: &impl Transaction,
    records: &mut Records,
    setting: Setting,
    expected: Value,
    desired: Value,
) -> Result<(), Error> {
    apply_with(backend, records, setting, expected, desired, true)
}

fn apply_with(
    backend: &impl Transaction,
    records: &mut Records,
    setting: Setting,
    expected: Value,
    desired: Value,
    confirmed: bool,
) -> Result<(), Error> {
    if !setting.accepts(desired) {
        return Err(
            io::Error::new(io::ErrorKind::InvalidInput, "Giá trị Start không hợp lệ").into(),
        );
    }
    let current = backend.read(setting)?;
    let prior = records[setting as usize];
    if confirmed {
        if current != expected {
            return Err(Error::Conflict(current));
        }
    } else if (current != expected && current != desired)
        || prior.is_some_and(|record| conflicts(record, current))
    {
        return Err(Error::Conflict(current));
    }
    if current != desired {
        let pending = Record {
            original: prior.map_or(current, |record| record.original),
            previous: current,
            intended: desired,
            pending: true,
        };
        persist(backend, records, setting, Some(pending))?;
        if backend.read(setting)? != current {
            let _ = persist(backend, records, setting, prior);
            return Err(Error::Conflict(backend.read(setting)?));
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
    restore_with(backend, records, setting, None)
}

pub fn restore_confirmed(
    backend: &impl Transaction,
    records: &mut Records,
    setting: Setting,
    expected: Value,
) -> Result<(), Error> {
    restore_with(backend, records, setting, Some(expected))
}

fn restore_with(
    backend: &impl Transaction,
    records: &mut Records,
    setting: Setting,
    confirmed: Option<Value>,
) -> Result<(), Error> {
    let Some(record) = records[setting as usize] else {
        return Ok(());
    };
    let current = backend.read(setting)?;
    if current == record.original {
        return persist(backend, records, setting, None);
    }
    if let Some(expected) = confirmed {
        if current != expected {
            return Err(Error::Conflict(current));
        }
    } else if conflicts(record, current) {
        return Err(Error::Conflict(current));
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
        let _ = persist(backend, records, setting, Some(record));
        return Err(Error::Conflict(backend.read(setting)?));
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
        race_after_save: Cell<Option<Value>>,
    }

    impl Fake {
        fn new(value: Value) -> Self {
            Self {
                value: Cell::new(value),
                saved: Cell::new([None; SETTING_COUNT]),
                ignore_write: Cell::new(false),
                fail_save: Cell::new(false),
                race_after_save: Cell::new(None),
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
            if let Some(raced) = self.race_after_save.take() {
                self.value.set(raced);
            }
            Ok(())
        }
    }

    #[test]
    fn keeps_missing_baseline_across_changes_and_restores_it() {
        let backend = Fake::new(Value::Missing);
        let mut records = [None; SETTING_COUNT];
        apply(
            &backend,
            &mut records,
            Setting::Layout,
            Value::Missing,
            Value::Number(1),
        )
        .unwrap();
        apply(
            &backend,
            &mut records,
            Setting::Layout,
            Value::Number(1),
            Value::Number(2),
        )
        .unwrap();
        assert_eq!(
            records[Setting::Layout as usize].unwrap().original,
            Value::Missing
        );
        restore(&backend, &mut records, Setting::Layout).unwrap();
        assert_eq!(backend.value.get(), Value::Missing);
        assert_eq!(backend.saved.get(), [None; SETTING_COUNT]);
    }

    #[test]
    fn saving_is_required_before_any_write() {
        let backend = Fake::new(Value::On);
        backend.fail_save.set(true);
        let mut records = [None; SETTING_COUNT];
        assert!(matches!(
            apply(
                &backend,
                &mut records,
                Setting::TrackDocs,
                Value::On,
                Value::Off
            ),
            Err(Error::Io(_))
        ));
        assert_eq!(backend.value.get(), Value::On);
        assert_eq!(records, [None; SETTING_COUNT]);
    }

    #[test]
    fn external_change_reports_conflict_and_allows_confirmed_restore() {
        let backend = Fake::new(Value::On);
        let mut records = [None; SETTING_COUNT];
        apply(
            &backend,
            &mut records,
            Setting::TrackProgs,
            Value::On,
            Value::Off,
        )
        .unwrap();
        // Simulated external change in Windows Settings.
        backend.value.set(Value::Missing);
        assert!(matches!(
            restore(&backend, &mut records, Setting::TrackProgs),
            Err(Error::Conflict(Value::Missing))
        ));
        assert_eq!(backend.value.get(), Value::Missing);
        restore_confirmed(&backend, &mut records, Setting::TrackProgs, Value::Missing).unwrap();
        assert_eq!(backend.value.get(), Value::On);
        assert_eq!(records, [None; SETTING_COUNT]);
    }

    #[test]
    fn pre_write_race_rolls_back_phantom_pending_record() {
        let backend = Fake::new(Value::Number(0));
        backend.race_after_save.set(Some(Value::Number(2)));
        let mut records = [None; SETTING_COUNT];
        assert!(matches!(
            apply(
                &backend,
                &mut records,
                Setting::Layout,
                Value::Number(0),
                Value::Number(1),
            ),
            Err(Error::Conflict(Value::Number(2)))
        ));
        assert_eq!(records[Setting::Layout as usize], None);
        assert_eq!(backend.saved.get()[Setting::Layout as usize], None);
    }

    #[test]
    fn readback_mismatch_keeps_pending_record_recoverable() {
        let backend = Fake::new(Value::On);
        backend.ignore_write.set(true);
        let mut records = [None; SETTING_COUNT];
        assert!(matches!(
            apply(
                &backend,
                &mut records,
                Setting::ShowRecentList,
                Value::On,
                Value::Off,
            ),
            Err(Error::Verification)
        ));
        let mut reloaded = backend.saved.get();
        assert!(reloaded[Setting::ShowRecentList as usize].unwrap().pending);
        backend.value.set(Value::Off);
        backend.ignore_write.set(false);
        restore(&backend, &mut reloaded, Setting::ShowRecentList).unwrap();
        assert_eq!(backend.value.get(), Value::On);
        assert_eq!(reloaded, [None; SETTING_COUNT]);
    }
}
