//! Transaction policy for safe HKCU File Explorer and Desktop Icon settings.
use std::io;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Setting {
    ShowHidden,
    ShowExtensions,
    CompactView,
    LaunchTo,
    HideDesktopIcons,
}

impl Setting {
    pub const ALL: [Self; Self::HideDesktopIcons as usize + 1] = [
        Self::ShowHidden,
        Self::ShowExtensions,
        Self::CompactView,
        Self::LaunchTo,
        Self::HideDesktopIcons,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            Self::ShowHidden => "Hiện tệp và thư mục ẩn",
            Self::ShowExtensions => "Hiện phần mở rộng tên tệp",
            Self::CompactView => "Chế độ thu gọn (Compact View)",
            Self::LaunchTo => "Trang mở mặc định",
            Self::HideDesktopIcons => "Ẩn biểu tượng trên Desktop",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::ShowHidden => "Hiển thị các tệp và thư mục ẩn trong File Explorer.",
            Self::ShowExtensions => "Hiển thị đuôi tệp (.exe, .rs, .theme) để tránh nhầm lẫn.",
            Self::CompactView => "Giảm khoảng cách dòng trong danh sách tệp của File Explorer.",
            Self::LaunchTo => "Chọn mở This PC hoặc Trang chủ (Home) khi mở File Explorer.",
            Self::HideDesktopIcons => {
                "Ẩn tạm toàn bộ biểu tượng trên màn hình Desktop mà không xóa tệp."
            }
        }
    }

    pub const fn choices(self) -> &'static [Value] {
        match self {
            Self::LaunchTo => &[Value::Number(1), Value::Number(2)],
            Self::ShowHidden
            | Self::ShowExtensions
            | Self::CompactView
            | Self::HideDesktopIcons => &[Value::Off, Value::On],
        }
    }

    pub fn accepts(self, value: Value) -> bool {
        value == Value::Missing || self.choices().contains(&value)
    }

    pub const fn is_switch(self) -> bool {
        !matches!(self, Self::LaunchTo)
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
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "Giá trị File Explorer không hợp lệ",
        )
        .into());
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
    expected: Option<Value>,
) -> Result<(), Error> {
    let Some(record) = records[setting as usize] else {
        return Ok(());
    };
    let current = backend.read(setting)?;
    match expected {
        Some(value) if current != value => return Err(Error::Conflict(current)),
        None if conflicts(record, current) => return Err(Error::Conflict(current)),
        _ => {}
    }
    if current != record.original {
        let pending = Record {
            original: record.original,
            previous: current,
            intended: record.original,
            pending: true,
        };
        persist(backend, records, setting, Some(pending))?;
        if backend.read(setting)? != current {
            let _ = persist(backend, records, setting, Some(record));
            return Err(Error::Conflict(backend.read(setting)?));
        }
        backend.write(setting, record.original)?;
        if backend.read(setting)? != record.original {
            return Err(Error::Verification);
        }
    }
    persist(backend, records, setting, None)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use super::*;

    struct Memory {
        values: RefCell<[Value; SETTING_COUNT]>,
        saved: RefCell<Records>,
        ignore_write: bool,
    }

    impl Memory {
        fn new(initial: [Value; SETTING_COUNT]) -> Self {
            Self {
                values: RefCell::new(initial),
                saved: RefCell::new([None; SETTING_COUNT]),
                ignore_write: false,
            }
        }
    }

    impl Transaction for Memory {
        fn read(&self, setting: Setting) -> io::Result<Value> {
            Ok(self.values.borrow()[setting as usize])
        }

        fn write(&self, setting: Setting, value: Value) -> io::Result<()> {
            if !self.ignore_write {
                self.values.borrow_mut()[setting as usize] = value;
            }
            Ok(())
        }

        fn save(&self, records: &Records) -> io::Result<()> {
            *self.saved.borrow_mut() = *records;
            Ok(())
        }
    }

    #[test]
    fn apply_and_restore_preserves_missing_original() {
        let backend = Memory::new([Value::Missing; SETTING_COUNT]);
        let mut records = [None; SETTING_COUNT];

        apply(
            &backend,
            &mut records,
            Setting::ShowExtensions,
            Value::Missing,
            Value::On,
        )
        .unwrap();
        assert_eq!(backend.read(Setting::ShowExtensions).unwrap(), Value::On);
        assert_eq!(
            records[Setting::ShowExtensions as usize].unwrap().original,
            Value::Missing
        );

        restore(&backend, &mut records, Setting::ShowExtensions).unwrap();
        assert_eq!(
            backend.read(Setting::ShowExtensions).unwrap(),
            Value::Missing
        );
        assert!(records[Setting::ShowExtensions as usize].is_none());
    }

    #[test]
    fn detects_external_change_and_allows_confirmed_restore() {
        let backend = Memory::new([
            Value::Off,
            Value::Off,
            Value::Off,
            Value::Number(2),
            Value::Off,
        ]);
        let mut records = [None; SETTING_COUNT];

        apply(
            &backend,
            &mut records,
            Setting::LaunchTo,
            Value::Number(2),
            Value::Number(1),
        )
        .unwrap();

        // Simulate external Windows Explorer change.
        backend.values.borrow_mut()[Setting::LaunchTo as usize] = Value::Number(2);

        assert!(matches!(
            restore(&backend, &mut records, Setting::LaunchTo),
            Err(Error::Conflict(Value::Number(2)))
        ));
        restore_confirmed(&backend, &mut records, Setting::LaunchTo, Value::Number(2)).unwrap();
        assert!(records[Setting::LaunchTo as usize].is_none());
    }

    #[test]
    fn verification_failure_keeps_pending_record() {
        let mut backend = Memory::new([Value::Off; SETTING_COUNT]);
        backend.ignore_write = true;
        let mut records = [None; SETTING_COUNT];

        assert!(matches!(
            apply(
                &backend,
                &mut records,
                Setting::CompactView,
                Value::Off,
                Value::On
            ),
            Err(Error::Verification)
        ));
        assert!(records[Setting::CompactView as usize].unwrap().pending);
    }
}
