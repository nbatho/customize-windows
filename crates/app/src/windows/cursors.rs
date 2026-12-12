//! Win32 Mouse Cursors Registry adapter (HKCU\Control Panel\Cursors) and restore journal.
use std::array::from_fn;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::mem::size_of;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use customize_windows_core::cursors::{
    self as transaction, Error, ROLE_COUNT, Record, Role, Scheme, Snapshot, Transaction,
    validate_cursor_bytes, validate_cursor_path,
};
use customize_windows_core::taskbar::WindowsBuild;
use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS,
};
use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, REG_EXPAND_SZ, REG_SZ, RRF_NOEXPAND,
    RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ, RegCloseKey, RegDeleteKeyValueW, RegEnumValueW,
    RegGetValueW, RegOpenKeyExW, RegSetKeyValueW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SPI_SETCURSORS, SPIF_SENDCHANGE, SystemParametersInfoW,
};
use windows_sys::w;

use super::journal::{directory, write_verified};
use super::taskbar_settings::registry_result;

const DRIVE_REMOTE: u32 = 4;
const CURSORS_KEY: *const u16 = w!("Control Panel\\Cursors");
const USER_SCHEMES_KEY: *const u16 = w!("Control Panel\\Cursors\\Schemes");
const SYSTEM_SCHEMES_KEY: *const u16 =
    w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Control Panel\\Cursors\\Schemes");
const FILE: &str = "cursors-restore-v1.bin";
const LOCK: &str = "cursors-restore.lock";

pub(super) fn supported(build: Option<WindowsBuild>) -> bool {
    build.is_some_and(WindowsBuild::is_lab_target) && super::native_x64().unwrap_or(false)
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain([0]).collect()
}

fn read_reg_string(root: HKEY, subkey: *const u16, name: *const u16) -> io::Result<Option<String>> {
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
    let mut bytes = 0u32;
    // SAFETY: subkey and optional name are NUL-terminated UTF-16 pointers.
    // Querying with a null buffer only writes the required byte length.
    let status = unsafe {
        RegGetValueW(
            root,
            subkey,
            name,
            flags,
            null_mut(),
            null_mut(),
            &mut bytes,
        )
    };
    if matches!(status, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
        return Ok(None);
    }
    registry_result(status)?;
    if bytes == 0 {
        return Ok(Some(String::new()));
    }
    let mut buffer = vec![0u16; (bytes as usize).div_ceil(size_of::<u16>())];
    // SAFETY: buffer has the exact capacity reported by the size query.
    let status = unsafe {
        RegGetValueW(
            root,
            subkey,
            name,
            flags,
            null_mut(),
            buffer.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if matches!(status, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
        return Ok(None);
    }
    registry_result(status)?;
    let len = buffer
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(buffer.len());
    Ok(Some(String::from_utf16_lossy(&buffer[..len])))
}

fn write_reg_string(
    subkey: *const u16,
    name: *const u16,
    value: Option<&str>,
    expandable: bool,
) -> io::Result<()> {
    // SAFETY: subkey and name are NUL-terminated UTF-16 pointers; when writing,
    // the encoded UTF-16 slice includes its NUL terminator and exact byte size.
    let status = unsafe {
        match value {
            None => {
                return match RegDeleteKeyValueW(HKEY_CURRENT_USER, subkey, name) {
                    ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(()),
                    status => registry_result(status),
                };
            }
            Some(text) => {
                let encoded = wide(text);
                let kind = if expandable { REG_EXPAND_SZ } else { REG_SZ };
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    subkey,
                    name,
                    kind,
                    encoded.as_ptr().cast(),
                    (encoded.len() * size_of::<u16>()) as u32,
                )
            }
        }
    };
    registry_result(status)
}

pub(super) fn read_snapshot() -> io::Result<Snapshot> {
    let scheme = read_reg_string(HKEY_CURRENT_USER, CURSORS_KEY, null())?;
    let mut paths: [Option<String>; ROLE_COUNT] = from_fn(|_| None);
    for role in Role::ALL {
        let name = wide(role.registry_name());
        paths[role as usize] = read_reg_string(HKEY_CURRENT_USER, CURSORS_KEY, name.as_ptr())?;
    }
    Ok(Snapshot { scheme, paths })
}

pub(super) fn write_snapshot(target: &Snapshot) -> io::Result<()> {
    write_reg_string(CURSORS_KEY, null(), target.scheme.as_deref(), false)?;
    for role in Role::ALL {
        let name = wide(role.registry_name());
        write_reg_string(
            CURSORS_KEY,
            name.as_ptr(),
            target.paths[role as usize].as_deref(),
            true,
        )?;
    }
    // SAFETY: SPI_SETCURSORS reloads the current user's cursors from HKCU\Control Panel\Cursors
    // and broadcasts WM_SETTINGCHANGE when SPIF_SENDCHANGE is set.
    if unsafe { SystemParametersInfoW(SPI_SETCURSORS, 0, null_mut(), SPIF_SENDCHANGE) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn expand_env(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(start) = rest.find('%') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        let Some(end) = after.find('%') else {
            out.push_str(&rest[start..]);
            return out;
        };
        let key = &after[..end];
        if !key.is_empty()
            && let Ok(value) = std::env::var(key)
        {
            out.push_str(&value);
        } else {
            out.push('%');
            out.push_str(key);
            out.push('%');
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

pub(super) fn validate_local_cursor_file(raw: &str) -> io::Result<()> {
    if raw.is_empty() {
        return Ok(());
    }
    let expanded = if raw.contains('%') {
        expand_env(raw)
    } else {
        raw.to_string()
    };
    validate_cursor_path(&expanded)
        .map_err(|reason| io::Error::new(io::ErrorKind::InvalidInput, reason))?;
    if expanded.len() >= 3 && expanded.as_bytes()[1] == b':' {
        let root = wide(&format!("{}\\", &expanded[..2]));
        // SAFETY: root is a NUL-terminated drive root string ("C:\").
        if unsafe { GetDriveTypeW(root.as_ptr()) } == DRIVE_REMOTE {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Không dùng tệp con trỏ trên ổ đĩa mạng.",
            ));
        }
    }
    let bytes = fs::read(&expanded).map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("Không đọc được tệp con trỏ \"{expanded}\": {error}"),
        )
    })?;
    validate_cursor_bytes(&expanded, &bytes)
        .map_err(|reason| io::Error::new(io::ErrorKind::InvalidData, reason))
}

fn read_schemes_from(root: HKEY, subkey: *const u16, output: &mut Vec<Scheme>) {
    let mut handle: HKEY = null_mut();
    // SAFETY: subkey is static UTF-16; handle is closed via RegCloseKey before returning.
    if unsafe { RegOpenKeyExW(root, subkey, 0, KEY_READ, &mut handle) } != ERROR_SUCCESS {
        return;
    }
    let mut index = 0u32;
    loop {
        let mut name_buf = [0u16; 256];
        let mut name_len = name_buf.len() as u32;
        let mut value_type = 0u32;
        let mut data_bytes = 0u32;
        // SAFETY: All output pointers are stack-owned and sized for the first query.
        let status = unsafe {
            RegEnumValueW(
                handle,
                index,
                name_buf.as_mut_ptr(),
                &mut name_len,
                null_mut(),
                &mut value_type,
                null_mut(),
                &mut data_bytes,
            )
        };
        if status == ERROR_NO_MORE_ITEMS {
            break;
        }
        index += 1;
        if status != ERROR_SUCCESS || !matches!(value_type, REG_SZ | REG_EXPAND_SZ) {
            continue;
        }
        let name = String::from_utf16_lossy(&name_buf[..name_len as usize]);
        if name.is_empty()
            || output
                .iter()
                .any(|item| item.name.eq_ignore_ascii_case(&name))
        {
            continue;
        }
        let name_wide = wide(&name);
        if let Ok(Some(raw)) = read_reg_string(root, subkey, name_wide.as_ptr()) {
            output.push(Scheme::parse(name, &raw));
        }
    }
    // SAFETY: handle was opened by RegOpenKeyExW above.
    unsafe { RegCloseKey(handle) };
}

pub(super) fn list_schemes() -> Vec<Scheme> {
    let mut schemes = vec![Scheme {
        name: "Mặc định Windows".into(),
        paths: from_fn(|_| String::new()),
    }];
    read_schemes_from(HKEY_CURRENT_USER, USER_SCHEMES_KEY, &mut schemes);
    read_schemes_from(HKEY_LOCAL_MACHINE, SYSTEM_SCHEMES_KEY, &mut schemes);
    schemes
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Mốc khôi phục con trỏ chuột không hợp lệ.",
    )
}

fn push_opt_str(out: &mut Vec<u8>, value: Option<&str>) {
    match value {
        None => out.push(0),
        Some(text) => {
            out.push(1);
            let bytes = text.as_bytes();
            out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            out.extend_from_slice(bytes);
        }
    }
}

fn take_opt_str(cursor: &mut &[u8]) -> io::Result<Option<String>> {
    let (&tag, rest) = cursor.split_first().ok_or_else(invalid)?;
    *cursor = rest;
    match tag {
        0 => Ok(None),
        1 => {
            if cursor.len() < 4 {
                return Err(invalid());
            }
            let len = u32::from_le_bytes([cursor[0], cursor[1], cursor[2], cursor[3]]) as usize;
            *cursor = &cursor[4..];
            if cursor.len() < len {
                return Err(invalid());
            }
            let text = std::str::from_utf8(&cursor[..len])
                .map_err(|_| invalid())?
                .to_string();
            *cursor = &cursor[len..];
            Ok(Some(text))
        }
        _ => Err(invalid()),
    }
}

fn encode_snapshot(out: &mut Vec<u8>, snapshot: &Snapshot) {
    push_opt_str(out, snapshot.scheme.as_deref());
    for entry in &snapshot.paths {
        push_opt_str(out, entry.as_deref());
    }
}

fn decode_snapshot(cursor: &mut &[u8]) -> io::Result<Snapshot> {
    let scheme = take_opt_str(cursor)?;
    let mut paths: [Option<String>; ROLE_COUNT] = from_fn(|_| None);
    for entry in &mut paths {
        *entry = take_opt_str(cursor)?;
    }
    Ok(Snapshot { scheme, paths })
}

fn encode_record(record: &Record) -> Vec<u8> {
    let mut out = Vec::with_capacity(512);
    out.extend_from_slice(b"CWC1");
    out.push(if record.pending { 2 } else { 1 });
    encode_snapshot(&mut out, &record.original);
    encode_snapshot(&mut out, &record.previous);
    encode_snapshot(&mut out, &record.intended);
    out
}

fn decode_record(bytes: &[u8]) -> io::Result<Record> {
    if bytes.get(..4) != Some(b"CWC1") || bytes.len() < 5 {
        return Err(invalid());
    }
    let pending = match bytes[4] {
        1 => false,
        2 => true,
        _ => return Err(invalid()),
    };
    let mut cursor = &bytes[5..];
    let original = decode_snapshot(&mut cursor)?;
    let previous = decode_snapshot(&mut cursor)?;
    let intended = decode_snapshot(&mut cursor)?;
    if !cursor.is_empty() {
        return Err(invalid());
    }
    Ok(Record {
        original,
        previous,
        intended,
        pending,
    })
}

fn read_record(path: &Path) -> io::Result<Option<Record>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(decode_record(&bytes)?)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

struct LockedCursors {
    path: PathBuf,
    _lock: File,
}

impl LockedCursors {
    fn open() -> io::Result<(Self, Option<Record>)> {
        let folder = directory()?;
        fs::create_dir_all(&folder)?;
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(folder.join(LOCK))?;
        let path = folder.join(FILE);
        let record = read_record(&path)?;
        Ok((Self { path, _lock: lock }, record))
    }
}

impl Transaction for LockedCursors {
    fn read(&self) -> io::Result<Snapshot> {
        read_snapshot()
    }

    fn write(&self, target: &Snapshot) -> io::Result<()> {
        write_snapshot(target)
    }

    fn save(&self, record: Option<&Record>) -> io::Result<()> {
        match record {
            None => match fs::remove_file(&self.path) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(error),
            },
            Some(record) => write_verified(&self.path, &encode_record(record)),
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct View {
    pub current: Snapshot,
    pub schemes: Vec<Scheme>,
    pub restore: bool,
    pub pending: bool,
    pub conflict: bool,
}

#[derive(Clone, Debug)]
pub(super) enum Conflict {
    Apply {
        observed: Box<Snapshot>,
        desired: Box<Snapshot>,
    },
    Restore {
        observed: Box<Snapshot>,
    },
}

pub(super) enum Job {
    Read,
    Apply(Snapshot, Snapshot),
    ApplyConfirmed(Snapshot, Snapshot),
    Restore,
    RestoreConfirmed(Snapshot),
}

pub(super) struct Outcome {
    pub view: Option<View>,
    pub message: String,
    pub failed: bool,
    pub conflict: Option<Conflict>,
}

fn build_view(record: &Option<Record>) -> io::Result<View> {
    let current = read_snapshot()?;
    let schemes = list_schemes();
    Ok(View {
        restore: record.is_some(),
        pending: record.as_ref().is_some_and(|item| item.pending),
        conflict: record.as_ref().is_some_and(|item| item.conflicts(&current)),
        current,
        schemes,
    })
}

pub(super) fn execute(job: Job) -> Outcome {
    if matches!(job, Job::Read) {
        let record = match directory().and_then(|dir| read_record(&dir.join(FILE))) {
            Ok(record) => record,
            Err(error) => {
                return Outcome {
                    view: None,
                    message: error.to_string(),
                    failed: true,
                    conflict: None,
                };
            }
        };
        return match build_view(&record) {
            Ok(view) => Outcome {
                view: Some(view),
                message: String::new(),
                failed: false,
                conflict: None,
            },
            Err(error) => Outcome {
                view: None,
                message: format!("Không đọc được cài đặt con trỏ chuột: {error}"),
                failed: true,
                conflict: None,
            },
        };
    }

    let (locked, mut record) = match LockedCursors::open() {
        Ok(opened) => opened,
        Err(error) => {
            return Outcome {
                view: None,
                message: format!("Không khóa được mốc khôi phục con trỏ: {error}"),
                failed: true,
                conflict: None,
            };
        }
    };

    let result = match job {
        Job::Read => unreachable!(),
        Job::Apply(shown, desired) => {
            for role in Role::ALL {
                if let Err(error) = validate_local_cursor_file(desired.role_path(role)) {
                    return Outcome {
                        view: build_view(&record).ok(),
                        message: format!("{}: {error}", role.label()),
                        failed: true,
                        conflict: None,
                    };
                }
            }
            match transaction::apply(&locked, &mut record, &shown, desired.clone()) {
                Ok(()) => Ok("Đã áp dụng bộ con trỏ chuột mới.".to_string()),
                Err(Error::Conflict(observed)) => {
                    return Outcome {
                        view: build_view(&record).ok(),
                        message: "Con trỏ chuột đã thay đổi bên ngoài. Xác nhận trước khi ghi đè."
                            .into(),
                        failed: true,
                        conflict: Some(Conflict::Apply {
                            observed,
                            desired: Box::new(desired),
                        }),
                    };
                }
                Err(error) => Err(error),
            }
        }
        Job::ApplyConfirmed(expected, desired) => {
            for role in Role::ALL {
                if let Err(error) = validate_local_cursor_file(desired.role_path(role)) {
                    return Outcome {
                        view: build_view(&record).ok(),
                        message: format!("{}: {error}", role.label()),
                        failed: true,
                        conflict: None,
                    };
                }
            }
            transaction::apply_confirmed(&locked, &mut record, &expected, desired)
                .map(|()| "Đã áp dụng bộ con trỏ chuột mới.".to_string())
        }
        Job::Restore => match transaction::restore(&locked, &mut record) {
            Ok(()) => Ok("Đã khôi phục con trỏ chuột về mốc ban đầu.".to_string()),
            Err(Error::Conflict(observed)) => {
                return Outcome {
                    view: build_view(&record).ok(),
                    message: "Con trỏ chuột đã thay đổi bên ngoài. Xác nhận trước khi khôi phục."
                        .into(),
                    failed: true,
                    conflict: Some(Conflict::Restore { observed }),
                };
            }
            Err(error) => Err(error),
        },
        Job::RestoreConfirmed(expected) => {
            transaction::restore_confirmed(&locked, &mut record, &expected)
                .map(|()| "Đã khôi phục con trỏ chuột về mốc ban đầu.".to_string())
        }
    };

    match result {
        Ok(message) => Outcome {
            view: build_view(&record).ok(),
            message,
            failed: false,
            conflict: None,
        },
        Err(error) => Outcome {
            view: build_view(&record).ok(),
            message: error.to_string(),
            failed: true,
            conflict: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cwc1_round_trips_missing_empty_and_custom_paths_and_rejects_corruption() {
        let mut original = Snapshot {
            scheme: None,
            ..Default::default()
        };
        original.paths[Role::Arrow as usize] = Some(String::new());
        original.paths[Role::Hand as usize] = Some("%SystemRoot%\\cursors\\aero_link.cur".into());

        let intended = original.with_role(Role::Arrow, "C:\\Cursors\\custom.cur".into());
        let record = Record {
            original: original.clone(),
            previous: original,
            intended,
            pending: true,
        };
        let encoded = encode_record(&record);
        assert_eq!(decode_record(&encoded).unwrap(), record);

        let mut bad = encoded.clone();
        bad[0] = b'Z';
        assert!(decode_record(&bad).is_err());

        let mut truncated = encoded;
        truncated.pop();
        assert!(decode_record(&truncated).is_err());
    }
}
