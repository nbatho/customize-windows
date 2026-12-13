//! Local profile storage (profiles-v1.txt) and safe cross-module snapshot/apply coordinator.
use std::fs;
use std::io;
use std::path::Path;

use customize_windows_core::clock::ClockConfig;
use customize_windows_core::explorer_settings::Setting as ExplorerSetting;
use customize_windows_core::profiles::{
    MAX_PROFILES, Profile, ProfileAccent, decode_profiles, encode_profiles, make_unique_id,
    validate_name,
};
use customize_windows_core::start_settings::Setting as StartSetting;
use customize_windows_core::taskbar::WindowsBuild;
use customize_windows_core::taskbar_settings::{
    self as taskbar_tx, Setting as TaskbarSetting, Transaction as TaskbarTransaction,
};
use customize_windows_core::theme::{
    Choice as ThemeChoice, Setting as ThemeSetting, Value as ThemeValue,
};
use customize_windows_core::window_manager::Config as WindowManagerConfig;
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::System::SystemInformation::GetLocalTime;

use super::explorer_settings::{self, Job as ExplorerJob};
use super::journal::{open_lock, write_verified};
use super::start_settings::{self, Job as StartJob};
use super::taskbar_settings::{LockedSettings as LockedTaskbar, Settings as TaskbarSettings};
use super::theme::{self, Job as ThemeJob};

const FILE: &str = "profiles-v1.txt";
const LOCK: &str = "profiles.lock";
const MAX_BYTES: usize = 512 * 1024;

pub(super) struct ApplyResult {
    pub applied: usize,
    pub skipped: usize,
    pub warnings: Vec<String>,
    pub window_manager: WindowManagerConfig,
    pub clock: ClockConfig,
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
    clock_config: ClockConfig,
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
    let profile = capture_current(id.clone(), name, build, wm_config, clock_config);
    profiles.push(profile);
    save_in(&dir, &profiles)?;
    Ok((profiles, id))
}

pub(super) fn update_profile(
    id: &str,
    build: Option<WindowsBuild>,
    wm_config: WindowManagerConfig,
    clock_config: ClockConfig,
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
    *slot = capture_current(id.to_string(), name, build, wm_config, clock_config);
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

pub(super) fn capture_current(
    id: String,
    name: String,
    build: Option<WindowsBuild>,
    window_manager: WindowManagerConfig,
    clock: ClockConfig,
) -> Profile {
    let tb_settings = TaskbarSettings::new(build);
    let mut taskbar = Vec::new();
    for setting in TaskbarSetting::ALL {
        if let Ok(value) = tb_settings.read(setting) {
            taskbar.push((setting, value));
        }
    }

    let mut explorer = Vec::new();
    let exp_outcome = explorer_settings::execute(build, ExplorerJob::Read);
    if let Some(view) = exp_outcome.view {
        for setting in ExplorerSetting::ALL {
            if let Some(value) = view.rows[setting as usize].value {
                explorer.push((setting, value));
            }
        }
    }

    let mut start = Vec::new();
    let start_outcome = start_settings::execute(build, StartJob::Read);
    if let Some(view) = start_outcome.view {
        for setting in StartSetting::ALL {
            if let Some(value) = view.rows[setting as usize].value {
                start.push((setting, value));
            }
        }
    }

    let theme_apps_light = theme::read_setting(ThemeSetting::Apps)
        .ok()
        .and_then(|v| match v {
            ThemeValue::Mode(Some(n)) => Some(n != 0),
            _ => None,
        });
    let theme_system_light = theme::read_setting(ThemeSetting::System)
        .ok()
        .and_then(|v| match v {
            ThemeValue::Mode(Some(n)) => Some(n != 0),
            _ => None,
        });
    let theme_title_bar_accent = theme::read_setting(ThemeSetting::TitleBarAccent)
        .ok()
        .and_then(|v| match v {
            ThemeValue::Mode(Some(n)) => Some(n != 0),
            _ => None,
        });
    let theme_accent = theme::read_setting(ThemeSetting::Accent)
        .ok()
        .and_then(|v| match v {
            ThemeValue::Accent(accent) => {
                if accent.is_automatic() {
                    Some(ProfileAccent::Auto)
                } else {
                    accent.selected_rgb().map(ProfileAccent::Rgb)
                }
            }
            _ => None,
        });

    Profile {
        id,
        name,
        updated_at: now_timestamp(),
        taskbar,
        explorer,
        start,
        theme_apps_light,
        theme_system_light,
        theme_title_bar_accent,
        theme_accent,
        window_manager: window_manager.normalized(),
        clock,
    }
}

/// Applies all Windows settings in a profile through each module's checkpoint-first transaction
/// so every modified key is safely recoverable in the Restore Center.
pub(super) fn apply_profile(
    profile: &Profile,
    build: Option<WindowsBuild>,
    theme_locked_by_pack: bool,
) -> ApplyResult {
    let mut applied = 0usize;
    let mut skipped = 0usize;
    let mut warnings = Vec::new();

    // 1. Taskbar settings (via CWT2 checkpoint-first transaction)
    if !profile.taskbar.is_empty() {
        match LockedTaskbar::open(TaskbarSettings::new(build)) {
            Ok((backend, mut records)) => {
                for &(setting, desired) in &profile.taskbar {
                    if !setting.accepts(desired) {
                        skipped += 1;
                        continue;
                    }
                    match backend.read(setting) {
                        Ok(current) if current == desired => {
                            skipped += 1;
                        }
                        Ok(current) => match taskbar_tx::apply(
                            &backend,
                            &mut records,
                            setting,
                            current,
                            desired,
                        ) {
                            Ok(()) => applied += 1,
                            Err(taskbar_tx::Error::Conflict) => {
                                warnings.push(format!(
                                    "Taskbar ({}): bỏ qua do xung đột thay đổi bên ngoài.",
                                    setting.key_name()
                                ));
                            }
                            Err(taskbar_tx::Error::Verification) => {
                                warnings.push(format!(
                                    "Taskbar ({}): đọc lại không khớp sau khi ghi.",
                                    setting.key_name()
                                ));
                            }
                            Err(taskbar_tx::Error::Io(err)) => {
                                warnings.push(format!("Taskbar ({}): {err}", setting.key_name()));
                            }
                        },
                        Err(_) => skipped += 1,
                    }
                }
            }
            Err(err) => warnings.push(format!("Không mở được mốc Taskbar: {err}")),
        }
    }

    // 2. File Explorer HKCU settings (via CWE1 checkpoint-first transaction)
    if !profile.explorer.is_empty() {
        let read_out = explorer_settings::execute(build, ExplorerJob::Read);
        if let Some(view) = read_out.view {
            let mut changes = Vec::new();
            for &(setting, desired) in &profile.explorer {
                if !setting.accepts(desired) {
                    skipped += 1;
                    continue;
                }
                if let Some(current) = view.rows[setting as usize].value {
                    if current != desired {
                        changes.push((setting, current, desired));
                    } else {
                        skipped += 1;
                    }
                } else {
                    skipped += 1;
                }
            }
            if !changes.is_empty() {
                let count = changes.len();
                let res = explorer_settings::execute(build, ExplorerJob::Apply(changes));
                if res.failed {
                    warnings.push(format!("File Explorer: {}", res.message));
                } else {
                    applied += count;
                }
            }
        }
    }

    // 3. Menu Start HKCU settings (via CWS1 checkpoint-first transaction)
    if !profile.start.is_empty() {
        let read_out = start_settings::execute(build, StartJob::Read);
        if let Some(view) = read_out.view {
            let mut changes = Vec::new();
            for &(setting, desired) in &profile.start {
                if !setting.accepts(desired) {
                    skipped += 1;
                    continue;
                }
                if let Some(current) = view.rows[setting as usize].value {
                    if current != desired {
                        changes.push((setting, current, desired));
                    } else {
                        skipped += 1;
                    }
                } else {
                    skipped += 1;
                }
            }
            if !changes.is_empty() {
                let count = changes.len();
                let res = start_settings::execute(build, StartJob::Apply(changes));
                if res.failed {
                    warnings.push(format!("Menu Start: {}", res.message));
                } else {
                    applied += count;
                }
            }
        }
    }

    // 4. Windows Theme settings (via CWH2 checkpoint-first transaction)
    if theme_locked_by_pack {
        if profile.theme_apps_light.is_some()
            || profile.theme_system_light.is_some()
            || profile.theme_title_bar_accent.is_some()
            || profile.theme_accent.is_some()
        {
            warnings.push(
                "Chủ đề Windows: bỏ qua vì gói .theme đang bật (khôi phục gói .theme trước)."
                    .into(),
            );
        }
    } else if theme::supported(build) {
        let mode_items = [
            (ThemeSetting::Apps, profile.theme_apps_light),
            (ThemeSetting::System, profile.theme_system_light),
            (ThemeSetting::TitleBarAccent, profile.theme_title_bar_accent),
        ];
        for (setting, desired) in mode_items {
            let Some(light) = desired else {
                continue;
            };
            let Ok(current) = theme::read_setting(setting) else {
                skipped += 1;
                continue;
            };
            if current == ThemeValue::Mode(Some(u32::from(light))) {
                skipped += 1;
                continue;
            }
            let out = theme::execute(ThemeJob::Apply(setting, current, ThemeChoice::Light(light)));
            if out.failed {
                warnings.push(format!("{}: {}", setting.label(), out.message));
            } else {
                applied += 1;
            }
        }
        if let Some(target_accent) = profile.theme_accent {
            if let Ok(ThemeValue::Accent(cur)) = theme::read_setting(ThemeSetting::Accent) {
                let already = match target_accent {
                    ProfileAccent::Auto => cur.is_automatic(),
                    ProfileAccent::Rgb(rgb) => {
                        !cur.is_automatic() && cur.selected_rgb() == Some(rgb)
                    }
                };
                if already {
                    skipped += 1;
                } else {
                    let choice = match target_accent {
                        ProfileAccent::Auto => ThemeChoice::AutoAccent,
                        ProfileAccent::Rgb(rgb) => ThemeChoice::Rgb(rgb),
                    };
                    let out = theme::execute(ThemeJob::Apply(
                        ThemeSetting::Accent,
                        ThemeValue::Accent(cur),
                        choice,
                    ));
                    if out.failed {
                        warnings.push(format!("Màu nhấn: {}", out.message));
                    } else {
                        applied += 1;
                    }
                }
            }
        }
    }

    ApplyResult {
        applied,
        skipped,
        warnings,
        window_manager: profile.window_manager.clone(),
        clock: profile.clock,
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
            explorer: vec![],
            start: vec![],
            theme_apps_light: Some(false),
            theme_system_light: Some(false),
            theme_title_bar_accent: Some(true),
            theme_accent: Some(ProfileAccent::Auto),
            window_manager: WindowManagerConfig::default().normalized(),
            clock: ClockConfig::default(),
        }];
        save_in(&dir, &sample)?;
        assert_eq!(load_in(&dir)?, sample);

        fs::write(dir.join(FILE), "BROKEN_DATA")?;
        assert!(load_in(&dir).is_err());

        let _ = fs::remove_dir_all(&dir);
        Ok(())
    }
}
