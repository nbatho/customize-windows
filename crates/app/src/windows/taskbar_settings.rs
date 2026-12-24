//! Win32 Taskbar settings and the per-user restore journal.
use std::fs::{self, File};
use std::io;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

use customize_windows_core::taskbar::WindowsBuild;
use customize_windows_core::taskbar_settings::{
    self as transaction, Error, Record, Records, SETTING_COUNT, Setting, Transaction, Value,
};
use windows_sys::Win32::Foundation::{ERROR_INSUFFICIENT_BUFFER, HWND};
use windows_sys::Win32::Storage::Packaging::Appx::GetPackagesByPackageFamily;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE};
use windows_sys::Win32::UI::Shell::{ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage};
use windows_sys::w;

use super::journal::{directory, open_lock};
use super::registry::{read_dword, registry_result, write_or_delete_dword};
use super::reveal;
use super::shell::notify_shell;

const PERSONALIZE: *const u16 =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
const ADVANCED: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced");
const DEVELOPER_SETTINGS: *const u16 = w!(
    "Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced\\TaskbarDeveloperSettings"
);
const SEARCH: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Search");
const WIDGETS_POLICY: *const u16 = w!("SOFTWARE\\Policies\\Microsoft\\Dsh");
const EXPLORER_POLICY: *const u16 = w!("SOFTWARE\\Policies\\Microsoft\\Windows\\Explorer");
const SEARCH_POLICY: *const u16 = w!("SOFTWARE\\Policies\\Microsoft\\Windows\\Windows Search");
// Keep the journal path stable so a single atomic replacement upgrades CWT1.
const FILE: &str = "taskbar-restore-v1.bin";
const TEMPORARY_FILE: &str = "taskbar-adaptive-v1.bin";

fn registry_location(setting: Setting) -> Option<(*const u16, *const u16)> {
    Some(match setting {
        Setting::AutoHide => return None,
        Setting::Transparency => (PERSONALIZE, w!("EnableTransparency")),
        Setting::Alignment => (ADVANCED, w!("TaskbarAl")),
        Setting::Combine => (ADVANCED, w!("TaskbarGlomLevel")),
        Setting::CombineSecondary => (ADVANCED, w!("MMTaskbarGlomLevel")),
        Setting::Search => (SEARCH, w!("SearchboxTaskbarMode")),
        Setting::Widgets => (ADVANCED, w!("TaskbarDa")),
        Setting::TaskView => (ADVANCED, w!("ShowTaskViewButton")),
        Setting::ClockSeconds => (ADVANCED, w!("ShowSecondsInSystemClock")),
        Setting::AccentOnTaskbar => (PERSONALIZE, w!("ColorPrevalence")),
        Setting::Animations => (ADVANCED, w!("TaskbarAnimations")),
        Setting::Badges => (ADVANCED, w!("TaskbarBadges")),
        Setting::ShowDesktopButton => (ADVANCED, w!("TaskbarSd")),
        Setting::AeroPeek => (ADVANCED, w!("DisablePreviewDesktop")),
        Setting::EndTask => (DEVELOPER_SETTINGS, w!("TaskbarEndTask")),
        Setting::MultiMonitorEnabled => (ADVANCED, w!("MMTaskbarEnabled")),
        Setting::MultiMonitorMode => (ADVANCED, w!("MMTaskbarMode")),
        Setting::ThumbnailHoverDelay => (ADVANCED, w!("ExtendedUIHoverTime")),
        Setting::JumpListMax => (ADVANCED, w!("JumpListItems_Maximum")),
    })
}

#[derive(Clone, Copy)]
pub(super) struct Settings {
    build: Option<WindowsBuild>,
}

impl Settings {
    pub(super) fn new(build: Option<WindowsBuild>) -> Self {
        Self { build }
    }

    fn check(self, setting: Setting) -> io::Result<()> {
        if !self.build.is_some_and(WindowsBuild::is_lab_target) {
            return Err(unavailable("Bản dựng Windows chưa hỗ trợ"));
        }
        if matches!(setting, Setting::AutoHide | Setting::Transparency) {
            return Ok(());
        }
        appbar()?;
        match setting {
            Setting::Widgets => {
                if read_dword(
                    HKEY_LOCAL_MACHINE,
                    WIDGETS_POLICY,
                    w!("AllowNewsAndInterests"),
                )? == Some(0)
                    || read_dword(
                        HKEY_LOCAL_MACHINE,
                        WIDGETS_POLICY,
                        w!("DisableWidgetsBoard"),
                    )? == Some(1)
                {
                    return Err(unavailable("Chính sách Windows đã tắt Widgets"));
                }
                check_widgets_package()?;
            }
            Setting::TaskView => {
                for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
                    if read_dword(root, EXPLORER_POLICY, w!("HideTaskViewButton"))? == Some(1) {
                        return Err(unavailable("Chính sách Windows đã ẩn nút Task View"));
                    }
                }
            }
            Setting::Search
                if read_dword(HKEY_LOCAL_MACHINE, SEARCH_POLICY, w!("SearchOnTaskbarMode"))?
                    .is_some() =>
            {
                return Err(unavailable(
                    "Chính sách Windows kiểm soát kiểu hiển thị Search",
                ));
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn read(self, setting: Setting) -> io::Result<Value> {
        self.check(setting)?;
        if let Some((path, name)) = registry_location(setting) {
            return decode_setting(setting, read_dword(HKEY_CURRENT_USER, path, name)?);
        }
        let (_, state) = appbar()?;
        Ok(if state & ABS_AUTOHIDE as usize != 0 {
            Value::On
        } else {
            Value::Off
        })
    }

    fn write(self, setting: Setting, value: Value) -> io::Result<()> {
        self.check(setting)?;
        if let Some((path, name)) = registry_location(setting) {
            write_setting_dword(setting, path, name, value)?;
            notify_shell(
                if matches!(setting, Setting::Transparency | Setting::AccentOnTaskbar) {
                    w!("ImmersiveColorSet")
                } else {
                    w!("TraySettings")
                },
            );
            Ok(())
        } else {
            write_auto_hide(value)
        }
    }
}

fn unavailable(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, reason)
}

fn check_widgets_package() -> io::Result<()> {
    let (mut count, mut length) = (0, 0);
    // SAFETY: The family name has static storage. Zero lengths and null arrays
    // request the counts only for packages registered to the current user.
    let status = unsafe {
        GetPackagesByPackageFamily(
            w!("MicrosoftWindows.Client.WebExperience_cw5n1h2txyewy"),
            &mut count,
            null_mut(),
            &mut length,
            null_mut(),
        )
    };
    if status != ERROR_INSUFFICIENT_BUFFER {
        registry_result(status)?;
    }
    if count == 0 {
        return Err(unavailable(
            "Tài khoản này chưa có Windows Web Experience Pack",
        ));
    }
    Ok(())
}

fn appbar() -> io::Result<(HWND, usize)> {
    let window = reveal::taskbar();
    if window.is_null() {
        return Err(io::Error::new(
            io::ErrorKind::NotConnected,
            "Taskbar chưa sẵn sàng",
        ));
    }
    let state = reveal::taskbar_state(window);
    if reveal::taskbar() != window {
        return Err(io::Error::new(
            io::ErrorKind::NotConnected,
            "Taskbar vừa khởi động lại",
        ));
    }
    Ok((window, state))
}

fn write_auto_hide(value: Value) -> io::Result<()> {
    let (window, state) = appbar()?;
    let bit = ABS_AUTOHIDE as usize;
    let state = if value.enabled() {
        state | bit
    } else {
        state & !bit
    };
    let mut info = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: window,
        lParam: state as isize,
        ..APPBARDATA::default()
    };
    // SAFETY: The initialized request contains the current shell handle and
    // preserves the AppBar state bits unrelated to auto-hide.
    unsafe { SHAppBarMessage(ABM_SETSTATE, &mut info) };
    // The API returns TRUE even when a state change cannot be observed.
    // The caller verifies by reading again through ABM_GETSTATE.
    Ok(())
}

fn decode_setting(setting: Setting, data: Option<u32>) -> io::Result<Value> {
    match (setting, data) {
        (_, None) => Ok(Value::Missing),
        // DisablePreviewDesktop has inverted semantics: 0 = Aero Peek enabled, 1 = disabled.
        (Setting::AeroPeek, Some(0)) => Ok(Value::On),
        (Setting::AeroPeek, Some(1)) => Ok(Value::Off),
        (
            Setting::Transparency
            | Setting::Widgets
            | Setting::TaskView
            | Setting::ClockSeconds
            | Setting::AccentOnTaskbar
            | Setting::Animations
            | Setting::Badges
            | Setting::ShowDesktopButton
            | Setting::EndTask
            | Setting::MultiMonitorEnabled,
            Some(0),
        ) => Ok(Value::Off),
        (
            Setting::Transparency
            | Setting::Widgets
            | Setting::TaskView
            | Setting::ClockSeconds
            | Setting::AccentOnTaskbar
            | Setting::Animations
            | Setting::Badges
            | Setting::ShowDesktopButton
            | Setting::EndTask
            | Setting::MultiMonitorEnabled,
            Some(1),
        ) => Ok(Value::On),
        (Setting::Transparency, Some(_)) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Giá trị trong suốt khác 0/1",
        )),
        (_, Some(data)) => Ok(Value::Number(data)),
    }
}

fn encode_setting_dword(setting: Setting, value: Value) -> Option<u32> {
    match (setting, value) {
        (_, Value::Missing) => None,
        (Setting::AeroPeek, Value::On) => Some(0),
        (Setting::AeroPeek, Value::Off) => Some(1),
        (_, Value::Off) => Some(0),
        (_, Value::On) => Some(1),
        (_, Value::Number(number)) => Some(number),
    }
}

fn write_setting_dword(
    setting: Setting,
    path: *const u16,
    name: *const u16,
    value: Value,
) -> io::Result<()> {
    write_or_delete_dword(path, name, encode_setting_dword(setting, value))
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Mốc khôi phục Taskbar không hợp lệ",
    )
}

const VALUE_BYTES: usize = 5;
const ROW_BYTES: usize = 1 + 3 * VALUE_BYTES;
const LEGACY_CWT2_8_BYTES: usize = 4 + ROW_BYTES * 8;
const LEGACY_CWT2_9_BYTES: usize = 4 + ROW_BYTES * 9;
const JOURNAL_BYTES: usize = 4 + ROW_BYTES * SETTING_COUNT;

fn decode_value(bytes: &[u8]) -> io::Result<Value> {
    match bytes {
        [0] | [0, 0, 0, 0, 0] => Ok(Value::Off),
        [1] | [1, 0, 0, 0, 0] => Ok(Value::On),
        [2] | [2, 0, 0, 0, 0] => Ok(Value::Missing),
        [3, a, b, c, d] => Ok(Value::Number(u32::from_le_bytes([*a, *b, *c, *d]))),
        _ => Err(invalid()),
    }
}

fn encode_value(value: Value) -> [u8; VALUE_BYTES] {
    let (tag, number) = match value {
        Value::Off => (0, 0),
        Value::On => (1, 0),
        Value::Missing => (2, 0),
        Value::Number(number) => (3, number),
    };
    let [a, b, c, d] = number.to_le_bytes();
    [tag, a, b, c, d]
}

fn read_records(path: &Path) -> io::Result<Records> {
    match fs::read(path) {
        Ok(bytes) => decode_records(&bytes),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok([None; SETTING_COUNT]),
        Err(error) => Err(error),
    }
}

fn decode_records(bytes: &[u8]) -> io::Result<Records> {
    let value_bytes = match bytes.get(..4) {
        Some(b"CWT1") if bytes.len() == 12 => 1,
        Some(b"CWT2")
            if bytes.len() == LEGACY_CWT2_8_BYTES
                || bytes.len() == LEGACY_CWT2_9_BYTES
                || bytes.len() == JOURNAL_BYTES =>
        {
            VALUE_BYTES
        }
        _ => return Err(invalid()),
    };
    let mut records = [None; SETTING_COUNT];
    for (setting, row) in Setting::ALL
        .into_iter()
        .zip(bytes[4..].chunks_exact(1 + 3 * value_bytes))
    {
        if row.iter().all(|&byte| byte == 0) {
            continue;
        }
        if !matches!(row[0], 1 | 2) {
            return Err(invalid());
        }
        let value = |index| {
            let start = 1 + index * value_bytes;
            let value = decode_value(&row[start..start + value_bytes])?;
            if setting.accepts(value)
                || (matches!(value, Value::Number(_))
                    && !matches!(setting, Setting::AutoHide | Setting::Transparency))
            {
                Ok(value)
            } else {
                Err(invalid())
            }
        };
        records[setting as usize] = Some(Record {
            original: value(0)?,
            previous: value(1)?,
            intended: value(2)?,
            pending: row[0] == 2,
        });
    }
    Ok(records)
}

fn encode_records(records: &Records) -> [u8; JOURNAL_BYTES] {
    let mut bytes = [0; JOURNAL_BYTES];
    bytes[..4].copy_from_slice(b"CWT2");
    for (record, row) in records.iter().zip(bytes[4..].chunks_exact_mut(ROW_BYTES)) {
        if let Some(record) = record {
            row[0] = if record.pending { 2 } else { 1 };
            for (value, field) in [record.original, record.previous, record.intended]
                .into_iter()
                .zip(row[1..].chunks_exact_mut(VALUE_BYTES))
            {
                field.copy_from_slice(&encode_value(value));
            }
        }
    }
    bytes
}

pub(super) fn saved_records() -> io::Result<Records> {
    read_records(&directory()?.join(FILE))
}

fn temporary_path() -> io::Result<PathBuf> {
    // Like the regular Taskbar journal, keep the marker in the user profile
    // so a new desktop session can discover an interrupted operation.
    Ok(directory()?.join(TEMPORARY_FILE))
}

fn temporary_records(path: &Path) -> io::Result<Records> {
    let records = read_records(path)?;
    // Rules only request On. If Windows was already On, no checkpoint
    // was necessary. Reject any other transition, including a normal
    // Taskbar journal accidentally copied over the temporary one.
    let invalid_transition = records[Setting::AutoHide as usize].is_some_and(|record| {
        record.original != Value::Off
            || !matches!(
                (record.pending, record.previous, record.intended),
                (true, Value::Off, Value::On)
                    | (false, Value::On, Value::On)
                    | (true, Value::On, Value::Off)
            )
    });
    if invalid_transition || records.iter().skip(1).any(Option::is_some) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Mốc tự ẩn tạm thời không hợp lệ.",
        ));
    }
    Ok(records)
}

pub(super) fn temporary_auto_hide_saved() -> io::Result<bool> {
    Ok(temporary_records(&temporary_path()?)?[Setting::AutoHide as usize].is_some())
}

pub(super) struct LockedSettings {
    settings: Settings,
    path: PathBuf,
    _lock: File,
}

impl LockedSettings {
    pub(super) fn lock(settings: Settings) -> io::Result<Self> {
        // An exclusive share mode serializes the full read/write/verify operation.
        // Windows releases the lock if the app is interrupted.
        let (folder, lock) = open_lock("taskbar.lock")?;
        let path = folder.join(FILE);
        Ok(Self {
            settings,
            path,
            _lock: lock,
        })
    }

    pub(super) fn open(settings: Settings) -> io::Result<(Self, Records)> {
        let locked = Self::lock(settings)?;
        let records = read_records(&locked.path)?;
        Ok((locked, records))
    }

    pub(super) fn adaptive_auto_hide(&self, hidden: bool) -> Result<(), Error> {
        let path = self.path.with_file_name(TEMPORARY_FILE);
        let scope = TemporaryAutoHide { locked: self, path };
        update_temporary(&scope, &scope.path, hidden)
    }
}

fn update_temporary(scope: &impl Transaction, path: &Path, hidden: bool) -> Result<(), Error> {
    let mut records = temporary_records(path)?;
    // Both operations hold taskbar.lock. Restoring an independent verified
    // marker must still work if the regular settings journal is unreadable.
    if !hidden {
        return transaction::restore(scope, &mut records, Setting::AutoHide);
    }
    let regular = read_records(&path.with_file_name(FILE))?;
    if regular[Setting::AutoHide as usize].is_some_and(|record| record.pending) {
        return Err(Error::Io(io::Error::other(
            "Cần hoàn tất hoặc khôi phục lượt tự ẩn trước đó.",
        )));
    }
    let current = scope.read(Setting::AutoHide)?;
    transaction::apply(scope, &mut records, Setting::AutoHide, current, Value::On)
}

impl Transaction for LockedSettings {
    fn read(&self, setting: Setting) -> io::Result<Value> {
        if setting == Setting::AutoHide && temporary_auto_hide_saved()? {
            return Err(io::Error::other(
                "Hãy khôi phục tự ẩn tạm thời trên trang Taskbar nâng cao trước.",
            ));
        }
        self.settings.read(setting)
    }

    fn write(&self, setting: Setting, value: Value) -> io::Result<()> {
        self.settings.write(setting, value)
    }

    fn save(&self, records: &Records) -> io::Result<()> {
        let bytes = encode_records(records);
        super::journal::write_verified(&self.path, &bytes).map_err(super::journal::checkpoint_error)
    }
}

struct TemporaryAutoHide<'a> {
    locked: &'a LockedSettings,
    path: PathBuf,
}

impl Transaction for TemporaryAutoHide<'_> {
    fn read(&self, setting: Setting) -> io::Result<Value> {
        debug_assert_eq!(setting, Setting::AutoHide);
        self.locked.settings.read(Setting::AutoHide)
    }

    fn write(&self, setting: Setting, value: Value) -> io::Result<()> {
        debug_assert_eq!(setting, Setting::AutoHide);
        self.locked.settings.write(Setting::AutoHide, value)
    }

    fn save(&self, records: &Records) -> io::Result<()> {
        super::journal::write_verified(&self.path, &encode_records(records))
            .map_err(super::journal::checkpoint_error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Use files for both the CWT2 journal and the simulated AppBar state
    // so abrupt process exit tests never need to change Windows.
    struct TestAutoHide {
        dir: PathBuf,
        exit_after_write: Option<bool>,
    }

    impl TestAutoHide {
        fn new() -> io::Result<Self> {
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let dir = std::env::temp_dir().join(format!("cw-hide-{}-{nonce}", std::process::id()));
            fs::create_dir(&dir)?;
            fs::write(dir.join("appbar.bin"), encode_value(Value::Off))?;
            Ok(Self {
                dir,
                exit_after_write: None,
            })
        }

        fn run(&self, hidden: bool) -> Result<(), Error> {
            update_temporary(self, &self.dir.join(TEMPORARY_FILE), hidden)
        }

        fn record(&self) -> io::Result<Option<Record>> {
            Ok(temporary_records(&self.dir.join(TEMPORARY_FILE))?[Setting::AutoHide as usize])
        }
    }

    impl Drop for TestAutoHide {
        fn drop(&mut self) {
            if self.exit_after_write.is_none() {
                for name in ["appbar.bin", TEMPORARY_FILE, FILE] {
                    let _ = fs::remove_file(self.dir.join(name));
                }
                let _ = fs::remove_dir(&self.dir);
            }
        }
    }

    impl Transaction for TestAutoHide {
        fn read(&self, setting: Setting) -> io::Result<Value> {
            assert_eq!(setting, Setting::AutoHide);
            decode_value(&fs::read(self.dir.join("appbar.bin"))?)
        }

        fn write(&self, setting: Setting, value: Value) -> io::Result<()> {
            assert_eq!(setting, Setting::AutoHide);
            let record = self.record()?.unwrap();
            assert!(record.pending);
            assert_eq!(record.intended, value);
            if self.exit_after_write == Some(false) {
                std::process::exit(42);
            }
            fs::write(self.dir.join("appbar.bin"), encode_value(value))?;
            if self.exit_after_write == Some(true) {
                std::process::exit(42);
            }
            Ok(())
        }

        fn save(&self, records: &Records) -> io::Result<()> {
            crate::windows::journal::write_verified(
                &self.dir.join(TEMPORARY_FILE),
                &encode_records(records),
            )
        }
    }

    #[test]
    fn temporary_hide_recovers_after_exit_at_each_write_boundary() -> io::Result<()> {
        const CHILD: &str = "CW_TEST_FAKE_APPBAR";
        if let Ok(id) = std::env::var(CHILD) {
            let suffix = id.strip_prefix("cw-hide-").unwrap();
            assert!(suffix.bytes().all(|b| b.is_ascii_digit() || b == b'-'));
            let fake = TestAutoHide {
                dir: std::env::temp_dir().join(id),
                exit_after_write: Some(std::env::var("CW_HIDE_AFTER").unwrap() == "true"),
            };
            fake.run(std::env::var("CW_HIDE_APPLY").unwrap() == "true")
                .unwrap();
            panic!("child did not reach the simulated write");
        }
        for hide in [true, false] {
            for after in [false, true] {
                let fake = TestAutoHide::new()?;
                if !hide {
                    fake.run(true).unwrap();
                }
                let child = std::process::Command::new(std::env::current_exe()?)
                    .args(["--exact", std::thread::current().name().unwrap()])
                    .env(CHILD, fake.dir.file_name().unwrap())
                    .env("CW_HIDE_APPLY", hide.to_string())
                    .env("CW_HIDE_AFTER", after.to_string())
                    .output()?;
                assert_eq!(child.status.code(), Some(42));
                let record = fake.record()?.unwrap();
                assert!(record.pending);
                assert_eq!(record.original, Value::Off);
                assert_eq!(fake.read(Setting::AutoHide)?.enabled(), hide == after);
                fake.run(false).unwrap();
                fake.run(false).unwrap();
                assert_eq!(fake.read(Setting::AutoHide)?, Value::Off);
                assert!(fake.record()?.is_none());
            }
        }
        Ok(())
    }

    #[test]
    fn corrupt_regular_journal_blocks_new_rules_but_not_verified_temporary_recovery()
    -> io::Result<()> {
        let fake = TestAutoHide::new()?;
        let regular = fake.dir.join(FILE);
        fake.run(true).unwrap();
        fs::write(&regular, b"CWT2-truncated")?;
        fake.run(false).unwrap();
        assert_eq!(fake.read(Setting::AutoHide)?, Value::Off);
        assert!(fake.record()?.is_none());
        assert!(fake.run(true).is_err());
        assert_eq!(fs::read(&regular)?, b"CWT2-truncated");
        assert_eq!(fake.read(Setting::AutoHide)?, Value::Off);
        Ok(())
    }

    #[test]
    fn temporary_hide_rejects_unwritable_marker_pending_regular_and_external_change()
    -> io::Result<()> {
        let fake = TestAutoHide::new()?;
        let blocked = fake.dir.join(TEMPORARY_FILE).with_extension("tmp");
        fs::create_dir(&blocked)?;
        assert!(fake.run(true).is_err());
        fs::remove_dir(blocked)?;
        assert_eq!(fake.read(Setting::AutoHide)?, Value::Off);
        assert!(fake.record()?.is_none());

        let mut records = [None; SETTING_COUNT];
        records[Setting::AutoHide as usize] = Some(Record {
            original: Value::Off,
            previous: Value::Off,
            intended: Value::On,
            pending: true,
        });
        let regular = fake.dir.join(FILE);
        fs::write(&regular, encode_records(&records))?;
        assert!(fake.run(true).is_err());
        assert_eq!(fake.read(Setting::AutoHide)?, Value::Off);
        assert!(fake.record()?.is_none());
        fs::remove_file(regular)?;

        fake.run(true).unwrap();
        let saved = fake.record()?;
        fs::write(fake.dir.join("appbar.bin"), encode_value(Value::Off))?;
        assert!(matches!(fake.run(true), Err(Error::Conflict)));
        assert_eq!(fake.record()?, saved);
        fake.run(false).unwrap();
        assert_eq!(fake.read(Setting::AutoHide)?, Value::Off);
        assert!(fake.record()?.is_none());
        Ok(())
    }

    #[test]
    fn temporary_hide_leaves_existing_auto_hide_and_rejects_impossible_transitions()
    -> io::Result<()> {
        let fake = TestAutoHide::new()?;
        fs::write(fake.dir.join("appbar.bin"), encode_value(Value::On))?;
        fake.run(true).unwrap();
        fake.run(false).unwrap();
        assert!(fake.record()?.is_none());
        assert_eq!(fake.read(Setting::AutoHide)?, Value::On);
        let mut records = [None; SETTING_COUNT];
        for setting in [Setting::AutoHide, Setting::TaskView] {
            records[setting as usize] = Some(Record {
                original: Value::On,
                previous: Value::Off,
                intended: Value::Off,
                pending: false,
            });
            fake.save(&records)?;
            assert!(fake.run(false).is_err());
            assert_eq!(read_records(&fake.dir.join(TEMPORARY_FILE))?, records);
            records[setting as usize] = None;
        }
        Ok(())
    }

    // Real Win32 DWORDs under a new volatile key. Never notify the shell
    // or use the user's Explorer paths, including on failed assertions.
    struct TestRegistry {
        key: Vec<u16>,
        journal: PathBuf,
        exit_after_write: Option<bool>,
    }

    impl TestRegistry {
        fn new() -> io::Result<Self> {
            use windows_sys::Win32::System::Registry::{
                KEY_READ, KEY_WRITE, REG_CREATED_NEW_KEY, REG_OPTION_VOLATILE, RegCloseKey,
                RegCreateKeyExW,
            };
            let nonce = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos();
            let id = format!("cw-test-{}-{nonce}", std::process::id());
            let key: Vec<_> = format!("Software\\{id}")
                .encode_utf16()
                .chain([0])
                .collect();
            let mut handle = null_mut();
            let mut disposition = 0;
            // SAFETY: key is terminated, both output slots are live, and we
            // close only the handle acquired on success. HKCU is borrowed.
            unsafe {
                registry_result(RegCreateKeyExW(
                    HKEY_CURRENT_USER,
                    key.as_ptr(),
                    0,
                    std::ptr::null(),
                    REG_OPTION_VOLATILE,
                    KEY_READ | KEY_WRITE,
                    std::ptr::null(),
                    &mut handle,
                    &mut disposition,
                ))?;
                RegCloseKey(handle);
            }
            if disposition != REG_CREATED_NEW_KEY {
                return Err(io::Error::other("Test key already exists"));
            }
            Ok(Self {
                key,
                journal: std::env::temp_dir().join(format!("{id}.bin")),
                exit_after_write: None,
            })
        }
    }

    impl Drop for TestRegistry {
        fn drop(&mut self) {
            // SAFETY: Only the new volatile leaf owned by this fixture is
            // removed. Its terminated path outlives this synchronous call.
            unsafe {
                windows_sys::Win32::System::Registry::RegDeleteKeyW(
                    HKEY_CURRENT_USER,
                    self.key.as_ptr(),
                )
            };
            let _ = fs::remove_file(&self.journal);
            let _ = fs::remove_file(self.journal.with_extension("tmp"));
        }
    }

    impl Transaction for TestRegistry {
        fn read(&self, setting: Setting) -> io::Result<Value> {
            let (_, name) = registry_location(setting).unwrap();
            decode_setting(
                setting,
                read_dword(HKEY_CURRENT_USER, self.key.as_ptr(), name)?,
            )
        }

        fn write(&self, setting: Setting, value: Value) -> io::Result<()> {
            let (_, name) = registry_location(setting).unwrap();
            assert!(
                read_records(&self.journal)?[setting as usize]
                    .unwrap()
                    .pending
            );
            if self.exit_after_write == Some(false) {
                std::process::exit(42);
            }
            write_setting_dword(setting, self.key.as_ptr(), name, value)?;
            if self.exit_after_write == Some(true) {
                std::process::exit(42);
            }
            Ok(())
        }

        fn save(&self, records: &Records) -> io::Result<()> {
            crate::windows::journal::write_verified(&self.journal, &encode_records(records))
        }
    }

    #[test]
    fn taskbar_dwords_round_trip_on_isolated_hkcu_after_journal_reload() -> io::Result<()> {
        let backend = TestRegistry::new()?;
        let mut records = read_records(&backend.journal)?;
        for setting in Setting::ALL
            .into_iter()
            .filter(|s| registry_location(*s).is_some())
        {
            assert_eq!(backend.read(setting)?, Value::Missing);
            for &desired in setting
                .choices()
                .iter()
                .chain(setting.choices().iter().rev())
            {
                let current = backend.read(setting)?;
                transaction::apply(&backend, &mut records, setting, current, desired).unwrap();
                records = read_records(&backend.journal)?;
                assert_eq!(records[setting as usize].unwrap().original, Value::Missing);
                assert_eq!(backend.read(setting)?, desired);
                if setting == Setting::Combine {
                    assert_eq!(backend.read(Setting::CombineSecondary)?, Value::Missing);
                }
            }
        }
        for setting in Setting::ALL {
            if records[setting as usize].is_some() {
                transaction::restore(&backend, &mut records, setting).unwrap();
                assert_eq!(backend.read(setting)?, Value::Missing);
            }
        }
        assert_eq!(read_records(&backend.journal)?, [None; SETTING_COUNT]);
        Ok(())
    }

    #[test]
    fn failed_journal_replacement_preserves_existing_baseline() -> io::Result<()> {
        use std::os::windows::fs::OpenOptionsExt;
        let backend = TestRegistry::new()?;
        let mut records = read_records(&backend.journal)?;
        let setting = Setting::Search;
        let set = |records: &mut Records, value| {
            transaction::apply(&backend, records, setting, backend.read(setting)?, value)
        };
        set(&mut records, Value::Number(1)).unwrap();
        let locked = fs::OpenOptions::new()
            .read(true)
            .share_mode(0)
            .open(&backend.journal)?;
        assert!(matches!(
            set(&mut records, Value::Number(3)),
            Err(Error::Io(_))
        ));
        drop(locked);
        assert_eq!(backend.read(setting)?, Value::Number(1));
        assert_eq!(records, read_records(&backend.journal)?);
        transaction::restore(&backend, &mut records, setting).unwrap();
        assert_eq!(backend.read(setting)?, Value::Missing);
        Ok(())
    }

    #[test]
    fn interrupted_second_apply_recovers_from_disk_on_isolated_hkcu() -> io::Result<()> {
        // Re-enter only this test in a child. The parent owns cleanup, even
        // when the child exits without running destructors at a write boundary.
        const CHILD: &str = "CW_TEST_TASKBAR_INTERRUPTION";
        const SETTING: Setting = Setting::Search;
        if let Ok(id) = std::env::var(CHILD) {
            assert!(
                id.starts_with("cw-test-")
                    && id[8..].bytes().all(|b| b.is_ascii_digit() || b == b'-')
            );
            let backend = std::mem::ManuallyDrop::new(TestRegistry {
                key: format!("Software\\{id}")
                    .encode_utf16()
                    .chain([0])
                    .collect(),
                journal: std::env::temp_dir().join(format!("{id}.bin")),
                exit_after_write: Some(std::env::var_os("CW_TEST_AFTER_WRITE").is_some()),
            });
            let mut records = read_records(&backend.journal)?;
            assert_eq!(backend.read(SETTING)?, Value::Number(1));
            assert_eq!(records[SETTING as usize].unwrap().original, Value::Missing);
            transaction::apply(
                &*backend,
                &mut records,
                SETTING,
                Value::Number(1),
                Value::Number(3),
            )
            .unwrap();
            panic!("child did not reach the write boundary");
        }
        for after in [false, true] {
            let backend = TestRegistry::new()?;
            let mut records = read_records(&backend.journal)?;
            for setting in [Setting::Combine, SETTING] {
                transaction::apply(
                    &backend,
                    &mut records,
                    setting,
                    Value::Missing,
                    Value::Number(1),
                )
                .unwrap();
            }
            let mut child = std::process::Command::new(std::env::current_exe()?);
            child
                .args(["--exact", std::thread::current().name().unwrap()])
                .env(CHILD, backend.journal.file_stem().unwrap())
                .env_remove("CW_TEST_AFTER_WRITE");
            if after {
                child.env("CW_TEST_AFTER_WRITE", "1");
            }
            assert_eq!(child.output()?.status.code(), Some(42));
            let mut reloaded = read_records(&backend.journal)?;
            assert!(reloaded[SETTING as usize].unwrap().pending);
            assert_eq!(
                backend.read(SETTING)?,
                Value::Number(if after { 3 } else { 1 })
            );
            for setting in [SETTING, Setting::Combine] {
                transaction::restore(&backend, &mut reloaded, setting).unwrap();
                transaction::restore(&backend, &mut reloaded, setting).unwrap();
                assert_eq!(backend.read(setting)?, Value::Missing);
            }
            assert_eq!(read_records(&backend.journal)?, [None; SETTING_COUNT]);
        }
        Ok(())
    }

    #[test]
    fn unknown_search_dword_is_restored_exactly_on_isolated_hkcu() -> io::Result<()> {
        let backend = TestRegistry::new()?;
        let setting = Setting::Search;
        let (_, name) = registry_location(setting).unwrap();
        write_or_delete_dword(backend.key.as_ptr(), name, Some(u32::MAX))?;
        let unknown = backend.read(setting)?;
        assert_eq!(unknown, Value::Number(u32::MAX));
        let mut records = read_records(&backend.journal)?;
        transaction::apply(&backend, &mut records, setting, unknown, Value::Number(0)).unwrap();
        records = read_records(&backend.journal)?;
        transaction::restore(&backend, &mut records, setting).unwrap();
        assert_eq!(backend.read(setting)?, unknown);
        Ok(())
    }

    #[test]
    fn reads_existing_cwt1_without_initializing_new_settings() {
        let legacy = *b"CWT1\x01\x00\x01\x01\x02\x02\x00\x01";
        let records = decode_records(&legacy).unwrap();
        assert_eq!(
            records[Setting::AutoHide as usize],
            Some(Record {
                original: Value::Off,
                previous: Value::On,
                intended: Value::On,
                pending: false,
            })
        );
        assert_eq!(
            records[Setting::Transparency as usize],
            Some(Record {
                original: Value::Missing,
                previous: Value::Off,
                intended: Value::On,
                pending: true,
            })
        );
        assert!(records[2..].iter().all(Option::is_none));
        assert_eq!(decode_records(&encode_records(&records)).unwrap(), records);
    }

    #[test]
    fn cwt2_round_trips_full_dword_and_missing() {
        let mut records = [None; SETTING_COUNT];
        records[Setting::Alignment as usize] = Some(Record {
            original: Value::Number(u32::MAX),
            previous: Value::Missing,
            intended: Value::Number(0),
            pending: true,
        });
        let bytes = encode_records(&records);
        assert_eq!(&bytes[..4], b"CWT2");
        assert_eq!(decode_records(&bytes).unwrap(), records);
        assert!(decode_records(&bytes[..bytes.len() - 1]).is_err());
    }

    #[test]
    fn registry_mapping_keeps_numeric_values_distinct_from_switches() {
        for setting in [
            Setting::Alignment,
            Setting::Combine,
            Setting::CombineSecondary,
            Setting::Search,
            Setting::MultiMonitorMode,
            Setting::ThumbnailHoverDelay,
            Setting::JumpListMax,
        ] {
            assert_eq!(decode_setting(setting, None).unwrap(), Value::Missing);
            for &value in setting.choices() {
                let Value::Number(number) = value else {
                    panic!("expected numeric choice");
                };
                assert_eq!(decode_setting(setting, Some(number)).unwrap(), value);
                assert_eq!(encode_setting_dword(setting, value), Some(number));
                assert!(setting.accepts(value));
            }
            assert_eq!(
                decode_setting(setting, Some(u32::MAX)).unwrap(),
                Value::Number(u32::MAX)
            );
            assert!(!setting.accepts(Value::Number(u32::MAX)));
        }
        for setting in [
            Setting::Transparency,
            Setting::Widgets,
            Setting::TaskView,
            Setting::ClockSeconds,
            Setting::AccentOnTaskbar,
            Setting::Animations,
            Setting::Badges,
            Setting::ShowDesktopButton,
            Setting::EndTask,
            Setting::MultiMonitorEnabled,
        ] {
            assert_eq!(decode_setting(setting, Some(0)).unwrap(), Value::Off);
            assert_eq!(decode_setting(setting, Some(1)).unwrap(), Value::On);
            assert_eq!(encode_setting_dword(setting, Value::Off), Some(0));
            assert_eq!(encode_setting_dword(setting, Value::On), Some(1));
        }
        // AeroPeek maps DisablePreviewDesktop with inverted semantics and preserves unknown DWORDs.
        assert_eq!(
            decode_setting(Setting::AeroPeek, None).unwrap(),
            Value::Missing
        );
        assert_eq!(
            decode_setting(Setting::AeroPeek, Some(0)).unwrap(),
            Value::On
        );
        assert_eq!(
            decode_setting(Setting::AeroPeek, Some(1)).unwrap(),
            Value::Off
        );
        assert_eq!(
            decode_setting(Setting::AeroPeek, Some(9)).unwrap(),
            Value::Number(9)
        );
        assert_eq!(encode_setting_dword(Setting::AeroPeek, Value::On), Some(0));
        assert_eq!(encode_setting_dword(Setting::AeroPeek, Value::Off), Some(1));
        assert_eq!(
            encode_setting_dword(Setting::AeroPeek, Value::Missing),
            None
        );
        assert_eq!(
            encode_setting_dword(Setting::AeroPeek, Value::Number(9)),
            Some(9)
        );
    }

    #[test]
    fn reads_legacy_8_and_9_row_cwt2_without_initializing_new_settings() {
        for len in [LEGACY_CWT2_8_BYTES, LEGACY_CWT2_9_BYTES] {
            let mut legacy = vec![0u8; len];
            legacy[..4].copy_from_slice(b"CWT2");
            legacy[4] = 1;
            legacy[5..10].copy_from_slice(&encode_value(Value::Off));
            legacy[10..15].copy_from_slice(&encode_value(Value::Off));
            legacy[15..20].copy_from_slice(&encode_value(Value::On));
            let records = decode_records(&legacy).unwrap();
            assert!(records[Setting::AutoHide as usize].is_some());
            assert!(records[Setting::AccentOnTaskbar as usize].is_none());
            assert!(records[Setting::JumpListMax as usize].is_none());
        }
    }
}
