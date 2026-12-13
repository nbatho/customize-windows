//! Per-user HKCU CLSID DefaultIcon adapter and verified checkpoint store (CWSI1).
use std::fs::{self, File, OpenOptions};
use std::io::{self, Cursor, Read};
use std::mem::size_of;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use customize_windows_core::icons::{
    RegIconValue, SYSTEM_ICON_COUNT, SystemIcon, SystemIconError, SystemIconRecord,
    SystemIconRecords, SystemIconTransaction, SystemIconValue, apply_system_icon,
    restore_system_icon, system_icon_conflicts,
};
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_EXPAND_SZ, REG_SZ, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ,
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows_sys::Win32::UI::Shell::{SHCNE_ASSOCCHANGED, SHCNF_IDLIST, SHChangeNotify};

use super::backend::validate_icon;
use crate::windows::journal::{directory, write_verified};
use crate::windows::registry::registry_result;

const FILE: &str = "system-icons-v1.bin";
const LOCK: &str = "system-icons.lock";
const MAX_BYTES: usize = 64 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::windows) enum SystemStatus {
    Default,
    Applied,
    Pending,
    Conflict,
}

#[derive(Clone)]
pub(in crate::windows) struct SystemEntry {
    pub icon: SystemIcon,
    pub current: Option<String>,
    pub status: SystemStatus,
    pub can_restore: bool,
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain([0]).collect()
}

fn read_clsid_value(icon: SystemIcon) -> io::Result<SystemIconValue> {
    let subkey = wide(icon.subkey_path());
    let name = wide(icon.value_name());
    let name_ptr = if icon.value_name().is_empty() {
        null()
    } else {
        name.as_ptr()
    };
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
    let mut kind = 0u32;
    let mut bytes = 0u32;
    // SAFETY: `subkey` and optional `name` are NUL-terminated UTF-16 buffers; null pvData queries
    // required byte length and value type without expanding environment variables.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            name_ptr,
            flags,
            &mut kind,
            null_mut(),
            &mut bytes,
        )
    };
    if matches!(status, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
        return Ok(None);
    }
    registry_result(status)?;
    if bytes == 0 {
        return Ok(Some(RegIconValue {
            expanded: kind == REG_EXPAND_SZ,
            value: String::new(),
        }));
    }
    let mut buf = vec![0u16; (bytes as usize).div_ceil(size_of::<u16>())];
    // SAFETY: `buf` matches the byte count reported by the sizing query above.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey.as_ptr(),
            name_ptr,
            flags,
            &mut kind,
            buf.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if matches!(status, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
        return Ok(None);
    }
    registry_result(status)?;
    let len = buf.iter().position(|&unit| unit == 0).unwrap_or(buf.len());
    Ok(Some(RegIconValue {
        expanded: kind == REG_EXPAND_SZ,
        value: String::from_utf16_lossy(&buf[..len]),
    }))
}

fn write_clsid_value(icon: SystemIcon, value: &SystemIconValue) -> io::Result<()> {
    let subkey = wide(icon.subkey_path());
    let name = wide(icon.value_name());
    let name_ptr = if icon.value_name().is_empty() {
        null()
    } else {
        name.as_ptr()
    };
    // SAFETY: `subkey` and optional `name` are live NUL-terminated UTF-16 buffers; when setting,
    // `encoded` is NUL-terminated and its exact byte length is passed to RegSetKeyValueW.
    let status = unsafe {
        match value {
            None => {
                return match RegDeleteKeyValueW(HKEY_CURRENT_USER, subkey.as_ptr(), name_ptr) {
                    ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(()),
                    status => registry_result(status),
                };
            }
            Some(entry) => {
                let encoded = wide(&entry.value);
                let kind = if entry.expanded {
                    REG_EXPAND_SZ
                } else {
                    REG_SZ
                };
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    subkey.as_ptr(),
                    name_ptr,
                    kind,
                    encoded.as_ptr().cast(),
                    (encoded.len() * size_of::<u16>()) as u32,
                )
            }
        }
    };
    registry_result(status)
}

pub(super) fn notify_icons_changed() {
    // SAFETY: SHCNE_ASSOCCHANGED with SHCNF_IDLIST and null items notifies Shell to refresh
    // desktop and Explorer icon caches without restarting Explorer.
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED as i32, SHCNF_IDLIST, null(), null()) };
}

struct Store {
    path: PathBuf,
    _lock: File,
}

impl Store {
    fn open() -> io::Result<Self> {
        Self::open_in(directory()?)
    }

    fn open_in(dir: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&dir)?;
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(dir.join(LOCK))?;
        Ok(Self {
            path: dir.join(FILE),
            _lock: lock,
        })
    }

    fn load(&self) -> io::Result<SystemIconRecords> {
        match fs::read(&self.path) {
            Ok(bytes) if bytes.len() <= MAX_BYTES => decode(&bytes),
            Ok(_) => Err(invalid()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                Ok(std::array::from_fn(|_| None))
            }
            Err(error) => Err(error),
        }
    }

    fn save(&self, records: &SystemIconRecords) -> io::Result<()> {
        let bytes = encode(records);
        if bytes.len() > MAX_BYTES || decode(&bytes)? != *records {
            return Err(invalid());
        }
        write_verified(&self.path, &bytes)
    }
}

struct RegistryBackend<'a>(&'a Store);

impl SystemIconTransaction for RegistryBackend<'_> {
    fn read(&self, icon: SystemIcon) -> io::Result<SystemIconValue> {
        read_clsid_value(icon)
    }

    fn write(&self, icon: SystemIcon, value: &SystemIconValue) -> io::Result<()> {
        write_clsid_value(icon, value)
    }

    fn save(&self, records: &SystemIconRecords) -> io::Result<()> {
        self.0.save(records).map_err(|error| {
            io::Error::other(format!("Không lưu được mốc biểu tượng hệ thống. {error}"))
        })
    }
}

pub(super) fn read_entries() -> io::Result<Vec<SystemEntry>> {
    let store = Store::open()?;
    let records = store.load()?;
    Ok(build_entries(&records))
}

pub(super) fn apply(icon: SystemIcon, ico_path: &Path) -> io::Result<(Vec<SystemEntry>, String)> {
    let validated = validate_icon(ico_path)?;
    let path_str = validated
        .to_str()
        .ok_or_else(|| io::Error::other("Đường dẫn tệp ICO không hợp lệ."))?;
    let store = Store::open()?;
    let mut records = store.load()?;
    let backend = RegistryBackend(&store);
    let result = apply_system_icon(&backend, &mut records, icon, path_str);
    let latest = store.load()?;
    match result {
        Ok(()) => {
            notify_icons_changed();
            Ok((
                build_entries(&latest),
                format!(
                    "Đã đổi biểu tượng {} và yêu cầu Explorer làm mới.",
                    icon.label()
                ),
            ))
        }
        Err(error) => Err(map_error(error)),
    }
}

pub(super) fn restore(icon: SystemIcon) -> io::Result<(Vec<SystemEntry>, String)> {
    let store = Store::open()?;
    let mut records = store.load()?;
    let backend = RegistryBackend(&store);
    let result = restore_system_icon(&backend, &mut records, icon, false);
    match result {
        Ok(()) => {
            notify_icons_changed();
            let latest = store.load()?;
            Ok((
                build_entries(&latest),
                format!("Đã khôi phục biểu tượng gốc cho {}.", icon.label()),
            ))
        }
        Err(error) => Err(map_error(error)),
    }
}

pub(super) fn restore_all() -> io::Result<(Vec<SystemEntry>, String, bool)> {
    let store = Store::open()?;
    let mut records = store.load()?;
    let backend = RegistryBackend(&store);
    let mut attempted = 0usize;
    let mut restored = 0usize;
    let mut failures = Vec::new();
    for icon in SystemIcon::ALL {
        if records[icon as usize].is_none() {
            continue;
        }
        attempted += 1;
        match restore_system_icon(&backend, &mut records, icon, false) {
            Ok(()) => restored += 1,
            Err(error) => failures.push(format!("{}: {}", icon.label(), map_error(error))),
        }
    }
    if restored > 0 {
        notify_icons_changed();
    }
    let latest = store.load()?;
    let summary = if attempted == 0 {
        "Chưa có biểu tượng hệ thống nào đang lưu mốc.".into()
    } else if failures.is_empty() {
        format!("Đã khôi phục tất cả {restored} biểu tượng hệ thống về mặc định gốc.")
    } else {
        format!(
            "Đã khôi phục {restored}/{attempted} biểu tượng hệ thống. Lỗi: {}",
            failures.join("; ")
        )
    };
    Ok((build_entries(&latest), summary, !failures.is_empty()))
}

fn build_entries(records: &SystemIconRecords) -> Vec<SystemEntry> {
    SystemIcon::ALL
        .into_iter()
        .map(|icon| {
            let current = read_clsid_value(icon).ok().flatten();
            let record = records[icon as usize].as_ref();
            let status = match record {
                None => SystemStatus::Default,
                Some(rec) if system_icon_conflicts(rec, &current) => SystemStatus::Conflict,
                Some(rec) if rec.pending => SystemStatus::Pending,
                Some(_) => SystemStatus::Applied,
            };
            SystemEntry {
                icon,
                current: current.map(|v| v.value),
                status,
                can_restore: record.is_some(),
            }
        })
        .collect()
}

fn map_error(error: SystemIconError) -> io::Error {
    match error {
        SystemIconError::Io(err) => err,
        SystemIconError::Conflict => io::Error::other(
            "Khóa DefaultIcon đã đổi bên ngoài ứng dụng. Mốc được giữ nguyên để kiểm tra.",
        ),
        SystemIconError::Verification => io::Error::other(
            "Đọc lại DefaultIcon không khớp giá trị vừa ghi. Mốc vẫn còn để khôi phục.",
        ),
    }
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Mốc khôi phục biểu tượng hệ thống không hợp lệ.",
    )
}

fn encode_opt(out: &mut Vec<u8>, value: &SystemIconValue) {
    match value {
        None => out.push(0),
        Some(reg) => {
            out.push(if reg.expanded { 2 } else { 1 });
            let bytes = reg.value.as_bytes();
            out.extend((bytes.len() as u32).to_le_bytes());
            out.extend_from_slice(bytes);
        }
    }
}

fn encode(records: &SystemIconRecords) -> Vec<u8> {
    let mut out = b"CWSI1".to_vec();
    for record in records {
        match record {
            None => out.push(0),
            Some(rec) => {
                out.push(if rec.pending { 2 } else { 1 });
                encode_opt(&mut out, &rec.original);
                encode_opt(&mut out, &rec.previous);
                encode_opt(&mut out, &rec.intended);
            }
        }
    }
    out
}

fn read_byte(cur: &mut Cursor<&[u8]>) -> io::Result<u8> {
    let mut buf = [0u8; 1];
    cur.read_exact(&mut buf).map_err(|_| invalid())?;
    Ok(buf[0])
}

fn read_opt(cur: &mut Cursor<&[u8]>) -> io::Result<SystemIconValue> {
    match read_byte(cur)? {
        0 => Ok(None),
        tag @ (1 | 2) => {
            let mut len_buf = [0u8; 4];
            cur.read_exact(&mut len_buf).map_err(|_| invalid())?;
            let len = u32::from_le_bytes(len_buf) as usize;
            if len > 4096 {
                return Err(invalid());
            }
            let mut buf = vec![0u8; len];
            cur.read_exact(&mut buf).map_err(|_| invalid())?;
            let value = String::from_utf8(buf).map_err(|_| invalid())?;
            Ok(Some(RegIconValue {
                expanded: tag == 2,
                value,
            }))
        }
        _ => Err(invalid()),
    }
}

fn decode(bytes: &[u8]) -> io::Result<SystemIconRecords> {
    let rest = bytes.strip_prefix(b"CWSI1").ok_or_else(invalid)?;
    let mut cur = Cursor::new(rest);
    let mut records: SystemIconRecords = std::array::from_fn(|_| None);
    for slot in records.iter_mut().take(SYSTEM_ICON_COUNT) {
        match read_byte(&mut cur)? {
            0 => *slot = None,
            flag @ (1 | 2) => {
                *slot = Some(SystemIconRecord {
                    original: read_opt(&mut cur)?,
                    previous: read_opt(&mut cur)?,
                    intended: read_opt(&mut cur)?,
                    pending: flag == 2,
                });
            }
            _ => return Err(invalid()),
        }
    }
    if cur.position() != rest.len() as u64 {
        return Err(invalid());
    }
    Ok(records)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cwsi1_store_locks_exclusively_round_trips_and_rejects_corruption() -> io::Result<()> {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("cw-sys-icons-{}-{nonce}", std::process::id()));
        let store = Store::open_in(dir.clone())?;
        assert!(Store::open_in(dir.clone()).is_err());

        let mut records: SystemIconRecords = std::array::from_fn(|_| None);
        records[SystemIcon::ThisPc as usize] = Some(SystemIconRecord {
            original: None,
            previous: None,
            intended: Some(RegIconValue {
                expanded: false,
                value: r"C:\Icons\pc.ico,0".into(),
            }),
            pending: false,
        });
        records[SystemIcon::RecycleBinEmpty as usize] = Some(SystemIconRecord {
            original: Some(RegIconValue {
                expanded: true,
                value: "%SystemRoot%\\System32\\imageres.dll,-55".into(),
            }),
            previous: None,
            intended: Some(RegIconValue {
                expanded: false,
                value: r"C:\Icons\bin.ico,0".into(),
            }),
            pending: true,
        });

        store.save(&records)?;
        assert_eq!(store.load()?, records);

        fs::write(dir.join(FILE), b"BAD!")?;
        assert!(store.load().is_err());

        drop(store);
        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }
}
