use super::{Action, Desktop, Rect, Setting, Style, Surface, Value, dropdown};
use crate::windows::{
    glass::{self, Frames, preferences},
    registry::high_contrast,
    taskbar_background::shell_glass::Session,
};
use customize_windows_core::glass::{
    EXPLORER_TINTS, ExplorerMode, NOTIFICATION_RADII, Preferences, Surface as Target, TINTS,
};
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
const RADIUS: usize = TOGGLE + 3;
const METHOD: usize = RADIUS + 1;
pub(super) const LAST: usize = METHOD + 1;

pub(super) struct Panel {
    pub frames: Frames,
    pub note: String,
    pub contrast: bool,
    pub sessions: [Session; 3],
    saved: Preferences,
    tints: [u8; 4],
    radius: u8,
    // Draw panes with the DLL inside Explorer on the next Apply.
    native: bool,
    // The same DLL also clears the command bar.
    bar: bool,
}

impl Default for Panel {
    fn default() -> Self {
        let saved = Preferences::default();
        Self {
            frames: Frames::default(),
            note: String::new(),
            contrast: false,
            sessions: Default::default(),
            saved,
            tints: [saved.explorer_tint, 50, 50, saved.notification_tint],
            radius: saved.radius,
            native: false,
            bar: false,
        }
    }
}

impl Panel {
    fn commit(&mut self, next: Preferences) {
        if self.saved == next {
            return;
        }
        if preferences::save(next).is_ok() {
            self.saved = next;
        } else {
            self.note = "Không lưu được kính mờ. Lần mở sau có thể dùng cấu hình cũ.".into();
        }
    }

    fn disable_notifications(&mut self) {
        self.sessions[2].stop();
        self.note.clear();
        self.commit(Preferences {
            notifications: false,
            ..self.saved
        });
    }

    pub fn stop_explorer(&mut self) {
        if self.frames.pending {
            self.note = self.frames.disable();
        }
    }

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
    pub(super) fn resume_glass(&mut self, window: HWND) {
        let Ok(saved) = preferences::load() else {
            self.glass.note = "Không đọc được cấu hình kính mờ. Chọn Áp dụng để lưu lại.".into();
            return;
        };
        // The test package starts once with the choice it has just checked.
        let saved = if glass::native::lab_bar(self.build) {
            let next = Preferences {
                explorer: ExplorerMode::Bar,
                ..saved
            };
            self.glass.commit(next);
            next
        } else {
            saved
        };
        let panel = &mut self.glass;
        panel.saved = saved;
        panel.tints[0] = saved.explorer_tint;
        panel.tints[3] = saved.notification_tint;
        panel.radius = saved.radius;
        panel.native = saved.explorer.native() && glass::native::supported(self.build);
        panel.bar = panel.native && saved.explorer == ExplorerMode::Bar;
        if !saved.notifications && saved.explorer == ExplorerMode::Off {
            return;
        }
        panel.refresh();
        if panel.contrast
            || !self.taskbar.available(Setting::Transparency)
            || self.taskbar.value(Setting::Transparency) != Some(Value::On)
            || self.taskbar.changed(Setting::Transparency)
        {
            panel.note = "Đã giữ cấu hình. Kiểm tra hiệu ứng Windows và tương phản cao.".into();
            return;
        }
        if saved.explorer != ExplorerMode::Off {
            // Keep the saved choice, but never load the DLL on a build that
            // hasn't been cleared for it.
            let mode = match saved.explorer {
                mode if mode.native() && !panel.native => ExplorerMode::Panes,
                mode => mode,
            };
            panel.note = panel
                .frames
                .resume(window, self.build, mode, saved.explorer_tint);
        }
        if saved.notifications && !panel.sessions[2].active() {
            panel.sessions[2].toggle(
                window,
                self.build,
                Target::Notifications,
                saved.notification_tint,
                saved.radius,
            );
        }
    }

    pub(super) fn explorer_opened(&mut self, window: HWND) {
        if self.glass.frames.retire_native() {
            self.glass.native = false;
            self.glass.bar = false;
            self.glass.commit(Preferences {
                explorer: ExplorerMode::Panes,
                ..self.glass.saved
            });
            self.glass.note = "Explorer vừa gặp lỗi khi có DLL. Đã chuyển về vẽ bên ngoài.".into();
        }
        self.glass.frames.opened(window, self.build);
        if self.glass.frames.refused {
            self.glass.note = "Không nạp được DLL. Đang vẽ từ bên ngoài như trước.".into();
        }
    }

    pub(super) fn reconcile_glass(&mut self) {
        if !self.taskbar.changed(Setting::Transparency)
            && self.taskbar.value(Setting::Transparency) != Some(Value::On)
        {
            self.glass.stop();
            self.glass.stop_explorer();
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
        let ready = available && on && !self.glass.contrast;
        let explorer = ready && glass::explorer_supported(self.build);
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
            explorer && !self.glass.frames.pending,
        );
        add(
            UNDO_FRAME,
            "Trả nền gốc".into(),
            Rect(right - 142, 242, 122, 34),
            normal,
            self.glass.frames.pending || self.glass.saved.explorer != ExplorerMode::Off,
        );
        add(
            PANES,
            "Áp dụng".into(),
            Rect(right - 142, 303, 122, 34),
            action,
            explorer,
        );
        for (i, tint) in self.glass.tints.iter().enumerate() {
            let top = if i == 0 {
                303
            } else {
                389 + (i as i32 - 1) * 70
            };

            let supported = if i == 0 {
                explorer
            } else {
                ready && glass::panel_supported(self.build, Target::ALL[i - 1])
            };
            let active = i > 0 && self.glass.sessions[i - 1].active();
            add(
                TINT + i,
                if *tint == 0 {
                    "Kính trong  ▾".into()
                } else {
                    format!("Màu  {tint}%   ▾").into()
                },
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
        if glass::native::supported(self.build) {
            add(
                METHOD,
                if self.glass.bar {
                    "Vẽ  Cả thanh lệnh ▾"
                } else if self.glass.native {
                    "Vẽ  Trong Explorer ▾"
                } else {
                    "Vẽ  Bên ngoài ▾"
                }
                .into(),
                Rect(right - 446, 303, 160, 34),
                normal,
                explorer,
            );
        }
        add(
            RADIUS,
            if self.glass.radius == 0 {
                "Nhòe  Gốc   ▾".into()
            } else {
                format!("Nhòe  {} DIP   ▾", self.glass.radius).into()
            },
            Rect(right - 430, 529, 144, 34),
            normal,
            ready
                && glass::panel_supported(self.build, Target::Notifications)
                && !self.glass.sessions[2].active(),
        );
        if self.glass.active() || self.glass.saved.notifications {
            add(
                LAST,
                if !self.glass.active() {
                    "Tắt tự bật Win+N"
                } else {
                    "Trả nền các bảng"
                }
                .into(),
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
        if !glass::explorer_supported(self.build) {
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
            UNDO_FRAME => {
                self.glass.note = self.glass.frames.disable();
                self.glass.commit(Preferences {
                    explorer: ExplorerMode::Off,
                    ..self.glass.saved
                });
            }
            FRAME | PANES => {
                let mode = if id == FRAME {
                    ExplorerMode::Frame
                } else if self.glass.native && glass::native::supported(self.build) {
                    if self.glass.bar {
                        ExplorerMode::Bar
                    } else {
                        ExplorerMode::Native
                    }
                } else {
                    ExplorerMode::Panes
                };
                let tint = self.glass.tints[0];
                match self.glass.frames.enable(window, self.build, mode, tint) {
                    Ok(note) => {
                        self.glass.note = note;
                        let mut next = self.glass.saved;
                        next.explorer = mode;
                        if mode.panes() {
                            next.explorer_tint = tint;
                        }
                        self.glass.commit(next);
                    }
                    Err(note) => self.glass.note = note.into(),
                }
            }
            LAST_PANEL if self.glass.sessions[2].active() => self.glass.disable_notifications(),
            TOGGLE..=LAST_PANEL => {
                let i = id - TOGGLE;

                self.glass.sessions[i].toggle(
                    window,
                    self.build,
                    Target::ALL[i],
                    self.glass.tints[i + 1],
                    self.glass.radius,
                );
                self.glass.note.clear();
                if Target::ALL[i] == Target::Notifications && self.glass.sessions[i].active() {
                    self.glass.commit(Preferences {
                        notifications: true,
                        notification_tint: self.glass.tints[i + 1],
                        radius: self.glass.radius,
                        ..self.glass.saved
                    });
                }
            }
            RADIUS | TINT..=LAST_TINT => {
                let Some(anchor) = self.buttons.iter().find(|b| b.id == id) else {
                    return;
                };
                let (value, choices): (&mut u8, &[u8]) = if id == RADIUS {
                    (&mut self.glass.radius, &NOTIFICATION_RADII)
                } else if id == TINT {
                    (&mut self.glass.tints[0], &EXPLORER_TINTS)
                } else {
                    (&mut self.glass.tints[id - TINT], &TINTS)
                };
                let labels: Vec<String> = choices
                    .iter()
                    .map(|&n| match (id, n) {
                        (RADIUS, 0) => "Gốc Windows".into(),
                        (RADIUS, _) => format!("+{n} DIP"),
                        (_, 0) => "Kính trong".into(),
                        _ => format!("{n}%"),
                    })
                    .collect();
                let checked = choices.iter().position(|t| t == value);
                if let Some(i) = dropdown::choose(
                    window,
                    anchor.window,
                    labels.iter().map(String::as_str),
                    checked,
                    self.dark,
                    true,
                ) {
                    *value = choices[i];
                    self.glass.note = "Chọn Áp dụng ở hàng tương ứng để dùng mức mới.".into();
                }
            }
            METHOD => {
                let Some(anchor) = self.buttons.iter().find(|b| b.id == id) else {
                    return;
                };
                if let Some(i) = dropdown::choose(
                    window,
                    anchor.window,
                    [
                        "Bên ngoài",
                        "Trong Explorer · DLL thử nghiệm",
                        "Trong Explorer và thanh New, Sort, View · thử nghiệm",
                    ]
                    .into_iter(),
                    Some(usize::from(self.glass.native) + usize::from(self.glass.bar)),
                    self.dark,
                    true,
                ) {
                    self.glass.native = i >= 1;
                    self.glass.bar = i == 2;
                    self.glass.note = if i == 2 {
                        "Không dùng cùng File Explorer Styler hoặc ExplorerBlurMica. Bấm Áp dụng."
                    } else {
                        "Chọn Áp dụng ở hàng này để đổi cách vẽ."
                    }
                    .into();
                }
            }
            LAST => {
                self.glass.disable_notifications();
                self.glass.stop();
            }
            _ => return,
        }
        self.layout(window);
    }
}
