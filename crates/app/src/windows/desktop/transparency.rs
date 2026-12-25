//! Controls for the current opacity session. Editing never changes other apps
//! until the user explicitly applies the draft.
use super::{
    CaptionKind, Desktop, Icon, Page, Rect, Style, Surface, SwitchNote, TASKBAR_BACKGROUND_GROUP,
    Viewport, dropdown, window_manager,
};
use crate::windows::window_manager::opacity::Session;
use customize_windows_core::taskbar::WindowsBuild;
use customize_windows_core::window_opacity::{MIN, Rules, STEP, step};
use std::borrow::Cow;
use std::ptr::null;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Gdi::InvalidateRect;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows_sys::Win32::UI::WindowsAndMessaging::{WM_LBUTTONDOWN, WM_LBUTTONUP};

pub(super) const NAV: usize = 720;
pub(super) const FIRST: usize = NAV + 1;
const WHEEL: usize = FIRST;
const PICK: usize = FIRST + 1;
const ADD: usize = FIRST + 2;
const REMOVE: usize = FIRST + 3;
const APPLY: usize = FIRST + 4;
const STOP: usize = FIRST + 5;
const TASKBAR: usize = FIRST + 6;
const WINDOWS: usize = FIRST + 7;
const ADJUST: usize = FIRST + 8;
pub(super) const LAST: usize = ADJUST + 7;

#[derive(Default)]
pub(super) struct Panel {
    pub draft: Rules,
    pub session: Session,
    pub drag: Option<usize>,
    selected: usize,
}

pub(super) fn track(x: i32, width: i32, index: usize) -> Rect {
    let y = if index == 3 {
        556
    } else {
        210 + index as i32 * 44
    };
    Rect(x + 252, y, width - 390, 4)
}

impl Panel {
    pub fn rows(&self) -> impl Iterator<Item = (&'static str, u8)> {
        let [focused, background, maximized] = self.draft.levels;
        [
            ("Đang sử dụng", focused),
            ("Mất tiêu điểm", background),
            ("Đã phóng to", maximized),
        ]
        .into_iter()
        .chain(
            self.draft
                .apps
                .get(self.selected)
                .map(|(_, value)| ("Mức riêng", *value)),
        )
    }

    fn level(&mut self, index: usize) -> Option<&mut u8> {
        if index == 3 {
            self.draft
                .apps
                .get_mut(self.selected)
                .map(|(_, level)| level)
        } else {
            self.draft.levels.get_mut(index)
        }
    }

    pub fn status(&self, build: Option<WindowsBuild>) -> String {
        if self.session.failed {
            return self.session.note.clone();
        }
        if !build.is_some_and(WindowsBuild::is_lab_target) {
            return "Chưa hỗ trợ bản dựng này. Vẫn có thể khôi phục phiên cũ.".into();
        }
        if self.session.dirty(&self.draft) {
            return "Có thay đổi chưa áp dụng. Cửa sổ vẫn dùng mức trước đó.".into();
        }
        if !self.session.note.is_empty() {
            return self.session.note.clone();
        }
        "Chỉ áp dụng trong phiên. Thoát hẳn để khôi phục.".into()
    }

    pub fn controls(
        &self,
        x: i32,
        width: i32,
        btn_y: i32,
        supported: bool,
        add: &mut impl FnMut(usize, Cow<'static, str>, Rect, Style, bool),
    ) {
        let right = x + width;
        for (id, label, dx, w) in [
            (WINDOWS, "Kính mờ Windows", 310, 160),
            (TASKBAR, "Nền Taskbar", 142, 142),
        ] {
            add(
                id,
                label.into(),
                Rect(right - dx, 105, w, 32),
                Style::Outlined(Surface::Canvas),
                true,
            );
        }
        for (i, (title, _)) in self.rows().enumerate() {
            let Rect(tx, y, w, _) = track(x, width, i);
            for (offset, symbol, left) in [(0, "−", tx - 46), (1, "+", tx + w + 18)] {
                add(
                    ADJUST + 2 * i + offset,
                    format!("{title} {symbol} 5%").into(),
                    Rect(left, y - 11, 26, 26),
                    Style::Caption(CaptionKind::Step(symbol)),
                    supported,
                );
            }
        }
        add(
            WHEEL,
            "Alt + con lăn chuột".into(),
            Rect(x, 340, width, 64),
            Style::SwitchRow {
                icon: Icon::Keyboard,
                on: self.draft.wheel,
                note: SwitchNote::Static(
                    "Chỉnh cửa sổ đang dùng theo bước 5%. Áp dụng lại để bỏ các mức chỉnh tay.",
                ),
                outer: Surface::Canvas,
                highlight_when_on: false,
            },
            supported,
        );
        let selected = self.draft.apps.get(self.selected);
        let name = selected.map_or("Chưa chọn ứng dụng", |(name, _)| name.as_str());
        add(
            PICK,
            format!("{name}   ▾").into(),
            Rect(x + 20, 484, width - 346, 34),
            Style::Outlined(Surface::Card),
            supported && selected.is_some(),
        );
        add(
            ADD,
            "Thêm tệp .exe…".into(),
            Rect(right - 314, 484, 146, 34),
            Style::Tonal(Surface::Card),
            supported,
        );
        add(
            REMOVE,
            "Xóa quy tắc".into(),
            Rect(right - 158, 484, 138, 34),
            Style::Outlined(Surface::Card),
            supported && selected.is_some(),
        );
        add(
            STOP,
            "Tắt và khôi phục".into(),
            Rect(right - 280, btn_y, 158, 32),
            Style::Outlined(Surface::Footer),
            true,
        );
        add(
            APPLY,
            "Áp dụng".into(),
            Rect(right - 112, btn_y, 112, 32),
            Style::Filled(Surface::Footer),
            supported,
        );
    }
}

impl Desktop {
    pub(super) fn transparency_command(&mut self, window: HWND, id: usize) {
        let panel = &mut self.transparency;
        match id {
            TASKBAR | WINDOWS => {
                if id == TASKBAR {
                    self.taskbar_group = TASKBAR_BACKGROUND_GROUP;
                    self.navigate(window, Page::Taskbar);
                } else {
                    self.navigate(window, Page::Glass);
                }
                return;
            }
            STOP => panel.session.stop(),
            APPLY => panel.session.apply(
                window,
                self.build,
                &panel.draft,
                &self.window_manager.config,
            ),
            WHEEL => panel.draft.wheel = !panel.draft.wheel,
            PICK => {
                let Some(anchor) = self.buttons.iter().find(|button| button.id == id) else {
                    return;
                };
                if let Some(index) = dropdown::choose(
                    window,
                    anchor.window,
                    panel.draft.apps.iter().map(|(name, _)| name.as_str()),
                    Some(panel.selected),
                    self.dark,
                    false,
                ) {
                    panel.selected = index;
                }
            }
            ADD => {
                let Some(path) = window_manager::pick_executable(window) else {
                    return;
                };
                let name = path.file_name().and_then(|s| s.to_str()).unwrap_or("");
                if self.window_manager.config.is_excluded(name) {
                    panel
                        .session
                        .error("Ứng dụng thuộc danh sách ngoại lệ trong Quản lý cửa sổ.");
                } else {
                    match panel.draft.select_or_add(name) {
                        Ok(index) => panel.selected = index,
                        Err(reason) => panel.session.error(reason),
                    }
                }
            }
            REMOVE if panel.selected < panel.draft.apps.len() => {
                panel.draft.apps.remove(panel.selected);
                panel.selected = panel.selected.min(panel.draft.apps.len().saturating_sub(1));
            }
            ADJUST..=LAST => {
                let offset = id - ADJUST;
                if let Some(level) = panel.level(offset / 2) {
                    *level = step(*level, if offset % 2 == 0 { -1 } else { 1 });
                }
            }
            _ => return,
        }
        self.layout(window);
    }

    pub(super) fn transparency_input(
        &mut self,
        window: HWND,
        viewport: &Viewport,
        msg: u32,
        x: i32,
        y: i32,
    ) -> bool {
        if self.page != Page::Transparency || !self.build.is_some_and(WindowsBuild::is_lab_target) {
            return false;
        }
        let left = self.left(viewport);
        let width = viewport.width - left - 28;
        let panel = &mut self.transparency;
        if msg == WM_LBUTTONDOWN {
            panel.drag = (0..panel.rows().count()).find(|&index| {
                let Rect(tx, ty, w, _) = track(left, width, index);
                (tx - 9..=tx + w + 9).contains(&x) && (ty - 13..=ty + 15).contains(&y)
            });
            if panel.drag.is_some() {
                // SAFETY: The owner handles button-up and capture loss on this UI thread.
                unsafe {
                    SetCapture(window);
                }
            }
        }
        let Some(index) = panel.drag else {
            return false;
        };
        let Rect(tx, _, w, _) = track(left, width, index);
        let steps = i32::from((100 - MIN) / STEP);
        if let Some(level) = panel.level(index) {
            *level = step(MIN, ((x - tx).clamp(0, w) * steps + w / 2) / w);
        }
        // SAFETY: Redraw the live owner and release only its own drag capture.
        unsafe {
            InvalidateRect(window, null(), 0);
            if msg == WM_LBUTTONUP {
                panel.drag = None;
                ReleaseCapture();
            }
        }
        true
    }
}
