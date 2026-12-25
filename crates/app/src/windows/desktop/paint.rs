use std::cell::Cell;
use std::mem::size_of;
use std::ptr::{copy_nonoverlapping, null_mut};

use customize_windows_core::explorer_settings::Setting as ExplorerSetting;
use customize_windows_core::setting_tx::Value as TxValue;
use customize_windows_core::taskbar_settings::{Setting, Value, conflicts};
use std::time::Instant;
use windows_sys::Win32::Foundation::{COLORREF, FILETIME, HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::ProcessStatus::{
    K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX2,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetProcessTimes};
use windows_sys::Win32::UI::WindowsAndMessaging::GetClientRect;
use windows_sys::w;

use super::frame::Viewport;
use super::search;
use super::taskbar::{has_dropdown, label, select_label, value_label};
use super::{
    Button, CAPTION_HEIGHT, Desktop, FOOTER_HEIGHT, Page, RestoreFilter, SLIDER_WIDTH, SLIDER_Y,
};

// Windows 11 dark palette. Values are the WinUI 3 / Fluent system colours the
// shell itself draws with, named after their token so they can be checked
// against the Windows design docs.
// RGB hex values are converted to Win32 COLORREF (0x00BBGGRR) only at the GDI boundary.
mod m3 {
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
    static CONTRAST: Cell<Option<Palette>> = const { Cell::new(None) };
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
            let ramp = super::super::registry::accent_ramp();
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
        CONTRAST
            .get()
            .unwrap_or_else(|| with_accent(Self::defaults(dark), dark, accent_ramp()))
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
    Clock,
    EyeOff,
    Home,
    Info,
    Keyboard,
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
    Sun,
    Taskbar,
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
            Self::Clock => m3_icon!("clock"),
            Self::EyeOff => m3_icon!("eyeoff"),
            Self::Home => m3_icon!("home"),
            Self::Info => m3_icon!("info"),
            Self::Keyboard => m3_icon!("keyboard"),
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
            Self::Sun => m3_icon!("sun"),
            Self::Taskbar => m3_icon!("taskbar"),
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
    Static(&'static str),
    AltTab,
    FastReveal,
    WindowBorder,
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
    Segment {
        active: bool,
    },
    Tab {
        active: bool,
    },
    IconTile {
        icon: Icon,
        tint_bg: u32,
        selected: bool,
    },
    FilterPill {
        active: bool,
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
    taskbar_restore_count(desktop)
        + desktop.explorer.saved_count()
        + desktop.window_manager.border_saved_count()
}

pub(super) fn taskbar_restore_count(desktop: &Desktop) -> usize {
    Setting::ALL
        .into_iter()
        .filter(|&setting| desktop.taskbar.saved(setting).is_some())
        .count()
        + usize::from(desktop.fast.can_restore())
        + usize::from(desktop.taskbar_background.can_restore())
        + usize::from(desktop.switch_event.is_some())
}

pub(super) fn process_memory_mib() -> Option<f64> {
    let mut counters = PROCESS_MEMORY_COUNTERS_EX2 {
        cb: size_of::<PROCESS_MEMORY_COUNTERS_EX2>() as u32,
        ..Default::default()
    };
    // SAFETY: EX2 has the PROCESS_MEMORY_COUNTERS prefix and cb describes
    // the complete live output buffer. The pseudo-handle is borrowed.
    let ok = unsafe {
        K32GetProcessMemoryInfo(GetCurrentProcess(), (&raw mut counters).cast(), counters.cb)
    };
    (ok != 0).then(|| counters.PrivateWorkingSetSize as f64 / 1048576.0)
}

#[derive(Default)]
pub(super) struct CpuSample {
    previous: Option<(Instant, u64)>,
    percent: Option<f64>,
}

impl CpuSample {
    // Measure only between visits or explicit refreshes. No background timer.
    pub(super) fn refresh(&mut self) {
        let [mut created, mut exited, mut kernel, mut user] = [FILETIME::default(); 4];
        // SAFETY: The borrowed process handle stays valid and all four FILETIME
        // outputs are independent stack buffers live through the synchronous call.
        let ok = unsafe {
            GetProcessTimes(
                GetCurrentProcess(),
                &mut created,
                &mut exited,
                &mut kernel,
                &mut user,
            )
        };
        if ok == 0 {
            *self = Self::default();
            return;
        }
        let ticks = |t: FILETIME| (u64::from(t.dwHighDateTime) << 32) | u64::from(t.dwLowDateTime);
        let total = ticks(kernel) + ticks(user);
        let now = Instant::now();
        self.percent = self
            .previous
            .replace((now, total))
            .and_then(|(start, before)| {
                let seconds = now.duration_since(start).as_secs_f64();
                (seconds > 0.0).then(|| total.saturating_sub(before) as f64 / 100_000.0 / seconds)
            });
    }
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
            if super::super::registry::high_contrast().unwrap_or(false) {
                let rail = GetSysColor(COLOR_WINDOW);
                let text = GetSysColor(COLOR_WINDOWTEXT);
                let selected_text = GetSysColor(COLOR_HIGHLIGHTTEXT);
                let selection = GetSysColor(COLOR_HIGHLIGHT);
                // COLORREF and the canvas RGB representation swap red and blue.
                let bg = color(rail);
                let fg = color(text);
                let highlight = color(selection);
                let on_highlight = color(selected_text);
                CONTRAST.set(Some(Palette {
                    lowest: bg,
                    surface: bg,
                    low: bg,
                    container: bg,
                    high: bg,
                    highest: bg,
                    outline: fg,
                    outline_variant: fg,
                    ink: fg,
                    quiet: fg,
                    primary: highlight,
                    on_primary: on_highlight,
                    primary_container: highlight,
                    on_primary_container: on_highlight,
                    tonal: highlight,
                    on_tonal: on_highlight,
                    tertiary_container: highlight,
                    on_tertiary_container: on_highlight,
                    amber: fg,
                    green: fg,
                    danger: fg,
                }));
                return Self {
                    rail,
                    divider: text,
                    toggle: rail,
                    selection,
                    text,
                    selected_text,
                    indicator: selected_text,
                };
            }
        }
        CONTRAST.set(None);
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

    fn appearance_track(&self, rect: Rect) {
        self.card_rgb(
            rect,
            self.palette.high,
            self.palette.outline_variant,
            rect.3 / 2,
        );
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

    fn draw_workspace_backdrop(&self, rect: Rect, radius: i32) {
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
                let active = desktop.page.section() == page;
                self.fill_color(bounds, palette.rail);
                let icon = if page == Page::Taskbar {
                    Icon::Home
                } else {
                    Icon::Settings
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
                    if page == Page::Appearance {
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
                    let badge_count = if page == Page::Appearance {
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
                let dynamic_sub = desktop.taskbar.subtitle(setting, subtitle);
                if has_dropdown(setting) {
                    let select_w = if width >= 460 { 166 } else { 148 };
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
                    SwitchNote::Static(text) => Some((*text).into()),
                    SwitchNote::AltTab => {
                        if !desktop.fast.supported() {
                            Some("Chỉ hỗ trợ Windows x64 26300.9974.".into())
                        } else if !desktop.taskbar.auto_hide() && desktop.switch_event.is_none() {
                            Some("Cần bật và áp dụng Tự động ẩn.".into())
                        } else {
                            Some("Tự hiện thanh khi chuyển cửa sổ.".into())
                        }
                    }
                    SwitchNote::FastReveal => Some(if desktop.taskbar.busy() {
                        "Đang xử lý…".into()
                    } else if !desktop.fast.supported() {
                        "Chỉ hỗ trợ Windows x64 26300.9974.".into()
                    } else if !desktop.auto_hide_selected() && !desktop.fast.can_restore() {
                        "Cần bật Tự động ẩn Taskbar.".into()
                    } else {
                        "Chạm mép để hiện. Xác nhận bằng Áp dụng.".into()
                    }),
                    SwitchNote::WindowBorder => Some(if desktop.window_manager.border_busy() {
                        "Đang đọc hoặc cập nhật viền cửa sổ…".into()
                    } else if !desktop.window_manager.border_supported {
                        "Cần Windows 11 25H2 hoặc 26H2 x64.".into()
                    } else if let Some(reason) = desktop
                        .window_manager
                        .border_view
                        .as_ref()
                        .and_then(|view| view.unavailable.as_ref())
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
                if desktop.page == Page::Appearance {
                    self.fill_rgb(bounds, p.high);
                    self.card_rgb(bounds, fill, fill, bounds.3 / 2);
                } else {
                    self.fill_rgb(bounds, fill);
                }
                self.text_rgb(bounds, &button.label, 12, weight, ink, DT_CENTER);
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
            Style::Tonal(_) | Style::Outlined(_) | Style::Text(_) | Style::Caption(_) => {
                (1, CONTROL_RADIUS, color(self.palette.primary))
            }
            Style::Segment { .. } | Style::Tab { .. } => (1, 0, color(self.palette.primary)),
            Style::FilterPill { .. } => (1, (height - 2) / 2, color(self.palette.primary)),
            Style::Setting { setting, .. } if has_dropdown(setting) => {
                (1, 0, color(self.palette.primary))
            }
            Style::Setting { .. }
            | Style::SwitchRow { .. }
            | Style::IconTile { .. }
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

    fn taskbar(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        let half = (width - 12) / 2;

        // Row 2 Left: Căn chỉnh biểu tượng card (drawn behind its 2 segmented pills)
        let align_card = Rect(x, 192, half, 57);
        self.surface_card(align_card);
        self.draw_row_with_icon(
            align_card,
            Icon::Taskbar,
            "Căn chỉnh biểu tượng",
            Some(
                &desktop
                    .taskbar
                    .subtitle(Setting::Alignment, "Đặt nút ứng dụng ở giữa hoặc bên trái."),
            ),
            126,
            (desktop.taskbar.available(Setting::Alignment), false),
        );
        self.segmented_track(Rect(x + half - 122, 204, 108, 33));

        let exp_h = super::taskbar_advanced_bottom(desktop.taskbar_group) - 262;
        self.low_card(Rect(x, 262, width, exp_h), 8);
        self.label(
            Rect(x + 14, 266, width - 28, 19),
            "Tùy chọn bổ sung",
            13,
            600,
            p.ink,
        );
        if desktop.taskbar_group == super::TASKBAR_BACKGROUND_GROUP {
            self.background_sliders(desktop, x, width);
        }
        if matches!(
            desktop.taskbar_group,
            super::TASKBAR_DOCK_GROUP | super::TASKBAR_APPS_GROUP
        ) {
            let top = super::TASKBAR_GROUP_CONTENT_Y;
            if desktop.taskbar_group == super::TASKBAR_DOCK_GROUP {
                let layout = desktop.taskbar_background.layout;
                let area = (width - 44) / 3;
                let inset = i32::from(layout.inset) / 3;
                let height = if layout.height == 0 {
                    48 - i32::from(layout.gap)
                } else {
                    i32::from(layout.height)
                } / 2;
                let y = top + 113 - height - i32::from(layout.gap) / 2;
                let center = x + 14 + area / 2;
                let icon = if layout.icon == 0 {
                    12
                } else {
                    i32::from(layout.icon) / 2
                };
                let step = (if layout.button == 0 {
                    44
                } else {
                    i32::from(layout.button)
                } + i32::from(layout.spacing))
                    / 2;
                self.card_rgb(
                    Rect(x + 14 + inset, y, area - 2 * inset, height),
                    p.primary_container,
                    p.outline_variant,
                    i32::from(layout.radius) / 2,
                );
                for i in -2..=2 {
                    self.card_rgb(
                        Rect(
                            center + step * i - icon / 2,
                            y + (height - icon) / 2,
                            icon,
                            icon,
                        ),
                        p.primary,
                        p.primary,
                        3,
                    );
                }
            }
            if desktop.taskbar_group == super::TASKBAR_APPS_GROUP {
                self.label(
                    Rect(x + 18, top + 87, width * 2 / 3 - 36, 24),
                    &format!(
                        "{} quy tắc trong phiên  ·  Chọn tên ứng dụng để chuyển quy tắc.",
                        desktop.taskbar_background.appearance.rules.len()
                    ),
                    12,
                    500,
                    p.ink,
                );
            }
            self.label(
                Rect(x + 18, top + 123, width - 36, 23),
                super::dock::hint(desktop),
                12,
                400,
                p.quiet,
            );
        }
        if desktop.taskbar_group == super::TASKBAR_RULES_GROUP {
            let hint = if !desktop.advanced.supported {
                "Cần Windows 11 25H2 hoặc 26H2 x64."
            } else if !desktop.taskbar.adaptive_readable() {
                "Không đọc được mốc tự ẩn tạm thời."
            } else if desktop.taskbar.adaptive_saved() && !desktop.advanced.watching() {
                "Có mốc tự ẩn tạm thời. Khôi phục trước khi bật quy tắc mới."
            } else if desktop.taskbar.auto_hide_pending() {
                "Cần hoàn tất hoặc khôi phục lượt tự ẩn trước đó."
            } else {
                "Các quy tắc dùng cài đặt tự ẩn chung của Windows, có thể ảnh hưởng các màn hình khác."
            };
            let hint_y = super::TASKBAR_GROUP_CONTENT_Y + super::TASKBAR_RULES_HINT_OFFSET;
            self.label(Rect(x + 16, hint_y, width - 32, 18), hint, 11, 400, p.quiet);
        }
    }

    pub(super) fn background_sliders(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        let background = &desktop.taskbar_background;
        self.fill_rgb(
            Rect(x + 14, super::TASKBAR_GROUP_CONTENT_Y + 62, width - 28, 86),
            p.low,
        );
        let sliders = background.sliders();
        let accent = if background.editable() {
            p.primary
        } else {
            p.quiet
        };
        for (index, track) in super::background_tracks(x, width, background.appearance.adaptive) {
            let (title, level) = sliders[index];
            let Rect(tx, y, w, _) = track;
            self.label(Rect(tx - 148, y - 10, 108, 24), title, 13, 500, p.ink);
            self.card_rgb(track, p.highest, p.highest, 2);
            let current = (w * i32::from(level) + 50) / 100;
            if current > 0 {
                self.card_rgb(Rect(tx, y, current.max(4), 4), accent, accent, 2);
            }
            self.card_rgb(
                Rect(tx + current - 8, y - 6, 16, 16),
                accent,
                p.on_primary,
                8,
            );
            self.pill_badge(
                Rect(tx + w + 43, y - 10, 50, 23),
                &format!("{level}%"),
                p.primary_container,
                p.on_primary_container,
            );
        }
        if !background.appearance.adaptive {
            self.label(Rect(x + 20, super::TASKBAR_GROUP_CONTENT_Y + 113, width - 40, 24),
                    "Đặt cả hai mức về 0% để làm trong suốt. Tắt tùy chỉnh để khôi phục nền và viền của Windows.", 12, 400, p.quiet);
        }
    }

    fn glass(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        self.label(
            Rect(x, 99, width, 32),
            "Kính mờ nền Windows",
            20,
            600,
            p.ink,
        );
        let row = |y, icon, title: &str, note: &str, reserved| {
            self.draw_row_with_icon(
                Rect(x, y, width, 62),
                icon,
                title,
                Some(note),
                reserved,
                (true, false),
            );
        };
        self.surface_card(Rect(x, 147, width, 62));
        row(
            147,
            Icon::Sparkles,
            "Hiệu ứng trong suốt Windows",
            desktop.glass_state(),
            290,
        );
        self.surface_card(Rect(x, 228, width, 123));
        row(
            228,
            Icon::Monitor,
            "File Explorer · Acrylic",
            "Áp dụng cả cửa sổ mới. Trả nền gốc để tắt tự áp dụng.",
            290,
        );
        self.fill_rgb(Rect(x + 16, 289, width - 32, 1), p.outline_variant);
        row(
            289,
            Icon::Palette,
            "Danh sách tệp và thanh bên",
            "Chọn Kính trong để thấy nền rõ nhất. Giữ nguyên chữ và biểu tượng.",
            if crate::windows::glass::native::supported(desktop.build) {
                460
            } else {
                290
            },
        );
        for (i, (title, note)) in [
            ("Start Menu", "Nhấn phím Windows sau khi chọn Áp dụng."),
            (
                "Cài đặt nhanh",
                "Nhấn Win+A sau khi chọn Áp dụng để mở bảng.",
            ),
            ("Thông báo và lịch", "Chỉnh bán kính nhòe thêm sau Win+N."),
        ]
        .into_iter()
        .enumerate()
        {
            let top = 375 + i as i32 * 70;
            let status = desktop.glass.sessions[i].note;
            let supported = crate::windows::glass::panel_supported(
                desktop.build,
                customize_windows_core::glass::Surface::ALL[i],
            );
            self.surface_card(Rect(x, top, width, 62));
            row(
                top,
                Icon::Sparkles,
                title,
                if !supported {
                    "Chưa xác nhận trên bản dựng này."
                } else if status.is_empty() {
                    note
                } else {
                    status
                },
                if i == 2 { 444 } else { 290 },
            );
        }
        self.label(
            Rect(x, 584, width, 28),
            "File Explorer và Win+N tự bật lại khi mở ứng dụng. Khôi phục để tắt tự bật.",
            13,
            400,
            p.quiet,
        );
    }

    fn transparency(&self, desktop: &Desktop, x: i32, width: i32) {
        use customize_windows_core::window_opacity::MIN;
        let p = self.palette;
        let panel = &desktop.transparency;
        self.label(Rect(x, 103, 230, 36), "Độ đậm cửa sổ", 20, 600, p.ink);
        let state = if panel.session.active() {
            "Đang bật"
        } else {
            "Đã tắt"
        };
        self.pill_badge(
            Rect(x + 194, 109, 90, 24),
            state,
            p.primary_container,
            p.on_primary_container,
        );
        self.surface_card(Rect(x, 150, width, 178));
        self.label(Rect(x+20,157,width-40,26),"Áp dụng cho cả chữ và hình ảnh. 100% là đục hoàn toàn. Cửa sổ phóng to luôn dùng mức thứ ba.",13,400,p.quiet);
        self.surface_card(Rect(x, 416, width, 186));
        self.label(
            Rect(x + 20, 426, width - 40, 24),
            "Theo ứng dụng",
            16,
            600,
            p.ink,
        );
        self.label(Rect(x+20,451,width-40,24),"Các cửa sổ cùng tên .exe dùng mức riêng. Danh sách ngoại lệ trong Quản lý cửa sổ vẫn có hiệu lực.",13,400,p.quiet);
        if panel.draft.apps.is_empty() {
            self.label(
                Rect(x + 20, 537, width - 40, 40),
                "Thêm ứng dụng để đặt mức riêng cho mọi trạng thái cửa sổ.",
                13,
                400,
                p.quiet,
            );
        }
        for (i, (title, level)) in panel.rows().enumerate() {
            let track = super::transparency::track(x, width, i);
            let Rect(tx, y, w, _) = track;
            self.label(Rect(x + 20, y - 11, 172, 26), title, 14, 500, p.ink);
            self.card_rgb(track, p.highest, p.highest, 2);
            let span = i32::from(100 - MIN);
            let offset = (i32::from(level - MIN) * w + span / 2) / span;
            if offset > 0 {
                self.card_rgb(Rect(tx, y, offset, 4), p.primary, p.primary, 2);
            }
            self.card_rgb(
                Rect(tx + offset - 8, y - 6, 16, 16),
                p.primary,
                p.on_primary,
                8,
            );
            self.pill_badge(
                Rect(tx + w + 60, y - 10, 58, 24),
                &format!("{level}%"),
                p.primary_container,
                p.on_primary_container,
            );
        }
    }

    fn window_manager(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        let panel = &desktop.window_manager;
        // Visual Hero Card (y = 120, h = 148)
        let hero = Rect(x, 120, width, 148);
        self.card_rgb(hero, p.container, p.outline_variant, 16);

        // Mini workspace preview (254 x 122)
        let mock = Rect(x + 16, 133, 254, 122);
        self.card_rgb(mock, p.lowest, p.outline_variant, 12);
        self.draw_workspace_backdrop(Rect(mock.0 + 1, mock.1 + 1, mock.2 - 2, mock.3 - 2), 11);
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

    fn app_icon(&self, id: &str, x: i32, center_y: i32) {
        let tile = Rect(x, center_y - 15, 30, 30);
        if let Some(image) = super::app_icons::lookup(id) {
            // Keep dark marks legible in both themes without tinting the artwork.
            self.card_rgb(tile, 0xfafafa, self.palette.outline_variant, 7);
            self.bitmap(Rect(x + 3, center_y - 12, 24, 24), image, 255, None);
        } else {
            self.icon_badge(tile, Icon::Monitor, false, true);
        }
    }

    fn apps(&self, panel: &super::apps::Panel, x: i32, w: i32) {
        use customize_windows_core::{app_catalog, app_list::LIMIT};
        let p = self.palette;
        self.label(
            Rect(x, 95, w, 22),
            if panel.browsing {
                "Kho bộ cài   ·   Chọn nhiều ứng dụng, sau đó mở danh sách để xem lại và tải."
            } else {
                "Chọn từ kho bộ cài hoặc nhập ID WinGet. ID ngoài kho chưa được đối chiếu nguồn."
            },
            13,
            500,
            p.quiet,
        );
        self.surface_card(Rect(x, 125, w, 60));
        self.card_rgb(
            Rect(x + 176, 139, w - 298, 32),
            p.high,
            p.outline_variant,
            6,
        );
        if panel.browsing {
            self.surface_card(Rect(x, 195, w, 386));
            self.label(
                Rect(x + 18, 202, w - 320, 32),
                &format!(
                    "{} kết quả   ·   Đã chọn {}/{LIMIT}",
                    panel.matches.len(),
                    panel.list.ids().len()
                ),
                14,
                600,
                p.ink,
            );
            self.label(
                Rect(x + w - 275, 202, 105, 32),
                &format!(
                    "Trang {} / {}",
                    panel.catalog_page + 1,
                    panel.catalog_last() + 1
                ),
                12,
                500,
                p.quiet,
            );
            if panel.matches.is_empty() {
                self.label(
                    Rect(x + 18, 310, w - 36, 32),
                    "Không tìm thấy ứng dụng. Thử tên khác hoặc xóa bộ lọc.",
                    14,
                    500,
                    p.quiet,
                );
            }
            for (slot, app) in panel.catalog_rows().enumerate() {
                let y = 239 + slot as i32 * 42;
                self.fill_rgb(Rect(x + 16, y, w - 32, 1), p.outline_variant);
                self.app_icon(app.id, x + 18, y + 21);
                self.label(Rect(x + 58, y + 2, 206, 20), app.name, 13, 600, p.ink);
                self.label(Rect(x + 58, y + 21, 206, 18), app.id, 11, 400, p.quiet);
                self.label(Rect(x + 272, y, 112, 42), app.category, 12, 500, p.quiet);
                self.label(Rect(x + 390, y, w - 620, 42), app.source(), 12, 500, p.ink);
            }
            let note = if panel.message.is_empty() {
                "Nguồn tải có thể là máy chủ của hãng, CDN hoặc kho GitHub của dự án."
            } else {
                &panel.message
            };
            self.label(
                Rect(x, 588, w, 30),
                note,
                13,
                500,
                if panel.failed { p.danger } else { p.primary },
            );
            return;
        }
        self.surface_card(Rect(x, 195, w, 294));
        let count = panel.list.ids().len();
        let title = format!("Danh sách của bạn  ·  {count}/{LIMIT}");
        self.label(Rect(x + 18, 202, w - 330, 32), &title, 14, 600, p.ink);
        if panel.last_page() > 0 {
            self.label(
                Rect(x + w - 275, 202, 104, 32),
                &format!("Trang {} / {}", panel.page + 1, panel.last_page() + 1),
                12,
                500,
                p.quiet,
            );
        }
        if count == 0 {
            self.label(
                Rect(x + 20, 293, w - 40, 26),
                "Chưa có ứng dụng nào",
                16,
                600,
                p.ink,
            );
            self.label(
                Rect(x + 20, 326, w - 40, 24),
                "Mở “Kho bộ cài” để chọn trình duyệt, công cụ làm việc, trò chơi và các ứng dụng khác.",
                13,
                400,
                p.quiet,
            );
            self.label(
                Rect(x + 20, 354, w - 40, 24),
                "Đã có mã sao lưu? Dán mã vào ô bên dưới và bấm “Nhập mã”.",
                13,
                400,
                p.quiet,
            );
        }
        for (i, id) in panel.visible() {
            let y = 239 + (i % super::apps::ROWS) as i32 * 40;
            let app = app_catalog::find(id);
            let name = app.map_or_else(|| id.clone(), |item| format!("{}   ·   {id}", item.name));
            self.fill_rgb(Rect(x + 16, y, w - 32, 1), p.outline_variant);
            self.label(
                Rect(x + 16, y, 22, 40),
                &format!("{:02}", i + 1),
                12,
                500,
                p.quiet,
            );
            self.app_icon(id, x + 40, y + 20);
            self.label(Rect(x + 80, y + 1, w - 560, 20), &name, 13, 500, p.ink);
            self.label(
                Rect(x + 80, y + 20, w - 560, 18),
                app.map_or("ID ngoài kho · Chưa đối chiếu nguồn", |a| {
                    a.source()
                }),
                11,
                400,
                if app.is_some() { p.quiet } else { p.amber },
            );
            let (status, failed) = panel.status(i);
            self.label(
                Rect(x + w - 470, y, 198, 40),
                status,
                12,
                500,
                if failed { p.danger } else { p.green },
            );
        }
        self.fill_rgb(Rect(x + 16, 439, w - 32, 1), p.outline_variant);
        self.label(
            Rect(x + 18, 444, w - 334, 20),
            "Vị trí cài ứng dụng",
            12,
            600,
            p.ink,
        );
        let path = panel.install_root.as_ref().map(|p| p.to_string_lossy());
        self.label(
            Rect(x + 18, 464, w - 334, 18),
            path.as_deref()
                .unwrap_or("Chọn thư mục trước khi cài. Mỗi ứng dụng có thư mục con riêng."),
            12,
            400,
            p.quiet,
        );
        self.surface_card(Rect(x, 499, w, 84));
        self.label(
            Rect(x + 16, 505, w - 32, 24),
            "Mã sao lưu   ·   Sao chép trên máy cũ, nhập trên máy mới để thêm vào danh sách.",
            13,
            600,
            p.ink,
        );
        self.card_rgb(Rect(x + 14, 536, w - 302, 32), p.high, p.outline_variant, 6);
        let note = if panel.message.is_empty() {
            "“Tải tất cả” chỉ lưu bộ cài. Chọn “Cài…” ở từng dòng hoặc “Cài danh sách…” để cài qua WinGet."
        } else {
            &panel.message
        };
        self.label(
            Rect(x, 588, w, 30),
            note,
            13,
            500,
            if panel.failed { p.danger } else { p.primary },
        );
    }

    fn profiles(&self, desktop: &Desktop, x: i32, width: i32) {
        let p = self.palette;
        let panel = &desktop.profiles;
        let badge = panel
            .active_profile_name
            .as_deref()
            .map(|name| format!("Đang dùng: {name}"))
            .unwrap_or_else(|| format!("{} hồ sơ cục bộ", panel.profiles.len()));
        self.label(Rect(x, 93, width, 20), &badge, 12, 500, p.quiet);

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
                "Quản lý cửa sổ: {} ({}%, lề {}px, {} ngoại lệ)",
                if prof.window_manager.auto_resize_center {
                    "Tự căn giữa Bật"
                } else {
                    "Tự căn giữa Tắt"
                },
                prof.window_manager.width_percent,
                prof.window_manager.gap_px,
                prof.window_manager.exceptions.len(),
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
            "Các thay đổi Taskbar qua hồ sơ được lưu mốc CWT2 và có thể hoàn tác trong Khôi phục an toàn.",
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
        self.label(Rect(x, 118, width, 19), "Giao diện cửa sổ", 13, 600, p.ink);

        // Row 1: Chủ đề ứng dụng (y = 144, h = 60)
        let row1 = Rect(x, 144, width, 60);
        self.surface_card(row1);
        self.draw_row_with_icon(
            row1,
            if desktop.dark { Icon::Moon } else { Icon::Sun },
            "Chủ đề ứng dụng",
            Some("Theo màu Windows hoặc chọn giao diện sáng hay tối."),
            262,
            (true, false),
        );
        self.appearance_track(Rect(x + width - 250, 157, 236, 33));

        // Row 2: Độ mờ cửa sổ (y = 214, h = 60)
        let row2 = Rect(x, 214, width, 60);
        self.surface_card(row2);
        self.draw_row_with_icon(
            row2,
            Icon::Opacity,
            "Độ mờ cửa sổ (20% – 100%)",
            Some("Kéo thanh trượt hoặc dùng nút − và + để thay đổi độ mờ."),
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
            Some("Thu về khay để giữ các quy tắc Taskbar và Quản lý cửa sổ hoạt động."),
            224,
            (true, false),
        );
        self.appearance_track(Rect(x + width - 210, 327, 196, 33));

        // Resource Telemetry Card (y = 388, h = 86)
        let res = Rect(x, 388, width, 86);
        self.low_card(res, 14);
        self.label(
            Rect(x + 16, 400, width - 190, 18),
            "Tài nguyên ứng dụng",
            13,
            600,
            p.ink,
        );
        let ram = desktop.ram_mib.unwrap_or_default();
        let memory = desktop.ram_mib.map_or_else(
            || "Chưa đo được".to_owned(),
            |m| format!("{m:.1} MiB / 15 MiB"),
        );
        let cpu = desktop.cpu.percent.map_or_else(
            || "Bấm Đo lại để xem CPU".to_owned(),
            |pct| format!("CPU {pct:.2}% một lõi logic"),
        );
        let tray_state = if desktop.tray {
            "Đã đăng ký (v4)"
        } else {
            "Chưa đăng ký"
        };
        let build_info = desktop.build.map_or_else(
            || "Windows 11 x64".into(),
            |b| format!("Build {}.{}", b.build, b.revision),
        );
        let metric_line =
            format!("RAM riêng {memory}  ·  {cpu}  ·  Khay {tray_state}  ·  {build_info}");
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
        let ratio = (ram / 15.0).clamp(0.0, 1.0);
        let fill_w = ((f64::from(bar_w) * ratio).round() as i32).max(12);
        let bar_color = if ram > 15.0 { p.amber } else { p.primary };
        if ram > 0.0 {
            self.card_rgb(Rect(x + 16, 448, fill_w, 8), bar_color, bar_color, 4);
        }

        if let Some(error) = &desktop.appearance_error {
            self.label(Rect(x, 484, width, 18), error, 12, 500, p.amber);
        }
    }

    fn restore(&self, desktop: &Desktop, x: i32, width: i32, footer_y: i32) {
        let p = self.palette;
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
                if !desktop.taskbar.journal_readable()
                    && matches!(desktop.restore_filter, RestoreFilter::All | RestoreFilter::Taskbar)
                {
                    "Không đọc được mốc Taskbar. Chọn “Chi tiết” để xem lỗi hoặc “Kiểm tra lại mốc” để đọc lại."
                } else {
                    "Chưa có mốc khôi phục nào trong nhóm này. Mốc sẽ tự động được tạo trước lần ghi đầu tiên."
                },
                12,
                400,
                p.quiet,
            );
            TABLE_TOP + 54
        } else {
            let table = restore_table_fit(filtered.len(), footer_y, desktop.restore_page);
            let row_h = table.row_h;
            let visible = &filtered[table.rows.clone()];
            for (index, row) in visible.iter().enumerate() {
                let y = TABLE_TOP + index as i32 * (row_h + ROW_GAP);
                let is_last = table.pager_y.is_none() && index + 1 == visible.len();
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
            if let Some(bottom) = table.pager_y {
                self.card_rgb(Rect(x, bottom, width, row_h), p.container, p.container, 12);
                self.fill_rgb(Rect(x, bottom, width, 12), p.container);
                self.label(
                    Rect(x + c1, bottom, width - 260, row_h),
                    &format!(
                        "Mốc {}–{} trong {}  ·  Trang {}/{}",
                        table.rows.start + 1,
                        table.rows.end,
                        filtered.len(),
                        table.page + 1,
                        table.pages
                    ),
                    12,
                    600,
                    p.primary,
                );
                bottom + row_h + ROW_GAP
            } else {
                TABLE_TOP + visible.len() as i32 * (row_h + ROW_GAP)
            }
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
            "Tìm bằng tiếng Việt có dấu hoặc không dấu. Dùng phím ↑ và ↓ để chọn kết quả.",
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
                "Không tìm thấy cài đặt khớp từ khóa. Thử \"tự ẩn\", \"căn giữa\" hoặc \"khôi phục\".",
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

pub(super) struct RestoreTable {
    row_h: i32,
    rows: std::ops::Range<usize>,
    pub(super) page: usize,
    pub(super) pages: usize,
    pub(super) pager_y: Option<i32>,
}

/// Keep the native navigation buttons at the same height on every page.
pub(super) fn restore_table_fit(count: usize, footer_y: i32, requested: usize) -> RestoreTable {
    let span = footer_y - 12 - TABLE_TOP;
    let row_h = (span / count.max(1) as i32 - ROW_GAP).clamp(ROW_H_MIN, ROW_H_MAX);
    let capacity = (span / (row_h + ROW_GAP)).max(2) as usize;
    let paged = count > capacity;
    let per_page = capacity - usize::from(paged);
    let pages = count.div_ceil(per_page).max(1);
    let page = requested.min(pages - 1);
    let start = page * per_page;
    RestoreTable {
        row_h,
        rows: start..(start + per_page).min(count),
        page,
        pages,
        pager_y: paged.then_some(TABLE_TOP + per_page as i32 * (row_h + ROW_GAP)),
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
    if desktop.taskbar_background.can_restore() {
        let retry = !desktop.taskbar_background.editable();
        rows.push(RestoreRow {
            module: RestoreFilter::Taskbar,
            name: "Taskbar · Nền và bố cục".into(),
            current: if retry {
                "Chưa khôi phục"
            } else if desktop.taskbar_background.layout_only {
                "Chỉ bố cục"
            } else if !desktop.taskbar_background.appearance.rules.is_empty() {
                "Theo ứng dụng"
            } else if desktop.taskbar_background.appearance.adaptive {
                "Thích ứng"
            } else {
                "Cố định"
            }
            .into(),
            original: "Trước khi bật".into(),
            status: if retry { "Thử lại" } else { "Trong phiên" },
            warning: retry,
        });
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
        let Some(row) = desktop.explorer.row(setting) else {
            continue;
        };
        let format_value = |value| match value {
            Some(TxValue::On) => "Bật".into(),
            Some(TxValue::Off) => "Tắt".into(),
            Some(TxValue::Missing) => "Chưa thiết lập".into(),
            Some(TxValue::Number(1)) if setting == ExplorerSetting::LaunchTo => "This PC".into(),
            Some(TxValue::Number(2)) if setting == ExplorerSetting::LaunchTo => "Trang chủ".into(),
            Some(TxValue::Number(value)) => value.to_string(),
            None => "Không đọc được".into(),
        };
        let (status, warning) = if row.conflict {
            ("Xung đột", true)
        } else if row.current.is_none() {
            ("Không khả dụng", true)
        } else if row.record.pending {
            ("Chờ kiểm tra", true)
        } else {
            ("Sẵn sàng", false)
        };
        rows.push(RestoreRow {
            module: RestoreFilter::Explorer,
            name: format!("Explorer · {}", setting.label()),
            current: format_value(row.current),
            original: format_value(Some(row.record.original)),
            status,
            warning,
        });
    }
    if let Some(view) = desktop.window_manager.border_view.as_ref()
        && view.restore
    {
        let format_border = |value: Option<TxValue>| match value {
            Some(TxValue::On) => "Bật",
            Some(TxValue::Off) => "Tắt",
            Some(TxValue::Missing) => "Mặc định Windows",
            Some(TxValue::Number(_)) => "Giá trị tùy chỉnh",
            None => "Không đọc được",
        };
        let (status, warning) = if view.conflict {
            ("Xung đột", true)
        } else if view.pending {
            ("Chờ kiểm tra", true)
        } else {
            ("Sẵn sàng", false)
        };
        rows.push(RestoreRow {
            module: RestoreFilter::WindowManager,
            name: "Cửa sổ · Viền cửa sổ ứng dụng".into(),
            current: format_border(view.value).into(),
            original: format_border(view.original).into(),
            status,
            warning,
        });
    }
    rows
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
    let current = super::appearance::slider_offset(desktop.opacity);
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

fn page_breadcrumb(page: Page) -> &'static str {
    match page {
        Page::Taskbar | Page::WindowManager | Page::Transparency | Page::Glass | Page::Apps => {
            "CustomizeWindows  ›  Trang chủ"
        }
        Page::Appearance | Page::Profiles | Page::Restore => "CustomizeWindows  ›  Cài đặt",
        Page::Search => "CustomizeWindows  ›  Tìm kiếm nhanh (Ctrl+K)",
    }
}

fn footer_meta(desktop: &Desktop) -> (Icon, String, bool) {
    match desktop.page {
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
        Page::Glass => (Icon::Shield, if desktop.glass.note.is_empty() {"Chỉ lưu mức đã áp dụng. Thoát ứng dụng sẽ trả nền gốc.".into()} else {desktop.glass.note.clone()},false),
        Page::Transparency => (Icon::Opacity, desktop.transparency.status(desktop.build), desktop.transparency.session.failed),
        Page::WindowManager => {
            if desktop.window_manager.failed && !desktop.window_manager.message.is_empty() {
                return (Icon::Info, desktop.window_manager.message.clone(), true);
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
        Page::Apps => (Icon::Info, desktop.apps.download_root.as_ref().map_or_else(
            || "Nơi tải bộ cài  ·  Downloads\\CustomizeWindows".into(),
            |path| format!("Nơi tải bộ cài  ·  {}",path.display())),false),
        Page::Profiles => (
            Icon::Shield,
            "Lưu cục bộ tại LocalAppData\\CustomizeWindows\\profiles-v1.txt · Khóa độc quyền khi ghi".into(),
            false,
        ),
        Page::Restore if !desktop.taskbar.journal_readable() => (
            Icon::Info,
            "Không đọc được mốc Taskbar.".into(),
            true,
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
        let state = if desktop.tray {
            "Đang chạy ở khay"
        } else {
            "Chế độ cửa sổ"
        };
        let chip_text = desktop
            .ram_mib
            .map_or_else(|| state.to_owned(), |m| format!("{state} · {m:.0} MiB"));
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
        Rect(
            rail + 52,
            footer_y,
            pane_w - if desktop.page == Page::Apps { 484 } else { 376 },
            FOOTER_HEIGHT,
        ),
        &f_text,
        12,
        if f_highlight { 600 } else { 400 },
        if f_highlight { p.primary } else { p.quiet },
    );

    // Page content
    let x = desktop.left(&viewport);
    let width = viewport.width - 28 - x;
    match desktop.page {
        Page::Taskbar => canvas.taskbar(desktop, x, width),
        Page::WindowManager => canvas.window_manager(desktop, x, width),
        Page::Transparency => canvas.transparency(desktop, x, width),
        Page::Glass => canvas.glass(desktop, x, width),
        Page::Apps => canvas.apps(&desktop.apps, x, width),
        Page::Profiles => canvas.profiles(desktop, x, width),
        Page::Restore => canvas.restore(desktop, x, width, footer_y),
        Page::Appearance => canvas.appearance(desktop, x, width, dc, &viewport),
        Page::Search => canvas.search_page(desktop, x, width),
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
    fn app_icons_keep_their_color_and_stay_inside_the_row() {
        use super::{Canvas, color};
        use std::ptr::{null, null_mut};
        use windows_sys::Win32::Graphics::Gdi::*;

        // SAFETY: This thread owns the offscreen DC and 32-bit bitmap. The
        // previous bitmap is selected back before either object is released.
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            assert!(!dc.is_null());
            let bitmap = CreateBitmap(96, 96, 1, 32, null());
            assert!(!bitmap.is_null());
            let old = SelectObject(dc, bitmap);
            for dark in [false, true] {
                for scale in [1.0, 1.5, 2.0] {
                    let canvas = Canvas::new(dc, scale, dark);
                    let bg = canvas.palette.container;
                    canvas.fill_rgb(Rect(0, 0, 44, 40), bg);
                    canvas.app_icon("Google.Chrome", 6, 20);
                    let sample =
                        |x, y| GetPixel(dc, (x as f64 * scale) as i32, (y as f64 * scale) as i32);
                    let [red, _, blue, _] = sample(21, 20).to_le_bytes();
                    assert!(blue > red);
                    assert_eq!(sample(21, 1), color(bg));
                    assert_eq!(sample(21, 39), color(bg));
                    assert_eq!(sample(39, 20), color(bg));
                }
            }
            SelectObject(dc, old);
            DeleteObject(bitmap);
            DeleteDC(dc);
        }
    }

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
    fn restore_pages_cover_every_record_once_and_stay_above_the_footer() {
        for footer_y in [HEIGHT - FOOTER_HEIGHT, 750, 1080] {
            for count in 0..=40 {
                let first = restore_table_fit(count, footer_y, 0);
                let mut seen = Vec::new();
                for page in 0..first.pages {
                    let table = restore_table_fit(count, footer_y, page);
                    assert_eq!(table.page, page);
                    assert_eq!(table.pager_y, first.pager_y);
                    assert!((ROW_H_MIN..=ROW_H_MAX).contains(&table.row_h));
                    let step = table.row_h + ROW_GAP;
                    let end = TABLE_TOP + table.rows.len() as i32 * step;
                    assert!(end <= table.pager_y.unwrap_or(footer_y - 12));
                    if let Some(y) = table.pager_y {
                        assert!(y + step <= footer_y - 12);
                    }
                    seen.extend(table.rows);
                }
                assert_eq!(seen, (0..count).collect::<Vec<_>>());
                let last = restore_table_fit(count, footer_y, usize::MAX);
                assert_eq!(last.page, first.pages - 1);
                assert_eq!(last.rows.end, count);
            }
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
    fn restore_table_only_reserves_a_pager_when_needed() {
        let footer = HEIGHT - FOOTER_HEIGHT;
        let short = restore_table_fit(11, footer, 2);
        assert_eq!(short.rows, 0..11);
        assert_eq!(short.pager_y, None);
        let count = super::Setting::ALL.len() + 3;
        let last = restore_table_fit(count, footer, 2);
        assert_eq!(last.rows, 20..count);
        assert_eq!(last.pages, 3);
    }
}
