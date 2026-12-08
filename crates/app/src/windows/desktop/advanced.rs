use customize_windows_core::taskbar::WindowsBuild;
use customize_windows_core::taskbar_settings::Setting;
use windows_sys::Win32::Foundation::HWND;

use crate::windows::advanced_events::{Foreground, Shortcut, Watch, foreground};

use super::taskbar::{Action, Panel};

pub(super) const HOTKEY: usize = 205;
pub(super) const MAXIMIZED: usize = 206;
pub(super) const FULLSCREEN: usize = 207;
pub(super) const TEMPORARY_RESTORE: usize = 208;
pub(super) const OPEN_BASIC: usize = 209;
pub(super) const OPEN_ADVANCED: usize = 210;

#[derive(Clone, Copy)]
pub(super) enum Rule {
    Maximized,
    Fullscreen,
}

pub(super) struct Advanced {
    pub supported: bool,
    shortcut: Option<Shortcut>,
    watch: Option<Watch>,
    maximized: bool,
    fullscreen: bool,
    requested: Option<bool>,
    release: bool,
    pub message: String,
}

impl Advanced {
    pub(super) fn new(build: Option<WindowsBuild>) -> Self {
        Self {
            supported: build.is_some_and(WindowsBuild::is_lab_target)
                && super::super::native_x64().unwrap_or(false),
            shortcut: None,
            watch: None,
            maximized: false,
            fullscreen: false,
            requested: None,
            release: false,
            message: String::new(),
        }
    }

    pub(super) fn hotkey(&self) -> bool {
        self.shortcut.is_some()
    }

    pub(super) fn watching(&self) -> bool {
        self.watch.is_some()
    }

    pub(super) fn rule(&self, rule: Rule) -> bool {
        match rule {
            Rule::Maximized => self.maximized,
            Rule::Fullscreen => self.fullscreen,
        }
    }

    pub(super) fn can_change_rules(&self, panel: &Panel) -> bool {
        self.supported
            && (self.watching()
                || (!self.release
                    && !panel.busy()
                    && panel.adaptive_readable()
                    && !panel.adaptive_saved()
                    && panel.auto_hide_available()))
    }

    pub(super) fn toggle_hotkey(&mut self, window: HWND) {
        if let Some(shortcut) = &mut self.shortcut {
            match shortcut.unregister() {
                Ok(()) => {
                    self.shortcut = None;
                    self.message = "Đã tắt phím tắt tự ẩn.".into();
                }
                Err(error) => self.message = format!("Không gỡ được phím tắt. {error}"),
            }
        } else if self.supported {
            match Shortcut::register(window) {
                Ok(shortcut) => {
                    self.shortcut = Some(shortcut);
                    self.message = "Phím tắt tự ẩn hoạt động cả khi ứng dụng ở khay.".into();
                }
                Err(error) => self.message = format!("Windows từ chối đăng ký phím tắt. {error}"),
            }
        }
    }

    pub(super) fn toggle_rule(&mut self, window: HWND, panel: &Panel, rule: Rule) {
        if !self.can_change_rules(panel) {
            return;
        }
        if self.watch.is_none() {
            match Watch::start(window) {
                Ok(watch) => {
                    self.watch = Some(watch);
                    self.requested = None;
                }
                Err(error) => {
                    self.message = format!("Không theo dõi được cửa sổ đang dùng. {error}");
                    return;
                }
            }
        }
        match rule {
            Rule::Maximized => self.maximized = !self.maximized,
            Rule::Fullscreen => self.fullscreen = !self.fullscreen,
        }
        self.message.clear();
        if !self.maximized && !self.fullscreen {
            self.stop_rules();
        }
    }

    fn preferred(&self, window: HWND) -> Option<bool> {
        match foreground(window) {
            Foreground::Maximized => Some(self.maximized),
            Foreground::Fullscreen => Some(self.fullscreen),
            Foreground::Ordinary => Some(false),
            Foreground::Taskbar => None,
        }
    }

    pub(super) fn hotkey_action(&mut self, window: HWND, panel: &Panel) -> Option<Action> {
        if !self.hotkey() || panel.busy() {
            return None;
        }
        if !panel.available(Setting::AutoHide)
            || self.release
            || (self.watching() && self.preferred(window) == Some(true))
        {
            self.message =
                "Tự ẩn đang do quy tắc hoặc mốc tạm thời giữ. Tắt quy tắc hoặc khôi phục trước."
                    .into();
            return None;
        }
        self.message.clear();
        Some(Action::ToggleAutoHide)
    }

    pub(super) fn next_action(&mut self, window: HWND, panel: &Panel) -> Option<Action> {
        if panel.busy() || !self.supported {
            return None;
        }
        if self.watching()
            && self.requested == Some(true)
            && panel.adaptive_saved()
            && panel.auto_hide_available()
            && !panel.auto_hide()
        {
            self.stop_rules();
            self.message = "Windows đã thay đổi tự ẩn. Các quy tắc đã dừng.".into();
        }
        if self.release {
            self.release = false;
            // A failed read must not lose the recovery marker. Let the adapter
            // report the error under the same lock used for writes.
            return (panel.adaptive_saved() || !panel.adaptive_readable())
                .then_some(Action::AdaptiveAutoHide(false));
        }
        if !self.watching() || !panel.auto_hide_available() {
            return None;
        }
        let desired = self.preferred(window)?;
        if self.requested == Some(desired) {
            return None;
        }
        self.requested = Some(desired);
        (desired || panel.adaptive_saved()).then_some(Action::AdaptiveAutoHide(desired))
    }

    pub(super) fn finish(&mut self, action: Action, panel: &Panel) {
        if matches!(action, Action::AdaptiveAutoHide(_)) && !panel.details.is_empty() {
            self.stop_rules();
            self.release = false;
            self.message = "Các quy tắc đã dừng. Xem chi tiết trước khi thử lại.".into();
        }
    }

    fn stop_rules(&mut self) {
        if self.watch.take().is_some() {
            self.release = true;
        }
        self.maximized = false;
        self.fullscreen = false;
        self.requested = None;
    }

    pub(super) fn stop(&mut self) {
        self.shortcut = None;
        self.stop_rules();
    }
}
