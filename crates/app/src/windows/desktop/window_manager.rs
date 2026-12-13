use customize_windows_core::window_manager::Config;
use windows_sys::Win32::Foundation::HWND;

use crate::windows::window_manager::{self, Manager};

pub(super) const AUTO_CENTER: usize = 270;
pub(super) const SIZE_PRESET: usize = 271;
pub(super) const GAP_PRESET: usize = 272;
pub(super) const ALWAYS_ON_TOP: usize = 273;
pub(super) const SMART_MAXIMIZE: usize = 274;
pub(super) const RESET: usize = 275;
pub(super) const COMMANDS: std::ops::RangeInclusive<usize> = AUTO_CENTER..=RESET;

pub(super) struct Panel {
    pub config: Config,
    pub message: String,
    pub failed: bool,
    manager: Option<Manager>,
}

impl Panel {
    pub(super) fn new() -> Self {
        Self {
            config: window_manager::load_config(),
            message: String::new(),
            failed: false,
            manager: None,
        }
    }

    pub(super) fn attach(&mut self, owner: HWND) {
        if self.manager.is_none() {
            self.manager = Some(Manager::new(owner, self.config.clone()));
        }
    }

    pub(super) fn handle_hotkey(&mut self, hotkey_id: i32) -> bool {
        let Some(manager) = self.manager.as_mut() else {
            return false;
        };
        let Some(note) = manager.handle_hotkey(hotkey_id) else {
            return false;
        };
        self.message = note;
        self.failed = false;
        true
    }

    pub(super) fn stats(&self) -> (usize, usize) {
        self.manager.as_ref().map_or((0, 0), Manager::stats)
    }

    pub(super) fn size_label(&self) -> &'static str {
        match self.config.width_percent {
            90 => "90% × 90% (Chuẩn)",
            85 => "85% × 85% (Thoáng)",
            80 => "80% × 80% (Gọn)",
            _ => "Tỷ lệ tùy chỉnh",
        }
    }

    pub(super) fn gap_label(&self) -> &'static str {
        match self.config.gap_px {
            0 => "0 px (Lề 5%)",
            12 => "12 px mỗi cạnh",
            24 => "24 px mỗi cạnh",
            _ => "Khoảng lề tùy chỉnh",
        }
    }

    pub(super) fn command(&mut self, id: usize) {
        match id {
            AUTO_CENTER => {
                self.config.auto_resize_center = !self.config.auto_resize_center;
            }
            SIZE_PRESET => {
                let next = match self.config.width_percent {
                    90 => 85,
                    85 => 80,
                    _ => 90,
                };
                self.config.width_percent = next;
                self.config.height_percent = next;
            }
            GAP_PRESET => {
                self.config.gap_px = match self.config.gap_px {
                    0 => 12,
                    12 => 24,
                    _ => 0,
                };
            }
            ALWAYS_ON_TOP => {
                self.config.always_on_top_hotkey = !self.config.always_on_top_hotkey;
            }
            SMART_MAXIMIZE => {
                self.config.smart_maximize_hotkey = !self.config.smart_maximize_hotkey;
            }
            RESET => {
                self.config = Config::default();
                if let Some(manager) = self.manager.as_mut() {
                    manager.unpin_all();
                }
            }
            _ => return,
        }
        self.persist_and_apply();
    }

    fn persist_and_apply(&mut self) {
        let warning = self
            .manager
            .as_mut()
            .map(|manager| manager.apply(self.config.clone()))
            .unwrap_or_default();
        match window_manager::save_config(&self.config) {
            Ok(()) => {
                if warning.is_empty() {
                    self.message = "Đã lưu và áp dụng cài đặt Quản lý cửa sổ.".into();
                    self.failed = false;
                } else {
                    self.message = warning;
                    self.failed = true;
                }
            }
            Err(error) => {
                self.message = format!("Không lưu được cấu hình Quản lý cửa sổ: {error}");
                self.failed = true;
            }
        }
    }
}
