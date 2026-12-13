use std::cell::RefCell;
use std::fs;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{copy_nonoverlapping, null, null_mut};
use std::time::SystemTime;

use customize_windows_core::taskbar_settings::{Setting, Value, conflicts};
use customize_windows_core::wallpaper::{Source, SourceChoice};
use windows_sys::Win32::Foundation::{COLORREF, HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipCreateBitmapFromScan0, GdipDeleteGraphics, GdipDisposeImage, GdipDrawImageRectRectI,
    GdipGetImageGraphicsContext, GdipGetImageHeight, GdipGetImageWidth, GdipLoadImageFromFile,
    GdipSetInterpolationMode, GdiplusShutdown, GdiplusStartup, GdiplusStartupInput,
    InterpolationModeHighQualityBicubic, Ok as GDIP_OK, UnitPixel,
};
use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows_sys::w;

use super::clock;
use super::frame::Viewport;
use super::taskbar::{label, select_label, value_label};
use super::{
    Button, CAPTION_HEIGHT, Desktop, FOOTER_HEIGHT, NAV_GROUPS, Page, SLIDER_WIDTH, SLIDER_Y,
};

// Material 3 Dark palette from Figma "Cài đặt · Material 3 (v2)" (node 161:1076).
// RGB hex values are converted to Win32 COLORREF (0x00BBGGRR) only at the GDI boundary.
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
    pub const PRIMARY_CONTAINER: u32 = 0x4f378b;
    pub const ON_PRIMARY_CONTAINER: u32 = 0xeaddff;
    pub const TONAL: u32 = 0x4a4458;
    pub const ON_TONAL: u32 = 0xe8def8;
    pub const AMBER: u32 = 0xf6ca83;
    pub const GREEN: u32 = 0x73e39e;
}

// Companion Material 3 Light palette so switching to Light mode keeps the exact same M3 structure.
mod light {
    pub const LOWEST: u32 = 0xf3eff7;
    pub const SURFACE: u32 = 0xfef7ff;
    pub const LOW: u32 = 0xf7f2fa;
    pub const CONTAINER: u32 = 0xf3edf7;
    pub const HIGH: u32 = 0xece6f0;
    pub const HIGHEST: u32 = 0xe6e0e9;
    pub const OUTLINE: u32 = 0x79747e;
    pub const OUTLINE_VARIANT: u32 = 0xcac4d0;
    pub const INK: u32 = 0x1d1b20;
    pub const QUIET: u32 = 0x49454f;
    pub const PRIMARY: u32 = 0x6750a4;
    pub const ON_PRIMARY: u32 = 0xffffff;
    pub const PRIMARY_CONTAINER: u32 = 0xeaddff;
    pub const ON_PRIMARY_CONTAINER: u32 = 0x21005d;
    pub const TONAL: u32 = 0xe8def8;
    pub const ON_TONAL: u32 = 0x1d192b;
    pub const AMBER: u32 = 0x764000;
    pub const GREEN: u32 = 0x1b7a46;
}

#[derive(Clone, Copy)]
struct Palette {
    lowest: u32,
    surface: u32,
    low: u32,
    container: u32,
    high: u32,
    highest: u32,
    outline: u32,
    outline_variant: u32,
    ink: u32,
    quiet: u32,
    primary: u32,
    on_primary: u32,
    primary_container: u32,
    on_primary_container: u32,
    tonal: u32,
    on_tonal: u32,
    amber: u32,
    green: u32,
}

impl Palette {
    const fn for_mode(dark: bool) -> Self {
        if dark {
            Self {
                lowest: m3::LOWEST,
                surface: m3::SURFACE,
                low: m3::LOW,
                container: m3::CONTAINER,
                high: m3::HIGH,
                highest: m3::HIGHEST,
                outline: m3::OUTLINE,
                outline_variant: m3::OUTLINE_VARIANT,
                ink: m3::INK,
                quiet: m3::QUIET,
                primary: m3::PRIMARY,
                on_primary: m3::ON_PRIMARY,
                primary_container: m3::PRIMARY_CONTAINER,
                on_primary_container: m3::ON_PRIMARY_CONTAINER,
                tonal: m3::TONAL,
                on_tonal: m3::ON_TONAL,
                amber: m3::AMBER,
                green: m3::GREEN,
            }
        } else {
            Self {
                lowest: light::LOWEST,
                surface: light::SURFACE,
                low: light::LOW,
                container: light::CONTAINER,
                high: light::HIGH,
                highest: light::HIGHEST,
                outline: light::OUTLINE,
                outline_variant: light::OUTLINE_VARIANT,
                ink: light::INK,
                quiet: light::QUIET,
                primary: light::PRIMARY,
                on_primary: light::ON_PRIMARY,
                primary_container: light::PRIMARY_CONTAINER,
                on_primary_container: light::ON_PRIMARY_CONTAINER,
                tonal: light::TONAL,
                on_tonal: light::ON_TONAL,
                amber: light::AMBER,
                green: light::GREEN,
            }
        }
    }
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
pub(super) enum Surface {
    Canvas,
    Card,
}

#[derive(Clone, Copy)]
pub(super) enum CaptionKind {
    Minimize,
    Maximize,
    Close,
    Step(&'static str),
}

#[derive(Clone, Copy)]
pub(super) enum SwitchNote {
    None,
    Static(&'static str),
    AltTab,
    FastReveal,
    WallpaperMonitor,
}

#[derive(Clone, Copy)]
pub(super) enum Style {
    Caption(CaptionKind),
    Brand,
    Nav(Page),
    Setting(Setting),
    SwitchRow { on: bool, note: SwitchNote },
    WallpaperPosition,
    Filled(Surface),
    Tonal(Surface),
    Outlined(Surface),
    Text(Surface),
}

fn color(value: u32) -> COLORREF {
    ((value & 255) << 16) | (value & 0xff00) | ((value >> 16) & 255)
}

fn blend(base: u32, target: u32, amount: u32) -> u32 {
    [0, 8, 16].into_iter().fold(0, |rgb, shift| {
        let from = (base >> shift) & 255;
        let to = (target >> shift) & 255;
        rgb | (((from * (1000 - amount) + to * amount + 500) / 1000) << shift)
    })
}

fn restore_count(desktop: &Desktop) -> usize {
    Setting::ALL
        .into_iter()
        .filter(|&setting| desktop.taskbar.saved(setting).is_some())
        .count()
        + usize::from(desktop.fast.can_restore())
        + usize::from(desktop.switch_event.is_some())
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
        let palette = Palette::for_mode(dark);
        Self {
            rail: color(palette.low),
            divider: color(palette.outline_variant),
            toggle: color(palette.high),
            selection: color(palette.primary_container),
            text: color(palette.quiet),
            selected_text: color(palette.on_primary_container),
            indicator: color(palette.primary),
        }
    }
}

pub(super) struct Canvas {
    dc: HDC,
    scale: f64,
    dark: bool,
    palette: Palette,
}

impl Canvas {
    pub(super) fn new(dc: HDC, scale: f64, dark: bool) -> Self {
        Self {
            dc,
            scale,
            dark,
            palette: Palette::for_mode(dark),
        }
    }

    fn bg_rgb(&self, surface: Surface) -> u32 {
        match surface {
            Surface::Canvas => self.palette.surface,
            Surface::Card => self.palette.low,
        }
    }

    fn fill_rgb(&self, rect: Rect, rgb: u32) {
        self.fill_pixels(&rect.scaled(self.scale), color(rgb));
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

    fn card_rgb(&self, rect: Rect, fill: u32, border: u32, radius: i32) {
        self.card_color(rect, color(fill), color(border), radius);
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

    fn thick_card_rgb(&self, rect: Rect, fill: u32, border: u32, border_width: i32, radius: i32) {
        let rect = rect.scaled(self.scale);
        let diameter = (f64::from(radius * 2) * self.scale).round() as i32;
        let width = (f64::from(border_width) * self.scale).round().max(1.0) as i32;
        // SAFETY: Restore the previous objects before deleting brushes and pens.
        unsafe {
            let brush = CreateSolidBrush(fill);
            let pen = CreatePen(PS_SOLID, width, border);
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

    fn text_rgb(&self, rect: Rect, value: &str, size: i32, weight: i32, rgb: u32, alignment: u32) {
        self.text_color(
            rect,
            value,
            (size, weight, w!("Segoe UI")),
            color(rgb),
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

    fn label(&self, rect: Rect, value: &str, size: i32, weight: i32, rgb: u32) {
        self.text_rgb(rect, value, size, weight, rgb, DT_LEFT);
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

    fn rounded_bitmap(&self, rect: Rect, image: &[u8], radius: i32) {
        let scaled = rect.scaled(self.scale);
        let r_px = (f64::from(radius * 2) * self.scale).round() as i32;
        // SAFETY: Clip region is restored and deleted before returning.
        unsafe {
            let saved = SaveDC(self.dc);
            let rgn = CreateRoundRectRgn(
                scaled.left,
                scaled.top,
                scaled.right + 1,
                scaled.bottom + 1,
                r_px,
                r_px,
            );
            if !rgn.is_null() {
                ExtSelectClipRgn(self.dc, rgn, RGN_AND);
                DeleteObject(rgn);
            }
            self.bitmap(rect, image, 255, None);
            RestoreDC(self.dc, saved);
        }
    }

    fn surface_card(&self, rect: Rect) {
        self.card_rgb(
            rect,
            self.palette.container,
            self.palette.outline_variant,
            12,
        );
    }

    fn pill_badge(&self, rect: Rect, text: &str, fill: u32, ink: u32) {
        self.card_rgb(rect, fill, fill, rect.3 / 2);
        self.text_rgb(rect, text, 13, 500, ink, DT_CENTER);
    }

    fn m3_switch(&self, track_x: i32, track_y: i32, on: bool, enabled: bool) {
        let p = self.palette;
        let (track, outline, knob) = if enabled {
            if on {
                (p.primary, p.primary, p.on_primary)
            } else {
                (p.highest, p.outline, p.outline)
            }
        } else {
            let muted = blend(p.low, p.outline, 550);
            (blend(p.low, p.highest, 550), muted, muted)
        };
        let knob_size = if on { 24 } else { 16 };
        self.thick_card_rgb(
            Rect(track_x, track_y, 52, 32),
            color(track),
            color(outline),
            if on { 1 } else { 2 },
            16,
        );
        let knob_x = track_x + if on { 24 } else { 8 };
        self.card_rgb(
            Rect(knob_x, track_y + (32 - knob_size) / 2, knob_size, knob_size),
            knob,
            knob,
            knob_size / 2,
        );
    }

    fn m3_select(&self, rect: Rect, value: &str, enabled: bool) {
        let p = self.palette;
        let fill = if enabled {
            p.high
        } else {
            blend(p.low, p.high, 550)
        };
        let ink = if enabled {
            p.ink
        } else {
            blend(p.low, p.ink, 550)
        };
        let chevron = if enabled {
            p.quiet
        } else {
            blend(p.low, p.quiet, 550)
        };
        self.card_rgb(rect, fill, p.outline_variant, 8);
        self.label(
            Rect(rect.0 + 12, rect.1, rect.2 - 36, rect.3),
            value,
            12,
            400,
            ink,
        );
        self.text_rgb(
            Rect(rect.0 + rect.2 - 26, rect.1, 18, rect.3),
            "▾",
            13,
            400,
            chevron,
            DT_CENTER,
        );
    }

    fn draw_setting_row_text(
        &self,
        rect: Rect,
        title: &str,
        subtitle: Option<&str>,
        right_reserved: i32,
        enabled: bool,
    ) {
        let p = self.palette;
        let title_rgb = if enabled {
            p.ink
        } else {
            blend(p.low, p.ink, 550)
        };
        let sub_rgb = if enabled {
            p.quiet
        } else {
            blend(p.low, p.quiet, 550)
        };
        let text_w = (rect.2 - 16 - right_reserved).max(40);
        match subtitle.filter(|s| !s.is_empty()) {
            Some(sub) => {
                let top = rect.1 + (rect.3 - 36) / 2;
                self.label(
                    Rect(rect.0 + 16, top, text_w, 20),
                    title,
                    14,
                    400,
                    title_rgb,
                );
                self.label(
                    Rect(rect.0 + 16, top + 20, text_w, 16),
                    sub,
                    12,
                    400,
                    sub_rgb,
                );
            }
            None => {
                self.label(
                    Rect(rect.0 + 16, rect.1, text_w, rect.3),
                    title,
                    14,
                    400,
                    title_rgb,
                );
            }
        }
    }

    pub(super) fn button(&self, desktop: &Desktop, button: &Button, focused: bool, pressed: bool) {
        let Rect(_, _, width, height) = button.rect;
        let bounds = Rect(0, 0, width, height);
        let p = self.palette;
        match button.style {
            Style::Caption(kind) => {
                let bg = match kind {
                    CaptionKind::Step(_) => p.low,
                    _ => p.lowest,
                };
                self.fill_rgb(bounds, bg);
                if pressed {
                    let press_bg = if self.dark { p.high } else { p.highest };
                    self.card_rgb(bounds, press_bg, press_bg, height / 2);
                }
                let ink = if button.enabled { p.quiet } else { p.outline };
                match kind {
                    CaptionKind::Minimize => {
                        self.bitmap(
                            Rect((width - 16) / 2, (height - 16) / 2, 16, 16),
                            asset!("collapse"),
                            255,
                            Some(color(ink)),
                        );
                    }
                    CaptionKind::Maximize => {
                        self.bitmap(
                            Rect((width - 16) / 2, (height - 16) / 2, 16, 16),
                            asset!("expand"),
                            255,
                            Some(color(ink)),
                        );
                    }
                    CaptionKind::Close => {
                        self.text_rgb(bounds, "×", 16, 400, ink, DT_CENTER);
                    }
                    CaptionKind::Step(symbol) => {
                        self.card_rgb(bounds, p.high, p.high, height / 2);
                        self.text_rgb(bounds, symbol, 15, 500, p.ink, DT_CENTER);
                    }
                }
            }
            Style::Brand => {
                let palette = desktop.sidebar_palette;
                self.fill_color(bounds, palette.rail);
                if desktop.collapsed {
                    let (fill, ink) = if pressed {
                        (palette.selection, palette.selected_text)
                    } else {
                        (palette.toggle, palette.text)
                    };
                    self.card_color(bounds, fill, fill, 8);
                    self.bitmap(Rect(7, 7, 18, 18), asset!("expand"), 255, Some(ink));
                } else {
                    if pressed {
                        self.card_color(bounds, palette.toggle, palette.toggle, 12);
                    }
                    self.card_rgb(Rect(8, 8, 28, 28), p.primary, p.primary, 8);
                    self.bitmap(
                        Rect(14, 14, 16, 16),
                        asset!("logo"),
                        255,
                        Some(color(p.on_primary)),
                    );
                    self.text_color(
                        Rect(44, 4, width - 48, 20),
                        "CustomizeWindows",
                        (14, 600, w!("Segoe UI")),
                        color(p.ink),
                        DT_LEFT,
                    );
                    self.text_color(
                        Rect(44, 24, width - 48, 16),
                        "Material 3 · Win11",
                        (11, 400, w!("Segoe UI")),
                        color(p.quiet),
                        DT_LEFT,
                    );
                }
            }
            Style::Nav(page) => {
                let palette = desktop.sidebar_palette;
                let active = desktop.page.sidebar_page() == page;
                self.fill_color(bounds, palette.rail);
                if active || pressed {
                    self.card_color(bounds, palette.selection, palette.selection, 10);
                }
                if active {
                    self.card_color(
                        Rect(4, (height - 16) / 2, 3, 16),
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
                    Page::Home => asset!("home"),
                    Page::Taskbar => asset!("panel"),
                    Page::AdvancedTaskbar => asset!("layers"),
                    Page::WindowManager => asset!("window_manager"),
                    Page::Explorer => asset!("folder"),
                    Page::Start => asset!("start"),
                    Page::Wallpaper => asset!("wallpaper"),
                    Page::Icons => asset!("file"),
                    Page::Theme => asset!("theme"),
                    Page::Cursors => asset!("cursor"),
                    Page::LiveWallpaper => asset!("switch_apps"),
                    Page::Widgets => asset!("command_plus"),
                    Page::Background => asset!("shield"),
                    Page::Appearance => asset!("settings"),
                    Page::Restore => asset!("history"),
                };
                self.bitmap(Rect(13, (height - 18) / 2, 18, 18), icon, 255, Some(ink));
                self.text_color(
                    Rect(39, 0, width - 45, height),
                    button.label,
                    (13, if active { 600 } else { 500 }, w!("Segoe UI")),
                    ink,
                    DT_LEFT,
                );
            }
            Style::Setting(setting) => {
                self.fill_rgb(bounds, p.surface);
                let card_bg = if button.enabled && pressed {
                    p.high
                } else {
                    p.container
                };
                self.card_rgb(bounds, card_bg, p.outline_variant, 12);
                let subtitle = if desktop.taskbar.busy() {
                    Some("Đang xử lý…".to_string())
                } else if let Some(reason) = desktop.taskbar.unavailable_reason(setting) {
                    Some(reason.to_string())
                } else if desktop.taskbar.changed(setting) {
                    Some(desktop.taskbar.status(setting))
                } else {
                    None
                };
                match setting {
                    Setting::Alignment
                    | Setting::Combine
                    | Setting::CombineSecondary
                    | Setting::Search => {
                        let select = Rect(width - 188, (height - 40) / 2, 172, 40);
                        self.draw_setting_row_text(
                            bounds,
                            button.label,
                            subtitle.as_deref(),
                            200,
                            button.enabled,
                        );
                        let shown = select_label(setting, desktop.taskbar.value(setting));
                        self.m3_select(select, &shown, button.enabled);
                    }
                    _ => {
                        let on = desktop.taskbar.value(setting) == Some(Value::On);
                        self.draw_setting_row_text(
                            bounds,
                            button.label,
                            subtitle.as_deref(),
                            80,
                            button.enabled,
                        );
                        self.m3_switch(width - 68, (height - 32) / 2, on, button.enabled);
                    }
                }
            }
            Style::SwitchRow { on, note } => {
                self.fill_rgb(bounds, p.surface);
                let card_bg = if button.enabled && pressed {
                    p.high
                } else {
                    p.container
                };
                self.card_rgb(bounds, card_bg, p.outline_variant, 12);
                let dynamic_note: Option<String> = match note {
                    SwitchNote::None => None,
                    SwitchNote::Static(text) => Some((*text).into()),
                    SwitchNote::AltTab => {
                        if !desktop.fast.supported() {
                            Some("Bản dựng chưa hỗ trợ.".into())
                        } else if !desktop.taskbar.auto_hide() && desktop.switch_event.is_none() {
                            Some("Cần bật và áp dụng Tự động ẩn.".into())
                        } else {
                            None
                        }
                    }
                    SwitchNote::FastReveal => Some(if desktop.taskbar.busy() {
                        "Đang xử lý…".into()
                    } else {
                        desktop
                            .fast
                            .status(desktop.auto_hide_selected())
                            .to_string()
                    }),
                    SwitchNote::WallpaperMonitor => {
                        if desktop.wallpaper.monitor.is_some() {
                            Some(desktop.wallpaper.monitor_text())
                        } else {
                            None
                        }
                    }
                };
                self.draw_setting_row_text(
                    bounds,
                    button.label,
                    dynamic_note.as_deref(),
                    80,
                    button.enabled,
                );
                self.m3_switch(width - 68, (height - 32) / 2, on, button.enabled);
            }
            Style::WallpaperPosition => {
                self.fill_rgb(bounds, p.surface);
                let card_bg = if button.enabled && pressed {
                    p.high
                } else {
                    p.container
                };
                self.card_rgb(bounds, card_bg, p.outline_variant, 12);
                self.draw_setting_row_text(bounds, button.label, None, 200, button.enabled);
                let value = desktop
                    .wallpaper
                    .selected_position()
                    .map_or("Lấp đầy", super::wallpaper::position_label);
                self.m3_select(
                    Rect(width - 188, (height - 40) / 2, 172, 40),
                    value,
                    button.enabled,
                );
            }
            Style::Filled(bg) => {
                let outer = self.bg_rgb(bg);
                self.fill_rgb(bounds, outer);
                let (fill, ink) = if button.enabled {
                    let fill = if pressed {
                        blend(p.primary, p.on_primary, 120)
                    } else {
                        p.primary
                    };
                    (fill, p.on_primary)
                } else {
                    (blend(outer, p.high, 800), blend(outer, p.outline, 750))
                };
                self.card_rgb(bounds, fill, fill, height / 2);
                self.text_rgb(bounds, button.label, 13, 500, ink, DT_CENTER);
            }
            Style::Tonal(bg) => {
                let outer = self.bg_rgb(bg);
                self.fill_rgb(bounds, outer);
                let (fill, ink) = if button.enabled {
                    let fill = if pressed {
                        blend(p.tonal, p.on_tonal, 120)
                    } else {
                        p.tonal
                    };
                    (fill, p.on_tonal)
                } else {
                    (blend(outer, p.high, 700), blend(outer, p.outline, 700))
                };
                self.card_rgb(bounds, fill, fill, height / 2);
                self.text_rgb(bounds, button.label, 13, 500, ink, DT_CENTER);
            }
            Style::Outlined(bg) => {
                let outer = self.bg_rgb(bg);
                self.fill_rgb(bounds, outer);
                let (fill, border, ink) = if button.enabled {
                    let fill = if pressed {
                        blend(outer, p.ink, 80)
                    } else {
                        outer
                    };
                    (fill, p.outline, p.ink)
                } else {
                    (
                        outer,
                        blend(outer, p.outline, 550),
                        blend(outer, p.outline, 650),
                    )
                };
                self.card_rgb(bounds, fill, border, height / 2);
                self.text_rgb(bounds, button.label, 13, 500, ink, DT_CENTER);
            }
            Style::Text(bg) => {
                let outer = self.bg_rgb(bg);
                self.fill_rgb(bounds, outer);
                if button.enabled && pressed {
                    let fill = blend(outer, p.primary, 120);
                    self.card_rgb(bounds, fill, fill, height / 2);
                }
                let ink = if button.enabled {
                    p.primary
                } else {
                    blend(outer, p.outline, 600)
                };
                self.text_rgb(bounds, button.label, 13, 500, ink, DT_CENTER);
            }
        }
        self.draw_button_focus(desktop, button, bounds, focused);
    }

    fn draw_button_focus(&self, desktop: &Desktop, button: &Button, bounds: Rect, focused: bool) {
        if !focused {
            return;
        }
        let Rect(_, _, width, height) = bounds;
        let (inset, radius, stroke) = match button.style {
            Style::Nav(_) => (1, (height - 2) / 2, desktop.sidebar_palette.indicator),
            Style::Brand => (
                1,
                if desktop.collapsed { 8 } else { 12 },
                desktop.sidebar_palette.indicator,
            ),
            Style::Filled(_) => (2, (height - 4) / 2, color(self.palette.on_primary)),
            Style::Tonal(_) | Style::Outlined(_) | Style::Text(_) | Style::Caption(_) => {
                (1, (height - 2) / 2, color(self.palette.primary))
            }
            Style::Setting(_) | Style::SwitchRow { .. } | Style::WallpaperPosition => {
                (1, 12, color(self.palette.primary))
            }
        };
        let rect = Rect(
            inset,
            inset,
            (width - inset * 2).max(1),
            (height - inset * 2).max(1),
        )
        .scaled(self.scale);
        let thickness = (2.0 * self.scale).round().max(1.0) as i32;
        let diameter = (f64::from(radius * 2) * self.scale).round().max(0.0) as i32;
        // SAFETY: The owner-draw DC is live for this paint cycle. Previous pen and brush
        // are restored before deleting the owned pen; NULL_BRUSH is a borrowed stock object.
        unsafe {
            let pen = CreatePen(PS_SOLID, thickness, stroke);
            let old_pen = SelectObject(self.dc, pen);
            let old_brush = SelectObject(self.dc, GetStockObject(NULL_BRUSH));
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
        }
    }

    fn home(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;

        // Hero status card (y = 118, h = 114)
        let hero = Rect(x, 118, width, 114);
        self.surface_card(hero);
        let build_text = desktop.build.map_or_else(
            || "Windows 11 x64".into(),
            |b| format!("Windows 11 · Build {}.{}", b.build, b.revision),
        );
        self.pill_badge(
            Rect(x + width - 224, 132, 208, 24),
            &build_text,
            p.primary_container,
            p.on_primary_container,
        );
        self.label(
            Rect(x + 16, 130, width - 248, 24),
            "Không gian cá nhân hóa nhanh",
            16,
            600,
            p.ink,
        );
        let active_count = usize::from(desktop.window_manager.config.auto_resize_center)
            + usize::from(desktop.window_manager.config.always_on_top_hotkey)
            + usize::from(desktop.window_manager.config.smart_maximize_hotkey)
            + usize::from(desktop.desktop_mode.is_some())
            + usize::from(desktop.clock.is_some());
        let saved = restore_count(desktop);
        let summary = format!(
            "{active_count} tính năng nhanh đang bật · {saved} mốc Taskbar sẵn sàng khôi phục · Không DLL injection."
        );
        self.label(
            Rect(x + 16, 156, width - 248, 20),
            &summary,
            12,
            400,
            p.quiet,
        );

        self.label(
            Rect(x, 242, width, 20),
            "Bật tắt nhanh mô-đun (Áp dụng tức thì)",
            14,
            600,
            p.ink,
        );

        self.label(
            Rect(x, 416, width, 20),
            "Lối tắt cá nhân hóa thường dùng",
            14,
            600,
            p.ink,
        );

        let wm_note = if !desktop.window_manager.message.is_empty() {
            desktop.window_manager.message.clone()
        } else {
            "Mọi thay đổi Registry đều lưu mốc khôi phục trước khi ghi để hoàn tác an toàn.".into()
        };
        self.label(Rect(x, 498, width, 20), &wm_note, 12, 400, p.quiet);
    }

    fn taskbar(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        // Row 6: Bộ cài sẵn (y = 454, h = 46)
        self.surface_card(Rect(x, 454, width, 46));
        self.label(Rect(x + 12, 454, 160, 46), "Bộ cài sẵn", 14, 400, p.ink);
        if super::taskbar::PRESET_VERIFIED.is_empty() {
            self.label(
                Rect(x + 110, 454, width - 290, 46),
                "Chờ xác nhận TS-01, TS-02, TS-07 trên 25H2/26H2",
                12,
                400,
                p.outline,
            );
        }

        // Row 7: Mốc khôi phục gần nhất (y = 504, h = 60)
        self.surface_card(Rect(x, 504, width, 60));
        let count = restore_count(desktop);
        let subtitle = if count > 0 {
            Some(format!("{count} mục có thể khôi phục"))
        } else {
            None
        };
        self.draw_setting_row_text(
            Rect(x, 504, width, 60),
            "Mốc khôi phục gần nhất",
            subtitle.as_deref(),
            116,
            true,
        );
    }

    fn advanced_taskbar(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        self.label(
            Rect(x, 272, width, 24),
            "Tự ẩn theo cửa sổ đang dùng",
            16,
            600,
            p.ink,
        );
        let hint = if !desktop.advanced.supported {
            "Cần Windows 11 25H2 hoặc 26H2 x64."
        } else if !desktop.taskbar.adaptive_readable() {
            "Không đọc được mốc tự ẩn tạm thời."
        } else if desktop.taskbar.adaptive_saved() && !desktop.advanced.watching() {
            "Có mốc tự ẩn tạm thời. Khôi phục trước khi bật quy tắc mới."
        } else {
            "Các quy tắc thay đổi chế độ tự ẩn chung của Windows trong phiên hiện tại."
        };
        let hint_y = 542;
        self.label(Rect(x, hint_y, width, 18), hint, 12, 400, p.quiet);
    }

    fn window_manager(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        let panel = &desktop.window_manager;

        let size_row = Rect(x, 182, width, 58);
        self.surface_card(size_row);
        self.draw_setting_row_text(
            size_row,
            "Tỷ lệ kích thước cửa sổ mới",
            Some("Bấm nút bên phải để đổi nhanh 90% (chuẩn) / 85% / 80% vùng làm việc."),
            208,
            true,
        );

        let gap_row = Rect(x, 242, width, 58);
        self.surface_card(gap_row);
        self.draw_setting_row_text(
            gap_row,
            "Khoảng đệm lề (Window Gaps)",
            Some("Lề tối thiểu mỗi cạnh khi tự căn giữa và khi dùng Mở rộng có lề."),
            208,
            true,
        );

        let (managed, pinned) = panel.stats();
        let summary = format!(
            "Chờ sự kiện Win32 (không polling) · Đã căn giữa: {managed} cửa sổ · Đang ghim trên cùng: {pinned} · Ngoại lệ mặc định: {} ứng dụng.",
            panel.config.exceptions.len()
        );
        self.label(Rect(x, 438, width, 18), &summary, 12, 400, p.quiet);

        if !panel.message.is_empty() {
            self.label(
                Rect(x, 462, width, 18),
                &panel.message,
                12,
                400,
                if panel.failed { p.amber } else { p.quiet },
            );
        }
    }

    fn explorer(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        let panel = &desktop.explorer;

        let row = Rect(x, 118, width, 60);
        self.surface_card(row);
        self.draw_setting_row_text(
            row,
            customize_windows_core::explorer_settings::Setting::LaunchTo.label(),
            Some(customize_windows_core::explorer_settings::Setting::LaunchTo.description()),
            208,
            panel.editable(customize_windows_core::explorer_settings::Setting::LaunchTo),
        );

        self.label(
            Rect(x, 444, width, 18),
            "Chỉ ghi khóa HKCU\\Explorer\\Advanced công khai (không sửa DLL) và tự lưu mốc khôi phục riêng.",
            12,
            400,
            p.quiet,
        );

        let (status, warning) = if panel.busy() {
            (
                "Đang đọc hoặc ghi cài đặt File Explorer…".to_string(),
                false,
            )
        } else if !panel.message.is_empty() {
            (
                panel.message.lines().next().unwrap_or("").to_string(),
                panel.failed,
            )
        } else {
            let saved = panel.saved_count();
            (
                if saved > 0 {
                    format!("{saved} mục File Explorer đang có mốc khôi phục.")
                } else {
                    "Chưa có thay đổi nào đang lưu mốc cho File Explorer.".into()
                },
                false,
            )
        };
        self.label(
            Rect(x, 468, width, 18),
            &status,
            12,
            400,
            if warning { p.amber } else { p.quiet },
        );
    }

    fn start(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        let panel = &desktop.start;

        // Row 1: Bố cục Start (y = 118, h = 60)
        let row = Rect(x, 118, width, 60);
        self.surface_card(row);
        self.draw_setting_row_text(
            row,
            customize_windows_core::start_settings::Setting::Layout.label(),
            Some(customize_windows_core::start_settings::Setting::Layout.description()),
            208,
            panel.editable(customize_windows_core::start_settings::Setting::Layout),
        );

        // Scope note about start2.bin pins (y = 392, h = 18)
        self.label(
            Rect(x, 392, width, 18),
            "Bố cục và mục ghim trong start2.bin là dữ liệu nhị phân không có API công khai nên nằm ngoài phạm vi.",
            12,
            400,
            p.quiet,
        );

        // Status / feedback line (y = 416, h = 18)
        let (status, warning) = if panel.busy() {
            ("Đang đọc hoặc ghi cài đặt Start…".to_string(), false)
        } else if !panel.message.is_empty() {
            (
                panel.message.lines().next().unwrap_or("").to_string(),
                panel.failed,
            )
        } else {
            let saved = panel.saved_count();
            (
                if saved > 0 {
                    format!("{saved} mục Start đang có mốc khôi phục.")
                } else {
                    "Thay đổi ghi trực tiếp vào Registry của tài khoản hiện tại và có mốc khôi phục riêng.".into()
                },
                false,
            )
        };
        self.label(
            Rect(x, 416, width, 18),
            &status,
            12,
            400,
            if warning { p.amber } else { p.quiet },
        );
    }

    fn wallpaper(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        let panel = &desktop.wallpaper;
        let view = panel.view.as_ref();

        // Row 1: Nguồn (y = 118, h = 46)
        self.surface_card(Rect(x, 118, width, 46));
        self.label(Rect(x + 12, 118, 120, 46), "Nguồn", 14, 400, p.ink);

        // Row 2: Live real-data wallpaper preview card + summary (y = 168, h = 126)
        let solid_rgb = panel
            .selected_color()
            .map(|bgr| ((bgr & 0xff) << 16) | (bgr & 0xff00) | ((bgr >> 16) & 0xff));
        let active_source = panel.active_source();
        let active_path: Option<&Path> =
            match (&panel.changes.source, view.map(|v| &v.state.source)) {
                (Some(SourceChoice::Picture { path, .. }), _) => Some(path.as_path()),
                (Some(SourceChoice::Slideshow(slide)), _) => {
                    slide.items.first().map(PathBuf::as_path)
                }
                (None, Some(Source::Slideshow(slide))) => slide.items.first().map(PathBuf::as_path),
                (None, Some(Source::Pictures(pictures))) => panel
                    .monitor
                    .as_ref()
                    .and_then(|id| pictures.get(id))
                    .or_else(|| pictures.values().next())
                    .map(PathBuf::as_path),
                _ => None,
            };

        let preview_w = 244;
        let preview_outer = Rect(x, 168, preview_w, 126);
        self.thick_card_rgb(preview_outer, color(p.container), color(p.primary), 2, 12);
        let preview_inner = Rect(x + 4, 172, preview_w - 8, 118);

        if active_source == super::wallpaper::ActiveSource::Solid {
            let fill = solid_rgb.unwrap_or(p.high);
            self.card_rgb(preview_inner, fill, fill, 8);
            let hex = format!("#{fill:06X}");
            self.pill_badge(Rect(x + 12, 258, 96, 24), &hex, p.lowest, p.ink);
        } else if let Some(image_bytes) = active_path.and_then(cached_wallpaper_preview) {
            self.rounded_bitmap(preview_inner, &image_bytes, 8);
        } else {
            self.card_rgb(preview_inner, p.high, p.outline_variant, 8);
            self.text_rgb(
                preview_inner,
                "Chưa tải được ảnh xem trước",
                12,
                500,
                p.quiet,
                DT_CENTER,
            );
        }

        // Real-data wallpaper summary card next to preview
        let info_x = x + preview_w + 12;
        let info_w = (width - preview_w - 12).max(160);
        let info_card = Rect(info_x, 168, info_w, 126);
        self.surface_card(info_card);
        let mode_title = match active_source {
            super::wallpaper::ActiveSource::Picture => "Hình nền tĩnh hiện tại",
            super::wallpaper::ActiveSource::Slideshow => "Trình chiếu thư mục hiện tại",
            super::wallpaper::ActiveSource::Solid => "Màu nền đơn sắc hiện tại",
        };
        self.label(
            Rect(info_x + 16, 182, info_w - 32, 22),
            mode_title,
            14,
            600,
            p.ink,
        );
        let source_detail = match active_source {
            super::wallpaper::ActiveSource::Solid => solid_rgb.map_or_else(
                || "Đang dùng màu nền mặc định của Windows.".into(),
                |rgb| format!("Màu đặc thực tế: #{rgb:06X}"),
            ),
            super::wallpaper::ActiveSource::Slideshow => {
                let count = panel.slide().map_or(0, |s| s.items.len());
                let name = active_path
                    .and_then(|path| path.file_name())
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "Chưa chọn thư mục".into());
                format!("{count} ảnh trong danh sách · Ảnh đầu: {name}")
            }
            super::wallpaper::ActiveSource::Picture => active_path
                .and_then(|path| path.file_name())
                .map(|n| format!("Tệp ảnh thực tế: {}", n.to_string_lossy()))
                .unwrap_or_else(|| "Chưa có tệp ảnh nền được chọn.".into()),
        };
        self.label(
            Rect(info_x + 16, 210, info_w - 32, 20),
            &source_detail,
            12,
            400,
            p.quiet,
        );
        let pos_label = panel
            .selected_position()
            .map_or("Lấp đầy", super::wallpaper::position_label);
        let monitor_info = panel.monitor_text();
        let meta_line = format!("Kiểu khớp: {pos_label} · {monitor_info}");
        self.label(
            Rect(info_x + 16, 236, info_w - 32, 20),
            &meta_line,
            12,
            400,
            p.quiet,
        );
        let restore_hint = if panel.restore_available() {
            "Mốc khôi phục hình nền gốc: Sẵn sàng"
        } else {
            "Mốc khôi phục: Tự động lưu trước khi áp dụng"
        };
        self.label(
            Rect(info_x + 16, 262, info_w - 32, 20),
            restore_hint,
            12,
            500,
            p.primary,
        );

        // Caption below Kiểu hiển thị (y = 370, h = 16)
        let mut caption = "Giữa · Lát · Kéo giãn · Vừa khung · Lấp đầy · Trải rộng".to_string();
        if let Some(slide) = panel.slide() {
            let interval = panel.interval_text().unwrap_or_default();
            let order = if slide.shuffle {
                "Ngẫu nhiên"
            } else {
                "Theo thứ tự"
            };
            caption = format!("Trình chiếu · {interval} · {order}");
        }
        self.label(Rect(x, 370, width, 16), &caption, 12, 400, p.quiet);

        // Row 5: Tệp ảnh (y = 454, h = 64)
        let file_row = Rect(x, 454, width, 64);
        self.surface_card(file_row);
        let subtitle = match (&panel.changes.source, view.map(|view| &view.state.source)) {
            (Some(SourceChoice::Picture { path, .. }), _) => {
                format!("Ảnh chờ áp dụng · {}", path.display())
            }
            (Some(SourceChoice::Slideshow(slide)), _) => {
                format!("Thư mục chờ áp dụng · {}", slide.items[0].display())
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
                    || "Ảnh riêng theo màn hình.".into(),
                    |path| path.display().to_string(),
                )
            }
            (None, Some(Source::Solid)) => solid_rgb.map_or_else(
                || "Windows đang dùng nền màu đặc.".into(),
                |rgb| format!("Màu đặc · #{rgb:06X}"),
            ),
            _ => "Chọn ảnh từ máy để đặt làm hình nền.".into(),
        };
        let reserved = if panel.slide().is_some() { 260 } else { 120 };
        self.draw_setting_row_text(file_row, "Tệp ảnh", Some(&subtitle), reserved, true);

        let note = if panel.busy() {
            "Đang xử lý hình nền…"
        } else if desktop.locks().lock_individuals {
            "Đang dùng gói chủ đề .theme. Khôi phục gói ở trang Chủ đề Windows trước khi sửa hình nền."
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
        if !note.is_empty() {
            self.label(Rect(x, 524, width, 18), note, 12, 400, p.amber);
        }
    }

    fn icons(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        let panel = &desktop.icons;
        let entry = panel.selected_entry();

        // Row 1: Mục đang chọn (y = 118, h = 64)
        let row1 = Rect(x, 118, width, 64);
        self.surface_card(row1);
        let selected = panel.current.as_ref().map_or_else(
            || "Chưa chọn shortcut hoặc thư mục.".into(),
            |item| {
                let status = entry.map_or("", super::icons::status_label);
                if status.is_empty() {
                    item.path.display().to_string()
                } else {
                    format!("{} · {status}", item.path.display())
                }
            },
        );
        self.draw_setting_row_text(
            row1,
            "Mục đang chọn",
            Some(&selected),
            if panel.rows.is_empty() { 116 } else { 200 },
            panel.enabled(),
        );

        // Row 2: Tệp .ico và chỉ số (y = 186, h = 64)
        let row2 = Rect(x, 186, width, 64);
        self.surface_card(row2);
        let icon = panel
            .icon
            .as_ref()
            .or_else(|| entry.map(|entry| &entry.icon))
            .map_or_else(
                || "Chưa chọn tệp ICO.".into(),
                |path| path.display().to_string(),
            );
        self.draw_setting_row_text(
            row2,
            "Tệp .ico và chỉ số",
            Some(&icon),
            if panel.imported.is_empty() { 204 } else { 290 },
            panel.enabled(),
        );

        // Row 3: Thư mục (y = 254, h = 64)
        let row3 = Rect(x, 254, width, 64);
        self.surface_card(row3);
        let readonly = panel.failed && panel.detail.to_ascii_lowercase().contains("chỉ đọc");
        self.draw_setting_row_text(
            row3,
            if readonly {
                "Thư mục chỉ đọc"
            } else {
                "Thư mục cục bộ"
            },
            Some(if readonly {
                "Thư mục này chưa cho phép ghi biểu tượng."
            } else {
                "Chọn thư mục cục bộ để áp dụng biểu tượng qua desktop.ini."
            }),
            132,
            panel.enabled() && !readonly,
        );

        // Compact status summary below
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
        let summary = format!(
            "{} mục đã lưu · {reapply} cần áp dụng lại · {pending} lần ghi dở dang",
            panel.rows.len()
        );
        self.label(Rect(x, 326, width, 18), &summary, 12, 400, p.quiet);

        let detail = if panel.busy() {
            "Đang xử lý biểu tượng…"
        } else {
            panel.detail.lines().next().unwrap_or("")
        };
        if !detail.is_empty() {
            self.label(
                Rect(x, 392, width, 18),
                detail,
                12,
                400,
                if panel.failed { p.amber } else { p.quiet },
            );
        }
    }

    fn theme(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        let panel = &desktop.theme;

        // Row 1: Ứng dụng (y = 118, h = 46)
        self.surface_card(Rect(x, 118, width, 46));
        self.label(Rect(x + 12, 118, 200, 46), "Ứng dụng", 14, 400, p.ink);

        // Row 2: Hệ thống (y = 168, h = 46)
        self.surface_card(Rect(x, 168, width, 46));
        self.label(Rect(x + 12, 168, 200, 46), "Hệ thống", 14, 400, p.ink);

        // Row 3: Màu nhấn (y = 218, h = 60)
        let accent_row = Rect(x, 218, width, 60);
        self.surface_card(accent_row);
        let effective = panel.view.as_ref().and_then(|view| view.effective_color);
        let accent_rgb = panel
            .draft
            .or_else(|| {
                panel.accent().and_then(|accent| {
                    if accent.is_automatic() {
                        effective.or_else(|| accent.selected_rgb())
                    } else {
                        accent.selected_rgb()
                    }
                })
            })
            .or(effective)
            .unwrap_or(p.primary);
        let accent_note = panel.draft.map(|rgb| format!("Chờ áp dụng #{rgb:06X}"));
        self.draw_setting_row_text(accent_row, "Màu nhấn", accent_note.as_deref(), 120, true);
        self.card_rgb(
            Rect(x + width - 102, 236, 24, 24),
            accent_rgb,
            accent_rgb,
            8,
        );

        // Row 4: Gói chủ đề .theme (y = 286, h = 72)
        let pack_row = Rect(x, 286, width, 72);
        self.surface_card(pack_row);
        let pack_status = desktop.theme_pack.status_line();
        self.draw_setting_row_text(
            pack_row,
            "Gói chủ đề (.theme)",
            Some(&pack_status),
            356,
            desktop.theme_pack.supported && !desktop.locks().lock_pack,
        );

        let (message, warning) = if desktop.locks().lock_individuals {
            (
                "Đang dùng gói chủ đề .theme. Bấm Khôi phục gói trước khi sửa riêng từng mục màu."
                    .into(),
                true,
            )
        } else if !desktop.theme_pack.message.is_empty() {
            (
                desktop
                    .theme_pack
                    .message
                    .lines()
                    .next()
                    .unwrap_or("")
                    .into(),
                desktop.theme_pack.failed,
            )
        } else {
            panel.banner_message()
        };
        if !message.is_empty() {
            self.label(
                Rect(x, 366, width, 20),
                &message,
                12,
                400,
                if warning { p.amber } else { p.quiet },
            );
        }
    }

    fn cursors(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        let panel = &desktop.cursors;

        // Row 1: Bộ con trỏ (y = 118, h = 60)
        let row1 = Rect(x, 118, width, 60);
        self.surface_card(row1);
        let scheme = panel.scheme_label();
        self.draw_setting_row_text(
            row1,
            "Bộ con trỏ (Scheme)",
            Some(&scheme),
            124,
            panel.supported,
        );

        // Row 2: Vai trò con trỏ (y = 182, h = 64)
        let row2 = Rect(x, 182, width, 64);
        self.surface_card(row2);
        let role_desc = format!(
            "{} · {}",
            panel.selected_role.label(),
            panel.selected_role_path()
        );
        self.draw_setting_row_text(
            row2,
            "Vai trò con trỏ",
            Some(&role_desc),
            324,
            panel.supported,
        );

        // Row 3: Tóm tắt 17 vai trò trong HKCU\Control Panel\Cursors (y = 250, h = 92)
        let row3 = Rect(x, 250, width, 92);
        self.surface_card(row3);
        let custom = panel.shown().map_or(0, |snap| snap.custom_count());
        let summary_title = format!("Đang cấu hình {custom}/17 vai trò có tệp con trỏ riêng");
        let summary_desc = if panel.draft.is_some() {
            "Có thay đổi chờ áp dụng. Bấm Áp dụng để ghi Registry và nạp lại con trỏ Windows."
        } else if panel.view.as_ref().is_some_and(|view| view.restore) {
            "Đã lưu mốc khôi phục 17 khóa con trỏ gốc trong cursors-restore-v1.bin."
        } else {
            "Hỗ trợ chọn bộ có sẵn của Windows hoặc tệp .cur / .ani cục bộ cho từng vai trò."
        };
        self.draw_setting_row_text(
            row3,
            &summary_title,
            Some(summary_desc),
            16,
            panel.supported,
        );

        // QA cache notice (y = 354, h = 20)
        self.label(
            Rect(x, 354, width, 20),
            "Lưu ý: đổi con trỏ không cần khởi động lại, nhưng vài ứng dụng giữ cache con trỏ tới khi mở lại.",
            12,
            400,
            p.quiet,
        );

        // Status / feedback line (y = 380, h = 20)
        let (status, warning) = if panel.busy() {
            ("Đang đọc hoặc ghi con trỏ chuột…", false)
        } else if desktop.locks().lock_individuals {
            (
                "Đang dùng gói chủ đề .theme. Khôi phục gói ở trang Chủ đề Windows trước khi sửa con trỏ.",
                true,
            )
        } else if !panel.message.is_empty() {
            (panel.message.lines().next().unwrap_or(""), panel.failed)
        } else {
            ("", false)
        };
        if !status.is_empty() {
            self.label(
                Rect(x, 380, width, 20),
                status,
                12,
                400,
                if warning { p.amber } else { p.quiet },
            );
        }
    }

    fn live_wallpaper(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        let live = &desktop.live;

        // Row 1: Nguồn (y = 118, h = 48)
        let row = Rect(x, 118, width, 48);
        self.surface_card(row);
        let source = live.source.as_ref().and_then(|path| {
            path.file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .or_else(|| Some(path.display().to_string()))
        });
        self.draw_setting_row_text(row, "Nguồn", source.as_deref(), 230, live.supported);

        // Section label: Tạm dừng khi (y = 170, h = 20)
        self.label(Rect(x, 170, width, 20), "Tạm dừng khi", 13, 500, p.quiet);

        // Compatibility / status note (y = 450, h = 18)
        let status = if desktop.wallpaper.busy() {
            "Đang xử lý hình nền tĩnh. Chờ thao tác hoàn tất."
        } else if !live.message.is_empty() {
            &live.message
        } else if !live.supported {
            "Thử nghiệm chỉ hỗ trợ Windows 11 25H2 và 26H2 x64. Dùng trang Hình nền tĩnh trong ứng dụng."
        } else if live.stale {
            "Phiên trước chưa tắt sạch. Dọn mốc trước khi bật lại."
        } else {
            "Thử nghiệm trên Windows 11 25H2 và 26H2 x64 (WorkerW). Tự về hình nền tĩnh nếu gắn thất bại."
        };
        self.label(
            Rect(x, 450, width, 18),
            status,
            12,
            400,
            if !live.supported { p.amber } else { p.quiet },
        );
    }

    fn widgets(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        let (message, rgb) = if let Some(error) = desktop.clock_error.as_deref() {
            (error, p.amber)
        } else if !desktop.clock_available() {
            (
                "Tùy chọn dành cho bản dựng Windows 11 25H2 và 26H2 mục tiêu.",
                p.amber,
            )
        } else {
            (
                "Có thể bật hoặc tắt từ menu khay. Các tùy chọn có hiệu lực trong phiên hiện tại.",
                p.quiet,
            )
        };
        self.label(Rect(x, 254, width, 20), message, 12, 400, rgb);
    }

    fn background(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        // Row 1: Khi đóng cửa sổ (y = 118, h = 64)
        let row1 = Rect(x, 118, width, 64);
        self.surface_card(row1);
        self.draw_setting_row_text(
            row1,
            "Khi đóng cửa sổ",
            Some("Ứng dụng tiếp tục chạy dưới khay hệ thống."),
            130,
            true,
        );

        // Row 2: Biểu tượng khay (y = 186, h = 60)
        let row2 = Rect(x, 186, width, 60);
        self.surface_card(row2);
        self.draw_setting_row_text(row2, "Biểu tượng khay", None, 130, true);
        let tray_label = if desktop.tray {
            "Đã đăng ký"
        } else {
            "Không dùng được"
        };
        let tray_w = if desktop.tray { 100 } else { 132 };
        self.pill_badge(
            Rect(x + width - tray_w - 16, 200, tray_w, 32),
            tray_label,
            p.tonal,
            p.on_tonal,
        );

        self.label(
            Rect(x, 254, width, 20),
            "Dùng menu khay để mở lại CustomizeWindows hoặc thoát ứng dụng.",
            12,
            400,
            p.quiet,
        );
    }

    fn appearance(&self, desktop: &Desktop, x: i32, width: i32, dc: HDC, viewport: &Viewport) {
        let p = self.palette;
        // Row 1: Giao diện ứng dụng (y = 118, h = 46)
        self.surface_card(Rect(x, 118, width, 46));
        self.label(
            Rect(x + 12, 118, 200, 46),
            "Giao diện ứng dụng",
            14,
            400,
            p.ink,
        );

        // Row 2: Mốc khôi phục (y = 168, h = 60)
        let row2 = Rect(x, 168, width, 60);
        self.surface_card(row2);
        self.draw_setting_row_text(row2, "Mốc khôi phục", None, 120, true);

        // Row 3: Phiên bản (y = 232, h = 40, fill surfaceContainerHigh)
        self.card_rgb(Rect(x, 232, width, 40), p.high, p.high, 12);
        self.label(Rect(x + 12, 232, 160, 40), "Phiên bản", 14, 400, p.ink);
        let version = desktop.build.map_or_else(
            || format!("CustomizeWindows v{}", env!("CARGO_PKG_VERSION")),
            |b| {
                format!(
                    "Windows 11 · {}.{} · v{}",
                    b.build,
                    b.revision,
                    env!("CARGO_PKG_VERSION")
                )
            },
        );
        self.text_rgb(
            Rect(x + 180, 232, width - 192, 40),
            &version,
            12,
            400,
            p.quiet,
            DT_RIGHT,
        );

        // Row 4: Độ mờ cửa sổ (y = 276, h = 56)
        self.surface_card(Rect(x, 276, width, 56));
        self.label(Rect(x + 16, 276, 180, 56), "Độ mờ cửa sổ", 14, 400, p.ink);
        draw_opacity(desktop, dc, viewport);

        if let Some(error) = &desktop.appearance_error {
            self.label(Rect(x, 340, width, 20), error, 12, 400, p.amber);
        }
    }

    fn restore(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        self.label(
            Rect(x, 118, width, 20),
            "Xem giá trị đã lưu trước khi đưa Taskbar về trạng thái trước lần áp dụng.",
            14,
            400,
            p.quiet,
        );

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

        // Table header (y = 142, h = 40, surfaceContainerHigh)
        self.card_rgb(Rect(x, 142, width, 40), p.high, p.high, 12);
        self.fill_rgb(Rect(x, 170, width, 12), p.high);
        let c1 = 16;
        let c2 = 294.min(width * 32 / 100);
        let c3 = 476.min(width * 52 / 100);
        let c4 = 720.min(width * 78 / 100);
        for (col, title, col_w) in [
            (c1, "CÀI ĐẶT", c2 - c1 - 12),
            (c2, "HIỆN TẠI", c3 - c2 - 12),
            (c3, "TRƯỚC KHI ÁP DỤNG", c4 - c3 - 12),
            (c4, "TRẠNG THÁI", width - c4 - 16),
        ] {
            self.label(Rect(x + col, 142, col_w, 40), title, 12, 600, p.quiet);
        }

        let row_h = 44;
        if rows.is_empty() {
            self.card_rgb(Rect(x, 184, width, row_h), p.low, p.low, 12);
            self.fill_rgb(Rect(x, 184, width, 12), p.low);
            self.label(
                Rect(x + c1, 184, width - 32, row_h),
                "Chưa có cài đặt để khôi phục.",
                14,
                400,
                p.quiet,
            );
            return;
        }

        let max_visible = 7;
        let visible_len = rows.len().min(max_visible);
        for (index, (name, current, original, status)) in
            rows.into_iter().take(visible_len).enumerate()
        {
            let y = 184 + index as i32 * (row_h + 2);
            let is_last = index + 1 == visible_len;
            if is_last {
                self.card_rgb(Rect(x, y, width, row_h), p.low, p.low, 12);
                self.fill_rgb(Rect(x, y, width, 12), p.low);
            } else {
                self.fill_rgb(Rect(x, y, width, row_h), p.low);
            }
            self.label(Rect(x + c1, y, c2 - c1 - 12, row_h), name, 14, 400, p.ink);
            self.label(
                Rect(x + c2, y, c3 - c2 - 12, row_h),
                &current,
                14,
                400,
                p.ink,
            );
            self.label(
                Rect(x + c3, y, c4 - c3 - 12, row_h),
                &original,
                14,
                400,
                p.ink,
            );
            self.label(
                Rect(x + c4, y, width - c4 - 16, row_h),
                status,
                14,
                400,
                if status == "Xung đột" {
                    p.amber
                } else {
                    p.quiet
                },
            );
        }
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
    let p = canvas.palette;
    let slider = desktop.slider_x(viewport);
    canvas.fill_rgb(
        Rect(slider - 8, SLIDER_Y - 14, SLIDER_WIDTH + 116, 32),
        p.low,
    );
    canvas.card_rgb(
        Rect(slider, SLIDER_Y, SLIDER_WIDTH, 4),
        p.highest,
        p.highest,
        2,
    );
    let current = i32::from(desktop.opacity) * SLIDER_WIDTH / 100;
    canvas.card_rgb(Rect(slider, SLIDER_Y, current, 4), p.primary, p.primary, 2);
    canvas.card_rgb(
        Rect(slider + current - 8, SLIDER_Y - 6, 16, 16),
        p.primary,
        p.on_primary,
        8,
    );
    canvas.text_rgb(
        Rect(slider + SLIDER_WIDTH + 48, SLIDER_Y - 10, 48, 24),
        &format!("{}%", desktop.opacity),
        12,
        500,
        p.ink,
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

fn page_header(page: Page) -> (&'static str, &'static str) {
    match page {
        Page::Home => ("TỔNG QUAN · MATERIAL 3", "Trang chủ"),
        Page::Taskbar => ("CÀI ĐẶT", "Taskbar"),
        Page::AdvancedTaskbar => ("THANH TÁC VỤ", "Taskbar nâng cao"),
        Page::WindowManager => ("QUẢN LÝ CỬA SỔ · RỦI RO THẤP", "Quản lý cửa sổ"),
        Page::Explorer => ("HKCU AN TOÀN · RỦI RO THẤP", "File Explorer & Desktop"),
        Page::Start => ("CÁ NHÂN HÓA", "Menu Start"),
        Page::Wallpaper => ("CÁ NHÂN HÓA", "Hình nền"),
        Page::Icons => ("CÁ NHÂN HÓA", "Biểu tượng"),
        Page::Theme => ("CÁ NHÂN HÓA", "Chủ đề Windows"),
        Page::Cursors => ("CÁ NHÂN HÓA", "Con trỏ chuột"),
        Page::LiveWallpaper => ("THỬ NGHIỆM · HIỂN THỊ", "Hình nền động"),
        Page::Widgets => ("KHÔNG GIAN LÀM VIỆC", "Widget desktop"),
        Page::Background => ("VÒNG ĐỜI ỨNG DỤNG", "Chạy nền"),
        Page::Appearance => ("ỨNG DỤNG", "Cài đặt"),
        Page::Restore => ("THANH TÁC VỤ", "Khôi phục cài đặt"),
    }
}

fn footer_caption(desktop: &Desktop) -> String {
    match desktop.page {
        Page::Home => {
            format!(
                "An toàn khôi phục · {} mốc Taskbar đang lưu · Chế độ chờ sự kiện Win32",
                restore_count(desktop)
            )
        }
        Page::Taskbar => {
            if !desktop.taskbar.feedback.is_empty() {
                desktop.taskbar.feedback.clone()
            } else if desktop.can_apply() {
                "Có thay đổi chờ áp dụng".into()
            } else {
                "CustomizeWindows".into()
            }
        }
        Page::AdvancedTaskbar => {
            if !desktop.advanced.message.is_empty() {
                desktop.advanced.message.clone()
            } else if !desktop.taskbar.feedback.is_empty() {
                desktop.taskbar.feedback.clone()
            } else {
                "CustomizeWindows".into()
            }
        }
        Page::WindowManager => {
            if !desktop.window_manager.message.is_empty() {
                desktop.window_manager.message.clone()
            } else if desktop.window_manager.config.any_active() {
                "Quản lý cửa sổ đang chạy chờ sự kiện".into()
            } else {
                "CustomizeWindows".into()
            }
        }
        Page::Explorer => {
            if !desktop.explorer.message.is_empty() {
                desktop
                    .explorer
                    .message
                    .lines()
                    .next()
                    .unwrap_or("CustomizeWindows")
                    .into()
            } else if desktop.explorer.can_apply() {
                "Có thay đổi File Explorer chờ áp dụng".into()
            } else {
                "CustomizeWindows".into()
            }
        }
        Page::Start => {
            if !desktop.start.message.is_empty() {
                desktop
                    .start
                    .message
                    .lines()
                    .next()
                    .unwrap_or("CustomizeWindows")
                    .into()
            } else if desktop.start.can_apply() {
                "Có thay đổi Start chờ áp dụng".into()
            } else {
                "CustomizeWindows".into()
            }
        }
        Page::Cursors => {
            if !desktop.cursors.message.is_empty() {
                desktop
                    .cursors
                    .message
                    .lines()
                    .next()
                    .unwrap_or("CustomizeWindows")
                    .into()
            } else if desktop.cursors.can_apply(false) {
                "Có thay đổi con trỏ chờ áp dụng".into()
            } else {
                "CustomizeWindows".into()
            }
        }
        Page::Restore => {
            if !desktop.taskbar.feedback.is_empty() {
                desktop.taskbar.feedback.clone()
            } else {
                format!("{} mục có thể khôi phục", restore_count(desktop))
            }
        }
        _ => "CustomizeWindows".into(),
    }
}

pub(super) fn draw(desktop: &Desktop, window: HWND, dc: HDC, viewport: Viewport) {
    let canvas = Canvas::new(dc, viewport.scale, desktop.dark);
    let p = canvas.palette;
    let footer_y = viewport.height - FOOTER_HEIGHT;

    // SAFETY: Fill the entire client rect with the surface background first.
    unsafe {
        let mut client = RECT::default();
        GetClientRect(window, &mut client);
        let brush = CreateSolidBrush(color(p.surface));
        FillRect(dc, &client, brush);
        DeleteObject(brush);
    }

    let rail_px = desktop.sidebar_pixels(&viewport);
    let rail = viewport.px_to_layout(rail_px);
    let pane_w = viewport.width - rail;

    // Full-height sidebar rail (y = 0 .. viewport.height)
    let mut rail_bounds = Rect(0, 0, rail, viewport.height).scaled(viewport.scale);
    rail_bounds.right = rail_px;
    canvas.fill_pixels(&rail_bounds, desktop.sidebar_palette.rail);
    rail_bounds.left = rail_px - viewport.dip_to_px(1);
    canvas.fill_pixels(&rail_bounds, desktop.sidebar_palette.divider);

    if !desktop.collapsed {
        for &(group_label, group_y) in NAV_GROUPS {
            canvas.label(
                Rect(22, group_y, rail - 32, 14),
                group_label,
                10,
                600,
                p.outline,
            );
        }
        // Subtle tray status chip at bottom of sidebar (y = 648..672)
        let tray_chip = Rect(12, viewport.height - 32, rail - 24, 24);
        canvas.card_rgb(tray_chip, p.container, p.outline_variant, 8);
        canvas.card_rgb(
            Rect(tray_chip.0 + 10, tray_chip.1 + 8, 8, 8),
            p.green,
            p.green,
            4,
        );
        canvas.label(
            Rect(tray_chip.0 + 24, tray_chip.1, tray_chip.2 - 30, tray_chip.3),
            if desktop.tray {
                "Đang chạy ở khay"
            } else {
                "Chế độ cửa sổ"
            },
            11,
            500,
            p.quiet,
        );
    }

    // Right pane title bar (height 48, surfaceContainerLowest)
    let (overline, title) = page_header(desktop.page);
    let breadcrumb = format!("CustomizeWindows  ›  {title}");
    canvas.fill_rgb(Rect(rail, 0, pane_w, CAPTION_HEIGHT), p.lowest);
    canvas.fill_rgb(Rect(rail, CAPTION_HEIGHT - 1, pane_w, 1), p.outline_variant);
    canvas.label(
        Rect(rail + 24, 0, pane_w - 160, CAPTION_HEIGHT),
        &breadcrumb,
        12,
        500,
        p.quiet,
    );

    // Right pane footer bar (height 52, surfaceContainerLow)
    canvas.fill_rgb(Rect(rail, footer_y, pane_w, FOOTER_HEIGHT), p.low);
    canvas.fill_rgb(Rect(rail, footer_y, pane_w, 1), p.outline_variant);
    let footer_text = footer_caption(desktop);
    canvas.label(
        Rect(rail + 24, footer_y, pane_w - 320, FOOTER_HEIGHT),
        &footer_text,
        12,
        400,
        p.quiet,
    );

    // Page header (overline + 24px title)
    let x = desktop.left(&viewport);
    let width = viewport.width - 24 - x;
    canvas.label(Rect(x, 62, width, 16), overline, 11, 600, p.primary);
    canvas.label(Rect(x, 80, width, 32), title, 22, 600, p.ink);

    match desktop.page {
        Page::Home => canvas.home(desktop, x, width),
        Page::Taskbar => canvas.taskbar(desktop, x, width),
        Page::AdvancedTaskbar => canvas.advanced_taskbar(desktop, x, width),
        Page::WindowManager => canvas.window_manager(desktop, x, width),
        Page::Explorer => canvas.explorer(desktop, x, width),
        Page::Start => canvas.start(desktop, x, width),
        Page::Wallpaper => canvas.wallpaper(desktop, x, width),
        Page::Icons => canvas.icons(desktop, x, width),
        Page::Theme => canvas.theme(desktop, x, width),
        Page::Cursors => canvas.cursors(desktop, x, width),
        Page::LiveWallpaper => canvas.live_wallpaper(desktop, x, width),
        Page::Widgets => canvas.widgets(desktop, x, width),
        Page::Background => canvas.background(desktop, x, width),
        Page::Appearance => canvas.appearance(desktop, x, width, dc, &viewport),
        Page::Restore => canvas.restore(desktop, x, width),
    }
}

const PREVIEW_WIDTH: i32 = 320;
const PREVIEW_HEIGHT: i32 = 160;
const PIXEL_FORMAT_32BPP_ARGB: i32 = 0x0026_200A;

struct WallpaperPreviewCache {
    path: PathBuf,
    modified: Option<SystemTime>,
    bytes: Option<Vec<u8>>,
}

thread_local! {
    static WALLPAPER_PREVIEW: RefCell<Option<WallpaperPreviewCache>> = const { RefCell::new(None) };
}

fn cached_wallpaper_preview(path: &Path) -> Option<Vec<u8>> {
    let modified = fs::metadata(path)
        .ok()
        .and_then(|meta| meta.modified().ok());
    WALLPAPER_PREVIEW.with(|cell| {
        if let Some(cached) = cell.borrow().as_ref()
            && cached.path == path
            && cached.modified == modified
        {
            return cached.bytes.clone();
        }
        let bytes = decode_wallpaper_preview(path);
        *cell.borrow_mut() = Some(WallpaperPreviewCache {
            path: path.to_path_buf(),
            modified,
            bytes: bytes.clone(),
        });
        bytes
    })
}

fn decode_wallpaper_preview(path: &Path) -> Option<Vec<u8>> {
    let mut wide_path: Vec<u16> = path.as_os_str().encode_wide().collect();
    wide_path.push(0);

    let mut out = vec![0u8; 8 + (PREVIEW_WIDTH as usize) * (PREVIEW_HEIGHT as usize) * 4];
    out[0..4].copy_from_slice(&PREVIEW_WIDTH.to_le_bytes());
    out[4..8].copy_from_slice(&PREVIEW_HEIGHT.to_le_bytes());

    let mut token: usize = 0;
    let input = GdiplusStartupInput {
        GdiplusVersion: 1,
        DebugEventCallback: 0,
        SuppressBackgroundThread: 0,
        SuppressExternalCodecs: 0,
    };

    // SAFETY: All GDI+ handles are owned by this function on the UI thread,
    // `out[8..]` stays pinned at its allocation while `dest` references it,
    // and every handle is released in strict reverse order before `GdiplusShutdown`.
    unsafe {
        if GdiplusStartup(&mut token, &input, null_mut()) != GDIP_OK {
            return None;
        }
        let ok = (|| -> Option<()> {
            let mut source = null_mut();
            if GdipLoadImageFromFile(wide_path.as_ptr(), &mut source) != GDIP_OK || source.is_null()
            {
                return None;
            }
            let mut src_w = 0u32;
            let mut src_h = 0u32;
            let dims_ok = GdipGetImageWidth(source, &mut src_w) == GDIP_OK
                && GdipGetImageHeight(source, &mut src_h) == GDIP_OK
                && src_w > 0
                && src_h > 0;
            if !dims_ok {
                GdipDisposeImage(source);
                return None;
            }

            let mut dest = null_mut();
            let stride = PREVIEW_WIDTH * 4;
            if GdipCreateBitmapFromScan0(
                PREVIEW_WIDTH,
                PREVIEW_HEIGHT,
                stride,
                PIXEL_FORMAT_32BPP_ARGB,
                out[8..].as_mut_ptr(),
                &mut dest,
            ) != GDIP_OK
                || dest.is_null()
            {
                GdipDisposeImage(source);
                return None;
            }

            let mut graphics = null_mut();
            let drawn = if GdipGetImageGraphicsContext(dest.cast(), &mut graphics) == GDIP_OK
                && !graphics.is_null()
            {
                GdipSetInterpolationMode(graphics, InterpolationModeHighQualityBicubic);
                let (crop_x, crop_y, crop_w, crop_h) =
                    cover_crop(src_w as i32, src_h as i32, PREVIEW_WIDTH, PREVIEW_HEIGHT);
                let status = GdipDrawImageRectRectI(
                    graphics,
                    source,
                    0,
                    0,
                    PREVIEW_WIDTH,
                    PREVIEW_HEIGHT,
                    crop_x,
                    crop_y,
                    crop_w,
                    crop_h,
                    UnitPixel,
                    null(),
                    0,
                    null_mut(),
                );
                GdipDeleteGraphics(graphics);
                status == GDIP_OK
            } else {
                false
            };

            GdipDisposeImage(dest.cast());
            GdipDisposeImage(source);
            drawn.then_some(())
        })();
        GdiplusShutdown(token);
        ok?;
    }

    // Ensure premultiplied opaque pixels so alpha blending never looks washed out.
    for px in out[8..].chunks_exact_mut(4) {
        px[3] = 255;
    }
    Some(out)
}

fn cover_crop(src_w: i32, src_h: i32, dst_w: i32, dst_h: i32) -> (i32, i32, i32, i32) {
    let lhs = i64::from(src_w) * i64::from(dst_h);
    let rhs = i64::from(dst_w) * i64::from(src_h);
    if lhs > rhs {
        let crop_w = ((i64::from(src_h) * i64::from(dst_w)) / i64::from(dst_h))
            .clamp(1, i64::from(src_w)) as i32;
        ((src_w - crop_w) / 2, 0, crop_w, src_h)
    } else {
        let crop_h = ((i64::from(src_w) * i64::from(dst_h)) / i64::from(dst_w))
            .clamp(1, i64::from(src_h)) as i32;
        (0, (src_h - crop_h) / 2, src_w, crop_h)
    }
}
