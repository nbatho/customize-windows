//! Session rules for whole-window opacity. 100 restores the native style.
use crate::window_manager::{Config, WindowCandidate};

pub const MIN: u8 = 20;
pub const STEP: u8 = 5;
pub const MAX_RULES: usize = 32;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rules {
    /// Focused, unfocused, maximized.
    pub levels: [u8; 3],
    pub apps: Vec<(String, u8)>,
    pub wheel: bool,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            levels: [100, 85, 100],
            apps: Vec::new(),
            wheel: false,
        }
    }
}

impl Rules {
    pub fn select_or_add(&mut self, name: &str) -> Result<usize, &'static str> {
        if crate::glass::background_only(name) {
            return Err("Dùng tab Kính mờ để giữ nguyên chữ và biểu tượng của Windows.");
        }
        if let Some(index) = self
            .apps
            .iter()
            .position(|(exe, _)| exe.eq_ignore_ascii_case(name))
        {
            return Ok(index);
        }
        if !name.to_ascii_lowercase().ends_with(".exe") || name.len() <= 4 {
            return Err("Hãy chọn tệp .exe.");
        }
        if self.apps.len() >= MAX_RULES {
            return Err("Đã đủ 32 quy tắc. Hãy xóa một quy tắc trước khi thêm.");
        }
        self.apps.push((name.to_owned(), 100));
        Ok(self.apps.len() - 1)
    }

    pub fn level(&self, name: &str, focused: bool, maximized: bool) -> u8 {
        let index = if maximized { 2 } else { usize::from(!focused) };
        self.apps
            .iter()
            .find(|(exe, _)| exe.eq_ignore_ascii_case(name))
            .map_or(self.levels[index], |(_, level)| *level)
            .clamp(MIN, 100)
    }
}

pub fn eligible(window: &WindowCandidate<'_>, config: &Config) -> bool {
    !window.process_name.is_empty()
        && !crate::glass::background_only(window.process_name)
        && !config.is_excluded(window.process_name)
        && window.visible
        && !window.minimized
        && !window.popup_or_dialog
        && !window.tool_window
        && !window.has_owner
        && window.rect.width() >= 200
        && window.rect.height() >= 120
        && (window.maximized || !window.is_fullscreen())
}

pub fn step(level: u8, ticks: i32) -> u8 {
    (i32::from(level) + ticks.clamp(-20, 20) * i32::from(STEP)).clamp(i32::from(MIN), 100) as u8
}

pub fn alpha(percent: u8) -> u8 {
    ((u16::from(percent.clamp(MIN, 100)) * 255 + 50) / 100) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window_manager::Rect;

    #[test]
    fn precedence_and_rule_limits() {
        let mut rules = Rules::default();
        assert!(!rules.wheel);
        rules.levels = [95, 60, 80];
        assert_eq!(rules.level("a.exe", true, false), 95);
        assert_eq!(rules.level("a.exe", false, false), 60);
        assert_eq!(rules.level("a.exe", false, true), 80);
        assert_eq!(rules.level("a.exe", true, true), 80);
        assert!(rules.select_or_add("bad.txt").is_err());
        assert_eq!(rules.select_or_add("a.exe"), Ok(0));
        rules.apps[0].1 = 40;
        assert_eq!(rules.select_or_add("A.EXE"), Ok(0));
        assert_eq!(rules.level("A.exe", true, true), 40);
        for i in 1..MAX_RULES {
            assert_eq!(rules.select_or_add(&format!("app{i}.exe")), Ok(i));
        }
        assert!(rules.select_or_add("next.exe").is_err());
        assert_eq!(rules.select_or_add("A.exe"), Ok(0));
    }

    #[test]
    fn wheel_and_alpha_are_bounded() {
        assert_eq!(step(85, 1), 90);
        assert_eq!(step(85, -1), 80);
        assert_eq!(step(85, i32::MIN), 20);
        assert_eq!(step(85, i32::MAX), 100);
        assert_eq!([alpha(0), alpha(50), alpha(100)], [51, 128, 255]);
    }

    #[test]
    fn eligibility_is_independent_of_auto_resize() {
        let mut cfg = Config::default();
        let mut win = WindowCandidate {
            hwnd: 1,
            visible: true,
            minimized: false,
            maximized: false,
            resizable: true,
            popup_or_dialog: false,
            tool_window: false,
            has_owner: false,
            rect: Rect::new(1, 1, 600, 400),
            monitor_rect: Rect::new(0, 0, 1920, 1080),
            process_name: "TEST.exe",
        };
        assert!(eligible(&win, &cfg));
        win.rect = win.monitor_rect;
        assert!(!eligible(&win, &cfg));
        win.maximized = true;
        assert!(eligible(&win, &cfg));
        win.popup_or_dialog = true;
        assert!(!eligible(&win, &cfg));
        win.popup_or_dialog = false;
        cfg.add_exception("test.exe").unwrap();
        assert!(!eligible(&win, &cfg));
    }
}
