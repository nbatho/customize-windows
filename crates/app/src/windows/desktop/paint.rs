use std::cell::{Cell, RefCell};
use std::fs;
use std::mem::size_of;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr::{copy_nonoverlapping, null, null_mut};
use std::time::SystemTime;

use customize_windows_core::clock::{ClockConfig, Corner as ClockCorner, FontScale as ClockScale};
use customize_windows_core::cursors::Role as CursorRole;
use customize_windows_core::explorer_settings::Setting as ExplorerSetting;
use customize_windows_core::start_settings::{Setting as StartSetting, Value as StartValue};
use customize_windows_core::taskbar_settings::{Setting, Value, conflicts};
use customize_windows_core::theme::Setting as ThemeSetting;
use customize_windows_core::wallpaper::{Source, SourceChoice};
use windows_sys::Win32::Foundation::{COLORREF, HANDLE, HWND, RECT, SYSTEMTIME};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipCreateBitmapFromScan0, GdipDeleteGraphics, GdipDisposeImage, GdipDrawImageRectRectI,
    GdipGetImageGraphicsContext, GdipGetImageHeight, GdipGetImageWidth, GdipLoadImageFromFile,
    GdipSetInterpolationMode, GdiplusShutdown, GdiplusStartup, GdiplusStartupInput,
    InterpolationModeHighQualityBicubic, Ok as GDIP_OK, UnitPixel,
};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Threading::GetCurrentProcess;
use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows_sys::w;

use super::frame::Viewport;
use super::search;
use super::taskbar::{has_dropdown, label, select_label, value_label};
use super::{
    Button, CAPTION_HEIGHT, Desktop, FOOTER_HEIGHT, NAV_GROUPS, Page, RestoreFilter, SLIDER_WIDTH,
    SLIDER_Y,
};

// Windows 11 dark palette. Values are the WinUI 3 / Fluent system colours the
// shell itself draws with, named after their token so they can be checked
// against the Windows design docs. The module keeps its name because
// desktop_mode::palette imports these constants.
// RGB hex values are converted to Win32 COLORREF (0x00BBGGRR) only at the GDI boundary.
pub(super) mod m3 {
    /// SolidBackgroundFillColorSecondary: title bar.
    pub const LOWEST: u32 = 0x1d1d1d;
    /// SolidBackgroundFillColorBase: window.
    pub const SURFACE: u32 = 0x202020;
    /// SolidBackgroundFillColorTertiary: navigation rail and footer.
    pub const LOW: u32 = 0x272727;
    /// CardBackgroundFillColorDefault.
    pub const CONTAINER: u32 = 0x2b2b2b;
    /// ControlFillColorSecondary: hover.
    pub const HIGH: u32 = 0x323232;
    /// ControlFillColorTertiary: pressed.
    pub const HIGHEST: u32 = 0x3b3b3b;
    /// TextFillColorTertiary.
    pub const OUTLINE: u32 = 0x8a8a8a;
    /// ControlStrokeColorDefault.
    pub const OUTLINE_VARIANT: u32 = 0x353535;
    /// TextFillColorPrimary.
    pub const INK: u32 = 0xffffff;
    /// TextFillColorSecondary.
    pub const QUIET: u32 = 0xc5c5c5;
    /// SystemAccentColorLight2: AccentFillColorDefault in dark.
    pub const PRIMARY: u32 = 0x4cc2ff;
    /// TextOnAccentFillColorPrimary in dark.
    pub const ON_PRIMARY: u32 = 0x000000;
    /// SystemAccentColorDark3.
    pub const PRIMARY_CONTAINER: u32 = 0x004275;
    /// SystemAccentColorLight3.
    pub const ON_PRIMARY_CONTAINER: u32 = 0x99ebff;
    /// ControlFillColorDefault raised one step for secondary buttons.
    pub const TONAL: u32 = 0x373737;
    pub const ON_TONAL: u32 = 0xffffff;
    /// SystemFillColorCautionBackground.
    pub const TERTIARY_CONTAINER: u32 = 0x433519;
    /// SystemFillColorCaution.
    pub const ON_TERTIARY_CONTAINER: u32 = 0xfce100;
    pub const AMBER: u32 = 0xfce100;
    /// SystemFillColorSuccess.
    pub const GREEN: u32 = 0x6ccb5f;
    /// SystemFillColorCritical.
    pub const DANGER: u32 = 0xff99a4;
}

// Companion Windows 11 light palette, same tokens.
mod light {
    pub const LOWEST: u32 = 0xf6f6f6;
    pub const SURFACE: u32 = 0xf3f3f3;
    pub const LOW: u32 = 0xeeeeee;
    pub const CONTAINER: u32 = 0xfbfbfb;
    pub const HIGH: u32 = 0xeaeaea;
    pub const HIGHEST: u32 = 0xe0e0e0;
    pub const OUTLINE: u32 = 0x767676;
    pub const OUTLINE_VARIANT: u32 = 0xe5e5e5;
    pub const INK: u32 = 0x1b1b1b;
    pub const QUIET: u32 = 0x5d5d5d;
    /// SystemAccentColorDark1: AccentTextFillColorPrimary in light.
    pub const PRIMARY: u32 = 0x0067c0;
    pub const ON_PRIMARY: u32 = 0xffffff;
    pub const PRIMARY_CONTAINER: u32 = 0xcce4f7;
    pub const ON_PRIMARY_CONTAINER: u32 = 0x003e5c;
    pub const TONAL: u32 = 0xe6e6e6;
    pub const ON_TONAL: u32 = 0x1b1b1b;
    pub const TERTIARY_CONTAINER: u32 = 0xfff4ce;
    pub const ON_TERTIARY_CONTAINER: u32 = 0x9d5d00;
    pub const AMBER: u32 = 0x9d5d00;
    pub const GREEN: u32 = 0x0f7b0f;
    pub const DANGER: u32 = 0xc42b1c;
}

#[derive(Clone, Copy)]
pub(super) struct Palette {
    pub lowest: u32,
    pub surface: u32,
    pub low: u32,
    pub container: u32,
    pub high: u32,
    pub highest: u32,
    pub outline: u32,
    pub outline_variant: u32,
    pub ink: u32,
    pub quiet: u32,
    pub primary: u32,
    pub on_primary: u32,
    pub primary_container: u32,
    pub on_primary_container: u32,
    pub tonal: u32,
    pub on_tonal: u32,
    pub tertiary_container: u32,
    pub on_tertiary_container: u32,
    pub amber: u32,
    pub green: u32,
    pub danger: u32,
}

/// Byte offsets inside the shell's `AccentPalette`: the ramp runs Light3,
/// Light2, Light1, base, Dark1, Dark2, Dark3, reserved, and each entry holds
/// R, G, B, A. WinUI tints a dark window with Light2 and a light one with
/// Dark1, so the window follows the accent the same way the shell does.
const RAMP_LIGHT3: usize = 0;
const RAMP_LIGHT2: usize = 4;
const RAMP_DARK1: usize = 16;
const RAMP_DARK3: usize = 24;

thread_local! {
    /// Outer `None` means the ramp has not been read yet; inner `None` means
    /// Windows has no value, which leaves the built-in accent in place.
    static ACCENT_RAMP: Cell<Option<Option<[u8; 32]>>> = const { Cell::new(None) };
}

/// Drops the cached ramp so the next paint reads it again. Called when Windows
/// reports a colour or theme change.
pub(super) fn forget_accent() {
    ACCENT_RAMP.with(|slot| slot.set(None));
}

fn accent_ramp() -> Option<[u8; 32]> {
    ACCENT_RAMP.with(|slot| match slot.get() {
        Some(cached) => cached,
        None => {
            let ramp = super::super::theme::accent_ramp();
            slot.set(Some(ramp));
            ramp
        }
    })
}

fn ramp_entry(ramp: &[u8; 32], offset: usize) -> u32 {
    u32::from(ramp[offset]) << 16 | u32::from(ramp[offset + 1]) << 8 | u32::from(ramp[offset + 2])
}

/// Replaces the built-in accent with the user's, keeping the on-accent inks:
/// WinUI pairs a dark window's lighter accent with black text and a light
/// window's darker accent with white.
fn with_accent(base: Palette, dark: bool, ramp: Option<[u8; 32]>) -> Palette {
    let Some(ramp) = ramp else {
        return base;
    };
    let (primary, container, on_container) = if dark {
        (RAMP_LIGHT2, RAMP_DARK3, RAMP_LIGHT3)
    } else {
        (RAMP_DARK1, RAMP_LIGHT3, RAMP_DARK3)
    };
    Palette {
        primary: ramp_entry(&ramp, primary),
        primary_container: ramp_entry(&ramp, container),
        on_primary_container: ramp_entry(&ramp, on_container),
        ..base
    }
}

impl Palette {
    pub(super) fn for_mode(dark: bool) -> Self {
        with_accent(Self::defaults(dark), dark, accent_ramp())
    }

    const fn defaults(dark: bool) -> Self {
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
                tertiary_container: m3::TERTIARY_CONTAINER,
                on_tertiary_container: m3::ON_TERTIARY_CONTAINER,
                amber: m3::AMBER,
                green: m3::GREEN,
                danger: m3::DANGER,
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
                tertiary_container: light::TERTIARY_CONTAINER,
                on_tertiary_container: light::ON_TERTIARY_CONTAINER,
                amber: light::AMBER,
                green: light::GREEN,
                danger: light::DANGER,
            }
        }
    }
}

macro_rules! m3_icon {
    ($name:literal) => {
        include_bytes!(concat!("../../../assets/desktop/m3/", $name, ".bgra"))
    };
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Icon {
    LogoMark,
    Bolt,
    CapClose,
    CapMax,
    CapMin,
    ChevronDown,
    ChevronRight,
    Clock,
    Cursor,
    EyeOff,
    Folder,
    Home,
    Icons,
    Info,
    Keyboard,
    Live,
    Menu,
    Monitor,
    Moon,
    Opacity,
    Palette,
    Restore,
    Search,
    Settings,
    Shield,
    Sparkles,
    Start,
    Sun,
    Taskbar,
    Theme,
    ThemePack,
    Wallpaper,
    Widgets,
}

impl Icon {
    fn bytes(self) -> &'static [u8] {
        match self {
            Self::LogoMark => m3_icon!("logo_mark"),
            Self::Bolt => m3_icon!("bolt"),
            Self::CapClose => m3_icon!("cap_close"),
            Self::CapMax => m3_icon!("cap_max"),
            Self::CapMin => m3_icon!("cap_min"),
            Self::ChevronDown => m3_icon!("chevron_down"),
            Self::ChevronRight => m3_icon!("chevron_right"),
            Self::Clock => m3_icon!("clock"),
            Self::Cursor => m3_icon!("cursor"),
            Self::EyeOff => m3_icon!("eyeoff"),
            Self::Folder => m3_icon!("folder"),
            Self::Home => m3_icon!("home"),
            Self::Icons => m3_icon!("icons"),
            Self::Info => m3_icon!("info"),
            Self::Keyboard => m3_icon!("keyboard"),
            Self::Live => m3_icon!("live"),
            Self::Menu => m3_icon!("menu"),
            Self::Monitor => m3_icon!("monitor"),
            Self::Moon => m3_icon!("moon"),
            Self::Opacity => m3_icon!("opacity"),
            Self::Palette => m3_icon!("palette"),
            Self::Restore => m3_icon!("restore"),
            Self::Search => m3_icon!("search"),
            Self::Settings => m3_icon!("settings"),
            Self::Shield => m3_icon!("shield"),
            Self::Sparkles => m3_icon!("sparkles"),
            Self::Start => m3_icon!("start"),
            Self::Sun => m3_icon!("sun"),
            Self::Taskbar => m3_icon!("taskbar"),
            Self::Theme => m3_icon!("theme"),
            Self::ThemePack => m3_icon!("themepack"),
            Self::Wallpaper => m3_icon!("wallpaper"),
            Self::Widgets => m3_icon!("widgets"),
        }
    }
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
    Footer,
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
    WindowBorder,
}

#[derive(Clone, Copy)]
pub(super) enum StartLayoutCard {
    MorePins,
    Default,
    MoreRecommendations,
}

#[derive(Clone, Copy)]
pub(super) enum Style {
    Caption(CaptionKind),
    Brand,
    SearchTrigger,
    Nav(Page),
    Setting {
        setting: Setting,
        icon: Icon,
        subtitle: &'static str,
        outer: Surface,
    },
    SwitchRow {
        icon: Icon,
        on: bool,
        note: SwitchNote,
        outer: Surface,
        highlight_when_on: bool,
    },
    WallpaperPosition,
    WallpaperMonitor,
    SelectPill {
        outer: Surface,
    },
    Segment {
        active: bool,
    },
    Tab {
        active: bool,
    },
    PresetCard {
        kind: StartLayoutCard,
        active: bool,
    },
    ShortcutCard {
        icon: Icon,
        subtitle: &'static str,
    },
    ColorSwatch {
        rgb: u32,
        selected: bool,
    },
    CursorCard {
        role: CursorRole,
        custom: bool,
        selected: bool,
    },
    IconTile {
        icon: Icon,
        tint_bg: u32,
        selected: bool,
    },
    FilterPill {
        active: bool,
    },
    ExpanderHeader {
        expanded: bool,
        supported: bool,
    },
    ListExpander {
        expanded: bool,
    },
    SearchResult {
        entry_index: usize,
        selected: bool,
    },
    Filled(Surface),
    Tonal(Surface),
    Outlined(Surface),
    Text(Surface),
}

/// Windows 11 corner radii. Fluent rounds controls at 4 DIP and cards,
/// flyouts and dialogs at 8 DIP.
const CONTROL_RADIUS: i32 = 4;
const OVERLAY_RADIUS: i32 = 8;

/// Snaps a requested radius onto that scale so every rounded shape in the
/// window matches the shell. A radius that already rounds the full height
/// stays a pill, the way Fluent draws switch rails, badges and filter chips.
const fn fluent_radius(radius: i32, height: i32) -> i32 {
    if radius <= 0 || radius * 2 + 2 >= height {
        radius
    } else if radius >= OVERLAY_RADIUS {
        OVERLAY_RADIUS
    } else {
        CONTROL_RADIUS
    }
}

pub(super) fn color(value: u32) -> COLORREF {
    ((value & 255) << 16) | (value & 0xff00) | ((value >> 16) & 255)
}

/// Area-average a premultiplied BGRA image into a smaller one. Each destination
/// pixel takes the mean of the source box it covers, so shrinking a 36 px icon
/// keeps every row's contribution instead of dropping most of them.
fn box_downscale(pixels: &[u8], src_w: i32, src_h: i32, dst_w: i32, dst_h: i32) -> Vec<u8> {
    let (src_w, src_h) = (src_w as usize, src_h as usize);
    let (dst_w, dst_h) = (dst_w as usize, dst_h as usize);
    let mut out = vec![0u8; dst_w * dst_h * 4];
    for y in 0..dst_h {
        let y0 = y * src_h / dst_h;
        let y1 = ((y + 1) * src_h).div_ceil(dst_h).max(y0 + 1).min(src_h);
        for x in 0..dst_w {
            let x0 = x * src_w / dst_w;
            let x1 = ((x + 1) * src_w).div_ceil(dst_w).max(x0 + 1).min(src_w);
            let mut sum = [0u32; 4];
            for sy in y0..y1 {
                for sx in x0..x1 {
                    let px = &pixels[(sy * src_w + sx) * 4..][..4];
                    for (slot, channel) in sum.iter_mut().zip(px) {
                        *slot += u32::from(*channel);
                    }
                }
            }
            let count = ((y1 - y0) * (x1 - x0)) as u32;
            let dst = &mut out[(y * dst_w + x) * 4..][..4];
            for (slot, total) in dst.iter_mut().zip(sum) {
                *slot = ((total + count / 2) / count) as u8;
            }
        }
    }
    out
}

fn blend(base: u32, target: u32, amount: u32) -> u32 {
    [0, 8, 16].into_iter().fold(0, |rgb, shift| {
        let from = (base >> shift) & 255;
        let to = (target >> shift) & 255;
        rgb | (((from * (1000 - amount) + to * amount + 500) / 1000) << shift)
    })
}

const SWITCH_WIDTH: i32 = 42;
const SWITCH_HEIGHT: i32 = 22;
const SWITCH_MARGIN: i32 = 14;
const SWITCH_ROW_TRAILING: i32 = SWITCH_WIDTH + SWITCH_MARGIN + 8;

fn switch_pixels(width: i32, height: i32, on: bool, colors: [u32; 4]) -> Vec<u32> {
    let [background, track, outline, knob] = colors;
    let radius = f64::from(height) / 2.0;
    let right_center = f64::from(width) - radius;
    let knob_center = if on { right_center } else { radius };
    let knob_radius = radius * 7.0 / 11.0;
    let stroke = radius / 11.0;
    // Blend a one-pixel transition at each edge in physical pixel coordinates.
    let coverage = |inside: f64| ((inside + 0.5).clamp(0.0, 1.0) * 1000.0).round() as u32;
    let mut pixels = Vec::with_capacity(width as usize * height as usize);
    for y in 0..height {
        let dy = f64::from(y) + 0.5 - radius;
        for x in 0..width {
            let x = f64::from(x) + 0.5;
            let dx = x - x.clamp(radius, right_center);
            let inside_track = radius - (dx * dx + dy * dy).sqrt();
            let knob_dx = x - knob_center;
            let inside_knob = knob_radius - (knob_dx * knob_dx + dy * dy).sqrt();
            let rail = blend(outline, track, coverage(inside_track - stroke));
            let rail = blend(background, rail, coverage(inside_track));
            pixels.push(blend(rail, knob, coverage(inside_knob)));
        }
    }
    pixels
}

pub(super) fn total_restore_count(desktop: &Desktop) -> usize {
    let taskbar = Setting::ALL
        .into_iter()
        .filter(|&setting| desktop.taskbar.saved(setting).is_some())
        .count()
        + usize::from(desktop.fast.can_restore())
        + usize::from(desktop.switch_event.is_some());
    let explorer = desktop.explorer.saved_count();
    let start = desktop.start.saved_count();
    let wallpaper = usize::from(desktop.wallpaper.restore_available());
    let theme =
        desktop.theme.restorable_settings().len() + usize::from(desktop.theme_pack.active());
    let icons = desktop.icons.rows.len() + desktop.icons.system_saved_count();
    let cursors = usize::from(desktop.cursors.view.as_ref().is_some_and(|v| v.restore));
    taskbar + explorer + start + wallpaper + theme + icons + cursors
}

pub(super) fn taskbar_restore_count(desktop: &Desktop) -> usize {
    Setting::ALL
        .into_iter()
        .filter(|&setting| desktop.taskbar.saved(setting).is_some())
        .count()
        + usize::from(desktop.fast.can_restore())
        + usize::from(desktop.switch_event.is_some())
}

#[repr(C)]
struct ProcessMemoryCountersEx {
    cb: u32,
    page_fault_count: u32,
    peak_working_set_size: usize,
    working_set_size: usize,
    quota_peak_paged_pool_usage: usize,
    quota_paged_pool_usage: usize,
    quota_peak_non_paged_pool_usage: usize,
    quota_non_paged_pool_usage: usize,
    pagefile_usage: usize,
    peak_pagefile_usage: usize,
    private_usage: usize,
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn K32GetProcessMemoryInfo(
        process: HANDLE,
        ppsmem_counters: *mut ProcessMemoryCountersEx,
        cb: u32,
    ) -> i32;
}

pub(super) fn process_memory_mib() -> f64 {
    let mut counters = ProcessMemoryCountersEx {
        cb: size_of::<ProcessMemoryCountersEx>() as u32,
        page_fault_count: 0,
        peak_working_set_size: 0,
        working_set_size: 0,
        quota_peak_paged_pool_usage: 0,
        quota_paged_pool_usage: 0,
        quota_peak_non_paged_pool_usage: 0,
        quota_non_paged_pool_usage: 0,
        pagefile_usage: 0,
        peak_pagefile_usage: 0,
        private_usage: 0,
    };
    // SAFETY: GetCurrentProcess returns the pseudo-handle for this process;
    // `counters` is stack-owned and initialized with its exact byte size.
    let ok = unsafe {
        K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            &mut counters,
            size_of::<ProcessMemoryCountersEx>() as u32,
        )
    };
    if ok != 0 {
        let bytes = counters.private_usage.min(counters.working_set_size).max(1);
        bytes as f64 / (1024.0 * 1024.0)
    } else {
        0.0
    }
}

fn local_clock_strings() -> (String, String, String) {
    let mut st = SYSTEMTIME::default();
    // SAFETY: GetLocalTime writes into the stack-allocated SYSTEMTIME struct.
    unsafe { GetLocalTime(&mut st) };
    let hhmm = format!("{:02}:{:02}", st.wHour, st.wMinute);
    let weekday_short = match st.wDayOfWeek {
        0 => "CN",
        1 => "T2",
        2 => "T3",
        3 => "T4",
        4 => "T5",
        5 => "T6",
        _ => "T7",
    };
    let weekday_full = match st.wDayOfWeek {
        0 => "Chủ Nhật",
        1 => "Thứ Hai",
        2 => "Thứ Ba",
        3 => "Thứ Tư",
        4 => "Thứ Năm",
        5 => "Thứ Sáu",
        _ => "Thứ Bảy",
    };
    let short_date = format!("{hhmm} · {weekday_short} {:02}/{:02}", st.wDay, st.wMonth);
    let long_date = format!("{weekday_full}, {} Tháng {}", st.wDay, st.wMonth);
    (hhmm, short_date, long_date)
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct SidebarPalette {
    pub rail: COLORREF,
    pub divider: COLORREF,
    pub toggle: COLORREF,
    pub selection: COLORREF,
    pub text: COLORREF,
    pub selected_text: COLORREF,
    pub indicator: COLORREF,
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
    palette: Palette,
}

impl Canvas {
    pub(super) fn new(dc: HDC, scale: f64, dark: bool) -> Self {
        Self {
            dc,
            scale,
            palette: Palette::for_mode(dark),
        }
    }

    fn bg_rgb(&self, surface: Surface) -> u32 {
        match surface {
            Surface::Canvas => self.palette.surface,
            Surface::Footer => self.palette.low,
            Surface::Card => self.palette.container,
        }
    }

    fn state_tint(&self, base: u32, ink: u32, hovered: bool, pressed: bool) -> u32 {
        if pressed {
            blend(base, ink, 140)
        } else if hovered {
            blend(base, ink, 80)
        } else {
            base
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
        let radius = fluent_radius(radius, rect.3);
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
            if diameter == 0 {
                Rectangle(self.dc, rect.left, rect.top, rect.right, rect.bottom);
            } else {
                RoundRect(
                    self.dc,
                    rect.left,
                    rect.top,
                    rect.right,
                    rect.bottom,
                    diameter,
                    diameter,
                );
            }
            SelectObject(self.dc, old_pen);
            SelectObject(self.dc, old_brush);
            DeleteObject(pen);
            DeleteObject(brush);
        }
    }

    fn thick_card_rgb(&self, rect: Rect, fill: u32, border: u32, border_width: i32, radius: i32) {
        let radius = fluent_radius(radius, rect.3);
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
                // Wrapping callers pass DT_WORDBREAK; they need the text at the
                // top of the box and no ellipsis, which DrawTextW applies to
                // single-line text only.
                if alignment & DT_WORDBREAK == 0 {
                    DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | alignment
                } else {
                    DT_TOP | DT_NOPREFIX | alignment
                },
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

    /// Left-aligned text that breaks onto further lines instead of being cut
    /// with an ellipsis. For operation results, which are multi-line.
    fn wrap_label(&self, rect: Rect, value: &str, size: i32, weight: i32, rgb: u32) {
        self.text_rgb(rect, value, size, weight, rgb, DT_LEFT | DT_WORDBREAK);
    }

    fn icon(&self, rect: Rect, icon: Icon, rgb: u32) {
        self.bitmap(rect, icon.bytes(), 255, Some(color(rgb)));
    }

    fn icon_color(&self, rect: Rect, icon: Icon, tint: COLORREF) {
        self.bitmap(rect, icon.bytes(), 255, Some(tint));
    }

    pub(super) fn bitmap(&self, rect: Rect, image: &[u8], opacity: u8, tint: Option<COLORREF>) {
        let src_w = i32::from_le_bytes(image[0..4].try_into().unwrap());
        let src_h = i32::from_le_bytes(image[4..8].try_into().unwrap());
        let source_pixels = &image[8..];
        assert_eq!(source_pixels.len(), src_w as usize * src_h as usize * 4);
        let rect = rect.scaled(self.scale);
        // GdiAlphaBlend picks nearest neighbour, so a 36 px asset drawn into a
        // 16 px slot loses whole rows. Average the box first, then blit 1:1.
        let dst_w = (rect.right - rect.left).clamp(1, src_w);
        let dst_h = (rect.bottom - rect.top).clamp(1, src_h);
        let shrunk = ((dst_w, dst_h) != (src_w, src_h))
            .then(|| box_downscale(source_pixels, src_w, src_h, dst_w, dst_h));
        let (width, height, pixels) = match &shrunk {
            Some(buffer) => (dst_w, dst_h, buffer.as_slice()),
            None => (src_w, src_h, source_pixels),
        };
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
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
        let radius = fluent_radius(radius, rect.3);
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

    fn low_card(&self, rect: Rect, radius: i32) {
        self.card_rgb(rect, self.palette.low, self.palette.outline_variant, radius);
    }

    fn info_banner(&self, rect: Rect, icon: Icon, text: &str, warning: bool) {
        let p = self.palette;
        let (fill, ink) = if warning {
            (p.tertiary_container, p.on_tertiary_container)
        } else {
            (p.tonal, p.on_tonal)
        };
        self.card_rgb(rect, fill, fill, 10);
        self.icon(
            Rect(rect.0 + 14, rect.1 + (rect.3 - 16) / 2, 16, 16),
            icon,
            ink,
        );
        self.label(
            Rect(rect.0 + 38, rect.1, rect.2 - 50, rect.3),
            text,
            11,
            500,
            ink,
        );
    }

    fn icon_badge(&self, rect: Rect, icon: Icon, active: bool, enabled: bool) {
        let p = self.palette;
        let (fill, ink) = if !enabled {
            (
                blend(p.container, p.high, 500),
                blend(p.container, p.quiet, 500),
            )
        } else if active {
            (p.primary_container, p.on_primary_container)
        } else {
            (p.high, p.primary)
        };
        self.card_rgb(rect, fill, fill, 9);
        let pad = (rect.2 - 17) / 2;
        self.icon(Rect(rect.0 + pad, rect.1 + pad, 17, 17), icon, ink);
    }

    fn segmented_track(&self, rect: Rect) {
        self.card_rgb(rect, self.palette.high, self.palette.outline_variant, 0);
    }

    fn pill_badge(&self, rect: Rect, text: &str, fill: u32, ink: u32) {
        self.card_rgb(rect, fill, fill, rect.3 / 2);
        self.text_rgb(rect, text, 11, 600, ink, DT_CENTER);
    }

    fn draw_switch(&self, row: Rect, background: u32, on: bool, enabled: bool) {
        let p = self.palette;
        let (track, outline, knob) = if on {
            (p.primary, p.primary, p.on_primary)
        } else {
            (p.high, p.outline, p.quiet)
        };
        let mute = |rgb| {
            if enabled {
                rgb
            } else {
                blend(background, rgb, 550)
            }
        };
        let rect = Rect(
            row.0 + row.2 - SWITCH_MARGIN - SWITCH_WIDTH,
            row.1 + (row.3 - SWITCH_HEIGHT) / 2,
            SWITCH_WIDTH,
            SWITCH_HEIGHT,
        )
        .scaled(self.scale);
        let width = rect.right - rect.left;
        let height = rect.bottom - rect.top;
        if height <= 0 || width < height {
            return;
        }
        let pixels = switch_pixels(
            width,
            height,
            on,
            [background, mute(track), mute(outline), mute(knob)],
        );
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..BITMAPINFOHEADER::default()
            },
            ..BITMAPINFO::default()
        };
        // SAFETY: The paint DC is live and the top-down DIB has width * height
        // initialized pixels, each laid out as BGRX on Windows x64.
        unsafe {
            SetDIBitsToDevice(
                self.dc,
                rect.left,
                rect.top,
                width as u32,
                height as u32,
                0,
                0,
                0,
                height as u32,
                pixels.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
            );
        }
    }

    fn m3_select(&self, rect: Rect, value: &str, enabled: bool, hovered: bool) {
        let p = self.palette;
        let base_fill = if enabled {
            p.high
        } else {
            blend(p.low, p.high, 550)
        };
        let fill = if enabled && hovered {
            blend(base_fill, p.ink, 80)
        } else {
            base_fill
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
        self.card_rgb(rect, fill, p.outline_variant, 0);
        self.label(
            Rect(rect.0 + 12, rect.1, rect.2 - 34, rect.3),
            value,
            12,
            400,
            ink,
        );
        self.icon(
            Rect(rect.0 + rect.2 - 22, rect.1 + (rect.3 - 14) / 2, 14, 14),
            Icon::ChevronDown,
            chevron,
        );
    }

    pub(super) fn dropdown_item(
        &self,
        area: RECT,
        label: &str,
        checked: bool,
        selected: bool,
        p: SidebarPalette,
    ) {
        let (fill, ink) = if selected {
            (p.selection, p.selected_text)
        } else {
            (p.rail, p.text)
        };
        self.fill_pixels(&area, fill);
        let dip = |px| (f64::from(px) / self.scale).round() as i32;
        let x = dip(area.left);
        let y = dip(area.top);
        let width = dip(area.right - area.left);
        let height = dip(area.bottom - area.top);
        if checked {
            self.text_color(
                Rect(x + 10, y, 20, height),
                "✓",
                (13, 600, w!("Segoe UI")),
                ink,
                DT_LEFT,
            );
        }
        self.text_color(
            Rect(x + 32, y, width - 42, height),
            label,
            (13, 400, w!("Segoe UI")),
            ink,
            DT_LEFT,
        );
    }

    fn draw_row_with_icon(
        &self,
        rect: Rect,
        icon: Icon,
        title: &str,
        subtitle: Option<&str>,
        right_reserved: i32,
        (enabled, active_badge): (bool, bool),
    ) {
        let p = self.palette;
        let badge_size = if rect.3 >= 56 { 34 } else { 32 };
        let badge_y = rect.1 + (rect.3 - badge_size) / 2;
        self.icon_badge(
            Rect(rect.0 + 14, badge_y, badge_size, badge_size),
            icon,
            active_badge,
            enabled,
        );

        let text_x = rect.0 + 14 + badge_size + 12;
        let text_w = (rect.2 - (14 + badge_size + 12) - right_reserved).max(40);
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
        match subtitle.filter(|s| !s.is_empty()) {
            Some(sub) => {
                let top = rect.1 + (rect.3 - 34) / 2;
                self.label(Rect(text_x, top, text_w, 18), title, 13, 600, title_rgb);
                self.label(Rect(text_x, top + 19, text_w, 15), sub, 11, 400, sub_rgb);
            }
            None => {
                self.label(
                    Rect(text_x, rect.1, text_w, rect.3),
                    title,
                    13,
                    600,
                    title_rgb,
                );
            }
        }
    }

    fn draw_wallpaper_thumbnail(&self, rect: Rect, desktop: &Desktop, radius: i32) {
        let p = self.palette;
        let path = active_wallpaper_path(desktop);
        if let Some(bytes) = path.and_then(cached_wallpaper_preview) {
            self.rounded_bitmap(rect, &bytes, radius);
        } else {
            // Crisp dark Material 3 twilight desktop backdrop when wallpaper isn't cached yet.
            self.card_rgb(rect, 0x261c42, 0x261c42, radius);
            self.card_rgb(
                Rect(rect.0 + 16, rect.1 + 12, rect.2 - 32, (rect.3 / 2).max(16)),
                0x3b2868,
                0x3b2868,
                radius,
            );
            self.card_rgb(
                Rect(
                    rect.0 + rect.2 / 4,
                    rect.1 + rect.3 / 3,
                    rect.2 / 2,
                    rect.3 / 2,
                ),
                0x4a337d,
                0x4a337d,
                radius,
            );
        }
        let _ = p;
    }

    pub(super) fn button(
        &self,
        desktop: &Desktop,
        button: &Button,
        focused: bool,
        pressed: bool,
        hovered: bool,
    ) {
        let Rect(_, _, width, height) = button.rect;
        let bounds = Rect(0, 0, width, height);
        let p = self.palette;
        match button.style {
            Style::Caption(kind) => {
                let bg = match kind {
                    CaptionKind::Step(_) => p.container,
                    _ => p.lowest,
                };
                self.fill_rgb(bounds, bg);
                match kind {
                    CaptionKind::Minimize | CaptionKind::Maximize | CaptionKind::Close => {
                        let is_close = matches!(kind, CaptionKind::Close);
                        if pressed || hovered {
                            let fill = if is_close {
                                if pressed {
                                    blend(p.danger, 0x000000, 150)
                                } else {
                                    p.danger
                                }
                            } else {
                                self.state_tint(bg, p.ink, hovered, pressed)
                            };
                            self.card_rgb(bounds, fill, fill, 6);
                        }
                        let ink = if !button.enabled {
                            p.outline
                        } else if is_close && (hovered || pressed) {
                            0xffffff
                        } else if hovered {
                            p.ink
                        } else {
                            p.quiet
                        };
                        let icon = match kind {
                            CaptionKind::Minimize => Icon::CapMin,
                            CaptionKind::Maximize => Icon::CapMax,
                            CaptionKind::Close => Icon::CapClose,
                            CaptionKind::Step(_) => unreachable!(),
                        };
                        self.icon(Rect((width - 14) / 2, (height - 14) / 2, 14, 14), icon, ink);
                    }
                    CaptionKind::Step(symbol) => {
                        let fill = self.state_tint(p.high, p.ink, hovered, pressed);
                        self.card_rgb(bounds, fill, p.outline_variant, CONTROL_RADIUS);
                        self.text_rgb(bounds, symbol, 14, 600, p.ink, DT_CENTER);
                    }
                }
            }
            Style::Brand => {
                let palette = desktop.sidebar_palette;
                self.fill_color(bounds, palette.rail);
                if desktop.collapsed {
                    let fill = if pressed {
                        blend(p.primary, p.on_primary, 150)
                    } else if hovered {
                        blend(p.primary, p.ink, 100)
                    } else {
                        p.primary
                    };
                    self.card_rgb(Rect(2, 2, width - 4, height - 4), fill, fill, 8);
                    self.icon(
                        Rect(6, 6, width - 12, height - 12),
                        Icon::LogoMark,
                        p.on_primary,
                    );
                } else {
                    if hovered || pressed {
                        let hover_bg = self.state_tint(p.low, p.ink, hovered, pressed);
                        self.card_rgb(bounds, hover_bg, hover_bg, 10);
                    }
                    self.card_rgb(Rect(4, 6, 26, 26), p.primary, p.primary, 7);
                    self.icon(Rect(7, 9, 20, 20), Icon::LogoMark, p.on_primary);
                    self.label(
                        Rect(38, 3, width - 70, 17),
                        "CustomizeWindows",
                        13,
                        600,
                        p.ink,
                    );
                    let subtitle = desktop.build.map_or_else(
                        || "Win11 · Material 3".into(),
                        |b| {
                            if b.build >= 26300 {
                                "Win11 26H2 · Material 3".into()
                            } else if b.build >= 26200 {
                                "Win11 25H2 · Material 3".into()
                            } else {
                                format!("Win11 {} · Material 3", b.build)
                            }
                        },
                    );
                    self.label(Rect(38, 20, width - 70, 14), &subtitle, 10, 400, p.quiet);
                    if hovered {
                        self.card_rgb(Rect(width - 28, 5, 26, 26), p.high, p.high, 7);
                    }
                    self.icon(
                        Rect(width - 23, 10, 16, 16),
                        Icon::Menu,
                        if hovered { p.ink } else { p.quiet },
                    );
                }
            }
            Style::SearchTrigger => {
                let palette = desktop.sidebar_palette;
                self.fill_color(bounds, palette.rail);
                let active = desktop.page == Page::Search;
                if desktop.collapsed {
                    let (fill, border, ink) = if active {
                        (p.primary_container, p.primary, p.on_primary_container)
                    } else if hovered || pressed {
                        (
                            self.state_tint(p.high, p.ink, hovered, pressed),
                            p.outline_variant,
                            p.ink,
                        )
                    } else {
                        (p.high, p.outline_variant, p.quiet)
                    };
                    self.card_rgb(bounds, fill, border, 10);
                    self.icon(
                        Rect((width - 17) / 2, (height - 17) / 2, 17, 17),
                        Icon::Search,
                        ink,
                    );
                } else {
                    let (fill, border) = if active {
                        (p.primary_container, p.primary)
                    } else {
                        (
                            self.state_tint(p.high, p.ink, hovered, pressed),
                            p.outline_variant,
                        )
                    };
                    self.card_rgb(bounds, fill, border, 10);
                    let ink = if active {
                        p.on_primary_container
                    } else {
                        p.quiet
                    };
                    self.icon(Rect(10, (height - 15) / 2, 15, 15), Icon::Search, ink);
                    self.label(
                        Rect(32, 0, width - 86, height),
                        "Tìm cài đặt...",
                        12,
                        400,
                        ink,
                    );
                    self.card_rgb(
                        Rect(width - 50, (height - 18) / 2, 42, 18),
                        p.highest,
                        p.highest,
                        5,
                    );
                    self.text_rgb(
                        Rect(width - 50, (height - 18) / 2, 42, 18),
                        "Ctrl+K",
                        10,
                        600,
                        p.quiet,
                        DT_CENTER,
                    );
                }
            }
            Style::Nav(page) => {
                let palette = desktop.sidebar_palette;
                let active = desktop.page.sidebar_page() == page;
                self.fill_color(bounds, palette.rail);
                let icon = match page {
                    Page::Home => Icon::Home,
                    Page::Taskbar => Icon::Taskbar,
                    Page::WindowManager => Icon::Monitor,
                    Page::Explorer => Icon::Folder,
                    Page::Start => Icon::Start,
                    Page::Wallpaper | Page::LiveWallpaper => Icon::Wallpaper,
                    Page::Theme => Icon::Theme,
                    Page::Icons => Icon::Icons,
                    Page::Cursors => Icon::Cursor,
                    Page::Widgets => Icon::Widgets,
                    Page::Profiles => Icon::Sparkles,
                    Page::Restore => Icon::Restore,
                    Page::Appearance => Icon::Settings,
                    Page::Search => Icon::Search,
                };
                if desktop.collapsed {
                    if active {
                        self.card_color(bounds, palette.selection, palette.selection, 10);
                    } else if hovered || pressed {
                        let fill = self.state_tint(p.low, p.ink, hovered, pressed);
                        self.card_rgb(bounds, fill, fill, 10);
                    }
                    let ink = if active {
                        palette.selected_text
                    } else if hovered {
                        color(p.ink)
                    } else {
                        palette.text
                    };
                    self.icon_color(Rect((width - 17) / 2, (height - 17) / 2, 17, 17), icon, ink);
                    if page == Page::Restore {
                        let count = total_restore_count(desktop);
                        if count > 0 {
                            self.card_rgb(Rect(width - 11, 4, 7, 7), p.primary, p.primary, 4);
                        }
                    }
                } else {
                    if active {
                        self.card_color(bounds, palette.selection, palette.selection, 9);
                    } else if hovered || pressed {
                        let fill = self.state_tint(p.low, p.ink, hovered, pressed);
                        self.card_rgb(bounds, fill, fill, 9);
                    }
                    if active {
                        self.card_color(
                            Rect(8, (height - 15) / 2, 3, 15),
                            palette.indicator,
                            palette.indicator,
                            2,
                        );
                    }
                    let ink = if active {
                        palette.selected_text
                    } else if hovered {
                        color(p.ink)
                    } else {
                        palette.text
                    };
                    let icon_x = if active { 19 } else { 10 };
                    self.icon_color(Rect(icon_x, (height - 16) / 2, 16, 16), icon, ink);
                    let badge_count = if page == Page::Restore {
                        total_restore_count(desktop)
                    } else {
                        0
                    };
                    let right_pad = if badge_count > 0 { 36 } else { 10 };
                    self.text_color(
                        Rect(icon_x + 25, 0, width - (icon_x + 25) - right_pad, height),
                        &button.label,
                        (12, if active { 600 } else { 500 }, w!("Segoe UI")),
                        ink,
                        DT_LEFT,
                    );
                    if badge_count > 0 {
                        let badge_rect = Rect(width - 30, (height - 16) / 2, 22, 16);
                        let (bfill, bink) = if active {
                            (p.primary, p.on_primary)
                        } else {
                            (p.tonal, p.on_tonal)
                        };
                        self.card_rgb(badge_rect, bfill, bfill, 8);
                        self.text_rgb(
                            badge_rect,
                            &badge_count.to_string(),
                            10,
                            700,
                            bink,
                            DT_CENTER,
                        );
                    }
                }
            }
            Style::Setting {
                setting,
                icon,
                subtitle,
                outer,
            } => {
                self.fill_rgb(bounds, self.bg_rgb(outer));
                let card_bg = if button.enabled {
                    self.state_tint(p.container, p.ink, hovered, pressed)
                } else {
                    p.container
                };
                self.card_rgb(bounds, card_bg, p.outline_variant, 12);
                let dynamic_sub = if desktop.taskbar.busy() {
                    "Đang xử lý…".to_string()
                } else if let Some(reason) = desktop.taskbar.unavailable_reason(setting) {
                    reason.to_string()
                } else if desktop.taskbar.changed(setting) {
                    desktop.taskbar.status(setting)
                } else {
                    subtitle.to_string()
                };
                if has_dropdown(setting) {
                    let select_w = if width >= 460 { 156 } else { 132 };
                    let select = Rect(width - select_w - 14, (height - 34) / 2, select_w, 34);
                    self.draw_row_with_icon(
                        bounds,
                        icon,
                        &button.label,
                        Some(&dynamic_sub),
                        select_w + 22,
                        (button.enabled, false),
                    );
                    let shown = select_label(setting, desktop.taskbar.value(setting));
                    self.m3_select(select, &shown, button.enabled, hovered);
                } else {
                    let on = desktop.taskbar.value(setting) == Some(Value::On);
                    self.draw_row_with_icon(
                        bounds,
                        icon,
                        &button.label,
                        Some(&dynamic_sub),
                        SWITCH_ROW_TRAILING,
                        (button.enabled, on),
                    );
                    self.draw_switch(bounds, card_bg, on, button.enabled);
                }
            }
            Style::SwitchRow {
                icon,
                on,
                note,
                outer,
                highlight_when_on,
            } => {
                self.fill_rgb(bounds, self.bg_rgb(outer));
                let card_bg = if button.enabled {
                    self.state_tint(p.container, p.ink, hovered, pressed)
                } else {
                    p.container
                };
                let border = if highlight_when_on && on && button.enabled {
                    p.primary
                } else {
                    p.outline_variant
                };
                self.card_rgb(bounds, card_bg, border, 12);
                let dynamic_note: Option<String> = match note {
                    SwitchNote::None => None,
                    SwitchNote::Static(text) => Some((*text).into()),
                    SwitchNote::AltTab => {
                        if !desktop.fast.supported() {
                            Some("Bản dựng chưa hỗ trợ.".into())
                        } else if !desktop.taskbar.auto_hide() && desktop.switch_event.is_none() {
                            Some("Cần bật và áp dụng Tự động ẩn.".into())
                        } else {
                            Some("Tự hiện thanh khi chuyển cửa sổ.".into())
                        }
                    }
                    SwitchNote::FastReveal => Some(if desktop.taskbar.busy() {
                        "Đang xử lý…".into()
                    } else if !desktop.fast.supported() {
                        "Bản dựng chưa hỗ trợ.".into()
                    } else if !desktop.auto_hide_selected() && !desktop.fast.can_restore() {
                        "Cần bật Tự động ẩn Taskbar.".into()
                    } else {
                        "Phản hồi tương đương KDE Plasma.".into()
                    }),
                    SwitchNote::WindowBorder => Some(if desktop.theme.busy() {
                        "Đang đọc hoặc cập nhật màu nhấn…".into()
                    } else if desktop.locks().lock_individuals {
                        "Gói chủ đề đang quản lý màu nhấn.".into()
                    } else if !desktop.theme.supported {
                        "Cần Windows 11 25H2 hoặc 26H2 x64.".into()
                    } else if let Some(reason) = desktop
                        .theme
                        .row(ThemeSetting::TitleBarAccent)
                        .and_then(|row| row.unavailable.as_ref())
                    {
                        reason.clone()
                    } else {
                        "Màu nhấn Windows cho viền và thanh tiêu đề.".into()
                    }),
                };
                self.draw_row_with_icon(
                    bounds,
                    icon,
                    &button.label,
                    dynamic_note.as_deref(),
                    SWITCH_ROW_TRAILING,
                    (button.enabled, on && highlight_when_on),
                );
                self.draw_switch(bounds, card_bg, on, button.enabled);
            }
            Style::WallpaperPosition => {
                self.fill_rgb(bounds, p.surface);
                let card_bg = if button.enabled {
                    self.state_tint(p.container, p.ink, hovered, pressed)
                } else {
                    p.container
                };
                self.card_rgb(bounds, card_bg, p.outline_variant, 12);
                self.draw_row_with_icon(
                    bounds,
                    Icon::Sparkles,
                    &button.label,
                    Some("Lấp đầy, Vừa khung, Kéo giãn, Lát, Giữa hoặc Trải rộng."),
                    198,
                    (button.enabled, false),
                );
                let value = desktop
                    .wallpaper
                    .selected_position()
                    .map_or("Lấp đầy", super::wallpaper::position_label);
                self.m3_select(
                    Rect(width - 188, (height - 34) / 2, 174, 34),
                    value,
                    button.enabled,
                    hovered,
                );
            }
            Style::WallpaperMonitor => {
                self.fill_rgb(bounds, p.surface);
                let card_bg = if button.enabled {
                    self.state_tint(p.container, p.ink, hovered, pressed)
                } else {
                    p.container
                };
                self.card_rgb(bounds, card_bg, p.outline_variant, 12);
                let count = desktop
                    .wallpaper
                    .view
                    .as_ref()
                    .map_or(1, |v| v.monitors.len().max(1));
                let shown = if desktop.wallpaper.monitor.is_some() {
                    desktop.wallpaper.monitor_text()
                } else {
                    format!("Tất cả màn hình ({count})")
                };
                self.draw_row_with_icon(
                    bounds,
                    Icon::Monitor,
                    &button.label,
                    Some("Áp chung cho tất cả hoặc chọn riêng từng màn hình đang kết nối."),
                    198,
                    (button.enabled, false),
                );
                self.m3_select(
                    Rect(width - 188, (height - 34) / 2, 174, 34),
                    &shown,
                    button.enabled,
                    hovered,
                );
            }
            Style::SelectPill { outer } => {
                self.fill_rgb(bounds, self.bg_rgb(outer));
                self.m3_select(bounds, &button.label, button.enabled, hovered);
            }
            Style::Segment { active } => {
                let (fill, ink, weight) = if active {
                    let f = if button.enabled {
                        self.state_tint(
                            p.primary_container,
                            p.on_primary_container,
                            hovered,
                            pressed,
                        )
                    } else {
                        blend(p.high, p.primary_container, 650)
                    };
                    (f, p.on_primary_container, 600)
                } else {
                    let f = if button.enabled && (hovered || pressed) {
                        self.state_tint(p.high, p.ink, hovered, pressed)
                    } else {
                        p.high
                    };
                    let text_rgb = if button.enabled {
                        if hovered { p.ink } else { p.quiet }
                    } else {
                        blend(p.high, p.outline, 650)
                    };
                    (f, text_rgb, 500)
                };
                self.fill_rgb(bounds, fill);
                self.text_rgb(bounds, &button.label, 12, weight, ink, DT_CENTER);
            }
            Style::PresetCard { kind, active } => {
                self.fill_rgb(bounds, p.surface);
                let (fill, border, title_ink, desc_ink) = if active {
                    (
                        self.state_tint(
                            p.primary_container,
                            p.on_primary_container,
                            hovered && button.enabled,
                            pressed && button.enabled,
                        ),
                        p.primary,
                        p.on_primary_container,
                        p.on_primary_container,
                    )
                } else {
                    (
                        self.state_tint(
                            p.container,
                            p.ink,
                            hovered && button.enabled,
                            pressed && button.enabled,
                        ),
                        p.outline_variant,
                        if button.enabled {
                            p.ink
                        } else {
                            blend(p.container, p.ink, 650)
                        },
                        if button.enabled {
                            p.quiet
                        } else {
                            blend(p.container, p.quiet, 650)
                        },
                    )
                };
                if active {
                    self.thick_card_rgb(bounds, color(fill), color(border), 2, 14);
                } else {
                    self.card_rgb(bounds, fill, border, 14);
                }
                match kind {
                    StartLayoutCard::MorePins
                    | StartLayoutCard::Default
                    | StartLayoutCard::MoreRecommendations => {
                        let preview = Rect(14, 12, width - 28, 48);
                        self.card_rgb(preview, p.lowest, p.lowest, 10);
                        let pin_count = if matches!(kind, StartLayoutCard::MorePins) {
                            6
                        } else {
                            4
                        };
                        let pin_rgb = if active { p.primary } else { 0x746596 };
                        for i in 0..pin_count {
                            self.card_rgb(
                                Rect(preview.0 + 12 + i * 22, preview.1 + 10, 16, 16),
                                pin_rgb,
                                pin_rgb,
                                4,
                            );
                        }
                        let (bar_w, bar_h) = if matches!(kind, StartLayoutCard::MoreRecommendations)
                        {
                            (74, 10)
                        } else {
                            (52, 6)
                        };
                        self.card_rgb(
                            Rect(preview.0 + 12, preview.1 + 32, bar_w, bar_h),
                            0x6d677c,
                            0x6d677c,
                            3,
                        );
                        self.card_rgb(
                            Rect(preview.0 + 18 + bar_w, preview.1 + 32, bar_w, bar_h),
                            0x6d677c,
                            0x6d677c,
                            3,
                        );
                        self.label(
                            Rect(14, 68, width - 102, 20),
                            &button.label,
                            13,
                            600,
                            title_ink,
                        );
                        if active {
                            self.pill_badge(
                                Rect(width - 88, 67, 74, 21),
                                "Đang dùng",
                                p.primary,
                                p.on_primary,
                            );
                        }
                        let desc = match kind {
                            StartLayoutCard::MorePins => {
                                "Ưu tiên 4 hàng ứng dụng đã ghim, thu gọn đề xuất."
                            }
                            StartLayoutCard::Default => {
                                "Cân bằng giữa ứng dụng đã ghim và mục đề xuất."
                            }
                            _ => "Mở rộng danh sách tệp và ứng dụng dùng gần đây.",
                        };
                        self.label(Rect(14, 94, width - 28, 16), desc, 11, 400, desc_ink);
                    }
                }
            }
            Style::ShortcutCard { icon, subtitle } => {
                self.fill_rgb(bounds, p.surface);
                let fill = self.state_tint(p.low, p.ink, hovered, pressed);
                let border = if hovered {
                    p.outline
                } else {
                    p.outline_variant
                };
                self.card_rgb(bounds, fill, border, 12);
                self.icon(Rect(12, (height - 18) / 2, 18, 18), icon, p.primary);
                self.label(Rect(38, 10, width - 64, 17), &button.label, 12, 600, p.ink);
                self.label(Rect(38, 28, width - 64, 15), subtitle, 11, 400, p.quiet);
                self.icon(
                    Rect(width - 24, (height - 15) / 2, 15, 15),
                    Icon::ChevronRight,
                    if hovered { p.ink } else { p.quiet },
                );
            }
            Style::ColorSwatch { rgb, selected } => {
                self.fill_rgb(bounds, p.container);
                let fill = if button.enabled {
                    rgb
                } else {
                    blend(p.container, rgb, 450)
                };
                if selected {
                    self.thick_card_rgb(bounds, color(fill), color(0xffffff), 2, 9);
                    self.text_rgb(bounds, "✓", 14, 700, 0xffffff, DT_CENTER);
                } else {
                    let border = if hovered && button.enabled {
                        p.ink
                    } else {
                        fill
                    };
                    self.card_rgb(bounds, fill, border, 9);
                }
            }
            Style::CursorCard {
                role,
                custom,
                selected,
            } => {
                self.fill_rgb(bounds, p.surface);
                let (fill, border, title_ink) = if selected {
                    (
                        self.state_tint(
                            p.primary_container,
                            p.on_primary_container,
                            hovered && button.enabled,
                            pressed && button.enabled,
                        ),
                        p.primary,
                        p.on_primary_container,
                    )
                } else {
                    (
                        self.state_tint(
                            p.container,
                            p.ink,
                            hovered && button.enabled,
                            pressed && button.enabled,
                        ),
                        p.outline_variant,
                        p.ink,
                    )
                };
                if selected {
                    self.thick_card_rgb(bounds, color(fill), color(border), 2, 12);
                } else {
                    self.card_rgb(bounds, fill, border, 12);
                }
                let box_rect = Rect((width - 44) / 2, 10, 44, 44);
                self.card_rgb(box_rect, p.lowest, p.lowest, 10);
                let glyph = match role {
                    CursorRole::Arrow => "↖",
                    CursorRole::Hand => "☝",
                    CursorRole::IBeam => "I",
                    CursorRole::Wait => "⌛",
                    CursorRole::Crosshair => "+",
                    CursorRole::SizeAll => "✥",
                    _ => "↖",
                };
                self.text_rgb(
                    box_rect,
                    glyph,
                    20,
                    600,
                    if selected || custom { p.primary } else { p.ink },
                    DT_CENTER,
                );
                let short_name = match role {
                    CursorRole::Arrow => "Mũi tên chính",
                    CursorRole::Hand => "Chọn liên kết",
                    CursorRole::IBeam => "Nhập chữ",
                    CursorRole::Wait => "Đang bận",
                    CursorRole::Crosshair => "Chính xác",
                    CursorRole::SizeAll => "Di chuyển",
                    _ => role.label(),
                };
                self.text_rgb(
                    Rect(6, 60, width - 12, 16),
                    short_name,
                    11,
                    600,
                    title_ink,
                    DT_CENTER,
                );
                self.text_rgb(
                    Rect(6, 77, width - 12, 14),
                    if custom {
                        "Tùy chỉnh"
                    } else {
                        "Mặc định"
                    },
                    10,
                    500,
                    if custom { p.primary } else { p.quiet },
                    DT_CENTER,
                );
            }
            Style::IconTile {
                icon,
                tint_bg,
                selected,
            } => {
                self.fill_rgb(bounds, p.surface);
                let (fill, border, ink) = if selected {
                    (
                        self.state_tint(
                            p.primary_container,
                            p.on_primary_container,
                            hovered && button.enabled,
                            pressed && button.enabled,
                        ),
                        p.primary,
                        p.on_primary_container,
                    )
                } else {
                    (
                        self.state_tint(
                            p.container,
                            p.ink,
                            hovered && button.enabled,
                            pressed && button.enabled,
                        ),
                        p.outline_variant,
                        p.ink,
                    )
                };
                if selected {
                    self.thick_card_rgb(bounds, color(fill), color(border), 2, 12);
                } else {
                    self.card_rgb(bounds, fill, border, 12);
                }
                let badge = Rect((width - 34) / 2, 10, 34, 34);
                self.card_rgb(badge, tint_bg, tint_bg, 9);
                self.icon(Rect(badge.0 + 8, badge.1 + 8, 18, 18), icon, 0xffffff);
                self.text_rgb(
                    Rect(6, 48, width - 12, 16),
                    &button.label,
                    11,
                    500,
                    ink,
                    DT_CENTER,
                );
            }
            Style::Tab { active } | Style::FilterPill { active } => {
                self.fill_rgb(bounds, p.surface);
                let (fill, ink) = if active {
                    (
                        self.state_tint(
                            p.primary_container,
                            p.on_primary_container,
                            hovered,
                            pressed,
                        ),
                        p.on_primary_container,
                    )
                } else {
                    (
                        self.state_tint(p.container, p.ink, hovered, pressed),
                        if hovered { p.ink } else { p.quiet },
                    )
                };
                self.card_rgb(
                    bounds,
                    fill,
                    if active { p.primary } else { fill },
                    if matches!(button.style, Style::Tab { .. }) {
                        0
                    } else {
                        height / 2
                    },
                );
                self.text_rgb(bounds, &button.label, 11, 600, ink, DT_CENTER);
            }
            Style::ExpanderHeader {
                expanded,
                supported,
            } => {
                self.fill_rgb(bounds, p.low);
                if hovered || pressed {
                    let hover_bg = self.state_tint(p.low, p.ink, hovered, pressed);
                    self.card_rgb(bounds, hover_bg, hover_bg, 8);
                }
                self.icon(Rect(4, (height - 17) / 2, 17, 17), Icon::Bolt, p.primary);
                self.label(
                    Rect(28, 0, width - 178, height),
                    &button.label,
                    13,
                    600,
                    p.ink,
                );
                let (badge_text, bfill, bink) = if supported {
                    if super::SHOW_HIGH_RISK_FEATURES {
                        ("26H2 · Đã hỗ trợ", p.tonal, p.on_tonal)
                    } else {
                        ("API công khai · HKCU", p.tonal, p.on_tonal)
                    }
                } else {
                    ("Bản dựng chuẩn", p.high, p.quiet)
                };
                self.pill_badge(
                    Rect(width - 156, (height - 22) / 2, 124, 22),
                    badge_text,
                    bfill,
                    bink,
                );
                self.icon(
                    Rect(width - 22, (height - 16) / 2, 16, 16),
                    if expanded {
                        Icon::ChevronDown
                    } else {
                        Icon::ChevronRight
                    },
                    p.quiet,
                );
            }
            Style::ListExpander { expanded } => {
                self.fill_rgb(bounds, p.low);
                let base = if expanded { p.high } else { p.low };
                let fill = self.state_tint(base, p.ink, hovered, pressed);
                self.card_rgb(bounds, fill, fill, CONTROL_RADIUS);
                let ink = if expanded { p.primary } else { p.ink };
                self.label(Rect(12, 0, width - 44, height), &button.label, 12, 600, ink);
                self.icon(
                    Rect(width - 24, (height - 16) / 2, 16, 16),
                    if expanded {
                        Icon::ChevronDown
                    } else {
                        Icon::ChevronRight
                    },
                    ink,
                );
            }
            Style::SearchResult {
                entry_index,
                selected,
            } => {
                self.fill_rgb(bounds, p.container);
                let entry = search::ENTRIES[entry_index];
                let (fill, border, title_ink, sub_ink, tag_bg) = if selected {
                    (
                        self.state_tint(
                            p.primary_container,
                            p.on_primary_container,
                            hovered,
                            pressed,
                        ),
                        p.primary,
                        p.on_primary_container,
                        p.on_primary_container,
                        p.lowest,
                    )
                } else {
                    (
                        self.state_tint(p.low, p.ink, hovered, pressed),
                        p.outline_variant,
                        p.ink,
                        p.quiet,
                        p.high,
                    )
                };
                self.card_rgb(bounds, fill, border, 12);
                self.icon_badge(
                    Rect(14, (height - 34) / 2, 34, 34),
                    entry.icon,
                    selected,
                    true,
                );
                self.label(Rect(60, 10, 260, 18), entry.title, 13, 600, title_ink);
                self.pill_badge(Rect(326, 9, 172, 20), entry.page_tag, tag_bg, p.quiet);
                self.label(
                    Rect(60, 30, width - 196, 16),
                    entry.subtitle,
                    11,
                    400,
                    sub_ink,
                );
                if let Some((on, enabled)) = desktop.search_toggle_state(entry.action) {
                    self.draw_switch(bounds, fill, on, enabled);
                } else {
                    self.card_rgb(
                        Rect(width - 122, (height - 30) / 2, 108, 30),
                        p.tonal,
                        p.tonal,
                        15,
                    );
                    self.text_rgb(
                        Rect(width - 122, (height - 30) / 2, 108, 30),
                        "Đi tới trang →",
                        12,
                        500,
                        p.on_tonal,
                        DT_CENTER,
                    );
                }
            }
            Style::Filled(bg) => {
                let outer = self.bg_rgb(bg);
                self.fill_rgb(bounds, outer);
                let (fill, ink) = if button.enabled {
                    let fill = self.state_tint(p.primary, p.on_primary, hovered, pressed);
                    (fill, p.on_primary)
                } else {
                    (blend(outer, p.high, 800), blend(outer, p.outline, 750))
                };
                self.card_rgb(bounds, fill, fill, CONTROL_RADIUS);
                self.text_rgb(bounds, &button.label, 12, 600, ink, DT_CENTER);
            }
            Style::Tonal(bg) => {
                let outer = self.bg_rgb(bg);
                self.fill_rgb(bounds, outer);
                let (fill, ink) = if button.enabled {
                    let fill = self.state_tint(p.tonal, p.on_tonal, hovered, pressed);
                    (fill, p.on_tonal)
                } else {
                    (blend(outer, p.high, 700), blend(outer, p.outline, 700))
                };
                self.card_rgb(bounds, fill, fill, CONTROL_RADIUS);
                self.text_rgb(bounds, &button.label, 12, 500, ink, DT_CENTER);
            }
            Style::Outlined(bg) => {
                let outer = self.bg_rgb(bg);
                self.fill_rgb(bounds, outer);
                let (fill, border, ink) = if button.enabled {
                    let fill = self.state_tint(outer, p.ink, hovered, pressed);
                    (
                        fill,
                        if hovered { p.primary } else { p.outline },
                        if hovered { p.ink } else { p.quiet },
                    )
                } else {
                    (
                        outer,
                        blend(outer, p.outline, 550),
                        blend(outer, p.outline, 650),
                    )
                };
                self.card_rgb(bounds, fill, border, CONTROL_RADIUS);
                self.text_rgb(bounds, &button.label, 12, 500, ink, DT_CENTER);
            }
            Style::Text(bg) => {
                let outer = self.bg_rgb(bg);
                self.fill_rgb(bounds, outer);
                if button.enabled && (hovered || pressed) {
                    let fill = self.state_tint(outer, p.primary, hovered, pressed);
                    self.card_rgb(bounds, fill, fill, CONTROL_RADIUS);
                }
                let ink = if button.enabled {
                    p.primary
                } else {
                    blend(outer, p.outline, 600)
                };
                self.text_rgb(bounds, &button.label, 12, 500, ink, DT_CENTER);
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
            Style::Nav(_) | Style::SearchTrigger => (1, 10, desktop.sidebar_palette.indicator),
            Style::Brand => (1, 10, desktop.sidebar_palette.indicator),
            Style::Filled(_) => (2, CONTROL_RADIUS, color(self.palette.on_primary)),
            Style::Tonal(_)
            | Style::Outlined(_)
            | Style::Text(_)
            | Style::Caption(_)
            | Style::ListExpander { .. } => (1, CONTROL_RADIUS, color(self.palette.primary)),
            Style::Segment { .. } | Style::Tab { .. } => (1, 0, color(self.palette.primary)),
            Style::FilterPill { .. } => (1, (height - 2) / 2, color(self.palette.primary)),
            Style::SelectPill { .. } | Style::WallpaperPosition | Style::WallpaperMonitor => {
                (1, 0, color(self.palette.primary))
            }
            Style::Setting { setting, .. } if has_dropdown(setting) => {
                (1, 0, color(self.palette.primary))
            }
            Style::ColorSwatch { .. } => (1, 9, color(self.palette.primary)),
            Style::PresetCard { .. } => (1, 14, color(self.palette.primary)),
            Style::Setting { .. }
            | Style::SwitchRow { .. }
            | Style::ShortcutCard { .. }
            | Style::CursorCard { .. }
            | Style::IconTile { .. }
            | Style::ExpanderHeader { .. }
            | Style::SearchResult { .. } => (1, 12, color(self.palette.primary)),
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
            if diameter == 0 {
                Rectangle(self.dc, rect.left, rect.top, rect.right, rect.bottom);
            } else {
                RoundRect(
                    self.dc,
                    rect.left,
                    rect.top,
                    rect.right,
                    rect.bottom,
                    diameter,
                    diameter,
                );
            }
            SelectObject(self.dc, old_pen);
            SelectObject(self.dc, old_brush);
            DeleteObject(pen);
        }
    }

    fn draw_page_header(
        &self,
        x: i32,
        width: i32,
        title: &str,
        subtitle: &str,
        pill: Option<(&str, u32, u32)>,
        right_reserved: i32,
    ) {
        let p = self.palette;
        let text_w = (width - right_reserved).max(200);
        self.label(Rect(x, 62, text_w, 28), title, 21, 700, p.ink);
        self.label(Rect(x, 91, text_w, 17), subtitle, 12, 400, p.quiet);
        if let Some((text, fill, ink)) = pill {
            let pw = (text.chars().count() as i32 * 7 + 22).clamp(96, 232);
            self.pill_badge(Rect(x + width - pw, 72, pw, 24), text, fill, ink);
        }
    }

    fn home(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        let build_badge = desktop.build.map_or_else(
            || "Windows 11 x64".into(),
            |b| {
                let ver = if b.build >= 26300 {
                    "26H2"
                } else if b.build >= 26200 {
                    "25H2"
                } else {
                    "11"
                };
                format!("Windows 11 {ver} · {}.{}", b.build, b.revision)
            },
        );
        self.draw_page_header(
            x,
            width,
            "Tổng quan cá nhân hóa",
            "Bật tắt nhanh các mô-đun làm đẹp Windows 11 chỉ với 1 chạm — không cần đi qua nhiều trang.",
            Some((&build_badge, p.tonal, p.on_tonal)),
            236,
        );

        // Hero card (y = 122, h = 166)
        let hero = Rect(x, 122, width, 166);
        self.card_rgb(hero, p.container, p.outline_variant, 16);

        // Live Desktop Mockup (left 244 x 138)
        let mock = Rect(x + 16, 136, 244, 138);
        self.card_rgb(mock, p.lowest, p.outline, 12);
        self.draw_wallpaper_thumbnail(
            Rect(mock.0 + 1, mock.1 + 1, mock.2 - 2, mock.3 - 2),
            desktop,
            11,
        );
        // Top AppBar pill indicator
        if desktop.desktop_mode.is_some() {
            self.card_rgb(
                Rect(mock.0 + 54, mock.1 + 7, 136, 12),
                p.lowest,
                p.primary,
                6,
            );
        } else {
            self.card_rgb(
                Rect(mock.0 + 54, mock.1 + 7, 136, 11),
                p.lowest,
                p.outline_variant,
                6,
            );
        }
        let (hhmm, _, _) = local_clock_strings();
        self.text_rgb(
            Rect(mock.0, mock.1 + 30, mock.2, 30),
            &hhmm,
            22,
            700,
            0xffffff,
            DT_CENTER,
        );
        // Bottom mini taskbar
        self.fill_rgb(
            Rect(mock.0 + 1, mock.1 + mock.3 - 21, mock.2 - 2, 20),
            p.lowest,
        );
        let centered = desktop.taskbar.value(Setting::Alignment) != Some(Value::Number(0));
        let start_bx = if centered { mock.0 + 88 } else { mock.0 + 10 };
        for i in 0..5 {
            let c = if i == 0 { 0x8fc7ff } else { p.primary };
            self.card_rgb(
                Rect(start_bx + i * 14, mock.1 + mock.3 - 16, 10, 10),
                c,
                c,
                3,
            );
        }

        // Right column of Hero card
        let rx = x + 278;
        let rw = (width - 294).max(200);
        let active_count = usize::from(desktop.window_manager.config.auto_resize_center)
            + usize::from(desktop.window_manager.config.always_on_top_hotkey)
            + usize::from(desktop.desktop_mode.is_some())
            + usize::from(desktop.clock.is_some())
            + usize::from(desktop.fast.running())
            + usize::from(desktop.live.active());
        self.label(
            Rect(rx, 152, 240, 22),
            "Không gian làm việc hiện tại",
            16,
            600,
            p.ink,
        );
        self.pill_badge(
            Rect(rx + 236, 152, 132, 22),
            &format!("{active_count} mô-đun đang bật"),
            p.primary_container,
            p.on_primary_container,
        );

        let wall_name = active_wallpaper_path(desktop)
            .and_then(|path| path.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Mặc định Windows".into());
        let theme_mode = if desktop.dark { "Tối" } else { "Sáng" };
        let tb_state = if desktop.taskbar.auto_hide() {
            if desktop.fast.running() {
                "Tự ẩn + Hiện nhanh"
            } else {
                "Tự ẩn"
            }
        } else {
            "Cố định"
        };
        let status_line =
            format!("Hình nền: {wall_name} · Giao diện: {theme_mode} · Taskbar: {tb_state}");
        self.label(Rect(rx, 184, rw, 18), &status_line, 12, 400, p.quiet);
        self.label(Rect(rx, 218, 124, 32), "Thao tác nhanh:", 12, 500, p.quiet);

        // Section 1 title
        self.label(
            Rect(x, 302, width, 20),
            "Bật tắt nhanh mô-đun (Áp dụng tức thì)",
            14,
            600,
            p.ink,
        );

        // Section 2 title
        self.label(
            Rect(x, 474, width, 20),
            "Lối tắt thường dùng",
            14,
            600,
            p.ink,
        );
    }

    fn taskbar(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        self.draw_page_header(
            x,
            width,
            "Taskbar",
            "Tùy chỉnh hiển thị và hành vi thanh tác vụ.",
            None,
            160,
        );

        let half = (width - 12) / 2;

        // Row 2 Left: Căn chỉnh biểu tượng card (drawn behind its 2 segmented pills)
        let align_card = Rect(x, 192, half, 57);
        self.surface_card(align_card);
        self.draw_row_with_icon(
            align_card,
            Icon::Taskbar,
            "Căn chỉnh biểu tượng",
            Some("Đặt nút ứng dụng ở giữa hoặc bên trái."),
            126,
            (desktop.taskbar.available(Setting::Alignment), false),
        );
        self.segmented_track(Rect(x + half - 122, 204, 108, 33));

        // Expandable card: Hành vi nâng cao & Tùy chọn mở rộng
        let exp_h = super::taskbar_advanced_bottom(
            desktop.taskbar_advanced_expanded,
            desktop.taskbar_group,
        ) - 262;
        self.low_card(Rect(x, 262, width, exp_h), 14);
        if desktop.taskbar_advanced_expanded
            && desktop.taskbar_group == Some(super::TASKBAR_RULES_GROUP)
        {
            let hint = if !desktop.advanced.supported {
                "Cần Windows 11 25H2 hoặc 26H2 x64."
            } else if !desktop.taskbar.adaptive_readable() {
                "Không đọc được mốc tự ẩn tạm thời."
            } else if desktop.taskbar.adaptive_saved() && !desktop.advanced.watching() {
                "Có mốc tự ẩn tạm thời. Khôi phục trước khi bật quy tắc mới."
            } else {
                "Các quy tắc thay đổi tự ẩn tạm thời trong phiên hiện tại · Phím tắt chuyển nhanh: Ctrl+Alt+Shift+F9."
            };
            let hint_y = super::taskbar_group_content_y(super::TASKBAR_RULES_GROUP)
                + super::TASKBAR_RULES_HINT_OFFSET;
            self.label(Rect(x + 16, hint_y, width - 32, 18), hint, 11, 400, p.quiet);
        }
    }

    fn window_manager(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        let panel = &desktop.window_manager;
        self.draw_page_header(
            x,
            width,
            "Quản lý cửa sổ (Smart Window Manager)",
            "Tự động căn giữa cửa sổ mới với khoảng trống thoáng đẹp, phím tắt ghim trên cùng và mở rộng có lề.",
            Some(("Rủi ro: Thấp · Event-driven", p.primary_container, p.on_primary_container)),
            200,
        );

        // Visual Hero Card (y = 120, h = 148)
        let hero = Rect(x, 120, width, 148);
        self.card_rgb(hero, p.container, p.outline_variant, 16);

        // Mini workspace preview (254 x 122)
        let mock = Rect(x + 16, 133, 254, 122);
        self.card_rgb(mock, p.lowest, p.outline_variant, 12);
        self.draw_wallpaper_thumbnail(
            Rect(mock.0 + 1, mock.1 + 1, mock.2 - 2, mock.3 - 2),
            desktop,
            11,
        );
        let width_percent = i32::from(panel.config.width_percent);
        let height_percent = i32::from(panel.config.height_percent);
        let win_w = (mock.2 - 16) * width_percent / 100;
        let win_h = (mock.3 - 26) * height_percent / 100;
        let win_x = mock.0 + (mock.2 - win_w) / 2;
        let win_y = mock.1 + ((mock.3 - 16) - win_h) / 2;
        self.thick_card_rgb(
            Rect(win_x, win_y, win_w, win_h),
            color(0x1c1a26),
            color(p.primary),
            2,
            8,
        );
        self.label(
            Rect(win_x + 10, win_y + 8, win_w - 20, 15),
            &format!("Cửa sổ mới · {width_percent}% × {height_percent}%"),
            10,
            600,
            p.primary,
        );
        self.label(
            Rect(win_x + 10, win_y + 26, win_w - 20, 14),
            &format!("Lề {} px · Tự né Taskbar & AppBar", panel.config.gap_px),
            9,
            400,
            p.quiet,
        );
        self.fill_rgb(
            Rect(mock.0 + 1, mock.1 + mock.3 - 15, mock.2 - 2, 14),
            p.lowest,
        );

        // Right column of Hero Card
        let rx = x + 286;
        let rw = (width - 302).max(200);
        self.label(
            Rect(rx, 136, rw - 164, 20),
            "Kích thước mục tiêu & Lề cửa sổ",
            14,
            600,
            p.ink,
        );
        self.pill_badge(
            Rect(x + width - 166, 134, 150, 22),
            &format!(
                "{width_percent}% × {height_percent}% · Lề {} px",
                panel.config.gap_px
            ),
            p.primary_container,
            p.on_primary_container,
        );
        self.label(
            Rect(rx, 162, rw, 18),
            "Chỉ dùng vùng làm việc (rcWork) của màn hình hiện tại, tính theo DPI thực.",
            11,
            400,
            p.quiet,
        );
        self.label(Rect(rx, 195, 76, 33), "Tỷ lệ nhanh:", 11, 500, p.quiet);
        let ratio_track_width = super::window_manager::SIZE_CHOICES.len() as i32
            * super::window_manager::SIZE_CHOICE_STEP
            + 6;
        self.segmented_track(Rect(rx + 78, 195, ratio_track_width, 33));
        self.label(Rect(rx, 230, 76, 33), "Lề:", 11, 500, p.quiet);
        self.segmented_track(Rect(rx + 78, 230, 164, 33));

        // Interactive Exceptions Card (y = 394, h = 114)
        let exc = Rect(x, 394, width, 114);
        self.low_card(exc, 12);
        self.icon(Rect(x + 14, exc.1 + 16, 16, 16), Icon::EyeOff, p.quiet);
        self.label(
            Rect(x + 36, exc.1 + 10, 152, 28),
            &format!("Ngoại lệ ({} tiến trình):", panel.config.exceptions.len()),
            12,
            600,
            p.ink,
        );
        // Input box frame behind native EDIT control
        let edit_frame = Rect(x + 190, 404, (width - 474).max(132), 28);
        self.card_rgb(edit_frame, p.high, p.outline_variant, 8);
        if panel.config.exceptions.is_empty() {
            self.label(
                Rect(x + 16, 444, width - 32, 24),
                "Chưa có ứng dụng ngoại lệ nào. Nhập tên tiến trình (vd: obs64.exe) hoặc bấm Chọn .exe…",
                11,
                400,
                p.quiet,
            );
        }

        // Safety banner (y = 516, h = 38)
        self.info_banner(
            Rect(x, 516, width, 38),
            Icon::Info,
            "Bỏ qua cửa sổ toàn màn hình, hộp thoại và ứng dụng trong danh sách ngoại lệ.",
            false,
        );

        if !panel.message.is_empty() {
            self.label(
                Rect(x, 560, width, 18),
                &panel.message,
                11,
                500,
                if panel.failed { p.amber } else { p.primary },
            );
        }
    }

    fn explorer(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        let panel = &desktop.explorer;
        self.draw_page_header(
            x,
            width,
            "File Explorer & Biểu tượng Desktop",
            "Tùy chỉnh hiển thị tệp, chế độ thu gọn và biểu tượng Desktop bằng API/Registry công khai — không sửa DLL.",
            Some(("Rủi ro: Rất thấp – Thấp", p.primary_container, p.on_primary_container)),
            188,
        );

        self.info_banner(
            Rect(x, 120, width, 38),
            Icon::Shield,
            "An toàn 100%: Chỉ đọc/ghi khóa HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Advanced và gửi SHChangeNotify.",
            false,
        );

        // Row 4: LaunchTo card (y = 374, h = 56) with segmented control on right
        let launch_row = Rect(x, 374, width, 56);
        self.surface_card(launch_row);
        self.draw_row_with_icon(
            launch_row,
            Icon::Folder,
            "Trang mở mặc định của File Explorer (LaunchTo)",
            Some("Chọn mở thẳng This PC thay vì Home khi nhấn Win + E."),
            234,
            (panel.editable(ExplorerSetting::LaunchTo), false),
        );
        self.segmented_track(Rect(x + width - 222, 386, 208, 33));

        if !panel.message.is_empty() {
            self.wrap_label(
                Rect(x, 506, width, 54),
                &panel.message,
                12,
                500,
                if panel.failed { p.amber } else { p.primary },
            );
        }
    }

    fn start(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        let panel = &desktop.start;
        self.draw_page_header(
            x,
            width,
            "Menu Start",
            "Chọn mật độ bố cục và kiểm soát mục gợi ý trực tiếp trong ứng dụng — tự động lưu mốc khôi phục.",
            Some(("Tự ghi trực tiếp", p.primary_container, p.on_primary_container)),
            136,
        );

        self.label(
            Rect(x, 118, width, 19),
            "Bố cục Menu Start (Start_Layout)",
            13,
            600,
            p.ink,
        );
        self.label(
            Rect(x, 274, width, 19),
            "Hiển thị nội dung trong Start",
            13,
            600,
            p.ink,
        );

        self.info_banner(
            Rect(x, 494, width, 38),
            Icon::Info,
            "Phạm vi an toàn: Chỉ ghi 4 khóa HKCU công khai. Danh sách ứng dụng ghim (start2.bin) được giữ nguyên.",
            false,
        );

        if !panel.message.is_empty() {
            self.wrap_label(
                Rect(x, 538, width, 54),
                &panel.message,
                11,
                500,
                if panel.failed { p.amber } else { p.primary },
            );
        }
    }

    fn wallpaper(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        let panel = &desktop.wallpaper;
        let view = panel.view.as_ref();

        let show_live_tab =
            super::SHOW_HIGH_RISK_FEATURES || desktop.live.active() || desktop.live.stale;
        if show_live_tab {
            self.draw_page_header(
                x,
                width,
                "Hình nền",
                "Quản lý hình nền tĩnh và hình nền động ngay trong cùng một trang, hỗ trợ xem trước trực tiếp.",
                None,
                318,
            );
            // Header segmented tab track (Hình nền tĩnh | Hình nền động)
            self.segmented_track(Rect(x + width - 310, 66, 310, 34));
        } else {
            self.draw_page_header(
                x,
                width,
                "Hình nền",
                "Đặt ảnh tĩnh, trình chiếu thư mục hoặc màu đặc theo từng màn hình với xem trước trực tiếp.",
                Some((
                    "Rủi ro: Thấp · IDesktopWallpaper",
                    p.primary_container,
                    p.on_primary_container,
                )),
                240,
            );
        }

        // Hero Preview Card (y = 122, h = 166)
        let hero = Rect(x, 122, width, 166);
        self.card_rgb(hero, p.container, p.outline_variant, 16);

        let solid_rgb = panel
            .selected_color()
            .map(|bgr| ((bgr & 0xff) << 16) | (bgr & 0xff00) | ((bgr >> 16) & 0xff));
        let active_source = panel.active_source();
        let active_path = active_wallpaper_path(desktop);

        let preview = Rect(x + 16, 136, 250, 138);
        self.thick_card_rgb(preview, color(p.lowest), color(p.primary), 2, 12);
        let inner = Rect(preview.0 + 2, preview.1 + 2, preview.2 - 4, preview.3 - 4);
        if let Some(fill) =
            solid_rgb.filter(|_| active_source == super::wallpaper::ActiveSource::Solid)
        {
            self.card_rgb(inner, fill, fill, 10);
            self.fill_rgb(Rect(inner.0, inner.1 + inner.3 - 16, inner.2, 16), p.lowest);
            self.pill_badge(
                Rect(preview.0 + 10, preview.1 + 10, 88, 22),
                &format!("#{fill:06X}"),
                p.lowest,
                p.ink,
            );
        } else if let Some(bytes) = active_path.and_then(cached_wallpaper_preview) {
            self.rounded_bitmap(inner, &bytes, 10);
            self.fill_rgb(Rect(inner.0, inner.1 + inner.3 - 16, inner.2, 16), p.lowest);
            let mon_badge = view
                .and_then(|v| v.monitors.first())
                .map(|m| {
                    format!(
                        "Màn hình 1 · {}×{}",
                        m.bounds[2] - m.bounds[0],
                        m.bounds[3] - m.bounds[1]
                    )
                })
                .unwrap_or_else(|| "Màn hình chính".into());
            self.pill_badge(
                Rect(preview.0 + 10, preview.1 + 10, 154, 21),
                &mon_badge,
                p.lowest,
                p.ink,
            );
        } else {
            self.icon(
                Rect(inner.0 + (inner.2 - 20) / 2, inner.1 + 42, 20, 20),
                Icon::Wallpaper,
                p.quiet,
            );
            self.text_rgb(
                Rect(inner.0, inner.1 + 68, inner.2, 20),
                "Chưa có bản xem trước",
                11,
                400,
                p.quiet,
                DT_CENTER,
            );
        }

        // Right column of preview hero
        let rx = x + 284;
        let rw = (width - 300).max(200);
        self.label(
            Rect(rx, 140, rw - 156, 22),
            "Xem trước hình nền",
            13,
            600,
            p.ink,
        );
        let detail_line = match active_source {
            super::wallpaper::ActiveSource::Solid => solid_rgb.map_or_else(
                || "Đang chọn: Màu nền đơn sắc".into(),
                |rgb| format!("Đang chọn: Màu đặc #{rgb:06X} · {}", panel.monitor_text()),
            ),
            super::wallpaper::ActiveSource::Slideshow => {
                let interval = panel.interval_text().unwrap_or_else(|| "10 phút".into());
                let order = if panel.slide().is_some_and(|s| s.shuffle) {
                    "Ngẫu nhiên"
                } else {
                    "Theo thứ tự"
                };
                format!(
                    "Trình chiếu ({interval} · {order}) · {}",
                    panel.monitor_text()
                )
            }
            super::wallpaper::ActiveSource::Picture => active_path
                .map(|path| format!("Đang chọn: {} · {}", path.display(), panel.monitor_text()))
                .unwrap_or_else(|| format!("Chưa chọn tệp ảnh · {}", panel.monitor_text())),
        };
        self.label(Rect(rx, 176, rw, 18), &detail_line, 11, 400, p.quiet);

        // Row 1: Nguồn hình nền card (y = 300, h = 58) with segmented track
        let src_row = Rect(x, 300, width, 58);
        self.surface_card(src_row);
        self.draw_row_with_icon(
            src_row,
            Icon::Wallpaper,
            "Nguồn hình nền",
            Some("Chọn một ảnh tĩnh, trình chiếu thư mục hoặc màu đơn sắc."),
            274,
            (panel.enabled(), false),
        );
        self.segmented_track(Rect(x + width - 262, 312, 248, 33));

        // Status / lock note at y = 502
        let note = if panel.busy() {
            "Đang xử lý hình nền…"
        } else if desktop.locks().lock_individuals {
            "Đang dùng gói chủ đề .theme. Khôi phục gói ở trang Chủ đề Windows trước khi sửa hình nền."
        } else if desktop.live.active() {
            "Tắt hình nền động trước khi áp dụng hoặc khôi phục hình nền tĩnh."
        } else if !panel.status.is_empty() {
            &panel.status
        } else if view.is_some_and(|v| v.pending) {
            "Lần ghi trước bị gián đoạn. Mốc khôi phục vẫn còn."
        } else {
            ""
        };
        if !note.is_empty() {
            self.label(Rect(x, 502, width, 18), note, 11, 500, p.amber);
        }
    }

    fn live_wallpaper(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        let live = &desktop.live;
        self.draw_page_header(
            x,
            width,
            "Hình nền",
            "Kết xuất video nền nhẹ trong tiến trình riêng và tự tạm dừng thông minh để tiết kiệm pin & GPU.",
            None,
            318,
        );
        self.segmented_track(Rect(x + width - 310, 66, 310, 34));

        self.info_banner(
            Rect(x, 116, width, 36),
            Icon::Info,
            "THỬ NGHIỆM · HIỂN THỊ — Hỗ trợ Windows 11 25H2/26H2 x64 (26200/26300). Nếu gắn WorkerW thất bại, tự về Hình nền tĩnh.",
            true,
        );

        // Video Source Hero Card (y = 162, h = 114)
        let card = Rect(x, 162, width, 114);
        self.card_rgb(card, p.container, p.outline_variant, 14);
        let thumb = Rect(x + 14, 174, 180, 90);
        self.card_rgb(thumb, 0x261f4d, p.primary, 10);
        self.card_rgb(
            Rect(thumb.0 + 72, thumb.1 + 27, 36, 36),
            p.lowest,
            p.lowest,
            18,
        );
        self.icon(
            Rect(thumb.0 + 81, thumb.1 + 36, 18, 18),
            Icon::Live,
            p.primary,
        );
        self.pill_badge(
            Rect(thumb.0 + 8, thumb.1 + 8, 92, 20),
            "WorkerW · GPU",
            p.lowest,
            p.ink,
        );

        let rx = x + 210;
        let rw = (width - 226).max(200);
        let src_name = live
            .source
            .as_ref()
            .and_then(|path| path.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Chưa chọn tệp video hoặc thư mục ảnh".into());
        self.label(Rect(rx, 174, rw - 118, 22), &src_name, 14, 600, p.ink);
        let (st_text, st_bg, st_ink) = if live.active() {
            ("Đang phát", p.primary_container, p.on_primary_container)
        } else if live.stale {
            ("Cần dọn mốc", p.tertiary_container, p.on_tertiary_container)
        } else if live.source.is_some() {
            ("Sẵn sàng phát", p.primary_container, p.on_primary_container)
        } else {
            ("Chưa chọn nguồn", p.high, p.quiet)
        };
        self.pill_badge(Rect(x + width - 122, 174, 108, 22), st_text, st_bg, st_ink);

        let note = if !live.message.is_empty() {
            live.message.as_str()
        } else {
            "Mốc live-wallpaper.bin được lưu trước khi gắn tiến trình kết xuất vào WorkerW."
        };
        self.label(Rect(rx, 202, rw, 18), note, 11, 400, p.quiet);

        self.label(
            Rect(x, 286, width, 19),
            "Quy tắc tự tạm dừng để giữ GPU & pin ở mức thấp",
            13,
            600,
            p.ink,
        );
    }

    fn theme(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        let panel = &desktop.theme;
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

        let apps_dark = panel.current(ThemeSetting::Apps)
            == Some(customize_windows_core::theme::Value::Mode(Some(0)));
        let mode_badge = format!(
            "{} · #{accent_rgb:06X}",
            if apps_dark { "Tối" } else { "Sáng" }
        );
        self.draw_page_header(
            x,
            width,
            "Chủ đề Windows & Gói .theme",
            "Đổi chế độ Sáng/Tối riêng cho Ứng dụng và Hệ thống, chọn màu nhấn trực quan hoặc áp gói .theme an toàn.",
            Some((&mode_badge, p.primary_container, p.on_primary_container)),
            156,
        );

        let half = (width - 12) / 2;
        let locks = desktop.locks();
        let unlocked = !locks.lock_individuals;

        // Left Mode Card: Ứng dụng (y = 122, h = 62)
        let left_card = Rect(x, 122, half, 62);
        self.surface_card(left_card);
        let apps_icon = if matches!(
            panel.current(ThemeSetting::Apps),
            Some(customize_windows_core::theme::Value::Mode(Some(1)))
        ) {
            Icon::Sun
        } else {
            Icon::Moon
        };
        self.draw_row_with_icon(
            left_card,
            apps_icon,
            "Chế độ Ứng dụng",
            Some("Áp dụng cho app Windows & hộp thoại."),
            122,
            (panel.editable(ThemeSetting::Apps) && unlocked, false),
        );
        self.segmented_track(Rect(x + half - 116, 136, 102, 33));

        // Right Mode Card: Hệ thống (y = 122, h = 62)
        let rx = x + half + 12;
        let right_card = Rect(rx, 122, half, 62);
        self.surface_card(right_card);
        self.draw_row_with_icon(
            right_card,
            Icon::Taskbar,
            "Chế độ Hệ thống",
            Some("Áp dụng cho Taskbar, Start & khay."),
            122,
            (panel.editable(ThemeSetting::System) && unlocked, false),
        );
        self.segmented_track(Rect(rx + half - 116, 136, 102, 33));

        // Accent Color Card (y = 190, h = 98)
        let accent_card = Rect(x, 190, width, 98);
        self.surface_card(accent_card);
        self.icon(Rect(x + 16, 203, 18, 18), Icon::Palette, p.primary);
        self.label(
            Rect(x + 42, 201, 240, 22),
            "Màu nhấn Windows (Accent Color)",
            13,
            600,
            p.ink,
        );
        let swatch_name = super::theme::PRESET_SWATCHES
            .iter()
            .find(|&&(rgb, _)| rgb == accent_rgb)
            .map_or("Tùy chỉnh", |&(_, name)| name);
        let auto_on = panel.accent().is_some_and(|a| a.is_automatic());
        let hex_label = if panel.draft.is_some() {
            format!("#{accent_rgb:06X} · {swatch_name} (chờ áp dụng)")
        } else if auto_on {
            format!("#{accent_rgb:06X} · Tự động theo nền")
        } else {
            format!("#{accent_rgb:06X} · {swatch_name}")
        };
        self.text_rgb(
            Rect(x + width - 538, 201, 224, 22),
            &hex_label,
            12,
            500,
            p.primary,
            DT_RIGHT,
        );

        // Title bar & window border accent card (y = 296, h = 56)
        let tb_card = Rect(x, 296, width, 56);
        self.surface_card(tb_card);
        let tb_sub = match panel.current(ThemeSetting::TitleBarAccent) {
            Some(customize_windows_core::theme::Value::Mode(Some(1))) => {
                "DWM\\ColorPrevalence · Đang bật màu nhấn trên thanh tiêu đề & viền cửa sổ."
            }
            Some(customize_windows_core::theme::Value::Mode(Some(0))) => {
                "DWM\\ColorPrevalence · Đang tắt (thanh tiêu đề dùng màu trung tính)."
            }
            _ => "DWM\\ColorPrevalence · Mặc định Windows (chưa thiết lập).",
        };
        self.draw_row_with_icon(
            tb_card,
            Icon::Sparkles,
            "Màu nhấn thanh tiêu đề & viền cửa sổ",
            Some(tb_sub),
            126,
            (
                panel.editable(ThemeSetting::TitleBarAccent) && unlocked,
                panel.current(ThemeSetting::TitleBarAccent)
                    == Some(customize_windows_core::theme::Value::Mode(Some(1))),
            ),
        );
        self.segmented_track(Rect(x + width - 116, 307, 102, 33));

        // Theme Pack Container (y = 360, h = 180)
        let pack_outer = Rect(x, 360, width, 180);
        self.low_card(pack_outer, 14);
        let pack_row = Rect(x + 14, 372, width - 28, 56);
        self.surface_card(pack_row);
        self.draw_row_with_icon(
            pack_row,
            Icon::ThemePack,
            "Gói chủ đề Windows (.theme)",
            Some("Áp đồng bộ Hình nền + Màu + Con trỏ từ một tệp .theme (không sửa âm thanh)."),
            154,
            (
                desktop.theme_pack.supported && !locks.lock_pack,
                desktop.theme_pack.active(),
            ),
        );

        // Selected file bar (y = 438, h = 44)
        let sel_bar = Rect(x + 14, 438, width - 28, 44);
        self.card_rgb(sel_bar, p.container, p.container, 10);
        let tag = if desktop.theme_pack.active() {
            "Đang áp dụng"
        } else {
            "Trạng thái gói"
        };
        self.pill_badge(
            Rect(sel_bar.0 + 10, sel_bar.1 + 11, 96, 22),
            tag,
            p.tonal,
            p.on_tonal,
        );
        self.label(
            Rect(sel_bar.0 + 116, sel_bar.1, sel_bar.2 - 348, sel_bar.3),
            &desktop.theme_pack.status_line(),
            12,
            500,
            p.ink,
        );

        // Cross-lock warning banner (y = 492, h = 40)
        self.info_banner(
            Rect(x + 14, 492, width - 28, 40),
            Icon::Info,
            "Lưu ý khóa chéo: Khi gói .theme đang hoạt động, các trang Hình nền, Màu lẻ và Con trỏ chuột tạm khóa cho tới khi khôi phục gói.",
            true,
        );

        let (msg, warn) = if !desktop.theme_pack.message.is_empty() {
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
        if !msg.is_empty() {
            self.label(
                Rect(x, 548, width, 18),
                &msg,
                11,
                500,
                if warn { p.amber } else { p.quiet },
            );
        }
    }

    fn icons(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        let panel = &desktop.icons;
        self.draw_page_header(
            x,
            width,
            "Biểu tượng ứng dụng, thư mục & hệ thống",
            "Đổi nhanh icon lối tắt (.lnk), thư mục hoặc biểu tượng hệ thống (This PC, Thùng rác, Mạng) với khôi phục an toàn.",
            None,
            148,
        );

        if !panel.system_tab {
            let entry = panel.selected_entry();
            // Before -> After Preview Hero Card (y = 148, h = 122)
            let hero = Rect(x, 148, width, 122);
            self.card_rgb(hero, p.container, p.outline_variant, 14);

            // Box 1: Hiện tại
            let b1 = Rect(x + 16, 162, 126, 94);
            self.card_rgb(b1, p.lowest, p.outline_variant, 12);
            self.card_rgb(Rect(b1.0 + 43, b1.1 + 10, 40, 40), p.high, p.high, 10);
            self.icon(Rect(b1.0 + 52, b1.1 + 19, 22, 22), Icon::Folder, p.quiet);
            self.text_rgb(
                Rect(b1.0 + 6, b1.1 + 54, b1.2 - 12, 16),
                "Hiện tại",
                11,
                600,
                p.ink,
                DT_CENTER,
            );
            let cur_sub = if panel.current.is_some() {
                entry.map_or("Mặc định Windows", super::icons::status_label)
            } else {
                "Chưa chọn mục"
            };
            self.text_rgb(
                Rect(b1.0 + 6, b1.1 + 71, b1.2 - 12, 14),
                cur_sub,
                10,
                400,
                p.quiet,
                DT_CENTER,
            );

            // Arrow
            self.icon(Rect(x + 150, 199, 20, 20), Icon::ChevronRight, p.quiet);

            // Box 2: Icon mới
            let b2 = Rect(x + 178, 162, 126, 94);
            self.thick_card_rgb(b2, color(p.lowest), color(p.primary), 2, 12);
            self.card_rgb(
                Rect(b2.0 + 43, b2.1 + 10, 40, 40),
                p.primary_container,
                p.primary_container,
                10,
            );
            self.icon(
                Rect(b2.0 + 52, b2.1 + 19, 22, 22),
                Icon::Icons,
                p.on_primary_container,
            );
            self.text_rgb(
                Rect(b2.0 + 6, b2.1 + 54, b2.2 - 12, 16),
                "Icon mới",
                11,
                600,
                p.ink,
                DT_CENTER,
            );
            let new_sub = panel
                .icon
                .as_ref()
                .and_then(|path| path.file_name())
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Chưa chọn .ico".into());
            self.text_rgb(
                Rect(b2.0 + 6, b2.1 + 71, b2.2 - 12, 14),
                &new_sub,
                10,
                400,
                p.primary,
                DT_CENTER,
            );

            // Right metadata inside hero
            let rx = x + 320;
            let rw = (width - 336).max(200);
            let sel_title = panel.current.as_ref().map_or_else(
                || "Chưa chọn lối tắt (.lnk) hoặc thư mục cục bộ".into(),
                |item| format!("Mục đang chọn: {}", item.path.display()),
            );
            self.label(Rect(rx, 164, rw, 20), &sel_title, 13, 600, p.ink);
            let src_sub = panel
                .icon
                .as_ref()
                .or_else(|| entry.map(|e| &e.icon))
                .map_or_else(
                    || {
                        "Chọn lối tắt (.lnk) hoặc thư mục, sau đó chọn tệp .ico để áp dụng an toàn."
                            .into()
                    },
                    |path| format!("Tệp nguồn: {}", path.display()),
                );
            self.label(Rect(rx, 188, rw, 16), &src_sub, 11, 400, p.quiet);

            // Section: Thư viện .ico đã nhập
            self.label(
                Rect(x, 282, width, 19),
                &format!(
                    "Thư viện .ico đã nhập ({} tệp · Chọn nhanh 1 chạm)",
                    panel.imported.len()
                ),
                13,
                600,
                p.ink,
            );
            if panel.imported.is_empty() {
                let empty_lib = Rect(x, 308, width, 68);
                self.low_card(empty_lib, 12);
                self.label(
                    Rect(x + 16, 308, width - 32, 68),
                    "Chưa nhập bộ .ico nào. Bấm \"Nhập thêm .ico\" ở góc trên để thêm thư mục icon vào thư viện nhanh.",
                    12,
                    400,
                    p.quiet,
                );
            }

            // Section: Mục đã tùy biến
            self.label(
                Rect(x, 388, width, 19),
                &format!("Mục đã tùy biến ({} mục đang lưu mốc)", panel.rows.len()),
                13,
                600,
                p.ink,
            );
            if panel.rows.is_empty() {
                let empty_rows = Rect(x, 414, width, 54);
                self.low_card(empty_rows, 12);
                self.label(
                    Rect(x + 16, 414, width - 32, 54),
                    "Chưa có lối tắt hoặc thư mục nào được tùy biến biểu tượng.",
                    12,
                    400,
                    p.quiet,
                );
            } else {
                for (idx, row) in panel.rows.iter().take(2).enumerate() {
                    let ry = 414 + idx as i32 * 58;
                    let r = Rect(x, ry, width, 52);
                    self.surface_card(r);
                    let icon_name = row
                        .icon
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let sub = format!("{} · {}", icon_name, super::icons::status_label(row));
                    self.draw_row_with_icon(
                        r,
                        if row.item.kind == customize_windows_core::icons::Kind::Folder {
                            Icon::Folder
                        } else {
                            Icon::Icons
                        },
                        &row.item.path.display().to_string(),
                        Some(&sub),
                        110,
                        (panel.enabled(), false),
                    );
                }
            }
        } else {
            // System Icons (HKCU CLSID DefaultIcon)
            let sys = panel.selected_system;
            let entry = panel.selected_system_entry();
            let status_txt = entry.map_or("Mặc định Windows", |e| {
                super::icons::system_status_label(e.status)
            });

            // Selected system icon detail card (y = 242, h = 92)
            let detail_card = Rect(x, 242, width, 92);
            self.surface_card(detail_card);
            self.label(
                Rect(x + 16, 254, width - 176, 20),
                &format!("{}  ·  {}", sys.label(), status_txt),
                13,
                600,
                p.ink,
            );
            let current_val = entry
                .and_then(|e| e.current.as_deref())
                .unwrap_or("(Chưa thiết lập — Windows dùng mặc định)");
            self.label(
                Rect(x + 16, 278, width - 176, 16),
                &format!("DefaultIcon hiện tại: {current_val}"),
                11,
                400,
                p.quiet,
            );
            let chosen_ico = panel.icon.as_ref().map_or_else(
                || format!("HKCU\\...\\CLSID\\{}\\DefaultIcon", sys.clsid()),
                |path| format!("Tệp .ico sẽ áp dụng: {}", path.display()),
            );
            self.label(
                Rect(x + 16, 300, width - 176, 18),
                &chosen_ico,
                11,
                500,
                if panel.icon.is_some() {
                    p.primary
                } else {
                    p.quiet
                },
            );

            // Imported .ico quick grid (y = 348..442)
            self.label(
                Rect(x, 348, width, 19),
                &format!(
                    "Thư viện .ico đã nhập ({} tệp · Chọn nhanh 1 chạm)",
                    panel.imported.len()
                ),
                13,
                600,
                p.ink,
            );
            if panel.imported.is_empty() {
                let empty_lib = Rect(x, 374, width, 68);
                self.low_card(empty_lib, 12);
                self.label(
                    Rect(x + 16, 374, width - 32, 68),
                    "Chọn tệp .ico ở trên hoặc bấm \"Nhập thêm .ico\" để chọn nhanh cho This PC, Thùng rác, Mạng, Thư mục người dùng.",
                    12,
                    400,
                    p.quiet,
                );
            }

            self.info_banner(
                Rect(x, 456, width, 42),
                Icon::Info,
                "Lưu mốc CWSI1 (giữ nguyên REG_EXPAND_SZ / trạng thái chưa thiết lập) trước khi ghi HKCU CLSID DefaultIcon và gọi SHChangeNotify.",
                false,
            );
        }

        if !panel.detail.is_empty() {
            self.wrap_label(
                Rect(x, 536, width, 54),
                &panel.detail,
                11,
                500,
                if panel.failed { p.amber } else { p.quiet },
            );
        }
    }

    fn cursors(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        let panel = &desktop.cursors;
        self.draw_page_header(
            x,
            width,
            "Con trỏ chuột",
            "Chọn bộ con trỏ Windows sẵn có hoặc gán tệp .cur / .ani riêng cho từng vai trò trong 17 con trỏ hệ thống.",
            None,
            210,
        );

        self.label(
            Rect(x, 118, width, 19),
            "Xem trước trực quan 6 vai trò phổ biến (Bấm thẻ để chọn vai trò nhanh)",
            13,
            600,
            p.ink,
        );

        // Editor container (y = 256, h = 196)
        let editor = Rect(x, 256, width, 196);
        self.low_card(editor, 14);

        // Row 1 inside editor: Role selector
        let role_idx = CursorRole::ALL
            .iter()
            .position(|&r| r == panel.selected_role)
            .map_or(1, |i| i + 1);
        let r1 = Rect(x + 14, 268, width - 28, 56);
        self.surface_card(r1);
        self.draw_row_with_icon(
            r1,
            Icon::Cursor,
            &format!("Vai trò đang chỉnh ({role_idx} / 17 vai trò hệ thống)"),
            Some("Chọn vai trò bất kỳ trong Registry HKCU\\Control Panel\\Cursors."),
            218,
            (panel.supported, false),
        );

        // Row 2 inside editor: File path
        let r2 = Rect(x + 14, 334, width - 28, 56);
        self.surface_card(r2);
        self.draw_row_with_icon(
            r2,
            Icon::Folder,
            "Tệp con trỏ (.cur hoặc .ani)",
            Some(&panel.selected_role_path()),
            126,
            (panel.supported, false),
        );

        let custom = panel.shown().map_or(0, |s| s.custom_count());
        let summary = format!(
            "{custom} vai trò đã gán tệp tùy chỉnh · {} vai trò dùng mặc định Windows.",
            17usize.saturating_sub(custom)
        );
        self.label(
            Rect(x + 16, 404, width - 246, 32),
            &summary,
            12,
            400,
            p.quiet,
        );

        // Info banner (y = 464, h = 40)
        self.info_banner(
            Rect(x, 464, width, 40),
            Icon::Info,
            "Lưu ý hệ thống: Đã kiểm tra định dạng .cur/.ani trước khi ghi. Một số ứng dụng đang mở có thể giữ cache con trỏ cũ tới khi mở lại.",
            false,
        );

        let (status, warn) = if panel.busy() {
            ("Đang đọc hoặc ghi con trỏ chuột…", false)
        } else if desktop.locks().lock_individuals {
            (
                "Đang dùng gói chủ đề .theme. Khôi phục gói ở trang Chủ đề Windows trước khi sửa con trỏ.",
                true,
            )
        } else if !panel.message.is_empty() {
            (panel.message.as_str(), panel.failed)
        } else {
            ("", false)
        };
        if !status.is_empty() {
            self.wrap_label(
                Rect(x, 512, width, 54),
                status,
                11,
                500,
                if warn { p.amber } else { p.quiet },
            );
        }
    }

    fn widgets(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        self.draw_page_header(
            x,
            width,
            "Widget & Chế độ Desktop",
            "Bật thanh AppBar 3 cụm nổi và đồng hồ desktop gọn nhẹ — không thay thế shell Explorer mặc định.",
            Some(("Áp dụng tức thì", p.primary_container, p.on_primary_container)),
            126,
        );

        // Live Preview Banner (y = 118, h = 152)
        let banner = Rect(x, 118, width, 152);
        self.card_rgb(banner, p.lowest, p.outline_variant, 16);
        self.draw_wallpaper_thumbnail(
            Rect(banner.0 + 1, banner.1 + 1, banner.2 - 2, banner.3 - 2),
            desktop,
            15,
        );

        let (hhmm, short_date, long_date) = local_clock_strings();
        // 3 floating AppBar pills at top
        self.card_rgb(
            Rect(banner.0 + 16, banner.1 + 10, 188, 26),
            p.lowest,
            p.outline_variant,
            13,
        );
        self.icon(
            Rect(banner.0 + 26, banner.1 + 16, 14, 14),
            Icon::Start,
            p.ink,
        );
        self.icon(
            Rect(banner.0 + 46, banner.1 + 16, 14, 14),
            Icon::Search,
            p.ink,
        );
        self.label(
            Rect(banner.0 + 66, banner.1 + 10, 130, 26),
            "·  Trình phát Windows",
            11,
            500,
            p.ink,
        );

        let center_pill = Rect(banner.0 + (banner.2 - 140) / 2, banner.1 + 10, 140, 26);
        self.card_rgb(center_pill, p.lowest, p.primary, 13);
        self.text_rgb(center_pill, &short_date, 11, 600, p.ink, DT_CENTER);

        let right_pill = Rect(banner.0 + banner.2 - 166, banner.1 + 10, 150, 26);
        self.card_rgb(right_pill, p.lowest, p.outline_variant, 13);
        self.text_rgb(right_pill, "Điều khiển nhanh", 11, 500, p.ink, DT_CENTER);

        // Live preview of Desktop Clock reflecting corner, font_scale, and show_date
        let clk_cfg = desktop.clock_config;
        let (clk_w, clk_h, time_sz, date_sz) = match clk_cfg.font_scale {
            ClockScale::Small => (136, if clk_cfg.show_date { 54 } else { 38 }, 20, 10),
            ClockScale::Medium => (166, if clk_cfg.show_date { 66 } else { 46 }, 26, 11),
            ClockScale::Large => (200, if clk_cfg.show_date { 78 } else { 54 }, 32, 12),
        };
        let clk_x = match clk_cfg.corner {
            ClockCorner::TopLeft | ClockCorner::BottomLeft => banner.0 + 18,
            ClockCorner::TopRight | ClockCorner::BottomRight => banner.0 + banner.2 - clk_w - 18,
        };
        let clk_y = match clk_cfg.corner {
            ClockCorner::TopLeft | ClockCorner::TopRight => banner.1 + 44,
            ClockCorner::BottomLeft | ClockCorner::BottomRight => banner.1 + banner.3 - clk_h - 12,
        };
        let clk = Rect(clk_x, clk_y, clk_w, clk_h);
        self.card_rgb(clk, p.lowest, p.primary, 12);
        let time_h = if clk_cfg.show_date {
            clk.3 - 24
        } else {
            clk.3 - 8
        };
        self.label(
            Rect(clk.0 + 14, clk.1 + 4, clk.2 - 28, time_h),
            &hhmm,
            time_sz,
            700,
            p.ink,
        );
        if clk_cfg.show_date {
            self.label(
                Rect(clk.0 + 14, clk.1 + clk.3 - 20, clk.2 - 28, 16),
                &long_date,
                date_sz,
                500,
                p.primary,
            );
        }

        // Clock Customization Card (y = 398, h = 98)
        let custom_card = Rect(x, 398, width, 98);
        self.surface_card(custom_card);
        self.label(
            Rect(x + 16, 410, 260, 27),
            "Vị trí đồng hồ trên vùng làm việc:",
            12,
            600,
            p.ink,
        );
        self.segmented_track(Rect(x + width - 360, 407, 346, 33));
        self.label(
            Rect(x + 16, 454, 100, 27),
            "Cỡ chữ đồng hồ:",
            12,
            600,
            p.ink,
        );
        self.segmented_track(Rect(x + 120, 451, 196, 33));
        self.label(
            Rect(x + width - 294, 454, 110, 27),
            "Hiển thị ngày:",
            12,
            600,
            p.ink,
        );
        self.segmented_track(Rect(x + width - 182, 451, 168, 33));

        // 3 metric cards at bottom (y = 504, h = 66)
        let card_w = (width - 24) / 3;
        for (idx, (k, v, sub)) in [
            ("RAM phát sinh", "~2,1 MiB", "Tái dùng Win32 + GDI+"),
            (
                "Chu kỳ làm mới",
                "Sự kiện / đầu phút",
                "Không polling CPU khi chờ",
            ),
            (
                "Vị trí đồng hồ",
                clk_cfg.corner.label(),
                if clk_cfg.show_date {
                    "Cỡ chữ & ngày lưu tự động"
                } else {
                    "Chế độ gọn chỉ hiện giờ"
                },
            ),
        ]
        .into_iter()
        .enumerate()
        {
            let cx = x + idx as i32 * (card_w + 12);
            self.low_card(Rect(cx, 504, card_w, 66), 12);
            self.label(Rect(cx + 14, 511, card_w - 28, 15), k, 11, 500, p.quiet);
            self.label(Rect(cx + 14, 527, card_w - 28, 20), v, 14, 700, p.primary);
            self.label(Rect(cx + 14, 548, card_w - 28, 14), sub, 10, 400, p.quiet);
        }

        if let Some(error) = desktop.clock_error.as_deref() {
            self.label(Rect(x, 576, width, 18), error, 11, 500, p.amber);
        }
    }

    fn profiles(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        let panel = &desktop.profiles;
        let badge = panel
            .active_profile_name
            .as_deref()
            .map(|name| format!("Đang dùng: {name}"))
            .unwrap_or_else(|| format!("{} hồ sơ cục bộ", panel.profiles.len()));
        self.draw_page_header(
            x,
            width,
            "Hồ sơ cấu hình cá nhân (Profiles)",
            "Lưu nhanh bộ thiết lập cục bộ (Taskbar, Explorer, Start, Chủ đề, Cửa sổ, Đồng hồ) và chuyển đổi an toàn 1 chạm.",
            Some((&badge, p.primary_container, p.on_primary_container)),
            168,
        );

        // Top save-new card (y = 122, h = 58)
        let top_card = Rect(x, 122, width, 58);
        self.surface_card(top_card);
        let edit_frame = Rect(x + 14, 136, (width - 176).max(190), 30);
        self.card_rgb(edit_frame, p.high, p.outline_variant, 8);

        // Section: Saved profiles grid (y = 188..362)
        self.label(
            Rect(x, 188, width - 130, 20),
            &format!("Danh sách hồ sơ đã lưu ({}/24)", panel.profiles.len()),
            13,
            600,
            p.ink,
        );
        if panel.profiles.is_empty() {
            let empty = Rect(x, 216, width, 136);
            self.low_card(empty, 12);
            self.label(
                Rect(x + 16, 250, width - 32, 22),
                "Chưa có hồ sơ cá nhân nào được lưu.",
                13,
                600,
                p.ink,
            );
            self.label(
                Rect(x + 16, 276, width - 32, 20),
                "Nhập tên hồ sơ ở ô trên (vd: Làm việc, Tập trung) rồi bấm \"Lưu hồ sơ mới\" để chụp nhanh cấu hình hiện tại.",
                12,
                400,
                p.quiet,
            );
        }

        // Selected profile detail card (y = 374, h = 112)
        let detail = Rect(x, 374, width, 112);
        self.surface_card(detail);
        if let Some(prof) = panel.selected_profile() {
            self.label(
                Rect(x + 16, 386, width - 32, 22),
                &format!(
                    "Hồ sơ đang chọn: {}  ·  Lưu lúc {}",
                    prof.name, prof.updated_at
                ),
                13,
                600,
                p.ink,
            );
            self.label(
                Rect(x + 16, 412, width - 32, 18),
                &prof.summary(),
                12,
                500,
                p.primary,
            );
            let wm_note = format!(
                "Quản lý cửa sổ: {} ({}%, lề {}px, {} ngoại lệ)  ·  Đồng hồ: {} ({})",
                if prof.window_manager.auto_resize_center {
                    "Tự căn giữa Bật"
                } else {
                    "Tự căn giữa Tắt"
                },
                prof.window_manager.width_percent,
                prof.window_manager.gap_px,
                prof.window_manager.exceptions.len(),
                prof.clock.corner.label(),
                prof.clock.font_scale.label(),
            );
            self.label(
                Rect(x + 16, 444, width - 292, 18),
                &wm_note,
                11,
                400,
                p.quiet,
            );
        } else {
            self.label(
                Rect(x + 16, 418, width - 32, 22),
                "Chọn một hồ sơ ở trên để xem chi tiết, cập nhật hoặc áp dụng.",
                12,
                400,
                p.quiet,
            );
        }

        // Safety info banner (y = 496, h = 40)
        self.info_banner(
            Rect(x, 496, width, 40),
            Icon::Shield,
            "Chuyển hồ sơ đi qua giao dịch lưu mốc của từng mô-đun (CWT2/CWE1/CWS1/CWH2) nên luôn hoàn tác được trong Khôi phục an toàn.",
            false,
        );

        if !panel.message.is_empty() {
            self.label(
                Rect(x, 544, width, 18),
                &panel.message,
                11,
                500,
                if panel.failed { p.amber } else { p.primary },
            );
        }
    }

    fn appearance(&self, desktop: &Desktop, x: i32, width: i32, dc: HDC, viewport: &Viewport) {
        let p = self.palette;
        let ver_badge = format!("v{} · x64 Native Rust", env!("CARGO_PKG_VERSION"));
        self.draw_page_header(
            x,
            width,
            "Cài đặt ứng dụng & Chạy nền",
            "Tùy chỉnh giao diện Material 3 của cửa sổ, độ mờ cửa sổ, hành vi khay hệ thống và theo dõi tài nguyên.",
            Some((&ver_badge, p.tonal, p.on_tonal)),
            168,
        );

        self.label(Rect(x, 118, width, 19), "Giao diện cửa sổ", 13, 600, p.ink);

        // Row 1: Chủ đề ứng dụng (y = 144, h = 60)
        let row1 = Rect(x, 144, width, 60);
        self.surface_card(row1);
        self.draw_row_with_icon(
            row1,
            if desktop.dark { Icon::Moon } else { Icon::Sun },
            "Chủ đề ứng dụng (Material 3)",
            Some("Tự đổi theo hệ thống hoặc chọn cố định Sáng / Tối (tự theo màu hệ thống khi Tương phản cao)."),
            262,
            (true, false),
        );
        self.segmented_track(Rect(x + width - 250, 157, 236, 33));

        // Row 2: Độ mờ cửa sổ (y = 214, h = 60)
        let row2 = Rect(x, 214, width, 60);
        self.surface_card(row2);
        self.draw_row_with_icon(
            row2,
            Icon::Opacity,
            "Độ mờ cửa sổ (20% – 100%)",
            Some("Điều chỉnh độ trong suốt toàn cửa sổ qua alpha Windows, chỉ vẽ lại vùng thanh trượt."),
            344,
            (true, false),
        );
        draw_opacity(desktop, dc, viewport);

        self.label(
            Rect(x, 288, width, 19),
            "Vòng đời chạy nền & Khay hệ thống",
            13,
            600,
            p.ink,
        );

        // Row 3: Khi nhấn nút đóng (y = 314, h = 60)
        let row3 = Rect(x, 314, width, 60);
        self.surface_card(row3);
        self.draw_row_with_icon(
            row3,
            Icon::EyeOff,
            "Khi nhấn nút đóng cửa sổ (×)",
            Some("Thu về khay để giữ Quản lý cửa sổ & Chế độ Desktop với mức RAM tối thiểu."),
            224,
            (true, false),
        );
        self.segmented_track(Rect(x + width - 210, 327, 196, 33));

        // Resource Telemetry Card (y = 388, h = 86)
        let res = Rect(x, 388, width, 86);
        self.low_card(res, 14);
        self.label(
            Rect(x + 16, 400, width - 190, 18),
            "Tài nguyên khi chạy nền (Chuẩn Native Win32 · GetMessageW)",
            13,
            600,
            p.ink,
        );
        let ram = desktop.ram_mib;
        let tray_state = if desktop.tray {
            "Đã đăng ký (v4)"
        } else {
            "Chưa đăng ký"
        };
        let build_info = desktop.build.map_or_else(
            || "Windows 11 x64".into(),
            |b| format!("Build {}.{}", b.build, b.revision),
        );
        let metric_line = format!(
            "RAM tiến trình: {ram:.1} MiB / Mốc 15 MiB  ·  Khay hệ thống: {tray_state}  ·  {build_info}"
        );
        self.label(
            Rect(x + 16, 422, width - 190, 16),
            &metric_line,
            11,
            400,
            p.quiet,
        );

        // Progress bar (w = 500 or clamped)
        let bar_w = (width - 210).clamp(160, 520);
        let bar_rect = Rect(x + 16, 448, bar_w, 8);
        self.card_rgb(bar_rect, p.highest, p.highest, 4);
        let ratio = (ram / 15.0).clamp(0.05, 1.0);
        let fill_w = ((f64::from(bar_w) * ratio).round() as i32).max(12);
        let bar_color = if ram > 15.0 { p.amber } else { p.primary };
        self.card_rgb(Rect(x + 16, 448, fill_w, 8), bar_color, bar_color, 4);

        if let Some(error) = &desktop.appearance_error {
            self.label(Rect(x, 484, width, 18), error, 12, 500, p.amber);
        }
    }

    fn restore(&self, desktop: &Desktop, x: i32, width: i32, footer_y: i32) {
        let p = self.palette;
        let total = total_restore_count(desktop);
        let badge = format!("{total} mốc sẵn sàng khôi phục");
        self.draw_page_header(
            x,
            width,
            "Trung tâm Khôi phục an toàn",
            "So sánh giá trị Trước và Hiện tại — khôi phục từng mô-đun hoặc hoàn tác toàn bộ chỉ bằng 1 chạm.",
            Some((&badge, p.primary_container, p.on_primary_container)),
            196,
        );

        let all_rows = collect_restore_rows(desktop);
        let filtered: Vec<_> = all_rows
            .into_iter()
            .filter(|row| match desktop.restore_filter {
                RestoreFilter::All => true,
                other => row.module == other,
            })
            .collect();

        // Table header (y = 158, h = 36)
        self.card_rgb(Rect(x, 158, width, 36), p.low, p.low, 12);
        self.fill_rgb(Rect(x, 182, width, 12), p.low);
        let c1 = 16;
        let c2 = (width * 35 / 100).max(240);
        let c3 = (width * 56 / 100).max(420);
        let c4 = (width * 79 / 100).max(600);
        for (col, title, col_w) in [
            (c1, "CÀI ĐẶT & MÔ-ĐUN", c2 - c1 - 10),
            (c2, "GIÁ TRỊ HIỆN TẠI", c3 - c2 - 10),
            (c3, "TRƯỚC KHI ÁP DỤNG", c4 - c3 - 10),
            (c4, "TRẠNG THÁI", width - c4 - 16),
        ] {
            self.label(Rect(x + col, 158, col_w, 36), title, 11, 600, p.quiet);
        }

        let table_bottom = if filtered.is_empty() {
            self.card_rgb(Rect(x, TABLE_TOP, width, 54), p.container, p.container, 12);
            self.fill_rgb(Rect(x, TABLE_TOP, width, 12), p.container);
            self.label(
                Rect(x + c1, TABLE_TOP, width - 32, 54),
                "Chưa có mốc khôi phục nào trong nhóm này. Mốc sẽ tự động được tạo trước lần ghi đầu tiên.",
                12,
                400,
                p.quiet,
            );
            TABLE_TOP + 54
        } else {
            let (row_h, visible_len, hidden) = restore_table_fit(filtered.len(), footer_y);
            for (index, row) in filtered.into_iter().take(visible_len).enumerate() {
                let y = TABLE_TOP + index as i32 * (row_h + ROW_GAP);
                let is_last = hidden == 0 && index + 1 == visible_len;
                if is_last {
                    self.card_rgb(Rect(x, y, width, row_h), p.container, p.container, 12);
                    self.fill_rgb(Rect(x, y, width, 12), p.container);
                } else {
                    self.fill_rgb(Rect(x, y, width, row_h), p.container);
                }
                self.label(
                    Rect(x + c1, y, c2 - c1 - 10, row_h),
                    &row.name,
                    12,
                    600,
                    p.ink,
                );
                self.label(
                    Rect(x + c2, y, c3 - c2 - 10, row_h),
                    &row.current,
                    12,
                    400,
                    p.primary,
                );
                self.label(
                    Rect(x + c3, y, c4 - c3 - 10, row_h),
                    &row.original,
                    12,
                    400,
                    p.ink,
                );
                let (bf, bi) = if row.warning {
                    (p.tertiary_container, p.on_tertiary_container)
                } else {
                    (p.tonal, p.on_tonal)
                };
                self.pill_badge(
                    Rect(
                        x + c4,
                        y + (row_h - 22) / 2,
                        (width - c4 - 18).clamp(84, 124),
                        22,
                    ),
                    row.status,
                    bf,
                    bi,
                );
            }
            let mut bottom = TABLE_TOP + visible_len as i32 * (row_h + ROW_GAP);
            if hidden > 0 {
                // The badge above counts every record, so the remainder is named
                // instead of dropped. The module filter narrows the list to fit.
                self.card_rgb(Rect(x, bottom, width, row_h), p.container, p.container, 12);
                self.fill_rgb(Rect(x, bottom, width, 12), p.container);
                self.label(
                    Rect(x + c1, bottom, width - 32, row_h),
                    &format!("Còn {hidden} mốc nữa — lọc theo mô-đun ở trên để xem hết."),
                    12,
                    600,
                    p.primary,
                );
                bottom += row_h + ROW_GAP;
            }
            bottom
        };

        // Bottom info card: CWT2 / LocalAppData, pushed below a tall table.
        let info = Rect(x, table_bottom.max(446), width, INFO_HEIGHT);
        if info.1 + INFO_HEIGHT <= footer_y - 8 {
            self.low_card(info, 12);
            self.draw_row_with_icon(
                info,
                Icon::Shield,
                "Định dạng mốc khôi phục bảo toàn trạng thái gốc (CWT2 · LocalAppData)",
                Some("Tự phân biệt khóa chưa thiết lập để xóa sạch giá trị Registry ứng dụng đã tạo khi khôi phục."),
                154,
                (true, false),
            );
        }
    }

    fn search_page(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        let rail_pill = if desktop.collapsed {
            "Thanh bên: 64 DIP"
        } else {
            "Phím tắt: Ctrl+K"
        };
        self.draw_page_header(
            x,
            width,
            "Tìm kiếm cài đặt tức thì (Ctrl+K)",
            "Học từ PowerToys Run & Windows 11 Settings: Tìm theo tiếng Việt (có dấu hoặc không dấu) và gạt công tắc ngay tại chỗ.",
            Some((rail_pill, p.primary_container, p.on_primary_container)),
            148,
        );

        // Main command palette card (y = 122, h = 398)
        let box_rect = Rect(x, 122, width, 398);
        self.thick_card_rgb(box_rect, color(p.container), color(p.primary), 2, 16);

        // Top search bar inside palette (h = 50)
        self.card_rgb(Rect(x + 2, 124, width - 4, 50), p.high, p.high, 14);
        self.fill_rgb(Rect(x + 2, 158, width - 4, 16), p.high);
        self.icon(Rect(x + 18, 139, 20, 20), Icon::Search, p.primary);

        let count = desktop.search_results.len();
        self.pill_badge(
            Rect(x + width - 178, 138, 114, 22),
            &format!("{count} kết quả khớp"),
            p.primary_container,
            p.on_primary_container,
        );
        self.card_rgb(Rect(x + width - 54, 137, 38, 24), p.highest, p.highest, 6);
        self.text_rgb(
            Rect(x + width - 54, 137, 38, 24),
            "Esc",
            11,
            600,
            p.quiet,
            DT_CENTER,
        );

        if count == 0 {
            self.text_rgb(
                Rect(x + 16, 200, width - 32, 60),
                "Không tìm thấy cài đặt khớp từ khóa. Thử \"tự ẩn\", \"hình nền\", \"căn giữa\", \"con trỏ\"…",
                13,
                400,
                p.quiet,
                DT_CENTER,
            );
        }

        // Bottom hint strip inside palette (y = 486, h = 32)
        self.card_rgb(Rect(x + 2, 486, width - 4, 32), p.lowest, p.lowest, 14);
        self.fill_rgb(Rect(x + 2, 486, width - 4, 12), p.lowest);
        self.label(
            Rect(x + 18, 486, 156, 32),
            "↑ ↓  Di chuyển kết quả",
            11,
            500,
            p.quiet,
        );
        self.label(
            Rect(x + 182, 486, 178, 32),
            "Enter  Áp dụng / Mở trang",
            11,
            600,
            p.primary,
        );
        self.label(
            Rect(x + 372, 486, 140, 32),
            "Esc  Đóng tìm kiếm",
            11,
            500,
            p.quiet,
        );
    }
}

const TABLE_TOP: i32 = 196;
const ROW_GAP: i32 = 2;
const INFO_HEIGHT: i32 = 58;
const ROW_H_MAX: i32 = 44;
const ROW_H_MIN: i32 = 34;

/// Fits the restore table between its header and the footer bar. Rows shrink
/// toward `ROW_H_MIN` before any record is dropped; the remainder, if the list
/// still does not fit, is reported so the page can name it instead of hiding it.
/// Returns the row height, how many records to draw, and how many are left.
fn restore_table_fit(count: usize, footer_y: i32) -> (i32, usize, usize) {
    let span = (footer_y - 12 - TABLE_TOP).max(ROW_H_MIN + ROW_GAP);
    let count = count.max(1) as i32;
    let row_h = (span / count - ROW_GAP).clamp(ROW_H_MIN, ROW_H_MAX);
    let capacity = (span / (row_h + ROW_GAP)).max(1);
    if count <= capacity {
        (row_h, count as usize, 0)
    } else {
        (
            row_h,
            (capacity - 1) as usize,
            (count - capacity + 1) as usize,
        )
    }
}

struct RestoreRow {
    module: RestoreFilter,
    name: String,
    current: String,
    original: String,
    status: &'static str,
    warning: bool,
}

fn collect_restore_rows(desktop: &Desktop) -> Vec<RestoreRow> {
    let mut rows = Vec::new();
    for setting in Setting::ALL {
        if let Some((record, current)) = desktop.taskbar.saved(setting) {
            let (status, warning) = match current {
                None => ("Không dùng được", true),
                Some(value) if value == record.original => ("Đã về gốc", false),
                Some(value) if conflicts(record, value) => ("Xung đột", true),
                Some(_) if record.pending => ("Chờ kiểm tra", true),
                Some(_) => ("Sẵn sàng", false),
            };
            rows.push(RestoreRow {
                module: RestoreFilter::Taskbar,
                name: format!("Taskbar · {}", label(setting)),
                current: value_label(setting, current),
                original: value_label(setting, Some(record.original)),
                status,
                warning,
            });
        }
    }
    if desktop.fast.can_restore() {
        rows.push(RestoreRow {
            module: RestoreFilter::Taskbar,
            name: "Taskbar · Hiện nhanh".into(),
            current: if desktop.fast.running() {
                "Đang bật"
            } else {
                "Đang xử lý…"
            }
            .into(),
            original: "Tắt".into(),
            status: "Sẵn sàng",
            warning: false,
        });
    }
    if desktop.switch_event.is_some() {
        rows.push(RestoreRow {
            module: RestoreFilter::Taskbar,
            name: "Taskbar · Hiện sau Alt+Tab".into(),
            current: "Đang bật".into(),
            original: "Tắt".into(),
            status: "Sẵn sàng",
            warning: false,
        });
    }
    for setting in ExplorerSetting::ALL {
        if desktop.explorer.row(setting).is_some_and(|r| r.restore) {
            let conflict = desktop.explorer.row(setting).is_some_and(|r| r.conflict);
            rows.push(RestoreRow {
                module: RestoreFilter::Explorer,
                name: format!("Explorer · {}", setting.label()),
                current: if desktop.explorer.switch_on(setting) {
                    "Bật"
                } else {
                    "Tắt"
                }
                .into(),
                original: "Mốc đã lưu".into(),
                status: if conflict {
                    "Xung đột"
                } else {
                    "Sẵn sàng"
                },
                warning: conflict,
            });
        }
    }
    for setting in StartSetting::ALL {
        if desktop.start.row(setting).is_some_and(|r| r.restore) {
            let conflict = desktop.start.row(setting).is_some_and(|r| r.conflict);
            rows.push(RestoreRow {
                module: RestoreFilter::Start,
                name: format!("Start · {}", setting.label()),
                current: match desktop.start.shown(setting) {
                    Some(StartValue::On) => "Bật".into(),
                    Some(StartValue::Off) => "Tắt".into(),
                    Some(StartValue::Number(1)) => "Nhiều ghim".into(),
                    Some(StartValue::Number(2)) => "Nhiều đề xuất".into(),
                    _ => "Mặc định".into(),
                },
                original: "Mốc đã lưu".into(),
                status: if conflict {
                    "Xung đột"
                } else {
                    "Sẵn sàng"
                },
                warning: conflict,
            });
        }
    }
    if desktop.wallpaper.restore_available() {
        let name = active_wallpaper_path(desktop)
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| "Đang tùy biến".into());
        rows.push(RestoreRow {
            module: RestoreFilter::Wallpaper,
            name: "Hình nền · Màn hình chính".into(),
            current: name,
            original: "Mốc hình nền gốc".into(),
            status: "Sẵn sàng",
            warning: false,
        });
    }
    for setting in desktop.theme.restorable_settings() {
        let conflict = desktop.theme.row(setting).is_some_and(|r| r.conflict);
        rows.push(RestoreRow {
            module: RestoreFilter::Theme,
            name: format!("Chủ đề · {}", setting.label()),
            current: "Đã tùy biến".into(),
            original: "Mốc chủ đề gốc".into(),
            status: if conflict {
                "Xung đột"
            } else {
                "Sẵn sàng"
            },
            warning: conflict,
        });
    }
    if desktop.theme_pack.active() {
        rows.push(RestoreRow {
            module: RestoreFilter::Theme,
            name: "Chủ đề · Gói .theme".into(),
            current: desktop
                .theme_pack
                .view
                .as_ref()
                .and_then(|v| v.active_name.clone())
                .unwrap_or_else(|| "Đang bật".into()),
            original: "Chủ đề gốc".into(),
            status: "Đang khóa lẻ",
            warning: true,
        });
    }
    for entry in &desktop.icons.rows {
        let name = entry
            .item
            .path
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_else(|| entry.item.path.display().to_string());
        rows.push(RestoreRow {
            module: RestoreFilter::Icons,
            name: format!("Biểu tượng · {name}"),
            current: super::icons::status_label(entry).into(),
            original: "Mốc biểu tượng gốc".into(),
            status: super::icons::status_label(entry),
            warning: matches!(
                entry.status,
                crate::windows::icons::Status::Conflict | crate::windows::icons::Status::Pending
            ),
        });
    }
    for entry in desktop.icons.system_rows.iter().filter(|e| e.can_restore) {
        let status = super::icons::system_status_label(entry.status);
        rows.push(RestoreRow {
            module: RestoreFilter::Icons,
            name: format!("Hệ thống · {}", entry.icon.label()),
            current: entry
                .current
                .clone()
                .unwrap_or_else(|| "Mặc định Windows".into()),
            original: "Mốc DefaultIcon gốc".into(),
            status,
            warning: matches!(
                entry.status,
                crate::windows::icons::SystemStatus::Conflict
                    | crate::windows::icons::SystemStatus::Pending
            ),
        });
    }
    if desktop.cursors.view.as_ref().is_some_and(|v| v.restore) {
        let conflict = desktop.cursors.view.as_ref().is_some_and(|v| v.conflict);
        rows.push(RestoreRow {
            module: RestoreFilter::Cursors,
            name: "Con trỏ chuột · 17 vai trò".into(),
            current: desktop.cursors.scheme_label(),
            original: "cursors-restore-v1.bin".into(),
            status: if conflict {
                "Xung đột"
            } else {
                "Sẵn sàng"
            },
            warning: conflict,
        });
    }
    rows
}

fn active_wallpaper_path(desktop: &Desktop) -> Option<&Path> {
    let panel = &desktop.wallpaper;
    let view = panel.view.as_ref();
    match (&panel.changes.source, view.map(|v| &v.state.source)) {
        (Some(SourceChoice::Picture { path, .. }), _) => Some(path.as_path()),
        (Some(SourceChoice::Slideshow(slide)), _) => slide.items.first().map(PathBuf::as_path),
        (None, Some(Source::Slideshow(slide))) => slide.items.first().map(PathBuf::as_path),
        (None, Some(Source::Pictures(pictures))) => panel
            .monitor
            .as_ref()
            .and_then(|id| pictures.get(id))
            .or_else(|| pictures.values().next())
            .map(PathBuf::as_path),
        _ => None,
    }
}

pub(super) fn opacity_bounds(desktop: &Desktop, viewport: &Viewport) -> RECT {
    Rect(
        desktop.slider_x(viewport) - 10,
        SLIDER_Y - 14,
        SLIDER_WIDTH + 114,
        32,
    )
    .scaled(viewport.scale)
}

pub(super) fn draw_opacity(desktop: &Desktop, dc: HDC, viewport: &Viewport) {
    let canvas = Canvas::new(dc, viewport.scale, desktop.dark);
    let p = canvas.palette;
    let slider = desktop.slider_x(viewport);
    // Paint exact `p.container` background to match the enclosing M3 setting card seamlessly.
    canvas.fill_rgb(
        Rect(slider - 10, SLIDER_Y - 14, SLIDER_WIDTH + 114, 32),
        p.container,
    );
    canvas.card_rgb(
        Rect(slider, SLIDER_Y, SLIDER_WIDTH, 4),
        p.highest,
        p.highest,
        2,
    );
    let current = i32::from(desktop.opacity) * SLIDER_WIDTH / 100;
    canvas.card_rgb(
        Rect(slider, SLIDER_Y, current.max(4), 4),
        p.primary,
        p.primary,
        2,
    );
    canvas.card_rgb(
        Rect(slider + current - 8, SLIDER_Y - 6, 16, 16),
        p.primary,
        p.on_primary,
        8,
    );
    canvas.pill_badge(
        Rect(slider + SLIDER_WIDTH + 46, SLIDER_Y - 10, 52, 23),
        &format!("{}%", desktop.opacity),
        p.primary_container,
        p.on_primary_container,
    );
}

pub(super) fn draw_clock(dc: HDC, area: RECT, time: &str, date: &str, config: ClockConfig) {
    let (dip_w, dip_h) = config.dimensions();
    let (_, _, _, time_font, date_font) = config.font_scale.metrics();
    let scale =
        (f64::from(area.right) / f64::from(dip_w)).min(f64::from(area.bottom) / f64::from(dip_h));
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
    canvas.fill_color(Rect(0, 0, 4, dip_h), accent);
    let time_h = (time_font * 3) / 2;
    let time_y = if config.show_date {
        (dip_h - time_h - (date_font + 12)) / 2
    } else {
        (dip_h - time_h) / 2
    }
    .max(6);
    canvas.text_color(
        Rect(16, time_y, dip_w - 32, time_h),
        time,
        (time_font, 600, w!("Segoe UI")),
        ink,
        DT_LEFT,
    );
    if config.show_date {
        canvas.text_color(
            Rect(16, time_y + time_h + 2, dip_w - 32, date_font + 12),
            date,
            (date_font, 400, w!("Segoe UI")),
            ink,
            DT_LEFT,
        );
    }
}

fn page_breadcrumb(page: Page) -> &'static str {
    match page {
        Page::Home => "CustomizeWindows  ›  Trang chủ",
        Page::Taskbar => "CustomizeWindows  ›  Taskbar",
        Page::WindowManager => "CustomizeWindows  ›  Quản lý cửa sổ",
        Page::Explorer => "CustomizeWindows  ›  File Explorer & Desktop",
        Page::Start => "CustomizeWindows  ›  Menu Start",
        Page::Wallpaper => "CustomizeWindows  ›  Hình nền  ›  Hình nền tĩnh",
        Page::LiveWallpaper => "CustomizeWindows  ›  Hình nền  ›  Hình nền động",
        Page::Theme => "CustomizeWindows  ›  Chủ đề Windows",
        Page::Icons => "CustomizeWindows  ›  Biểu tượng",
        Page::Cursors => "CustomizeWindows  ›  Con trỏ chuột",
        Page::Widgets => "CustomizeWindows  ›  Widget desktop",
        Page::Profiles => "CustomizeWindows  ›  Hồ sơ cá nhân",
        Page::Restore => "CustomizeWindows  ›  Khôi phục an toàn",
        Page::Appearance => "CustomizeWindows  ›  Cài đặt ứng dụng",
        Page::Search => "CustomizeWindows  ›  Tìm kiếm nhanh (Ctrl+K)",
    }
}

fn footer_meta(desktop: &Desktop) -> (Icon, String, bool) {
    match desktop.page {
        Page::Home => (
            Icon::Shield,
            format!(
                "An toàn khôi phục: {} mốc đang lưu · Sẵn sàng hoàn tác bất kỳ lúc nào",
                total_restore_count(desktop)
            ),
            false,
        ),
        Page::Taskbar => {
            let pending = desktop.taskbar.pending_count() + usize::from(desktop.fast.pending());
            if !desktop.taskbar.feedback.is_empty() {
                (Icon::Info, desktop.taskbar.feedback.clone(), false)
            } else if pending > 0 {
                (
                    Icon::Info,
                    format!("{pending} thay đổi chưa áp dụng · Sẽ tự lưu mốc khôi phục trước khi ghi Registry"),
                    true,
                )
            } else {
                (
                    Icon::Shield,
                    "Mọi thay đổi Taskbar tự lưu mốc CWT2 trước khi ghi · Hỗ trợ hoàn tác tức thì".into(),
                    false,
                )
            }
        }
        Page::WindowManager => {
            if desktop.theme.failed {
                return (Icon::Info, desktop.theme.message.clone(), true);
            }
            let (managed, pinned) = desktop.window_manager.stats();
            (
                Icon::Bolt,
                format!(
                    "SetWinEventHook (OUTOFCONTEXT) · Chờ sự kiện, không polling · Đã căn giữa: {managed} · Đang ghim: {pinned}"
                ),
                false,
            )
        }
        Page::Explorer => (
            Icon::Shield,
            if desktop.explorer.can_apply() {
                "Có thay đổi File Explorer chờ áp dụng · Tự lưu mốc explorer-restore-v1.bin".into()
            } else {
                "HKCU\\Explorer\\Advanced · Tự lưu mốc explorer-restore-v1.bin trước lần ghi đầu tiên".into()
            },
            desktop.explorer.can_apply(),
        ),
        Page::Start => (
            Icon::Shield,
            if desktop.start.can_apply() {
                "Có thay đổi Menu Start chờ áp dụng · Tự lưu mốc start-restore-v1.bin".into()
            } else {
                "Tự ghi HKCU\\Explorer\\Advanced · Đã bảo vệ mốc start-restore-v1.bin an toàn".into()
            },
            desktop.start.can_apply(),
        ),
        Page::Wallpaper => (
            Icon::Shield,
            "IDesktopWallpaper · Mốc hình nền gốc được lưu trước khi ghi · Hỗ trợ đa màn hình".into(),
            false,
        ),
        Page::LiveWallpaper => (
            Icon::Shield,
            "Tiến trình kết xuất tách biệt (WorkerW) · Tự thoát hẳn khi tắt hình nền động".into(),
            false,
        ),
        Page::Theme => (
            Icon::Shield,
            "Mốc theme-pack-v1.bin & màu cá nhân đều được bảo vệ độc lập".into(),
            false,
        ),
        Page::Icons => (
            Icon::Shield,
            "IShellLink & desktop.ini · Lưu mốc gốc trước mỗi lần thay đổi icon".into(),
            false,
        ),
        Page::Cursors => (
            Icon::Shield,
            "HKCU\\Control Panel\\Cursors + SPI_SETCURSORS · Lưu mốc cursors-restore-v1.bin".into(),
            false,
        ),
        Page::Widgets => (
            Icon::Bolt,
            "Các tùy chọn trang này có hiệu lực tức thì · Có thể bật/tắt nhanh từ menu khay hệ thống".into(),
            false,
        ),
        Page::Profiles => (
            Icon::Shield,
            "Lưu cục bộ tại LocalAppData\\CustomizeWindows\\profiles-v1.txt · Khóa độc quyền khi ghi".into(),
            false,
        ),
        Page::Restore => (
            Icon::Shield,
            "Mọi lần ghi đều lưu mốc trước khi đổi · Nếu Windows bị đổi ngoài app sẽ báo xung đột trước khi ghi đè".into(),
            false,
        ),
        Page::Appearance => (
            Icon::Bolt,
            "Thay đổi giao diện & độ mờ được lưu vào LocalAppData và áp dụng tức thì".into(),
            false,
        ),
        Page::Search => (
            Icon::Keyboard,
            "Mẹo: Nhấn Ctrl+K ở bất kỳ trang nào để tìm và bật/tắt cài đặt trực tiếp không cần chuyển trang".into(),
            false,
        ),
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

    if desktop.collapsed {
        // Subtle green tray status dot centered at bottom of 64 DIP rail
        let dot_rgb = if desktop.tray { p.green } else { p.outline };
        canvas.card_rgb(
            Rect((rail - 9) / 2, viewport.height - 22, 9, 9),
            dot_rgb,
            dot_rgb,
            5,
        );
    } else {
        for &(group_label, group_y) in NAV_GROUPS {
            canvas.label(
                Rect(22, group_y, rail - 32, 14),
                group_label,
                10,
                600,
                p.outline,
            );
        }
        // Tray status pill at bottom of sidebar
        let tray_chip = Rect(12, viewport.height - 40, rail - 24, 28);
        canvas.card_rgb(tray_chip, p.container, p.outline_variant, 9);
        let dot_rgb = if desktop.tray { p.green } else { p.outline };
        canvas.card_rgb(
            Rect(tray_chip.0 + 10, tray_chip.1 + 10, 7, 7),
            dot_rgb,
            dot_rgb,
            4,
        );
        let chip_text = if desktop.tray {
            format!("Đang chạy ở khay · {:.0} MiB", desktop.ram_mib)
        } else {
            format!("Chế độ cửa sổ · {:.0} MiB", desktop.ram_mib)
        };
        canvas.label(
            Rect(tray_chip.0 + 24, tray_chip.1, tray_chip.2 - 30, tray_chip.3),
            &chip_text,
            11,
            500,
            p.quiet,
        );
    }

    // Right pane title bar (height 44, surfaceContainerLowest)
    let breadcrumb = page_breadcrumb(desktop.page);
    canvas.fill_rgb(Rect(rail, 0, pane_w, CAPTION_HEIGHT), p.lowest);
    canvas.fill_rgb(Rect(rail, CAPTION_HEIGHT - 1, pane_w, 1), p.outline_variant);
    canvas.label(
        Rect(rail + 24, 0, pane_w - 148, CAPTION_HEIGHT),
        breadcrumb,
        12,
        500,
        p.quiet,
    );

    // Right pane contextual footer bar (height 54, surfaceContainerLow)
    canvas.fill_rgb(Rect(rail, footer_y, pane_w, FOOTER_HEIGHT), p.low);
    canvas.fill_rgb(Rect(rail, footer_y, pane_w, 1), p.outline_variant);
    let (f_icon, f_text, f_highlight) = footer_meta(desktop);
    canvas.icon(
        Rect(rail + 28, footer_y + (FOOTER_HEIGHT - 16) / 2, 16, 16),
        f_icon,
        if f_highlight { p.primary } else { p.quiet },
    );
    canvas.label(
        Rect(rail + 52, footer_y, pane_w - 376, FOOTER_HEIGHT),
        &f_text,
        12,
        if f_highlight { 600 } else { 400 },
        if f_highlight { p.primary } else { p.quiet },
    );

    // Page content
    let x = desktop.left(&viewport);
    let width = viewport.width - 28 - x;
    match desktop.page {
        Page::Home => canvas.home(desktop, x, width),
        Page::Taskbar => canvas.taskbar(desktop, x, width),
        Page::WindowManager => canvas.window_manager(desktop, x, width),
        Page::Explorer => canvas.explorer(desktop, x, width),
        Page::Start => canvas.start(desktop, x, width),
        Page::Wallpaper => canvas.wallpaper(desktop, x, width),
        Page::LiveWallpaper => canvas.live_wallpaper(desktop, x, width),
        Page::Theme => canvas.theme(desktop, x, width),
        Page::Icons => canvas.icons(desktop, x, width),
        Page::Cursors => canvas.cursors(desktop, x, width),
        Page::Widgets => canvas.widgets(desktop, x, width),
        Page::Profiles => canvas.profiles(desktop, x, width),
        Page::Restore => canvas.restore(desktop, x, width, footer_y),
        Page::Appearance => canvas.appearance(desktop, x, width, dc, &viewport),
        Page::Search => canvas.search_page(desktop, x, width),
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

#[cfg(test)]
mod tests {
    use super::{
        CONTROL_RADIUS, OVERLAY_RADIUS, Palette, ROW_GAP, ROW_H_MAX, ROW_H_MIN, Rect,
        SWITCH_HEIGHT, SWITCH_WIDTH, TABLE_TOP, box_downscale, fluent_radius, restore_table_fit,
        switch_pixels, with_accent,
    };
    use crate::windows::desktop::{FOOTER_HEIGHT, HEIGHT};

    #[test]
    fn window_follows_the_shell_accent_ramp() {
        // Entry n of AccentPalette is R, G, B, A at offset n * 4.
        let mut ramp = [0xff; 32];
        for entry in 0..8u8 {
            let base = usize::from(entry) * 4;
            ramp[base] = 0x10 + entry;
            ramp[base + 1] = 0x20 + entry;
            ramp[base + 2] = 0x30 + entry;
        }
        let light3 = 0x10_2030;
        let light2 = 0x11_2131;
        let dark1 = 0x14_2434;
        let dark3 = 0x16_2636;

        let dark = with_accent(Palette::defaults(true), true, Some(ramp));
        assert_eq!(dark.primary, light2);
        assert_eq!(dark.primary_container, dark3);
        assert_eq!(dark.on_primary_container, light3);
        // The on-accent ink stays black in dark, the way WinUI pairs them.
        assert_eq!(dark.on_primary, Palette::defaults(true).on_primary);
        assert_eq!(dark.surface, Palette::defaults(true).surface);

        let light = with_accent(Palette::defaults(false), false, Some(ramp));
        assert_eq!(light.primary, dark1);
        assert_eq!(light.primary_container, light3);
        assert_eq!(light.on_primary_container, dark3);
        assert_eq!(light.on_primary, Palette::defaults(false).on_primary);

        // No value in the registry leaves the built-in accent alone.
        let fallback = with_accent(Palette::defaults(true), true, None);
        assert_eq!(fallback.primary, Palette::defaults(true).primary);
    }

    #[test]
    fn switch_uses_smooth_edges_and_moves_the_thumb_at_each_scale() {
        let background = 0x303030;
        let accent = 0x93c4e6;
        let outline = 0x8a8a8a;
        let knob = 0x080808;
        for scale in [1.0, 1.25, 1.5, 2.0] {
            let rect = Rect(0, 0, SWITCH_WIDTH, SWITCH_HEIGHT).scaled(scale);
            let (width, height) = (rect.right, rect.bottom);
            let on = switch_pixels(width, height, true, [background, accent, accent, knob]);
            let off = switch_pixels(
                width,
                height,
                false,
                [background, background, outline, knob],
            );
            let middle = (height / 2 * width) as usize;
            let left = middle + (height / 2) as usize;
            let right = middle + (width - 1 - height / 2) as usize;
            assert_eq!((on[left], on[right]), (accent, knob));
            assert_eq!((off[left], off[right]), (knob, background));
            assert_eq!(on[0], background);
            assert!(
                on[..(height / 2) as usize]
                    .iter()
                    .any(|pixel| *pixel != background && *pixel != accent)
            );
            assert!(
                on.chunks_exact(width as usize)
                    .skip((height / 4) as usize)
                    .take((height / 2) as usize)
                    .any(
                        |row| row[(width / 2) as usize..(width - height / 2) as usize]
                            .iter()
                            .any(|pixel| *pixel != accent && *pixel != knob)
                    )
            );
        }
    }

    #[test]
    fn corner_radii_snap_to_the_windows_scale() {
        // Cards and panels round at 8, controls at 4.
        for (radius, height) in [(16, 114), (14, 68), (12, 60), (10, 54), (8, 40)] {
            assert_eq!(
                fluent_radius(radius, height),
                OVERLAY_RADIUS,
                "{radius} of {height}"
            );
        }
        for (radius, height) in [(7, 32), (6, 30), (4, 32)] {
            assert_eq!(
                fluent_radius(radius, height),
                CONTROL_RADIUS,
                "{radius} of {height}"
            );
        }
        // Switch rails, badges and filter chips stay pills; square stays square.
        for (radius, height) in [(16, 32), (11, 22), (10, 20), (15, 30)] {
            assert_eq!(
                fluent_radius(radius, height),
                radius,
                "{radius} of {height}"
            );
        }
        assert_eq!(fluent_radius(0, 40), 0);
    }

    #[test]
    fn restore_table_never_drops_a_record_without_naming_it() {
        let footer_y = HEIGHT - FOOTER_HEIGHT;
        for count in 1..40usize {
            let (row_h, visible, hidden) = restore_table_fit(count, footer_y);
            assert!((ROW_H_MIN..=ROW_H_MAX).contains(&row_h), "count {count}");
            assert_eq!(visible + hidden, count, "count {count}");
            let slots = visible as i32 + i32::from(hidden > 0);
            assert!(
                TABLE_TOP + slots * (row_h + ROW_GAP) <= footer_y - 12,
                "count {count} runs past the footer"
            );
        }
    }

    #[test]
    fn shrinking_an_icon_averages_every_source_row() {
        // 36x36 premultiplied BGRA with alternating opaque and clear rows.
        // Nearest neighbour lands on one row per output row and returns a hard
        // 0 or 255; the box filter must land between the two.
        let mut src = vec![0u8; 36 * 36 * 4];
        for (row, chunk) in src.chunks_exact_mut(36 * 4).enumerate() {
            if row % 2 == 0 {
                chunk.fill(255);
            }
        }
        let out = box_downscale(&src, 36, 36, 16, 16);
        assert_eq!(out.len(), 16 * 16 * 4);
        for (row, chunk) in out.chunks_exact(16 * 4).enumerate() {
            let alpha = chunk[3];
            assert!(
                (64..=192).contains(&alpha),
                "row {row} alpha was {alpha}, so source rows were dropped"
            );
        }
    }

    #[test]
    fn downscale_keeps_a_whole_pixel_when_a_side_collapses() {
        let src = vec![128u8; 36 * 36 * 4];
        let out = box_downscale(&src, 36, 36, 1, 1);
        assert_eq!(out, vec![128u8; 4]);
    }

    #[test]
    fn restore_table_shows_every_taskbar_record_at_the_base_height() {
        // Taskbar alone keeps nine settings plus Hiện nhanh and Alt+Tab.
        let (_, visible, hidden) = restore_table_fit(11, HEIGHT - FOOTER_HEIGHT);
        assert_eq!((visible, hidden), (11, 0));
    }
}
