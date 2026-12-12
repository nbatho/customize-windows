//! Win32 Start menu Registry settings and per-user restore journal.
use std::fs::{self, File, OpenOptions};
use std::io;
use std::mem::size_of;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use customize_windows_core::start_settings::{
    self as transaction, Error, Record, Records, SETTING_COUNT, Setting, Transaction, Value,
};
use customize_windows_core::taskbar::WindowsBuild;
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_DWORD, RegDeleteKeyValueW, RegSetKeyValueW,
};
use windows_sys::w;

use super::journal::{directory, write_verified};
use super::taskbar_settings::{notify_shell, read_dword, registry_result};

const ADVANCED: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced");
const EXPLORER_POLICY: *const u16 =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Policies\\Explorer");
const FILE: &str = "start-restore-v1.bin";
const LOCK: &str = "start-restore.lock";

fn registry_name(setting: Setting) -> *const u16 {
    match setting {
        Setting::Layout => w!("Start_Layout"),
        Setting::TrackProgs => w!("Start_TrackProgs"),
        Setting::TrackDocs => w!("Start_TrackDocs"),
        Setting::ShowRecentList => w!("Start_ShowRecentList"),
    }
}

#[derive(Clone, Copy)]
pub(super) struct Settings {
    build: Option<WindowsBuild>,
}

impl Settings {
    pub(super) fn new(build: Option<WindowsBuild>) -> Self {
        Self { build }
    }

    pub(super) fn supported(self) -> bool {
        self.build.is_some_and(WindowsBuild::is_lab_target) && super::native_x64().unwrap_or(false)
    }

    fn check(self, setting: Setting) -> io::Result<()> {
        if !self.supported() {
            return Err(unavailable(
                "Cài đặt Start yêu cầu Windows 11 25H2 hoặc 26H2 x64.",
            ));
        }
        match setting {
            Setting::TrackProgs => {
                for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
                    if read_dword(root, EXPLORER_POLICY, w!("NoInstrumentation"))? == Some(1) {
                        return Err(unavailable(
                            "Chính sách Windows đang khóa theo dõi ứng dụng đã mở.",
                        ));
                    }
                }
            }
            Setting::TrackDocs => {
                for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
                    if read_dword(root, EXPLORER_POLICY, w!("NoRecentDocsHistory"))? == Some(1) {
                        return Err(unavailable(
                            "Chính sách Windows đang khóa danh sách mục mở gần đây.",
                        ));
                    }
                }
            }
            Setting::Layout | Setting::ShowRecentList => {}
        }
        Ok(())
    }

    fn read(self, setting: Setting) -> io::Result<Value> {
        self.check(setting)?;
        Ok(decode_setting(
            setting,
            read_dword(HKEY_CURRENT_USER, ADVANCED, registry_name(setting))?,
        ))
    }

    fn write(self, setting: Setting, value: Value) -> io::Result<()> {
        self.check(setting)?;
        write_dword(ADVANCED, registry_name(setting), value)?;
        notify_shell(w!("TraySettings"));
        Ok(())
    }
}

fn unavailable(reason: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, reason)
}

fn decode_setting(setting: Setting, data: Option<u32>) -> Value {
    match (setting, data) {
        (_, None) => Value::Missing,
        (Setting::TrackProgs | Setting::TrackDocs | Setting::ShowRecentList, Some(0)) => Value::Off,
        (Setting::TrackProgs | Setting::TrackDocs | Setting::ShowRecentList, Some(1)) => Value::On,
        (_, Some(data)) => Value::Number(data),
    }
}

fn write_dword(path: *const u16, name: *const u16, value: Value) -> io::Result<()> {
    // SAFETY: HKCU subkey and value names are static UTF-16 literals. The DWORD
    // buffer and byte count match REG_DWORD for the synchronous Win32 call.
    let status = unsafe {
        let data = match value {
            Value::Missing => {
                return match RegDeleteKeyValueW(HKEY_CURRENT_USER, path, name) {
                    ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(()),
                    status => registry_result(status),
                };
            }
            Value::Off => 0,
            Value::On => 1,
            Value::Number(data) => data,
        };
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            path,
            name,
            REG_DWORD,
            (&data as *const u32).cast(),
            size_of::<u32>() as u32,
        )
    };
    registry_result(status)
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Mốc khôi phục Start không hợp lệ.",
    )
}

const VALUE_BYTES: usize = 5;
const ROW_BYTES: usize = 1 + 3 * VALUE_BYTES;
const JOURNAL_BYTES: usize = 4 + ROW_BYTES * SETTING_COUNT;

fn decode_value(bytes: &[u8]) -> io::Result<Value> {
    match bytes {
        [0, 0, 0, 0, 0] => Ok(Value::Off),
        [1, 0, 0, 0, 0] => Ok(Value::On),
        [2, 0, 0, 0, 0] => Ok(Value::Missing),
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

fn decode_records(bytes: &[u8]) -> io::Result<Records> {
    if bytes.get(..4) != Some(b"CWS1") || bytes.len() != JOURNAL_BYTES {
        return Err(invalid());
    }
    let mut records = [None; SETTING_COUNT];
    for (setting, row) in Setting::ALL
        .into_iter()
        .zip(bytes[4..].chunks_exact(ROW_BYTES))
    {
        if row.iter().all(|&byte| byte == 0) {
            continue;
        }
        if !matches!(row[0], 1 | 2) {
            return Err(invalid());
        }
        let field = |index| {
            let start = 1 + index * VALUE_BYTES;
            let value = decode_value(&row[start..start + VALUE_BYTES])?;
            if setting.accepts(value) || matches!(value, Value::Number(_)) {
                Ok(value)
            } else {
                Err(invalid())
            }
        };
        records[setting as usize] = Some(Record {
            original: field(0)?,
            previous: field(1)?,
            intended: field(2)?,
            pending: row[0] == 2,
        });
    }
    Ok(records)
}

fn encode_records(records: &Records) -> [u8; JOURNAL_BYTES] {
    let mut bytes = [0; JOURNAL_BYTES];
    bytes[..4].copy_from_slice(b"CWS1");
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

fn read_records(path: &Path) -> io::Result<Records> {
    match fs::read(path) {
        Ok(bytes) => decode_records(&bytes),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok([None; SETTING_COUNT]),
        Err(error) => Err(error),
    }
}

struct LockedSettings {
    settings: Settings,
    path: PathBuf,
    _lock: File,
}

impl LockedSettings {
    fn open(settings: Settings) -> io::Result<(Self, Records)> {
        let folder = directory()?;
        fs::create_dir_all(&folder)?;
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(folder.join(LOCK))?;
        let path = folder.join(FILE);
        let records = read_records(&path)?;
        Ok((
            Self {
                settings,
                path,
                _lock: lock,
            },
            records,
        ))
    }
}

impl Transaction for LockedSettings {
    fn read(&self, setting: Setting) -> io::Result<Value> {
        self.settings.read(setting)
    }

    fn write(&self, setting: Setting, value: Value) -> io::Result<()> {
        self.settings.write(setting, value)
    }

    fn save(&self, records: &Records) -> io::Result<()> {
        if records.iter().all(Option::is_none) {
            return match fs::remove_file(&self.path) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(error),
            };
        }
        write_verified(&self.path, &encode_records(records))
    }
}

#[derive(Clone, Debug)]
pub(super) struct Row {
    pub value: Option<Value>,
    pub unavailable: Option<String>,
    pub restore: bool,
    pub pending: bool,
    pub conflict: bool,
}

#[derive(Clone, Debug)]
pub(super) struct View {
    pub rows: [Row; SETTING_COUNT],
}

#[derive(Clone, Debug)]
pub(super) enum Conflict {
    Apply {
        changes: Vec<(Setting, Value, Value)>,
        setting: Setting,
    },
    Restore {
        setting: Setting,
        observed: Value,
    },
}

pub(super) enum Job {
    Read,
    Apply(Vec<(Setting, Value, Value)>),
    ApplyConfirmed(Vec<(Setting, Value, Value)>),
    Restore,
    RestoreConfirmed(Setting, Value),
}

pub(super) struct Outcome {
    pub view: Option<View>,
    pub message: String,
    pub failed: bool,
    pub conflict: Option<Conflict>,
}

fn snapshot(settings: Settings, records: &Records) -> View {
    let rows = std::array::from_fn(|index| {
        let setting = Setting::ALL[index];
        let record = records[index];
        match settings.read(setting) {
            Ok(value) => Row {
                value: Some(value),
                unavailable: None,
                restore: record.is_some(),
                pending: record.is_some_and(|r| r.pending),
                conflict: record.is_some_and(|r| transaction::conflicts(r, value)),
            },
            Err(error) => Row {
                value: None,
                unavailable: Some(error.to_string()),
                restore: record.is_some(),
                pending: record.is_some_and(|r| r.pending),
                conflict: false,
            },
        }
    });
    View { rows }
}

pub(super) fn execute(build: Option<WindowsBuild>, job: Job) -> Outcome {
    let settings = Settings::new(build);
    if matches!(job, Job::Read) {
        let records = match directory().and_then(|dir| read_records(&dir.join(FILE))) {
            Ok(records) => records,
            Err(error) => {
                return Outcome {
                    view: None,
                    message: error.to_string(),
                    failed: true,
                    conflict: None,
                };
            }
        };
        return Outcome {
            view: Some(snapshot(settings, &records)),
            message: String::new(),
            failed: false,
            conflict: None,
        };
    }

    let (locked, mut records) = match LockedSettings::open(settings) {
        Ok(opened) => opened,
        Err(error) => {
            return Outcome {
                view: None,
                message: format!("Không khóa được mốc khôi phục Start: {error}"),
                failed: true,
                conflict: None,
            };
        }
    };

    match job {
        Job::Read => unreachable!(),
        Job::Apply(changes) => apply_changes(&locked, settings, &mut records, changes, false),
        Job::ApplyConfirmed(changes) => {
            apply_changes(&locked, settings, &mut records, changes, true)
        }
        Job::Restore => restore_all(&locked, settings, &mut records, None),
        Job::RestoreConfirmed(setting, observed) => {
            restore_all(&locked, settings, &mut records, Some((setting, observed)))
        }
    }
}

fn apply_changes(
    locked: &LockedSettings,
    settings: Settings,
    records: &mut Records,
    changes: Vec<(Setting, Value, Value)>,
    confirmed: bool,
) -> Outcome {
    let mut failed_items = Vec::new();
    for (index, &(setting, expected, desired)) in changes.iter().enumerate() {
        let result = if confirmed {
            transaction::apply_confirmed(locked, records, setting, expected, desired)
        } else {
            transaction::apply(locked, records, setting, expected, desired)
        };
        match result {
            Ok(()) => {}
            Err(Error::Conflict(observed)) => {
                let mut remaining: Vec<_> = changes[index..].to_vec();
                remaining[0].1 = observed;
                return Outcome {
                    view: Some(snapshot(settings, records)),
                    message: format!(
                        "{} đã thay đổi bên ngoài. Xác nhận trước khi ghi đè.",
                        setting.label()
                    ),
                    failed: true,
                    conflict: Some(Conflict::Apply {
                        changes: remaining,
                        setting,
                    }),
                };
            }
            Err(Error::Verification) => {
                failed_items.push(format!(
                    "{}: Đọc lại không khớp giá trị vừa ghi. Mốc vẫn còn để thử lại.",
                    setting.label()
                ));
            }
            Err(Error::Io(error)) => {
                failed_items.push(format!("{}: {error}", setting.label()));
            }
        }
    }
    let failed = !failed_items.is_empty();
    Outcome {
        view: Some(snapshot(settings, records)),
        message: if failed {
            failed_items.join("\n")
        } else {
            "Đã áp dụng và xác minh cài đặt Start.".into()
        },
        failed,
        conflict: None,
    }
}

fn restore_all(
    locked: &LockedSettings,
    settings: Settings,
    records: &mut Records,
    confirmed: Option<(Setting, Value)>,
) -> Outcome {
    let mut failed_items = Vec::new();
    let mut restored_any = false;
    for setting in Setting::ALL {
        if records[setting as usize].is_none() {
            continue;
        }
        let result = match confirmed {
            Some((target, expected)) if target == setting => {
                transaction::restore_confirmed(locked, records, setting, expected)
            }
            _ => transaction::restore(locked, records, setting),
        };
        match result {
            Ok(()) => restored_any = true,
            Err(Error::Conflict(observed)) => {
                return Outcome {
                    view: Some(snapshot(settings, records)),
                    message: format!(
                        "{} đã thay đổi bên ngoài. Xác nhận trước khi khôi phục.",
                        setting.label()
                    ),
                    failed: true,
                    conflict: Some(Conflict::Restore { setting, observed }),
                };
            }
            Err(Error::Verification) => {
                failed_items.push(format!(
                    "{}: Đọc lại không khớp mốc gốc. Mốc được giữ để thử lại.",
                    setting.label()
                ));
            }
            Err(Error::Io(error)) => {
                failed_items.push(format!("{}: {error}", setting.label()));
            }
        }
    }
    let failed = !failed_items.is_empty();
    Outcome {
        view: Some(snapshot(settings, records)),
        message: if failed {
            failed_items.join("\n")
        } else if restored_any {
            "Đã khôi phục cài đặt Start về mốc trước khi áp dụng.".into()
        } else {
            "Chưa có cài đặt Start nào để khôi phục.".into()
        },
        failed,
        conflict: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cws1_round_trips_missing_switches_and_layout_dword() {
        let mut records = [None; SETTING_COUNT];
        records[Setting::Layout as usize] = Some(Record {
            original: Value::Missing,
            previous: Value::Missing,
            intended: Value::Number(1),
            pending: true,
        });
        records[Setting::TrackDocs as usize] = Some(Record {
            original: Value::On,
            previous: Value::On,
            intended: Value::Off,
            pending: false,
        });
        let encoded = encode_records(&records);
        assert_eq!(decode_records(&encoded).unwrap(), records);
        let mut corrupted = encoded;
        corrupted[0] = b'X';
        assert!(decode_records(&corrupted).is_err());
    }

    #[test]
    fn decode_setting_distinguishes_missing_switches_and_numbers() {
        assert_eq!(decode_setting(Setting::Layout, None), Value::Missing);
        assert_eq!(decode_setting(Setting::Layout, Some(1)), Value::Number(1));
        assert_eq!(decode_setting(Setting::TrackProgs, None), Value::Missing);
        assert_eq!(decode_setting(Setting::TrackProgs, Some(0)), Value::Off);
        assert_eq!(decode_setting(Setting::TrackProgs, Some(1)), Value::On);
        assert_eq!(
            decode_setting(Setting::TrackProgs, Some(7)),
            Value::Number(7)
        );
    }
}
