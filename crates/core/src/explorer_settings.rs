//! Transaction policy for safe HKCU File Explorer and Desktop Icon settings.
use std::io;

use crate::setting_tx::{self, Backend, SettingSpec};
pub use crate::setting_tx::{Error, Record, Value, conflicts};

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

    pub const fn key_name(self) -> &'static str {
        match self {
            Self::ShowHidden => "show_hidden",
            Self::ShowExtensions => "show_extensions",
            Self::CompactView => "compact_view",
            Self::LaunchTo => "launch_to",
            Self::HideDesktopIcons => "hide_desktop_icons",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key_name() == key)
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
        "Giá trị File Explorer không hợp lệ"
    }
}

pub const SETTING_COUNT: usize = Setting::ALL.len();
pub type Records = [Option<Record>; SETTING_COUNT];

pub trait Transaction {
    fn read(&self, setting: Setting) -> io::Result<Value>;
    fn write(&self, setting: Setting, value: Value) -> io::Result<()>;
    fn save(&self, records: &Records) -> io::Result<()>;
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
}

pub fn apply_confirmed(
    backend: &impl Transaction,
    records: &mut Records,
    setting: Setting,
    expected: Value,
    desired: Value,
) -> Result<(), Error> {
    setting_tx::apply(&Adapter(backend), records, setting, expected, desired, true)
}

pub fn restore(
    backend: &impl Transaction,
    records: &mut Records,
    setting: Setting,
) -> Result<(), Error> {
    setting_tx::restore(&Adapter(backend), records, setting, None)
}

pub fn restore_confirmed(
    backend: &impl Transaction,
    records: &mut Records,
    setting: Setting,
    expected: Value,
) -> Result<(), Error> {
    setting_tx::restore(&Adapter(backend), records, setting, Some(expected))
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
    fn restore_cleans_record_when_already_back_to_original_and_detects_other_external_change() {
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

        // Already back to original: restore cleans checkpoint without false conflict (matches Start).
        backend.values.borrow_mut()[Setting::LaunchTo as usize] = Value::Number(2);
        restore(&backend, &mut records, Setting::LaunchTo).unwrap();
        assert!(records[Setting::LaunchTo as usize].is_none());

        // Changed to a third unrelated value: detects conflict and allows confirmed restore.
        apply(
            &backend,
            &mut records,
            Setting::LaunchTo,
            Value::Number(2),
            Value::Number(1),
        )
        .unwrap();
        backend.values.borrow_mut()[Setting::LaunchTo as usize] = Value::Number(9);
        assert!(matches!(
            restore(&backend, &mut records, Setting::LaunchTo),
            Err(Error::Conflict(Value::Number(9)))
        ));
        restore_confirmed(&backend, &mut records, Setting::LaunchTo, Value::Number(9)).unwrap();
        assert_eq!(backend.read(Setting::LaunchTo).unwrap(), Value::Number(2));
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
