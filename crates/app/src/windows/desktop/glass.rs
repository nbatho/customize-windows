use super::{Action, Desktop, Rect, Setting, Style, Surface, Value, dropdown};
use crate::windows::{
    glass::{self, Frames},
    registry::high_contrast,
    taskbar_background::shell_glass::Session,
};
use customize_windows_core::glass::{Surface as Target, TINTS};
use std::borrow::Cow;
use windows_sys::Win32::Foundation::HWND;

pub(super) const NAV: usize = 750;
pub(super) const FIRST: usize = NAV + 1;
const ENABLE: usize = FIRST;
const RESTORE: usize = FIRST + 1;
const FRAME: usize = FIRST + 2;
const UNDO_FRAME: usize = FIRST + 3;
const PANES: usize = FIRST + 4;
const TINT: usize = FIRST + 5;
const LAST_TINT: usize = TINT + 3;
const TOGGLE: usize = TINT + 4;
const LAST_PANEL: usize = TOGGLE + 2;
pub(super) const LAST: usize = TOGGLE + 3;

pub(super) struct Panel {
    pub frames: Frames,
    pub note: String,
    pub contrast: bool,
    pub sessions: [Session; 3],
    tints: [u8; 4],
}

impl Default for Panel {
    fn default() -> Self {
        Self {
            frames: Frames::default(),
            note: String::new(),
            contrast: false,
            sessions: Default::default(),
            tints: [50, 50, 50, 65],
        }
    }
}

impl Panel {
    pub fn refresh(&mut self) {
        self.contrast = !matches!(high_contrast(), Ok(false));
        self.frames.inspect();
    }
    pub fn active(&self) -> bool {
        self.sessions.iter().any(Session::active)
    }
    pub fn stop(&mut self) {
        for session in &mut self.sessions {
            session.stop();
        }
    }
}

impl Desktop {
    pub(super) fn reconcile_glass(&mut self) {
        if !self.taskbar.changed(Setting::Transparency)
            && self.taskbar.value(Setting::Transparency) != Some(Value::On)
        {
            self.glass.stop();
            if self.glass.frames.pending {
                self.glass.note = self.glass.frames.run(self.build, false);
            }
        }
    }
    pub(super) fn glass_controls(
        &self,
        x: i32,
        width: i32,
        y: i32,
        add: &mut impl FnMut(usize, Cow<'static, str>, Rect, Style, bool),
    ) {
        let right = x + width;
        let setting = Setting::Transparency;
        let available =
            !self.busy() && self.taskbar.available(setting) && !self.taskbar.changed(setting);
        let on = self.taskbar.value(setting) == Some(Value::On);
        let supported = available && on && !self.glass.contrast && glass::supported(self.build);
        let normal = Style::Outlined(Surface::Card);
        let action = Style::Tonal(Surface::Card);
        add(
            ENABLE,
            if on {
                "Đã bật"
            } else {
                "Bật hiệu ứng"
            }
            .into(),
            Rect(right - 276, 161, 124, 34),
            action,
            available && !on && !self.glass.contrast,
        );
        add(
            RESTORE,
            "Khôi phục".into(),
            Rect(right - 142, 161, 122, 34),
            normal,
            available && self.taskbar.saved(setting).is_some(),
        );
        add(
            FRAME,
            "Chỉ khung".into(),
            Rect(right - 276, 242, 124, 34),
            action,
            supported && !self.glass.frames.pending,
        );
        add(
            UNDO_FRAME,
            "Trả nền gốc".into(),
            Rect(right - 142, 242, 122, 34),
            normal,
            self.glass.frames.pending,
        );
        add(
            PANES,
            "Áp dụng".into(),
            Rect(right - 142, 303, 122, 34),
            action,
            supported,
        );
        for (i, tint) in self.glass.tints.iter().enumerate() {
            let top = if i == 0 {
                303
            } else {
                389 + (i as i32 - 1) * 70
            };

            let active = i > 0 && self.glass.sessions[i - 1].active();
            add(
                TINT + i,
                format!("Màu  {tint}%   ▾").into(),
                Rect(right - 276, top, 124, 34),
                normal,
                supported && !active,
            );
            if i > 0 {
                let session = &self.glass.sessions[i - 1];
                add(
                    TOGGLE + i - 1,
                    session.label().into(),
                    Rect(right - 142, top, 122, 34),
                    if active { normal } else { action },
                    active || supported,
                );
            }
        }
        if self.glass.active() {
            add(
                LAST,
                "Trả nền các bảng".into(),
                Rect(right - 170, y, 170, 32),
                Style::Outlined(Surface::Footer),
                true,
            );
        }
    }

    pub(super) fn glass_state(&self) -> &str {
        if self.glass.contrast {
            return "Tương phản cao đang bật hoặc không đọc được trạng thái.";
        }
        if self.taskbar.changed(Setting::Transparency) {
            return "Có thay đổi trong suốt đang chờ ở Thanh tác vụ.";
        }
        if let Some(reason) = self.taskbar.unavailable_reason(Setting::Transparency) {
            return reason;
        }
        if self.taskbar.busy() {
            return "Windows đang xử lý…";
        }
        if !glass::supported(self.build) {
            return "Bản dựng này chỉ hỗ trợ công tắc chung của Windows.";
        }
        "Dùng chung với Taskbar. Bật trước khi chỉnh từng vùng bên dưới."
    }

    pub(super) fn glass_command(&mut self, window: HWND, id: usize) {
        match id {
            ENABLE | RESTORE => {
                if self.busy()
                    || self.taskbar.changed(Setting::Transparency)
                    || !self.taskbar.available(Setting::Transparency)
                {
                    return;
                }
                if id == ENABLE
                    && (!matches!(high_contrast(), Ok(false))
                        || self.taskbar.value(Setting::Transparency) == Some(Value::On))
                {
                    return;
                }
                let action = if id == ENABLE {
                    Action::EnableGlass
                } else {
                    Action::RestoreGlass
                };
                self.start_settings(window, action);
                self.glass.note = self
                    .taskbar
                    .details
                    .first()
                    .unwrap_or(&self.taskbar.feedback)
                    .clone();
            }
            FRAME | UNDO_FRAME | PANES => {
                let panes = (id == PANES).then_some((window, self.glass.tints[0]));
                self.glass.note = self.glass.frames.set(self.build, id != UNDO_FRAME, panes);
            }
            TOGGLE..=LAST_PANEL => {
                let i = id - TOGGLE;

                self.glass.sessions[i].toggle(
                    window,
                    self.build,
                    Target::ALL[i],
                    self.glass.tints[i + 1],
                );
                self.glass.note.clear();
            }
            TINT..=LAST_TINT => {
                let Some(anchor) = self.buttons.iter().find(|b| b.id == id) else {
                    return;
                };
                let value = &mut self.glass.tints[id - TINT];
                let labels = TINTS.map(|n| format!("{n}%"));
                let checked = TINTS.iter().position(|t| t == value);
                if let Some(i) = dropdown::choose(
                    window,
                    anchor.window,
                    labels.iter().map(String::as_str),
                    checked,
                    self.dark,
                    true,
                ) {
                    *value = TINTS[i];
                    self.glass.note = "Chọn Áp dụng ở hàng tương ứng để dùng mức màu mới.".into();
                }
            }
            _ => self.glass.stop(),
        }
        self.layout(window);
    }
}
