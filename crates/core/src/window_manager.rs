//! Core geometry, eligibility rules, and versioned persistence for Smart Window Manager.
use std::collections::HashSet;
use std::io;

pub const NEAR_FULL_PERCENT: u8 = 98;
pub const DEFAULT_PERCENT: u8 = NEAR_FULL_PERCENT;
const LEGACY_DEFAULT_PERCENT: u8 = 90;
pub const MIN_PERCENT: u8 = 50;
pub const MAX_PERCENT: u8 = 100;
pub const MAX_GAP_PX: i32 = 96;
pub const MIN_WINDOW_WIDTH: i32 = 320;
pub const MIN_WINDOW_HEIGHT: i32 = 240;

pub const DEFAULT_EXCEPTIONS: &[&str] = &[
    "taskmgr.exe",
    "snippingtool.exe",
    "screenclippinghost.exe",
    "searchhost.exe",
    "startmenuexperiencehost.exe",
    "shellexperiencehost.exe",
];

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Rect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl Rect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self {
            left,
            top,
            right,
            bottom,
        }
    }

    pub const fn width(self) -> i32 {
        self.right.saturating_sub(self.left)
    }

    pub const fn height(self) -> i32 {
        self.bottom.saturating_sub(self.top)
    }

    pub const fn is_empty(self) -> bool {
        self.width() <= 0 || self.height() <= 0
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Config {
    pub auto_resize_center: bool,
    pub width_percent: u8,
    pub height_percent: u8,
    pub gap_px: i32,
    pub always_on_top_hotkey: bool,
    pub smart_maximize_hotkey: bool,
    pub exceptions: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            auto_resize_center: false,
            width_percent: DEFAULT_PERCENT,
            height_percent: DEFAULT_PERCENT,
            gap_px: 0,
            always_on_top_hotkey: false,
            smart_maximize_hotkey: false,
            exceptions: DEFAULT_EXCEPTIONS
                .iter()
                .map(|name| (*name).to_string())
                .collect(),
        }
    }
}

impl Config {
    pub fn normalized(mut self) -> Self {
        self.width_percent = self.width_percent.clamp(MIN_PERCENT, MAX_PERCENT);
        self.height_percent = self.height_percent.clamp(MIN_PERCENT, MAX_PERCENT);
        self.gap_px = self.gap_px.clamp(0, MAX_GAP_PX);
        self.exceptions = self
            .exceptions
            .into_iter()
            .map(|entry| entry.trim().to_ascii_lowercase())
            .filter(|entry| !entry.is_empty() && !entry.contains('\n') && !entry.contains('\r'))
            .collect();
        self.exceptions.sort();
        self.exceptions.dedup();
        self
    }

    pub fn is_excluded(&self, process_name: &str) -> bool {
        let target = process_name.trim();
        if target.is_empty() {
            return false;
        }
        self.exceptions
            .iter()
            .any(|item| item.eq_ignore_ascii_case(target))
    }

    pub fn any_active(&self) -> bool {
        self.auto_resize_center || self.always_on_top_hotkey || self.smart_maximize_hotkey
    }

    pub fn add_exception(&mut self, input: &str) -> Result<String, &'static str> {
        let trimmed = input.trim();
        let basename = trimmed
            .rsplit(['\\', '/'])
            .next()
            .unwrap_or("")
            .trim()
            .to_ascii_lowercase();
        if basename.is_empty() {
            return Err("Nhập tên tiến trình (ví dụ: obs64.exe) hoặc chọn tệp .exe.");
        }
        if basename.len() > 120
            || basename
                .chars()
                .any(|c| c.is_control() || matches!(c, '<' | '>' | ':' | '"' | '|' | '?' | '*'))
        {
            return Err("Tên tiến trình chứa ký tự không hợp lệ.");
        }
        let normalized = if basename.contains('.') {
            basename
        } else {
            format!("{basename}.exe")
        };
        if self.exceptions.len() >= 64 {
            return Err("Danh sách ngoại lệ đạt giới hạn 64 tiến trình.");
        }
        if self.is_excluded(&normalized) {
            return Err("Ứng dụng này đã có trong danh sách ngoại lệ.");
        }
        self.exceptions.push(normalized.clone());
        self.exceptions.sort();
        self.exceptions.dedup();
        Ok(normalized)
    }

    pub fn remove_exception(&mut self, process_name: &str) -> bool {
        let before = self.exceptions.len();
        self.exceptions
            .retain(|entry| !entry.eq_ignore_ascii_case(process_name.trim()));
        self.exceptions.len() != before
    }

    pub fn reset_exceptions(&mut self) {
        self.exceptions = DEFAULT_EXCEPTIONS
            .iter()
            .map(|name| (*name).to_string())
            .collect();
        self.exceptions.sort();
        self.exceptions.dedup();
    }
}

/// Metadata collected from a Win32 window before deciding whether to auto-center/resize it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct WindowCandidate<'a> {
    pub hwnd: usize,
    pub visible: bool,
    pub minimized: bool,
    pub maximized: bool,
    pub resizable: bool,
    pub popup_or_dialog: bool,
    pub tool_window: bool,
    pub has_owner: bool,
    pub rect: Rect,
    pub monitor_rect: Rect,
    pub process_name: &'a str,
}

impl WindowCandidate<'_> {
    pub fn is_fullscreen(&self) -> bool {
        !self.monitor_rect.is_empty()
            && self.rect.left <= self.monitor_rect.left
            && self.rect.top <= self.monitor_rect.top
            && self.rect.right >= self.monitor_rect.right
            && self.rect.bottom >= self.monitor_rect.bottom
    }
}

/// Returns true only when a newly shown window satisfies all safety rules:
/// visible, resizable, top-level, non-dialog, non-fullscreen, not excluded,
/// and never previously managed (so user manual drags/resizes are preserved).
pub fn should_manage(
    candidate: &WindowCandidate<'_>,
    config: &Config,
    handled_hwnds: &HashSet<usize>,
) -> bool {
    if !config.auto_resize_center || candidate.hwnd == 0 {
        return false;
    }
    if handled_hwnds.contains(&candidate.hwnd) {
        return false;
    }
    if !candidate.visible
        || candidate.minimized
        || candidate.maximized
        || !candidate.resizable
        || candidate.popup_or_dialog
        || candidate.tool_window
        || candidate.has_owner
        || candidate.is_fullscreen()
    {
        return false;
    }
    if candidate.rect.width() < 200 || candidate.rect.height() < 120 {
        return false;
    }
    !config.is_excluded(candidate.process_name)
}

/// Computes the centered target rectangle inside the monitor's work area (`rcWork`).
/// The near-full preset uses 98% of each dimension, leaving about 1% on each edge.
pub fn compute_centered_rect(work_area: Rect, config: &Config) -> Option<Rect> {
    if work_area.is_empty() {
        return None;
    }
    let width_pct = i32::from(config.width_percent.clamp(MIN_PERCENT, MAX_PERCENT));
    let height_pct = i32::from(config.height_percent.clamp(MIN_PERCENT, MAX_PERCENT));
    let gap = config.gap_px.clamp(0, MAX_GAP_PX);

    let max_w = (work_area.width() - gap * 2).max(1);
    let max_h = (work_area.height() - gap * 2).max(1);

    let desired_w = ((work_area.width() as i64 * width_pct as i64 + 50) / 100) as i32;
    let desired_h = ((work_area.height() as i64 * height_pct as i64 + 50) / 100) as i32;

    let min_w = MIN_WINDOW_WIDTH.min(max_w);
    let min_h = MIN_WINDOW_HEIGHT.min(max_h);
    let target_w = desired_w.min(max_w).max(min_w);
    let target_h = desired_h.min(max_h).max(min_h);

    let left = work_area.left + (work_area.width() - target_w) / 2;
    let top = work_area.top + (work_area.height() - target_h) / 2;
    Some(Rect::new(left, top, left + target_w, top + target_h))
}

/// Computes a Smart Maximize rectangle inside `work_area` that preserves a clean outer margin
/// without replacing the native Windows Maximize button.
pub fn compute_smart_maximize_rect(work_area: Rect, gap_px: i32) -> Option<Rect> {
    if work_area.is_empty() {
        return None;
    }
    let margin = gap_px.clamp(0, MAX_GAP_PX).max(12);
    let target_w = (work_area.width() - margin * 2).max(MIN_WINDOW_WIDTH.min(work_area.width()));
    let target_h = (work_area.height() - margin * 2).max(MIN_WINDOW_HEIGHT.min(work_area.height()));
    let left = work_area.left + (work_area.width() - target_w) / 2;
    let top = work_area.top + (work_area.height() - target_h) / 2;
    Some(Rect::new(left, top, left + target_w, top + target_h))
}

const MAGIC: &str = "CWWM1";

pub fn encode_config(config: &Config) -> String {
    let normalized = config.clone().normalized();
    let mut lines = vec![
        MAGIC.to_string(),
        format!(
            "auto_resize_center={}",
            u8::from(normalized.auto_resize_center)
        ),
        format!("width_percent={}", normalized.width_percent),
        format!("height_percent={}", normalized.height_percent),
        format!("gap_px={}", normalized.gap_px),
        format!(
            "always_on_top_hotkey={}",
            u8::from(normalized.always_on_top_hotkey)
        ),
        format!(
            "smart_maximize_hotkey={}",
            u8::from(normalized.smart_maximize_hotkey)
        ),
        "exceptions_explicit=1".to_string(),
    ];
    for entry in normalized.exceptions {
        lines.push(format!("exception={entry}"));
    }
    lines.push(String::new());
    lines.join("\n")
}

pub fn decode_config(text: &str) -> io::Result<Config> {
    let mut lines = text.lines();
    if lines.next() != Some(MAGIC) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "Cấu hình Quản lý cửa sổ không hợp lệ.",
        ));
    }
    let mut config = Config {
        // Older files may omit either dimension and relied on the 90% default.
        width_percent: LEGACY_DEFAULT_PERCENT,
        height_percent: LEGACY_DEFAULT_PERCENT,
        exceptions: Vec::new(),
        ..Config::default()
    };
    let mut saw_exceptions = false;
    let mut exceptions_explicit = false;
    for line in lines {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "Dòng cấu hình Quản lý cửa sổ không hợp lệ.",
            ));
        };
        match key {
            "auto_resize_center" => config.auto_resize_center = parse_bool(value)?,
            "width_percent" => {
                config.width_percent = value
                    .parse::<u8>()
                    .map_err(|_| invalid_data("Tỷ lệ chiều rộng không hợp lệ."))?;
            }
            "height_percent" => {
                config.height_percent = value
                    .parse::<u8>()
                    .map_err(|_| invalid_data("Tỷ lệ chiều cao không hợp lệ."))?;
            }
            "gap_px" => {
                config.gap_px = value
                    .parse::<i32>()
                    .map_err(|_| invalid_data("Khoảng cách lề không hợp lệ."))?;
            }
            "always_on_top_hotkey" => config.always_on_top_hotkey = parse_bool(value)?,
            "smart_maximize_hotkey" => config.smart_maximize_hotkey = parse_bool(value)?,
            "exceptions_explicit" => exceptions_explicit = parse_bool(value)?,
            "exception" => {
                saw_exceptions = true;
                config.exceptions.push(value.to_string());
            }
            _ => {}
        }
    }
    if !saw_exceptions && !exceptions_explicit {
        config.exceptions = DEFAULT_EXCEPTIONS
            .iter()
            .map(|name| (*name).to_string())
            .collect();
    }
    Ok(config.normalized())
}

fn parse_bool(value: &str) -> io::Result<bool> {
    match value {
        "0" | "false" => Ok(false),
        "1" | "true" => Ok(true),
        _ => Err(invalid_data("Giá trị bật/tắt không hợp lệ.")),
    }
}

fn invalid_data(message: &'static str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_candidate(process_name: &str) -> WindowCandidate<'_> {
        WindowCandidate {
            hwnd: 42,
            visible: true,
            minimized: false,
            maximized: false,
            resizable: true,
            popup_or_dialog: false,
            tool_window: false,
            has_owner: false,
            rect: Rect::new(100, 100, 900, 700),
            monitor_rect: Rect::new(0, 0, 1920, 1080),
            process_name,
        }
    }

    #[test]
    fn near_full_default_fits_inside_the_work_area() {
        let work = Rect::new(-1920, 0, 0, 1032);
        let config = Config::default();
        assert_eq!((config.width_percent, config.height_percent), (98, 98));
        assert_eq!(
            compute_centered_rect(work, &config),
            Some(Rect::new(-1901, 10, -19, 1021))
        );
    }

    #[test]
    fn old_config_keeps_its_saved_or_implicit_size() {
        let config = decode_config("CWWM1\nauto_resize_center=1\nwidth_percent=85\n").unwrap();
        assert_eq!((config.width_percent, config.height_percent), (85, 90));
        assert!(config.auto_resize_center);
    }

    #[test]
    fn centered_90_percent_uses_work_area_and_leaves_5_percent_margins() {
        let work = Rect::new(0, 0, 1920, 1032);
        let config = Config {
            auto_resize_center: true,
            width_percent: 90,
            height_percent: 90,
            gap_px: 0,
            ..Config::default()
        };
        let rect = compute_centered_rect(work, &config).unwrap();
        assert_eq!(rect.width(), 1728);
        assert_eq!(rect.height(), 929);
        assert_eq!(rect.left, 96);
        assert_eq!(rect.top, 51);
    }

    #[test]
    fn centered_rect_respects_negative_secondary_monitor_and_gap() {
        let work = Rect::new(-1920, 48, 0, 1080);
        let config = Config {
            auto_resize_center: true,
            width_percent: 100,
            height_percent: 100,
            gap_px: 24,
            ..Config::default()
        };
        let rect = compute_centered_rect(work, &config).unwrap();
        assert_eq!(rect, Rect::new(-1896, 72, -24, 1056));
    }

    #[test]
    fn smart_maximize_keeps_minimum_12px_margin() {
        let work = Rect::new(0, 0, 2560, 1392);
        let rect = compute_smart_maximize_rect(work, 0).unwrap();
        assert_eq!(rect, Rect::new(12, 12, 2548, 1380));
    }

    #[test]
    fn eligibility_skips_fullscreen_dialogs_excluded_and_handled() {
        let config = Config {
            auto_resize_center: true,
            ..Config::default()
        };
        let mut handled = HashSet::new();
        let ok = sample_candidate("notepad.exe");
        assert!(should_manage(&ok, &config, &handled));

        handled.insert(ok.hwnd);
        assert!(!should_manage(&ok, &config, &handled));
        handled.clear();

        let excluded = sample_candidate("Taskmgr.exe");
        assert!(!should_manage(&excluded, &config, &handled));

        let mut fullscreen = sample_candidate("game.exe");
        assert!(should_manage(&fullscreen, &config, &handled));
        fullscreen.rect = fullscreen.monitor_rect;
        assert!(!should_manage(&fullscreen, &config, &handled));

        let mut dialog = sample_candidate("notepad.exe");
        dialog.popup_or_dialog = true;
        assert!(!should_manage(&dialog, &config, &handled));

        let mut fixed = sample_candidate("calc.exe");
        fixed.resizable = false;
        assert!(!should_manage(&fixed, &config, &handled));
    }

    #[test]
    fn config_round_trips_through_text_format() {
        let original = Config {
            auto_resize_center: true,
            width_percent: 85,
            height_percent: 88,
            gap_px: 16,
            always_on_top_hotkey: true,
            smart_maximize_hotkey: true,
            exceptions: vec!["obs64.exe".into(), "Taskmgr.exe".into()],
        };
        let encoded = encode_config(&original);
        let decoded = decode_config(&encoded).unwrap();
        assert_eq!(decoded, original.normalized());
    }

    #[test]
    fn add_remove_and_empty_exceptions_persist_accurately() {
        let mut cfg = Config::default();
        assert_eq!(cfg.add_exception("  OBS64 ").unwrap(), "obs64.exe");
        assert!(cfg.add_exception("obs64.exe").is_err());
        assert_eq!(
            cfg.add_exception(r"C:\Program Files\App\Tool.EXE").unwrap(),
            "tool.exe"
        );
        assert!(cfg.remove_exception("obs64.exe"));
        assert!(!cfg.remove_exception("missing.exe"));

        cfg.exceptions.clear();
        let encoded = encode_config(&cfg);
        let decoded = decode_config(&encoded).unwrap();
        assert!(decoded.exceptions.is_empty());
    }
}
