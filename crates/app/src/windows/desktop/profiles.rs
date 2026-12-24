//! UI controller for Local Configuration Profiles (save, switch, update, delete).
use std::ptr::null_mut;
use std::thread::{self, JoinHandle};

use customize_windows_core::profiles::Profile;
use customize_windows_core::taskbar::WindowsBuild;
use customize_windows_core::window_manager::Config as WindowManagerConfig;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    AppendMenuW, CreatePopupMenu, DestroyMenu, GetWindowRect, MB_ICONINFORMATION, MB_OK, MF_STRING,
    MessageBoxW, PostMessageW, TPM_NONOTIFY, TPM_RETURNCMD, TrackPopupMenu,
};
use windows_sys::w;

use super::{PROFILES_FINISHED, taskbar, wide};
use crate::windows::profiles::{self, ApplyResult};

pub(super) const NAV: usize = 500;
pub(super) const NAME_EDIT: usize = 501;
pub(super) const SAVE_NEW: usize = 502;
pub(super) const APPLY: usize = 503;
pub(super) const UPDATE: usize = 504;
pub(super) const DELETE: usize = 505;
pub(super) const DETAILS: usize = 506;
pub(super) const MORE: usize = 507;
pub(super) const CARD_BASE: usize = 510;
pub(super) const CARD_MAX: usize = 6;
pub(super) const CARD_LAST: usize = CARD_BASE + CARD_MAX - 1;

pub(super) fn handles_command(id: usize) -> bool {
    matches!(id, SAVE_NEW | APPLY | UPDATE | DELETE | DETAILS | MORE)
        || (CARD_BASE..=CARD_LAST).contains(&id)
}

pub(super) struct Outcome {
    pub profiles: Option<Vec<Profile>>,
    pub select_id: Option<String>,
    pub applied_session: Option<WindowManagerConfig>,
    pub message: String,
    pub details: String,
    pub failed: bool,
    pub clear_input: bool,
}

pub(super) struct Panel {
    pub profiles: Vec<Profile>,
    pub selected: Option<String>,
    pub active_profile_name: Option<String>,
    pub message: String,
    pub details: String,
    pub failed: bool,
    worker: Option<JoinHandle<Outcome>>,
}

impl Panel {
    pub(super) fn new() -> Self {
        let (profiles, message, failed) = match profiles::load_profiles() {
            Ok(list) => (list, String::new(), false),
            Err(error) => (
                Vec::new(),
                format!("Không đọc được danh sách hồ sơ: {error}"),
                true,
            ),
        };
        let selected = profiles.first().map(|p| p.id.clone());
        Self {
            profiles,
            selected,
            active_profile_name: None,
            message,
            details: String::new(),
            failed,
            worker: None,
        }
    }

    pub(super) fn busy(&self) -> bool {
        self.worker.is_some()
    }

    pub(super) fn selected_profile(&self) -> Option<&Profile> {
        let id = self.selected.as_deref()?;
        self.profiles.iter().find(|p| p.id == id)
    }

    pub(super) fn reload(&mut self) {
        if self.busy() {
            return;
        }
        match profiles::load_profiles() {
            Ok(list) => {
                self.profiles = list;
                if !self
                    .selected
                    .as_deref()
                    .is_some_and(|id| self.profiles.iter().any(|p| p.id == id))
                {
                    self.selected = self.profiles.first().map(|p| p.id.clone());
                }
            }
            Err(error) => {
                self.message = format!("Không đọc được danh sách hồ sơ: {error}");
                self.failed = true;
            }
        }
    }

    fn spawn(&mut self, owner: HWND, task: impl FnOnce() -> Outcome + Send + 'static) {
        if self.busy() {
            return;
        }
        self.message = "Đang xử lý hồ sơ…".into();
        self.details.clear();
        self.failed = false;
        let hwnd = owner as usize;
        match thread::Builder::new().spawn(move || {
            let out = task();
            // SAFETY: Owner window remains alive until worker joins.
            unsafe { PostMessageW(hwnd as HWND, PROFILES_FINISHED, 0, 0) };
            out
        }) {
            Ok(handle) => self.worker = Some(handle),
            Err(error) => {
                self.message = format!("Không thể khởi chạy tác vụ hồ sơ: {error}");
                self.failed = true;
            }
        }
    }

    pub(super) fn start_save_new(
        &mut self,
        owner: HWND,
        raw_name: String,
        build: Option<WindowsBuild>,
        wm_config: WindowManagerConfig,
    ) {
        self.spawn(owner, move || {
            match profiles::save_new_profile(&raw_name, build, wm_config) {
                Ok((list, id)) => {
                    let saved_name = list
                        .iter()
                        .find(|p| p.id == id)
                        .map(|p| p.name.clone())
                        .unwrap_or(raw_name);
                    Outcome {
                        profiles: Some(list),
                        select_id: Some(id),
                        applied_session: None,
                        message: format!("Đã lưu hồ sơ \"{saved_name}\" từ cấu hình hiện tại."),
                        details: String::new(),
                        failed: false,
                        clear_input: true,
                    }
                }
                Err(error) => Outcome {
                    profiles: None,
                    select_id: None,
                    applied_session: None,
                    message: error.to_string(),
                    details: String::new(),
                    failed: true,
                    clear_input: false,
                },
            }
        });
    }

    pub(super) fn start_update(
        &mut self,
        owner: HWND,
        build: Option<WindowsBuild>,
        wm_config: WindowManagerConfig,
    ) {
        let Some(prof) = self.selected_profile().cloned() else {
            return;
        };
        let id = prof.id;
        let name = prof.name;
        self.spawn(owner, move || {
            match profiles::update_profile(&id, build, wm_config) {
                Ok(list) => Outcome {
                    profiles: Some(list),
                    select_id: Some(id),
                    applied_session: None,
                    message: format!("Đã cập nhật hồ sơ \"{name}\" theo trạng thái hiện tại."),
                    details: String::new(),
                    failed: false,
                    clear_input: false,
                },
                Err(error) => Outcome {
                    profiles: None,
                    select_id: None,
                    applied_session: None,
                    message: error.to_string(),
                    details: String::new(),
                    failed: true,
                    clear_input: false,
                },
            }
        });
    }

    pub(super) fn start_apply(&mut self, owner: HWND, build: Option<WindowsBuild>) {
        let Some(profile) = self.selected_profile().cloned() else {
            return;
        };
        let name = profile.name.clone();
        self.spawn(owner, move || {
            let ApplyResult {
                applied,
                skipped,
                warnings,
                window_manager,
            } = profiles::apply_profile(&profile, build);
            let failed = !warnings.is_empty();
            let message = if warnings.is_empty() {
                format!(
                    "Đã áp dụng hồ sơ \"{name}\" ({applied} cài đặt Windows cập nhật, {skipped} giữ nguyên + Quản lý cửa sổ)."
                )
            } else {
                format!(
                    "Áp dụng chưa đầy đủ. {applied} mục đã cập nhật, {} cảnh báo. Bấm Chi tiết để xem.",
                    warnings.len()
                )
            };
            let details = warnings.join("\n");
            Outcome {
                profiles: None,
                select_id: None,
                applied_session: Some(window_manager),
                message,
                details,
                failed,
                clear_input: false,
            }
        });
    }

    pub(super) fn delete_selected(&mut self) {
        if self.busy() {
            return;
        }
        let Some(prof) = self.selected_profile().cloned() else {
            return;
        };
        match profiles::delete_profile(&prof.id) {
            Ok(list) => {
                self.profiles = list;
                self.selected = self.profiles.first().map(|p| p.id.clone());
                if self.active_profile_name.as_deref() == Some(prof.name.as_str()) {
                    self.active_profile_name = None;
                }
                self.message = format!(
                    "Đã xóa hồ sơ \"{}\". Cài đặt Windows hiện tại không bị thay đổi.",
                    prof.name
                );
                self.details.clear();
                self.failed = false;
            }
            Err(error) => {
                self.message = error.to_string();
                self.failed = true;
            }
        }
    }

    pub(super) fn select_from_popup(&mut self, owner: HWND, button: HWND) {
        if self.profiles.is_empty() {
            return;
        }
        // SAFETY: Popup menu and anchor rect belong to this GUI thread.
        let picked = unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                None
            } else {
                for (idx, prof) in self.profiles.iter().enumerate() {
                    let label = wide(&format!("{} · {}", prof.name, prof.updated_at));
                    AppendMenuW(menu, MF_STRING, idx + 1, label.as_ptr());
                }
                let mut rect = RECT::default();
                let cmd = if GetWindowRect(button, &mut rect) != 0 {
                    TrackPopupMenu(
                        menu,
                        TPM_RETURNCMD | TPM_NONOTIFY,
                        rect.left,
                        rect.bottom,
                        0,
                        owner,
                        null_mut(),
                    )
                } else {
                    0
                };
                DestroyMenu(menu);
                (cmd as usize).checked_sub(1)
            }
        };
        if let Some(prof) = picked.and_then(|idx| self.profiles.get(idx)) {
            self.selected = Some(prof.id.clone());
            self.message.clear();
            self.details.clear();
            self.failed = false;
        }
    }

    pub(super) fn show_details(&self, owner: HWND) {
        let Some(profile) = self.selected_profile() else {
            return;
        };
        let body = if self.details.is_empty() {
            profile_details(profile)
        } else {
            self.details.clone()
        };
        let text = wide(&body);
        // SAFETY: Live owner HWND and NUL-terminated UTF-16 message buffer.
        unsafe {
            MessageBoxW(
                owner,
                text.as_ptr(),
                w!("Chi tiết hồ sơ cá nhân"),
                MB_OK | MB_ICONINFORMATION,
            );
        }
    }

    pub(super) fn finish(&mut self) -> Option<(Option<WindowManagerConfig>, bool)> {
        let worker = self.worker.take()?;
        let Ok(out) = worker.join() else {
            self.message = "Thao tác hồ sơ bị gián đoạn.".into();
            self.failed = true;
            return Some((None, false));
        };
        if let Some(list) = out.profiles {
            self.profiles = list;
        }
        if let Some(id) = out.select_id {
            self.selected = Some(id);
        }
        if out.applied_session.is_some() {
            self.active_profile_name = if out.failed {
                None
            } else {
                self.selected_profile().map(|p| p.name.clone())
            };
        }
        self.message = out.message;
        self.details = out.details;
        self.failed = out.failed;
        Some((out.applied_session, out.clear_input))
    }
}

fn profile_details(profile: &Profile) -> String {
    let wm = &profile.window_manager;
    let state = |on| if on { "Bật" } else { "Tắt" };
    let mut text = format!(
        "{} · {}\n\nQuản lý cửa sổ\nTự căn giữa: {} · Rộng {}% · Cao {}% · Lề {} px\nLuôn trên cùng (Ctrl+Alt+T): {}\nPhóng to thông minh (Ctrl+Alt+M): {}\nSố ngoại lệ: {}\n\nTaskbar",
        profile.name,
        profile.updated_at,
        state(wm.auto_resize_center),
        wm.width_percent,
        wm.height_percent,
        wm.gap_px,
        state(wm.always_on_top_hotkey),
        state(wm.smart_maximize_hotkey),
        wm.exceptions.len()
    );
    if profile.taskbar.is_empty() {
        text.push_str("\nKhông có mục Taskbar nào được lưu.");
    }
    for &(setting, value) in &profile.taskbar {
        let label = taskbar::label(setting);
        let display = if setting.accepts(value) {
            taskbar::value_label(setting, Some(value))
        } else {
            "Không hỗ trợ, sẽ bỏ qua".into()
        };
        text.push_str(&format!("\n{label}: {display}"));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use customize_windows_core::taskbar_settings::{Setting, Value};

    #[test]
    fn preview_distinguishes_missing_and_unsupported_values() {
        let profile = Profile {
            id: "a".into(),
            name: "A".into(),
            updated_at: String::new(),
            taskbar: vec![
                (Setting::Search, Value::Missing),
                (Setting::Alignment, Value::Number(99)),
            ],
            window_manager: WindowManagerConfig::default(),
        };
        let preview = profile_details(&profile);
        assert!(preview.contains("Mặc định Windows"));
        assert!(preview.contains("sẽ bỏ qua"));
        assert!(preview.contains("Ctrl+Alt+T"));
    }
}
