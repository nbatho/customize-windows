//! Native desktop shell. Prototype hooks remain in the laboratory entry point.
mod advanced;
mod appearance;
mod clock;
mod cursors;
mod desktop_mode;
mod dropdown;
mod explorer;
mod fast;
mod frame;
mod icons;
mod live;
mod paint;
mod profiles;
mod registry_panel;
mod search;
mod start;
mod taskbar;
mod theme;
mod theme_pack;
mod wallpaper;
mod window_manager;

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::io;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::{Duration, Instant};

use customize_windows_core::clock::{ClockConfig, Corner as ClockCorner, FontScale as ClockScale};
use customize_windows_core::explorer_settings::{
    Setting as ExplorerSetting, Value as ExplorerValue,
};
use customize_windows_core::live_wallpaper::Rule;
use customize_windows_core::start_settings::{Setting as StartSetting, Value as StartValue};
use customize_windows_core::taskbar::WindowsBuild;
use customize_windows_core::taskbar_settings::{Setting, Value};
use customize_windows_core::theme::{Setting as ThemeSetting, Value as ThemeValue};
use customize_windows_core::theme_pack::{ModuleLocks, module_locks};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_NOFOCUSRECT, ODS_SELECTED};
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, GetKeyState, IsWindowEnabled, ReleaseCapture, SetActiveWindow, SetCapture,
    SetFocus, TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent, VK_CONTROL, VK_DOWN,
    VK_ESCAPE, VK_K, VK_RETURN, VK_UP,
};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use super::live_wallpaper::{Controller as LiveController, LIVE_TIMER};
use super::reveal::Attempt;
use super::switch_event::{SWITCH_COMPLETE, SwitchEvent};
use super::taskbar_settings::Settings;
use super::{advanced_events, journal, reveal, taskbar_background};
use fast::FastReveal;
use frame::Viewport;
use paint::{
    Canvas, CaptionKind, Icon, Palette, Rect, SidebarPalette, StartLayoutCard, Style, Surface,
    SwitchNote,
};
use taskbar::{Action, Panel};

const CLASS: *const u16 = w!("CustomizeWindows.Desktop");
const APPLICATION_ICON: *const u16 = 101 as *const u16;
const INSTANCE: &str = "Local\\CustomizeWindows.Desktop";
const TRAY: u32 = WM_APP + 1;
const REVEAL: u32 = WM_APP + 2;
const EXIT_DESKTOP: u32 = WM_APP + 3;
const REFRESH_SETTINGS: u32 = WM_APP + 4;
const SETTINGS_FINISHED: u32 = WM_APP + 5;
const REVEAL_AFTER_MINIMIZE: u32 = WM_APP + 6;
const WALLPAPER_FINISHED: u32 = WM_APP + 8;
const ICONS_FINISHED: u32 = WM_APP + 9;
const THEME_FINISHED: u32 = WM_APP + 10;
const START_FINISHED: u32 = WM_APP + 11;
pub(super) const LIVE_EVENT: u32 = WM_APP + 12;
pub(super) const LIVE_RECHECK: u32 = WM_APP + 13;
pub(super) const ADVANCED_RECHECK: u32 = WM_APP + 14;
const CLOCK_TIMER_FAILED: u32 = WM_APP + 15;
const CURSORS_FINISHED: u32 = WM_APP + 16;
const THEME_PACK_FINISHED: u32 = WM_APP + 17;
const EXPLORER_FINISHED: u32 = WM_APP + 18;
const PROFILES_FINISHED: u32 = WM_APP + 19;
const WIDTH: i32 = 1200;
const HEIGHT: i32 = 680;
const CAPTION_HEIGHT: i32 = 44;
const FOOTER_HEIGHT: i32 = 54;
const SIDEBAR_EXPANDED: i32 = 252;
const SIDEBAR_COLLAPSED: i32 = 64;
const SIDEBAR_INSET: i32 = 12;
const NAV_ROW_HEIGHT: i32 = 30;
const TRAY_ICON_ID: u32 = 1;
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
const EM_SETSEL: u32 = 0x00B1;
const EM_SETCUEBANNER: u32 = 0x1501;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_NCMOUSELEAVE: u32 = 0x02A2;
const SLIDER_WIDTH: i32 = 180;
const SLIDER_Y: i32 = 242;
const MIN_OPACITY: u8 = 20;
// Temporarily hide features above Low–Medium-Low risk (undocumented WorkerW live wallpaper
// and build-specific internal Shell_TrayWnd fast-reveal / Alt+Tab signals) while preserving
// backend cleanup and restore paths.
pub(super) const SHOW_HIGH_RISK_FEATURES: bool = false;

const NAV: usize = 100;
const START_NAV: usize = 103;
const SIDEBAR: usize = 104;
const OPACITY_DOWN: usize = 105;
const OPACITY_UP: usize = 106;
const MINIMIZE: usize = 107;
const MAXIMIZE: usize = 108;
const CLOSE: usize = 109;
const SETTINGS: usize = 112;
const RESTORE: usize = 113;
const APPLY: usize = 114;
const BACK: usize = 115;
const HIDE: usize = 116;
const EXIT: usize = 117;
const OPEN: usize = 118;
const AUTO_HIDE: usize = 119;
const TRANSPARENCY: usize = 120;
const RESTORE_SETTINGS: usize = 121;
const FAST_REVEAL: usize = 123;
const APPEARANCE: usize = 124;
const LIGHT: usize = 125;
const DARK: usize = 126;
const DETAILS: usize = 127;
const ALT_TAB: usize = 128;
const WALLPAPER_NAV: usize = 129;
const TASKBAR_OPTION: usize = 130;
const ICONS_NAV: usize = 137;
const THEME_NAV: usize = 138;
const FOLLOW_WINDOWS: usize = 139;
const TASKBAR_OPTIONS: [Setting; 7] = [
    Setting::Alignment,
    Setting::Search,
    Setting::Combine,
    Setting::CombineSecondary,
    Setting::Widgets,
    Setting::TaskView,
    Setting::ClockSeconds,
];
const LAST_TASKBAR_OPTION: usize = TASKBAR_OPTION + TASKBAR_OPTIONS.len() - 1;
const LAST_RULE: usize = live::FIRST_RULE + Rule::ALL.len() - 1;
const WIDGETS: usize = 220;
const TOGGLE_CLOCK: usize = 221;
const TOGGLE_DESKTOP_MODE: usize = 222;
const HOME_NAV: usize = 225;
const WALLPAPER_PICK_FILE: usize = 226;
const EXPLORER_NAV: usize = 228;
const WINDOW_MANAGER_NAV: usize = 229;
const HOME_WM_CENTER: usize = 280;
const HOME_WM_TOPMOST: usize = 281;
const HOME_OPEN_WM: usize = 282;
const HOME_OPEN_EXPLORER: usize = 283;
const HOME_OPEN_TASKBAR: usize = 284;
const HOME_OPEN_RESTORE_HERO: usize = 285;
const HOME_OPEN_WALLPAPER: usize = 286;
const HOME_OPEN_THEME: usize = 287;
const HOME_OPEN_ICONS: usize = 288;
const HOME_OPEN_CURSORS: usize = 289;

// New M3 v2 interactive IDs (300+) — strictly disjoint from all module IDs.
const SEARCH_TRIGGER: usize = 300;
const SEARCH_EDIT_ID: usize = 301;
const SEARCH_CLOSE: usize = 302;
const SEARCH_EXPAND_SIDEBAR: usize = 303;
const SEARCH_RESULT_BASE: usize = 310;
const SEARCH_RESULT_MAX: usize = 5;
const SEARCH_RESULT_LAST: usize = SEARCH_RESULT_BASE + SEARCH_RESULT_MAX - 1;

const HOME_OPEN_RESTORE_FOOTER: usize = 320;
const TASKBAR_ALIGN_LEFT: usize = 321;
const TASKBAR_ALIGN_CENTER: usize = 322;
const TASKBAR_EXPANDER: usize = 323;
const TASKBAR_DISCARD: usize = 326;
const TASKBAR_EXT_BASE: usize = 400;
const TASKBAR_EXT_OPTIONS: [Setting; 10] = [
    Setting::AccentOnTaskbar,
    Setting::Animations,
    Setting::Badges,
    Setting::ShowDesktopButton,
    Setting::AeroPeek,
    Setting::EndTask,
    Setting::MultiMonitorEnabled,
    Setting::MultiMonitorMode,
    Setting::ThumbnailHoverDelay,
    Setting::JumpListMax,
];
const LAST_TASKBAR_EXT_OPTION: usize = TASKBAR_EXT_BASE + TASKBAR_EXT_OPTIONS.len() - 1;
const TASKBAR_GROUP_BASE: usize = 410;
const TASKBAR_GROUP_LABELS: [&str; 5] = [
    if SHOW_HIGH_RISK_FEATURES {
        "Hiện nhanh & Nút"
    } else {
        "Nút & Đồng hồ"
    },
    "Hiển thị",
    "Đa màn hình",
    "Tự ẩn theo cửa sổ",
    "Nền Taskbar",
];
const TASKBAR_GROUP_TOP: i32 = 306;
const TASKBAR_GROUP_STRIDE: i32 = 30;
const TASKBAR_GROUP_HEIGHTS: [i32; TASKBAR_GROUP_LABELS.len()] = [128, 156, 128, 150, 62];
const TASKBAR_RULES_GROUP: usize = 3;
const TASKBAR_RULES_HINT_OFFSET: i32 = 126;

fn taskbar_group_content_y(group: usize) -> i32 {
    TASKBAR_GROUP_TOP + (group as i32 + 1) * TASKBAR_GROUP_STRIDE
}

fn taskbar_advanced_bottom(expanded: bool, group: Option<usize>) -> i32 {
    if !expanded {
        return 308;
    }
    TASKBAR_GROUP_TOP
        + TASKBAR_GROUP_LABELS.len() as i32 * TASKBAR_GROUP_STRIDE
        + group.map_or(0, |group| TASKBAR_GROUP_HEIGHTS[group])
        + 4
}
const TASKBAR_GROUP_LAST: usize = TASKBAR_GROUP_BASE + TASKBAR_GROUP_LABELS.len() - 1;
const WALLPAPER_TAB_STATIC: usize = 327;
const WALLPAPER_TAB_LIVE: usize = 328;
const ICON_TILE_BASE: usize = 340;
const ICON_TILE_MAX: usize = 6;
const ICON_TILE_LAST: usize = ICON_TILE_BASE + ICON_TILE_MAX - 1;
const ICON_ROW_RESTORE_BASE: usize = 350;
const ICON_ROW_RESTORE_LAST: usize = ICON_ROW_RESTORE_BASE + 1;
const CLOSE_TO_TRAY_ON: usize = 355;
const CLOSE_TO_TRAY_OFF: usize = 356;
const REFRESH_METRICS: usize = 357;
const RESTORE_OPEN_FOLDER: usize = 358;
const RESTORE_RECHECK: usize = 359;
const RESTORE_FILTER_BASE: usize = 360;
const RESTORE_FILTER_LAST: usize = RESTORE_FILTER_BASE + 7;
const RESTORE_NAV: usize = 370;
const CURSORS_NAV: usize = 371;
const CLOCK_CORNER_BASE: usize = 480;
const CLOCK_CORNER_LAST: usize = CLOCK_CORNER_BASE + 3;
const CLOCK_SIZE_BASE: usize = 484;
const CLOCK_SIZE_LAST: usize = CLOCK_SIZE_BASE + 2;
const CLOCK_DATE_ON: usize = 487;
const CLOCK_DATE_OFF: usize = 488;

pub(super) const NAV_GROUPS: &[(&str, i32)] = &[
    ("THANH TÁC VỤ & CỬA SỔ", 126),
    ("CÁ NHÂN HÓA", 282),
    ("KHÔNG GIAN & AN TOÀN", 438),
];

const NAV_ITEMS: &[(usize, &str, Page, i32)] = &[
    (HOME_NAV, "Trang chủ", Page::Home, 90),
    (NAV, "Taskbar", Page::Taskbar, 146),
    (
        WINDOW_MANAGER_NAV,
        "Quản lý cửa sổ",
        Page::WindowManager,
        179,
    ),
    (EXPLORER_NAV, "File Explorer", Page::Explorer, 212),
    (START_NAV, "Menu Start", Page::Start, 245),
    (WALLPAPER_NAV, "Hình nền", Page::Wallpaper, 302),
    (THEME_NAV, "Chủ đề Windows", Page::Theme, 335),
    (ICONS_NAV, "Biểu tượng", Page::Icons, 368),
    (CURSORS_NAV, "Con trỏ chuột", Page::Cursors, 401),
    (WIDGETS, "Widget desktop", Page::Widgets, 458),
    (profiles::NAV, "Hồ sơ cá nhân", Page::Profiles, 491),
    (RESTORE_NAV, "Khôi phục", Page::Restore, 524),
    (APPEARANCE, "Cài đặt", Page::Appearance, 557),
];

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum RestoreFilter {
    All,
    Taskbar,
    Explorer,
    Start,
    Wallpaper,
    Theme,
    Icons,
    Cursors,
}

impl RestoreFilter {
    const ALL: [Self; 8] = [
        Self::All,
        Self::Taskbar,
        Self::Explorer,
        Self::Start,
        Self::Wallpaper,
        Self::Theme,
        Self::Icons,
        Self::Cursors,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::All => "Tất cả",
            Self::Taskbar => "Taskbar",
            Self::Explorer => "Explorer",
            Self::Start => "Start",
            Self::Wallpaper => "Hình nền",
            Self::Theme => "Chủ đề",
            Self::Icons => "Biểu tượng",
            Self::Cursors => "Con trỏ",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Page {
    Home,
    Taskbar,
    WindowManager,
    Explorer,
    Start,
    Wallpaper,
    LiveWallpaper,
    Theme,
    Icons,
    Cursors,
    Widgets,
    Profiles,
    Restore,
    Appearance,
    Search,
}

impl Page {
    pub(super) fn sidebar_page(self) -> Self {
        match self {
            Self::LiveWallpaper => Self::Wallpaper,
            page => page,
        }
    }
}

#[derive(Clone)]
struct Button {
    window: HWND,
    id: usize,
    rect: Rect,
    label: Cow<'static, str>,
    style: Style,
    enabled: bool,
    visible: bool,
}

struct Desktop {
    build: Option<WindowsBuild>,
    page: Page,
    previous_page: Page,
    collapsed: bool,
    opacity: u8,
    close_to_tray: bool,
    appearance_theme: appearance::Theme,
    dark: bool,
    sidebar_palette: SidebarPalette,
    appearance_error: Option<String>,
    ram_mib: f64,
    clock: Option<clock::Clock>,
    clock_config: ClockConfig,
    clock_error: Option<String>,
    dragging_opacity: bool,
    taskbar_advanced_expanded: bool,
    taskbar_group: Option<usize>,
    restore_filter: RestoreFilter,
    search_edit: HWND,
    wm_exc_edit: HWND,
    profile_edit: HWND,
    search_brush: HBRUSH,
    search_font: HFONT,
    search_query: String,
    search_results: Vec<usize>,
    search_selected: usize,
    taskbar: Panel,
    explorer: explorer::Panel,
    window_manager: window_manager::Panel,
    start: start::Panel,
    wallpaper: wallpaper::Panel,
    icons: icons::Panel,
    theme: theme::Panel,
    theme_pack: theme_pack::Panel,
    pending_pack_apply: Option<(String, Option<std::path::PathBuf>, Option<u32>)>,
    cursors: cursors::Panel,
    profiles: profiles::Panel,
    live: LiveController,
    advanced: advanced::Advanced,
    taskbar_background: taskbar_background::Background,
    fast: FastReveal,
    switch_event: Option<SwitchEvent>,
    exit_after_operation: bool,
    tray: bool,
    desktop_mode: Option<desktop_mode::Mode>,
    minimize_attention: bool,
    buttons: Vec<Button>,
    layout_scale: f64,
}

static ORIG_BUTTON_PROC: AtomicIsize = AtomicIsize::new(0);

thread_local! {
    static DESKTOP: RefCell<Option<Desktop>> = const { RefCell::new(None) };
    static HOVER_BUTTON: Cell<HWND> = const { Cell::new(null_mut()) };
    static WALLPAPER_COMPLETION_DEFERRED: Cell<bool> = const { Cell::new(false) };
    static ICONS_COMPLETION_DEFERRED: Cell<bool> = const { Cell::new(false) };
    static THEME_COMPLETION_DEFERRED: Cell<bool> = const { Cell::new(false) };
    static START_COMPLETION_DEFERRED: Cell<bool> = const { Cell::new(false) };
    static EXPLORER_COMPLETION_DEFERRED: Cell<bool> = const { Cell::new(false) };
    static CURSORS_COMPLETION_DEFERRED: Cell<bool> = const { Cell::new(false) };
    static THEME_PACK_COMPLETION_DEFERRED: Cell<bool> = const { Cell::new(false) };
    static PROFILES_COMPLETION_DEFERRED: Cell<bool> = const { Cell::new(false) };
    static LIVE_EVENT_DEFERRED: Cell<bool> = const { Cell::new(false) };
    static LIVE_RECHECK_DEFERRED: Cell<bool> = const { Cell::new(false) };
    static DEFERRED_ADVANCED: Cell<bool> = const { Cell::new(false) };
    static DEFERRED_SETTINGS: Cell<bool> = const { Cell::new(false) };
    static DEFERRED_CLOCK_FAILURE: Cell<usize> = const { Cell::new(0) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
    static DEFERRED_TASKBAR_CREATED: Cell<bool> = const { Cell::new(false) };
}

unsafe extern "system" fn button_subclass_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            if HOVER_BUTTON.get() != hwnd {
                let prev = HOVER_BUTTON.replace(hwnd);
                // SAFETY: `prev` and `hwnd` are owned child button HWNDs on this GUI thread.
                unsafe {
                    if !prev.is_null() && IsWindow(prev) != 0 {
                        InvalidateRect(prev, null(), 0);
                    }
                    let mut tme = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: hwnd,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut tme);
                    InvalidateRect(hwnd, null(), 0);
                }
            }
        }
        WM_MOUSELEAVE => {
            if HOVER_BUTTON.get() == hwnd {
                HOVER_BUTTON.set(null_mut());
                // SAFETY: `hwnd` is this live button window on the GUI thread.
                unsafe { InvalidateRect(hwnd, null(), 0) };
            }
        }
        WM_DESTROY => {
            if HOVER_BUTTON.get() == hwnd {
                HOVER_BUTTON.set(null_mut());
            }
        }
        WM_NCHITTEST => {
            // Snap Layouts only answers the top-level window's WM_NCHITTEST, and
            // a child window under the cursor keeps the parent from being asked.
            // Falling through hands the mouse to the frame, which reports
            // HTMAXBUTTON and drives this button's hover and click itself.
            // SAFETY: `hwnd` is this live child button on the GUI thread.
            if unsafe { GetDlgCtrlID(hwnd) } as usize == MAXIMIZE {
                // Via i32 because HTTRANSPARENT is -1: widening it straight
                // to isize would send 0xFFFFFFFF on 64-bit if the binding is
                // unsigned.
                return HTTRANSPARENT as i32 as LRESULT;
            }
        }
        WM_SETCURSOR => {
            // SAFETY: IDC_HAND is a shared system cursor; IsWindowEnabled reads this HWND.
            unsafe {
                if IsWindowEnabled(hwnd) != 0 {
                    SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                    return 1;
                }
            }
        }
        _ => {}
    }
    let orig = ORIG_BUTTON_PROC.load(Ordering::Acquire);
    if orig != 0 {
        // SAFETY: `orig` is the original built-in BUTTON WndProc returned by SetWindowLongPtrW.
        let proc_fn: WNDPROC = unsafe { std::mem::transmute(orig) };
        unsafe { CallWindowProcW(proc_fn, hwnd, msg, wparam, lparam) }
    } else {
        // SAFETY: Fallback to DefWindowProcW if original proc wasn't captured.
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
}

fn subclass_button(hwnd: HWND) {
    // SAFETY: `button_subclass_proc` has matching `WNDPROC` ABI and lives for the process lifetime.
    // All built-in BUTTON controls share the same class WndProc on this UI thread.
    unsafe {
        let prev = SetWindowLongPtrW(
            hwnd,
            GWLP_WNDPROC,
            button_subclass_proc as *const () as isize,
        );
        if prev != 0 && prev != button_subclass_proc as *const () as isize {
            let _ =
                ORIG_BUTTON_PROC.compare_exchange(0, prev, Ordering::Release, Ordering::Relaxed);
        }
    }
}

/// Layout-space box of the caption maximize button. The hit test reports
/// `HTMAXBUTTON` over exactly these pixels so Windows 11 opens its Snap Layouts
/// flyout, which is only offered to the top-level window.
fn maximize_box(width: i32) -> Rect {
    Rect(width - 78, 8, 32, 28)
}

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain([0]).collect()
}

enum ShellLaunchError {
    Com,
    Shell,
}

fn launch_shell_page(window: HWND, target: &str) -> Result<(), ShellLaunchError> {
    let target = wide(target);
    // SAFETY: COM is opened and balanced on this GUI thread. The target is
    // NUL terminated and ShellExecuteW borrows it and the parent HWND.
    unsafe {
        let flags = (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32;
        if CoInitializeEx(null(), flags) < 0 {
            return Err(ShellLaunchError::Com);
        }
        let result = ShellExecuteW(
            window,
            w!("open"),
            target.as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        ) as isize;
        CoUninitialize();
        if result > 32 {
            Ok(())
        } else {
            Err(ShellLaunchError::Shell)
        }
    }
}

fn show_shell_error(window: HWND, error: &str) {
    let message = wide(error);
    // SAFETY: Both UTF-16 strings are NUL terminated and live until the dialog closes.
    unsafe {
        MessageBoxW(
            window,
            message.as_ptr(),
            w!("CustomizeWindows"),
            MB_OK | MB_ICONWARNING,
        );
    }
}

fn open_shell_page(window: HWND, target: &str, error: &str) {
    if launch_shell_page(window, target).is_err() {
        show_shell_error(window, error);
    }
}

impl Desktop {
    fn busy(&self) -> bool {
        self.taskbar.busy()
            || self.explorer.busy()
            || self.start.busy()
            || self.wallpaper.busy()
            || self.icons.busy()
            || self.theme.busy()
            || self.theme_pack.busy()
            || self.cursors.busy()
            || self.profiles.busy()
            || self.live.active()
    }

    pub(super) fn locks(&self) -> ModuleLocks {
        module_locks(
            self.theme_pack.active(),
            self.theme_pack.busy(),
            self.wallpaper.busy() || self.theme.busy() || self.cursors.busy(),
            self.live.active(),
        )
    }

    fn clock_available(&self) -> bool {
        self.build.is_some_and(WindowsBuild::is_lab_target)
    }

    fn minimize_attention(&mut self, window: HWND) {
        if !self.minimize_attention && reveal::hidden_after_minimize(window) {
            self.minimize_attention = true;
            flash_taskbar_button(window, FLASHW_TRAY, 1);
        }
    }

    fn clear_minimize_attention(&mut self, window: HWND) {
        if std::mem::take(&mut self.minimize_attention) {
            flash_taskbar_button(window, FLASHW_STOP, 0);
        }
    }

    fn slider_x(&self, viewport: &Viewport) -> i32 {
        (viewport.width - 318).max(self.left(viewport) + 210)
    }

    fn save_appearance(&mut self) {
        self.appearance_error =
            appearance::save(self.opacity, self.appearance_theme, self.close_to_tray)
                .err()
                .map(|error| format!("Không lưu được giao diện. {error}"));
    }

    fn sidebar_pixels(&self, viewport: &Viewport) -> i32 {
        viewport.dip_to_px(if self.collapsed {
            SIDEBAR_COLLAPSED
        } else {
            SIDEBAR_EXPANDED
        })
    }

    fn left(&self, viewport: &Viewport) -> i32 {
        viewport.px_to_layout(self.sidebar_pixels(viewport)) + 28
    }

    fn refresh_sidebar_palette(&mut self, window: HWND) {
        let palette = SidebarPalette::read(self.dark);
        if self.sidebar_palette == palette {
            return;
        }
        self.sidebar_palette = palette;
        self.rebuild_search_brush();
        // SAFETY: The parent and its controls are owned by this GUI thread. The
        // accent reaches filled buttons and badges too, so every control is
        // repainted rather than only the rail.
        unsafe {
            InvalidateRect(window, null(), 0);
            for button in &self.buttons {
                InvalidateRect(button.window, null(), 0);
            }
        }
    }

    fn rebuild_search_brush(&mut self) {
        // SAFETY: Delete previous brush if owned and create a new solid brush for WM_CTLCOLOREDIT.
        unsafe {
            if !self.search_brush.is_null() {
                DeleteObject(self.search_brush);
            }
            let pal = Palette::for_mode(self.dark);
            self.search_brush = CreateSolidBrush(paint::color(pal.high));
        }
    }

    fn sync_search_edit(&mut self, window: HWND, viewport: &Viewport) {
        let show = self.page == Page::Search;
        if !show {
            if !self.search_edit.is_null() {
                // SAFETY: Owned child EDIT control on this GUI thread.
                unsafe { ShowWindow(self.search_edit, SW_HIDE) };
            }
            return;
        }
        let left = self.left(viewport);
        let width = viewport.width - 28 - left;
        let rect = Rect(left + 48, 136, (width - 236).max(160), 26).scaled(viewport.scale);
        // SAFETY: Owned child EDIT control & font created and managed on this GUI thread.
        unsafe {
            if self.search_edit.is_null() {
                let instance = GetModuleHandleW(null());
                self.search_edit = CreateWindowExW(
                    0,
                    w!("EDIT"),
                    w!(""),
                    WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    window,
                    SEARCH_EDIT_ID as HMENU,
                    instance,
                    null(),
                );
                self.rebuild_search_brush();
                if !self.search_edit.is_null() {
                    let cue = w!("Nhập tên cài đặt (vd: tự ẩn, hình nền, căn giữa)...");
                    SendMessageW(self.search_edit, EM_SETCUEBANNER, 1, cue as isize);
                }
            } else {
                MoveWindow(
                    self.search_edit,
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    1,
                );
            }
            if !self.search_edit.is_null() {
                let font_size = (15.0 * viewport.scale).round().max(10.0) as i32;
                if !self.search_font.is_null() {
                    DeleteObject(self.search_font);
                }
                self.search_font = CreateFontW(
                    -font_size,
                    0,
                    0,
                    0,
                    600,
                    0,
                    0,
                    0,
                    DEFAULT_CHARSET as u32,
                    OUT_DEFAULT_PRECIS as u32,
                    CLIP_DEFAULT_PRECIS as u32,
                    CLEARTYPE_QUALITY as u32,
                    DEFAULT_PITCH as u32,
                    w!("Segoe UI"),
                );
                if !self.search_font.is_null() {
                    SendMessageW(self.search_edit, WM_SETFONT, self.search_font as usize, 1);
                }
                ShowWindow(self.search_edit, SW_SHOWNA);
                InvalidateRect(self.search_edit, null(), 1);
            }
        }
    }

    fn sync_inline_edits(&mut self, window: HWND, viewport: &Viewport) {
        self.sync_search_edit(window, viewport);
        self.sync_wm_exc_edit(window, viewport);
        self.sync_profile_edit(window, viewport);
    }

    fn sync_profile_edit(&mut self, window: HWND, viewport: &Viewport) {
        let show = self.page == Page::Profiles;
        if !show {
            if !self.profile_edit.is_null() {
                // SAFETY: Owned child EDIT control on this GUI thread.
                unsafe { ShowWindow(self.profile_edit, SW_HIDE) };
            }
            return;
        }
        let left = self.left(viewport);
        let width = viewport.width - 28 - left;
        let edit_x = left + 22;
        let edit_w = (width - 196).max(180);
        let rect = Rect(edit_x, 140, edit_w, 22).scaled(viewport.scale);
        // SAFETY: Owned child EDIT control & shared brush/font on this GUI thread.
        unsafe {
            if self.profile_edit.is_null() {
                let instance = GetModuleHandleW(null());
                self.profile_edit = CreateWindowExW(
                    0,
                    w!("EDIT"),
                    w!(""),
                    WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    window,
                    profiles::NAME_EDIT as HMENU,
                    instance,
                    null(),
                );
                if self.search_brush.is_null() {
                    self.rebuild_search_brush();
                }
                if !self.profile_edit.is_null() {
                    let cue = w!("Đặt tên hồ sơ mới (vd: Làm việc, Tập trung, Trình chiếu)...");
                    SendMessageW(self.profile_edit, EM_SETCUEBANNER, 1, cue as isize);
                }
            } else {
                MoveWindow(
                    self.profile_edit,
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    1,
                );
            }
            if !self.profile_edit.is_null() {
                let font_size = (13.0 * viewport.scale).round().max(10.0) as i32;
                if self.search_font.is_null() {
                    self.search_font = CreateFontW(
                        -font_size,
                        0,
                        0,
                        0,
                        500,
                        0,
                        0,
                        0,
                        DEFAULT_CHARSET as u32,
                        OUT_DEFAULT_PRECIS as u32,
                        CLIP_DEFAULT_PRECIS as u32,
                        CLEARTYPE_QUALITY as u32,
                        DEFAULT_PITCH as u32,
                        w!("Segoe UI"),
                    );
                }
                if !self.search_font.is_null() {
                    SendMessageW(self.profile_edit, WM_SETFONT, self.search_font as usize, 1);
                }
                ShowWindow(self.profile_edit, SW_SHOWNA);
                InvalidateRect(self.profile_edit, null(), 1);
            }
        }
    }

    fn submit_profile_save_new(&mut self, window: HWND) {
        if self.profile_edit.is_null() || self.busy() {
            return;
        }
        let mut buf = [0u16; 128];
        // SAFETY: `self.profile_edit` is a live owned EDIT child on this GUI thread.
        let len = unsafe { GetWindowTextW(self.profile_edit, buf.as_mut_ptr(), buf.len() as i32) };
        let name = if len > 0 {
            String::from_utf16_lossy(&buf[..len as usize])
        } else {
            String::new()
        };
        self.profiles.start_save_new(
            window,
            name,
            self.build,
            self.window_manager.config.clone(),
            self.clock_config,
        );
        self.layout(window);
    }

    fn sync_wm_exc_edit(&mut self, window: HWND, viewport: &Viewport) {
        let show = self.page == Page::WindowManager;
        if !show {
            if !self.wm_exc_edit.is_null() {
                // SAFETY: Owned child EDIT control on this GUI thread.
                unsafe { ShowWindow(self.wm_exc_edit, SW_HIDE) };
            }
            return;
        }
        let left = self.left(viewport);
        let width = viewport.width - 28 - left;
        let edit_x = left + 196;
        let edit_w = (width - 486).max(120);
        let rect = Rect(edit_x, 408, edit_w, 22).scaled(viewport.scale);
        // SAFETY: Owned child EDIT control & shared font/brush on this GUI thread.
        unsafe {
            if self.wm_exc_edit.is_null() {
                let instance = GetModuleHandleW(null());
                self.wm_exc_edit = CreateWindowExW(
                    0,
                    w!("EDIT"),
                    w!(""),
                    WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    window,
                    window_manager::EXC_EDIT as HMENU,
                    instance,
                    null(),
                );
                if self.search_brush.is_null() {
                    self.rebuild_search_brush();
                }
                if !self.wm_exc_edit.is_null() {
                    let cue = w!("vd: obs64.exe");
                    SendMessageW(self.wm_exc_edit, EM_SETCUEBANNER, 1, cue as isize);
                }
            } else {
                MoveWindow(
                    self.wm_exc_edit,
                    rect.left,
                    rect.top,
                    rect.right - rect.left,
                    rect.bottom - rect.top,
                    1,
                );
            }
            if !self.wm_exc_edit.is_null() {
                let font_size = (13.0 * viewport.scale).round().max(10.0) as i32;
                if self.search_font.is_null() {
                    self.search_font = CreateFontW(
                        -font_size,
                        0,
                        0,
                        0,
                        500,
                        0,
                        0,
                        0,
                        DEFAULT_CHARSET as u32,
                        OUT_DEFAULT_PRECIS as u32,
                        CLIP_DEFAULT_PRECIS as u32,
                        CLEARTYPE_QUALITY as u32,
                        DEFAULT_PITCH as u32,
                        w!("Segoe UI"),
                    );
                }
                if !self.search_font.is_null() {
                    SendMessageW(self.wm_exc_edit, WM_SETFONT, self.search_font as usize, 1);
                }
                ShowWindow(self.wm_exc_edit, SW_SHOWNA);
                InvalidateRect(self.wm_exc_edit, null(), 1);
            }
        }
    }

    fn submit_wm_exception_edit(&mut self, window: HWND) {
        if self.wm_exc_edit.is_null() {
            return;
        }
        let mut buf = [0u16; 256];
        // SAFETY: `self.wm_exc_edit` is an owned live EDIT control on this GUI thread.
        let len = unsafe { GetWindowTextW(self.wm_exc_edit, buf.as_mut_ptr(), buf.len() as i32) };
        let text = if len > 0 {
            String::from_utf16_lossy(&buf[..len as usize])
        } else {
            String::new()
        };
        if self.window_manager.add_exception(&text) {
            // SAFETY: Clearing the owned EDIT text after successful add.
            unsafe { SetWindowTextW(self.wm_exc_edit, w!("")) };
        }
        self.layout(window);
    }

    fn apply_clock_config(&mut self, config: ClockConfig) {
        self.clock_config = config;
        self.clock_error = None;
        if let Err(error) = clock::save_config(&config) {
            self.clock_error = Some(format!("Không lưu được tùy chọn đồng hồ: {error}"));
        }
        if let Some(ref clock) = self.clock {
            if let Err(error) = clock.update_config(config) {
                self.clock_error = Some(format!("Không cập nhật được đồng hồ desktop: {error}"));
            }
        }
    }

    fn read_search_edit(&mut self) {
        if self.search_edit.is_null() {
            return;
        }
        let mut buf = [0u16; 128];
        // SAFETY: `self.search_edit` is a live EDIT child on this GUI thread.
        let len = unsafe { GetWindowTextW(self.search_edit, buf.as_mut_ptr(), buf.len() as i32) };
        let next = if len > 0 {
            String::from_utf16_lossy(&buf[..len as usize])
        } else {
            String::new()
        };
        if next != self.search_query {
            self.search_query = next;
            self.search_results = search::filter(&self.search_query);
            self.search_selected = 0;
        }
    }

    fn search_toggle_state(&self, action: search::ActionKind) -> Option<(bool, bool)> {
        match action {
            search::ActionKind::ToggleTaskbarAutoHide => Some((
                self.taskbar.value(Setting::AutoHide) == Some(Value::On),
                self.taskbar.available(Setting::AutoHide),
            )),
            search::ActionKind::ToggleTaskbarTransparency => Some((
                self.taskbar.value(Setting::Transparency) == Some(Value::On),
                self.taskbar.available(Setting::Transparency),
            )),
            search::ActionKind::ToggleTaskbarFastReveal => Some((
                self.fast.selected(),
                !self.taskbar.busy() && self.fast.available(self.auto_hide_selected()),
            )),
            search::ActionKind::ToggleTaskbarAltTab => Some((
                self.switch_event.is_some(),
                self.switch_event.is_some()
                    || (!self.taskbar.busy() && self.fast.supported() && self.taskbar.auto_hide()),
            )),
            search::ActionKind::ToggleTaskbarClockSeconds => Some((
                self.taskbar.value(Setting::ClockSeconds) == Some(Value::On),
                self.taskbar.available(Setting::ClockSeconds),
            )),
            search::ActionKind::ToggleWmCenter => {
                Some((self.window_manager.config.auto_resize_center, true))
            }
            search::ActionKind::ToggleWmTopmost => {
                Some((self.window_manager.config.always_on_top_hotkey, true))
            }
            search::ActionKind::ToggleWmSmartMax => {
                Some((self.window_manager.config.smart_maximize_hotkey, true))
            }
            search::ActionKind::ToggleDesktopMode => Some((
                self.desktop_mode.is_some(),
                desktop_mode::Mode::supported(self.build),
            )),
            search::ActionKind::ToggleClock => Some((self.clock.is_some(), self.clock_available())),
            search::ActionKind::Navigate(_) => None,
        }
    }

    fn execute_search_action(&mut self, window: HWND, entry_index: usize) {
        let Some(entry) = search::ENTRIES.get(entry_index).copied() else {
            return;
        };
        match entry.action {
            search::ActionKind::ToggleTaskbarAutoHide => {
                self.taskbar.toggle(Setting::AutoHide);
                self.layout(window);
            }
            search::ActionKind::ToggleTaskbarTransparency => {
                self.taskbar.toggle(Setting::Transparency);
                self.layout(window);
            }
            search::ActionKind::ToggleTaskbarFastReveal => {
                self.fast.toggle();
                self.layout(window);
            }
            search::ActionKind::ToggleTaskbarAltTab => {
                self.toggle_alt_tab(window);
                self.layout(window);
            }
            search::ActionKind::ToggleTaskbarClockSeconds => {
                self.taskbar.toggle(Setting::ClockSeconds);
                self.layout(window);
            }
            search::ActionKind::ToggleWmCenter => {
                self.window_manager.command(window_manager::AUTO_CENTER);
                self.layout(window);
            }
            search::ActionKind::ToggleWmTopmost => {
                self.window_manager.command(window_manager::ALWAYS_ON_TOP);
                self.layout(window);
            }
            search::ActionKind::ToggleWmSmartMax => {
                self.window_manager.command(window_manager::SMART_MAXIMIZE);
                self.layout(window);
            }
            search::ActionKind::ToggleDesktopMode => {
                self.command(window, TOGGLE_DESKTOP_MODE);
            }
            search::ActionKind::ToggleClock => {
                self.command(window, TOGGLE_CLOCK);
            }
            search::ActionKind::Navigate(page) => {
                self.navigate(window, page);
            }
        }
    }

    fn open_search(&mut self, window: HWND) {
        if self.page == Page::Search {
            let target = self.previous_page;
            self.navigate(window, target);
            return;
        }
        self.previous_page = self.page;
        self.search_results = search::filter(&self.search_query);
        self.search_selected = 0;
        self.navigate(window, Page::Search);
        if !self.search_edit.is_null() {
            // SAFETY: Owned child EDIT control is visible on Page::Search.
            unsafe {
                SetFocus(self.search_edit);
                SendMessageW(self.search_edit, EM_SETSEL, 0, -1);
            }
        }
    }

    fn refresh_appearance(&mut self, window: HWND) {
        paint::forget_accent();
        let dark = self.appearance_theme.dark();
        let changed = self.dark != dark;
        self.dark = dark;
        self.refresh_sidebar_palette(window);
        if changed {
            self.rebuild_search_brush();
            self.layout(window);
        }
    }

    pub(super) fn auto_hide_selected(&self) -> bool {
        self.taskbar.value(Setting::AutoHide) == Some(Value::On)
    }

    fn can_apply(&self) -> bool {
        !self.taskbar.busy() && (self.taskbar.can_apply() || self.fast.pending())
    }

    fn can_restore(&self) -> bool {
        !self.taskbar.busy()
            && (self.taskbar.can_restore()
                || self.fast.can_restore()
                || self.taskbar_background.can_restore()
                || self.switch_event.is_some())
    }

    fn stop_fast(&mut self) {
        if let Err(error) = self.fast.stop() {
            self.taskbar.details.push(format!("Hiện nhanh: {error}"));
        }
    }

    fn sync_taskbar_behaviors(&mut self) {
        if self.fast.running() && !self.taskbar.auto_hide() {
            self.stop_fast();
            self.taskbar
                .details
                .push("Đã tắt Hiện nhanh vì Taskbar chưa sẵn sàng tự ẩn.".into());
        }
        if self.switch_event.is_some() && !self.taskbar.auto_hide() {
            self.switch_event = None;
            self.taskbar
                .details
                .push("Đã tắt hiện Taskbar sau Alt+Tab vì tự ẩn chưa sẵn sàng.".into());
        }
    }

    fn toggle_alt_tab(&mut self, window: HWND) {
        if self.switch_event.take().is_some() {
            self.taskbar.feedback = "Đã tắt hiện Taskbar sau Alt+Tab.".into();
        } else if self.fast.supported() && !self.taskbar.busy() {
            self.taskbar.refresh();
            if self.taskbar.auto_hide() {
                match SwitchEvent::start(window) {
                    Ok(event) => {
                        self.switch_event = Some(event);
                        self.taskbar.feedback = "Đã bật hiện Taskbar sau Alt+Tab.".into();
                    }
                    Err(error) => self
                        .taskbar
                        .details
                        .push(format!("Không thể theo dõi Alt+Tab: {error}")),
                }
            } else {
                self.taskbar.feedback = "Bật tự ẩn Taskbar trước khi bật Alt+Tab.".into();
            }
        }
    }

    fn apply_fast(&mut self, window: HWND) {
        if self.fast.pending() {
            match self.fast.apply(window, self.taskbar.auto_hide()) {
                Ok(status) if self.taskbar.details.is_empty() => {
                    self.taskbar.feedback = status.into()
                }
                Ok(_) => {}
                Err(error) => self.taskbar.details.push(format!("Hiện nhanh: {error}")),
            }
        }
        self.sync_taskbar_behaviors();
    }

    fn tray_icon(&mut self, window: HWND, visible: bool) {
        let mut data = NOTIFYICONDATAW {
            cbSize: size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: window,
            uID: TRAY_ICON_ID,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP | NIF_SHOWTIP,
            uCallbackMessage: TRAY,
            ..NOTIFYICONDATAW::default()
        };
        let tip = wide("CustomizeWindows");
        data.szTip[..tip.len()].copy_from_slice(&tip);
        // SAFETY: The module and shared icon live for the duration of the call.
        // uID identifies this window's notification icon for add and delete.
        unsafe {
            data.hIcon = application_icon(GetModuleHandleW(null()));
            if visible {
                self.tray = Shell_NotifyIconW(NIM_ADD, &data) != 0
                    || Shell_NotifyIconW(NIM_MODIFY, &data) != 0;
                if self.tray {
                    data.Anonymous.uVersion = NOTIFYICON_VERSION_4;
                    Shell_NotifyIconW(NIM_SETVERSION, &data);
                }
            } else {
                Shell_NotifyIconW(NIM_DELETE, &data);
                self.tray = false;
            }
        }
    }

    fn layout(&mut self, window: HWND) -> bool {
        self.ram_mib = paint::process_memory_mib();
        let mut next = Vec::new();
        let viewport = Viewport::for_window(window);
        let scale = viewport.scale;
        let footer_y = viewport.height - FOOTER_HEIGHT;
        let btn_y = footer_y + 11;
        let right_edge = viewport.width - 28;
        let left = self.left(&viewport);
        let width = viewport.width - 28 - left;
        let rail = viewport.px_to_layout(self.sidebar_pixels(&viewport));
        let collapsed = self.collapsed;

        let mut add =
            |id: usize, label: Cow<'static, str>, rect: Rect, style: Style, enabled: bool| {
                next.push(Button {
                    window: null_mut(),
                    id,
                    rect,
                    label,
                    style,
                    enabled,
                    visible: true,
                });
            };

        // Sidebar brand / toggle
        add(
            SIDEBAR,
            Cow::Borrowed(if collapsed {
                "Mở rộng thanh bên"
            } else {
                "Thu gọn thanh bên"
            }),
            if collapsed {
                Rect((rail - 32) / 2, 12, 32, 32)
            } else {
                Rect(SIDEBAR_INSET, 12, rail - 2 * SIDEBAR_INSET, 36)
            },
            Style::Brand,
            true,
        );

        // Sidebar search trigger (Ctrl+K)
        add(
            SEARCH_TRIGGER,
            Cow::Borrowed("Tìm cài đặt (Ctrl+K)"),
            if collapsed {
                Rect((rail - 40) / 2, 52, 40, 34)
            } else {
                Rect(SIDEBAR_INSET, 52, rail - 2 * SIDEBAR_INSET, 34)
            },
            Style::SearchTrigger,
            true,
        );

        // Sidebar nav items (ALL visible in BOTH expanded 252 DIP and collapsed 64 DIP!)
        for (idx, &(id, label, page, y)) in NAV_ITEMS.iter().enumerate() {
            let rect = if collapsed {
                Rect((rail - 40) / 2, 92 + idx as i32 * 37, 40, 32)
            } else {
                Rect(SIDEBAR_INSET, y, rail - 2 * SIDEBAR_INSET, NAV_ROW_HEIGHT)
            };
            add(id, Cow::Borrowed(label), rect, Style::Nav(page), true);
        }

        // Window caption buttons (32x28 in 44px title bar, 8px from top)
        add(
            MINIMIZE,
            Cow::Borrowed("Thu nhỏ"),
            Rect(viewport.width - 114, 8, 32, 28),
            Style::Caption(CaptionKind::Minimize),
            true,
        );
        add(
            MAXIMIZE,
            Cow::Borrowed("Phóng to hoặc hoàn nguyên cửa sổ"),
            maximize_box(viewport.width),
            Style::Caption(CaptionKind::Maximize),
            true,
        );
        add(
            CLOSE,
            Cow::Borrowed("Đóng cửa sổ"),
            Rect(viewport.width - 42, 8, 32, 28),
            Style::Caption(CaptionKind::Close),
            true,
        );

        match self.page {
            Page::Home => {
                let half = (width - 12) / 2;
                let right_col = left + half + 12;
                let q_w = (width - 36) / 4;

                // Hero quick action buttons inside top card (y = 218) — UNIQUE IDs!
                let rx = left + 278 + 108;
                add(
                    HOME_OPEN_TASKBAR,
                    Cow::Borrowed("Taskbar"),
                    Rect(rx, 218, 86, 32),
                    Style::Filled(Surface::Card),
                    true,
                );
                add(
                    HOME_OPEN_WM,
                    Cow::Borrowed("Quản lý cửa sổ"),
                    Rect(rx + 94, 218, 126, 32),
                    Style::Tonal(Surface::Card),
                    true,
                );
                add(
                    HOME_OPEN_EXPLORER,
                    Cow::Borrowed("File Explorer"),
                    Rect(rx + 228, 218, 110, 32),
                    Style::Tonal(Surface::Card),
                    true,
                );
                add(
                    HOME_OPEN_RESTORE_HERO,
                    Cow::Borrowed("Mặc định Windows"),
                    Rect(rx + 346, 218, 138, 32),
                    Style::Outlined(Surface::Card),
                    true,
                );

                // 2x2 PowerToys-style 1-click Quick Module Toggles (y = 330 & 398)
                add(
                    HOME_WM_CENTER,
                    Cow::Borrowed("Tự căn giữa cửa sổ mới"),
                    Rect(left, 330, half, 58),
                    Style::SwitchRow {
                        icon: Icon::Monitor,
                        on: self.window_manager.config.auto_resize_center,
                        note: SwitchNote::Static(
                            "Căn giữa cửa sổ mới theo vùng làm việc (rcWork).",
                        ),
                        outer: Surface::Canvas,
                        highlight_when_on: true,
                    },
                    true,
                );
                add(
                    TOGGLE_DESKTOP_MODE,
                    Cow::Borrowed("Chế độ Desktop"),
                    Rect(right_col, 330, half, 58),
                    Style::SwitchRow {
                        icon: Icon::Widgets,
                        on: self.desktop_mode.is_some(),
                        note: SwitchNote::Static("Thanh AppBar 3 cụm nổi & Điều khiển nhanh."),
                        outer: Surface::Canvas,
                        highlight_when_on: true,
                    },
                    desktop_mode::Mode::supported(self.build),
                );
                add(
                    HOME_WM_TOPMOST,
                    Cow::Borrowed("Ghim cửa sổ (Ctrl+Alt+T)"),
                    Rect(left, 398, half, 58),
                    Style::SwitchRow {
                        icon: Icon::Bolt,
                        on: self.window_manager.config.always_on_top_hotkey,
                        note: SwitchNote::Static("Bật/tắt nổi trên cùng, tự gỡ khi thoát app."),
                        outer: Surface::Canvas,
                        highlight_when_on: true,
                    },
                    true,
                );
                add(
                    TOGGLE_CLOCK,
                    Cow::Borrowed("Đồng hồ desktop"),
                    Rect(right_col, 398, half, 58),
                    Style::SwitchRow {
                        icon: Icon::Clock,
                        on: self.clock.is_some(),
                        note: SwitchNote::Static(
                            "Hiển thị ngày giờ gọn nhẹ theo định dạng Windows.",
                        ),
                        outer: Surface::Canvas,
                        highlight_when_on: true,
                    },
                    self.clock_available(),
                );

                // 4 Rich Shortcut Cards with icon + title + subtitle + chevron (y = 502)
                for (index, (id, title, subtitle, icon)) in [
                    (
                        HOME_OPEN_WALLPAPER,
                        "Đổi hình nền",
                        "Ảnh, trình chiếu, màu đặc",
                        Icon::Wallpaper,
                    ),
                    (
                        HOME_OPEN_THEME,
                        "Chủ đề & Gói .theme",
                        "Sáng/Tối, màu nhấn",
                        Icon::Theme,
                    ),
                    (
                        HOME_OPEN_CURSORS,
                        "Con trỏ chuột",
                        "Bộ Windows & .cur/.ani",
                        Icon::Cursor,
                    ),
                    (
                        HOME_OPEN_ICONS,
                        "Biểu tượng",
                        "Shortcut & thư mục",
                        Icon::Icons,
                    ),
                ]
                .into_iter()
                .enumerate()
                {
                    add(
                        id,
                        Cow::Borrowed(title),
                        Rect(left + (q_w + 12) * index as i32, 502, q_w, 56),
                        Style::ShortcutCard { icon, subtitle },
                        true,
                    );
                }

                // Footer button with its OWN unique ID!
                add(
                    HOME_OPEN_RESTORE_FOOTER,
                    Cow::Borrowed("Mở Trung tâm Khôi phục"),
                    Rect(right_edge - 178, btn_y, 178, 32),
                    Style::Tonal(Surface::Footer),
                    true,
                );
            }
            Page::Taskbar => {
                let half = (width - 12) / 2;
                let right_col = left + half + 12;

                // Header right button: Khôi phục Taskbar
                add(
                    RESTORE,
                    Cow::Borrowed("Khôi phục Taskbar"),
                    Rect(left + width - 148, 68, 148, 32),
                    Style::Outlined(Surface::Canvas),
                    true,
                );

                // Row 1 Basic 2-col (y = 122, h = 57)
                add(
                    AUTO_HIDE,
                    Cow::Borrowed("Tự động ẩn Taskbar"),
                    Rect(left, 122, half, 57),
                    Style::Setting {
                        setting: Setting::AutoHide,
                        icon: Icon::EyeOff,
                        subtitle: "Ẩn thanh khi không di chuột tới cạnh màn hình.",
                        outer: Surface::Canvas,
                    },
                    self.taskbar.available(Setting::AutoHide),
                );
                add(
                    TRANSPARENCY,
                    Cow::Borrowed("Hiệu ứng trong suốt"),
                    Rect(right_col, 122, half, 57),
                    Style::Setting {
                        setting: Setting::Transparency,
                        icon: Icon::Sparkles,
                        subtitle: "Bật hiệu ứng kính mờ toàn hệ thống Windows.",
                        outer: Surface::Canvas,
                    },
                    self.taskbar.available(Setting::Transparency),
                );

                // Row 2 Basic: Left segmented pills inside Căn chỉnh card + Right Select card (y = 192)
                let align_avail = self.taskbar.available(Setting::Alignment);
                let is_left = self.taskbar.value(Setting::Alignment) == Some(Value::Number(0));
                add(
                    TASKBAR_ALIGN_LEFT,
                    Cow::Borrowed("Trái"),
                    Rect(left + half - 118, 207, 48, 27),
                    Style::Segment { active: is_left },
                    align_avail,
                );
                add(
                    TASKBAR_ALIGN_CENTER,
                    Cow::Borrowed("Giữa"),
                    Rect(left + half - 66, 207, 48, 27),
                    Style::Segment { active: !is_left },
                    align_avail,
                );
                add(
                    TASKBAR_OPTION + 2,
                    Cow::Borrowed("Gộp nút trên màn chính"),
                    Rect(right_col, 192, half, 57),
                    Style::Setting {
                        setting: Setting::Combine,
                        icon: Icon::Widgets,
                        subtitle: "Ẩn hoặc hiện nhãn tiêu đề cửa sổ.",
                        outer: Surface::Canvas,
                    },
                    self.taskbar.available(Setting::Combine),
                );

                // Expandable Card Header (y = 268)
                let expander_title = if SHOW_HIGH_RISK_FEATURES {
                    "Hành vi nâng cao & Hiện nhanh"
                } else {
                    "Tùy chọn bổ sung & Quy tắc tự ẩn"
                };
                add(
                    TASKBAR_EXPANDER,
                    Cow::Borrowed(expander_title),
                    Rect(left + 12, 270, width - 24, 30),
                    Style::ExpanderHeader {
                        expanded: self.taskbar_advanced_expanded,
                        supported: if SHOW_HIGH_RISK_FEATURES {
                            self.fast.supported()
                        } else {
                            self.advanced.supported
                        },
                    },
                    true,
                );

                if self.taskbar_advanced_expanded {
                    let inner_x = left + 14;
                    let inner_w = width - 28;
                    let ihalf = (inner_w - 10) / 2;
                    let iright = inner_x + ihalf + 10;

                    let mut group_y = TASKBAR_GROUP_TOP;
                    for (group, label) in TASKBAR_GROUP_LABELS.into_iter().enumerate() {
                        let expanded = self.taskbar_group == Some(group);
                        add(
                            TASKBAR_GROUP_BASE + group,
                            Cow::Borrowed(label),
                            Rect(inner_x, group_y, inner_w, TASKBAR_GROUP_STRIDE - 3),
                            Style::ListExpander { expanded },
                            true,
                        );
                        group_y += TASKBAR_GROUP_STRIDE;
                        if !expanded {
                            continue;
                        }

                        let content_y = taskbar_group_content_y(group);
                        group_y += TASKBAR_GROUP_HEIGHTS[group];
                        match group {
                            0 => {
                                if SHOW_HIGH_RISK_FEATURES {
                                    add(
                                        FAST_REVEAL,
                                        Cow::Borrowed("Hiện nhanh (khi tự ẩn)"),
                                        Rect(inner_x, content_y, ihalf, 56),
                                        Style::SwitchRow {
                                            icon: Icon::Bolt,
                                            on: self.fast.selected(),
                                            note: SwitchNote::FastReveal,
                                            outer: Surface::Footer,
                                            highlight_when_on: false,
                                        },
                                        !self.taskbar.busy()
                                            && self.fast.available(self.auto_hide_selected()),
                                    );
                                    add(
                                        ALT_TAB,
                                        Cow::Borrowed("Hiện sau Alt+Tab"),
                                        Rect(iright, content_y, ihalf, 56),
                                        Style::SwitchRow {
                                            icon: Icon::Keyboard,
                                            on: self.switch_event.is_some(),
                                            note: SwitchNote::AltTab,
                                            outer: Surface::Footer,
                                            highlight_when_on: false,
                                        },
                                        self.switch_event.is_some()
                                            || (!self.taskbar.busy()
                                                && self.fast.supported()
                                                && self.taskbar.auto_hide()),
                                    );
                                    add(
                                        TASKBAR_OPTION + 1,
                                        Cow::Borrowed("Ô tìm kiếm"),
                                        Rect(inner_x, content_y + 66, ihalf, 56),
                                        Style::Setting {
                                            setting: Setting::Search,
                                            icon: Icon::Search,
                                            subtitle: "Kiểu hiển thị trên thanh tác vụ.",
                                            outer: Surface::Footer,
                                        },
                                        self.taskbar.available(Setting::Search),
                                    );
                                    add(
                                        TASKBAR_OPTION + 6,
                                        Cow::Borrowed("Hiển thị giây đồng hồ"),
                                        Rect(iright, content_y + 66, ihalf, 56),
                                        Style::Setting {
                                            setting: Setting::ClockSeconds,
                                            icon: Icon::Clock,
                                            subtitle: "ShowSecondsInSystemClock (HKCU).",
                                            outer: Surface::Footer,
                                        },
                                        self.taskbar.available(Setting::ClockSeconds),
                                    );
                                } else {
                                    // Nút & Đồng hồ
                                    add(
                                        TASKBAR_OPTION + 1,
                                        Cow::Borrowed("Ô tìm kiếm"),
                                        Rect(inner_x, content_y, ihalf, 56),
                                        Style::Setting {
                                            setting: Setting::Search,
                                            icon: Icon::Search,
                                            subtitle: "Kiểu hiển thị trên thanh tác vụ.",
                                            outer: Surface::Footer,
                                        },
                                        self.taskbar.available(Setting::Search),
                                    );
                                    add(
                                        TASKBAR_OPTION + 6,
                                        Cow::Borrowed("Hiển thị giây đồng hồ"),
                                        Rect(iright, content_y, ihalf, 56),
                                        Style::Setting {
                                            setting: Setting::ClockSeconds,
                                            icon: Icon::Clock,
                                            subtitle: "ShowSecondsInSystemClock (HKCU).",
                                            outer: Surface::Footer,
                                        },
                                        self.taskbar.available(Setting::ClockSeconds),
                                    );
                                    add(
                                        TASKBAR_OPTION + 4,
                                        Cow::Borrowed("Nút Widget"),
                                        Rect(inner_x, content_y + 66, ihalf, 56),
                                        Style::Setting {
                                            setting: Setting::Widgets,
                                            icon: Icon::Widgets,
                                            subtitle: "Bảng tin & thời tiết trên Taskbar.",
                                            outer: Surface::Footer,
                                        },
                                        self.taskbar.available(Setting::Widgets),
                                    );
                                    add(
                                        TASKBAR_OPTION + 5,
                                        Cow::Borrowed("Nút Task View"),
                                        Rect(iright, content_y + 66, ihalf, 56),
                                        Style::Setting {
                                            setting: Setting::TaskView,
                                            icon: Icon::Monitor,
                                            subtitle: "Chuyển nhanh desktop ảo & cửa sổ.",
                                            outer: Surface::Footer,
                                        },
                                        self.taskbar.available(Setting::TaskView),
                                    );
                                }
                            }
                            1 => {
                                // Hiển thị
                                let items: [(usize, &str, &str, Icon, Setting); 6] = [
                                    (
                                        0,
                                        "Màu nhấn Taskbar & Start",
                                        "ColorPrevalence (rõ nhất ở Hệ thống Tối).",
                                        Icon::Palette,
                                        Setting::AccentOnTaskbar,
                                    ),
                                    (
                                        1,
                                        "Hoạt ảnh Taskbar",
                                        "TaskbarAnimations (bật/tắt hiệu ứng trượt).",
                                        Icon::Sparkles,
                                        Setting::Animations,
                                    ),
                                    (
                                        2,
                                        "Huy hiệu số thông báo",
                                        "TaskbarBadges trên biểu tượng ứng dụng.",
                                        Icon::Info,
                                        Setting::Badges,
                                    ),
                                    (
                                        3,
                                        "Nút Show Desktop góc phải",
                                        "TaskbarSd ở mép cuối thanh tác vụ.",
                                        Icon::Monitor,
                                        Setting::ShowDesktopButton,
                                    ),
                                    (
                                        4,
                                        "Aero Peek xem Desktop",
                                        "Rê chuột vào góc phải để nhìn xuyên cửa sổ.",
                                        Icon::EyeOff,
                                        Setting::AeroPeek,
                                    ),
                                    (
                                        5,
                                        "End Task chuột phải",
                                        "Thêm nút kết thúc tác vụ trong menu Taskbar.",
                                        Icon::Bolt,
                                        Setting::EndTask,
                                    ),
                                ];
                                for (slot, (ext_idx, title, subtitle, icon, setting)) in
                                    items.into_iter().enumerate()
                                {
                                    let col = if slot % 2 == 0 { inner_x } else { iright };
                                    let row_y = content_y + (slot as i32 / 2) * 52;
                                    add(
                                        TASKBAR_EXT_BASE + ext_idx,
                                        Cow::Borrowed(title),
                                        Rect(col, row_y, ihalf, 46),
                                        Style::Setting {
                                            setting,
                                            icon,
                                            subtitle,
                                            outer: Surface::Footer,
                                        },
                                        self.taskbar.available(setting),
                                    );
                                }
                            }
                            2 => {
                                // Đa màn hình
                                add(
                                    TASKBAR_EXT_BASE + 6,
                                    Cow::Borrowed("Taskbar trên mọi màn hình"),
                                    Rect(inner_x, content_y, ihalf, 56),
                                    Style::Setting {
                                        setting: Setting::MultiMonitorEnabled,
                                        icon: Icon::Monitor,
                                        subtitle: "MMTaskbarEnabled · Hiện thanh ở màn phụ.",
                                        outer: Surface::Footer,
                                    },
                                    self.taskbar.available(Setting::MultiMonitorEnabled),
                                );
                                add(
                                    TASKBAR_EXT_BASE + 7,
                                    Cow::Borrowed("Chế độ Taskbar màn phụ"),
                                    Rect(iright, content_y, ihalf, 56),
                                    Style::Setting {
                                        setting: Setting::MultiMonitorMode,
                                        icon: Icon::Taskbar,
                                        subtitle: "MMTaskbarMode · Chọn nút hiện trên màn phụ.",
                                        outer: Surface::Footer,
                                    },
                                    self.taskbar.available(Setting::MultiMonitorMode),
                                );
                                add(
                                    TASKBAR_EXT_BASE + 8,
                                    Cow::Borrowed("Độ trễ hình thu nhỏ"),
                                    Rect(inner_x, content_y + 66, ihalf, 56),
                                    Style::Setting {
                                        setting: Setting::ThumbnailHoverDelay,
                                        icon: Icon::Clock,
                                        subtitle: "ExtendedUIHoverTime khi rê vào nút Taskbar.",
                                        outer: Surface::Footer,
                                    },
                                    self.taskbar.available(Setting::ThumbnailHoverDelay),
                                );
                                add(
                                    TASKBAR_EXT_BASE + 9,
                                    Cow::Borrowed("Số mục tối đa Jump List"),
                                    Rect(iright, content_y + 66, ihalf, 56),
                                    Style::Setting {
                                        setting: Setting::JumpListMax,
                                        icon: Icon::Menu,
                                        subtitle: "JumpListItems_Maximum trong menu chuột phải.",
                                        outer: Surface::Footer,
                                    },
                                    self.taskbar.available(Setting::JumpListMax),
                                );
                            }
                            TASKBAR_RULES_GROUP => {
                                // Tự ẩn theo cửa sổ & Gộp màn phụ
                                let editable = self.advanced.can_change_rules(&self.taskbar);
                                add(
                                    TASKBAR_OPTION + 3,
                                    Cow::Borrowed("Gộp nút màn hình phụ"),
                                    Rect(inner_x, content_y, ihalf, 56),
                                    Style::Setting {
                                        setting: Setting::CombineSecondary,
                                        icon: Icon::Taskbar,
                                        subtitle: "Hiển thị nhãn cửa sổ trên màn hình phụ.",
                                        outer: Surface::Footer,
                                    },
                                    self.taskbar.available(Setting::CombineSecondary),
                                );
                                add(
                                    advanced::HOTKEY,
                                    Cow::Borrowed("Phím tắt bật/tắt tự ẩn"),
                                    Rect(iright, content_y, ihalf, 56),
                                    Style::SwitchRow {
                                        icon: Icon::Keyboard,
                                        on: self.advanced.hotkey(),
                                        note: SwitchNote::Static(super::advanced_events::CHORD),
                                        outer: Surface::Footer,
                                        highlight_when_on: false,
                                    },
                                    self.advanced.supported,
                                );
                                add(
                                    advanced::MAXIMIZED,
                                    Cow::Borrowed("Ẩn khi có cửa sổ phóng to"),
                                    Rect(inner_x, content_y + 66, ihalf, 56),
                                    Style::SwitchRow {
                                        icon: Icon::Monitor,
                                        on: self.advanced.rule(advanced::Rule::Maximized),
                                        note: SwitchNote::Static(
                                            "Tự bật ẩn Taskbar khi cửa sổ ở trạng thái Maximized.",
                                        ),
                                        outer: Surface::Footer,
                                        highlight_when_on: false,
                                    },
                                    editable,
                                );
                                add(
                                    advanced::FULLSCREEN,
                                    Cow::Borrowed("Tự ẩn khi toàn màn hình"),
                                    Rect(iright, content_y + 66, ihalf, 56),
                                    Style::SwitchRow {
                                        icon: Icon::EyeOff,
                                        on: self.advanced.rule(advanced::Rule::Fullscreen),
                                        note: SwitchNote::Static(
                                            "Giữ ẩn Taskbar khi ứng dụng chạy toàn màn hình.",
                                        ),
                                        outer: Surface::Footer,
                                        highlight_when_on: false,
                                    },
                                    editable,
                                );
                            }
                            _ => {
                                add(
                                    taskbar_background::TOGGLE,
                                    Cow::Borrowed("Nền Taskbar trong suốt"),
                                    Rect(inner_x, content_y, inner_w, 56),
                                    Style::SwitchRow {
                                        icon: Icon::Sparkles,
                                        on: self.taskbar_background.on(),
                                        note: SwitchNote::Static(self.taskbar_background.note()),
                                        outer: Surface::Footer,
                                        highlight_when_on: false,
                                    },
                                    self.taskbar_background.available(),
                                );
                            }
                        }
                    }
                }

                // Footer buttons
                let pending = self.taskbar.pending_count() + usize::from(self.fast.pending());
                let apply_label = if pending > 0 {
                    Cow::Owned(format!("Áp dụng ({pending})"))
                } else {
                    Cow::Borrowed("Áp dụng")
                };
                let apply_w = if pending > 0 { 108 } else { 88 };
                let mut cursor = right_edge - apply_w;
                add(
                    APPLY,
                    apply_label,
                    Rect(cursor, btn_y, apply_w, 32),
                    Style::Filled(Surface::Footer),
                    self.can_apply(),
                );
                if pending > 0 {
                    cursor -= 114;
                    add(
                        TASKBAR_DISCARD,
                        Cow::Borrowed("Hủy thay đổi"),
                        Rect(cursor, btn_y, 106, 32),
                        Style::Text(Surface::Footer),
                        !self.taskbar.busy(),
                    );
                }
                if self.can_restore_temporary_auto_hide() {
                    cursor -= 188;
                    add(
                        advanced::TEMPORARY_RESTORE,
                        Cow::Borrowed("Khôi phục tự ẩn tạm thời"),
                        Rect(cursor, btn_y, 180, 32),
                        Style::Outlined(Surface::Footer),
                        true,
                    );
                }
                if !self.taskbar.details.is_empty() {
                    cursor -= 86;
                    add(
                        DETAILS,
                        Cow::Borrowed("Chi tiết"),
                        Rect(cursor, btn_y, 78, 32),
                        Style::Text(Surface::Footer),
                        true,
                    );
                }
            }
            Page::WindowManager => {
                let panel = &self.window_manager;
                let rx = left + 286;
                let half = (width - 12) / 2;
                let right_col = left + half + 12;

                for (index, (id, percent, title)) in
                    window_manager::SIZE_CHOICES.into_iter().enumerate()
                {
                    add(
                        id,
                        Cow::Borrowed(title),
                        Rect(
                            rx + 82 + index as i32 * window_manager::SIZE_CHOICE_STEP,
                            198,
                            window_manager::SIZE_CHOICE_WIDTH,
                            27,
                        ),
                        Style::Segment {
                            active: panel.config.width_percent == percent
                                && panel.config.height_percent == percent,
                        },
                        true,
                    );
                }
                for (id, gap, title, offset, width) in [
                    (window_manager::SET_GAP_0, 0, "0 px", 0, 48),
                    (window_manager::SET_GAP_12, 12, "12 px", 50, 54),
                    (window_manager::SET_GAP_24, 24, "24 px", 106, 50),
                ] {
                    add(
                        id,
                        Cow::Borrowed(title),
                        Rect(rx + 82 + offset, 233, width, 27),
                        Style::Segment {
                            active: panel.config.gap_px == gap,
                        },
                        true,
                    );
                }

                // Switch cards (y = 276 & 334, h = 52)
                add(
                    window_manager::AUTO_CENTER,
                    Cow::Borrowed("Tự căn giữa cửa sổ mới"),
                    Rect(left, 276, half, 52),
                    Style::SwitchRow {
                        icon: Icon::Monitor,
                        on: panel.config.auto_resize_center,
                        note: SwitchNote::Static("Áp dụng 1 lần lúc cửa sổ mở theo rcWork."),
                        outer: Surface::Canvas,
                        highlight_when_on: true,
                    },
                    true,
                );
                add(
                    window_manager::SMART_MAXIMIZE,
                    Cow::Borrowed("Mở rộng có lề (Smart Maximize)"),
                    Rect(right_col, 276, half, 52),
                    Style::SwitchRow {
                        icon: Icon::Sparkles,
                        on: panel.config.smart_maximize_hotkey,
                        note: SwitchNote::Static("Phím tắt Ctrl+Alt+M · Giữ nguyên nút gốc."),
                        outer: Surface::Canvas,
                        highlight_when_on: true,
                    },
                    true,
                );
                add(
                    window_manager::ALWAYS_ON_TOP,
                    Cow::Borrowed("Ghim cửa sổ nổi trên cùng"),
                    Rect(left, 334, half, 52),
                    Style::SwitchRow {
                        icon: Icon::Bolt,
                        on: panel.config.always_on_top_hotkey,
                        note: SwitchNote::Static("Ctrl+Alt+T · Gỡ ghim khi thoát ứng dụng."),
                        outer: Surface::Canvas,
                        highlight_when_on: true,
                    },
                    true,
                );
                add(
                    window_manager::WINDOW_BORDER,
                    Cow::Borrowed("Viền cửa sổ ứng dụng"),
                    Rect(right_col, 334, half, 52),
                    Style::SwitchRow {
                        icon: Icon::Palette,
                        on: self.theme.title_bar_accent_on(),
                        note: SwitchNote::WindowBorder,
                        outer: Surface::Canvas,
                        highlight_when_on: true,
                    },
                    !self.locks().lock_individuals
                        && self.theme.editable(ThemeSetting::TitleBarAccent),
                );

                // Exceptions toolbar buttons inside Exceptions card (y = 404, h = 28)
                add(
                    window_manager::EXC_ADD,
                    Cow::Borrowed("+ Thêm"),
                    Rect(left + width - 274, 404, 72, 28),
                    Style::Filled(Surface::Footer),
                    true,
                );
                add(
                    window_manager::EXC_PICK_EXE,
                    Cow::Borrowed("Chọn .exe..."),
                    Rect(left + width - 196, 404, 96, 28),
                    Style::Tonal(Surface::Footer),
                    true,
                );
                add(
                    window_manager::EXC_RESET,
                    Cow::Borrowed("Mặc định"),
                    Rect(left + width - 94, 404, 80, 28),
                    Style::Outlined(Surface::Footer),
                    true,
                );

                // Interactive removable exception chips (up to 8 visible across 2 rows at y = 442 & 472)
                let mut chip_x = left + 14;
                let mut chip_y = 442;
                let chip_limit_x = left + width - 104;
                let mut shown = 0usize;
                for (idx, name) in panel
                    .config
                    .exceptions
                    .iter()
                    .take(window_manager::EXC_CHIP_MAX)
                    .enumerate()
                {
                    let label = format!("{name}  ×");
                    let cw = (label.chars().count() as i32 * 7 + 18).clamp(84, 176);
                    if chip_x + cw > chip_limit_x {
                        if chip_y == 442 {
                            chip_x = left + 14;
                            chip_y = 472;
                        } else {
                            break;
                        }
                    }
                    add(
                        window_manager::EXC_CHIP_BASE + idx,
                        Cow::Owned(label),
                        Rect(chip_x, chip_y, cw, 24),
                        Style::FilterPill { active: false },
                        true,
                    );
                    chip_x += cw + 8;
                    shown += 1;
                }
                if panel.config.exceptions.len() > shown {
                    let rest = panel.config.exceptions.len() - shown;
                    add(
                        window_manager::EXC_ALL,
                        Cow::Owned(format!("+{rest} mục…")),
                        Rect(left + width - 96, 472, 82, 24),
                        Style::Tonal(Surface::Footer),
                        true,
                    );
                }

                add(
                    window_manager::RESET,
                    Cow::Borrowed("Đặt lại mặc định"),
                    Rect(right_edge - 138, btn_y, 138, 32),
                    Style::Outlined(Surface::Footer),
                    true,
                );
            }
            Page::Explorer => {
                let panel = &self.explorer;
                for (id, setting, icon, y) in [
                    (
                        explorer::SHOW_HIDDEN,
                        ExplorerSetting::ShowHidden,
                        Icon::EyeOff,
                        170,
                    ),
                    (
                        explorer::SHOW_EXTENSIONS,
                        ExplorerSetting::ShowExtensions,
                        Icon::Icons,
                        238,
                    ),
                    (
                        explorer::COMPACT_VIEW,
                        ExplorerSetting::CompactView,
                        Icon::Widgets,
                        306,
                    ),
                    (
                        explorer::HIDE_DESKTOP_ICONS,
                        ExplorerSetting::HideDesktopIcons,
                        Icon::Monitor,
                        442,
                    ),
                ] {
                    add(
                        id,
                        Cow::Borrowed(setting.label()),
                        Rect(left, y, width, 56),
                        Style::SwitchRow {
                            icon,
                            on: panel.switch_on(setting),
                            note: SwitchNote::Static(setting.description()),
                            outer: Surface::Canvas,
                            highlight_when_on: false,
                        },
                        panel.editable(setting),
                    );
                }

                // LaunchTo segmented pills inside card at y = 374
                let launch_edit = panel.editable(ExplorerSetting::LaunchTo);
                let is_this_pc =
                    panel.shown(ExplorerSetting::LaunchTo) == Some(ExplorerValue::Number(1));
                add(
                    explorer::LAUNCH_HOME,
                    Cow::Borrowed("Trang chủ (Home)"),
                    Rect(left + width - 218, 389, 124, 27),
                    Style::Segment {
                        active: !is_this_pc,
                    },
                    launch_edit,
                );
                add(
                    explorer::LAUNCH_THIS_PC,
                    Cow::Borrowed("This PC"),
                    Rect(left + width - 90, 389, 72, 27),
                    Style::Segment { active: is_this_pc },
                    launch_edit,
                );

                let mut cursor = right_edge - 88;
                add(
                    explorer::APPLY,
                    Cow::Borrowed("Áp dụng"),
                    Rect(cursor, btn_y, 88, 32),
                    Style::Filled(Surface::Footer),
                    panel.can_apply(),
                );
                cursor -= 152;
                add(
                    explorer::RESTORE,
                    Cow::Borrowed("Khôi phục Explorer"),
                    Rect(cursor, btn_y, 144, 32),
                    Style::Outlined(Surface::Footer),
                    panel.can_restore(),
                );
                if panel.has_details() {
                    cursor -= 86;
                    add(
                        explorer::DETAILS,
                        Cow::Borrowed("Chi tiết"),
                        Rect(cursor, btn_y, 78, 32),
                        Style::Text(Surface::Footer),
                        !panel.busy(),
                    );
                }
            }
            Page::Start => {
                let panel = &self.start;
                let third = (width - 24) / 3;
                let layout_val = panel.shown(StartSetting::Layout);
                let layout_edit = panel.editable(StartSetting::Layout);

                // 3 visual Start Layout cards (y = 144, h = 118)
                for (idx, (id, title, kind, active)) in [
                    (
                        start::LAYOUT_MORE_PINS,
                        "Nhiều ghim hơn",
                        StartLayoutCard::MorePins,
                        layout_val == Some(StartValue::Number(1)),
                    ),
                    (
                        start::LAYOUT_DEFAULT,
                        "Mặc định Windows",
                        StartLayoutCard::Default,
                        !matches!(
                            layout_val,
                            Some(StartValue::Number(1)) | Some(StartValue::Number(2))
                        ),
                    ),
                    (
                        start::LAYOUT_MORE_RECS,
                        "Nhiều đề xuất hơn",
                        StartLayoutCard::MoreRecommendations,
                        layout_val == Some(StartValue::Number(2)),
                    ),
                ]
                .into_iter()
                .enumerate()
                {
                    add(
                        id,
                        Cow::Borrowed(title),
                        Rect(left + (third + 12) * idx as i32, 144, third, 118),
                        Style::PresetCard { kind, active },
                        layout_edit,
                    );
                }

                // 3 Start content switches (y = 300, 364, 428)
                for (id, setting, icon, y) in [
                    (
                        start::SHOW_RECENT,
                        StartSetting::ShowRecentList,
                        Icon::Sparkles,
                        300,
                    ),
                    (
                        start::TRACK_PROGS,
                        StartSetting::TrackProgs,
                        Icon::Bolt,
                        364,
                    ),
                    (
                        start::TRACK_DOCS,
                        StartSetting::TrackDocs,
                        Icon::Folder,
                        428,
                    ),
                ] {
                    add(
                        id,
                        Cow::Borrowed(setting.label()),
                        Rect(left, y, width, 56),
                        Style::SwitchRow {
                            icon,
                            on: panel.switch_on(setting),
                            note: SwitchNote::Static(setting.description()),
                            outer: Surface::Canvas,
                            highlight_when_on: false,
                        },
                        panel.editable(setting),
                    );
                }

                let mut cursor = right_edge - 88;
                add(
                    start::APPLY,
                    Cow::Borrowed("Áp dụng"),
                    Rect(cursor, btn_y, 88, 32),
                    Style::Filled(Surface::Footer),
                    panel.can_apply(),
                );
                cursor -= 136;
                add(
                    start::RESTORE,
                    Cow::Borrowed("Khôi phục Start"),
                    Rect(cursor, btn_y, 128, 32),
                    Style::Outlined(Surface::Footer),
                    panel.can_restore(),
                );
                if panel.has_details() {
                    cursor -= 86;
                    add(
                        start::DETAILS,
                        Cow::Borrowed("Chi tiết"),
                        Rect(cursor, btn_y, 78, 32),
                        Style::Text(Surface::Footer),
                        !panel.busy(),
                    );
                }
            }
            Page::Wallpaper => {
                let panel = &self.wallpaper;
                let com = panel.com_available();
                let slide = com && panel.slide().is_some();
                let active = panel.active_source();
                let locked = self.locks().lock_individuals;

                // Header segmented tab only when high-risk features are enabled or a live session/checkpoint exists to clean up
                if SHOW_HIGH_RISK_FEATURES || self.live.active() || self.live.stale {
                    add(
                        WALLPAPER_TAB_STATIC,
                        Cow::Borrowed("Hình nền tĩnh"),
                        Rect(left + width - 306, 69, 114, 28),
                        Style::Segment { active: true },
                        true,
                    );
                    add(
                        WALLPAPER_TAB_LIVE,
                        Cow::Borrowed("Hình nền động (Thử nghiệm)"),
                        Rect(left + width - 188, 69, 184, 28),
                        Style::Segment { active: false },
                        true,
                    );
                }

                add(
                    WALLPAPER_PICK_FILE,
                    Cow::Borrowed("Chọn ảnh từ máy..."),
                    Rect(left + width - 156, 136, 140, 32),
                    Style::Tonal(Surface::Card),
                    panel.enabled() && !locked,
                );

                // Row 1: Nguồn hình nền segmented pills (inside card at y = 300)
                add(
                    wallpaper::PICTURE,
                    Cow::Borrowed("Ảnh"),
                    Rect(left + width - 258, 315, 58, 27),
                    Style::Segment {
                        active: active == wallpaper::ActiveSource::Picture,
                    },
                    panel.enabled() && !locked,
                );
                add(
                    wallpaper::FOLDER,
                    Cow::Borrowed("Trình chiếu"),
                    Rect(left + width - 196, 315, 96, 27),
                    Style::Segment {
                        active: active == wallpaper::ActiveSource::Slideshow,
                    },
                    com && !locked,
                );
                add(
                    wallpaper::COLOR,
                    Cow::Borrowed("Màu đặc"),
                    Rect(left + width - 96, 315, 78, 27),
                    Style::Segment {
                        active: active == wallpaper::ActiveSource::Solid,
                    },
                    com && !locked,
                );

                // Row 2: Màn hình áp dụng (y = 368, h = 58)
                add(
                    wallpaper::MONITOR,
                    Cow::Borrowed("Màn hình áp dụng"),
                    Rect(left, 368, width, 58),
                    Style::WallpaperMonitor,
                    com && !locked,
                );

                // Row 3: Kiểu hiển thị (y = 436, h = 58)
                add(
                    wallpaper::POSITION,
                    Cow::Borrowed("Kiểu hiển thị (Position)"),
                    Rect(left, 436, width, 58),
                    Style::WallpaperPosition,
                    com && !locked,
                );

                // Slideshow extra controls in footer if active
                let mut cursor = right_edge - 88;
                add(
                    wallpaper::APPLY,
                    Cow::Borrowed("Áp dụng"),
                    Rect(cursor, btn_y, 88, 32),
                    Style::Filled(Surface::Footer),
                    panel.enabled() && !panel.changes.is_empty() && !self.live.active() && !locked,
                );
                cursor -= 154;
                add(
                    wallpaper::RESTORE,
                    Cow::Borrowed("Khôi phục nền gốc"),
                    Rect(cursor, btn_y, 146, 32),
                    Style::Outlined(Surface::Footer),
                    panel.restore_available() && !self.live.active() && !locked,
                );
                if slide {
                    cursor -= 84;
                    add(
                        wallpaper::INTERVAL,
                        Cow::Borrowed("Chu kỳ"),
                        Rect(cursor, btn_y, 76, 32),
                        Style::Tonal(Surface::Footer),
                        !locked,
                    );
                    cursor -= 84;
                    add(
                        wallpaper::SHUFFLE,
                        Cow::Borrowed("Thứ tự"),
                        Rect(cursor, btn_y, 76, 32),
                        Style::Tonal(Surface::Footer),
                        !locked,
                    );
                }
                if !panel.status.is_empty() {
                    cursor -= 86;
                    add(
                        wallpaper::DETAILS,
                        Cow::Borrowed("Chi tiết"),
                        Rect(cursor, btn_y, 78, 32),
                        Style::Text(Surface::Footer),
                        true,
                    );
                }
            }
            Page::LiveWallpaper => {
                let live = &self.live;
                let editable = live.supported && !live.active() && !live.stale;

                // Header segmented tab
                add(
                    WALLPAPER_TAB_STATIC,
                    Cow::Borrowed("Hình nền tĩnh"),
                    Rect(left + width - 306, 69, 114, 28),
                    Style::Segment { active: false },
                    true,
                );
                add(
                    WALLPAPER_TAB_LIVE,
                    Cow::Borrowed("Hình nền động (Thử nghiệm)"),
                    Rect(left + width - 188, 69, 184, 28),
                    Style::Segment { active: true },
                    true,
                );

                // Source picker buttons inside Hero Card (y = 230)
                let rx = left + 210;
                add(
                    live::FILE,
                    Cow::Borrowed("Chọn tệp video..."),
                    Rect(rx, 230, 134, 32),
                    Style::Tonal(Surface::Card),
                    editable,
                );
                add(
                    live::FOLDER,
                    Cow::Borrowed("Thư mục ảnh..."),
                    Rect(rx + 142, 230, 122, 32),
                    Style::Outlined(Surface::Card),
                    editable,
                );

                // 7 Pause Rules (3 rows of 2 + 1 full-width bottom card)
                let half = (width - 10) / 2;
                let count = Rule::ALL.len();
                let rule_icons = [
                    Icon::Monitor,
                    Icon::Sparkles,
                    Icon::Shield,
                    Icon::Widgets,
                    Icon::Bolt,
                    Icon::Moon,
                    Icon::EyeOff,
                ];
                for (index, rule) in Rule::ALL.into_iter().enumerate() {
                    let is_last_odd = index + 1 == count && count % 2 == 1;
                    let (rx, rw) = if is_last_odd {
                        (left, width)
                    } else if index % 2 == 0 {
                        (left, half)
                    } else {
                        (left + half + 10, half)
                    };
                    let ry = 312 + (index / 2) as i32 * 56;
                    add(
                        live::FIRST_RULE + rule as usize,
                        Cow::Borrowed(rule.label()),
                        Rect(rx, ry, rw, 50),
                        Style::SwitchRow {
                            icon: rule_icons.get(index).copied().unwrap_or(Icon::Bolt),
                            on: live.rules.enabled(rule),
                            note: SwitchNote::None,
                            outer: Surface::Canvas,
                            highlight_when_on: false,
                        },
                        live.supported && !live.stale,
                    );
                }

                // Footer buttons
                let mut cursor = right_edge;
                if live.stale {
                    cursor -= 164;
                    add(
                        live::RECOVER,
                        Cow::Borrowed("Dọn mốc phiên trước"),
                        Rect(cursor, btn_y, 164, 32),
                        Style::Filled(Surface::Footer),
                        !live.active(),
                    );
                } else if live.active() {
                    cursor -= 148;
                    add(
                        live::STOP,
                        Cow::Borrowed("Tắt hình nền động"),
                        Rect(cursor, btn_y, 148, 32),
                        Style::Outlined(Surface::Footer),
                        true,
                    );
                } else {
                    cursor -= 148;
                    add(
                        live::START,
                        Cow::Borrowed("Bật hình nền động"),
                        Rect(cursor, btn_y, 148, 32),
                        Style::Filled(Surface::Footer),
                        editable
                            && live.source.is_some()
                            && !self.wallpaper.busy()
                            && !self.theme_pack.busy(),
                    );
                }
                cursor -= 146;
                add(
                    live::STATIC_WALLPAPER,
                    Cow::Borrowed("Mở Hình nền tĩnh"),
                    Rect(cursor, btn_y, 138, 32),
                    Style::Tonal(Surface::Footer),
                    true,
                );
            }
            Page::Theme => {
                let panel = &self.theme;
                let locks = self.locks();
                let unlocked = !locks.lock_individuals;
                let half = (width - 12) / 2;

                // Top 2 Mode cards segmented toggles (y = 139)
                for (setting, base_x, light_id, dark_id) in [
                    (
                        ThemeSetting::Apps,
                        left,
                        theme::APPS_LIGHT,
                        theme::APPS_DARK,
                    ),
                    (
                        ThemeSetting::System,
                        left + half + 12,
                        theme::SYSTEM_LIGHT,
                        theme::SYSTEM_DARK,
                    ),
                ] {
                    let current = panel.current(setting);
                    let editable = panel.editable(setting) && unlocked;
                    let is_light = current == Some(ThemeValue::Mode(Some(1)));
                    let is_dark = current == Some(ThemeValue::Mode(Some(0)));
                    let pending = panel.row(setting).is_some_and(|row| row.pending);
                    add(
                        light_id,
                        Cow::Borrowed("Sáng"),
                        Rect(base_x + half - 112, 139, 48, 27),
                        Style::Segment { active: is_light },
                        editable && (!is_light || pending),
                    );
                    add(
                        dark_id,
                        Cow::Borrowed("Tối"),
                        Rect(base_x + half - 62, 139, 44, 27),
                        Style::Segment { active: is_dark },
                        editable && (!is_dark || pending),
                    );
                }

                // Accent color picker + AutoColorization toggle + 8 interactive swatches
                let accent_editable = panel.editable(ThemeSetting::Accent) && unlocked;
                let auto_accent = panel.accent().is_some_and(|a| a.is_automatic());
                add(
                    theme::AUTO_ACCENT,
                    Cow::Borrowed(if auto_accent {
                        "Tự động theo nền: Bật"
                    } else {
                        "Tự động theo nền"
                    }),
                    Rect(left + width - 304, 198, 150, 30),
                    Style::FilterPill {
                        active: auto_accent,
                    },
                    accent_editable,
                );
                add(
                    theme::COLOR,
                    Cow::Borrowed("Chọn màu khác..."),
                    Rect(left + width - 146, 197, 130, 32),
                    Style::Tonal(Surface::Card),
                    accent_editable,
                );
                let active_rgb = panel
                    .draft
                    .or_else(|| panel.accent().and_then(|a| a.selected_rgb()))
                    .or_else(|| panel.view.as_ref().and_then(|v| v.effective_color));
                for (i, &(rgb, name)) in theme::PRESET_SWATCHES.iter().enumerate() {
                    add(
                        theme::SWATCH_BASE + i,
                        Cow::Borrowed(name),
                        Rect(left + 16 + i as i32 * 50, 240, 40, 34),
                        Style::ColorSwatch {
                            rgb,
                            selected: !auto_accent && active_rgb == Some(rgb),
                        },
                        accent_editable,
                    );
                }

                // Title bar & window border accent card (y = 296, h = 56)
                let tb_current = panel.current(ThemeSetting::TitleBarAccent);
                let tb_editable = panel.editable(ThemeSetting::TitleBarAccent) && unlocked;
                let tb_on = panel.title_bar_accent_on();
                let tb_off = tb_current == Some(ThemeValue::Mode(Some(0)));
                let tb_pending = panel
                    .row(ThemeSetting::TitleBarAccent)
                    .is_some_and(|row| row.pending);
                add(
                    theme::TITLE_BAR_ON,
                    Cow::Borrowed("Bật"),
                    Rect(left + width - 112, 310, 48, 27),
                    Style::Segment { active: tb_on },
                    tb_editable && (!tb_on || tb_pending),
                );
                add(
                    theme::TITLE_BAR_OFF,
                    Cow::Borrowed("Tắt"),
                    Rect(left + width - 62, 310, 44, 27),
                    Style::Segment { active: tb_off },
                    tb_editable && (!tb_off || tb_pending),
                );

                // Theme Pack buttons inside pack container (y = 360)
                let pack = &self.theme_pack;
                let pack_ready = pack.supported && !pack.busy() && !locks.lock_pack;
                add(
                    theme_pack::PICK_FILE,
                    Cow::Borrowed("Chọn tệp .theme..."),
                    Rect(left + width - 166, 384, 138, 32),
                    Style::Tonal(Surface::Card),
                    pack_ready,
                );
                if pack.active() {
                    add(
                        theme_pack::RESTORE,
                        Cow::Borrowed("Khôi phục gói"),
                        Rect(left + width - 252, 444, 112, 32),
                        Style::Outlined(Surface::Card),
                        pack_ready,
                    );
                }
                add(
                    theme_pack::APPLY,
                    Cow::Borrowed("Áp gói .theme"),
                    Rect(left + width - 134, 444, 108, 32),
                    Style::Filled(Surface::Card),
                    pack_ready,
                );

                // Footer buttons
                let mut cursor = right_edge - 134;
                add(
                    theme::COLOR_APPLY,
                    Cow::Borrowed("Áp dụng thay đổi"),
                    Rect(cursor, btn_y, 134, 32),
                    Style::Filled(Surface::Footer),
                    panel.applies_color() && unlocked,
                );
                cursor -= 146;
                add(
                    theme::RESTORE_ANY,
                    Cow::Borrowed("Khôi phục chủ đề"),
                    Rect(cursor, btn_y, 138, 32),
                    Style::Outlined(Surface::Footer),
                    panel.can_restore_any() && unlocked,
                );
                if panel.has_details() {
                    cursor -= 86;
                    add(
                        theme::DETAILS,
                        Cow::Borrowed("Chi tiết"),
                        Rect(cursor, btn_y, 78, 32),
                        Style::Text(Surface::Footer),
                        !panel.busy(),
                    );
                }
            }
            Page::Icons => {
                use customize_windows_core::icons::SystemIcon;
                let panel = &self.icons;
                let enabled = panel.enabled();

                // Header right button: Nhập thêm .ico
                add(
                    icons::IMPORT,
                    Cow::Borrowed("Nhập thêm .ico"),
                    Rect(left + width - 134, 68, 134, 32),
                    Style::Tonal(Surface::Canvas),
                    enabled,
                );

                // Mode tabs (y = 114, h = 26)
                add(
                    icons::TAB_FILES,
                    Cow::Borrowed("Lối tắt (.lnk) & Thư mục"),
                    Rect(left, 114, 178, 26),
                    Style::Tab {
                        active: !panel.system_tab,
                    },
                    true,
                );
                add(
                    icons::TAB_SYSTEM,
                    Cow::Owned(format!(
                        "Biểu tượng hệ thống ({})",
                        panel.system_saved_count()
                    )),
                    Rect(left + 186, 114, 196, 26),
                    Style::Tab {
                        active: panel.system_tab,
                    },
                    true,
                );

                if !panel.system_tab {
                    let selected = panel.current.is_some();
                    let entry = panel.selected_entry();
                    let restore =
                        entry.is_some_and(|entry| entry.status != super::icons::Status::Missing);
                    let apply =
                        entry.is_none_or(|entry| entry.status == super::icons::Status::Applied);
                    let readonly =
                        panel.failed && panel.detail.to_ascii_lowercase().contains("chỉ đọc");

                    // Action buttons inside Before -> After Hero Card (y = 220)
                    let rx = left + 320;
                    add(
                        icons::SHORTCUT,
                        Cow::Borrowed("Chọn lối tắt (.lnk)"),
                        Rect(rx, 220, 138, 32),
                        Style::Outlined(Surface::Card),
                        enabled,
                    );
                    add(
                        icons::FOLDER,
                        Cow::Borrowed("Chọn thư mục"),
                        Rect(rx + 146, 220, 114, 32),
                        Style::Tonal(Surface::Card),
                        enabled && !readonly,
                    );
                    add(
                        icons::CHOOSE,
                        Cow::Borrowed("Chọn tệp .ico..."),
                        Rect(rx + 268, 220, 122, 32),
                        Style::Outlined(Surface::Card),
                        enabled,
                    );

                    // Imported .ico quick grid (up to 6 tiles at y = 308, h = 68)
                    if !panel.imported.is_empty() {
                        let tiles = panel.imported.len().min(ICON_TILE_MAX);
                        let tile_w =
                            (width - (ICON_TILE_MAX as i32 - 1) * 10) / ICON_TILE_MAX as i32;
                        let palette_bgs =
                            [0x573894, 0x1f5794, 0x85521f, 0x246b57, 0x7a335c, 0x424052];
                        for (idx, path) in panel.imported.iter().take(tiles).enumerate() {
                            let name = path
                                .file_stem()
                                .map(|s| s.to_string_lossy().into_owned())
                                .unwrap_or_else(|| "ICO".into());
                            let is_sel = panel.icon.as_ref() == Some(path);
                            add(
                                ICON_TILE_BASE + idx,
                                Cow::Owned(name),
                                Rect(left + idx as i32 * (tile_w + 10), 308, tile_w, 68),
                                Style::IconTile {
                                    icon: Icon::Icons,
                                    tint_bg: palette_bgs[idx % palette_bgs.len()],
                                    selected: is_sel,
                                },
                                enabled,
                            );
                        }
                    }

                    // Quick per-row restore buttons on customized items (up to 2 rows at y = 424, 482)
                    for (idx, _) in panel.rows.iter().take(2).enumerate() {
                        add(
                            ICON_ROW_RESTORE_BASE + idx,
                            Cow::Borrowed("Khôi phục"),
                            Rect(left + width - 102, 424 + idx as i32 * 58, 88, 32),
                            Style::Outlined(Surface::Card),
                            enabled,
                        );
                    }

                    // Footer buttons
                    let mut cursor = right_edge - 146;
                    add(
                        icons::APPLY,
                        Cow::Borrowed("Áp dụng biểu tượng"),
                        Rect(cursor, btn_y, 146, 32),
                        Style::Filled(Surface::Footer),
                        enabled && apply && selected && panel.icon.is_some(),
                    );
                    if !panel.rows.is_empty() {
                        cursor -= 136;
                        add(
                            icons::RESTORE_ALL,
                            Cow::Borrowed("Khôi phục tất cả"),
                            Rect(cursor, btn_y, 128, 32),
                            Style::Outlined(Surface::Footer),
                            enabled,
                        );
                    } else if restore {
                        cursor -= 100;
                        add(
                            icons::RESTORE,
                            Cow::Borrowed("Khôi phục"),
                            Rect(cursor, btn_y, 92, 32),
                            Style::Outlined(Surface::Footer),
                            enabled,
                        );
                    }
                    if selected {
                        cursor -= 114;
                        add(
                            icons::REFRESH,
                            Cow::Borrowed("Làm mới cache"),
                            Rect(cursor, btn_y, 106, 32),
                            Style::Text(Surface::Footer),
                            enabled,
                        );
                    }
                } else {
                    // System Icons Tab (HKCU CLSID DefaultIcon)
                    let card_w = (width - 40) / 5;
                    let tints = [0x1f5794, 0x573894, 0x246b57, 0x424052, 0x85521f];
                    let card_icons = [
                        Icon::Monitor,
                        Icon::Folder,
                        Icon::Widgets,
                        Icon::Restore,
                        Icon::Icons,
                    ];
                    for (idx, sys) in SystemIcon::ALL.into_iter().enumerate() {
                        add(
                            icons::SYS_CARD_BASE + idx,
                            Cow::Borrowed(sys.label()),
                            Rect(left + idx as i32 * (card_w + 10), 148, card_w, 84),
                            Style::IconTile {
                                icon: card_icons[idx],
                                tint_bg: tints[idx],
                                selected: panel.selected_system == sys,
                            },
                            enabled,
                        );
                    }

                    // Choose .ico button inside selected system icon detail card (y = 290)
                    add(
                        icons::CHOOSE,
                        Cow::Borrowed("Chọn tệp .ico..."),
                        Rect(left + width - 146, 290, 130, 32),
                        Style::Tonal(Surface::Card),
                        enabled,
                    );

                    // Imported .ico quick grid (y = 374, h = 68)
                    if !panel.imported.is_empty() {
                        let tiles = panel.imported.len().min(ICON_TILE_MAX);
                        let tile_w =
                            (width - (ICON_TILE_MAX as i32 - 1) * 10) / ICON_TILE_MAX as i32;
                        let palette_bgs =
                            [0x573894, 0x1f5794, 0x85521f, 0x246b57, 0x7a335c, 0x424052];
                        for (idx, path) in panel.imported.iter().take(tiles).enumerate() {
                            let name = path
                                .file_stem()
                                .map(|s| s.to_string_lossy().into_owned())
                                .unwrap_or_else(|| "ICO".into());
                            let is_sel = panel.icon.as_ref() == Some(path);
                            add(
                                ICON_TILE_BASE + idx,
                                Cow::Owned(name),
                                Rect(left + idx as i32 * (tile_w + 10), 374, tile_w, 68),
                                Style::IconTile {
                                    icon: Icon::Icons,
                                    tint_bg: palette_bgs[idx % palette_bgs.len()],
                                    selected: is_sel,
                                },
                                enabled,
                            );
                        }
                    }

                    // Footer buttons for System Icons
                    let sys_entry = panel.selected_system_entry();
                    let can_restore_selected = sys_entry.is_some_and(|e| e.can_restore);
                    let any_system_saved = panel.system_saved_count() > 0;
                    let mut cursor = right_edge - 146;
                    add(
                        icons::SYS_APPLY,
                        Cow::Borrowed("Áp dụng biểu tượng"),
                        Rect(cursor, btn_y, 146, 32),
                        Style::Filled(Surface::Footer),
                        enabled && panel.icon.is_some(),
                    );
                    if can_restore_selected {
                        cursor -= 130;
                        add(
                            icons::SYS_RESTORE,
                            Cow::Borrowed("Khôi phục mục này"),
                            Rect(cursor, btn_y, 122, 32),
                            Style::Outlined(Surface::Footer),
                            enabled,
                        );
                    }
                    if any_system_saved {
                        cursor -= 136;
                        add(
                            icons::SYS_RESTORE_ALL,
                            Cow::Borrowed("Khôi phục tất cả"),
                            Rect(cursor, btn_y, 128, 32),
                            Style::Outlined(Surface::Footer),
                            enabled,
                        );
                    }
                    cursor -= 114;
                    add(
                        icons::SYS_REFRESH,
                        Cow::Borrowed("Làm mới cache"),
                        Rect(cursor, btn_y, 106, 32),
                        Style::Text(Surface::Footer),
                        enabled,
                    );
                }
            }
            Page::Cursors => {
                let panel = &self.cursors;
                let locked = self.locks().lock_individuals;
                let editable = panel.editable(locked);

                // Header right Select: Bộ con trỏ
                add(
                    cursors::PICK_SCHEME,
                    Cow::Owned(format!("Bộ: {}", panel.scheme_label())),
                    Rect(left + width - 204, 67, 204, 34),
                    Style::SelectPill {
                        outer: Surface::Canvas,
                    },
                    editable,
                );

                // 6 Visual Cursor Role Preview Cards (y = 144, h = 100)
                let cw = (width - 50) / 6;
                for (idx, role) in cursors::FEATURED_ROLES.into_iter().enumerate() {
                    let custom = panel.shown().is_some_and(|s| !s.role_path(role).is_empty());
                    add(
                        cursors::ROLE_CARD_BASE + idx,
                        Cow::Borrowed(role.label()),
                        Rect(left + idx as i32 * (cw + 10), 144, cw, 100),
                        Style::CursorCard {
                            role,
                            custom,
                            selected: panel.selected_role == role,
                        },
                        editable,
                    );
                }

                // Inside editor container: Role select + File picker + Reset role
                add(
                    cursors::PICK_ROLE,
                    Cow::Borrowed(panel.selected_role.label()),
                    Rect(left + width - 224, 279, 196, 34),
                    Style::SelectPill {
                        outer: Surface::Card,
                    },
                    editable,
                );
                add(
                    cursors::PICK_FILE,
                    Cow::Borrowed("Chọn tệp..."),
                    Rect(left + width - 130, 346, 102, 32),
                    Style::Tonal(Surface::Card),
                    editable,
                );
                add(
                    cursors::CLEAR_ROLE,
                    Cow::Borrowed("Xóa vai trò này về mặc định"),
                    Rect(left + width - 216, 404, 200, 32),
                    Style::Outlined(Surface::Footer),
                    editable,
                );

                // Footer buttons
                let mut cursor = right_edge - 130;
                add(
                    cursors::APPLY,
                    Cow::Borrowed("Áp dụng con trỏ"),
                    Rect(cursor, btn_y, 130, 32),
                    Style::Filled(Surface::Footer),
                    panel.can_apply(locked),
                );
                cursor -= 142;
                add(
                    cursors::RESTORE,
                    Cow::Borrowed("Khôi phục con trỏ"),
                    Rect(cursor, btn_y, 134, 32),
                    Style::Outlined(Surface::Footer),
                    panel.can_restore(locked),
                );
                if panel.has_details() {
                    cursor -= 86;
                    add(
                        cursors::DETAILS,
                        Cow::Borrowed("Chi tiết"),
                        Rect(cursor, btn_y, 78, 32),
                        Style::Text(Surface::Footer),
                        !panel.busy(),
                    );
                }
            }
            Page::Widgets => {
                let clock_avail = self.clock_available();
                add(
                    TOGGLE_DESKTOP_MODE,
                    Cow::Borrowed("Chế độ Desktop (AppBar cạnh trên 48px)"),
                    Rect(left, 278, width, 54),
                    Style::SwitchRow {
                        icon: Icon::Widgets,
                        on: self.desktop_mode.is_some(),
                        note: SwitchNote::Static(
                            "Hiển thị 3 cụm nổi lấy màu từ hình nền tĩnh, bảng Điều khiển nhanh và Tổng quan Desktop.",
                        ),
                        outer: Surface::Canvas,
                        highlight_when_on: true,
                    },
                    desktop_mode::Mode::supported(self.build),
                );
                add(
                    TOGGLE_CLOCK,
                    Cow::Borrowed("Đồng hồ desktop"),
                    Rect(left, 338, width, 52),
                    Style::SwitchRow {
                        icon: Icon::Clock,
                        on: self.clock.is_some(),
                        note: SwitchNote::Static(
                            "Hiển thị ngày giờ gọn nhẹ trên desktop theo định dạng vùng Windows, tự ẩn khi bạn tắt.",
                        ),
                        outer: Surface::Canvas,
                        highlight_when_on: true,
                    },
                    clock_avail,
                );

                // Clock customization card (y = 398, h = 98): Corner (4), Font size (3), Show date (2)
                let corner_x = left + width - 356;
                for (idx, corner) in ClockCorner::ALL.into_iter().enumerate() {
                    add(
                        CLOCK_CORNER_BASE + idx,
                        Cow::Borrowed(corner.label()),
                        Rect(corner_x + idx as i32 * 86, 410, 82, 27),
                        Style::Segment {
                            active: self.clock_config.corner == corner,
                        },
                        clock_avail,
                    );
                }
                let size_x = left + 124;
                for (idx, scale) in ClockScale::ALL.into_iter().enumerate() {
                    add(
                        CLOCK_SIZE_BASE + idx,
                        Cow::Borrowed(scale.label()),
                        Rect(size_x + idx as i32 * 64, 454, 60, 27),
                        Style::Segment {
                            active: self.clock_config.font_scale == scale,
                        },
                        clock_avail,
                    );
                }
                add(
                    CLOCK_DATE_ON,
                    Cow::Borrowed("Hiện ngày"),
                    Rect(left + width - 178, 454, 84, 27),
                    Style::Segment {
                        active: self.clock_config.show_date,
                    },
                    clock_avail,
                );
                add(
                    CLOCK_DATE_OFF,
                    Cow::Borrowed("Chỉ giờ"),
                    Rect(left + width - 90, 454, 74, 27),
                    Style::Segment {
                        active: !self.clock_config.show_date,
                    },
                    clock_avail,
                );
            }
            Page::Profiles => {
                let panel = &self.profiles;
                let ready = !self.busy();
                let has_selected = panel.selected_profile().is_some();

                // Save new profile button inside top input card (y = 135, h = 32)
                add(
                    profiles::SAVE_NEW,
                    Cow::Borrowed("Lưu hồ sơ mới"),
                    Rect(left + width - 148, 135, 134, 32),
                    Style::Filled(Surface::Card),
                    ready,
                );

                // Up to 6 saved profile cards in a 3x2 grid (y = 216 & 294, h = 68)
                let col_w = (width - 20) / 3;
                let tints = [0x4f378b, 0x1f5794, 0x246b57, 0x85521f, 0x7a335c, 0x424052];
                for (idx, prof) in panel.profiles.iter().take(profiles::CARD_MAX).enumerate() {
                    let cx = left + (idx as i32 % 3) * (col_w + 10);
                    let cy = 216 + (idx as i32 / 3) * 78;
                    let is_sel = panel.selected.as_deref() == Some(prof.id.as_str());
                    add(
                        profiles::CARD_BASE + idx,
                        Cow::Owned(prof.name.clone()),
                        Rect(cx, cy, col_w, 68),
                        Style::IconTile {
                            icon: Icon::Sparkles,
                            tint_bg: tints[idx % tints.len()],
                            selected: is_sel,
                        },
                        ready,
                    );
                }
                if panel.profiles.len() > profiles::CARD_MAX {
                    add(
                        profiles::MORE,
                        Cow::Owned(format!("Tất cả ({})…", panel.profiles.len())),
                        Rect(left + width - 118, 184, 118, 24),
                        Style::Tonal(Surface::Canvas),
                        ready,
                    );
                }

                // Selected profile action buttons (y = 438, h = 32)
                if has_selected {
                    add(
                        profiles::UPDATE,
                        Cow::Borrowed("Cập nhật từ hiện tại"),
                        Rect(left + width - 266, 438, 152, 32),
                        Style::Tonal(Surface::Card),
                        ready,
                    );
                    add(
                        profiles::DELETE,
                        Cow::Borrowed("Xóa hồ sơ"),
                        Rect(left + width - 106, 438, 92, 32),
                        Style::Outlined(Surface::Card),
                        ready,
                    );
                }

                // Footer buttons
                let mut cursor = right_edge - 134;
                add(
                    profiles::APPLY,
                    Cow::Borrowed("Áp dụng hồ sơ"),
                    Rect(cursor, btn_y, 134, 32),
                    Style::Filled(Surface::Footer),
                    ready && has_selected,
                );
                if !panel.details.is_empty() {
                    cursor -= 86;
                    add(
                        profiles::DETAILS,
                        Cow::Borrowed("Chi tiết"),
                        Rect(cursor, btn_y, 78, 32),
                        Style::Text(Surface::Footer),
                        !panel.busy(),
                    );
                }
            }
            Page::Restore => {
                // Module filter pills (y = 122, h = 26)
                let mut fx = left;
                for (idx, filter) in RestoreFilter::ALL.into_iter().enumerate() {
                    let count = match filter {
                        RestoreFilter::All => paint::total_restore_count(self),
                        RestoreFilter::Taskbar => paint::taskbar_restore_count(self),
                        RestoreFilter::Explorer => self.explorer.saved_count(),
                        RestoreFilter::Start => self.start.saved_count(),
                        RestoreFilter::Wallpaper => usize::from(self.wallpaper.restore_available()),
                        RestoreFilter::Theme => {
                            self.theme.restorable_settings().len()
                                + usize::from(self.theme_pack.active())
                        }
                        RestoreFilter::Icons => {
                            self.icons.rows.len() + self.icons.system_saved_count()
                        }
                        RestoreFilter::Cursors => {
                            usize::from(self.cursors.view.as_ref().is_some_and(|v| v.restore))
                        }
                    };
                    let lbl = format!("{} ({count})", filter.label());
                    let pw = (lbl.chars().count() as i32 * 7 + 22).clamp(74, 126);
                    add(
                        RESTORE_FILTER_BASE + idx,
                        Cow::Owned(lbl),
                        Rect(fx, 122, pw, 26),
                        Style::Tab {
                            active: self.restore_filter == filter,
                        },
                        true,
                    );
                    fx += pw + 8;
                }

                // Bottom info card button: Mở thư mục mốc (y = 459)
                add(
                    RESTORE_OPEN_FOLDER,
                    Cow::Borrowed("Mở thư mục mốc"),
                    Rect(left + width - 140, 459, 126, 32),
                    Style::Tonal(Surface::Footer),
                    true,
                );

                // Footer buttons
                let tb_count = paint::taskbar_restore_count(self);
                let restore_label = if tb_count > 0 {
                    Cow::Owned(format!("Khôi phục Taskbar ({tb_count})"))
                } else {
                    Cow::Borrowed("Khôi phục tất cả")
                };
                let rw = 166;
                let mut cursor = right_edge - rw;
                add(
                    RESTORE_SETTINGS,
                    restore_label,
                    Rect(cursor, btn_y, rw, 32),
                    Style::Filled(Surface::Footer),
                    self.can_restore(),
                );
                cursor -= 136;
                add(
                    RESTORE_RECHECK,
                    Cow::Borrowed("Kiểm tra lại mốc"),
                    Rect(cursor, btn_y, 128, 32),
                    Style::Outlined(Surface::Footer),
                    !self.busy(),
                );
                if !self.taskbar.details.is_empty() {
                    cursor -= 86;
                    add(
                        DETAILS,
                        Cow::Borrowed("Chi tiết"),
                        Rect(cursor, btn_y, 78, 32),
                        Style::Text(Surface::Footer),
                        true,
                    );
                }
            }
            Page::Appearance => {
                // Row 1: M3 Theme segmented control (y = 160)
                add(
                    FOLLOW_WINDOWS,
                    Cow::Borrowed("Theo hệ thống"),
                    Rect(left + width - 246, 160, 114, 27),
                    Style::Segment {
                        active: self.appearance_theme == appearance::Theme::Windows,
                    },
                    true,
                );
                add(
                    LIGHT,
                    Cow::Borrowed("Sáng"),
                    Rect(left + width - 128, 160, 56, 27),
                    Style::Segment {
                        active: self.appearance_theme == appearance::Theme::Light,
                    },
                    true,
                );
                add(
                    DARK,
                    Cow::Borrowed("Tối"),
                    Rect(left + width - 68, 160, 50, 27),
                    Style::Segment {
                        active: self.appearance_theme == appearance::Theme::Dark,
                    },
                    true,
                );

                // Row 2: Opacity step buttons beside slider (y = SLIDER_Y - 12)
                let slider = self.slider_x(&viewport);
                add(
                    OPACITY_DOWN,
                    Cow::Borrowed("−"),
                    Rect(slider - 36, SLIDER_Y - 12, 26, 26),
                    Style::Caption(CaptionKind::Step("−")),
                    true,
                );
                add(
                    OPACITY_UP,
                    Cow::Borrowed("+"),
                    Rect(slider + SLIDER_WIDTH + 10, SLIDER_Y - 12, 26, 26),
                    Style::Caption(CaptionKind::Step("+")),
                    true,
                );

                // Row 3: Close button behavior segmented control (y = 330)
                add(
                    CLOSE_TO_TRAY_ON,
                    Cow::Borrowed("Thu về khay"),
                    Rect(left + width - 206, 330, 100, 27),
                    Style::Segment {
                        active: self.close_to_tray,
                    },
                    true,
                );
                add(
                    CLOSE_TO_TRAY_OFF,
                    Cow::Borrowed("Thoát hẳn"),
                    Rect(left + width - 102, 330, 84, 27),
                    Style::Segment {
                        active: !self.close_to_tray,
                    },
                    true,
                );

                // Telemetry card right button: Đo lại tài nguyên (y = 415)
                add(
                    REFRESH_METRICS,
                    Cow::Borrowed("Đo lại tài nguyên"),
                    Rect(left + width - 150, 415, 134, 32),
                    Style::Outlined(Surface::Footer),
                    true,
                );

                // Footer buttons: Thu về khay | Thoát ứng dụng
                add(
                    EXIT,
                    Cow::Borrowed("Thoát ứng dụng"),
                    Rect(right_edge - 124, btn_y, 124, 32),
                    Style::Filled(Surface::Footer),
                    true,
                );
                add(
                    HIDE,
                    Cow::Borrowed("Thu về khay"),
                    Rect(right_edge - 234, btn_y, 102, 32),
                    Style::Tonal(Surface::Footer),
                    self.tray,
                );
            }
            Page::Search => {
                // Up to 5 live search result rows (y = 182 + i * 60)
                for (slot, &entry_idx) in self
                    .search_results
                    .iter()
                    .take(SEARCH_RESULT_MAX)
                    .enumerate()
                {
                    let entry = search::ENTRIES[entry_idx];
                    add(
                        SEARCH_RESULT_BASE + slot,
                        Cow::Borrowed(entry.title),
                        Rect(left + 14, 182 + slot as i32 * 59, width - 28, 53),
                        Style::SearchResult {
                            entry_index: entry_idx,
                            selected: self.search_selected == slot,
                        },
                        true,
                    );
                }

                // Footer buttons
                let mut cursor = right_edge - 122;
                add(
                    SEARCH_CLOSE,
                    Cow::Borrowed("Đóng tìm kiếm"),
                    Rect(cursor, btn_y, 122, 32),
                    Style::Tonal(Surface::Footer),
                    true,
                );
                if self.collapsed {
                    cursor -= 154;
                    add(
                        SEARCH_EXPAND_SIDEBAR,
                        Cow::Borrowed("Mở rộng thanh bên"),
                        Rect(cursor, btn_y, 146, 32),
                        Style::Outlined(Surface::Footer),
                        true,
                    );
                }
            }
        }

        // Sync native EDIT controls on active pages
        self.sync_inline_edits(window, &viewport);

        // SAFETY: All controls belong to this GUI thread. The system copies each
        // NUL-terminated caption before CreateWindowExW returns. The class name
        // denotes a built-in BUTTON and the menu field is its child identifier.
        unsafe {
            let instance = GetModuleHandleW(null());
            for button in &mut next {
                if let Some(old) = self.buttons.iter().find(|old| old.id == button.id) {
                    button.window = old.window;
                } else {
                    let rect = button.rect.scaled(scale);
                    let label = wide(&button.label);
                    button.window = CreateWindowExW(
                        0,
                        w!("BUTTON"),
                        label.as_ptr(),
                        WS_CHILD | WS_TABSTOP | BS_OWNERDRAW as u32,
                        rect.left,
                        rect.top,
                        rect.right - rect.left,
                        rect.bottom - rect.top,
                        window,
                        button.id as HMENU,
                        instance,
                        null(),
                    );
                    if !button.window.is_null() {
                        subclass_button(button.window);
                    }
                }
                if button.window.is_null() {
                    for created in next.iter().filter(|candidate| {
                        !candidate.window.is_null()
                            && !self.buttons.iter().any(|old| old.id == candidate.id)
                    }) {
                        DestroyWindow(created.window);
                    }
                    return false;
                }
            }
            for button in &self.buttons {
                if !next.iter().any(|candidate| candidate.id == button.id) {
                    DestroyWindow(button.window);
                }
            }
            if self.page == Page::Taskbar
                && !self
                    .buttons
                    .iter()
                    .map(|button| button.id)
                    .eq(next.iter().map(|button| button.id))
            {
                // IsDialogMessageW follows child Z order. Place newly revealed
                // settings directly after their group for keyboard navigation.
                let mut previous = HWND_TOP;
                for button in &next {
                    SetWindowPos(
                        button.window,
                        previous,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                    previous = button.window;
                }
            }
            for button in &next {
                if let Some(old) = self.buttons.iter().find(|old| old.id == button.id) {
                    if old.label != button.label {
                        let label = wide(&button.label);
                        SetWindowTextW(button.window, label.as_ptr());
                    }
                    if old.rect != button.rect || self.layout_scale != scale {
                        let rect = button.rect.scaled(scale);
                        MoveWindow(
                            button.window,
                            rect.left,
                            rect.top,
                            rect.right - rect.left,
                            rect.bottom - rect.top,
                            0,
                        );
                    }
                    if old.enabled != button.enabled {
                        EnableWindow(button.window, i32::from(button.enabled));
                    }
                    if old.visible != button.visible {
                        ShowWindow(
                            button.window,
                            if button.visible { SW_SHOWNA } else { SW_HIDE },
                        );
                    }
                } else {
                    EnableWindow(button.window, i32::from(button.enabled));
                    if button.visible {
                        ShowWindow(button.window, SW_SHOWNA);
                    }
                }
                InvalidateRect(button.window, null(), 0);
            }
            InvalidateRect(window, null(), 0);
        }
        self.buttons = next;
        self.layout_scale = scale;
        true
    }

    fn navigate(&mut self, window: HWND, page: Page) {
        let page = if page == Page::LiveWallpaper
            && !SHOW_HIGH_RISK_FEATURES
            && !self.live.active()
            && !self.live.stale
        {
            Page::Wallpaper
        } else {
            page
        };
        let previous = self.page;
        self.page = page;
        if page == Page::LiveWallpaper {
            self.live.inspect();
        }
        if matches!(
            page,
            Page::Taskbar | Page::Restore | Page::Home | Page::Search
        ) {
            self.taskbar.refresh();
            if !self.taskbar.busy() {
                self.sync_taskbar_behaviors();
            }
        }
        if self.layout(window) {
            if matches!(page, Page::Explorer | Page::Restore) && self.explorer.refresh(window) {
                self.layout(window);
            }
            if matches!(page, Page::Start | Page::Restore) && self.start.refresh(window) {
                self.layout(window);
            }
            if matches!(
                page,
                Page::Wallpaper | Page::Theme | Page::Cursors | Page::Restore
            ) && self.theme_pack.refresh(window)
            {
                self.layout(window);
            }
            if matches!(
                page,
                Page::Wallpaper | Page::Home | Page::Widgets | Page::Restore
            ) && !self.wallpaper.busy()
            {
                self.wallpaper.refresh(window);
                self.layout(window);
            }
            if page == Page::Profiles {
                self.profiles.reload();
                self.layout(window);
            }
            if matches!(page, Page::Icons | Page::Restore) {
                self.icons.refresh(window);
                self.layout(window);
            }
            if matches!(page, Page::Theme | Page::Restore | Page::WindowManager)
                && self.theme.refresh(window)
            {
                self.layout(window);
            }
            if matches!(page, Page::Cursors | Page::Restore) && self.cursors.refresh(window) {
                self.layout(window);
            }
            if page == Page::Search {
                if !self.search_edit.is_null() {
                    // SAFETY: Child EDIT is live and visible on Page::Search.
                    unsafe { SetFocus(self.search_edit) };
                }
            } else {
                let focused_id = NAV_ITEMS
                    .iter()
                    .find(|(_, _, candidate, _)| *candidate == page.sidebar_page())
                    .map_or(SIDEBAR, |(id, _, _, _)| *id);
                if let Some(button) = self.buttons.iter().find(|button| button.id == focused_id) {
                    // SAFETY: The selected control is visible and owned by this GUI thread.
                    unsafe { SetFocus(button.window) };
                }
            }
        } else {
            self.page = previous;
        }
    }

    fn hide(&mut self, window: HWND) {
        // SAFETY: The owner window stays alive to receive tray notifications.
        unsafe { ShowWindow(window, if self.tray { SW_HIDE } else { SW_MINIMIZE }) };
    }

    fn change_opacity(&mut self, window: HWND, opacity: u8) -> bool {
        let opacity = opacity.clamp(MIN_OPACITY, 100);
        let alpha = ((u16::from(opacity) * 255 + 50) / 100) as u8;
        // SAFETY: This top-level HWND has WS_EX_LAYERED. LWA_ALPHA composites
        // the parent and its child controls as one window.
        unsafe {
            if SetLayeredWindowAttributes(window, 0, alpha, LWA_ALPHA) == 0 {
                return false;
            }
            self.opacity = opacity;
            if self.page == Page::Appearance {
                let bounds = paint::opacity_bounds(self, &Viewport::for_window(window));
                InvalidateRect(window, &bounds, 0);
            }
        }
        true
    }

    fn show(&mut self, window: HWND) {
        // SAFETY: This is the existing owner window for this desktop.
        unsafe {
            ShowWindow(
                window,
                if IsIconic(window) != 0 {
                    SW_RESTORE
                } else {
                    SW_SHOW
                },
            );
            SetForegroundWindow(window);
            PostMessageW(window, REFRESH_SETTINGS, 0, 0);
        }
        if self.page == Page::Wallpaper {
            self.wallpaper.refresh(window);
            self.layout(window);
        }
    }

    fn start_settings(&mut self, window: HWND, action: Action) {
        let target = window as usize;
        self.taskbar.start(action, move || {
            // SAFETY: The owner keeps this HWND live until completion.
            unsafe { PostMessageW(target as HWND, SETTINGS_FINISHED, 0, 0) };
        });
    }

    fn reconcile_advanced(&mut self, window: HWND) {
        if let Some(action) = self.advanced.next_action(window, &self.taskbar) {
            self.start_settings(window, action);
            if !self.taskbar.busy() {
                self.advanced.finish(action, &self.taskbar);
            }
        }
    }

    fn can_restore_temporary_auto_hide(&self) -> bool {
        self.advanced.supported
            && !self.advanced.watching()
            && !self.taskbar.busy()
            && self.taskbar.adaptive_saved()
            && self.taskbar.auto_hide_available()
    }

    fn edit_taskbar_setting(&mut self, window: HWND, id: usize, setting: Setting) {
        if !self.taskbar.available(setting) {
            return;
        }
        if taskbar::has_dropdown(setting) {
            let Some(button) = self.buttons.iter().find(|button| button.id == id) else {
                return;
            };
            let choices: Vec<_> = self.taskbar.dropdown_values(setting).collect();
            let current = self.taskbar.value(setting);
            let checked = choices.iter().position(|&value| Some(value) == current);
            let labels: Vec<_> = choices
                .iter()
                .map(|&value| taskbar::value_label(setting, Some(value)))
                .collect();
            let Some(index) = dropdown::choose(
                window,
                button.window,
                labels.iter().map(String::as_str),
                checked,
                self.dark,
                true,
            ) else {
                return;
            };
            let Some(&value) = choices.get(index) else {
                return;
            };
            self.taskbar.set_value(setting, value);
        } else {
            self.taskbar.toggle(setting);
        }
        self.layout(window);
    }

    fn command(&mut self, window: HWND, id: usize) {
        if let Some((_, _, page, _)) = NAV_ITEMS.iter().find(|(item, _, _, _)| *item == id) {
            self.navigate(window, *page);
            return;
        }
        match id {
            SEARCH_TRIGGER => self.open_search(window),
            SEARCH_CLOSE => {
                let target = self.previous_page;
                self.navigate(window, target);
            }
            SEARCH_EXPAND_SIDEBAR => {
                self.collapsed = false;
                self.layout(window);
            }
            SEARCH_RESULT_BASE..=SEARCH_RESULT_LAST if self.page == Page::Search => {
                let slot = id - SEARCH_RESULT_BASE;
                if let Some(&entry_idx) = self.search_results.get(slot) {
                    self.search_selected = slot;
                    self.execute_search_action(window, entry_idx);
                }
            }
            HOME_WM_CENTER => {
                self.window_manager.command(window_manager::AUTO_CENTER);
                self.layout(window);
            }
            HOME_WM_TOPMOST => {
                self.window_manager.command(window_manager::ALWAYS_ON_TOP);
                self.layout(window);
            }
            HOME_OPEN_WM => self.navigate(window, Page::WindowManager),
            HOME_OPEN_EXPLORER => self.navigate(window, Page::Explorer),
            HOME_OPEN_TASKBAR => self.navigate(window, Page::Taskbar),
            HOME_OPEN_RESTORE_HERO | HOME_OPEN_RESTORE_FOOTER | RESTORE => {
                self.navigate(window, Page::Restore)
            }
            HOME_OPEN_WALLPAPER => self.navigate(window, Page::Wallpaper),
            HOME_OPEN_THEME => self.navigate(window, Page::Theme),
            HOME_OPEN_ICONS => self.navigate(window, Page::Icons),
            HOME_OPEN_CURSORS => self.navigate(window, Page::Cursors),
            WALLPAPER_TAB_STATIC => self.navigate(window, Page::Wallpaper),
            WALLPAPER_TAB_LIVE => self.navigate(window, Page::LiveWallpaper),
            id if self.page == Page::Wallpaper
                && (wallpaper::COMMANDS.contains(&id) || id == WALLPAPER_PICK_FILE) =>
            {
                let effective_id = if id == WALLPAPER_PICK_FILE {
                    wallpaper::PICTURE
                } else {
                    id
                };
                if (self.live.active() || self.locks().lock_individuals)
                    && effective_id != wallpaper::DETAILS
                    && (self.locks().lock_individuals
                        || matches!(effective_id, wallpaper::APPLY | wallpaper::RESTORE))
                {
                    return;
                }
                if let Some(button) = self.buttons.iter().find(|button| button.id == id) {
                    self.wallpaper
                        .command(window, button.window, effective_id, self.dark);
                    self.layout(window);
                }
            }
            ICON_TILE_BASE..=ICON_TILE_LAST if self.page == Page::Icons => {
                if let Some(path) = self.icons.imported.get(id - ICON_TILE_BASE).cloned() {
                    self.icons.icon = Some(path);
                    self.icons.detail.clear();
                    self.icons.failed = false;
                    self.layout(window);
                }
            }
            ICON_ROW_RESTORE_BASE..=ICON_ROW_RESTORE_LAST if self.page == Page::Icons => {
                let idx = id - ICON_ROW_RESTORE_BASE;
                if let Some(item) = self.icons.rows.get(idx).map(|r| r.item.clone()) {
                    self.icons.current = Some(item);
                    if let Some(button) = self.buttons.iter().find(|b| b.id == id) {
                        self.icons.command(window, button.window, icons::RESTORE);
                        self.layout(window);
                    }
                }
            }
            id if self.page == Page::Profiles && profiles::handles_command(id) => match id {
                profiles::SAVE_NEW => self.submit_profile_save_new(window),
                profiles::UPDATE if !self.busy() => {
                    self.profiles.start_update(
                        window,
                        self.build,
                        self.window_manager.config.clone(),
                        self.clock_config,
                    );
                    self.layout(window);
                }
                profiles::APPLY if !self.busy() => {
                    let theme_locked = self.locks().lock_individuals;
                    self.profiles.start_apply(window, self.build, theme_locked);
                    self.layout(window);
                }
                profiles::DELETE if !self.busy() => {
                    self.profiles.delete_selected();
                    self.layout(window);
                }
                profiles::MORE => {
                    if let Some(button) = self.buttons.iter().find(|b| b.id == id) {
                        let btn_hwnd = button.window;
                        self.profiles.select_from_popup(window, btn_hwnd);
                        self.layout(window);
                    }
                }
                profiles::DETAILS => self.profiles.show_details(window),
                profiles::CARD_BASE..=profiles::CARD_LAST => {
                    if let Some(prof) = self.profiles.profiles.get(id - profiles::CARD_BASE) {
                        self.profiles.selected = Some(prof.id.clone());
                        self.profiles.message.clear();
                        self.profiles.details.clear();
                        self.profiles.failed = false;
                        self.layout(window);
                    }
                }
                _ => {}
            },
            id if self.page == Page::Icons && icons::handles_command(id) => {
                if let Some(button) = self.buttons.iter().find(|button| button.id == id) {
                    self.icons.command(window, button.window, id);
                    self.layout(window);
                }
            }
            window_manager::WINDOW_BORDER if self.page == Page::WindowManager => {
                if !self.locks().lock_individuals {
                    self.theme.toggle_title_bar_accent(window);
                    self.layout(window);
                }
            }
            id if self.page == Page::WindowManager && window_manager::handles_command(id) => {
                match id {
                    window_manager::EXC_ADD => self.submit_wm_exception_edit(window),
                    window_manager::EXC_PICK_EXE => {
                        self.window_manager.pick_exe(window);
                        self.layout(window);
                    }
                    window_manager::EXC_ALL => {
                        if let Some(button) = self.buttons.iter().find(|b| b.id == id) {
                            let btn_hwnd = button.window;
                            self.window_manager.manage_all_popup(window, btn_hwnd);
                            self.layout(window);
                        }
                    }
                    _ => {
                        self.window_manager.command(id);
                        self.layout(window);
                    }
                }
            }
            id if self.page == Page::Explorer && explorer::COMMANDS.contains(&id) => {
                if let Some(button) = self.buttons.iter().find(|button| button.id == id) {
                    self.explorer.command(window, button.window, id);
                    self.layout(window);
                }
            }
            id if self.page == Page::Start && start::COMMANDS.contains(&id) => {
                if let Some(button) = self.buttons.iter().find(|button| button.id == id) {
                    self.start.command(window, button.window, id);
                    self.layout(window);
                }
            }
            id if self.page == Page::Theme && theme::handles_command(id) => {
                if self.locks().lock_individuals && id != theme::DETAILS {
                    return;
                }
                if let Some(button) = self.buttons.iter().find(|button| button.id == id) {
                    self.theme.command(window, button.window, id);
                    self.layout(window);
                }
            }
            id if self.page == Page::Theme && theme_pack::COMMANDS.contains(&id) => {
                if self.locks().lock_pack || self.theme_pack.busy() {
                    return;
                }
                match id {
                    theme_pack::PICK_FILE => self.theme_pack.pick_file(window),
                    theme_pack::APPLY => {
                        let selected = self.theme_pack.selected_file.clone();
                        let name = selected
                            .as_ref()
                            .and_then(|path| path.file_stem())
                            .map(|stem| stem.to_string_lossy().into_owned())
                            .unwrap_or_else(|| "CustomizeWindows".into());
                        self.pending_pack_apply = Some((name, selected, self.theme.draft));
                    }
                    theme_pack::RESTORE => {
                        self.theme_pack.restore(window);
                    }
                    _ => {}
                }
                self.layout(window);
            }
            id if self.page == Page::Cursors && cursors::COMMANDS.contains(&id) => {
                let locked_by_pack = self.locks().lock_individuals;
                if let Some(button) = self.buttons.iter().find(|button| button.id == id) {
                    self.cursors
                        .command(window, button.window, id, locked_by_pack, self.dark);
                    self.layout(window);
                }
            }
            live::FILE..=LAST_RULE if self.page == Page::LiveWallpaper => {
                match id {
                    live::FILE | live::FOLDER => {
                        let chosen = if id == live::FILE {
                            live::pick_file(window)
                        } else {
                            live::pick_folder(window)
                        };
                        match chosen {
                            Ok(Some(path)) => {
                                self.live.source = Some(path);
                                self.live.message.clear();
                            }
                            Ok(None) => {}
                            Err(error) => self.live.message = error.to_string(),
                        }
                    }
                    live::START
                        if !self.wallpaper.busy()
                            && !self.theme_pack.busy()
                            && !self.exit_after_operation =>
                    {
                        self.live.start(window);
                    }
                    live::STOP => self.live.stop(window, "Đã tắt hình nền động."),
                    live::RECOVER => self.live.recover(),
                    live::STATIC_WALLPAPER => {
                        self.navigate(window, Page::Wallpaper);
                        return;
                    }
                    live::FIRST_RULE..=LAST_RULE => {
                        if let Some(rule) = Rule::ALL
                            .into_iter()
                            .find(|rule| *rule as usize == id - live::FIRST_RULE)
                        {
                            self.live.rules.toggle(rule);
                            self.live.recheck(window);
                        }
                    }
                    _ => {}
                }
                self.layout(window);
            }
            TASKBAR_EXPANDER if self.page == Page::Taskbar => {
                self.taskbar_advanced_expanded = !self.taskbar_advanced_expanded;
                self.layout(window);
            }
            TASKBAR_GROUP_BASE..=TASKBAR_GROUP_LAST if self.page == Page::Taskbar => {
                let group = id - TASKBAR_GROUP_BASE;
                self.taskbar_group = (self.taskbar_group != Some(group)).then_some(group);
                self.layout(window);
            }
            TASKBAR_ALIGN_LEFT | TASKBAR_ALIGN_CENTER if self.page == Page::Taskbar => {
                let desired = if id == TASKBAR_ALIGN_LEFT {
                    Value::Number(0)
                } else {
                    Value::Number(1)
                };
                self.taskbar.set_value(Setting::Alignment, desired);
                self.layout(window);
            }
            TASKBAR_DISCARD if self.page == Page::Taskbar && !self.taskbar.busy() => {
                self.taskbar.discard_drafts();
                self.fast.discard();
                self.layout(window);
            }
            taskbar_background::TOGGLE if self.page == Page::Taskbar => {
                self.taskbar_background.toggle(window);
                self.layout(window);
            }
            advanced::HOTKEY
            | advanced::MAXIMIZED
            | advanced::FULLSCREEN
            | advanced::TEMPORARY_RESTORE
                if self.page == Page::Taskbar =>
            {
                match id {
                    advanced::HOTKEY => self.advanced.toggle_hotkey(window),
                    advanced::MAXIMIZED | advanced::FULLSCREEN => {
                        let rule = if id == advanced::MAXIMIZED {
                            advanced::Rule::Maximized
                        } else {
                            advanced::Rule::Fullscreen
                        };
                        self.advanced.toggle_rule(window, &self.taskbar, rule);
                        self.reconcile_advanced(window);
                    }
                    _ if self.can_restore_temporary_auto_hide() => {
                        self.advanced.message.clear();
                        self.start_settings(window, Action::AdaptiveAutoHide(false));
                    }
                    _ => {}
                }
                self.layout(window);
            }
            RESTORE_FILTER_BASE..=RESTORE_FILTER_LAST if self.page == Page::Restore => {
                if let Some(&filter) = RestoreFilter::ALL.get(id - RESTORE_FILTER_BASE) {
                    self.restore_filter = filter;
                    self.layout(window);
                }
            }
            RESTORE_OPEN_FOLDER if self.page == Page::Restore => {
                if let Ok(dir) = journal::directory() {
                    let target = dir.to_string_lossy().into_owned();
                    open_shell_page(
                        window,
                        &target,
                        "Không mở được thư mục lưu mốc khôi phục trong File Explorer.",
                    );
                }
            }
            RESTORE_RECHECK if self.page == Page::Restore => {
                self.navigate(window, Page::Restore);
            }
            TOGGLE_DESKTOP_MODE if desktop_mode::Mode::supported(self.build) => {
                if self.desktop_mode.take().is_none() {
                    match desktop_mode::Mode::start() {
                        Ok(mode) => self.desktop_mode = Some(mode),
                        Err(error) => show_desktop_mode_error(window, &error.to_string()),
                    }
                }
                if matches!(self.page, Page::Widgets | Page::Home | Page::Search) {
                    self.layout(window);
                }
            }
            TOGGLE_CLOCK if self.clock_available() => {
                self.clock_error = None;
                if self.clock.is_some() {
                    self.clock = None;
                } else {
                    match clock::Clock::show(window, self.clock_config) {
                        Ok(clock) => self.clock = Some(clock),
                        Err(error) => {
                            self.clock_error =
                                Some(format!("Không thể mở đồng hồ desktop. {error}"));
                            self.navigate(window, Page::Widgets);
                            self.show(window);
                        }
                    }
                }
                self.layout(window);
            }
            CLOCK_CORNER_BASE..=CLOCK_CORNER_LAST
                if self.page == Page::Widgets && self.clock_available() =>
            {
                if let Some(&corner) = ClockCorner::ALL.get(id - CLOCK_CORNER_BASE) {
                    let mut cfg = self.clock_config;
                    cfg.corner = corner;
                    self.apply_clock_config(cfg);
                    self.layout(window);
                }
            }
            CLOCK_SIZE_BASE..=CLOCK_SIZE_LAST
                if self.page == Page::Widgets && self.clock_available() =>
            {
                if let Some(&scale) = ClockScale::ALL.get(id - CLOCK_SIZE_BASE) {
                    let mut cfg = self.clock_config;
                    cfg.font_scale = scale;
                    self.apply_clock_config(cfg);
                    self.layout(window);
                }
            }
            CLOCK_DATE_ON | CLOCK_DATE_OFF
                if self.page == Page::Widgets && self.clock_available() =>
            {
                let mut cfg = self.clock_config;
                cfg.show_date = id == CLOCK_DATE_ON;
                self.apply_clock_config(cfg);
                self.layout(window);
            }
            BACK => self.navigate(window, Page::Taskbar),
            SIDEBAR => {
                self.collapsed = !self.collapsed;
                if !self.layout(window) {
                    self.collapsed = !self.collapsed;
                }
            }
            TASKBAR_OPTION..=LAST_TASKBAR_OPTION if self.page == Page::Taskbar => {
                self.edit_taskbar_setting(window, id, TASKBAR_OPTIONS[id - TASKBAR_OPTION]);
            }
            TASKBAR_EXT_BASE..=LAST_TASKBAR_EXT_OPTION if self.page == Page::Taskbar => {
                self.edit_taskbar_setting(window, id, TASKBAR_EXT_OPTIONS[id - TASKBAR_EXT_BASE]);
            }
            AUTO_HIDE | TRANSPARENCY if self.page == Page::Taskbar => {
                let setting = if id == AUTO_HIDE {
                    Setting::AutoHide
                } else {
                    Setting::Transparency
                };
                self.taskbar.toggle(setting);
                self.layout(window);
            }
            FAST_REVEAL if self.page == Page::Taskbar => {
                self.fast.toggle();
                self.taskbar.feedback.clear();
                self.taskbar.details.clear();
                self.layout(window);
            }
            ALT_TAB if self.page == Page::Taskbar => {
                self.toggle_alt_tab(window);
                self.layout(window);
            }
            APPLY | RESTORE_SETTINGS
                if (id == APPLY && self.page == Page::Taskbar && self.can_apply())
                    || (id == RESTORE_SETTINGS
                        && self.page == Page::Restore
                        && self.can_restore()) =>
            {
                let restore = id == RESTORE_SETTINGS;
                let windows_changes = if restore {
                    self.taskbar.can_restore()
                } else {
                    self.taskbar.can_apply()
                };
                if windows_changes {
                    self.start_settings(
                        window,
                        if restore {
                            Action::Restore
                        } else {
                            Action::Apply
                        },
                    );
                } else {
                    self.taskbar.feedback.clear();
                    self.taskbar.details.clear();
                }
                if restore {
                    let restore_background = self.taskbar_background.can_restore();
                    self.taskbar_background.restore();
                    self.stop_fast();
                    self.switch_event = None;
                    if restore_background && !windows_changes {
                        self.taskbar.feedback = self.taskbar_background.note().into();
                    } else if !windows_changes && self.taskbar.details.is_empty() {
                        self.taskbar.feedback =
                            "Đã khôi phục cơ chế kích hoạt Taskbar của Windows.".into();
                    }
                } else if !windows_changes {
                    self.taskbar.refresh();
                    self.apply_fast(window);
                }
                self.layout(window);
            }
            DETAILS if matches!(self.page, Page::Taskbar | Page::Restore) => {
                let details = wide(&self.taskbar.details.join("\n"));
                // SAFETY: The owned UTF-16 buffer and static caption remain live
                // until the modal dialog returns on this GUI thread.
                unsafe {
                    MessageBoxW(
                        window,
                        details.as_ptr(),
                        w!("Chi tiết thao tác Taskbar"),
                        MB_OK | MB_ICONINFORMATION,
                    );
                }
            }
            OPACITY_DOWN | OPACITY_UP => {
                let next = if id == OPACITY_UP {
                    self.opacity.saturating_add(4)
                } else {
                    self.opacity.saturating_sub(4)
                };
                if self.change_opacity(window, next) {
                    self.save_appearance();
                    // SAFETY: Invalidate the settings page to display any save error.
                    unsafe { InvalidateRect(window, null(), 0) };
                }
            }
            LIGHT | DARK | FOLLOW_WINDOWS if self.page == Page::Appearance => {
                self.appearance_theme = match id {
                    LIGHT => appearance::Theme::Light,
                    DARK => appearance::Theme::Dark,
                    _ => appearance::Theme::Windows,
                };
                self.refresh_appearance(window);
                self.save_appearance();
                self.layout(window);
            }
            CLOSE_TO_TRAY_ON | CLOSE_TO_TRAY_OFF if self.page == Page::Appearance => {
                self.close_to_tray = id == CLOSE_TO_TRAY_ON;
                self.save_appearance();
                self.layout(window);
            }
            REFRESH_METRICS if self.page == Page::Appearance => {
                self.ram_mib = paint::process_memory_mib();
                // SAFETY: Redraw the settings page with fresh RAM measurements.
                unsafe { InvalidateRect(window, null(), 0) };
            }
            SETTINGS => open_shell_page(
                window,
                "ms-settings:taskbar",
                "Không thể mở trang Taskbar trong Windows Settings.",
            ),
            MINIMIZE | MAXIMIZE => {
                // SAFETY: Post the system command so WM_SIZE can reflow the
                // controls after this handler releases its mutable state.
                unsafe {
                    let action = if id == MINIMIZE {
                        SC_MINIMIZE
                    } else if IsZoomed(window) != 0 {
                        SC_RESTORE
                    } else {
                        SC_MAXIMIZE
                    };
                    PostMessageW(window, WM_SYSCOMMAND, action as usize, 0);
                }
            }
            CLOSE => {
                // SAFETY: Post the standard close message so the window can
                // honor close-to-tray or exit cleanly.
                unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
            }
            HIDE => self.hide(window),
            OPEN => self.show(window),
            EXIT => {
                // SAFETY: Posting defers destruction until after this callback.
                unsafe { PostMessageW(window, EXIT_DESKTOP, 0, 0) };
            }
            _ => {}
        }
    }

    fn tray_menu(&mut self, window: HWND, anchor_to_icon: bool) {
        // SAFETY: The menu is owned by this thread and destroyed after tracking.
        // The returned command is handled once the menu has released capture.
        let selected = unsafe {
            let menu = CreatePopupMenu();
            if menu.is_null() {
                return;
            }
            AppendMenuW(menu, MF_STRING, OPEN, w!("Mở CustomizeWindows"));
            let mut clock_flags = MF_STRING;
            if !self.clock_available() {
                clock_flags |= MF_GRAYED;
            }
            if self.clock.is_some() {
                clock_flags |= MF_CHECKED;
            }
            AppendMenuW(menu, clock_flags, TOGGLE_CLOCK, w!("Đồng hồ desktop"));
            let mut mode_flags = MF_STRING;
            if !desktop_mode::Mode::supported(self.build) {
                mode_flags |= MF_GRAYED;
            }
            if self.desktop_mode.is_some() {
                mode_flags |= MF_CHECKED;
            }
            AppendMenuW(menu, mode_flags, TOGGLE_DESKTOP_MODE, w!("Chế độ Desktop"));
            AppendMenuW(menu, MF_SEPARATOR, 0, null());
            AppendMenuW(menu, MF_STRING, EXIT, w!("Thoát"));
            let mut point = POINT::default();
            GetCursorPos(&mut point);
            let icon = NOTIFYICONIDENTIFIER {
                cbSize: size_of::<NOTIFYICONIDENTIFIER>() as u32,
                hWnd: window,
                uID: TRAY_ICON_ID,
                ..NOTIFYICONIDENTIFIER::default()
            };
            let mut bounds = RECT::default();
            if anchor_to_icon && Shell_NotifyIconGetRect(&icon, &mut bounds) >= 0 {
                point = POINT {
                    x: bounds.left,
                    y: bounds.top,
                };
            }
            SetForegroundWindow(window);
            let selected = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON,
                point.x,
                point.y,
                0,
                window,
                null(),
            );
            DestroyMenu(menu);
            if selected == 0 {
                let data = NOTIFYICONDATAW {
                    cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: window,
                    uID: TRAY_ICON_ID,
                    ..NOTIFYICONDATAW::default()
                };
                Shell_NotifyIconW(NIM_SETFOCUS, &data);
            }
            PostMessageW(window, WM_NULL, 0, 0);
            selected
        };
        self.command(window, selected as usize);
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == WM_NCCALCSIZE {
        return 0;
    }
    if msg == WM_ERASEBKGND {
        return 1;
    }
    if msg == WM_NCHITTEST {
        let viewport = Viewport::for_window(window);
        let rail_px = DESKTOP.with(|slot| {
            slot.try_borrow()
                .ok()
                .and_then(|s| s.as_ref().map(|d| d.sidebar_pixels(&viewport)))
                .unwrap_or(0)
        });
        return frame::hit_test(window, lparam, rail_px, maximize_box(viewport.width)) as LRESULT;
    }
    // The maximize button hands its mouse to the frame (HTTRANSPARENT) so Snap
    // Layouts can open, which leaves the frame to run its hover and its click.
    // These are swallowed: DefWindowProcW would paint a legacy caption button
    // over a window that has no non-client area left.
    if msg == WM_NCMOUSEMOVE || msg == WM_NCMOUSELEAVE {
        let over_button = msg == WM_NCMOUSEMOVE && wparam as i32 == HTMAXBUTTON as i32;
        // SAFETY: GetDlgItem looks up the child this window owns, or null.
        let target = if over_button {
            unsafe { GetDlgItem(window, MAXIMIZE as i32) }
        } else {
            null_mut()
        };
        if HOVER_BUTTON.get() != target {
            let previous = HOVER_BUTTON.replace(target);
            // SAFETY: Both handles are child buttons of this window on the GUI
            // thread, and each is checked before use.
            unsafe {
                if !previous.is_null() && IsWindow(previous) != 0 {
                    InvalidateRect(previous, null(), 0);
                }
                if !target.is_null() {
                    let mut tracking = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE | TME_NONCLIENT,
                        hwndTrack: window,
                        dwHoverTime: 0,
                    };
                    TrackMouseEvent(&mut tracking);
                    InvalidateRect(target, null(), 0);
                }
            }
        }
        if over_button {
            return 0;
        }
    }
    if (msg == WM_NCLBUTTONDOWN || msg == WM_NCLBUTTONUP) && wparam as i32 == HTMAXBUTTON as i32 {
        if msg == WM_NCLBUTTONUP {
            // SAFETY: Post the system command so WM_SIZE reflows the controls
            // after this handler returns, as the MAXIMIZE command path does.
            unsafe {
                let action = if IsZoomed(window) != 0 {
                    SC_RESTORE
                } else {
                    SC_MAXIMIZE
                };
                PostMessageW(window, WM_SYSCOMMAND, action as usize, 0);
            }
        }
        return 0;
    }
    if msg == WM_SETCURSOR && (lparam as u16) as i32 == HTMAXBUTTON as i32 {
        // The frame now owns this button's mouse, so it owns the hand cursor the
        // other two caption buttons set from their subclass.
        // SAFETY: IDC_HAND is a shared system cursor.
        unsafe { SetCursor(LoadCursorW(null_mut(), IDC_HAND)) };
        return 1;
    }
    if msg == WM_GETMINMAXINFO {
        // SAFETY: Win32 supplies a writable MINMAXINFO valid for this message.
        frame::track_sizes(window, unsafe { &mut *(lparam as *mut MINMAXINFO) });
        return 0;
    }
    if msg == EXIT_DESKTOP {
        let deferred = DESKTOP.with(|slot| {
            let Ok(mut slot) = slot.try_borrow_mut() else {
                // SAFETY: Retry after the current GUI callback returns.
                unsafe { PostMessageW(window, EXIT_DESKTOP, 0, 0) };
                return true;
            };
            slot.as_mut().is_some_and(|desktop| {
                desktop.live.stop(window, "Đã tắt hình nền động khi thoát.");
                desktop.advanced.stop();
                desktop.reconcile_advanced(window);
                if desktop.busy() {
                    desktop.exit_after_operation = true;
                    true
                } else {
                    false
                }
            })
        });
        if deferred {
            return 0;
        }
        // SAFETY: This private message is posted to the owning UI thread.
        unsafe { DestroyWindow(window) };
        return 0;
    }
    let mut owns_state = false;
    let mut wallpaper_conflict = None;
    let mut theme_conflict = None;
    let mut start_conflict = None;
    let mut explorer_conflict = None;
    let mut cursors_conflict = None;
    let mut theme_pack_conflict = None;
    let mut pack_apply_prompt = None;
    let taskbar_created = msg != 0 && msg == TASKBAR_CREATED.get();
    let response = DESKTOP.with(|slot| {
        // Shell, paint and control APIs can dispatch messages synchronously.
        let Ok(mut slot) = slot.try_borrow_mut() else {
            if msg == CLOCK_TIMER_FAILED {
                DEFERRED_CLOCK_FAILURE.set(wparam);
                return Some(0);
            }
            if taskbar_created {
                DEFERRED_TASKBAR_CREATED.set(true);
                return Some(0);
            }
            if msg == WALLPAPER_FINISHED {
                WALLPAPER_COMPLETION_DEFERRED.set(true);
                return Some(0);
            }
            if msg == ICONS_FINISHED {
                ICONS_COMPLETION_DEFERRED.set(true);
                return Some(0);
            }
            if msg == THEME_FINISHED {
                THEME_COMPLETION_DEFERRED.set(true);
                return Some(0);
            }
            if msg == START_FINISHED {
                START_COMPLETION_DEFERRED.set(true);
                return Some(0);
            }
            if msg == EXPLORER_FINISHED {
                EXPLORER_COMPLETION_DEFERRED.set(true);
                return Some(0);
            }
            if msg == CURSORS_FINISHED {
                CURSORS_COMPLETION_DEFERRED.set(true);
                return Some(0);
            }
            if msg == THEME_PACK_FINISHED {
                THEME_PACK_COMPLETION_DEFERRED.set(true);
                return Some(0);
            }
            if msg == PROFILES_FINISHED {
                PROFILES_COMPLETION_DEFERRED.set(true);
                return Some(0);
            }
            if msg == LIVE_EVENT {
                LIVE_EVENT_DEFERRED.set(true);
                return Some(0);
            }
            if msg == LIVE_RECHECK {
                LIVE_RECHECK_DEFERRED.set(true);
                return Some(0);
            }
            if msg == ADVANCED_RECHECK || msg == SETTINGS_FINISHED {
                if msg == ADVANCED_RECHECK {
                    DEFERRED_ADVANCED.set(true);
                } else {
                    DEFERRED_SETTINGS.set(true);
                }
                return Some(0);
            }
            if msg == REVEAL || (msg == WM_COMMAND && wparam >> 16 == BN_CLICKED as usize) {
                // SAFETY: Repost scalar parameters. A deferred button command
                // is checked against its current child HWND before dispatch.
                unsafe { PostMessageW(window, msg, wparam, lparam) };
                return Some(0);
            }
            return None;
        };
        owns_state = true;
        let desktop = slot.as_mut()?;
        match msg {
            CLOCK_TIMER_FAILED => {
                if desktop
                    .clock
                    .as_ref()
                    .is_some_and(|clock| clock.handle() as usize == wparam)
                {
                    desktop.clock = None;
                    desktop.clock_error =
                        Some("Windows không đặt lại được hẹn giờ. Hãy bật lại đồng hồ.".into());
                    if matches!(desktop.page, Page::Widgets | Page::Home) {
                        desktop.layout(window);
                    }
                }
                Some(0)
            }
            WM_CREATE => {
                desktop.tray_icon(window, true);
                desktop.taskbar.refresh();
                desktop.theme_pack.refresh(window);
                desktop.wallpaper.refresh(window);
                desktop.window_manager.attach(window);
                Some(if desktop.layout(window) { 0 } else { -1 })
            }
            WM_CTLCOLOREDIT
                if lparam as HWND == desktop.search_edit
                    || lparam as HWND == desktop.wm_exc_edit
                    || lparam as HWND == desktop.profile_edit =>
            {
                let hdc = wparam as HDC;
                let pal = Palette::for_mode(desktop.dark);
                // SAFETY: `hdc` is provided by Win32 for WM_CTLCOLOREDIT and `search_brush`
                // is owned by `desktop` for the window's lifetime.
                unsafe {
                    SetTextColor(hdc, paint::color(pal.ink));
                    SetBkColor(hdc, paint::color(pal.high));
                }
                Some(desktop.search_brush as LRESULT)
            }
            WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP => {
                let viewport = Viewport::for_window(window);
                let x = (f64::from(lparam as i16) / viewport.scale).round() as i32;
                let y = (f64::from((lparam >> 16) as i16) / viewport.scale).round() as i32;
                let slider = desktop.slider_x(&viewport);
                if desktop.page == Page::Appearance
                    && msg == WM_LBUTTONDOWN
                    && (slider - 4..=slider + SLIDER_WIDTH + 4).contains(&x)
                    && (SLIDER_Y - 14..=SLIDER_Y + 14).contains(&y)
                {
                    desktop.dragging_opacity = true;
                    // SAFETY: Capture belongs to this GUI thread and is released
                    // on button-up or cleared when another window takes it.
                    unsafe { SetCapture(window) };
                }
                if desktop.dragging_opacity {
                    let value = ((x - slider).clamp(0, SLIDER_WIDTH) * 100 / SLIDER_WIDTH) as u8;
                    desktop.change_opacity(window, value);
                    if msg == WM_LBUTTONUP {
                        desktop.dragging_opacity = false;
                        let had_error = desktop.appearance_error.is_some();
                        desktop.save_appearance();
                        // SAFETY: This thread owns the mouse capture.
                        unsafe {
                            ReleaseCapture();
                            if had_error || desktop.appearance_error.is_some() {
                                InvalidateRect(window, null(), 0);
                            }
                        }
                    }
                    Some(0)
                } else {
                    None
                }
            }
            WM_CAPTURECHANGED => {
                if desktop.dragging_opacity {
                    desktop.dragging_opacity = false;
                    desktop.save_appearance();
                }
                Some(0)
            }
            WM_SIZE => {
                if wparam == SIZE_MINIMIZED as usize {
                    if desktop.build.is_some_and(WindowsBuild::is_lab_target) {
                        // SAFETY: Let Windows finish minimizing and activating
                        // the next window before querying the shell.
                        unsafe { PostMessageW(window, REVEAL_AFTER_MINIMIZE, 0, 0) };
                    }
                } else {
                    desktop.clear_minimize_attention(window);
                    desktop.layout(window);
                }
                Some(0)
            }
            REVEAL_AFTER_MINIMIZE => {
                // SAFETY: The HWND is this callback's owned top-level window.
                if unsafe { IsIconic(window) } != 0 {
                    desktop.minimize_attention(window);
                }
                Some(0)
            }
            WM_DPICHANGED => {
                // SAFETY: Win32 supplies a suggested RECT valid during this message.
                unsafe {
                    let rect = &*(lparam as *const RECT);
                    SetWindowPos(
                        window,
                        null_mut(),
                        rect.left,
                        rect.top,
                        rect.right - rect.left,
                        rect.bottom - rect.top,
                        SWP_NOZORDER | SWP_NOACTIVATE,
                    );
                }
                desktop.layout(window);
                Some(0)
            }
            WM_ACTIVATE if wparam & 0xffff != WA_INACTIVE as usize => {
                // SAFETY: Refresh after Windows finishes activating the owner.
                unsafe { PostMessageW(window, REFRESH_SETTINGS, 0, 0) };
                Some(0)
            }
            WM_SETTINGCHANGE => {
                desktop.refresh_appearance(window);
                // SAFETY: Defer shell reads until the system broadcast returns.
                unsafe { PostMessageW(window, REFRESH_SETTINGS, 0, 0) };
                Some(0)
            }
            WM_SYSCOLORCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED => {
                desktop.refresh_appearance(window);
                if matches!(desktop.page, Page::Theme | Page::WindowManager) {
                    // SAFETY: Defer theme reads until after the system broadcast.
                    unsafe { PostMessageW(window, REFRESH_SETTINGS, 0, 0) };
                }
                None
            }
            REFRESH_SETTINGS => {
                // SAFETY: Visibility is queried for the current window.
                let visible = unsafe { IsWindowVisible(window) } != 0;
                if desktop.page == Page::Explorer && visible && desktop.explorer.refresh(window) {
                    desktop.layout(window);
                }
                if desktop.page == Page::Start && visible && desktop.start.refresh(window) {
                    desktop.layout(window);
                }
                if matches!(desktop.page, Page::Theme | Page::WindowManager)
                    && visible
                    && desktop.theme.refresh(window)
                {
                    desktop.layout(window);
                }
                if desktop.page == Page::Cursors && visible && desktop.cursors.refresh(window) {
                    desktop.layout(window);
                }
                if !desktop.taskbar.busy()
                    && (desktop.fast.running()
                        || desktop.switch_event.is_some()
                        || desktop.advanced.watching()
                        || visible)
                {
                    desktop.taskbar.refresh();
                    desktop.sync_taskbar_behaviors();
                    desktop.reconcile_advanced(window);
                    desktop.layout(window);
                }
                Some(0)
            }
            SETTINGS_FINISHED => {
                if let Some(action) = desktop.taskbar.finish() {
                    desktop.advanced.finish(action, &desktop.taskbar);
                    if matches!(action, Action::Apply) {
                        desktop.apply_fast(window);
                    } else {
                        desktop.sync_taskbar_behaviors();
                    }
                    desktop.reconcile_advanced(window);
                    desktop.layout(window);
                }
                if desktop.exit_after_operation && !desktop.busy() {
                    // SAFETY: Defer destruction until the state borrow ends.
                    unsafe { PostMessageW(window, EXIT_DESKTOP, 0, 0) };
                }
                Some(0)
            }
            WALLPAPER_FINISHED => {
                let conflict = desktop.wallpaper.finish();
                if let Some(mode) = &desktop.desktop_mode {
                    mode.refresh_palette();
                }
                if matches!(
                    desktop.page,
                    Page::Wallpaper | Page::LiveWallpaper | Page::Home | Page::Widgets | Page::Restore
                ) {
                    desktop.layout(window);
                }
                if desktop.exit_after_operation && !desktop.busy() {
                    // SAFETY: Defer destruction until the state borrow ends.
                    unsafe { PostMessageW(window, EXIT_DESKTOP, 0, 0) };
                } else if !desktop.exit_after_operation {
                    wallpaper_conflict = conflict;
                }
                Some(0)
            }
            ICONS_FINISHED => {
                desktop.icons.finish();
                if desktop.page == Page::Icons {
                    desktop.layout(window);
                }
                if desktop.exit_after_operation && !desktop.busy() {
                    // SAFETY: This message defers destruction until after the state borrow.
                    unsafe { PostMessageW(window, EXIT_DESKTOP, 0, 0) };
                }
                Some(0)
            }
            THEME_FINISHED => {
                let conflict = desktop.theme.finish();
                desktop.refresh_appearance(window);
                if matches!(desktop.page, Page::Theme | Page::Restore | Page::WindowManager) {
                    desktop.layout(window);
                }
                if desktop.exit_after_operation && !desktop.busy() {
                    // SAFETY: Defer destruction until the GUI state borrow ends.
                    unsafe { PostMessageW(window, EXIT_DESKTOP, 0, 0) };
                } else if !desktop.exit_after_operation {
                    theme_conflict = conflict;
                }
                Some(0)
            }
            START_FINISHED => {
                let conflict = desktop.start.finish();
                if matches!(desktop.page, Page::Start | Page::Restore) {
                    desktop.layout(window);
                }
                if desktop.exit_after_operation && !desktop.busy() {
                    // SAFETY: Defer destruction until the GUI state borrow ends.
                    unsafe { PostMessageW(window, EXIT_DESKTOP, 0, 0) };
                } else if !desktop.exit_after_operation {
                    start_conflict = conflict;
                }
                Some(0)
            }
            EXPLORER_FINISHED => {
                let conflict = desktop.explorer.finish();
                if matches!(desktop.page, Page::Explorer | Page::Restore) {
                    desktop.layout(window);
                }
                if desktop.exit_after_operation && !desktop.busy() {
                    // SAFETY: Defer destruction until the GUI state borrow ends.
                    unsafe { PostMessageW(window, EXIT_DESKTOP, 0, 0) };
                } else if !desktop.exit_after_operation {
                    explorer_conflict = conflict;
                }
                Some(0)
            }
            CURSORS_FINISHED => {
                let conflict = desktop.cursors.finish();
                if matches!(desktop.page, Page::Cursors | Page::Restore) {
                    desktop.layout(window);
                }
                if desktop.exit_after_operation && !desktop.busy() {
                    // SAFETY: Defer destruction until the GUI state borrow ends.
                    unsafe { PostMessageW(window, EXIT_DESKTOP, 0, 0) };
                } else if !desktop.exit_after_operation {
                    cursors_conflict = conflict;
                }
                Some(0)
            }
            THEME_PACK_FINISHED => {
                let conflict = desktop.theme_pack.finish();
                desktop.refresh_appearance(window);
                if let Some(mode) = &desktop.desktop_mode {
                    mode.refresh_palette();
                }
                if matches!(
                    desktop.page,
                    Page::Theme | Page::Wallpaper | Page::Cursors | Page::LiveWallpaper | Page::Restore
                        | Page::WindowManager
                ) {
                    if matches!(desktop.page, Page::Theme | Page::WindowManager) {
                        desktop.theme.refresh(window);
                    }
                    desktop.layout(window);
                }
                if desktop.exit_after_operation && !desktop.busy() {
                    // SAFETY: Defer destruction until the GUI state borrow ends.
                    unsafe { PostMessageW(window, EXIT_DESKTOP, 0, 0) };
                } else if !desktop.exit_after_operation {
                    theme_pack_conflict = conflict;
                }
                Some(0)
            }
            PROFILES_FINISHED => {
                if let Some((applied_session, clear_input)) = desktop.profiles.finish() {
                    if clear_input && !desktop.profile_edit.is_null() {
                        // SAFETY: Owned child EDIT control on this GUI thread.
                        unsafe { SetWindowTextW(desktop.profile_edit, w!("")) };
                    }
                    if let Some((wm_cfg, clk_cfg)) = applied_session {
                        desktop.window_manager.apply_external_config(wm_cfg);
                        desktop.apply_clock_config(clk_cfg);
                        desktop.taskbar.refresh();
                        desktop.refresh_appearance(window);
                    }
                    desktop.layout(window);
                }
                if desktop.exit_after_operation && !desktop.busy() {
                    // SAFETY: Defer destruction until the GUI state borrow ends.
                    unsafe { PostMessageW(window, EXIT_DESKTOP, 0, 0) };
                }
                Some(0)
            }
            LIVE_EVENT => {
                desktop.live.event(window);
                if matches!(desktop.page, Page::Wallpaper | Page::LiveWallpaper | Page::Home) {
                    desktop.layout(window);
                }
                if desktop.exit_after_operation && !desktop.busy() {
                    // SAFETY: Finish teardown after the owning GUI borrow ends.
                    unsafe { PostMessageW(window, EXIT_DESKTOP, 0, 0) };
                }
                Some(0)
            }
            LIVE_RECHECK | WM_WTSSESSION_CHANGE | WM_POWERBROADCAST => {
                desktop.live.recheck(window);
                if desktop.page == Page::LiveWallpaper {
                    desktop.layout(window);
                }
                if msg == WM_POWERBROADCAST {
                    None
                } else {
                    Some(0)
                }
            }
            WM_TIMER if wparam == LIVE_TIMER => {
                desktop.live.timeout(window);
                if matches!(desktop.page, Page::Wallpaper | Page::LiveWallpaper) {
                    desktop.layout(window);
                }
                if desktop.exit_after_operation && !desktop.busy() {
                    // SAFETY: The owning window will decide whether it can exit after this callback.
                    unsafe { PostMessageW(window, EXIT_DESKTOP, 0, 0) };
                }
                Some(0)
            }
            taskbar_background::UPDATE => {
                desktop.taskbar_background.update(wparam);
                if desktop.page == Page::Taskbar {
                    desktop.layout(window);
                } else if desktop.page == Page::Restore {
                    desktop.taskbar.feedback = desktop.taskbar_background.note().into();
                    desktop.layout(window);
                }
                Some(0)
            }
            WM_ENDSESSION if wparam != 0 => {
                desktop.taskbar_background.stop();
                desktop.live.stop(window, "Windows đang kết thúc phiên.");
                desktop.advanced.stop();
                desktop.reconcile_advanced(window);
                None
            }
            WM_HOTKEY if wparam == advanced_events::HOTKEY_ID && !desktop.exit_after_operation => {
                if let Some(action) = desktop.advanced.hotkey_action(window, &desktop.taskbar) {
                    desktop.start_settings(window, action);
                }
                if desktop.page == Page::Taskbar {
                    desktop.layout(window);
                }
                Some(0)
            }
            WM_HOTKEY if !desktop.exit_after_operation => {
                if desktop.window_manager.handle_hotkey(wparam as i32)
                    && matches!(desktop.page, Page::WindowManager | Page::Home)
                {
                    desktop.layout(window);
                }
                Some(0)
            }
            ADVANCED_RECHECK => {
                if desktop.advanced.watching() && !advanced_events::debounce(window) {
                    desktop.reconcile_advanced(window);
                }
                Some(0)
            }
            WM_TIMER if wparam == advanced_events::RECHECK_TIMER => {
                // SAFETY: Stop only the timer reserved for foreground changes.
                unsafe { KillTimer(window, advanced_events::RECHECK_TIMER) };
                desktop.reconcile_advanced(window);
                if desktop.page == Page::Taskbar {
                    desktop.layout(window);
                }
                Some(0)
            }
            WM_INPUT => {
                match desktop.fast.mouse() {
                    Ok(Attempt::AutoHideUnavailable) => {
                        desktop.stop_fast();
                        // SAFETY: Defer refreshing owned controls until this Raw Input message returns.
                        unsafe { PostMessageW(window, REFRESH_SETTINGS, 0, 0) };
                    }
                    Err(error) => {
                        desktop.stop_fast();
                        desktop
                            .taskbar
                            .details
                            .push(format!("Hiện nhanh đã tắt: {error}"));
                        unsafe { PostMessageW(window, REFRESH_SETTINGS, 0, 0) };
                    }
                    _ => {}
                }
                None
            }
            SWITCH_COMPLETE => {
                if desktop
                    .switch_event
                    .as_ref()
                    .is_some_and(|event| event.accepts(wparam))
                {
                    let target = lparam as HWND;
                    // SAFETY: This read checks that the queued target still
                    // owns the foreground without activating either window.
                    if unsafe { GetForegroundWindow() } == target {
                        match reveal::after_switch(target) {
                            Ok(Attempt::AutoHideUnavailable) => {
                                desktop.switch_event = None;
                                desktop.taskbar.refresh();
                                desktop.layout(window);
                            }
                            Err(error) => {
                                desktop.switch_event = None;
                                desktop
                                    .taskbar
                                    .details
                                    .push(format!("Đã tắt hiện Taskbar sau Alt+Tab: {error}"));
                                desktop.layout(window);
                            }
                            _ => {}
                        }
                    }
                }
                Some(0)
            }
            WM_DISPLAYCHANGE => {
                desktop.fast.reset_contact();
                if desktop.page == Page::Wallpaper {
                    desktop.wallpaper.refresh(window);
                    desktop.layout(window);
                }
                desktop.live.recheck(window);
                if desktop.page == Page::LiveWallpaper {
                    desktop.layout(window);
                }
                desktop.reconcile_advanced(window);
                None
            }
            WM_PAINT => {
                let mut paint_ps = PAINTSTRUCT::default();
                // SAFETY: Begin/EndPaint are paired on this thread. Offscreen compatible DC
                // and bitmap are allocated, blitted, restored and freed strictly inside WM_PAINT.
                unsafe {
                    let dc = BeginPaint(window, &mut paint_ps);
                    let viewport = Viewport::for_window(window);
                    let slider = paint::opacity_bounds(desktop, &viewport);
                    let dirty = &paint_ps.rcPaint;
                    if desktop.page == Page::Appearance
                        && dirty.left >= slider.left
                        && dirty.top >= slider.top
                        && dirty.right <= slider.right
                        && dirty.bottom <= slider.bottom
                    {
                        paint::draw_opacity(desktop, dc, &viewport);
                    } else {
                        let mut client = RECT::default();
                        GetClientRect(window, &mut client);
                        let w = (client.right - client.left).max(1);
                        let h = (client.bottom - client.top).max(1);
                        let mem_dc = CreateCompatibleDC(dc);
                        let bmp = if mem_dc.is_null() {
                            null_mut()
                        } else {
                            CreateCompatibleBitmap(dc, w, h)
                        };
                        if !mem_dc.is_null() && !bmp.is_null() {
                            let old = SelectObject(mem_dc, bmp);
                            paint::draw(desktop, window, mem_dc, viewport);
                            BitBlt(dc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
                            SelectObject(mem_dc, old);
                            DeleteObject(bmp);
                            DeleteDC(mem_dc);
                        } else {
                            if !mem_dc.is_null() {
                                DeleteDC(mem_dc);
                            }
                            paint::draw(desktop, window, dc, viewport);
                        }
                    }
                    EndPaint(window, &paint_ps);
                }
                Some(0)
            }
            WM_PRINTCLIENT => {
                if wparam != 0 {
                    paint::draw(desktop, window, wparam as HDC, Viewport::for_window(window));
                }
                Some(0)
            }
            WM_DRAWITEM => {
                // SAFETY: DRAWITEMSTRUCT and its DC live for the duration of the
                // synchronous notification from an owned BUTTON.
                let item = unsafe { &*(lparam as *const DRAWITEMSTRUCT) };
                let button = desktop
                    .buttons
                    .iter()
                    .find(|button| button.id == item.CtlID as usize)?;
                let hovered = HOVER_BUTTON.get() == item.hwndItem;
                let canvas =
                    Canvas::new(item.hDC, Viewport::for_window(window).scale, desktop.dark);
                canvas.button(
                    desktop,
                    button,
                    item.itemState & ODS_FOCUS != 0 && item.itemState & ODS_NOFOCUSRECT == 0,
                    item.itemState & ODS_SELECTED != 0,
                    hovered,
                );
                Some(1)
            }
            WM_COMMAND if (wparam & 0xffff) == SEARCH_EDIT_ID && (wparam >> 16) == EN_CHANGE as usize => {
                desktop.read_search_edit();
                desktop.layout(window);
                Some(0)
            }
            WM_COMMAND if wparam >> 16 == BN_CLICKED as usize => {
                let id = wparam & 0xffff;
                if desktop.buttons.iter().any(|button| {
                    button.id == id
                        && button.window == lparam as HWND
                        && button.enabled
                        && button.visible
                }) {
                    desktop.command(window, id);
                    pack_apply_prompt = desktop.pending_pack_apply.take();
                }
                Some(0)
            }
            REVEAL => {
                desktop.show(window);
                Some(0)
            }
            TRAY => {
                let event = (lparam as u32) & 0xffff;
                let version_4 = (lparam as u32) >> 16 == TRAY_ICON_ID;
                match (version_4, event) {
                    (true, NIN_SELECT | NIN_KEYSELECT)
                    | (false, WM_LBUTTONUP | WM_LBUTTONDBLCLK) => desktop.show(window),
                    (true, WM_CONTEXTMENU) => desktop.tray_menu(window, true),
                    (false, WM_RBUTTONUP | WM_CONTEXTMENU) => desktop.tray_menu(window, false),
                    _ => {}
                }
                Some(0)
            }
            WM_CLOSE => {
                if desktop.tray && desktop.close_to_tray {
                    desktop.hide(window);
                    Some(0)
                } else if desktop.busy() || desktop.advanced.watching() {
                    desktop.exit_after_operation = true;
                    // SAFETY: Request normal shutdown and recovery outside the state borrow.
                    unsafe { PostMessageW(window, EXIT_DESKTOP, 0, 0) };
                    Some(0)
                } else {
                    None
                }
            }
            WM_DESTROY => {
                desktop.clear_minimize_attention(window);
                desktop.taskbar_background.stop();
                desktop.stop_fast();
                desktop.switch_event = None;
                desktop.live.teardown();
                desktop.advanced.stop();
                desktop.clock = None;
                desktop.desktop_mode = None;
                desktop.tray_icon(window, false);
                // SAFETY: Release owned GDI brush/font for search EDIT control before exit.
                unsafe {
                    if !desktop.search_brush.is_null() {
                        DeleteObject(desktop.search_brush);
                        desktop.search_brush = null_mut();
                    }
                    if !desktop.search_font.is_null() {
                        DeleteObject(desktop.search_font);
                        desktop.search_font = null_mut();
                    }
                    PostQuitMessage(0);
                }
                Some(0)
            }
            _ if taskbar_created => {
                desktop.fast.reset_contact();
                desktop.live.shell_restart(window);
                desktop.tray_icon(window, true);
                if desktop.desktop_mode.as_ref().is_some_and(|mode| !mode.shell_restart()) {
                    desktop.desktop_mode = None;
                    show_desktop_mode_error(window, "Windows chưa cấp lại vị trí cho thanh desktop. Bạn có thể bật lại từ khay.");
                }
                desktop.taskbar.refresh();
                if !desktop.taskbar.busy() {
                    desktop.sync_taskbar_behaviors();
                    desktop.reconcile_advanced(window);
                }
                // SAFETY: The notification belongs to the current desktop.
                if !desktop.tray && unsafe { IsWindowVisible(window) } == 0 {
                    desktop.show(window);
                } else {
                    desktop.layout(window);
                }
                Some(0)
            }
            _ => None,
        }
    });
    if owns_state && WALLPAPER_COMPLETION_DEFERRED.replace(false) {
        // SAFETY: The outer dispatcher released the state borrow and still owns the window.
        unsafe { PostMessageW(window, WALLPAPER_FINISHED, 0, 0) };
    }
    if owns_state && ICONS_COMPLETION_DEFERRED.replace(false) {
        // SAFETY: The outer dispatcher released the borrow and owns this window.
        unsafe { PostMessageW(window, ICONS_FINISHED, 0, 0) };
    }
    if owns_state && THEME_COMPLETION_DEFERRED.replace(false) {
        // SAFETY: The outer dispatcher released the borrow and owns this window.
        unsafe { PostMessageW(window, THEME_FINISHED, 0, 0) };
    }
    if owns_state && START_COMPLETION_DEFERRED.replace(false) {
        // SAFETY: The outer dispatcher released the borrow and owns this window.
        unsafe { PostMessageW(window, START_FINISHED, 0, 0) };
    }
    if owns_state && EXPLORER_COMPLETION_DEFERRED.replace(false) {
        // SAFETY: The outer dispatcher released the borrow and owns this window.
        unsafe { PostMessageW(window, EXPLORER_FINISHED, 0, 0) };
    }
    if owns_state && CURSORS_COMPLETION_DEFERRED.replace(false) {
        // SAFETY: The outer dispatcher released the borrow and owns this window.
        unsafe { PostMessageW(window, CURSORS_FINISHED, 0, 0) };
    }
    if owns_state && THEME_PACK_COMPLETION_DEFERRED.replace(false) {
        // SAFETY: The outer dispatcher released the borrow and owns this window.
        unsafe { PostMessageW(window, THEME_PACK_FINISHED, 0, 0) };
    }
    if owns_state && PROFILES_COMPLETION_DEFERRED.replace(false) {
        // SAFETY: The outer dispatcher released the borrow and owns this window.
        unsafe { PostMessageW(window, PROFILES_FINISHED, 0, 0) };
    }
    if owns_state {
        // SAFETY: The outer callback released the GUI state after modal reentry.
        unsafe {
            if LIVE_EVENT_DEFERRED.replace(false) {
                PostMessageW(window, LIVE_EVENT, 0, 0);
            }
            if LIVE_RECHECK_DEFERRED.replace(false) {
                PostMessageW(window, LIVE_RECHECK, 0, 0);
            }
        }
    }
    if owns_state {
        // SAFETY: Modal callbacks have returned and the outer state borrow ended.
        unsafe {
            if DEFERRED_ADVANCED.replace(false) {
                PostMessageW(window, ADVANCED_RECHECK, 0, 0);
            }
            if DEFERRED_SETTINGS.replace(false) {
                PostMessageW(window, SETTINGS_FINISHED, 0, 0);
            }
            let failed_clock = DEFERRED_CLOCK_FAILURE.replace(0);
            if failed_clock != 0 {
                PostMessageW(window, CLOCK_TIMER_FAILED, failed_clock, 0);
            }
            if DEFERRED_TASKBAR_CREATED.replace(false) {
                PostMessageW(window, TASKBAR_CREATED.get(), 0, 0);
            }
        }
    }
    if let Some(conflict) = wallpaper_conflict.filter(|_| wallpaper::confirm_restore(window)) {
        DESKTOP.with(|slot| {
            let Ok(mut slot) = slot.try_borrow_mut() else {
                return;
            };
            let Some(desktop) = slot.as_mut() else {
                return;
            };
            if !desktop.exit_after_operation {
                desktop.wallpaper.restore(window, Some(conflict));
                if matches!(desktop.page, Page::Wallpaper | Page::LiveWallpaper) {
                    desktop.layout(window);
                }
            }
        });
    }
    if let Some(conflict) =
        theme_conflict.filter(|&conflict| theme::confirm_conflict(window, conflict))
    {
        DESKTOP.with(|slot| {
            let Ok(mut slot) = slot.try_borrow_mut() else {
                return;
            };
            let Some(desktop) = slot.as_mut() else {
                return;
            };
            if !desktop.exit_after_operation
                && desktop.theme.continue_conflict(window, conflict)
                && matches!(desktop.page, Page::Theme | Page::WindowManager)
            {
                desktop.layout(window);
            }
        });
    }
    if let Some(conflict) =
        explorer_conflict.filter(|conflict| explorer::confirm_conflict(window, conflict))
    {
        DESKTOP.with(|slot| {
            let Ok(mut slot) = slot.try_borrow_mut() else {
                return;
            };
            let Some(desktop) = slot.as_mut() else {
                return;
            };
            if !desktop.exit_after_operation
                && desktop.explorer.continue_conflict(window, conflict)
                && desktop.page == Page::Explorer
            {
                desktop.layout(window);
            }
        });
    }
    if let Some(conflict) =
        start_conflict.filter(|conflict| start::confirm_conflict(window, conflict))
    {
        DESKTOP.with(|slot| {
            let Ok(mut slot) = slot.try_borrow_mut() else {
                return;
            };
            let Some(desktop) = slot.as_mut() else {
                return;
            };
            if !desktop.exit_after_operation
                && desktop.start.continue_conflict(window, conflict)
                && desktop.page == Page::Start
            {
                desktop.layout(window);
            }
        });
    }
    if let Some(conflict) =
        cursors_conflict.filter(|conflict| cursors::confirm_conflict(window, conflict))
    {
        DESKTOP.with(|slot| {
            let Ok(mut slot) = slot.try_borrow_mut() else {
                return;
            };
            let Some(desktop) = slot.as_mut() else {
                return;
            };
            if !desktop.exit_after_operation
                && desktop.cursors.continue_conflict(window, conflict)
                && desktop.page == Page::Cursors
            {
                desktop.layout(window);
            }
        });
    }
    if let Some((_name, file, accent_draft)) =
        pack_apply_prompt.filter(|(name, _, _)| theme_pack::confirm_apply_scope(window, name))
    {
        DESKTOP.with(|slot| {
            let Ok(mut slot) = slot.try_borrow_mut() else {
                return;
            };
            let Some(desktop) = slot.as_mut() else {
                return;
            };
            if !desktop.exit_after_operation && !desktop.locks().lock_pack {
                let started = match file {
                    Some(path) => desktop.theme_pack.apply_file(window, path),
                    None => desktop.theme_pack.apply_current(window, accent_draft),
                };
                if started && desktop.page == Page::Theme {
                    desktop.layout(window);
                }
            }
        });
    }
    if let Some(conflict) =
        theme_pack_conflict.filter(|_| theme_pack::confirm_restore_conflict(window))
    {
        DESKTOP.with(|slot| {
            let Ok(mut slot) = slot.try_borrow_mut() else {
                return;
            };
            let Some(desktop) = slot.as_mut() else {
                return;
            };
            if !desktop.exit_after_operation
                && desktop.theme_pack.continue_conflict(window, conflict)
                && desktop.page == Page::Theme
            {
                desktop.layout(window);
            }
        });
    }
    // SAFETY: Unhandled messages keep the original Win32 arguments.
    response.unwrap_or_else(|| unsafe { DefWindowProcW(window, msg, wparam, lparam) })
}

fn handle_global_shortcut(window: HWND, message: &MSG) -> bool {
    if message.message != WM_KEYDOWN {
        return false;
    }
    let vk = message.wParam as u16;
    // SAFETY: GetKeyState reads synchronous modifier state on this GUI thread.
    let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
    if ctrl && vk == VK_K {
        DESKTOP.with(|slot| {
            if let Ok(mut slot) = slot.try_borrow_mut()
                && let Some(desktop) = slot.as_mut()
            {
                desktop.open_search(window);
            }
        });
        return true;
    }
    DESKTOP.with(|slot| {
        let Ok(mut slot) = slot.try_borrow_mut() else {
            return false;
        };
        let Some(desktop) = slot.as_mut() else {
            return false;
        };
        if desktop.page == Page::WindowManager && vk == VK_RETURN {
            desktop.submit_wm_exception_edit(window);
            return true;
        }
        if desktop.page == Page::Profiles && vk == VK_RETURN {
            desktop.submit_profile_save_new(window);
            return true;
        }
        if desktop.page != Page::Search {
            return false;
        }
        if ctrl && vk == b'A' as u16 && !desktop.search_edit.is_null() {
            // SAFETY: Owned child EDIT control is visible on Page::Search.
            unsafe { SendMessageW(desktop.search_edit, EM_SETSEL, 0, -1) };
            return true;
        }
        let max_len = desktop.search_results.len().min(SEARCH_RESULT_MAX);
        match vk {
            VK_ESCAPE => {
                let target = desktop.previous_page;
                desktop.navigate(window, target);
                true
            }
            VK_DOWN if max_len > 0 => {
                desktop.search_selected = (desktop.search_selected + 1) % max_len;
                desktop.layout(window);
                true
            }
            VK_UP if max_len > 0 => {
                desktop.search_selected = (desktop.search_selected + max_len - 1) % max_len;
                desktop.layout(window);
                true
            }
            VK_RETURN if max_len > 0 => {
                if let Some(&entry_idx) = desktop.search_results.get(desktop.search_selected) {
                    desktop.execute_search_action(window, entry_idx);
                }
                true
            }
            _ => false,
        }
    })
}

struct Instance(HANDLE);

impl Instance {
    fn open(name: &str) -> io::Result<(Self, bool)> {
        let name = wide(name);
        // SAFETY: The slice ends in NUL. CreateMutex copies the name and
        // returns an owned handle without acquiring the mutex.
        let handle = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
        if handle.is_null() {
            return Err(io::Error::last_os_error());
        }
        // SAFETY: Read the calling thread's last error immediately after CreateMutex.
        let existed = unsafe { GetLastError() } == ERROR_ALREADY_EXISTS;
        Ok((Self(handle), existed))
    }
}

impl Drop for Instance {
    fn drop(&mut self) {
        // SAFETY: This owned, non-null mutex handle is kept for process lifetime.
        unsafe { CloseHandle(self.0) };
    }
}

fn reveal_instance() -> io::Result<()> {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        // SAFETY: CLASS is static and the optional title argument is null.
        let existing = unsafe { FindWindowW(CLASS, null()) };
        if !existing.is_null() {
            let mut pid = 0;
            // SAFETY: The PID buffer is writable. The request carries only
            // scalar values and is bounded if the existing UI is occupied.
            unsafe {
                GetWindowThreadProcessId(existing, &mut pid);
                if pid != 0 {
                    AllowSetForegroundWindow(pid);
                    SendMessageTimeoutW(existing, REVEAL, 0, 0, SMTO_ABORTIFHUNG, 600, null_mut());
                    if IsWindowVisible(existing) != 0 {
                        return Ok(());
                    }
                    ShowWindowAsync(
                        existing,
                        if IsIconic(existing) != 0 {
                            SW_RESTORE
                        } else {
                            SW_SHOW
                        },
                    );
                }
            }
        }
        if Instant::now() >= deadline {
            return Err(io::Error::new(
                io::ErrorKind::TimedOut,
                "Cửa sổ CustomizeWindows chưa phản hồi",
            ));
        }
        std::thread::sleep(Duration::from_millis(30));
    }
}

fn application_icon(instance: HINSTANCE) -> HICON {
    // SAFETY: The caller passes the process module handle. APPLICATION_ICON is
    // an integer resource identifier, and LoadIconW returns a shared handle.
    unsafe {
        let icon = LoadIconW(instance, APPLICATION_ICON);
        if icon.is_null() {
            LoadIconW(null_mut(), IDI_APPLICATION)
        } else {
            icon
        }
    }
}

pub(super) fn run() -> io::Result<()> {
    let (_instance, existed) = Instance::open(INSTANCE)?;
    if existed {
        return reveal_instance();
    }
    // SAFETY: DPI awareness is requested before registering/creating the window;
    // shared icons, cursors and the module handle have process/system lifetimes.
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hIcon: application_icon(instance),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: CLASS,
            ..WNDCLASSW::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(io::Error::last_os_error());
        }
        TASKBAR_CREATED.set(RegisterWindowMessageW(w!("TaskbarCreated")));
        DESKTOP.with(|slot| {
            let build = reveal::windows_build().ok();
            let (opacity, appearance_theme, close_to_tray) = appearance::load();
            let dark = appearance_theme.dark();
            *slot.borrow_mut() = Some(Desktop {
                build,
                page: Page::Home,
                previous_page: Page::Home,
                collapsed: false,
                opacity,
                close_to_tray,
                appearance_theme,
                dark,
                sidebar_palette: SidebarPalette::read(dark),
                appearance_error: None,
                ram_mib: paint::process_memory_mib(),
                clock: None,
                clock_config: clock::load_config(),
                clock_error: None,
                dragging_opacity: false,
                taskbar_advanced_expanded: true,
                taskbar_group: None,
                restore_filter: RestoreFilter::All,
                search_edit: null_mut(),
                wm_exc_edit: null_mut(),
                profile_edit: null_mut(),
                search_brush: null_mut(),
                search_font: null_mut(),
                search_query: String::new(),
                search_results: search::filter(""),
                search_selected: 0,
                taskbar: Panel::new(Settings::new(build)),
                explorer: explorer::Panel::new(build),
                window_manager: window_manager::Panel::new(),
                start: start::Panel::new(build),
                wallpaper: wallpaper::Panel::new(super::wallpaper::supported(build)),
                icons: icons::Panel::new(super::icons::supported(build)),
                theme: theme::Panel::new(super::theme::supported(build)),
                theme_pack: theme_pack::Panel::new(super::theme::supported(build)),
                pending_pack_apply: None,
                cursors: cursors::Panel::new(super::cursors::supported(build)),
                profiles: profiles::Panel::new(),
                live: LiveController::new(build),
                advanced: advanced::Advanced::new(build),
                taskbar_background: taskbar_background::Background::new(build),
                fast: FastReveal::new(build),
                switch_event: None,
                exit_after_operation: false,
                tray: false,
                desktop_mode: None,
                minimize_attention: false,
                buttons: Vec::new(),
                layout_scale: 0.0,
            });
        });
        let mut area = RECT::default();
        let has_area =
            SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0) != 0;
        let dpi = GetDpiForSystem();
        let mut scale = f64::from(dpi.max(96)) / 96.0;
        if has_area {
            scale = scale
                .min(f64::from(area.right - area.left - 24) / f64::from(WIDTH))
                .min(f64::from(area.bottom - area.top - 24) / f64::from(HEIGHT));
        }
        let bounds = Rect(0, 0, WIDTH, HEIGHT).scaled(scale);
        let window = CreateWindowExW(
            WS_EX_CONTROLPARENT | WS_EX_LAYERED,
            CLASS,
            w!("CustomizeWindows"),
            WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            bounds.right,
            bounds.bottom,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if window.is_null() {
            return Err(io::Error::last_os_error());
        }
        let preference = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(
            window,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&preference as *const i32).cast(),
            size_of::<i32>() as u32,
        );
        let applied_opacity = DESKTOP.with(|slot| {
            let mut slot = slot.borrow_mut();
            slot.as_mut()
                .is_some_and(|desktop| desktop.change_opacity(window, desktop.opacity))
        });
        if !applied_opacity {
            let error = io::Error::last_os_error();
            DestroyWindow(window);
            return Err(error);
        }
        ShowWindow(window, SW_SHOWNORMAL);
        SetActiveWindow(window);
        loop {
            let mut message = MSG::default();
            match GetMessageW(&mut message, null_mut(), 0, 0) {
                -1 => {
                    let error = io::Error::last_os_error();
                    DestroyWindow(window);
                    return Err(error);
                }
                0 => return Ok(()),
                _ if handle_global_shortcut(window, &message) => {}
                _ if !(WM_KEYFIRST..=WM_KEYLAST).contains(&message.message)
                    || (!desktop_mode::dialog_message(&message)
                        && IsDialogMessageW(window, &message) == 0) =>
                {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
                _ => {}
            }
        }
    }
}

fn show_desktop_mode_error(window: HWND, error: &str) {
    let text: Vec<_> = error.encode_utf16().chain([0]).collect();
    // SAFETY: The main window and terminated message text stay live during the dialog.
    unsafe {
        MessageBoxW(
            window,
            text.as_ptr(),
            w!("Chế độ Desktop"),
            MB_OK | MB_ICONERROR,
        )
    };
}

fn flash_taskbar_button(window: HWND, flags: u32, count: u32) {
    let info = FLASHWINFO {
        cbSize: size_of::<FLASHWINFO>() as u32,
        hwnd: window,
        dwFlags: flags,
        uCount: count,
        dwTimeout: 0,
    };
    // SAFETY: The descriptor includes its size and the owned HWND remains valid
    // during this call. FlashWindowEx leaves the foreground window active.
    unsafe { FlashWindowEx(&info) };
}

#[cfg(test)]
mod tests {
    use super::{
        CAPTION_HEIGHT, HEIGHT, Instance, NAV_GROUPS, NAV_ITEMS, NAV_ROW_HEIGHT, WIDTH, io,
        maximize_box, wallpaper,
    };

    #[test]
    fn taskbar_group_list_fits_above_the_footer_at_minimum_height() {
        let footer = HEIGHT - super::FOOTER_HEIGHT;
        assert!(super::taskbar_advanced_bottom(false, None) < footer);
        assert!(super::taskbar_advanced_bottom(true, None) < footer);
        for (group, label) in super::TASKBAR_GROUP_LABELS.into_iter().enumerate() {
            assert!(
                super::taskbar_advanced_bottom(true, Some(group)) < footer,
                "{label} overlaps the footer when expanded",
            );
        }
    }

    #[test]
    fn wallpaper_controls_do_not_share_ids_with_the_sidebar() {
        for &(id, label, _, _) in NAV_ITEMS {
            assert!(
                !wallpaper::COMMANDS.contains(&id),
                "Sidebar item {label} shares control ID {id} with the wallpaper page"
            );
        }
    }

    #[test]
    fn sidebar_nav_rows_stay_inside_the_rail() {
        // The rail's status chip sits at height - 40 and owns the bottom strip.
        let chip_top = HEIGHT - 40;
        let mut previous = CAPTION_HEIGHT;
        for &(_, label, _, y) in NAV_ITEMS {
            assert!(y >= previous, "{label} overlaps the row above it");
            assert!(
                y + NAV_ROW_HEIGHT <= chip_top,
                "{label} falls past the rail status chip"
            );
            previous = y + NAV_ROW_HEIGHT;
        }
        for &(group, y) in NAV_GROUPS {
            assert!(
                NAV_ITEMS
                    .iter()
                    .all(|&(_, _, _, row)| y + 14 <= row || row + NAV_ROW_HEIGHT <= y),
                "{group} overlaps a nav row"
            );
        }
    }

    #[test]
    fn the_snap_box_covers_the_maximize_button_and_nothing_draggable() {
        // hit_test keeps the last 118 DIP of the caption out of the drag region
        // for the three caption buttons, and reports HTMAXBUTTON over this box.
        // Both have to agree, or Snap Layouts opens over the wrong pixels or the
        // title bar stops dragging.
        for width in [WIDTH, WIDTH + 1, 2560] {
            let super::Rect(x, y, w, h) = maximize_box(width);
            assert!(x >= width - 118, "snap box starts inside the drag region");
            assert!(x + w <= width, "snap box runs past the window");
            assert!(
                y > 0 && y + h <= CAPTION_HEIGHT,
                "snap box leaves the title bar"
            );
        }
    }

    #[test]
    fn session_mutex_detects_second_open_and_is_released_on_exit() -> io::Result<()> {
        let name = format!(
            "Local\\CustomizeWindows.Desktop.Test.{}",
            std::process::id()
        );
        let (first, existed) = Instance::open(&name)?;
        assert!(!existed);
        let (second, existed) = Instance::open(&name)?;
        assert!(existed);
        drop((first, second));
        let (_reopened, existed) = Instance::open(&name)?;
        assert!(!existed);
        Ok(())
    }
}
