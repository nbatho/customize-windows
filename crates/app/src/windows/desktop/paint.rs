use std::ptr::{copy_nonoverlapping, null_mut};

use customize_windows_core::taskbar_settings::{Setting, Value, conflicts};
use customize_windows_core::theme::{Setting as ThemeSetting, Value as ThemeValue};
use customize_windows_core::wallpaper::{Source, SourceChoice};
use windows_sys::Win32::Foundation::{COLORREF, HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows_sys::w;

use super::clock;
use super::frame::Viewport;
use super::taskbar::{label, value_label};
use super::{Button, CAPTION_HEIGHT, Desktop, Page, SLIDER_WIDTH, SLIDER_Y, WIDTH};

const INK: u32 = 0x1b1b1f;
const MUTED: u32 = 0x525860;
const ACCENT: u32 = 0x005fb8;
const BLUE_TEXT: u32 = 0x004c89;
const WHITE: u32 = 0xffffff;
const LINE: u32 = 0xdde1e5;
const CAPTION: u32 = 0xf3f6fa;
const SUBTLE: u32 = 0xe9edf2;
const SELECTED: u32 = 0xdfe6ed;
const WARNING: u32 = 0xfdf2da;
const AMBER: u32 = 0x764000;
const GREEN: u32 = 0x105b3f;

// Desktop Suite · M3 Dark. Store RGB here and convert only at the GDI boundary.
pub(super) mod m3 {
    pub const LOWEST: u32 = 0x0f0d13;
    pub const SURFACE: u32 = 0x141218;
    pub const LOW: u32 = 0x1d1b20;
    pub const CONTAINER: u32 = 0x211f26;
    pub const HIGH: u32 = 0x2b2930;
    pub const HIGHEST: u32 = 0x36343b;
    pub const OUTLINE: u32 = 0x938f99;
    pub const OUTLINE_VARIANT: u32 = 0x49454f;
    pub const INK: u32 = 0xe6e0e9;
    pub const QUIET: u32 = 0xcac4d0;
    pub const PRIMARY: u32 = 0xd0bcff;
    pub const ON_PRIMARY: u32 = 0x381e72;
    pub const TONAL: u32 = 0x4a4458;
    pub const ON_TONAL: u32 = 0xe8def8;
}

enum TaskbarControl {
    Switch(bool),
    Choice,
}

macro_rules! asset {
    ($name:literal) => {
        include_bytes!(concat!("../../../assets/desktop/", $name, ".bgra"))
    };
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Rect(pub i32, pub i32, pub i32, pub i32);

impl Rect {
    pub(super) fn scaled(self, scale: f64) -> RECT {
        let Self(x, y, width, height) = self;
        let px = |value| (f64::from(value) * scale).round() as i32;
        RECT {
            left: px(x),
            top: px(y),
            right: px(x + width),
            bottom: px(y + height),
        }
    }
}

#[derive(Clone, Copy)]
pub(super) enum Style {
    Caption(&'static str),
    Collapse,
    Nav(Page),
    Choice(bool),
    Setting(Setting),
    FastReveal,
    AltTab,
    Quiet,
    Secondary,
    Primary,
}

// Giá trị sẽ có sau khi áp dụng. Khóa chưa tồn tại dùng mặc định của Windows 11.
fn preview_number(desktop: &Desktop, setting: Setting, default: u32) -> u32 {
    match desktop.taskbar.value(setting) {
        Some(Value::Number(number)) => number,
        _ => default,
    }
}

fn preview_on(desktop: &Desktop, setting: Setting, default: bool) -> bool {
    match desktop.taskbar.value(setting) {
        Some(Value::On) => true,
        Some(Value::Off) => false,
        _ => default,
    }
}

fn preview_chips(desktop: &Desktop) -> Vec<(&'static [u8], i32, &'static str)> {
    let mut chips: Vec<(&[u8], i32, &str)> = vec![(asset!("small_panel"), 32, "")];
    if preview_on(desktop, Setting::Widgets, true) {
        chips.push((asset!("command_panel"), 32, ""));
    }
    match preview_number(desktop, Setting::Search, 2) {
        0 => {}
        1 => chips.push((asset!("small_search"), 32, "")),
        3 => chips.push((asset!("small_search"), 92, "Tìm kiếm")),
        _ => chips.push((asset!("small_search"), 140, "Tìm kiếm")),
    }
    if preview_on(desktop, Setting::TaskView, true) {
        chips.push((asset!("layers"), 32, ""));
    }
    match preview_number(desktop, Setting::Combine, 0) {
        // Không gộp: mỗi cửa sổ một nút, nên hai cửa sổ Explorer hiện tách nhau.
        2 => chips.extend([
            (&asset!("small_folder_blue")[..], 92, "Tài liệu"),
            (&asset!("small_folder_blue")[..], 92, "Dự án"),
            (&asset!("file")[..], 92, "Ghi chú"),
        ]),
        1 => chips.extend([
            (&asset!("small_folder_blue")[..], 92, "Explorer"),
            (&asset!("file")[..], 92, "Ghi chú"),
        ]),
        _ => chips.extend([
            (&asset!("small_folder_blue")[..], 32, ""),
            (&asset!("file")[..], 32, ""),
        ]),
    }
    chips
}

// Nút Khôi phục nói trước nó sẽ trả lại bao nhiêu mục.
fn restore_summary(desktop: &Desktop) -> String {
    let count = Setting::ALL
        .into_iter()
        .filter(|&setting| desktop.taskbar.saved(setting).is_some())
        .count()
        + usize::from(desktop.fast.can_restore())
        + usize::from(desktop.switch_event.is_some());
    match count {
        0 => "Chưa có mục nào để khôi phục.".into(),
        _ => format!("{count} mục có thể khôi phục về giá trị trước khi áp dụng."),
    }
}

// Chỉ hiện lưu ý của những mục người dùng đang đổi.
fn caveats(desktop: &Desktop) -> [Option<&'static str>; 3] {
    [
        desktop
            .taskbar
            .changed(Setting::CombineSecondary)
            .then_some("Gộp nút màn hình phụ chỉ có tác dụng khi taskbar hiện trên mọi màn hình."),
        (desktop.taskbar.changed(Setting::Search)
            && desktop.taskbar.value(Setting::Search) == Some(Value::Number(0)))
        .then_some("Ẩn nút Search vẫn cho phép tìm bằng Win+S."),
        desktop
            .taskbar
            .changed(Setting::Transparency)
            .then_some("Hiệu ứng trong suốt áp dụng cho cả Start và các bề mặt Windows khác."),
    ]
}

fn color(value: u32) -> COLORREF {
    ((value & 255) << 16) | (value & 0xff00) | ((value >> 16) & 255)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct SidebarPalette {
    rail: COLORREF,
    divider: COLORREF,
    toggle: COLORREF,
    selection: COLORREF,
    text: COLORREF,
    selected_text: COLORREF,
    indicator: COLORREF,
}

impl SidebarPalette {
    pub(super) fn read(dark: bool) -> Self {
        // SAFETY: GetSysColor reads the palette of the active contrast theme.
        unsafe {
            if super::super::theme::high_contrast().unwrap_or(false) {
                let rail = GetSysColor(COLOR_WINDOW);
                let text = GetSysColor(COLOR_WINDOWTEXT);
                let selected_text = GetSysColor(COLOR_HIGHLIGHTTEXT);
                return Self {
                    rail,
                    divider: text,
                    toggle: rail,
                    selection: GetSysColor(COLOR_HIGHLIGHT),
                    text,
                    selected_text,
                    indicator: selected_text,
                };
            }
        }
        if dark {
            return Self {
                rail: color(m3::LOW),
                divider: color(m3::LOW),
                toggle: color(m3::HIGH),
                selection: color(m3::TONAL),
                text: color(m3::INK),
                selected_text: color(m3::ON_TONAL),
                indicator: color(m3::PRIMARY),
            };
        }
        let (base, text, fallback) = (WHITE, INK, ACCENT);
        // Match the Figma layers by compositing the neutral text color over
        // the neutral background, then over the rail for interactive items.
        let rail = blend(base, text, 35);
        let selection = blend(rail, text, 85);
        let effective = super::super::theme::effective_color();
        let accent = effective.unwrap_or(0);
        let (accent_luminance, selection_luminance) = (luminance(accent), luminance(selection));
        let contrast = (accent_luminance.max(selection_luminance) + 0.05)
            / (accent_luminance.min(selection_luminance) + 0.05);
        Self {
            rail: color(rail),
            divider: color(blend(rail, text, 160)),
            toggle: color(blend(rail, text, 60)),
            selection: color(selection),
            text: color(text),
            selected_text: color(text),
            indicator: color(if effective.is_some() && contrast >= 3.0 {
                accent
            } else {
                fallback
            }),
        }
    }
}

fn blend(base: u32, ink: u32, amount: u32) -> u32 {
    [0, 8, 16].into_iter().fold(0, |rgb, shift| {
        let from = (base >> shift) & 255;
        let to = (ink >> shift) & 255;
        rgb | (((from * (1000 - amount) + to * amount + 500) / 1000) << shift)
    })
}

fn luminance(rgb: u32) -> f64 {
    [(16, 0.2126), (8, 0.7152), (0, 0.0722)]
        .into_iter()
        .map(|(shift, weight)| {
            let channel = f64::from((rgb >> shift) & 255) / 255.0;
            weight
                * if channel <= 0.04045 {
                    channel / 12.92
                } else {
                    ((channel + 0.055) / 1.055).powf(2.4)
                }
        })
        .sum()
}

pub(super) struct Canvas {
    dc: HDC,
    scale: f64,
    dark: bool,
}

impl Canvas {
    pub(super) fn new(dc: HDC, scale: f64, dark: bool) -> Self {
        Self { dc, scale, dark }
    }

    fn surface(&self, value: u32) -> COLORREF {
        color(if self.dark {
            match value {
                WHITE => m3::LOW,
                LINE => m3::OUTLINE_VARIANT,
                CAPTION => m3::LOWEST,
                SUBTLE => m3::HIGH,
                SELECTED => m3::TONAL,
                ACCENT => m3::PRIMARY,
                BLUE_TEXT => m3::TONAL,
                WARNING => 0x362a1a,
                0xf2f6fc | 0xf2f6fa => m3::SURFACE,
                0xf1f6f8 => m3::LOW,
                0xeff6ff | 0xe7f1fc => m3::TONAL,
                0xefcf88 => 0x6a4d28,
                0xa0b2c5 => 0x58677a,
                _ => value,
            }
        } else {
            value
        })
    }

    fn ink(&self, value: u32) -> COLORREF {
        color(if self.dark {
            match value {
                INK => m3::INK,
                MUTED => m3::QUIET,
                BLUE_TEXT => m3::PRIMARY,
                AMBER => 0xf6ca83,
                GREEN => 0x86d6b1,
                _ => value,
            }
        } else {
            value
        })
    }

    fn fill(&self, rect: Rect, fill: u32) {
        self.fill_color(rect, self.surface(fill));
    }

    fn fill_color(&self, rect: Rect, fill: COLORREF) {
        self.fill_pixels(&rect.scaled(self.scale), fill);
    }

    fn fill_pixels(&self, rect: &RECT, fill: COLORREF) {
        // SAFETY: The paint DC is borrowed for this call. FillRect does not take
        // ownership of the brush and the local RECT remains valid.
        unsafe {
            let brush = CreateSolidBrush(fill);
            FillRect(self.dc, rect, brush);
            DeleteObject(brush);
        }
    }

    fn card(&self, rect: Rect, fill: u32, border: u32, radius: i32) {
        self.card_color(rect, self.surface(fill), self.surface(border), radius);
    }

    fn card_color(&self, rect: Rect, fill: COLORREF, border: COLORREF, radius: i32) {
        let rect = rect.scaled(self.scale);
        let diameter = (f64::from(radius * 2) * self.scale).round() as i32;
        // SAFETY: Restore the previous objects before deleting brushes and pens.
        unsafe {
            let brush = CreateSolidBrush(fill);
            let pen = CreatePen(PS_SOLID, 1, border);
            if brush.is_null() || pen.is_null() {
                DeleteObject(brush);
                DeleteObject(pen);
                return;
            }
            let old_brush = SelectObject(self.dc, brush);
            let old_pen = SelectObject(self.dc, pen);
            RoundRect(
                self.dc,
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
                diameter,
                diameter,
            );
            SelectObject(self.dc, old_pen);
            SelectObject(self.dc, old_brush);
            DeleteObject(pen);
            DeleteObject(brush);
        }
    }

    fn text(&self, rect: Rect, value: &str, size: i32, weight: i32, ink: u32, alignment: u32) {
        self.text_color(
            rect,
            value,
            (size, weight, w!("Segoe UI")),
            self.ink(ink),
            alignment,
        );
    }

    fn text_color(
        &self,
        rect: Rect,
        value: &str,
        (size, weight, font_name): (i32, i32, *const u16),
        ink: COLORREF,
        alignment: u32,
    ) {
        if value.is_empty() {
            return;
        }
        let mut rect = rect.scaled(self.scale);
        let size = (f64::from(size) * self.scale).round().max(1.0) as i32;
        let value: Vec<u16> = value.encode_utf16().collect();
        // SAFETY: DrawTextW reads exactly value.len() UTF-16 units. The previous
        // font is restored before the owned font is deleted.
        unsafe {
            let font = CreateFontW(
                -size,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                OUT_DEFAULT_PRECIS as u32,
                CLIP_DEFAULT_PRECIS as u32,
                CLEARTYPE_QUALITY as u32,
                DEFAULT_PITCH as u32,
                font_name,
            );
            let old = if font.is_null() {
                null_mut()
            } else {
                SelectObject(self.dc, font)
            };
            let mode = SetBkMode(self.dc, TRANSPARENT as i32);
            let previous_color = SetTextColor(self.dc, ink);
            DrawTextW(
                self.dc,
                value.as_ptr(),
                value.len() as i32,
                &mut rect,
                DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | alignment,
            );
            SetTextColor(self.dc, previous_color);
            SetBkMode(self.dc, mode);
            if !font.is_null() {
                SelectObject(self.dc, old);
                DeleteObject(font);
            }
        }
    }

    fn label(&self, rect: Rect, value: &str, size: i32, weight: i32, ink: u32) {
        self.text(rect, value, size, weight, ink, DT_LEFT);
    }

    fn image(&self, rect: Rect, image: &[u8], opacity: u8) {
        self.bitmap(rect, image, opacity, None);
    }

    pub(super) fn bitmap(&self, rect: Rect, image: &[u8], opacity: u8, tint: Option<COLORREF>) {
        let width = i32::from_le_bytes(image[0..4].try_into().unwrap());
        let height = i32::from_le_bytes(image[4..8].try_into().unwrap());
        let pixels = &image[8..];
        assert_eq!(pixels.len(), width as usize * height as usize * 4);
        let rect = rect.scaled(self.scale);
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..BITMAPINFOHEADER::default()
            },
            ..BITMAPINFO::default()
        };
        // SAFETY: CreateDIBSection returns storage of exactly width * height *
        // four bytes for this top-down BGRA bitmap. The embedded asset length
        // is checked above. The memory DC and DIB are freed after the blend.
        unsafe {
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(self.dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() {
                return;
            }
            let source = CreateCompatibleDC(self.dc);
            if !source.is_null() {
                copy_nonoverlapping(pixels.as_ptr(), bits.cast(), pixels.len());
                if let Some(tint) = tint {
                    let [r, g, b, _] = tint.to_le_bytes();
                    let pixels = std::slice::from_raw_parts_mut(bits.cast::<u8>(), pixels.len());
                    for pixel in pixels.chunks_exact_mut(4) {
                        let alpha = u16::from(pixel[3]);
                        for (channel, color) in pixel[..3].iter_mut().zip([b, g, r]) {
                            *channel = ((u16::from(color) * alpha + 127) / 255) as u8;
                        }
                    }
                } else if self.dark && width <= 80 {
                    // DIB pixels are premultiplied. Keep alpha and brighten dark
                    // icon pixels toward their alpha so they read on dark cards.
                    let pixels = std::slice::from_raw_parts_mut(bits.cast::<u8>(), pixels.len());
                    for pixel in pixels.chunks_exact_mut(4) {
                        let alpha = pixel[3];
                        if pixel[..3].iter().copied().max().unwrap_or(0) < alpha.saturating_sub(25)
                        {
                            for channel in &mut pixel[..3] {
                                *channel += (alpha - *channel) / 2;
                            }
                        }
                    }
                }
                let old = SelectObject(source, bitmap);
                GdiAlphaBlend(
                    self.dc,
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    source,
                    0,
                    0,
                    width,
                    height,
                    BLENDFUNCTION {
                        BlendOp: AC_SRC_OVER as u8,
                        BlendFlags: 0,
                        SourceConstantAlpha: opacity,
                        AlphaFormat: AC_SRC_ALPHA as u8,
                    },
                );
                SelectObject(source, old);
                DeleteDC(source);
            }
            DeleteObject(bitmap);
        }
    }

    fn icon(&self, x: i32, y: i32, size: i32, image: &[u8]) {
        self.image(Rect(x, y, size, size), image, 255);
    }

    pub(super) fn button(&self, desktop: &Desktop, button: &Button, focused: bool, pressed: bool) {
        let Rect(_, _, width, height) = button.rect;
        let bounds = Rect(0, 0, width, height);
        let mut ink = INK;
        match button.style {
            Style::Caption(symbol) => {
                self.fill(bounds, if pressed { SELECTED } else { CAPTION });
                self.text(
                    bounds,
                    symbol,
                    16,
                    500,
                    if button.enabled { INK } else { MUTED },
                    DT_CENTER,
                );
            }
            Style::Collapse => {
                let palette = desktop.sidebar_palette;
                self.fill_color(bounds, palette.rail);
                let (fill, ink) = if pressed {
                    (palette.selection, palette.selected_text)
                } else {
                    (palette.toggle, palette.text)
                };
                self.card_color(bounds, fill, fill, 4);
                let icon = if desktop.collapsed {
                    asset!("expand")
                } else {
                    asset!("collapse")
                };
                self.bitmap(Rect(7, 7, 18, 18), icon, 255, Some(ink));
            }
            Style::Nav(page) => {
                let palette = desktop.sidebar_palette;
                let active = desktop.page.sidebar_page() == page;
                self.fill_color(bounds, palette.rail);
                if active || pressed {
                    self.card_color(bounds, palette.selection, palette.selection, height / 2);
                }
                if active && !self.dark {
                    self.card_color(
                        Rect(8, (height - 16) / 2, 4, 16),
                        palette.indicator,
                        palette.indicator,
                        2,
                    );
                }
                let ink = if active || pressed {
                    palette.selected_text
                } else {
                    palette.text
                };
                let icon: &[u8] = match page {
                    Page::Taskbar | Page::Theme => asset!("panel"),
                    Page::AdvancedTaskbar | Page::LiveWallpaper => asset!("layers"),
                    Page::StartNotifications => asset!("small_search"),
                    Page::Explorer => asset!("folder"),
                    Page::Wallpaper => asset!("wallpaper"),
                    Page::Icons => asset!("file"),
                    Page::Widgets => asset!("plus"),
                    Page::Background => asset!("shield"),
                    Page::Appearance | Page::Restore => asset!("history"),
                };
                self.bitmap(Rect(14, (height - 16) / 2, 16, 16), icon, 255, Some(ink));
                self.text_color(
                    Rect(38, 0, width - 46, height),
                    button.label,
                    (14, 400, w!("Segoe UI Variable Text")),
                    ink,
                    DT_LEFT,
                );
            }
            Style::Choice(selected) => {
                self.fill(bounds, 0xf2f6fc);
                self.card(
                    bounds,
                    if selected || pressed { 0xeff6ff } else { WHITE },
                    if selected { ACCENT } else { LINE },
                    6,
                );
                self.icon(
                    12,
                    (height - 17) / 2,
                    17,
                    if selected {
                        asset!("radio_on")
                    } else {
                        asset!("radio_off")
                    },
                );
                self.label(Rect(37, 0, width - 43, height), button.label, 14, 600, INK);
            }
            Style::Setting(setting) => {
                let control = match setting {
                    Setting::Alignment
                    | Setting::Combine
                    | Setting::CombineSecondary
                    | Setting::Search => TaskbarControl::Choice,
                    _ => TaskbarControl::Switch(desktop.taskbar.value(setting) == Some(Value::On)),
                };
                self.fill(bounds, 0xf2f6fa);
                self.taskbar_setting(
                    bounds,
                    button.label,
                    &desktop.taskbar.status(setting),
                    control,
                    button.enabled,
                    pressed,
                );
            }
            Style::FastReveal => {
                self.fill(bounds, 0xf2f6fa);
                self.taskbar_setting(
                    bounds,
                    "Hiện nhanh",
                    if desktop.taskbar.busy() {
                        "Đang xử lý…"
                    } else {
                        desktop.fast.status(desktop.auto_hide_selected())
                    },
                    TaskbarControl::Switch(desktop.fast.selected()),
                    button.enabled,
                    pressed,
                );
            }
            Style::AltTab => {
                self.fill(bounds, 0xf2f6fa);
                self.taskbar_setting(
                    bounds,
                    button.label,
                    desktop.alt_tab_status(),
                    TaskbarControl::Switch(desktop.switch_event.is_some()),
                    button.enabled,
                    pressed,
                );
            }
            Style::Quiet | Style::Secondary | Style::Primary => {
                let surface = if matches!(button.style, Style::Quiet) {
                    0xf2f6fa
                } else {
                    0xf1f6f8
                };
                self.fill(bounds, surface);
                match button.style {
                    Style::Quiet => {
                        if pressed {
                            self.card(bounds, SELECTED, SELECTED, height / 2);
                        }
                        ink = BLUE_TEXT;
                    }
                    Style::Secondary if button.enabled => self.card(
                        bounds,
                        if pressed { SUBTLE } else { WHITE },
                        LINE,
                        height / 2,
                    ),
                    Style::Primary if button.enabled => {
                        if self.dark {
                            let background = color(if pressed { m3::QUIET } else { m3::PRIMARY });
                            self.card_color(bounds, background, background, height / 2);
                            self.text_color(
                                bounds,
                                button.label,
                                (13, 600, w!("Segoe UI")),
                                color(m3::ON_PRIMARY),
                                DT_CENTER,
                            );
                            return self.draw_button_focus(bounds, focused);
                        }
                        self.card(
                            bounds,
                            if pressed { BLUE_TEXT } else { ACCENT },
                            ACCENT,
                            height / 2,
                        );
                        ink = WHITE;
                    }
                    _ => {
                        self.card(bounds, SUBTLE, LINE, height / 2);
                        ink = MUTED;
                    }
                }
                self.text(bounds, button.label, 13, 600, ink, DT_CENTER);
            }
        }
        self.draw_button_focus(bounds, focused);
    }

    fn draw_button_focus(&self, bounds: Rect, focused: bool) {
        if focused {
            let Rect(_, _, width, height) = bounds;
            let rect = Rect(3, 3, width - 6, height - 6).scaled(self.scale);
            // SAFETY: The focus rectangle is confined to the owner-draw DC.
            unsafe { DrawFocusRect(self.dc, &rect) };
        }
    }

    fn setting(&self, rect: Rect, icon: &[u8], label: &str, status: &str, switch: Option<bool>) {
        let Rect(x, y, width, height) = rect;
        self.card(rect, WHITE, LINE, 6);
        let size = if height == 46 && switch.is_none() {
            18
        } else {
            19
        };
        self.icon(x + 16, y + (height - size) / 2, size, icon);
        self.label(Rect(x + 47, y, width - 250, height), label, 14, 600, INK);
        let right = if height == 46 { 63 } else { 15 };
        self.text(
            Rect(x + width - 233, y, 233 - right, height),
            status,
            13,
            400,
            MUTED,
            DT_RIGHT,
        );
        if height == 46 {
            let on = switch == Some(true);
            let switch_x = x + width - 53;
            let switch_y = y + (height - 20) / 2;
            let track = if on { ACCENT } else { WHITE };
            let knob = match switch {
                Some(true) => 0xfafcff,
                Some(false) => MUTED,
                None => 0xaab1b8,
            };
            self.card(
                Rect(switch_x, switch_y, 40, 20),
                track,
                if on { ACCENT } else { knob },
                10,
            );
            self.card(
                Rect(switch_x + if on { 24 } else { 4 }, switch_y + 4, 12, 12),
                knob,
                knob,
                6,
            );
        }
    }

    fn taskbar_setting(
        &self,
        rect: Rect,
        name: &str,
        value: &str,
        control: TaskbarControl,
        enabled: bool,
        pressed: bool,
    ) {
        let Rect(x, y, width, height) = rect;
        let surface = if enabled && pressed { SUBTLE } else { WHITE };
        self.card(rect, surface, if self.dark { surface } else { LINE }, 12);
        let label_color = if enabled { INK } else { MUTED };
        match control {
            TaskbarControl::Switch(on) => {
                self.label(
                    Rect(x + 16, y + 3, width - 91, 21),
                    name,
                    14,
                    500,
                    label_color,
                );
                self.label(Rect(x + 16, y + 23, width - 91, 20), value, 12, 400, MUTED);
                let knob_size = if on { 24 } else { 16 };
                let (track, outline, knob) = if self.dark {
                    let track = if on && enabled {
                        m3::PRIMARY
                    } else {
                        m3::HIGHEST
                    };
                    let outline = if on && enabled { track } else { m3::OUTLINE };
                    let knob = if on && enabled {
                        m3::ON_PRIMARY
                    } else {
                        m3::OUTLINE
                    };
                    (color(track), color(outline), color(knob))
                } else {
                    let track = if on && enabled {
                        color(ACCENT)
                    } else {
                        color(SUBTLE)
                    };
                    let knob = if on && enabled {
                        color(WHITE)
                    } else {
                        color(MUTED)
                    };
                    (track, if on && enabled { track } else { knob }, knob)
                };
                let track_x = x + width - 64;
                let track_y = y + (height - 32) / 2;
                self.card_color(Rect(track_x, track_y, 52, 32), track, outline, 16);
                let knob_x = track_x + if on { 24 } else { 8 };
                self.card_color(
                    Rect(knob_x, track_y + (32 - knob_size) / 2, knob_size, knob_size),
                    knob,
                    knob,
                    knob_size / 2,
                );
            }
            TaskbarControl::Choice => {
                let choice = Rect(x + width - 195, y + 6, 183, height - 12);
                self.label(
                    Rect(x + 16, y, width - 221, height),
                    name,
                    14,
                    500,
                    label_color,
                );
                self.card(choice, SUBTLE, SUBTLE, 8);
                self.label(
                    Rect(choice.0 + 12, y, choice.2 - 36, height),
                    value,
                    12,
                    400,
                    label_color,
                );
                self.text(
                    Rect(choice.0 + choice.2 - 26, y, 18, height),
                    "↓",
                    14,
                    400,
                    MUTED,
                    DT_CENTER,
                );
            }
        }
    }

    fn taskbar(&self, desktop: &Desktop, x: i32, width: i32, footer: i32) {
        self.card(
            Rect(x, 391, width, 48),
            WHITE,
            if self.dark { WHITE } else { LINE },
            12,
        );
        self.label(Rect(x + 16, 391, 92, 48), "Bộ cài sẵn", 14, 500, INK);
        self.label(
            Rect(x + 323, 391, width - 491, 48),
            if super::taskbar::PRESET_VERIFIED.is_empty() {
                "Hai preset chờ kết quả TS-01, TS-02 và TS-07 trên 25H2 và 26H2."
            } else {
                "Bấm tên preset để áp dụng ngay các mục đã được kiểm chứng."
            },
            13,
            400,
            MUTED,
        );
        let mut lines = 0;
        for note in [restore_summary(desktop)]
            .into_iter()
            .chain(caveats(desktop).into_iter().flatten().map(str::to_string))
        {
            self.label(Rect(x, 456 + lines * 21, width, 21), &note, 13, 400, MUTED);
            lines += 1;
        }
        let details_y = (456 + lines * 21 + 6).min(520);
        self.operation_details(desktop, x, details_y, width);
        let top = details_y + desktop.taskbar.details.len().min(3) as i32 * 22 + 10;
        if footer - 20 - top >= 96 {
            self.taskbar_preview(desktop, x, top, width, footer - 20 - top);
        }
        self.label(
            Rect(x, footer, width - 330, 34),
            if desktop.taskbar.feedback.is_empty() {
                ""
            } else {
                &desktop.taskbar.feedback
            },
            13,
            400,
            MUTED,
        );
    }

    fn operation_details(&self, desktop: &Desktop, x: i32, y: i32, width: i32) {
        for (index, detail) in desktop.taskbar.details.iter().take(3).enumerate() {
            self.label(
                Rect(x, y + index as i32 * 22, width, 22),
                detail,
                13,
                400,
                AMBER,
            );
        }
    }

    fn preview_chip(&self, rect: Rect, icon: &[u8], text: &str) {
        let Rect(cx, cy, cw, ch) = rect;
        self.card(rect, WHITE, SUBTLE, 4);
        self.icon(cx + 7, cy + (ch - 16) / 2, 16, icon);
        if !text.is_empty() {
            self.label(Rect(cx + 29, cy, cw - 33, ch), text, 11, 400, INK);
        }
    }

    // Dải xem trước vẽ taskbar theo đúng giá trị sẽ có sau khi bấm Áp dụng.
    fn taskbar_preview(&self, desktop: &Desktop, x: i32, y: i32, width: i32, height: i32) {
        self.card(Rect(x, y, width, height), WHITE, LINE, 6);
        self.label(Rect(x + 16, y + 10, 300, 20), "Xem trước", 13, 600, INK);
        let strip = Rect(x + 16, y + height - 64, width - 32, 48);
        self.card(strip, SUBTLE, SUBTLE, 6);
        let chips = preview_chips(desktop);
        let spacing = 6;
        let total: i32 = chips.iter().map(|chip| chip.1 + spacing).sum::<i32>() - spacing;
        let mut chip_x = if preview_number(desktop, Setting::Alignment, 1) == 0 {
            strip.0 + 10
        } else {
            strip.0 + (strip.2 - total) / 2
        };
        for (icon, chip_width, text) in chips {
            self.preview_chip(Rect(chip_x, strip.1 + 8, chip_width, 32), icon, text);
            chip_x += chip_width + spacing;
        }
        self.text(
            Rect(strip.0 + strip.2 - 70, strip.1, 56, 48),
            "20:45",
            11,
            400,
            MUTED,
            DT_RIGHT,
        );
    }

    fn explorer_preview(&self, x: i32, y: i32, width: i32) {
        self.card(Rect(x, y, width, 309), WHITE, LINE, 6);
        self.label(Rect(x + 16, y + 12, 140, 27), "Xem trước", 17, 600, INK);
        self.card(
            Rect(x + width - 137, y + 15, 121, 24),
            0xe7f1fc,
            0xe7f1fc,
            4,
        );
        self.text(
            Rect(x + width - 137, y + 15, 121, 24),
            "Mặc định Windows",
            12,
            600,
            BLUE_TEXT,
            DT_CENTER,
        );
        let x = x + 16;
        let y = y + 49;
        let width = width - 32;
        self.card(Rect(x, y, width, 246), WHITE, LINE, 8);
        self.card(Rect(x + 1, y + 1, width - 2, 86), SUBTLE, SUBTLE, 7);
        self.fill(Rect(x + 1, y + 45, width - 2, 42), SUBTLE);
        self.card(Rect(x + 9, y + 8, 99, 32), WHITE, WHITE, 5);
        self.icon(x + 18, y + 16, 15, asset!("tab_folder"));
        self.label(Rect(x + 42, y + 8, 48, 32), "Tài liệu", 12, 600, INK);
        self.label(Rect(x + 89, y + 8, 15, 32), "×", 14, 400, INK);
        self.icon(x + 119, y + 17, 15, asset!("plus"));
        self.icon(x + 10, y + 60, 16, asset!("left"));
        self.icon(x + 34, y + 60, 16, asset!("right"));
        self.card(Rect(x + 58, y + 53, width - 190, 27), WHITE, WHITE, 5);
        self.icon(x + 67, y + 59, 14, asset!("address_folder"));
        self.label(
            Rect(x + 89, y + 53, width - 215, 27),
            "Máy tính này  ›  Tài liệu",
            12,
            400,
            INK,
        );
        self.card(Rect(x + width - 125, y + 54, 115, 25), WHITE, WHITE, 5);
        self.icon(x + width - 117, y + 60, 12, asset!("small_search"));
        self.label(
            Rect(x + width - 100, y + 54, 90, 25),
            "Tìm trong Tài liệu",
            11,
            400,
            MUTED,
        );
        for (offset, icon, label) in [
            (12, asset!("command_plus"), "Mới"),
            (71, asset!("command_layers"), "Sắp xếp"),
            (153, asset!("command_panel"), "Xem"),
        ] {
            self.icon(x + offset, y + 98, 15, icon);
            self.label(Rect(x + offset + 21, y + 88, 59, 35), label, 12, 400, INK);
        }
        self.label(Rect(x + 216, y + 88, 32, 35), "···", 14, 600, INK);
        self.fill(Rect(x + 1, y + 123, width - 2, 1), LINE);
        self.card(Rect(x + 1, y + 124, 132, 121), SUBTLE, SUBTLE, 7);
        self.fill(Rect(x + 6, y + 124, 127, 115), SUBTLE);
        for (offset, icon, label, ink) in [
            (9, asset!("small_panel"), "Trang chủ", MUTED),
            (33, asset!("small_folder_blue"), "Tài liệu", BLUE_TEXT),
            (57, asset!("small_folder"), "Tải xuống", MUTED),
        ] {
            self.icon(x + 11, y + 125 + offset, 13, icon);
            self.label(Rect(x + 30, y + 123 + offset, 99, 16), label, 11, 400, ink);
        }
        self.label(Rect(x + 145, y + 131, 120, 24), "Tên", 11, 600, MUTED);
        self.fill(Rect(x + 145, y + 156, width - 157, 1), LINE);
        for (offset, icon, label) in [
            (0, asset!("small_folder"), "Dự án"),
            (21, asset!("file"), "Ghi chú.txt"),
            (42, asset!("file"), "Kế hoạch.txt"),
        ] {
            self.icon(x + 145, y + 165 + offset, 13, icon);
            self.label(
                Rect(x + 164, y + 163 + offset, 120, 17),
                label,
                11,
                400,
                INK,
            );
        }
    }

    fn start_notifications(&self, x: i32, width: i32) {
        for (y, title, settings, limit) in [
            (
                126,
                "Start",
                "Dùng Cài đặt Windows để chỉnh mục đề xuất và nội dung gần đây, nếu có.",
                "Bố trí ghim bằng chính sách dành cho thiết bị được quản lý.",
            ),
            (
                290,
                "Trung tâm thông báo",
                "Dùng Cài đặt Windows để chọn ứng dụng được thông báo và chế độ Không làm phiền.",
                "Diện mạo Trung tâm thông báo do Windows quản lý.",
            ),
        ] {
            self.card(Rect(x, y, width, 144), WHITE, LINE, 6);
            self.label(Rect(x + 16, y + 12, width - 32, 24), title, 18, 600, INK);
            self.label(Rect(x + 16, y + 39, width - 32, 22), settings, 14, 400, INK);
            self.label(Rect(x + 16, y + 64, width - 32, 22), limit, 14, 400, MUTED);
        }
    }

    fn explorer(&self, desktop: &Desktop, x: i32, width: i32) {
        self.card(Rect(x, 118, width, 39), WARNING, 0xefcf88, 6);
        self.icon(x + 16, 128, 19, asset!("warning"));
        let build = desktop
            .build
            .map(|version| format!(" · {}.{}", version.build, version.revision))
            .unwrap_or_default();
        self.label(
            Rect(x + 47, 118, width - 53, 39),
            &format!("Preset chưa được xác nhận cho bản dựng Windows này{build}"),
            14,
            600,
            AMBER,
        );
        let preview = width * 3 / 5;
        self.explorer_preview(x, 173, preview);
        let side = x + preview + 20;
        self.card(Rect(side, 173, x + width - side, 178), WHITE, LINE, 6);
        self.label(Rect(side + 19, 189, 190, 32), "Xanh chàm", 24, 700, INK);
        self.fill(Rect(side + 19, 231, x + width - side - 38, 1), LINE);
        self.label(
            Rect(side + 19, 241, x + width - side - 38, 17),
            "CÁC VÙNG TRONG BẢN XEM TRƯỚC",
            12,
            600,
            MUTED,
        );
        for (index, label) in ["Dải tab", "Thanh địa chỉ", "Thanh lệnh"]
            .into_iter()
            .enumerate()
        {
            let y = 268 + index as i32 * 25;
            self.icon(side + 19, y + 1, 14, asset!("check"));
            self.label(Rect(side + 40, y, 155, 17), label, 13, 400, INK);
        }
    }

    fn wallpaper(&self, desktop: &Desktop, x: i32, width: i32, footer: i32) {
        let panel = &desktop.wallpaper;
        let view = panel.view.as_ref();
        self.label(
            Rect(x + 174, 136, width - 174, 34),
            &panel.monitor_text(),
            14,
            400,
            INK,
        );
        let source = match (&panel.changes.source, view.map(|view| &view.state.source)) {
            (Some(SourceChoice::Picture { path, .. }), _) => {
                format!("Ảnh chờ áp dụng · {}", path.display())
            }
            (Some(SourceChoice::Slideshow(slide)), _) => {
                format!("Trình chiếu chờ áp dụng · {}", slide.items[0].display())
            }
            (None, Some(Source::Slideshow(slide))) => {
                format!("Trình chiếu · {}", slide.items[0].display())
            }
            (None, Some(Source::Pictures(pictures))) => {
                let path = panel
                    .monitor
                    .as_ref()
                    .and_then(|id| pictures.get(id))
                    .or_else(|| {
                        let first = pictures.values().next()?;
                        pictures.values().all(|path| path == first).then_some(first)
                    });
                path.map_or_else(
                    || "Ảnh riêng theo màn hình".into(),
                    |path| format!("Ảnh đang dùng · {}", path.display()),
                )
            }
            (None, Some(Source::Solid)) => "Windows đang dùng nền màu".into(),
            _ => String::new(),
        };
        self.label(Rect(x, 232, width, 36), &source, 14, 400, INK);
        if let Some(position) = panel.selected_position() {
            self.label(
                Rect(x + 174, 298, width - 174, 34),
                super::wallpaper::position_label(position),
                14,
                400,
                INK,
            );
        }
        if let Some(color) = panel.selected_color() {
            let rgb = ((color & 0xff) << 16) | (color & 0xff00) | (color >> 16);
            self.card(Rect(x + 174, 359, 24, 24), rgb, LINE, 4);
            self.label(
                Rect(x + 209, 354, width - 209, 34),
                &format!("#{rgb:06X}"),
                14,
                400,
                INK,
            );
        }
        if let Some(interval) = panel.interval_text() {
            self.label(Rect(x + 174, 410, width - 174, 34), &interval, 14, 400, INK);
        }
        if let Some(slide) = panel.slide() {
            self.label(
                Rect(x + 174, 466, width - 174, 34),
                if slide.shuffle {
                    "Ngẫu nhiên"
                } else {
                    "Theo thứ tự"
                },
                14,
                400,
                INK,
            );
        }
        let note = if panel.busy() {
            "Đang xử lý hình nền…"
        } else if desktop.live.active() {
            "Tắt hình nền động trước khi áp dụng hoặc khôi phục hình nền tĩnh."
        } else if !panel.status.is_empty() {
            &panel.status
        } else if view.is_some_and(|view| view.pending) {
            "Lần ghi trước bị gián đoạn. Mốc khôi phục vẫn còn."
        } else if view.is_some_and(|view| view.fallback) {
            "COM không khả dụng. Bạn có thể đặt một ảnh BMP dùng chung."
        } else {
            ""
        };
        self.label(Rect(x, footer - 46, width, 30), note, 14, 400, MUTED);
    }

    fn theme(&self, desktop: &Desktop, x: i32, width: i32, footer: i32) {
        let panel = &desktop.theme;
        for (setting, title, y) in [
            (ThemeSetting::Apps, "Chế độ cho ứng dụng Windows", 118),
            (ThemeSetting::System, "Chế độ cho hệ thống Windows", 236),
        ] {
            self.card(Rect(x, y, width, 106), WHITE, LINE, 6);
            self.label(Rect(x + 14, y + 7, width - 28, 30), title, 16, 600, INK);
            let status = match panel.current(setting) {
                Some(ThemeValue::Mode(Some(1))) => "Hiện tại · Sáng",
                Some(ThemeValue::Mode(Some(0))) => "Hiện tại · Tối",
                Some(ThemeValue::Mode(None)) => "Hiện tại · Mặc định Windows",
                _ => "",
            };
            self.label(Rect(x + 14, y + 35, width - 28, 19), status, 13, 400, MUTED);
            self.theme_row_status(panel, setting, Rect(x + 378, y + 60, width - 392, 34));
        }
        self.card(Rect(x, 354, width, 125), WHITE, LINE, 6);
        self.label(
            Rect(x + 14, 361, width - 28, 30),
            "Màu nhấn Windows",
            16,
            600,
            INK,
        );
        let effective = panel.view.as_ref().and_then(|view| view.effective_color);
        if let Some(accent) = panel.accent() {
            let configured = accent.selected_rgb();
            let current = if accent.is_automatic() {
                effective.or(configured)
            } else {
                configured
            };
            let shown = panel.draft.or(current);
            if let Some(rgb) = shown {
                self.card(Rect(x + 14, 398, 22, 22), rgb, LINE, 4);
            }
            let code =
                |color: Option<u32>| color.map(|rgb| format!(" #{rgb:06X}")).unwrap_or_default();
            let current = match accent.automatic {
                Some(1) => format!("Tự động theo hình nền{}", code(current)),
                Some(0) => format!(
                    "Thủ công{}{}",
                    code(current),
                    if effective.is_some() && current != effective {
                        format!(" · DWM đang báo{}", code(effective))
                    } else {
                        String::new()
                    }
                ),
                _ => format!("Mặc định Windows{}", code(effective.or(current))),
            };
            let draft = panel.draft.map_or(current.clone(), |rgb| {
                format!("Chờ áp dụng #{rgb:06X} · Hiện tại {current}")
            });
            self.label(Rect(x + 44, 394, width - 58, 27), &draft, 14, 400, MUTED);
        }
        self.theme_row_status(
            panel,
            ThemeSetting::Accent,
            Rect(x + 378, 432, width - 392, 34),
        );
        let message = if panel.busy() {
            "Đang đọc hoặc ghi chủ đề Windows…"
        } else {
            &panel.message
        };
        self.label(
            Rect(x, footer - 53, width, 30),
            message,
            14,
            400,
            if panel.failed { AMBER } else { MUTED },
        );
    }

    fn theme_row_status(&self, panel: &super::theme::Panel, setting: ThemeSetting, rect: Rect) {
        let Some(row) = panel.row(setting) else {
            return;
        };
        let status = row.unavailable.as_deref().unwrap_or(if row.conflict {
            "Đã thay đổi bên ngoài. Mốc vẫn được giữ."
        } else if row.pending {
            "Lần ghi trước chưa hoàn tất. Có thể thử khôi phục."
        } else {
            ""
        });
        self.label(rect, status, 13, 400, AMBER);
    }

    fn live_wallpaper(&self, desktop: &Desktop, x: i32, width: i32, footer: i32) {
        let live = &desktop.live;
        let source = live.source.as_ref().map_or_else(
            || "Chọn video cục bộ, GIF động hoặc thư mục có từ hai ảnh.".into(),
            |path| path.display().to_string(),
        );
        self.label(Rect(x, 172, width, 29), &source, 14, 400, INK);
        self.label(Rect(x, 214, width, 27), "Tạm dừng khi", 16, 600, INK);
        let status = if desktop.wallpaper.busy() {
            "Đang xử lý hình nền tĩnh. Chờ thao tác hoàn tất."
        } else if !live.message.is_empty() {
            &live.message
        } else if live.stale {
            "Phiên trước chưa tắt sạch. Dọn mốc trước khi bật lại."
        } else if !live.supported {
            "Hình nền động thử nghiệm trên Windows 11 26H2 x64 bản dựng 26300.9974."
        } else {
            "Video phát không tiếng. Chuỗi ảnh đổi ảnh mỗi 2 giây."
        };
        self.label(Rect(x, footer - 49, width, 34), status, 14, 400, MUTED);
    }

    fn advanced_taskbar(&self, desktop: &Desktop, x: i32, width: i32, footer: i32) {
        let advanced = &desktop.advanced;
        let hint = if !advanced.supported {
            "Cần Windows 11 25H2 hoặc 26H2 x64."
        } else if !desktop.taskbar.adaptive_readable() {
            "Không đọc được mốc tự ẩn tạm thời."
        } else if desktop.taskbar.adaptive_saved() && !advanced.watching() {
            "Có mốc tự ẩn tạm thời. Khôi phục trước khi bật quy tắc mới."
        } else {
            "Các quy tắc tác động đến chế độ tự ẩn chung của Windows."
        };
        self.label(Rect(x, 110, width, 24), hint, 14, 400, MUTED);
        self.label(
            Rect(x + 228, 142, width - 228, 38),
            super::super::advanced_events::CHORD,
            14,
            600,
            INK,
        );
        self.label(
            Rect(x, 207, width, 24),
            "Tự ẩn theo cửa sổ đang dùng",
            16,
            600,
            INK,
        );
        self.label(
            Rect(x, 294, width, 24),
            "Hiện nhanh dùng Taskbar của màn hình có con trỏ. Bật tùy chọn này ở trang Taskbar.",
            13,
            400,
            MUTED,
        );
        self.label(
            Rect(x, 331, width, 24),
            "Nền riêng, nền thích ứng, cỡ thanh và ẩn tức thì đang chờ xác nhận tương thích.",
            13,
            400,
            MUTED,
        );
        let message = if advanced.message.is_empty() {
            &desktop.taskbar.feedback
        } else {
            &advanced.message
        };
        self.label(Rect(x, footer - 48, width, 30), message, 14, 400, MUTED);
    }

    fn widgets(&self, desktop: &Desktop, x: i32, width: i32) {
        self.card(Rect(x, 126, width, 138), WHITE, LINE, 6);
        self.label(Rect(x + 16, 138, width - 32, 28), "Đồng hồ", 19, 600, INK);
        self.label(
            Rect(x + 16, 172, width - 32, 26),
            "Hiện ngày giờ ở góc trên bên phải màn hình chính, theo định dạng Windows.",
            14,
            400,
            MUTED,
        );
        let (message, ink) = if let Some(error) = desktop.clock_error.as_deref() {
            (error, AMBER)
        } else if !desktop.clock_available() {
            (
                "Tùy chọn dành cho bản dựng Windows 11 25H2 và 26H2 mục tiêu.",
                AMBER,
            )
        } else {
            (
                "Có thể bật hoặc tắt đồng hồ từ menu khay trong phiên hiện tại.",
                MUTED,
            )
        };
        self.label(Rect(x, 279, width, 26), message, 14, 400, ink);
    }

    fn restore(&self, desktop: &Desktop, x: i32, width: i32, footer: i32) {
        let mut rows: Vec<_> = Setting::ALL
            .into_iter()
            .filter_map(|setting| desktop.taskbar.saved(setting).map(|saved| (setting, saved)))
            .map(|(setting, (record, current))| {
                let status = match current {
                    None => "Không dùng được",
                    Some(value) if value == record.original => "Đã về giá trị gốc",
                    Some(value) if conflicts(record, value) => "Xung đột",
                    Some(_) if record.pending => "Chờ kiểm tra lại",
                    Some(_) => "Sẵn sàng",
                };
                (
                    label(setting),
                    value_label(setting, current),
                    value_label(setting, Some(record.original)),
                    status,
                )
            })
            .collect();
        if desktop.fast.can_restore() {
            rows.push((
                "Hiện nhanh",
                if desktop.fast.running() {
                    "Bật".into()
                } else {
                    "Đang xử lý…".into()
                },
                "Tắt".into(),
                "Sẵn sàng",
            ));
        }
        if desktop.switch_event.is_some() {
            rows.push((super::ALT_TAB_LABEL, "Bật".into(), "Tắt".into(), "Sẵn sàng"));
        }
        let count = rows.len();
        let row_height = 36;
        self.label(Rect(x, 116, width, 25), "Cài đặt đã lưu", 18, 600, INK);
        self.card(
            Rect(x, 152, width, 41 + row_height * count.max(1) as i32),
            WHITE,
            LINE,
            6,
        );
        self.card(Rect(x + 1, 153, width - 2, 40), SUBTLE, SUBTLE, 5);
        self.fill(Rect(x + 1, 181, width - 2, 12), SUBTLE);
        for (position, label) in [
            (40, "CÀI ĐẶT"),
            (width * 41 / 100, "HIỆN TẠI"),
            (width * 59 / 100, "TRƯỚC KHI ÁP DỤNG"),
            (width * 78 / 100, "TRẠNG THÁI"),
        ] {
            self.label(Rect(x + position, 153, 160, 40), label, 11, 600, MUTED);
        }
        if rows.is_empty() {
            self.label(
                Rect(x + 40, 193, width - 80, row_height),
                "Chưa có cài đặt để khôi phục.",
                14,
                400,
                MUTED,
            );
        }
        for (index, (name, current, original, status)) in rows.into_iter().enumerate() {
            let y = 193 + index as i32 * row_height;
            if index > 0 {
                self.fill(Rect(x, y, width, 1), LINE);
            }
            self.label(
                Rect(x + 40, y, width * 41 / 100 - 51, row_height),
                name,
                13,
                600,
                INK,
            );
            self.label(
                Rect(x + width * 41 / 100, y, width * 17 / 100, row_height),
                &current,
                13,
                400,
                INK,
            );
            self.label(
                Rect(x + width * 59 / 100, y, width * 18 / 100, row_height),
                &original,
                13,
                400,
                INK,
            );
            self.label(
                Rect(x + width * 78 / 100, y, width * 21 / 100, row_height),
                status,
                13,
                600,
                if status == "Xung đột" {
                    AMBER
                } else {
                    MUTED
                },
            );
        }
        self.icon(x + 1, footer + 8, 17, asset!("shield"));
        let summary = if desktop.taskbar.feedback.is_empty() {
            format!("{count} mục có thể khôi phục")
        } else {
            desktop.taskbar.feedback.clone()
        };
        self.operation_details(desktop, x, 205 + row_height * count.max(1) as i32, width);
        self.label(
            Rect(x + 26, footer, width - 350, 34),
            &summary,
            13,
            400,
            MUTED,
        );
    }

    fn icons(&self, desktop: &Desktop, x: i32, width: i32, footer: i32) {
        let panel = &desktop.icons;
        let entry = panel.selected_entry();
        let selected = panel.current.as_ref().map_or_else(
            || "Chưa chọn shortcut hoặc thư mục.".into(),
            |item| item.path.display().to_string(),
        );
        self.label(Rect(x, 177, width, 28), &selected, 15, 600, INK);
        let status = entry.map_or("", super::icons::status_label);
        self.label(Rect(x, 209, width, 28), status, 14, 400, MUTED);

        let icon = panel
            .icon
            .as_ref()
            .or_else(|| entry.map(|entry| &entry.icon));
        let icon = icon.map_or_else(
            || "Chưa chọn tệp ICO.".into(),
            |path| path.display().to_string(),
        );
        self.label(Rect(x, 304, width, 28), &icon, 15, 600, INK);

        let reapply = panel
            .rows
            .iter()
            .filter(|entry| entry.status == crate::windows::icons::Status::Reapply)
            .count();
        let pending = panel
            .rows
            .iter()
            .filter(|entry| entry.status == crate::windows::icons::Status::Pending)
            .count();
        self.label(
            Rect(x, 423, width, 26),
            &format!(
                "{} mục đã lưu · {reapply} cần áp dụng lại · {pending} lần ghi dở dang",
                panel.rows.len()
            ),
            14,
            400,
            MUTED,
        );
        self.label(Rect(x, 463, width, 25),
            "Shortcut MSIX chỉ đổi biểu tượng của tệp đã chọn. Start và kết quả của ứng dụng gốc giữ biểu tượng gói.",
            13, 400, MUTED);
        self.label(Rect(x, 489, width, 25),
            "Start có thể cập nhật chậm. Khi ứng dụng đang chạy, Taskbar có thể dùng biểu tượng của cửa sổ.",
            13, 400, MUTED);
        let detail = if panel.busy() {
            "Đang xử lý biểu tượng…"
        } else {
            &panel.detail
        };
        self.label(
            Rect(x, footer - 48, width, 30),
            detail,
            14,
            400,
            if panel.failed { AMBER } else { MUTED },
        );
    }

    fn background(&self, desktop: &Desktop, x: i32, width: i32) {
        let left = width * 3 / 5 - 6;
        let right = x + left + 20;
        self.label(Rect(x, 121, left, 25), "Trạng thái", 18, 600, INK);
        for (i, (icon, label, value)) in [
            (
                &asset!("panel")[..],
                "Khi đóng cửa sổ",
                if desktop.tray {
                    "Thu về khay"
                } else {
                    "Thoát"
                },
            ),
            (
                &asset!("background_panel")[..],
                "Biểu tượng khay",
                if desktop.tray {
                    "Đã đăng ký"
                } else {
                    "Không dùng được"
                },
            ),
            (
                &asset!("background_shield")[..],
                "Preset Explorer",
                "Đang tắt",
            ),
        ]
        .into_iter()
        .enumerate()
        {
            self.setting(
                Rect(x, 158 + 62 * i as i32, left, 55),
                icon,
                label,
                value,
                None,
            );
        }
        self.card(Rect(right, 126, x + width - right, 230), WHITE, LINE, 6);
        self.label(
            Rect(right + 16, 139, 215, 27),
            "Menu khay hệ thống",
            18,
            600,
            INK,
        );
        self.card(Rect(right + 16, 174, 258, 167), WHITE, LINE, 8);
        self.card(Rect(right + 32, 189, 23, 23), ACCENT, ACCENT, 4);
        self.icon(right + 36, 193, 15, asset!("logo"));
        self.label(
            Rect(right + 64, 189, 189, 23),
            "CustomizeWindows",
            13,
            600,
            INK,
        );
        self.icon(right + 32, 229, 19, asset!("panel"));
        self.label(
            Rect(right + 61, 223, 200, 30),
            "Mở CustomizeWindows",
            13,
            400,
            INK,
        );
        self.icon(right + 34, 267, 15, asset!("tab_folder"));
        self.label(
            Rect(right + 61, 261, 200, 29),
            "Tắt preset Explorer",
            13,
            400,
            MUTED,
        );
        self.fill(Rect(right + 25, 294, 239, 1), LINE);
        self.icon(right + 33, 309, 18, asset!("fast"));
        self.label(Rect(right + 61, 302, 200, 29), "Thoát", 13, 400, INK);
    }
}

pub(super) fn opacity_bounds(desktop: &Desktop, viewport: &Viewport) -> RECT {
    Rect(
        desktop.slider_x(viewport) - 8,
        SLIDER_Y - 14,
        SLIDER_WIDTH + 116,
        32,
    )
    .scaled(viewport.scale)
}

pub(super) fn draw_opacity(desktop: &Desktop, dc: HDC, viewport: &Viewport) {
    let canvas = Canvas::new(dc, viewport.scale, desktop.dark);
    let slider = desktop.slider_x(viewport);
    canvas.fill(
        Rect(slider - 8, SLIDER_Y - 14, SLIDER_WIDTH + 116, 32),
        WHITE,
    );
    canvas.card(
        Rect(slider, SLIDER_Y, SLIDER_WIDTH, 4),
        0xa0b2c5,
        0xa0b2c5,
        2,
    );
    let current = i32::from(desktop.opacity) * SLIDER_WIDTH / 100;
    canvas.card(Rect(slider, SLIDER_Y, current, 4), ACCENT, ACCENT, 2);
    canvas.card(
        Rect(slider + current - 7, SLIDER_Y - 5, 14, 14),
        0xfafcff,
        ACCENT,
        7,
    );
    canvas.text(
        Rect(slider + SLIDER_WIDTH + 51, SLIDER_Y - 10, 45, 25),
        &format!("{}%", desktop.opacity),
        11,
        600,
        INK,
        DT_CENTER,
    );
}

pub(super) fn draw_clock(dc: HDC, area: RECT, time: &str, date: &str) {
    let scale = (f64::from(area.right) / f64::from(clock::WIDTH))
        .min(f64::from(area.bottom) / f64::from(clock::HEIGHT));
    if scale <= 0.0 {
        return;
    }
    let canvas = Canvas::new(dc, scale, false);
    // SAFETY: These brushes are shared system resources. The HDC and client
    // rectangle belong to the caller's active widget paint cycle.
    let (ink, accent) = unsafe {
        FillRect(dc, &area, GetSysColorBrush(COLOR_WINDOW));
        (GetSysColor(COLOR_WINDOWTEXT), GetSysColor(COLOR_HIGHLIGHT))
    };
    canvas.fill_color(Rect(0, 0, 4, clock::HEIGHT), accent);
    for (text, y, height, size, weight) in [(time, 10, 54, 36, 600), (date, 66, 29, 16, 400)] {
        canvas.text_color(
            Rect(16, y, clock::WIDTH - 32, height),
            text,
            (size, weight, w!("Segoe UI")),
            ink,
            DT_LEFT,
        );
    }
}

pub(super) fn draw(desktop: &Desktop, window: HWND, dc: HDC, viewport: Viewport) {
    let canvas = Canvas::new(dc, viewport.scale, desktop.dark);
    let right = viewport.width - WIDTH;
    let footer = viewport.height - 46;
    // SAFETY: COLOR_WINDOW is a valid system color constant.
    let system = if desktop.dark {
        color(m3::SURFACE)
    } else {
        unsafe { GetSysColor(COLOR_WINDOW) }
    };
    // SAFETY: This RECT is writable and the window is still handling its paint
    // message. Fill the area beyond the fitted layout too.
    unsafe {
        let mut client = RECT::default();
        GetClientRect(window, &mut client);
        let brush = CreateSolidBrush(system);
        FillRect(dc, &client, brush);
        DeleteObject(brush);
    }
    canvas.fill(Rect(0, 0, viewport.width, viewport.height), 0xf2f6fa);
    if !desktop.dark {
        canvas.image(
            Rect(0, 0, viewport.width, viewport.height),
            asset!("wallpaper"),
            46,
        );
    }
    canvas.fill(Rect(0, 0, viewport.width, CAPTION_HEIGHT), CAPTION);
    let rail_px = desktop.sidebar_pixels(&viewport);
    let rail = viewport.px_to_layout(rail_px);
    let rail_height = viewport.height - CAPTION_HEIGHT;
    canvas.fill(Rect(0, footer - 11, viewport.width, 57), 0xf1f6f8);
    canvas.fill(Rect(0, footer - 11, viewport.width, 1), LINE);
    let mut rail_bounds = Rect(0, CAPTION_HEIGHT, rail, rail_height).scaled(viewport.scale);
    rail_bounds.right = rail_px;
    canvas.fill_pixels(&rail_bounds, desktop.sidebar_palette.rail);
    rail_bounds.left = rail_px - viewport.dip_to_px(1);
    canvas.fill_pixels(&rail_bounds, desktop.sidebar_palette.divider);
    canvas.card(Rect(16, 8, 28, 28), ACCENT, ACCENT, 8);
    if desktop.dark {
        canvas.bitmap(
            Rect(22, 14, 16, 16),
            asset!("logo"),
            255,
            Some(color(m3::ON_PRIMARY)),
        );
    } else {
        canvas.icon(22, 14, 16, asset!("logo"));
    }
    canvas.label(Rect(52, 0, 168, 44), "CustomizeWindows", 16, 600, INK);
    let x = desktop.left(&viewport);
    let width = viewport.width - 36 - x;
    let title = match desktop.page {
        Page::Taskbar => "Taskbar",
        Page::AdvancedTaskbar => "Taskbar nâng cao",
        Page::StartNotifications => "Start và Trung tâm thông báo",
        Page::Explorer => "File Explorer",
        Page::Wallpaper => "Hình nền tĩnh",
        Page::Icons => "Biểu tượng shortcut và thư mục",
        Page::Theme => "Chủ đề Windows",
        Page::LiveWallpaper => "Hình nền động",
        Page::Widgets => "Widget desktop",
        Page::Restore => "Khôi phục cài đặt",
        Page::Background => "Chạy nền",
        Page::Appearance => "Cài đặt",
    };
    if desktop.dark {
        canvas.label(Rect(x, 57, width, 17), "CÀI ĐẶT", 12, 600, BLUE_TEXT);
    }
    canvas.label(Rect(x, 77, width, 32), title, 24, 600, INK);
    match desktop.page {
        Page::Taskbar => {
            canvas.text(
                Rect(1009 + right, 71, 127, 24),
                if desktop.can_apply() {
                    "Chờ áp dụng"
                } else {
                    ""
                },
                12,
                600,
                BLUE_TEXT,
                DT_RIGHT,
            );
            canvas.taskbar(desktop, x, width, footer);
        }
        Page::StartNotifications => canvas.start_notifications(x, width),
        Page::Explorer => canvas.explorer(desktop, x, width),
        Page::Widgets => canvas.widgets(desktop, x, width),
        Page::Wallpaper => canvas.wallpaper(desktop, x, width, footer),
        Page::Icons => canvas.icons(desktop, x, width, footer),
        Page::Theme => canvas.theme(desktop, x, width, footer),
        Page::LiveWallpaper => canvas.live_wallpaper(desktop, x, width, footer),
        Page::AdvancedTaskbar => canvas.advanced_taskbar(desktop, x, width, footer),
        Page::Restore => canvas.restore(desktop, x, width, footer),
        Page::Background => {
            canvas.text(
                Rect(1010 + right, 71, 126, 24),
                "Đang chạy",
                12,
                600,
                GREEN,
                DT_RIGHT,
            );
            canvas.background(desktop, x, width);
        }
        Page::Appearance => {
            canvas.card(Rect(x, 118, width, 68), WHITE, LINE, 6);
            canvas.label(Rect(x + 15, 119, 196, 66), "Độ mờ cửa sổ", 16, 600, INK);
            canvas.card(Rect(x, 206, width, 91), WHITE, LINE, 6);
            canvas.label(Rect(x + 15, 212, 180, 27), "Chủ đề", 16, 600, INK);
            draw_opacity(desktop, dc, &viewport);
            if let Some(error) = &desktop.appearance_error {
                canvas.label(Rect(x, 313, width, 26), error, 13, 400, AMBER);
            }
        }
    }
}
