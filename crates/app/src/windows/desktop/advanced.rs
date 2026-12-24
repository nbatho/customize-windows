use customize_windows_core::taskbar::WindowsBuild;
use customize_windows_core::taskbar_settings::Setting;
use windows_sys::Win32::Foundation::HWND;

use crate::windows::advanced_events::{
    Foreground, Shortcut, Watch, allow_native_fullscreen, foreground, fullscreen_pending,
};
use crate::windows::reveal::fullscreen_already_covers_taskbar;

use super::taskbar::{Action, Panel};

pub(super) const HOTKEY: usize = 205;
pub(super) const INTELLIGENT: usize = 206;
pub(super) const FULLSCREEN: usize = 207;
pub(super) const TEMPORARY_RESTORE: usize = 208;
pub(super) const DODGE: usize = 210;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Recheck {
    Settled,
    FullscreenEntry,
    FullscreenFallback,
}

#[derive(Clone, Copy)]
pub(super) enum Rule {
    Intelligent,
    Fullscreen,
    Dodge,
}

impl Rule {
    pub(super) fn from_command(id: usize) -> Option<Self> {
        match id {
            INTELLIGENT => Some(Self::Intelligent),
            FULLSCREEN => Some(Self::Fullscreen),
            DODGE => Some(Self::Dodge),
            _ => None,
        }
    }
}

pub(super) struct Advanced {
    pub supported: bool,
    shortcut: Option<Shortcut>,
    watch: Option<std::rc::Rc<Watch>>,
    intelligent: bool,
    fullscreen: bool,
    dodge: bool,
    requested: Option<bool>,
    hidden_for: Option<HWND>,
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
            intelligent: false,
            fullscreen: false,
            dodge: false,
            requested: None,
            hidden_for: None,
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
            Rule::Intelligent => self.intelligent,
            Rule::Fullscreen => self.fullscreen,
            Rule::Dodge => self.dodge,
        }
    }

    pub(super) fn can_change_rules(&self, panel: &Panel) -> bool {
        self.supported
            && (self.watching()
                || (!self.release
                    && panel.available(Setting::AutoHide)
                    && !panel.auto_hide_pending()))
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
            Rule::Intelligent => self.intelligent = !self.intelligent,
            Rule::Fullscreen => self.fullscreen = !self.fullscreen,
            Rule::Dodge => self.dodge = !self.dodge,
        }
        self.message.clear();
        if !self.intelligent && !self.fullscreen && !self.dodge {
            self.stop_rules();
        }
    }

    fn preferred(&self, current: Foreground, recheck: Recheck) -> Option<bool> {
        let preferred = match current {
            Foreground::Window {
                maximized,
                fullscreen,
                overlaps_taskbar,
                ..
            } => Some(
                (self.intelligent && (maximized || fullscreen))
                    || (self.fullscreen && fullscreen)
                    || (self.dodge && overlaps_taskbar),
            ),
            Foreground::Ordinary => Some(false),
            Foreground::Taskbar { source_unavailable } => source_unavailable.then_some(false),
        };
        match recheck {
            Recheck::Settled => preferred,
            Recheck::FullscreenEntry | Recheck::FullscreenFallback => preferred.filter(|hide| {
                *hide
                    && matches!(
                        current,
                        Foreground::Window {
                            fullscreen: true,
                            ..
                        }
                    )
            }),
        }
    }

    pub(super) fn hotkey_action(&mut self, window: HWND, panel: &Panel) -> Option<Action> {
        if !self.hotkey() || panel.busy() {
            return None;
        }
        if !panel.available(Setting::AutoHide)
            || self.release
            || (self.watching()
                && self.preferred(
                    foreground(window, self.dodge, false, self.hidden_for),
                    Recheck::Settled,
                ) == Some(true))
        {
            self.message =
                "Tự ẩn đang do quy tắc hoặc mốc tạm thời giữ. Tắt quy tắc hoặc khôi phục trước."
                    .into();
            return None;
        }
        self.message.clear();
        Some(Action::ToggleAutoHide)
    }

    pub(super) fn next_action(
        &mut self,
        window: HWND,
        panel: &Panel,
        recheck: Recheck,
    ) -> Option<Action> {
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
        if recheck != Recheck::Settled && self.requested == Some(true) {
            return None;
        }
        let current = foreground(
            window,
            self.dodge,
            recheck != Recheck::Settled,
            self.hidden_for,
        );
        let desired = self.preferred(current, recheck)?;
        if self.requested == Some(desired) {
            if desired {
                self.hidden_for = current.window();
            }
            return None;
        }
        // Explorer can put the taskbar behind the fullscreen window itself.
        // Leave native settings alone when the taskbar is already covered.
        if desired
            && matches!(
                current,
                Foreground::Window {
                    fullscreen: true,
                    ..
                }
            )
            && !panel.auto_hide()
            && panel.adaptive_readable()
            && !panel.adaptive_saved()
            && (fullscreen_already_covers_taskbar()
                || fullscreen_pending()
                || (recheck != Recheck::FullscreenFallback && allow_native_fullscreen(window)))
        {
            return None;
        }
        self.requested = Some(desired);
        self.hidden_for = current.window().filter(|_| desired);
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
        self.intelligent = false;
        self.fullscreen = false;
        self.dodge = false;
        self.requested = None;
        self.hidden_for = None;
    }

    pub(super) fn stop(&mut self) {
        self.shortcut = None;
        self.stop_rules();
    }
}

#[cfg(test)]
mod tests {
    use super::Recheck::{FullscreenEntry, FullscreenFallback, Settled};
    use super::{Advanced, Foreground};

    #[test]
    fn combined_rules_hide_if_any_condition_matches_and_only_accelerate_fullscreen() {
        let mut advanced = Advanced::new(None);
        for rules in 0..8 {
            advanced.intelligent = rules & 1 != 0;
            advanced.fullscreen = rules & 2 != 0;
            advanced.dodge = rules & 4 != 0;
            for state in 0..8 {
                let maximized = state & 1 != 0;
                let fullscreen = state & 2 != 0;
                let overlaps_taskbar = state & 4 != 0;
                let window = Foreground::Window {
                    hwnd: std::ptr::null_mut(),
                    maximized,
                    fullscreen,
                    overlaps_taskbar,
                };
                let matched = (maximized && rules & 1 != 0)
                    || (fullscreen && rules & 3 != 0)
                    || (overlaps_taskbar && rules & 4 != 0);
                assert_eq!(advanced.preferred(window, Settled), Some(matched));
                for check in [FullscreenEntry, FullscreenFallback] {
                    assert_eq!(
                        advanced.preferred(window, check),
                        (matched && fullscreen).then_some(true)
                    );
                }
            }
        }
    }

    #[test]
    fn intelligent_and_dodge_rules_use_distinct_conditions() {
        let mut advanced = Advanced::new(None);
        let maximized = Foreground::Window {
            hwnd: std::ptr::null_mut(),
            maximized: true,
            fullscreen: false,
            overlaps_taskbar: false,
        };
        let overlapping = Foreground::Window {
            hwnd: std::ptr::null_mut(),
            maximized: false,
            fullscreen: false,
            overlaps_taskbar: true,
        };
        let fullscreen = Foreground::Window {
            hwnd: std::ptr::null_mut(),
            maximized: false,
            fullscreen: true,
            overlaps_taskbar: false,
        };
        advanced.intelligent = true;
        assert_eq!(advanced.preferred(maximized, Settled), Some(true));
        assert_eq!(advanced.preferred(fullscreen, Settled), Some(true));
        assert_eq!(advanced.preferred(overlapping, Settled), Some(false));
        advanced.dodge = true;
        assert_eq!(advanced.preferred(maximized, Settled), Some(true));
        assert_eq!(advanced.preferred(overlapping, Settled), Some(true));
        advanced.intelligent = false;
        assert_eq!(advanced.preferred(maximized, Settled), Some(false));
        assert_eq!(advanced.preferred(overlapping, Settled), Some(true));
        assert_eq!(
            advanced.preferred(Foreground::Ordinary, Settled),
            Some(false)
        );
    }

    #[test]
    fn taskbar_focus_releases_temporary_hide_after_its_source_is_minimized() {
        let advanced = Advanced::new(None);
        let taskbar_with_active_source = Foreground::Taskbar {
            source_unavailable: false,
        };
        let taskbar_after_minimize = Foreground::Taskbar {
            source_unavailable: true,
        };
        assert_eq!(
            advanced.preferred(taskbar_with_active_source, Settled),
            None
        );
        assert_eq!(
            advanced.preferred(taskbar_after_minimize, Settled),
            Some(false)
        );
        assert_eq!(
            advanced.preferred(taskbar_after_minimize, FullscreenEntry),
            None
        );
    }

    #[test]
    fn only_a_fullscreen_hide_request_bypasses_the_settle_timer() {
        let mut advanced = Advanced::new(None);
        let fullscreen = Foreground::Window {
            hwnd: std::ptr::null_mut(),
            maximized: false,
            fullscreen: true,
            overlaps_taskbar: true,
        };
        let maximized = Foreground::Window {
            hwnd: std::ptr::null_mut(),
            maximized: true,
            fullscreen: false,
            overlaps_taskbar: false,
        };
        assert_eq!(advanced.preferred(fullscreen, FullscreenEntry), None);
        advanced.intelligent = true;
        assert_eq!(advanced.preferred(fullscreen, FullscreenEntry), Some(true));
        assert_eq!(advanced.preferred(maximized, FullscreenEntry), None);
        assert_eq!(
            advanced.preferred(Foreground::Ordinary, FullscreenEntry),
            None
        );
        assert_eq!(
            advanced.preferred(
                Foreground::Taskbar {
                    source_unavailable: false
                },
                FullscreenEntry
            ),
            None
        );
        advanced.intelligent = false;
        advanced.fullscreen = true;
        assert_eq!(advanced.preferred(fullscreen, FullscreenEntry), Some(true));
        assert_eq!(
            advanced.preferred(fullscreen, FullscreenFallback),
            Some(true)
        );
        assert_eq!(advanced.preferred(maximized, FullscreenFallback), None);
        advanced.fullscreen = false;
        advanced.dodge = true;
        assert_eq!(advanced.preferred(fullscreen, FullscreenEntry), Some(true));
    }
}
