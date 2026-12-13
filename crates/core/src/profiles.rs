//! Local configuration profiles capturing safe personalization settings across modules.
use std::io;

use crate::clock::{ClockConfig, Corner as ClockCorner, FontScale as ClockScale};
use crate::explorer_settings::{Setting as ExplorerSetting, Value as ExplorerValue};
use crate::setting_tx::Value as TxValue;
use crate::start_settings::{Setting as StartSetting, Value as StartValue};
use crate::taskbar_settings::{Setting as TaskbarSetting, Value as TaskbarValue};
use crate::window_manager::Config as WindowManagerConfig;

pub const MAX_PROFILES: usize = 24;
pub const MAX_NAME_CHARS: usize = 48;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ProfileAccent {
    Auto,
    Rgb(u32),
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub updated_at: String,
    pub taskbar: Vec<(TaskbarSetting, TaskbarValue)>,
    pub explorer: Vec<(ExplorerSetting, ExplorerValue)>,
    pub start: Vec<(StartSetting, StartValue)>,
    pub theme_apps_light: Option<bool>,
    pub theme_system_light: Option<bool>,
    pub theme_title_bar_accent: Option<bool>,
    pub theme_accent: Option<ProfileAccent>,
    pub window_manager: WindowManagerConfig,
    pub clock: ClockConfig,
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
        if !self.start.is_empty() {
            parts.push(format!("Start ({})", self.start.len()));
        }
        if self.theme_apps_light.is_some()
            || self.theme_system_light.is_some()
            || self.theme_title_bar_accent.is_some()
            || self.theme_accent.is_some()
        {
            let mode = match self.theme_apps_light {
                Some(true) => "Sáng",
                Some(false) => "Tối",
                None => "Chủ đề",
            };
            parts.push(mode.to_string());
        }
        parts.push(format!("Cửa sổ {}%", self.window_manager.width_percent));
        parts.push(format!("Đồng hồ {}", self.clock.corner.label()));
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
        for &(setting, value) in &profile.start {
            lines.push(format!(
                "start.{}={}",
                setting.key_name(),
                encode_tx_value(value)
            ));
        }
        if let Some(light) = profile.theme_apps_light {
            lines.push(format!("theme.apps_light={}", encode_bool(light)));
        }
        if let Some(light) = profile.theme_system_light {
            lines.push(format!("theme.system_light={}", encode_bool(light)));
        }
        if let Some(tb) = profile.theme_title_bar_accent {
            lines.push(format!("theme.title_bar_accent={}", encode_bool(tb)));
        }
        if let Some(accent) = profile.theme_accent {
            match accent {
                ProfileAccent::Auto => lines.push("theme.accent=auto".into()),
                ProfileAccent::Rgb(rgb) => {
                    lines.push(format!("theme.accent=#{:06x}", rgb & 0xff_ffff));
                }
            }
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
        lines.push(format!("clock.corner={}", profile.clock.corner.key()));
        lines.push(format!(
            "clock.font_scale={}",
            profile.clock.font_scale.key()
        ));
        lines.push(format!(
            "clock.show_date={}",
            encode_bool(profile.clock.show_date)
        ));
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
                        start: Vec::new(),
                        theme_apps_light: None,
                        theme_system_light: None,
                        theme_title_bar_accent: None,
                        theme_accent: None,
                        window_manager: WindowManagerConfig {
                            exceptions: Vec::new(),
                            ..WindowManagerConfig::default()
                        },
                        clock: ClockConfig::default(),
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
            "theme.apps_light" => prof.theme_apps_light = Some(decode_bool(value)?),
            "theme.system_light" => prof.theme_system_light = Some(decode_bool(value)?),
            "theme.title_bar_accent" => prof.theme_title_bar_accent = Some(decode_bool(value)?),
            "theme.accent" => {
                prof.theme_accent = Some(if value == "auto" {
                    ProfileAccent::Auto
                } else if let Some(hex) = value.strip_prefix('#') {
                    let rgb = u32::from_str_radix(hex, 16)
                        .map_err(|_| invalid_data("Mã màu nhấn trong hồ sơ không hợp lệ."))?;
                    ProfileAccent::Rgb(rgb & 0xff_ffff)
                } else {
                    return Err(invalid_data("Màu nhấn trong hồ sơ không hợp lệ."));
                });
            }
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
            "clock.corner" => {
                prof.clock.corner = ClockCorner::from_key(value)
                    .ok_or_else(|| invalid_data("Vị trí đồng hồ trong hồ sơ không hợp lệ."))?;
            }
            "clock.font_scale" => {
                prof.clock.font_scale = ClockScale::from_key(value)
                    .ok_or_else(|| invalid_data("Cỡ chữ đồng hồ trong hồ sơ không hợp lệ."))?;
            }
            "clock.show_date" => prof.clock.show_date = decode_bool(value)?,
            other => {
                if let Some(sub) = other.strip_prefix("taskbar.") {
                    if let Some(setting) = TaskbarSetting::from_key(sub) {
                        prof.taskbar.push((setting, decode_tx_value(value)?));
                    }
                } else if let Some(sub) = other.strip_prefix("explorer.") {
                    if let Some(setting) = ExplorerSetting::from_key(sub) {
                        prof.explorer.push((setting, decode_tx_value(value)?));
                    }
                } else if let Some(sub) = other.strip_prefix("start.") {
                    if let Some(setting) = StartSetting::from_key(sub) {
                        prof.start.push((setting, decode_tx_value(value)?));
                    }
                }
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
            start: vec![],
            theme_apps_light: None,
            theme_system_light: None,
            theme_title_bar_accent: None,
            theme_accent: None,
            window_manager: WindowManagerConfig::default(),
            clock: ClockConfig::default(),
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
                start: vec![(StartSetting::Layout, StartValue::Number(1))],
                theme_apps_light: Some(false),
                theme_system_light: Some(false),
                theme_title_bar_accent: Some(true),
                theme_accent: Some(ProfileAccent::Rgb(0x0078d6)),
                window_manager: WindowManagerConfig {
                    auto_resize_center: true,
                    width_percent: 85,
                    height_percent: 85,
                    gap_px: 12,
                    always_on_top_hotkey: true,
                    smart_maximize_hotkey: true,
                    exceptions: vec!["obs64.exe".into()],
                },
                clock: ClockConfig {
                    corner: ClockCorner::BottomRight,
                    font_scale: ClockScale::Large,
                    show_date: false,
                },
            },
            Profile {
                id: "tap-trung".into(),
                name: "Tập trung".into(),
                updated_at: "2026-12-13 11:00".into(),
                taskbar: vec![(TaskbarSetting::AutoHide, TaskbarValue::On)],
                explorer: vec![],
                start: vec![],
                theme_apps_light: Some(true),
                theme_system_light: Some(false),
                theme_title_bar_accent: Some(false),
                theme_accent: Some(ProfileAccent::Auto),
                window_manager: WindowManagerConfig {
                    exceptions: Vec::new(),
                    ..WindowManagerConfig::default()
                },
                clock: ClockConfig::default(),
            },
        ];

        let encoded = encode_profiles(&profiles);
        let decoded = decode_profiles(&encoded).unwrap();
        assert_eq!(decoded, profiles);
        assert!(decoded[1].window_manager.exceptions.is_empty());
        assert!(decode_profiles("CORRUPT").is_err());
    }
}
