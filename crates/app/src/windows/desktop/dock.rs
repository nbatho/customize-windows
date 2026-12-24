use super::{
    Desktop, Rect, Style, Surface, TASKBAR_APPS_GROUP, TASKBAR_DOCK_GROUP, TASKBAR_GROUP_CONTENT_Y,
    dropdown, window_manager,
};
use customize_windows_core::taskbar::TaskbarLayout;
use std::borrow::Cow;
use windows_sys::Win32::Foundation::HWND;

pub(super) const FIRST: usize = 700;
const LAST_FIELD: usize = FIRST + 6;
const PRESET: usize = FIRST + 14;
const LAYOUT_ONLY: usize = FIRST + 7;
const BOTH: usize = FIRST + 8;
const PICK: usize = FIRST + 9;
const ADD: usize = FIRST + 10;
const REMOVE: usize = FIRST + 11;
const FILL: usize = FIRST + 12;
const BORDER: usize = FIRST + 13;
pub(super) const LAST: usize = PRESET;

const FIELDS: [(&str, &[u8]); 7] = [
    ("Bo góc", &[0, 4, 8, 12, 16, 20, 24]),
    ("Lề hai bên", &[0, 4, 8, 12, 16, 24, 32, 48, 64, 96]),
    ("Lề dưới", &[0, 2, 4, 6, 8, 10]),
    ("Chiều cao", &[0, 36, 38, 40, 42, 44, 46, 48]),
    ("Biểu tượng", &[0, 16, 18, 20, 22, 24, 26, 28, 30, 32]),
    ("Rộng nút", &[0, 32, 36, 40, 44, 48, 52, 56, 64]),
    ("Cách nút", &[0, 2, 4, 6, 8, 10, 12]),
];
const PRESETS: [(&str, TaskbarLayout); 4] = [
    (
        "Windows",
        TaskbarLayout {
            radius: 0,
            spacing: 0,
            inset: 0,
            gap: 0,
            height: 0,
            icon: 0,
            button: 0,
        },
    ),
    (
        "Dock nổi",
        TaskbarLayout {
            radius: 16,
            spacing: 0,
            inset: 12,
            gap: 4,
            height: 40,
            icon: 0,
            button: 0,
        },
    ),
    (
        "Gọn",
        TaskbarLayout {
            radius: 8,
            spacing: 2,
            inset: 8,
            gap: 4,
            height: 36,
            icon: 18,
            button: 36,
        },
    ),
    (
        "Biểu tượng lớn",
        TaskbarLayout {
            radius: 12,
            spacing: 4,
            inset: 8,
            gap: 2,
            height: 44,
            icon: 32,
            button: 52,
        },
    ),
];

fn field(layout: &mut TaskbarLayout, index: usize) -> &mut u8 {
    match index {
        0 => &mut layout.radius,
        1 => &mut layout.inset,
        2 => &mut layout.gap,
        3 => &mut layout.height,
        4 => &mut layout.icon,
        5 => &mut layout.button,
        _ => &mut layout.spacing,
    }
}

fn size_label(value: u8) -> String {
    if value == 0 {
        "Windows".into()
    } else {
        format!("{value} DIP")
    }
}

impl Desktop {
    pub(super) fn dock_controls(
        &self,
        x: i32,
        width: i32,
        add: &mut impl FnMut(usize, Cow<'static, str>, Rect, Style, bool),
    ) {
        let bg = &self.taskbar_background;
        let editing = bg.configure();
        let col = (width - 16) / 3;
        let cell = |index: usize| {
            Rect(
                x + index as i32 % 3 * (col + 8),
                TASKBAR_GROUP_CONTENT_Y + index as i32 / 3 * 41,
                col,
                34,
            )
        };
        let normal = Style::Outlined(Surface::Footer);
        let primary = Style::Filled(Surface::Footer);
        let action = if bg.on() {
            "Tắt và khôi phục"
        } else {
            "Bật nền và bố cục"
        };
        let mut layout = bg.layout;
        if self.taskbar_group == TASKBAR_DOCK_GROUP {
            let size = (width - 24) / 4;
            let field_rect = |index: usize| {
                Rect(
                    x + index as i32 % 4 * (size + 8),
                    TASKBAR_GROUP_CONTENT_Y + index as i32 / 4 * 41,
                    size,
                    34,
                )
            };
            for (i, (name, _)) in FIELDS.iter().enumerate() {
                let value = size_label(*field(&mut layout, i));
                add(
                    FIRST + i,
                    format!("{name}  ·  {value}   ▾").into(),
                    field_rect(i + 1),
                    normal,
                    editing,
                );
            }
            let preset = PRESETS
                .iter()
                .find(|(_, p)| *p == layout)
                .map_or("Tùy chỉnh", |p| p.0);
            add(
                PRESET,
                format!("Mẫu  ·  {preset}   ▾").into(),
                field_rect(0),
                Style::Tonal(Surface::Footer),
                editing,
            );
            add(
                LAYOUT_ONLY,
                "Chỉ bật bố cục".into(),
                cell(7),
                normal,
                editing && layout != TaskbarLayout::default() && layout.valid(),
            );
        } else {
            let rules = &bg.appearance.rules;
            let current = rules.get(bg.selected_rule);
            let name = current.map_or("Chưa chọn ứng dụng", |rule| rule.executable.as_str());
            add(
                PICK,
                format!("{name}   ▾").into(),
                cell(0),
                normal,
                editing && !rules.is_empty(),
            );
            add(
                ADD,
                "Thêm tệp .exe…".into(),
                cell(1),
                Style::Tonal(Surface::Footer),
                editing,
            );
            add(
                REMOVE,
                "Xóa quy tắc".into(),
                cell(2),
                normal,
                editing && current.is_some(),
            );
            for (i, (id, title)) in [(FILL, "Độ đậm nền"), (BORDER, "Độ đậm viền")]
                .into_iter()
                .enumerate()
            {
                let value =
                    current.map_or_else(|| "—".to_string(), |rule| format!("{}%", rule.levels[i]));
                add(
                    id,
                    format!("{title}  ·  {value}   ▾").into(),
                    cell(i + 3),
                    normal,
                    editing && current.is_some(),
                );
            }
        }
        add(
            BOTH,
            action.into(),
            cell(8),
            primary,
            bg.available() && (bg.on() || layout.valid()),
        );
    }

    pub(super) fn dock_command(&mut self, window: HWND, id: usize) {
        let Some(button) = self
            .buttons
            .iter()
            .find(|button| button.id == id && button.enabled)
        else {
            return;
        };
        let anchor = button.window;
        let dark = self.dark;
        let choose = |labels: Vec<String>, selected| {
            dropdown::choose(
                window,
                anchor,
                labels.iter().map(String::as_str),
                selected,
                dark,
                false,
            )
        };
        let bg = &mut self.taskbar_background;
        if id == BOTH || id == LAYOUT_ONLY {
            bg.toggle_session(window, id == LAYOUT_ONLY);
            return;
        }
        if !bg.configure() {
            return;
        }
        let rules = &mut bg.appearance.rules;
        match id {
            FIRST..=LAST_FIELD => {
                let i = id - FIRST;
                let choices = FIELDS[i].1;
                let value = field(&mut bg.layout, i);
                let checked = choices.iter().position(|item| item == value);
                if let Some(index) =
                    choose(choices.iter().copied().map(size_label).collect(), checked)
                {
                    *value = choices[index];
                }
            }
            PRESET => {
                let checked = PRESETS.iter().position(|(_, layout)| *layout == bg.layout);
                if let Some(index) = choose(PRESETS.iter().map(|p| p.0.into()).collect(), checked) {
                    bg.layout = PRESETS[index].1;
                }
            }
            ADD => {
                let Some(path) = window_manager::pick_executable(window) else {
                    return;
                };
                let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
                    return;
                };
                if !path
                    .extension()
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
                {
                    return;
                }
                bg.selected_rule = bg.appearance.select_or_add_rule(name);
            }
            PICK => {
                if let Some(index) = choose(
                    rules.iter().map(|r| r.executable.clone()).collect(),
                    Some(bg.selected_rule),
                ) {
                    bg.selected_rule = index;
                }
            }
            REMOVE if bg.selected_rule < rules.len() => {
                rules.remove(bg.selected_rule);
                bg.selected_rule = bg.selected_rule.min(rules.len().saturating_sub(1));
            }
            FILL | BORDER => {
                if let Some(rule) = rules.get_mut(bg.selected_rule) {
                    let value = &mut rule.levels[id - FILL];
                    if let Some(index) = choose(
                        (0..=20).map(|i| format!("{}%", i * 5)).collect(),
                        Some(usize::from(*value) / 5),
                    ) {
                        *value = index as u8 * 5;
                    }
                }
            }
            _ => {}
        }
    }
}

pub(super) fn hint(desktop: &Desktop) -> &'static str {
    let bg = &desktop.taskbar_background;
    if !bg.configure() || bg.failed {
        return bg.note();
    }
    if !bg.layout.valid() {
        return "Giảm cỡ biểu tượng, chiều cao hoặc lề dưới để vừa khung Taskbar và nút.";
    }
    if desktop.taskbar_group == TASKBAR_APPS_GROUP {
        "Quy tắc theo tên .exe ưu tiên hơn nền thích ứng. Các mức khác dùng cấu hình ở Nền Taskbar."
    } else {
        "Chọn Chỉ bật bố cục để giữ nền Windows. Nếu dùng nền tùy chỉnh, tăng độ đậm để thấy góc bo."
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_round_trip_with_and_without_opacity() {
        for (name, mut layout) in PRESETS {
            for (index, (_, choices)) in FIELDS.iter().enumerate() {
                assert!(choices.contains(field(&mut layout, index)), "{name}");
            }
            for levels in [None, Some([75, 15])] {
                let decoded = TaskbarLayout::decode(layout.encode(levels));
                if levels.is_none() && layout == TaskbarLayout::default() {
                    assert!(decoded.is_none());
                } else {
                    assert!(decoded == Some((layout, levels)), "{name}");
                }
            }
        }
    }

    #[test]
    fn every_dropdown_combination_checks_fit_before_xaml_decode() {
        fn check(mut layout: TaskbarLayout, index: usize) {
            if let Some((_, choices)) = FIELDS.get(index) {
                for &choice in *choices {
                    *field(&mut layout, index) = choice;
                    check(layout, index + 1);
                }
                return;
            }
            let fits = layout.height + layout.gap <= 48
                && (layout.button == 0 || layout.icon + 4 <= layout.button);
            let levels = Some([0, 100]);
            let word = layout.encode(levels);
            assert_eq!(layout.valid(), fits, "{word:016x}");
            assert!(
                TaskbarLayout::decode(word) == fits.then_some((layout, levels)),
                "{word:016x}"
            );
        }
        check(TaskbarLayout::default(), 0);
    }
}
