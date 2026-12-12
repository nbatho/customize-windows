use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    DT_CENTER, DT_LEFT, FW_MEDIUM, FW_NORMAL, FW_SEMIBOLD, HDC,
};
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_FOCUS};
use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowTextW;
use windows_sys::w;

use super::palette::Palette;
use super::{
    LabelPlacement, NEXT, PLAY, PREVIOUS, Rect, State, draw_icon, fill, label, rounded, scale,
    system,
};

pub(super) const WIDTH: i32 = 776;
pub(super) const HEIGHT: i32 = 296;
pub(super) const RADIUS: i32 = 24;
pub(super) const VOLUME: i32 = 129;
pub(super) const TRACK: i32 = 130;
pub(super) const WINDOWS: [i32; system::WINDOW_LIMIT] = [131, 132, 133];

const MARGIN: i32 = 24;
const GAP: i32 = 10;
const BODY_TOP: i32 = 65;
const CARD_HEIGHT: i32 = 190;
const MUSIC_ICON: &[u8] = include_bytes!("../../../../assets/desktop/figma/music.bgra");

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Tab {
    Overview,
    Media,
    Performance,
    Workspaces,
}

impl Tab {
    const ALL: [(Self, *const u16); 4] = [
        (Self::Overview, w!("Tổng quan")),
        (Self::Media, w!("Trình phát")),
        (Self::Performance, w!("Hiệu năng")),
        (Self::Workspaces, w!("Bàn làm việc")),
    ];

    pub fn id(self) -> i32 {
        125 + self as i32
    }

    pub fn from_id(id: i32) -> Option<Self> {
        Self::ALL
            .into_iter()
            .map(|(tab, _)| tab)
            .find(|tab| tab.id() == id)
    }
}

pub(super) fn controls() -> impl Iterator<Item = (i32, *const u16)> {
    Tab::ALL
        .into_iter()
        .map(|(tab, name)| (tab.id(), name))
        .chain([(VOLUME, w!("Âm lượng")), (TRACK, w!("Mở Trình phát"))])
        .chain(WINDOWS.into_iter().map(|id| (id, w!("Ứng dụng đang mở"))))
}

fn two_columns(width: i32) -> [Rect; 2] {
    let available = (width - 2 * MARGIN - GAP).max(2);
    let col = available / 2;
    [
        Rect(MARGIN, BODY_TOP, col, CARD_HEIGHT),
        Rect(MARGIN + col + GAP, BODY_TOP, available - col, CARD_HEIGHT),
    ]
}

fn columns(width: i32) -> [Rect; 3] {
    let available = (width - 2 * MARGIN - 2 * GAP).max(3);
    let col = available / 3;
    [
        Rect(MARGIN, BODY_TOP, col, CARD_HEIGHT),
        Rect(MARGIN + col + GAP, BODY_TOP, col, CARD_HEIGHT),
        Rect(
            MARGIN + 2 * (col + GAP),
            BODY_TOP,
            available - 2 * col,
            CARD_HEIGHT,
        ),
    ]
}

fn overview_columns(width: i32) -> (Rect, Rect, Option<Rect>) {
    let wide = width >= 620;
    let left = (width / 5).clamp(70, 154);
    let right = if wide { 176 } else { 0 };
    let center_x = MARGIN + left + GAP;
    let center = (width - MARGIN - center_x - if wide { right + GAP } else { 0 }).max(1);
    (
        Rect(MARGIN, BODY_TOP, left, CARD_HEIGHT),
        Rect(center_x, BODY_TOP, center, CARD_HEIGHT),
        wide.then(|| Rect(center_x + center + GAP, BODY_TOP, right, CARD_HEIGHT)),
    )
}

fn media_card(width: i32) -> Rect {
    let art = if width >= 500 { CARD_HEIGHT + 14 } else { 0 };
    Rect(
        MARGIN + art,
        BODY_TOP,
        (width - 2 * MARGIN - art).max(1),
        CARD_HEIGHT,
    )
}

pub(super) fn control_rect(tab: Tab, id: i32, width: i32, window_count: usize) -> Option<Rect> {
    if let Some(other) = Tab::from_id(id) {
        let step = ((width - 2 * MARGIN) / 4).max(1);
        return Some(Rect(MARGIN + step * other as i32, 10, step, 38));
    }
    match (tab, id) {
        (Tab::Overview, VOLUME) => {
            let (Rect(x, y, w, _), _, _) = overview_columns(width);
            Some(Rect(x, y + 100, w, 90))
        }
        (Tab::Overview, TRACK) => overview_columns(width).2,
        (Tab::Media, PREVIOUS | PLAY | NEXT) => {
            let Rect(x, y, _, _) = media_card(width);
            let (offset, w) = match id {
                PREVIOUS => (14, 36),
                PLAY => (57, 50),
                _ => (114, 36),
            };
            Some(Rect(x + offset, y + 82, w, 32))
        }
        (Tab::Workspaces, _) => WINDOWS
            .iter()
            .position(|button| *button == id)
            .filter(|&index| index < window_count)
            .map(|index| columns(width)[index]),
        _ => None,
    }
}

struct Surface<'a> {
    window: HWND,
    dc: HDC,
    state: &'a State,
    width: i32,
}

impl Surface<'_> {
    fn rect(&self, Rect(x, y, w, h): Rect) -> RECT {
        let px = |n| scale(self.window, n);
        RECT {
            left: px(x),
            top: px(y),
            right: px(x + w),
            bottom: px(y + h),
        }
    }

    fn card(&self, rect: Rect) {
        rounded(
            self.dc,
            &self.rect(rect),
            scale(self.window, 30),
            Palette::DRAWER.surface,
            None,
        );
    }

    fn caption(&self, rect: Rect, value: &str, size: i32, emphasis: bool, align: u32) {
        label(
            self.window,
            self.dc,
            &mut self.rect(rect),
            value,
            (size, if emphasis { FW_SEMIBOLD } else { FW_MEDIUM }),
            if emphasis {
                Palette::DRAWER.ink
            } else {
                Palette::DRAWER.quiet
            },
            LabelPlacement::Text(align),
        );
    }

    fn meter(&self, Rect(x, y, w, h): Rect, percent: u8) {
        rounded(
            self.dc,
            &self.rect(Rect(x, y, w, h)),
            scale(self.window, h),
            Palette::DRAWER.tonal,
            None,
        );
        rounded(
            self.dc,
            &self.rect(Rect(x, y, w * i32::from(percent) / 100, h)),
            scale(self.window, h),
            Palette::DRAWER.accent,
            None,
        );
    }

    fn overview(&self) {
        let (Rect(x, y, w, _), calendar, _) = overview_columns(self.width);
        self.card(Rect(x, y, w, 90));
        self.caption(
            Rect(x + 13, y + 11, w - 26, 34),
            &self.state.time,
            28,
            true,
            DT_LEFT,
        );
        self.caption(
            Rect(x + 13, y + 48, w - 26, 22),
            &super::date_text(),
            12,
            false,
            DT_LEFT,
        );
        self.calendar(calendar);
    }

    fn calendar(&self, card @ Rect(x, y, w, _): Rect) {
        let date = system::local_date();
        let month = u32::from(date.wMonth);
        let year = u32::from(date.wYear);
        let today = u32::from(date.wDay);
        let last = match month {
            2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
            2 => 28,
            4 | 6 | 9 | 11 => 30,
            _ => 31,
        };
        let first = (u32::from(date.wDayOfWeek) + 13 - today.saturating_sub(1) % 7) % 7;
        self.card(card);
        self.caption(
            Rect(x + 12, y + 8, w - 24, 24),
            &format!("Tháng {month}, {year}"),
            16,
            true,
            DT_LEFT,
        );
        let step = (w - 18) / 7;
        for (column, day) in ["T2", "T3", "T4", "T5", "T6", "T7", "CN"]
            .into_iter()
            .enumerate()
        {
            self.caption(
                Rect(x + 9 + step * column as i32, y + 35, step, 18),
                day,
                11,
                false,
                DT_CENTER,
            );
        }
        for day in 1..=last {
            let index = first + day - 1;
            let bounds = Rect(
                x + 9 + step * (index % 7) as i32,
                y + 55 + 19 * (index / 7) as i32,
                step,
                18,
            );
            if day == today {
                let mut area = self.rect(bounds);
                rounded(
                    self.dc,
                    &area,
                    scale(self.window, 8),
                    Palette::DRAWER.accent,
                    None,
                );
                label(
                    self.window,
                    self.dc,
                    &mut area,
                    &day.to_string(),
                    (11, FW_SEMIBOLD),
                    Palette::DRAWER.on_accent,
                    LabelPlacement::Text(DT_CENTER),
                );
            } else {
                self.caption(bounds, &day.to_string(), 11, true, DT_CENTER);
            }
        }
    }

    fn media(&self) {
        let card @ Rect(x, y, w, _) = media_card(self.width);
        if x > MARGIN {
            let art = Rect(MARGIN, y, CARD_HEIGHT, CARD_HEIGHT);
            rounded(
                self.dc,
                &self.rect(art),
                scale(self.window, 30),
                Palette::DRAWER.tonal,
                None,
            );
            draw_icon(
                self.dc,
                self.window,
                self.rect(art),
                56,
                MUSIC_ICON,
                Palette::DRAWER.accent,
            );
        }
        self.card(card);
        let (title, artist) = self.state.track_text();
        self.caption(Rect(x + 14, y + 12, w - 28, 32), title, 24, true, DT_LEFT);
        self.caption(Rect(x + 14, y + 46, w - 28, 22), artist, 13, false, DT_LEFT);
        if let Some(volume) = self.state.volume {
            self.meter(
                Rect(x + 14, y + 135, w - 28, 5),
                if volume.muted { 0 } else { volume.percent },
            );
            let text = if volume.muted {
                "Âm lượng thiết bị · tắt tiếng".into()
            } else {
                format!("Âm lượng thiết bị · {}%", volume.percent)
            };
            self.caption(Rect(x + 14, y + 147, w - 28, 24), &text, 12, false, DT_LEFT);
        }
    }

    fn performance(&self) {
        let memory = self.state.usage.memory;
        let percent = memory.map(|(used, total)| (used.saturating_mul(100) / total) as u8);
        let gib = |bytes| bytes as f64 / (1024.0 * 1024.0 * 1024.0);
        let rows = [
            (
                "CPU",
                self.state.usage.cpu.map_or("—".into(), |p| format!("{p}%")),
                self.state.usage.cpu,
                "Mức sử dụng",
            ),
            (
                "RAM",
                memory.map_or("—".into(), |(used, _)| format!("{:.1} GB", gib(used))),
                percent,
                "Bộ nhớ đang dùng",
            ),
        ];
        for (Rect(x, y, w, _), (name, value, level, detail)) in
            two_columns(self.width).into_iter().zip(rows)
        {
            self.card(Rect(x, y, w, 145));
            self.caption(Rect(x + 14, y + 10, w - 28, 24), name, 15, true, DT_LEFT);
            self.caption(Rect(x + 14, y + 37, w - 28, 35), &value, 27, true, DT_LEFT);
            if let Some(level) = level {
                self.meter(Rect(x + 14, y + 81, w - 28, 5), level);
            }
            self.caption(Rect(x + 14, y + 93, w - 28, 23), detail, 12, false, DT_LEFT);
        }
    }
}

pub(super) fn paint(state: &State, dc: HDC, tab: Tab) {
    let surface = Surface {
        window: state.panel,
        dc,
        state,
        width: state.drawer_width(),
    };
    fill(
        dc,
        &surface.rect(Rect(MARGIN, 53, surface.width - 2 * MARGIN, 1)),
        Palette::DRAWER.border,
    );
    match tab {
        Tab::Overview => surface.overview(),
        Tab::Media => surface.media(),
        Tab::Performance => surface.performance(),
        Tab::Workspaces => {
            if state.windows.is_empty() {
                let empty = Rect(MARGIN, BODY_TOP, surface.width - 2 * MARGIN, CARD_HEIGHT);
                surface.card(empty);
                surface.caption(
                    Rect(
                        MARGIN + 16,
                        BODY_TOP + 76,
                        surface.width - 2 * MARGIN - 32,
                        24,
                    ),
                    "Chưa có cửa sổ đang mở",
                    14,
                    true,
                    DT_CENTER,
                );
                surface.caption(
                    Rect(
                        MARGIN + 16,
                        BODY_TOP + 102,
                        surface.width - 2 * MARGIN - 32,
                        20,
                    ),
                    "Mở một ứng dụng trên desktop để chuyển tiêu điểm nhanh tại đây.",
                    12,
                    false,
                    DT_CENTER,
                );
            } else {
                let summary = format!(
                    "Bấm cửa sổ để chuyển tiêu điểm · {} cửa sổ đang mở",
                    state.windows.len()
                );
                surface.caption(
                    Rect(MARGIN, 253, surface.width - 2 * MARGIN, 22),
                    &summary,
                    12,
                    false,
                    DT_LEFT,
                );
            }
        }
    }
}

impl State {
    pub(super) fn draw_drawer_tab(&self, item: &DRAWITEMSTRUCT, selected: bool, hot: bool) {
        let palette = Palette::DRAWER;
        let mut area = item.rcItem;
        let px = |value| scale(item.hwndItem, value);
        if hot || item.itemState & ODS_FOCUS != 0 {
            rounded(
                item.hDC,
                &area,
                px(12),
                palette.raised,
                (item.itemState & ODS_FOCUS != 0).then_some(palette.focus),
            );
        }
        if selected {
            let center = (area.left + area.right) / 2;
            fill(
                item.hDC,
                &RECT {
                    left: center - px(20),
                    right: center + px(20),
                    top: area.bottom - px(3),
                    bottom: area.bottom - px(1),
                },
                palette.accent,
            );
        }
        area.bottom -= px(5);
        let mut title = [0u16; 32];
        // SAFETY: The button is live and title owns the output buffer.
        let len = unsafe { GetWindowTextW(item.hwndItem, title.as_mut_ptr(), title.len() as i32) };
        label(
            item.hwndItem,
            item.hDC,
            &mut area,
            &String::from_utf16_lossy(&title[..len as usize]),
            (13, if selected { FW_SEMIBOLD } else { FW_NORMAL }),
            if selected {
                palette.accent
            } else {
                palette.quiet
            },
            LabelPlacement::Text(DT_CENTER),
        );
    }

    pub(super) fn draw_drawer_tile(&self, item: &DRAWITEMSTRUCT, hot: bool) {
        let p = Palette::DRAWER;
        let a = item.rcItem;
        let px = |value| scale(item.hwndItem, value);
        let focus = (item.itemState & ODS_FOCUS != 0).then_some(p.focus);
        rounded(
            item.hDC,
            &a,
            px(30),
            p.button_state(p.surface, p.ink, hot, false),
            focus,
        );
        let inset = px(13);
        let bounds = |top, height| RECT {
            left: a.left + inset,
            right: a.right - inset,
            top: a.top + px(top),
            bottom: a.top + px(top + height),
        };
        if item.CtlID as i32 == VOLUME {
            label(
                item.hwndItem,
                item.hDC,
                &mut bounds(8, 22),
                "Âm lượng",
                (13, FW_SEMIBOLD),
                p.accent,
                LabelPlacement::Text(DT_LEFT),
            );
            let meter = bounds(37, 5);
            let percent = self.volume.filter(|v| !v.muted).map_or(0, |v| v.percent);
            rounded(item.hDC, &meter, px(5), p.tonal, None);
            rounded(
                item.hDC,
                &RECT {
                    right: meter.left + (meter.right - meter.left) * i32::from(percent) / 100,
                    ..meter
                },
                px(5),
                p.accent,
                None,
            );
            let value = self.volume.map_or("Không có đầu ra".into(), |v| {
                if v.muted {
                    "Tắt tiếng".into()
                } else {
                    format!("{}%", v.percent)
                }
            });
            label(
                item.hwndItem,
                item.hDC,
                &mut bounds(51, 21),
                &value,
                (12, FW_NORMAL),
                p.quiet,
                LabelPlacement::Text(DT_LEFT),
            );
        } else {
            let (title, artist) = self.track_text();
            label(
                item.hwndItem,
                item.hDC,
                &mut bounds(8, 22),
                "Đang phát",
                (13, FW_SEMIBOLD),
                p.accent,
                LabelPlacement::Text(DT_LEFT),
            );
            let art = bounds(36, 70);
            rounded(item.hDC, &art, px(20), p.tonal, None);
            draw_icon(item.hDC, item.hwndItem, art, 30, MUSIC_ICON, p.accent);
            label(
                item.hwndItem,
                item.hDC,
                &mut bounds(114, 24),
                title,
                (15, FW_SEMIBOLD),
                p.ink,
                LabelPlacement::Text(DT_LEFT),
            );
            label(
                item.hwndItem,
                item.hDC,
                &mut bounds(141, 21),
                artist,
                (12, FW_NORMAL),
                p.quiet,
                LabelPlacement::Text(DT_LEFT),
            );
        }
    }
}
