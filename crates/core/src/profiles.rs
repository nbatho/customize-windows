//! Local configuration profiles capturing safe personalization settings across modules.
use std::io;

use crate::explorer_settings::{Setting as ExplorerSetting, Value as ExplorerValue};
use crate::setting_tx::Value as TxValue;
use crate::taskbar_settings::{Setting as TaskbarSetting, Value as TaskbarValue};
use crate::window_manager::Config as WindowManagerConfig;

pub const MAX_PROFILES: usize = 24;
pub const MAX_NAME_CHARS: usize = 48;

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub updated_at: String,
    pub taskbar: Vec<(TaskbarSetting, TaskbarValue)>,
    pub explorer: Vec<(ExplorerSetting, ExplorerValue)>,
    pub window_manager: WindowManagerConfig,
}

impl Profile {
    pub fn summary(&self) -> String {
        let mut parts = Vec::new();
        if !self.taskbar.is_empty() {
            parts.push(format!("Taskbar ({})", self.taskbar.len()));
        }
        if !self.explorer.is_empty() {
            parts.push(format!("Explorer ({})", self.explorer.len()));
        }
        parts.push(format!("Cửa sổ {}%", self.window_manager.width_percent));
        parts.join(" · ")
    }
}

pub fn validate_name(input: &str) -> Result<String, &'static str> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Err("Hãy nhập tên hồ sơ (ví dụ: Làm việc, Tập trung).");
    }
    if trimmed.chars().count() > MAX_NAME_CHARS {
        return Err("Tên hồ sơ tối đa 48 ký tự.");
    }
    if trimmed
        .chars()
        .any(|c| c.is_control() || matches!(c, '[' | ']'))
    {
        return Err("Tên hồ sơ không được chứa ký tự điều khiển hoặc dấu ngoặc vuông.");
    }
    Ok(trimmed.to_string())
}

pub fn make_unique_id(name: &str, existing: &[Profile]) -> String {
    let mut base: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .collect();
    while base.contains("--") {
        base = base.replace("--", "-");
    }
    let base = base.trim_matches('-');
    let stem = if base.is_empty() { "profile" } else { base };
    if !existing.iter().any(|p| p.id == stem) {
        return stem.to_string();
    }
    for n in 2..=999 {
        let candidate = format!("{stem}-{n}");
        if !existing.iter().any(|p| p.id == candidate) {
            return candidate;
        }
    }
    format!("profile-{}", existing.len() + 1)
}

const MAGIC: &str = "CWPR1";

fn encode_tx_value(value: TxValue) -> String {
    match value {
        TxValue::Off => "off".into(),
        TxValue::On => "on".into(),
        TxValue::Missing => "missing".into(),
        TxValue::Number(n) => format!("num:{n}"),
    }
}

fn decode_tx_value(raw: &str) -> io::Result<TxValue> {
    match raw {
        "off" => Ok(TxValue::Off),
        "on" => Ok(TxValue::On),
        "missing" => Ok(TxValue::Missing),
        other => other
            .strip_prefix("num:")
            .and_then(|digits| digits.parse::<u32>().ok())
            .map(TxValue::Number)
            .ok_or_else(|| invalid_data("Giá trị cài đặt trong hồ sơ không hợp lệ.")),
    }
}

fn encode_bool(value: bool) -> &'static str {
    if value { "1" } else { "0" }
}

fn decode_bool(raw: &str) -> io::Result<bool> {
    match raw {
        "0" | "false" => Ok(false),
        "1" | "true" => Ok(true),
        _ => Err(invalid_data("Giá trị bật/tắt trong hồ sơ không hợp lệ.")),
    }
}

pub fn encode_profiles(profiles: &[Profile]) -> String {
    let mut lines = vec![MAGIC.to_string()];
    for profile in profiles.iter().take(MAX_PROFILES) {
        lines.push(format!("[profile:{}]", profile.id));
        lines.push(format!("name={}", profile.name));
        lines.push(format!("updated_at={}", profile.updated_at));
        for &(setting, value) in &profile.taskbar {
            lines.push(format!(
                "taskbar.{}={}",
                setting.key_name(),
                encode_tx_value(value)
            ));
        }
        for &(setting, value) in &profile.explorer {
            lines.push(format!(
                "explorer.{}={}",
                setting.key_name(),
                encode_tx_value(value)
            ));
        }
        let wm = profile.window_manager.clone().normalized();
        lines.push(format!(
            "wm.auto_resize_center={}",
            encode_bool(wm.auto_resize_center)
        ));
        lines.push(format!("wm.width_percent={}", wm.width_percent));
        lines.push(format!("wm.height_percent={}", wm.height_percent));
        lines.push(format!("wm.gap_px={}", wm.gap_px));
        lines.push(format!(
            "wm.always_on_top_hotkey={}",
            encode_bool(wm.always_on_top_hotkey)
        ));
        lines.push(format!(
            "wm.smart_maximize_hotkey={}",
            encode_bool(wm.smart_maximize_hotkey)
        ));
        lines.push("wm.exceptions_explicit=1".into());
        for exc in wm.exceptions {
            lines.push(format!("wm.exception={exc}"));
        }
    }
    lines.push(String::new());
    lines.join("\n")
}

pub fn decode_profiles(text: &str) -> io::Result<Vec<Profile>> {
    let mut lines = text.lines();
    if lines.next() != Some(MAGIC) {
        return Err(invalid_data("Định dạng tệp hồ sơ cá nhân không hợp lệ."));
    }
    let mut out = Vec::new();
    let mut current: Option<(Profile, bool)> = None;
    let finalize = |entry: (Profile, bool), out: &mut Vec<Profile>| -> io::Result<()> {
        let (mut prof, saw_explicit) = entry;
        if prof.id.is_empty() || prof.name.is_empty() {
            return Err(invalid_data("Hồ sơ thiếu mã hoặc tên."));
        }
        if !saw_explicit && prof.window_manager.exceptions.is_empty() {
            prof.window_manager = WindowManagerConfig {
                exceptions: WindowManagerConfig::default().exceptions,
                ..prof.window_manager
            };
        }
        prof.window_manager = prof.window_manager.normalized();
        out.push(prof);
        Ok(())
    };

    for raw in lines {
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix("[profile:") {
            if let Some(id) = rest.strip_suffix(']') {
                if let Some(entry) = current.take() {
                    finalize(entry, &mut out)?;
                }
                if out.len() >= MAX_PROFILES {
                    return Err(invalid_data("Số lượng hồ sơ vượt quá giới hạn 24."));
                }
                current = Some((
                    Profile {
                        id: id.trim().to_string(),
                        name: String::new(),
                        updated_at: String::new(),
                        taskbar: Vec::new(),
                        explorer: Vec::new(),
                        window_manager: WindowManagerConfig {
                            exceptions: Vec::new(),
                            ..WindowManagerConfig::default()
                        },
                    },
                    false,
                ));
                continue;
            }
            return Err(invalid_data("Tiêu đề hồ sơ không hợp lệ."));
        }
        let Some((prof, saw_explicit)) = current.as_mut() else {
            return Err(invalid_data("Dữ liệu nằm ngoài khối hồ sơ."));
        };
        let Some((key, value)) = line.split_once('=') else {
            return Err(invalid_data("Dòng cấu hình hồ sơ không hợp lệ."));
        };
        match key {
            "name" => prof.name = validate_name(value).map_err(invalid_data)?,
            "updated_at" => prof.updated_at = value.to_string(),
            "wm.auto_resize_center" => prof.window_manager.auto_resize_center = decode_bool(value)?,
            "wm.width_percent" => {
                prof.window_manager.width_percent = value
                    .parse()
                    .map_err(|_| invalid_data("Tỷ lệ cửa sổ trong hồ sơ không hợp lệ."))?;
            }
            "wm.height_percent" => {
                prof.window_manager.height_percent = value
                    .parse()
                    .map_err(|_| invalid_data("Tỷ lệ cửa sổ trong hồ sơ không hợp lệ."))?;
            }
            "wm.gap_px" => {
                prof.window_manager.gap_px = value
                    .parse()
                    .map_err(|_| invalid_data("Lề cửa sổ trong hồ sơ không hợp lệ."))?;
            }
            "wm.always_on_top_hotkey" => {
                prof.window_manager.always_on_top_hotkey = decode_bool(value)?;
            }
            "wm.smart_maximize_hotkey" => {
                prof.window_manager.smart_maximize_hotkey = decode_bool(value)?;
            }
            "wm.exceptions_explicit" => *saw_explicit = decode_bool(value)?,
            "wm.exception" => {
                *saw_explicit = true;
                prof.window_manager.exceptions.push(value.to_string());
            }
            other => {
                if let Some(sub) = other.strip_prefix("taskbar.") {
                    if let Some(setting) = TaskbarSetting::from_key(sub) {
                        prof.taskbar.push((setting, decode_tx_value(value)?));
                    }
                } else if let Some(sub) = other.strip_prefix("explorer.") {
                    if let Some(setting) = ExplorerSetting::from_key(sub) {
                        prof.explorer.push((setting, decode_tx_value(value)?));
                    }
                }
                // Ignore legacy start.*, theme.*, and clock.* entries from older profile files.
            }
        }
    }
    if let Some(entry) = current {
        finalize(entry, &mut out)?;
    }
    Ok(out)
}

fn invalid_data(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_profile_names_and_generates_unique_ids() {
        assert!(validate_name("   ").is_err());
        assert!(validate_name("Bad[Name]").is_err());
        assert_eq!(validate_name("  Làm việc  ").unwrap(), "Làm việc");

        let p1 = Profile {
            id: make_unique_id("Work Mode", &[]),
            name: "Work Mode".into(),
            updated_at: "2026-12-13 10:00".into(),
            taskbar: vec![],
            explorer: vec![],
            window_manager: WindowManagerConfig::default(),
        };
        assert_eq!(p1.id, "work-mode");
        assert_eq!(make_unique_id("Work Mode", &[p1]), "work-mode-2");
    }

    #[test]
    fn encodes_and_decodes_full_multi_module_profiles() {
        let profiles = vec![
            Profile {
                id: "lam-viec".into(),
                name: "Làm việc".into(),
                updated_at: "2026-12-13 10:45".into(),
                taskbar: vec![
                    (TaskbarSetting::AutoHide, TaskbarValue::Off),
                    (TaskbarSetting::Alignment, TaskbarValue::Number(0)),
                    (TaskbarSetting::AeroPeek, TaskbarValue::On),
                    (
                        TaskbarSetting::ThumbnailHoverDelay,
                        TaskbarValue::Number(100),
                    ),
                    (TaskbarSetting::JumpListMax, TaskbarValue::Missing),
                ],
                explorer: vec![
                    (ExplorerSetting::ShowExtensions, ExplorerValue::On),
                    (ExplorerSetting::LaunchTo, ExplorerValue::Number(1)),
                ],
                window_manager: WindowManagerConfig {
                    auto_resize_center: true,
                    width_percent: 85,
                    height_percent: 85,
                    gap_px: 12,
                    always_on_top_hotkey: true,
                    smart_maximize_hotkey: true,
                    exceptions: vec!["obs64.exe".into()],
                },
            },
            Profile {
                id: "tap-trung".into(),
                name: "Tập trung".into(),
                updated_at: "2026-12-13 11:00".into(),
                taskbar: vec![(TaskbarSetting::AutoHide, TaskbarValue::On)],
                explorer: vec![],
                window_manager: WindowManagerConfig {
                    exceptions: Vec::new(),
                    ..WindowManagerConfig::default()
                },
            },
        ];

        let encoded = encode_profiles(&profiles);
        let decoded = decode_profiles(&encoded).unwrap();
        assert_eq!(decoded, profiles);
        assert!(decoded[1].window_manager.exceptions.is_empty());
        assert!(decode_profiles("CORRUPT").is_err());

        let legacy = "CWPR1\n[profile:old]\nname=Cu\nupdated_at=2026-12-13\nstart.layout=num:1\ntheme.apps_light=0\nclock.corner=bottom_right\n";
        let decoded_legacy = decode_profiles(legacy).unwrap();
        assert_eq!(decoded_legacy.len(), 1);
        assert_eq!(decoded_legacy[0].id, "old");
    }
}
