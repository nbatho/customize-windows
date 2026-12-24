//! Local profile storage (profiles-v1.txt) and safe cross-module snapshot/apply coordinator.
use std::fs;
use std::io;
use std::path::Path;

use customize_windows_core::profiles::{
    MAX_PROFILES, Profile, decode_profiles, encode_profiles, make_unique_id, validate_name,
};
use customize_windows_core::taskbar::WindowsBuild;
use customize_windows_core::taskbar_settings::{
    self as taskbar_tx, Setting as TaskbarSetting, Transaction as TaskbarTransaction,
};
use customize_windows_core::window_manager::Config as WindowManagerConfig;
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

use super::journal::{open_lock, write_verified};
use super::taskbar_settings::{LockedSettings as LockedTaskbar, Settings as TaskbarSettings};

const FILE: &str = "profiles-v1.txt";
const LOCK: &str = "profiles.lock";
const MAX_BYTES: usize = 512 * 1024;

pub(super) struct ApplyResult {
    pub applied: usize,
    pub skipped: usize,
    pub warnings: Vec<String>,
    pub window_manager: WindowManagerConfig,
}

fn now_timestamp() -> String {
    let mut st = SYSTEMTIME::default();
    // SAFETY: GetLocalTime writes into the stack-allocated SYSTEMTIME synchronously.
    unsafe { GetLocalTime(&mut st) };
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}",
        st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute
    )
}

fn load_in(dir: &Path) -> io::Result<Vec<Profile>> {
    let path = dir.join(FILE);
    match fs::read_to_string(&path) {
        Ok(text) if text.len() <= MAX_BYTES => decode_profiles(&text),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Tệp hồ sơ cá nhân vượt quá giới hạn dung lượng.",
        )),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

fn save_in(dir: &Path, profiles: &[Profile]) -> io::Result<()> {
    fs::create_dir_all(dir)?;
    let normalized: Vec<Profile> = profiles
        .iter()
        .map(|p| Profile {
            window_manager: p.window_manager.clone().normalized(),
            ..p.clone()
        })
        .collect();
    let encoded = encode_profiles(&normalized);
    if encoded.len() > MAX_BYTES || decode_profiles(&encoded)? != normalized {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Không thể xác minh dữ liệu hồ sơ cá nhân trước khi lưu.",
        ));
    }
    write_verified(&dir.join(FILE), encoded.as_bytes())
}

pub(super) fn load_profiles() -> io::Result<Vec<Profile>> {
    let (dir, _lock) = open_lock(LOCK)?;
    load_in(&dir)
}

pub(super) fn save_new_profile(
    raw_name: &str,
    build: Option<WindowsBuild>,
    wm_config: WindowManagerConfig,
) -> io::Result<(Vec<Profile>, String)> {
    let name =
        validate_name(raw_name).map_err(|msg| io::Error::new(io::ErrorKind::InvalidInput, msg))?;
    let (dir, _lock) = open_lock(LOCK)?;
    let mut profiles = load_in(&dir)?;
    if profiles.len() >= MAX_PROFILES {
        return Err(io::Error::other(
            "Đã đạt giới hạn 24 hồ sơ cá nhân cục bộ. Hãy xóa bớt hoặc cập nhật hồ sơ có sẵn.",
        ));
    }
    let id = make_unique_id(&name, &profiles);
    let profile = capture_current(id.clone(), name, build, wm_config, &[])?;
    profiles.push(profile);
    save_in(&dir, &profiles)?;
    Ok((profiles, id))
}

pub(super) fn update_profile(
    id: &str,
    build: Option<WindowsBuild>,
    wm_config: WindowManagerConfig,
) -> io::Result<Vec<Profile>> {
    let (dir, _lock) = open_lock(LOCK)?;
    let mut profiles = load_in(&dir)?;
    let Some(slot) = profiles.iter_mut().find(|p| p.id == id) else {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "Không tìm thấy hồ sơ cần cập nhật.",
        ));
    };
    let name = slot.name.clone();
    *slot = capture_current(id.to_string(), name, build, wm_config, &slot.taskbar)?;
    save_in(&dir, &profiles)?;
    Ok(profiles)
}

pub(super) fn delete_profile(id: &str) -> io::Result<Vec<Profile>> {
    let (dir, _lock) = open_lock(LOCK)?;
    let mut profiles = load_in(&dir)?;
    let before = profiles.len();
    profiles.retain(|p| p.id != id);
    if profiles.len() == before {
        return Err(io::Error::new(
            io::ErrorKind::NotFound,
            "Không tìm thấy hồ sơ cần xóa.",
        ));
    }
    save_in(&dir, &profiles)?;
    Ok(profiles)
}

fn capture_current(
    id: String,
    name: String,
    build: Option<WindowsBuild>,
    window_manager: WindowManagerConfig,
    previous: &[(TaskbarSetting, taskbar_tx::Value)],
) -> io::Result<Profile> {
    // Serialize with adaptive auto-hide. Its temporary state must never become a profile default.
    let (backend, _) = LockedTaskbar::open(TaskbarSettings::new(build))?;
    let mut taskbar = Vec::new();
    for setting in TaskbarSetting::ALL {
        match backend.read(setting) {
            Ok(value) if setting.accepts(value) => taskbar.push((setting, value)),
            Err(err) if err.kind() != io::ErrorKind::Unsupported => {
                return Err(io::Error::new(
                    err.kind(),
                    format!(
                        "Không thể lưu hồ sơ. Taskbar ({}): {err}",
                        setting.key_name()
                    ),
                ));
            }
            _ => {
                // Preserve a previously captured choice when policy or build support changes.
                if let Some(entry) = previous.iter().find(|(key, _)| *key == setting) {
                    taskbar.push(*entry);
                }
            }
        }
    }

    Ok(Profile {
        id,
        name,
        updated_at: now_timestamp(),
        taskbar,
        window_manager: window_manager.normalized(),
    })
}

/// Applies all Windows settings in a profile through each module's checkpoint-first transaction
/// so every modified key is safely recoverable in the Restore Center.
pub(super) fn apply_profile(profile: &Profile, build: Option<WindowsBuild>) -> ApplyResult {
    let mut result = ApplyResult {
        applied: 0,
        skipped: 0,
        warnings: Vec::new(),
        window_manager: profile.window_manager.clone(),
    };
    if !profile.taskbar.is_empty() {
        match LockedTaskbar::open(TaskbarSettings::new(build)) {
            Ok((backend, mut records)) => {
                apply_taskbar(profile, &backend, &mut records, &mut result)
            }
            Err(err) => result
                .warnings
                .push(format!("Không mở được mốc Taskbar: {err}")),
        }
    }
    result
}

fn apply_taskbar(
    profile: &Profile,
    backend: &impl TaskbarTransaction,
    records: &mut taskbar_tx::Records,
    result: &mut ApplyResult,
) {
    for &(setting, desired) in &profile.taskbar {
        let key = setting.key_name();
        if !setting.accepts(desired) {
            result
                .warnings
                .push(format!("Taskbar ({key}): giá trị chưa được hỗ trợ."));
            continue;
        }
        let current = match backend.read(setting) {
            Ok(value) => value,
            Err(err) => {
                result.warnings.push(format!("Taskbar ({key}): {err}"));
                continue;
            }
        };
        // A previous crash can leave a pending record even when the value already matches.
        if current == desired
            && records[setting as usize]
                .is_none_or(|record| !record.pending && record.intended == current)
        {
            result.skipped += 1;
            continue;
        }
        match taskbar_tx::apply(backend, records, setting, current, desired) {
            Ok(()) if current == desired => result.skipped += 1,
            Ok(()) => result.applied += 1,
            Err(error) => {
                let reason = match error {
                    taskbar_tx::Error::Conflict => "xung đột thay đổi bên ngoài.".into(),
                    taskbar_tx::Error::Verification => "đọc lại không khớp sau khi ghi.".into(),
                    taskbar_tx::Error::Io(err) => err.to_string(),
                };
                result.warnings.push(format!("Taskbar ({key}): {reason}"));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_store_round_trips_and_rejects_corruption() -> io::Result<()> {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir =
            std::env::temp_dir().join(format!("cw-profiles-store-{}-{nonce}", std::process::id()));
        let sample = vec![Profile {
            id: "demo".into(),
            name: "Chế độ Demo".into(),
            updated_at: "2026-12-13 11:00".into(),
            taskbar: vec![(
                TaskbarSetting::AutoHide,
                customize_windows_core::taskbar_settings::Value::On,
            )],
            window_manager: WindowManagerConfig::default().normalized(),
        }];
        save_in(&dir, &sample)?;
        assert_eq!(load_in(&dir)?, sample);

        fs::write(dir.join(FILE), "BROKEN_DATA")?;
        assert!(load_in(&dir).is_err());

        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }

    #[test]
    fn profile_resumes_interrupted_write_and_reports_partial_failure() {
        use std::cell::Cell;
        use taskbar_tx::{Record, Setting::*, Value::*};
        struct Backend(Cell<taskbar_tx::Records>);
        impl TaskbarTransaction for Backend {
            fn read(&self, setting: TaskbarSetting) -> io::Result<taskbar_tx::Value> {
                match setting {
                    AutoHide => Err(io::Error::other("temporary auto-hide")),
                    Search => Ok(Number(2)),
                    Alignment => Ok(Number(0)),
                    _ => panic!("unexpected read"),
                }
            }
            fn write(&self, setting: TaskbarSetting, _: taskbar_tx::Value) -> io::Result<()> {
                assert_eq!(setting, Alignment);
                assert!(self.0.get()[setting as usize].unwrap().pending);
                Ok(()) // Simulate Windows accepting the request without changing the value.
            }
            fn save(&self, records: &taskbar_tx::Records) -> io::Result<()> {
                self.0.set(*records);
                Ok(())
            }
        }
        let mut records = [None; taskbar_tx::SETTING_COUNT];
        records[Search as usize] = Some(Record {
            original: Missing,
            previous: Number(1),
            intended: Number(2),
            pending: true,
        });
        let backend = Backend(Cell::new(records));
        let profile = Profile {
            id: "a".into(),
            name: "A".into(),
            updated_at: String::new(),
            taskbar: vec![
                (AutoHide, Off),
                (Alignment, Number(1)),
                (Widgets, Number(9)),
                (Search, Number(2)),
            ],
            window_manager: WindowManagerConfig::default(),
        };
        let mut result = ApplyResult {
            applied: 0,
            skipped: 0,
            warnings: Vec::new(),
            window_manager: profile.window_manager.clone(),
        };
        apply_taskbar(&profile, &backend, &mut records, &mut result);
        assert_eq!(
            (result.applied, result.skipped, result.warnings.len()),
            (0, 1, 3)
        );
        assert_eq!(backend.0.get(), records);
        assert!(records[Alignment as usize].unwrap().pending);
        let search = records[Search as usize].unwrap();
        assert!(!search.pending);
        assert_eq!(search.original, Missing);
    }
}
