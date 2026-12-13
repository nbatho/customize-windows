//! Native desktop shell. Prototype hooks remain in the laboratory entry point.
mod advanced;
mod appearance;
mod clock;
mod cursors;
mod desktop_mode;
mod explorer;
mod fast;
mod frame;
mod icons;
mod live;
mod paint;
mod registry_panel;
mod start;
mod taskbar;
mod theme;
mod theme_pack;
mod wallpaper;
mod window_manager;

use std::cell::{Cell, RefCell};
use std::io;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use customize_windows_core::explorer_settings::Setting as ExplorerSetting;
use customize_windows_core::live_wallpaper::Rule;
use customize_windows_core::start_settings::Setting as StartSetting;
use customize_windows_core::taskbar::WindowsBuild;
use customize_windows_core::taskbar_settings::{Preset, Setting, Value};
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
    EnableWindow, ReleaseCapture, SetActiveWindow, SetCapture, SetFocus,
};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use super::live_wallpaper::{Controller as LiveController, LIVE_TIMER};
use super::reveal::Attempt;
use super::switch_event::{SWITCH_COMPLETE, SwitchEvent};
use super::taskbar_settings::Settings;
use super::{advanced_events, reveal};
use fast::FastReveal;
use frame::Viewport;
use paint::{Canvas, CaptionKind, Rect, SidebarPalette, Style, Surface, SwitchNote};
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
const WIDTH: i32 = 1200;
const HEIGHT: i32 = 680;
const CAPTION_HEIGHT: i32 = 48;
const FOOTER_HEIGHT: i32 = 52;
const SIDEBAR_EXPANDED: i32 = 232;
const SIDEBAR_COLLAPSED: i32 = 64;
const SIDEBAR_INSET: i32 = 12;
const NAV_ROW_HEIGHT: i32 = 34;
const TRAY_ICON_ID: u32 = 1;
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
const SLIDER_WIDTH: i32 = 200;
const SLIDER_Y: i32 = 304;
const MIN_OPACITY: u8 = 20;

const NAV: usize = 100;
const START_NAV: usize = 103;
const SIDEBAR: usize = 104;
const OPACITY_DOWN: usize = 105;
const OPACITY_UP: usize = 106;
const MINIMIZE: usize = 107;
const MAXIMIZE: usize = 108;
const CLOSE: usize = 109;
const COMPACT: usize = 110;
const WORK: usize = 111;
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
const ALT_TAB_LABEL: &str = "Hiện Taskbar sau Alt+Tab";
const WALLPAPER_NAV: usize = 129;
const TASKBAR_OPTION: usize = 130;
const ICONS_NAV: usize = 137;
const THEME_NAV: usize = 138;
const CURSORS_NAV: usize = 140;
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
const LIVE_NAV: usize = 164;
const LAST_RULE: usize = live::FIRST_RULE + Rule::ALL.len() - 1;
const WIDGETS: usize = 220;
const TOGGLE_CLOCK: usize = 221;
const TOGGLE_DESKTOP_MODE: usize = 222;
const HOME_NAV: usize = 225;
const WALLPAPER_PICK_FILE: usize = 226;
const APPLY_APPEARANCE: usize = 227;
const EXPLORER_NAV: usize = 228;
const WINDOW_MANAGER_NAV: usize = 229;
const HOME_WM_CENTER: usize = 280;
const HOME_WM_TOPMOST: usize = 281;
const HOME_OPEN_WM: usize = 282;
const HOME_OPEN_EXPLORER: usize = 283;
const HOME_OPEN_TASKBAR: usize = 284;
const HOME_OPEN_RESTORE: usize = 285;
const HOME_OPEN_WALLPAPER: usize = 286;
const HOME_OPEN_THEME: usize = 287;
const HOME_OPEN_ICONS: usize = 288;
const HOME_OPEN_CURSORS: usize = 289;

pub(super) const NAV_GROUPS: &[(&str, i32)] = &[
    ("THANH TÁC VỤ & CỬA SỔ", 108),
    ("CÁ NHÂN HÓA", 314),
    ("KHÔNG GIAN & HỆ THỐNG", 520),
];

const NAV_ITEMS: &[(usize, &str, Page, i32)] = &[
    (HOME_NAV, "Trang chủ", Page::Home, 66),
    (NAV, "Taskbar", Page::Taskbar, 126),
    (
        advanced::OPEN_ADVANCED,
        "Taskbar nâng cao",
        Page::AdvancedTaskbar,
        162,
    ),
    (
        WINDOW_MANAGER_NAV,
        "Quản lý cửa sổ",
        Page::WindowManager,
        198,
    ),
    (EXPLORER_NAV, "File Explorer", Page::Explorer, 234),
    (START_NAV, "Menu Start", Page::Start, 270),
    (WALLPAPER_NAV, "Hình nền", Page::Wallpaper, 332),
    (ICONS_NAV, "Biểu tượng", Page::Icons, 368),
    (THEME_NAV, "Chủ đề Windows", Page::Theme, 404),
    (CURSORS_NAV, "Con trỏ chuột", Page::Cursors, 440),
    (LIVE_NAV, "Hình nền động", Page::LiveWallpaper, 476),
    (WIDGETS, "Widget desktop", Page::Widgets, 538),
    (NAV + 2, "Chạy nền", Page::Background, 574),
    (APPEARANCE, "Cài đặt", Page::Appearance, 610),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Home,
    Taskbar,
    AdvancedTaskbar,
    WindowManager,
    Explorer,
    Start,
    Wallpaper,
    Icons,
    Theme,
    Cursors,
    LiveWallpaper,
    Widgets,
    Restore,
    Background,
    Appearance,
}

impl Page {
    fn sidebar_page(self) -> Self {
        match self {
            Self::Restore => Self::Taskbar,
            page => page,
        }
    }
}

#[derive(Clone, Copy)]
struct Button {
    window: HWND,
    id: usize,
    rect: Rect,
    label: &'static str,
    style: Style,
    enabled: bool,
    visible: bool,
}

struct Desktop {
    build: Option<WindowsBuild>,
    page: Page,
    collapsed: bool,
    opacity: u8,
    appearance_theme: appearance::Theme,
    dark: bool,
    sidebar_palette: SidebarPalette,
    appearance_error: Option<String>,
    clock: Option<clock::Clock>,
    clock_error: Option<String>,
    dragging_opacity: bool,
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
    live: LiveController,
    advanced: advanced::Advanced,
    fast: FastReveal,
    switch_event: Option<SwitchEvent>,
    exit_after_operation: bool,
    tray: bool,
    desktop_mode: Option<desktop_mode::Mode>,
    minimize_attention: bool,
    buttons: Vec<Button>,
    layout_scale: f64,
}

thread_local! {
    static DESKTOP: RefCell<Option<Desktop>> = const { RefCell::new(None) };
    static WALLPAPER_COMPLETION_DEFERRED: Cell<bool> = const { Cell::new(false) };
    static ICONS_COMPLETION_DEFERRED: Cell<bool> = const { Cell::new(false) };
    static THEME_COMPLETION_DEFERRED: Cell<bool> = const { Cell::new(false) };
    static START_COMPLETION_DEFERRED: Cell<bool> = const { Cell::new(false) };
    static EXPLORER_COMPLETION_DEFERRED: Cell<bool> = const { Cell::new(false) };
    static CURSORS_COMPLETION_DEFERRED: Cell<bool> = const { Cell::new(false) };
    static THEME_PACK_COMPLETION_DEFERRED: Cell<bool> = const { Cell::new(false) };
    static LIVE_EVENT_DEFERRED: Cell<bool> = const { Cell::new(false) };
    static LIVE_RECHECK_DEFERRED: Cell<bool> = const { Cell::new(false) };
    static DEFERRED_ADVANCED: Cell<bool> = const { Cell::new(false) };
    static DEFERRED_SETTINGS: Cell<bool> = const { Cell::new(false) };
    static DEFERRED_CLOCK_FAILURE: Cell<usize> = const { Cell::new(0) };
    static TASKBAR_CREATED: Cell<u32> = const { Cell::new(0) };
    static DEFERRED_TASKBAR_CREATED: Cell<bool> = const { Cell::new(false) };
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
        (viewport.width - 336).max(self.left(viewport) + 190)
    }

    fn save_appearance(&mut self) {
        self.appearance_error = appearance::save(self.opacity, self.appearance_theme)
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
        viewport.px_to_layout(self.sidebar_pixels(viewport)) + 24
    }

    fn refresh_sidebar_palette(&mut self, window: HWND) {
        let palette = SidebarPalette::read(self.dark);
        if self.sidebar_palette == palette {
            return;
        }
        self.sidebar_palette = palette;
        // SAFETY: The parent and sidebar controls are owned by this GUI thread.
        unsafe {
            InvalidateRect(window, null(), 0);
            for button in &self.buttons {
                if matches!(button.style, Style::Brand | Style::Nav(_)) {
                    InvalidateRect(button.window, null(), 0);
                }
            }
        }
    }

    fn refresh_appearance(&mut self, window: HWND) {
        let dark = self.appearance_theme.dark();
        let changed = self.dark != dark;
        self.dark = dark;
        self.refresh_sidebar_palette(window);
        if changed {
            self.layout(window);
        }
    }

    fn auto_hide_selected(&self) -> bool {
        self.taskbar.value(Setting::AutoHide) == Some(Value::On)
    }

    fn can_apply(&self) -> bool {
        !self.taskbar.busy() && (self.taskbar.can_apply() || self.fast.pending())
    }

    fn can_restore(&self) -> bool {
        !self.taskbar.busy()
            && (self.taskbar.can_restore()
                || self.fast.can_restore()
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
        let mut next = Vec::new();
        let viewport = Viewport::for_window(window);
        let scale = viewport.scale;
        let footer_y = viewport.height - FOOTER_HEIGHT;
        let btn_y = footer_y + 10;
        let right_edge = viewport.width - 16;
        let left = self.left(&viewport);
        let width = viewport.width - 24 - left;
        let rail = viewport.px_to_layout(self.sidebar_pixels(&viewport));
        let collapsed = self.collapsed;
        let mut add = |id, label, rect, style, enabled| {
            next.push(Button {
                window: null_mut(),
                id,
                rect,
                label,
                style,
                enabled,
                visible: !collapsed || !matches!(style, Style::Nav(_)),
            });
        };

        add(
            SIDEBAR,
            if self.collapsed {
                "Mở rộng thanh bên"
            } else {
                "Thu gọn thanh bên"
            },
            if self.collapsed {
                Rect(16, 22, 32, 32)
            } else {
                Rect(SIDEBAR_INSET, 16, rail - 2 * SIDEBAR_INSET, 44)
            },
            Style::Brand,
            true,
        );
        for &(id, label, page, y) in NAV_ITEMS {
            add(
                id,
                label,
                Rect(SIDEBAR_INSET, y, rail - 2 * SIDEBAR_INSET, NAV_ROW_HEIGHT),
                Style::Nav(page),
                true,
            );
        }
        add(
            MINIMIZE,
            "Thu nhỏ",
            Rect(viewport.width - 122, 9, 30, 30),
            Style::Caption(CaptionKind::Minimize),
            true,
        );
        add(
            MAXIMIZE,
            "Phóng to hoặc hoàn nguyên cửa sổ",
            Rect(viewport.width - 84, 9, 30, 30),
            Style::Caption(CaptionKind::Maximize),
            true,
        );
        add(
            CLOSE,
            "Đóng cửa sổ",
            Rect(viewport.width - 46, 9, 30, 30),
            Style::Caption(CaptionKind::Close),
            true,
        );
        match self.page {
            Page::Home => {
                let half = (width - 12) / 2;
                let right_col = left + half + 12;
                let q_w = (width - 36) / 4;

                // Hero quick action buttons inside top status card (y = 186)
                add(
                    HOME_OPEN_WM,
                    "Quản lý cửa sổ",
                    Rect(left + 16, 186, 134, 32),
                    Style::Filled(Surface::Card),
                    true,
                );
                add(
                    HOME_OPEN_EXPLORER,
                    "File Explorer",
                    Rect(left + 158, 186, 118, 32),
                    Style::Tonal(Surface::Card),
                    true,
                );
                add(
                    HOME_OPEN_TASKBAR,
                    "Taskbar",
                    Rect(left + 284, 186, 92, 32),
                    Style::Tonal(Surface::Card),
                    true,
                );
                add(
                    HOME_OPEN_RESTORE,
                    "Mốc khôi phục",
                    Rect(left + width - 134, 186, 118, 32),
                    Style::Outlined(Surface::Card),
                    true,
                );

                // 2x2 PowerToys-style 1-click Quick Module Toggles (y = 266..400)
                add(
                    HOME_WM_CENTER,
                    "Tự căn giữa cửa sổ 90%",
                    Rect(left, 268, half, 62),
                    Style::SwitchRow {
                        on: self.window_manager.config.auto_resize_center,
                        note: SwitchNote::Static(
                            "Căn giữa cửa sổ mới theo vùng làm việc (rcWork).",
                        ),
                    },
                    true,
                );
                add(
                    TOGGLE_DESKTOP_MODE,
                    "Chế độ Desktop (TopBar)",
                    Rect(right_col, 268, half, 62),
                    Style::SwitchRow {
                        on: self.desktop_mode.is_some(),
                        note: SwitchNote::Static("Thanh AppBar nổi 48px & Điều khiển nhanh."),
                    },
                    desktop_mode::Mode::supported(self.build),
                );
                add(
                    HOME_WM_TOPMOST,
                    "Ghim cửa sổ (Ctrl+Alt+T)",
                    Rect(left, 338, half, 62),
                    Style::SwitchRow {
                        on: self.window_manager.config.always_on_top_hotkey,
                        note: SwitchNote::Static("Bật/tắt nổi trên cùng, tự gỡ khi thoát app."),
                    },
                    true,
                );
                add(
                    TOGGLE_CLOCK,
                    "Đồng hồ desktop",
                    Rect(right_col, 338, half, 62),
                    Style::SwitchRow {
                        on: self.clock.is_some(),
                        note: SwitchNote::Static("Hiện ngày giờ gọn nhẹ theo định dạng Windows."),
                    },
                    self.clock_available(),
                );

                // 4 Personalization quick jump buttons (y = 442)
                for (index, (id, label)) in [
                    (HOME_OPEN_WALLPAPER, "Hình nền"),
                    (HOME_OPEN_THEME, "Chủ đề Windows"),
                    (HOME_OPEN_ICONS, "Biểu tượng"),
                    (HOME_OPEN_CURSORS, "Con trỏ chuột"),
                ]
                .into_iter()
                .enumerate()
                {
                    add(
                        id,
                        label,
                        Rect(left + (q_w + 12) * index as i32, 442, q_w, 40),
                        Style::Tonal(Surface::Canvas),
                        true,
                    );
                }

                add(
                    HOME_OPEN_RESTORE,
                    "Mở Trung tâm Khôi phục",
                    Rect(right_edge - 178, btn_y, 178, 32),
                    Style::Tonal(Surface::Card),
                    true,
                );
            }
            Page::Taskbar => {
                let presets = !self.taskbar.busy() && !taskbar::PRESET_VERIFIED.is_empty();
                add(
                    AUTO_HIDE,
                    taskbar::ui_label(Setting::AutoHide),
                    Rect(left, 118, width, 60),
                    Style::Setting(Setting::AutoHide),
                    self.taskbar.available(Setting::AutoHide),
                );
                add(
                    TRANSPARENCY,
                    taskbar::ui_label(Setting::Transparency),
                    Rect(left, 182, width, 60),
                    Style::Setting(Setting::Transparency),
                    self.taskbar.available(Setting::Transparency),
                );
                add(
                    TASKBAR_OPTION,
                    taskbar::ui_label(Setting::Alignment),
                    Rect(left, 246, width, 68),
                    Style::Setting(Setting::Alignment),
                    self.taskbar.available(Setting::Alignment),
                );
                add(
                    ALT_TAB,
                    ALT_TAB_LABEL,
                    Rect(left, 318, width, 60),
                    Style::SwitchRow {
                        on: self.switch_event.is_some(),
                        note: SwitchNote::AltTab,
                    },
                    self.switch_event.is_some()
                        || (!self.taskbar.busy()
                            && self.fast.supported()
                            && self.taskbar.auto_hide()),
                );
                add(
                    TASKBAR_OPTION + 2,
                    taskbar::ui_label(Setting::Combine),
                    Rect(left, 382, width, 68),
                    Style::Setting(Setting::Combine),
                    self.taskbar.available(Setting::Combine),
                );
                add(
                    COMPACT,
                    "Gọn",
                    Rect(left + width - 161, 461, 55, 32),
                    Style::Filled(Surface::Card),
                    presets,
                );
                add(
                    WORK,
                    "Làm việc",
                    Rect(left + width - 98, 461, 86, 32),
                    Style::Tonal(Surface::Card),
                    presets,
                );
                add(
                    RESTORE,
                    "Khôi phục",
                    Rect(left + width - 102, 518, 86, 32),
                    Style::Text(Surface::Card),
                    true,
                );
                if !self.taskbar.details.is_empty() {
                    add(
                        DETAILS,
                        "Chi tiết",
                        Rect(right_edge - 170, btn_y, 80, 32),
                        Style::Text(Surface::Card),
                        true,
                    );
                }
                add(
                    APPLY,
                    "Áp dụng",
                    Rect(right_edge - 82, btn_y, 82, 32),
                    Style::Filled(Surface::Card),
                    self.can_apply(),
                );
            }
            Page::AdvancedTaskbar => {
                let half = (width - 8) / 2;
                let right_col = left + half + 8;
                let editable = self.advanced.can_change_rules(&self.taskbar);
                add(
                    TASKBAR_OPTION + 1,
                    taskbar::ui_label(Setting::Search),
                    Rect(left, 118, half, 68),
                    Style::Setting(Setting::Search),
                    self.taskbar.available(Setting::Search),
                );
                add(
                    TASKBAR_OPTION + 4,
                    taskbar::ui_label(Setting::Widgets),
                    Rect(right_col, 118, half, 68),
                    Style::Setting(Setting::Widgets),
                    self.taskbar.available(Setting::Widgets),
                );
                add(
                    TASKBAR_OPTION + 5,
                    taskbar::ui_label(Setting::TaskView),
                    Rect(left, 190, half, 76),
                    Style::Setting(Setting::TaskView),
                    self.taskbar.available(Setting::TaskView),
                );
                add(
                    TASKBAR_OPTION + 3,
                    taskbar::ui_label(Setting::CombineSecondary),
                    Rect(right_col, 190, half, 76),
                    Style::Setting(Setting::CombineSecondary),
                    self.taskbar.available(Setting::CombineSecondary),
                );
                add(
                    advanced::HOTKEY,
                    "Phím tắt chuyển chế độ tự ẩn",
                    Rect(left, 300, width, 60),
                    Style::SwitchRow {
                        on: self.advanced.hotkey(),
                        note: SwitchNote::Static(super::advanced_events::CHORD),
                    },
                    self.advanced.supported,
                );
                add(
                    advanced::MAXIMIZED,
                    "Ẩn khi cửa sổ phóng to",
                    Rect(left, 364, width, 56),
                    Style::SwitchRow {
                        on: self.advanced.rule(advanced::Rule::Maximized),
                        note: SwitchNote::None,
                    },
                    editable,
                );
                add(
                    advanced::FULLSCREEN,
                    "Tự ẩn khi toàn màn hình",
                    Rect(left, 424, width, 56),
                    Style::SwitchRow {
                        on: self.advanced.rule(advanced::Rule::Fullscreen),
                        note: SwitchNote::None,
                    },
                    editable,
                );
                if self.fast.supported() {
                    add(
                        FAST_REVEAL,
                        self.fast.label(),
                        Rect(left, 484, half, 54),
                        Style::SwitchRow {
                            on: self.fast.selected(),
                            note: SwitchNote::FastReveal,
                        },
                        !self.taskbar.busy() && self.fast.available(self.auto_hide_selected()),
                    );
                    add(
                        TASKBAR_OPTION + 6,
                        taskbar::ui_label(Setting::ClockSeconds),
                        Rect(right_col, 484, half, 54),
                        Style::Setting(Setting::ClockSeconds),
                        self.taskbar.available(Setting::ClockSeconds),
                    );
                } else {
                    add(
                        TASKBAR_OPTION + 6,
                        taskbar::ui_label(Setting::ClockSeconds),
                        Rect(left, 484, width, 54),
                        Style::Setting(Setting::ClockSeconds),
                        self.taskbar.available(Setting::ClockSeconds),
                    );
                }
                let mut cursor = right_edge - 82;
                add(
                    APPLY,
                    "Áp dụng",
                    Rect(cursor, btn_y, 82, 32),
                    Style::Filled(Surface::Card),
                    self.can_apply(),
                );
                if self.can_restore_temporary_auto_hide() {
                    cursor -= 188;
                    add(
                        advanced::TEMPORARY_RESTORE,
                        "Khôi phục tự ẩn tạm thời",
                        Rect(cursor, btn_y, 180, 32),
                        Style::Outlined(Surface::Card),
                        true,
                    );
                }
                if !self.taskbar.details.is_empty() {
                    cursor -= 88;
                    add(
                        DETAILS,
                        "Chi tiết",
                        Rect(cursor, btn_y, 80, 32),
                        Style::Text(Surface::Card),
                        true,
                    );
                }
            }
            Page::WindowManager => {
                let panel = &self.window_manager;
                add(
                    window_manager::AUTO_CENTER,
                    "Tự căn giữa & đổi cỡ cửa sổ mới",
                    Rect(left, 118, width, 60),
                    Style::SwitchRow {
                        on: panel.config.auto_resize_center,
                        note: SwitchNote::Static(
                            "Căn giữa trong vùng làm việc (rcWork), bỏ qua game, fullscreen và hộp thoại.",
                        ),
                    },
                    true,
                );
                add(
                    window_manager::SIZE_PRESET,
                    panel.size_label(),
                    Rect(left + width - 196, 196, 180, 32),
                    Style::Tonal(Surface::Card),
                    true,
                );
                add(
                    window_manager::GAP_PRESET,
                    panel.gap_label(),
                    Rect(left + width - 196, 256, 180, 32),
                    Style::Tonal(Surface::Card),
                    true,
                );
                add(
                    window_manager::ALWAYS_ON_TOP,
                    "Ghim cửa sổ nổi trên cùng (Ctrl+Alt+T)",
                    Rect(left, 304, width, 60),
                    Style::SwitchRow {
                        on: panel.config.always_on_top_hotkey,
                        note: SwitchNote::Static(
                            "Bật/tắt HWND_TOPMOST cho cửa sổ đang chọn; tự gỡ khi tắt hoặc thoát app.",
                        ),
                    },
                    true,
                );
                add(
                    window_manager::SMART_MAXIMIZE,
                    "Mở rộng có lề an toàn (Ctrl+Alt+M)",
                    Rect(left, 368, width, 60),
                    Style::SwitchRow {
                        on: panel.config.smart_maximize_hotkey,
                        note: SwitchNote::Static(
                            "Mở rộng cửa sổ trong vùng làm việc có lề tối thiểu 12 px; giữ nguyên nút Maximize gốc.",
                        ),
                    },
                    true,
                );
                add(
                    window_manager::RESET,
                    "Đặt lại mặc định",
                    Rect(right_edge - 138, btn_y, 138, 32),
                    Style::Outlined(Surface::Card),
                    true,
                );
            }
            Page::Explorer => {
                let panel = &self.explorer;
                add(
                    explorer::LAUNCH_TO,
                    explorer::launch_to_label(panel.shown(ExplorerSetting::LaunchTo)),
                    Rect(left + width - 196, 132, 180, 32),
                    Style::Tonal(Surface::Card),
                    panel.editable(ExplorerSetting::LaunchTo),
                );
                for (id, setting, y) in [
                    (explorer::SHOW_HIDDEN, ExplorerSetting::ShowHidden, 182),
                    (
                        explorer::SHOW_EXTENSIONS,
                        ExplorerSetting::ShowExtensions,
                        246,
                    ),
                    (explorer::COMPACT_VIEW, ExplorerSetting::CompactView, 310),
                    (
                        explorer::HIDE_DESKTOP_ICONS,
                        ExplorerSetting::HideDesktopIcons,
                        374,
                    ),
                ] {
                    add(
                        id,
                        setting.label(),
                        Rect(left, y, width, 60),
                        Style::SwitchRow {
                            on: panel.switch_on(setting),
                            note: SwitchNote::Static(setting.description()),
                        },
                        panel.editable(setting),
                    );
                }
                let mut cursor = right_edge - 82;
                add(
                    explorer::APPLY,
                    "Áp dụng",
                    Rect(cursor, btn_y, 82, 32),
                    Style::Filled(Surface::Card),
                    panel.can_apply(),
                );
                cursor -= 100;
                add(
                    explorer::RESTORE,
                    "Khôi phục",
                    Rect(cursor, btn_y, 92, 32),
                    Style::Outlined(Surface::Card),
                    panel.can_restore(),
                );
                if panel.has_details() {
                    cursor -= 86;
                    add(
                        explorer::DETAILS,
                        "Chi tiết",
                        Rect(cursor, btn_y, 78, 32),
                        Style::Text(Surface::Card),
                        !panel.busy(),
                    );
                }
            }
            Page::Start => {
                let panel = &self.start;
                add(
                    start::LAYOUT,
                    start::layout_label(panel.shown(StartSetting::Layout)),
                    Rect(left + width - 196, 132, 180, 32),
                    Style::Tonal(Surface::Card),
                    panel.editable(StartSetting::Layout),
                );
                for (id, setting, y) in [
                    (start::TRACK_PROGS, StartSetting::TrackProgs, 182),
                    (start::TRACK_DOCS, StartSetting::TrackDocs, 250),
                    (start::SHOW_RECENT, StartSetting::ShowRecentList, 318),
                ] {
                    add(
                        id,
                        setting.label(),
                        Rect(left, y, width, 64),
                        Style::SwitchRow {
                            on: panel.switch_on(setting),
                            note: SwitchNote::Static(setting.description()),
                        },
                        panel.editable(setting),
                    );
                }
                let mut cursor = right_edge - 82;
                add(
                    start::APPLY,
                    "Áp dụng",
                    Rect(cursor, btn_y, 82, 32),
                    Style::Filled(Surface::Card),
                    panel.can_apply(),
                );
                cursor -= 100;
                add(
                    start::RESTORE,
                    "Khôi phục",
                    Rect(cursor, btn_y, 92, 32),
                    Style::Outlined(Surface::Card),
                    panel.can_restore(),
                );
                if panel.has_details() {
                    cursor -= 86;
                    add(
                        start::DETAILS,
                        "Chi tiết",
                        Rect(cursor, btn_y, 78, 32),
                        Style::Text(Surface::Card),
                        !panel.busy(),
                    );
                }
            }
            Page::Wallpaper => {
                let panel = &self.wallpaper;
                let com = panel.com_available();
                let slide = com && panel.slide().is_some();
                let active = panel.active_source();
                let source_style = |kind| {
                    if active == kind {
                        Style::Filled(Surface::Card)
                    } else {
                        Style::Tonal(Surface::Card)
                    }
                };
                add(
                    wallpaper::PICTURE,
                    "Ảnh",
                    Rect(left + width - 263, 125, 53, 32),
                    source_style(wallpaper::ActiveSource::Picture),
                    panel.enabled(),
                );
                add(
                    wallpaper::FOLDER,
                    "Trình chiếu",
                    Rect(left + width - 202, 125, 98, 32),
                    source_style(wallpaper::ActiveSource::Slideshow),
                    com,
                );
                add(
                    wallpaper::COLOR,
                    "Màu đặc",
                    Rect(left + width - 96, 125, 84, 32),
                    source_style(wallpaper::ActiveSource::Solid),
                    com,
                );
                add(
                    wallpaper::POSITION,
                    "Kiểu hiển thị",
                    Rect(left, 298, width, 68),
                    Style::WallpaperPosition,
                    com,
                );
                add(
                    wallpaper::MONITOR,
                    "Đặt riêng theo màn hình",
                    Rect(left, 390, width, 60),
                    Style::SwitchRow {
                        on: panel.monitor.is_some(),
                        note: SwitchNote::WallpaperMonitor,
                    },
                    com && panel
                        .view
                        .as_ref()
                        .is_some_and(|view| view.monitors.len() > 1),
                );
                let mut row_x = left + width - 112;
                let locked_by_pack = self.locks().lock_individuals;
                add(
                    WALLPAPER_PICK_FILE,
                    "Chọn ảnh…",
                    Rect(row_x, 470, 96, 32),
                    Style::Text(Surface::Card),
                    panel.enabled() && !locked_by_pack,
                );
                if slide {
                    row_x -= 76;
                    add(
                        wallpaper::INTERVAL,
                        "Chu kỳ",
                        Rect(row_x, 470, 68, 32),
                        Style::Text(Surface::Card),
                        !locked_by_pack,
                    );
                    row_x -= 76;
                    add(
                        wallpaper::SHUFFLE,
                        "Thứ tự",
                        Rect(row_x, 470, 68, 32),
                        Style::Text(Surface::Card),
                        !locked_by_pack,
                    );
                }
                let mut cursor = right_edge - 82;
                add(
                    wallpaper::APPLY,
                    "Áp dụng",
                    Rect(cursor, btn_y, 82, 32),
                    Style::Filled(Surface::Card),
                    panel.enabled()
                        && !panel.changes.is_empty()
                        && !self.live.active()
                        && !locked_by_pack,
                );
                cursor -= 100;
                add(
                    wallpaper::RESTORE,
                    "Khôi phục",
                    Rect(cursor, btn_y, 92, 32),
                    Style::Outlined(Surface::Card),
                    panel.restore_available() && !self.live.active() && !locked_by_pack,
                );
                if !panel.status.is_empty() {
                    cursor -= 86;
                    add(
                        wallpaper::DETAILS,
                        "Chi tiết",
                        Rect(cursor, btn_y, 78, 32),
                        Style::Text(Surface::Card),
                        true,
                    );
                }
            }
            Page::Icons => {
                let panel = &self.icons;
                let enabled = panel.enabled();
                let selected = panel.current.is_some();
                let entry = panel.selected_entry();
                let reapply = entry.is_some_and(|entry| {
                    entry.status == super::icons::Status::Reapply && !entry.icon_missing
                });
                let restore =
                    entry.is_some_and(|entry| entry.status != super::icons::Status::Missing);
                let apply = entry.is_none_or(|entry| entry.status == super::icons::Status::Applied);
                let readonly =
                    panel.failed && panel.detail.to_ascii_lowercase().contains("chỉ đọc");

                add(
                    icons::SHORTCUT,
                    "Chọn mục",
                    Rect(left + width - 108, 134, 92, 32),
                    Style::Text(Surface::Card),
                    enabled,
                );
                if !panel.rows.is_empty() {
                    add(
                        icons::SAVED,
                        "Mục đã lưu",
                        Rect(left + width - 208, 134, 92, 32),
                        Style::Text(Surface::Card),
                        enabled,
                    );
                }
                add(
                    icons::CHOOSE,
                    "Chọn tệp",
                    Rect(left + width - 104, 202, 88, 32),
                    Style::Text(Surface::Card),
                    enabled,
                );
                add(
                    icons::IMPORT,
                    "Nhập bộ",
                    Rect(left + width - 190, 202, 78, 32),
                    Style::Text(Surface::Card),
                    enabled,
                );
                if !panel.imported.is_empty() {
                    add(
                        icons::LIBRARY,
                        "Bộ ICO",
                        Rect(left + width - 270, 202, 72, 32),
                        Style::Text(Surface::Card),
                        enabled,
                    );
                }
                add(
                    icons::FOLDER,
                    "Chọn thư mục",
                    Rect(left + width - 128, 270, 112, 32),
                    Style::Text(Surface::Card),
                    enabled && !readonly,
                );
                let mut tool_x = left;
                if selected {
                    add(
                        icons::REFRESH,
                        "Làm mới biểu tượng",
                        Rect(tool_x, 352, 148, 32),
                        Style::Tonal(Surface::Canvas),
                        enabled,
                    );
                    tool_x += 156;
                }
                if reapply {
                    add(
                        icons::REAPPLY,
                        "Áp dụng lại",
                        Rect(tool_x, 352, 102, 32),
                        Style::Tonal(Surface::Canvas),
                        enabled,
                    );
                    tool_x += 110;
                }
                if !panel.rows.is_empty() {
                    add(
                        icons::RESTORE_ALL,
                        "Khôi phục tất cả",
                        Rect(tool_x, 352, 136, 32),
                        Style::Outlined(Surface::Canvas),
                        enabled,
                    );
                }
                let mut cursor = right_edge - 82;
                add(
                    icons::APPLY,
                    "Áp dụng",
                    Rect(cursor, btn_y, 82, 32),
                    Style::Filled(Surface::Card),
                    enabled && apply && selected && panel.icon.is_some(),
                );
                cursor -= 100;
                add(
                    icons::RESTORE,
                    "Khôi phục",
                    Rect(cursor, btn_y, 92, 32),
                    Style::Outlined(Surface::Card),
                    enabled && restore,
                );
                if !panel.detail.is_empty() {
                    cursor -= 86;
                    add(
                        icons::DETAILS,
                        "Chi tiết",
                        Rect(cursor, btn_y, 78, 32),
                        Style::Text(Surface::Card),
                        enabled,
                    );
                }
            }
            Page::Theme => {
                let panel = &self.theme;
                let locks = self.locks();
                let individual_unlocked = !locks.lock_individuals;
                for (setting, y, light_id, dark_id) in [
                    (ThemeSetting::Apps, 125, theme::APPS_LIGHT, theme::APPS_DARK),
                    (
                        ThemeSetting::System,
                        175,
                        theme::SYSTEM_LIGHT,
                        theme::SYSTEM_DARK,
                    ),
                ] {
                    let current = panel.current(setting);
                    let editable = panel.editable(setting) && individual_unlocked;
                    let is_light = current == Some(ThemeValue::Mode(Some(1)));
                    let is_dark = current == Some(ThemeValue::Mode(Some(0)));
                    let pending = panel.row(setting).is_some_and(|row| row.pending);
                    add(
                        light_id,
                        "Sáng",
                        Rect(left + width - 129, y, 61, 32),
                        if is_light {
                            Style::Filled(Surface::Card)
                        } else {
                            Style::Tonal(Surface::Card)
                        },
                        editable && (!is_light || pending),
                    );
                    add(
                        dark_id,
                        "Tối",
                        Rect(left + width - 60, y, 48, 32),
                        if is_dark {
                            Style::Filled(Surface::Card)
                        } else {
                            Style::Tonal(Surface::Card)
                        },
                        editable && (!is_dark || pending),
                    );
                }
                add(
                    theme::COLOR,
                    "Chọn",
                    Rect(left + width - 74, 232, 62, 32),
                    Style::Tonal(Surface::Card),
                    panel.editable(ThemeSetting::Accent) && individual_unlocked,
                );
                let pack = &self.theme_pack;
                let pack_ready = pack.supported && !pack.busy() && !locks.lock_pack;
                add(
                    theme_pack::PICK_FILE,
                    "Chọn .theme",
                    Rect(left + width - 344, 304, 102, 32),
                    Style::Tonal(Surface::Card),
                    pack_ready,
                );
                add(
                    theme_pack::APPLY,
                    "Áp dụng gói",
                    Rect(left + width - 234, 304, 102, 32),
                    Style::Filled(Surface::Card),
                    pack_ready,
                );
                add(
                    theme_pack::RESTORE,
                    "Khôi phục gói",
                    Rect(left + width - 124, 304, 108, 32),
                    Style::Outlined(Surface::Card),
                    pack_ready && pack.active(),
                );
                let mut cursor = right_edge - 82;
                add(
                    theme::COLOR_APPLY,
                    "Áp dụng",
                    Rect(cursor, btn_y, 82, 32),
                    Style::Filled(Surface::Card),
                    panel.applies_color() && individual_unlocked,
                );
                cursor -= 100;
                add(
                    theme::RESTORE_ANY,
                    "Khôi phục",
                    Rect(cursor, btn_y, 92, 32),
                    Style::Outlined(Surface::Card),
                    panel.can_restore_any() && individual_unlocked,
                );
                if panel.has_details() {
                    cursor -= 86;
                    add(
                        theme::DETAILS,
                        "Chi tiết",
                        Rect(cursor, btn_y, 78, 32),
                        Style::Text(Surface::Card),
                        !panel.busy(),
                    );
                }
            }
            Page::Cursors => {
                let panel = &self.cursors;
                let locked_by_pack = self.locks().lock_individuals;
                let editable = panel.editable(locked_by_pack);
                add(
                    cursors::PICK_SCHEME,
                    "Chọn bộ",
                    Rect(left + width - 110, 132, 94, 32),
                    Style::Tonal(Surface::Card),
                    editable,
                );
                add(
                    cursors::PICK_ROLE,
                    "Chọn vai trò",
                    Rect(left + width - 314, 198, 108, 32),
                    Style::Tonal(Surface::Card),
                    editable,
                );
                add(
                    cursors::PICK_FILE,
                    "Chọn tệp",
                    Rect(left + width - 198, 198, 92, 32),
                    Style::Tonal(Surface::Card),
                    editable,
                );
                add(
                    cursors::CLEAR_ROLE,
                    "Mặc định",
                    Rect(left + width - 98, 198, 82, 32),
                    Style::Text(Surface::Card),
                    editable,
                );
                let mut cursor = right_edge - 82;
                add(
                    cursors::APPLY,
                    "Áp dụng",
                    Rect(cursor, btn_y, 82, 32),
                    Style::Filled(Surface::Card),
                    panel.can_apply(locked_by_pack),
                );
                cursor -= 100;
                add(
                    cursors::RESTORE,
                    "Khôi phục",
                    Rect(cursor, btn_y, 92, 32),
                    Style::Outlined(Surface::Card),
                    panel.can_restore(locked_by_pack),
                );
                if panel.has_details() {
                    cursor -= 86;
                    add(
                        cursors::DETAILS,
                        "Chi tiết",
                        Rect(cursor, btn_y, 78, 32),
                        Style::Text(Surface::Card),
                        !panel.busy(),
                    );
                }
            }
            Page::LiveWallpaper => {
                let live = &self.live;
                let editable = live.supported && !live.active() && !live.stale;
                add(
                    live::FILE,
                    "Chọn video",
                    Rect(left + width - 114, 126, 98, 32),
                    Style::Text(Surface::Card),
                    editable,
                );
                add(
                    live::FOLDER,
                    "Thư mục ảnh",
                    Rect(left + width - 224, 126, 102, 32),
                    Style::Text(Surface::Card),
                    editable,
                );
                let half = (width - 8) / 2;
                let count = Rule::ALL.len();
                for (index, rule) in Rule::ALL.into_iter().enumerate() {
                    let is_last_odd = index + 1 == count && count % 2 == 1;
                    let (rx, rw) = if is_last_odd {
                        (left, width)
                    } else if index % 2 == 0 {
                        (left, half)
                    } else {
                        (left + half + 8, half)
                    };
                    let ry = 194 + (index / 2) as i32 * 64;
                    add(
                        live::FIRST_RULE + rule as usize,
                        rule.label(),
                        Rect(rx, ry, rw, 60),
                        Style::SwitchRow {
                            on: live.rules.enabled(rule),
                            note: SwitchNote::None,
                        },
                        live.supported && !live.stale,
                    );
                }
                if live.stale {
                    add(
                        live::RECOVER,
                        "Dọn mốc phiên trước",
                        Rect(right_edge - 160, btn_y, 160, 32),
                        Style::Filled(Surface::Card),
                        !live.active(),
                    );
                } else if live.active() {
                    add(
                        live::STOP,
                        "Tắt hình nền động",
                        Rect(right_edge - 143, btn_y, 143, 32),
                        Style::Outlined(Surface::Card),
                        true,
                    );
                } else if !live.supported {
                    add(
                        live::STATIC_WALLPAPER,
                        "Mở Hình nền tĩnh",
                        Rect(right_edge - 148, btn_y, 148, 32),
                        Style::Tonal(Surface::Card),
                        true,
                    );
                } else {
                    add(
                        live::START,
                        "Bật hình nền động",
                        Rect(right_edge - 143, btn_y, 143, 32),
                        Style::Filled(Surface::Card),
                        editable
                            && live.source.is_some()
                            && !self.wallpaper.busy()
                            && !self.theme_pack.busy(),
                    );
                }
            }
            Page::Widgets => {
                add(
                    TOGGLE_DESKTOP_MODE,
                    "Chế độ Desktop",
                    Rect(left, 118, width, 64),
                    Style::SwitchRow {
                        on: self.desktop_mode.is_some(),
                        note: SwitchNote::Static(
                            "Hiện thanh Desktop và bảng Điều khiển nhanh trên màn hình chính.",
                        ),
                    },
                    desktop_mode::Mode::supported(self.build),
                );
                add(
                    TOGGLE_CLOCK,
                    "Đồng hồ",
                    Rect(left, 186, width, 64),
                    Style::SwitchRow {
                        on: self.clock.is_some(),
                        note: SwitchNote::Static(
                            "Hiện ngày giờ ở góc trên bên phải theo định dạng Windows.",
                        ),
                    },
                    self.clock_available(),
                );
            }
            Page::Background => {
                add(
                    HIDE,
                    if self.tray { "Thu về khay" } else { "Thoát" },
                    Rect(left + width - 120, 134, 104, 32),
                    Style::Tonal(Surface::Card),
                    self.tray,
                );
            }
            Page::Appearance => {
                let theme_style = |target| {
                    if self.appearance_theme == target {
                        Style::Filled(Surface::Card)
                    } else {
                        Style::Tonal(Surface::Card)
                    }
                };
                add(
                    FOLLOW_WINDOWS,
                    "Theo hệ thống",
                    Rect(left + width - 257, 125, 120, 32),
                    theme_style(appearance::Theme::Windows),
                    true,
                );
                add(
                    LIGHT,
                    "Sáng",
                    Rect(left + width - 129, 125, 61, 32),
                    theme_style(appearance::Theme::Light),
                    true,
                );
                add(
                    DARK,
                    "Tối",
                    Rect(left + width - 60, 125, 48, 32),
                    theme_style(appearance::Theme::Dark),
                    true,
                );
                add(
                    RESTORE,
                    "Mở lịch sử",
                    Rect(left + width - 108, 182, 92, 32),
                    Style::Text(Surface::Card),
                    true,
                );
                let slider = self.slider_x(&viewport);
                add(
                    OPACITY_DOWN,
                    "Giảm độ mờ",
                    Rect(slider - 38, SLIDER_Y - 12, 28, 28),
                    Style::Caption(CaptionKind::Step("−")),
                    true,
                );
                add(
                    OPACITY_UP,
                    "Tăng độ mờ",
                    Rect(slider + SLIDER_WIDTH + 12, SLIDER_Y - 12, 28, 28),
                    Style::Caption(CaptionKind::Step("+")),
                    true,
                );
                add(
                    APPLY_APPEARANCE,
                    "Áp dụng",
                    Rect(right_edge - 82, btn_y, 82, 32),
                    Style::Filled(Surface::Card),
                    true,
                );
            }
            Page::Restore => {
                let mut cursor = right_edge - 134;
                add(
                    RESTORE_SETTINGS,
                    "Khôi phục tất cả",
                    Rect(cursor, btn_y, 134, 32),
                    Style::Filled(Surface::Card),
                    self.can_restore(),
                );
                cursor -= 144;
                add(
                    BACK,
                    "Quay lại Taskbar",
                    Rect(cursor, btn_y, 136, 32),
                    Style::Text(Surface::Card),
                    true,
                );
                if !self.taskbar.details.is_empty() {
                    cursor -= 88;
                    add(
                        DETAILS,
                        "Chi tiết",
                        Rect(cursor, btn_y, 80, 32),
                        Style::Text(Surface::Card),
                        true,
                    );
                }
            }
        }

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
                    let label = wide(button.label);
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
                }
                if button.window.is_null() {
                    // Roll back only newly allocated controls. The current
                    // page's buttons stay live until the replacement is ready.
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
            for button in &next {
                if let Some(old) = self.buttons.iter().find(|old| old.id == button.id) {
                    if old.label != button.label {
                        let label = wide(button.label);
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
        let previous = self.page;
        self.page = page;
        if page == Page::LiveWallpaper {
            self.live.inspect();
        }
        if matches!(page, Page::Taskbar | Page::Restore | Page::AdvancedTaskbar) {
            self.taskbar.refresh();
            if !self.taskbar.busy() {
                self.sync_taskbar_behaviors();
            }
        }
        if self.layout(window) {
            if page == Page::Explorer && self.explorer.refresh(window) {
                self.layout(window);
            }
            if page == Page::Start && self.start.refresh(window) {
                self.layout(window);
            }
            if matches!(page, Page::Wallpaper | Page::Theme | Page::Cursors)
                && self.theme_pack.refresh(window)
            {
                self.layout(window);
            }
            if page == Page::Wallpaper {
                self.wallpaper.refresh(window);
                self.layout(window);
            }
            if page == Page::Icons {
                self.icons.refresh(window);
                self.layout(window);
            }
            if page == Page::Theme && self.theme.refresh(window) {
                self.layout(window);
            }
            if page == Page::Cursors && self.cursors.refresh(window) {
                self.layout(window);
            }
            let focused_id = if self.collapsed {
                SIDEBAR
            } else {
                NAV_ITEMS
                    .iter()
                    .find(|(_, _, candidate, _)| *candidate == page.sidebar_page())
                    .map_or(SIDEBAR, |(id, _, _, _)| *id)
            };
            if let Some(button) = self.buttons.iter().find(|button| button.id == focused_id) {
                // SAFETY: The selected control is visible and owned by this GUI thread.
                unsafe { SetFocus(button.window) };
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

    fn command(&mut self, window: HWND, id: usize) {
        if let Some((_, _, page, _)) = NAV_ITEMS.iter().find(|(item, _, _, _)| *item == id) {
            self.navigate(window, *page);
            return;
        }
        match id {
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
            HOME_OPEN_RESTORE => self.navigate(window, Page::Restore),
            HOME_OPEN_WALLPAPER => self.navigate(window, Page::Wallpaper),
            HOME_OPEN_THEME => self.navigate(window, Page::Theme),
            HOME_OPEN_ICONS => self.navigate(window, Page::Icons),
            HOME_OPEN_CURSORS => self.navigate(window, Page::Cursors),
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
                    self.wallpaper.command(window, button.window, effective_id);
                    self.layout(window);
                }
            }
            id if self.page == Page::Icons && icons::COMMANDS.contains(&id) => {
                if let Some(button) = self.buttons.iter().find(|button| button.id == id) {
                    self.icons.command(window, button.window, id);
                    self.layout(window);
                }
            }
            id if self.page == Page::WindowManager && window_manager::COMMANDS.contains(&id) => {
                self.window_manager.command(id);
                self.layout(window);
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
            id if self.page == Page::Theme && theme::COMMANDS.contains(&id) => {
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
                        .command(window, button.window, id, locked_by_pack);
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
            advanced::OPEN_BASIC => self.navigate(window, Page::Taskbar),
            advanced::HOTKEY
            | advanced::MAXIMIZED
            | advanced::FULLSCREEN
            | advanced::TEMPORARY_RESTORE
                if self.page == Page::AdvancedTaskbar =>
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
            RESTORE => self.navigate(window, Page::Restore),
            TOGGLE_DESKTOP_MODE if desktop_mode::Mode::supported(self.build) => {
                if self.desktop_mode.take().is_none() {
                    match desktop_mode::Mode::start() {
                        Ok(mode) => self.desktop_mode = Some(mode),
                        Err(error) => show_desktop_mode_error(window, &error.to_string()),
                    }
                }
                if self.page == Page::Widgets {
                    self.layout(window);
                }
            }
            TOGGLE_CLOCK if self.clock_available() => {
                self.clock_error = None;
                if self.clock.is_some() {
                    self.clock = None;
                } else {
                    match clock::Clock::show(window) {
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
            BACK => self.navigate(window, Page::Taskbar),
            SIDEBAR => {
                self.collapsed = !self.collapsed;
                if !self.layout(window) {
                    self.collapsed = !self.collapsed;
                }
            }
            COMPACT | WORK if self.page == Page::Taskbar && !self.taskbar.busy() => {
                let preset = if id == WORK {
                    Preset::Work
                } else {
                    Preset::Compact
                };
                self.start_settings(window, Action::Preset(preset));
                self.layout(window);
            }
            TASKBAR_OPTION..=LAST_TASKBAR_OPTION
                if matches!(self.page, Page::Taskbar | Page::AdvancedTaskbar) =>
            {
                self.taskbar.toggle(TASKBAR_OPTIONS[id - TASKBAR_OPTION]);
                self.layout(window);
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
            FAST_REVEAL if matches!(self.page, Page::Taskbar | Page::AdvancedTaskbar) => {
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
                if (id == APPLY
                    && matches!(self.page, Page::Taskbar | Page::AdvancedTaskbar)
                    && self.can_apply())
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
                    self.stop_fast();
                    self.switch_event = None;
                    if !windows_changes && self.taskbar.details.is_empty() {
                        self.taskbar.feedback =
                            "Đã khôi phục cơ chế kích hoạt Taskbar của Windows.".into();
                    }
                } else if !windows_changes {
                    self.taskbar.refresh();
                    self.apply_fast(window);
                }
                self.layout(window);
            }
            DETAILS
                if matches!(
                    self.page,
                    Page::Taskbar | Page::Restore | Page::AdvancedTaskbar
                ) =>
            {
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
                    self.opacity + 2
                } else {
                    self.opacity.saturating_sub(2)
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
            APPLY_APPEARANCE if self.page == Page::Appearance => {
                self.save_appearance();
                // SAFETY: Invalidate the settings page to reflect any save status.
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
                // fall back to the default destruction path without a tray.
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
    if msg == WM_NCHITTEST {
        return frame::hit_test(window, lparam) as LRESULT;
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
                    if desktop.page == Page::Widgets {
                        desktop.layout(window);
                    }
                }
                Some(0)
            }
            WM_CREATE => {
                desktop.tray_icon(window, true);
                desktop.taskbar.refresh();
                desktop.theme_pack.refresh(window);
                desktop.window_manager.attach(window);
                Some(if desktop.layout(window) { 0 } else { -1 })
            }
            WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP => {
                let viewport = Viewport::for_window(window);
                let x = (f64::from(lparam as i16) / viewport.scale).round() as i32;
                let y = (f64::from((lparam >> 16) as i16) / viewport.scale).round() as i32;
                let slider = desktop.slider_x(&viewport);
                if desktop.page == Page::Appearance
                    && msg == WM_LBUTTONDOWN
                    && (slider - 3..=slider + SLIDER_WIDTH + 2).contains(&x)
                    && (SLIDER_Y - 12..=SLIDER_Y + 12).contains(&y)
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
                // Post a reflow because SetWindowPos can deliver WM_SIZE reentrantly.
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
                if desktop.page == Page::Theme {
                    // SAFETY: Keep Theme-page registry reads out of the broadcast handler.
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
                if desktop.page == Page::Theme && visible && desktop.theme.refresh(window) {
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
                if matches!(desktop.page, Page::Wallpaper | Page::LiveWallpaper) {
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
                if desktop.page == Page::Theme {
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
                if desktop.page == Page::Start {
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
                if desktop.page == Page::Explorer {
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
                if desktop.page == Page::Cursors {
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
                    Page::Theme | Page::Wallpaper | Page::Cursors | Page::LiveWallpaper
                ) {
                    if desktop.page == Page::Theme {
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
            LIVE_EVENT => {
                desktop.live.event(window);
                if matches!(desktop.page, Page::Wallpaper | Page::LiveWallpaper) {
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
            WM_ENDSESSION if wparam != 0 => {
                desktop.live.stop(window, "Windows đang kết thúc phiên.");
                desktop.advanced.stop();
                desktop.reconcile_advanced(window);
                None
            }
            WM_HOTKEY if wparam == advanced_events::HOTKEY_ID && !desktop.exit_after_operation => {
                if let Some(action) = desktop.advanced.hotkey_action(window, &desktop.taskbar) {
                    desktop.start_settings(window, action);
                }
                if desktop.page == Page::AdvancedTaskbar || desktop.page == Page::Taskbar {
                    desktop.layout(window);
                }
                Some(0)
            }
            WM_HOTKEY if !desktop.exit_after_operation => {
                if desktop.window_manager.handle_hotkey(wparam as i32)
                    && desktop.page == Page::WindowManager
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
                if desktop.page == Page::AdvancedTaskbar || desktop.page == Page::Taskbar {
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
                // DefWindowProcW releases foreground Raw Input resources.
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
                let mut paint = PAINTSTRUCT::default();
                // SAFETY: Begin/EndPaint are paired on this thread and paint owns
                // its window DC only until EndPaint.
                unsafe {
                    let dc = BeginPaint(window, &mut paint);
                    let viewport = Viewport::for_window(window);
                    let slider = paint::opacity_bounds(desktop, &viewport);
                    let dirty = &paint.rcPaint;
                    if desktop.page == Page::Appearance
                        && dirty.left >= slider.left
                        && dirty.top >= slider.top
                        && dirty.right <= slider.right
                        && dirty.bottom <= slider.bottom
                    {
                        paint::draw_opacity(desktop, dc, &viewport);
                    } else {
                        paint::draw(desktop, window, dc, viewport);
                    }
                    EndPaint(window, &paint);
                }
                Some(0)
            }
            WM_PRINTCLIENT => {
                // WM_PRINTCLIENT supplies a DC owned by the caller for this draw.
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
                let canvas =
                    Canvas::new(item.hDC, Viewport::for_window(window).scale, desktop.dark);
                canvas.button(
                    desktop,
                    button,
                    item.itemState & ODS_FOCUS != 0 && item.itemState & ODS_NOFOCUSRECT == 0,
                    item.itemState & ODS_SELECTED != 0,
                );
                Some(1)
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
                // Version 4 packs the icon ID above the event. The legacy
                // layout carries only the event in lParam.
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
                if desktop.tray {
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
                desktop.stop_fast();
                desktop.switch_event = None;
                desktop.live.teardown();
                desktop.advanced.stop();
                desktop.clock = None;
                desktop.desktop_mode = None;
                desktop.tray_icon(window, false);
                // SAFETY: Quit is posted to the current owning GUI thread.
                unsafe { PostQuitMessage(0) };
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
        // SAFETY: The outer dispatcher released the borrow and owns the window.
        unsafe { PostMessageW(window, THEME_FINISHED, 0, 0) };
    }
    if owns_state && START_COMPLETION_DEFERRED.replace(false) {
        // SAFETY: The outer dispatcher released the borrow and owns the window.
        unsafe { PostMessageW(window, START_FINISHED, 0, 0) };
    }
    if owns_state && EXPLORER_COMPLETION_DEFERRED.replace(false) {
        // SAFETY: The outer dispatcher released the borrow and owns the window.
        unsafe { PostMessageW(window, EXPLORER_FINISHED, 0, 0) };
    }
    if owns_state && CURSORS_COMPLETION_DEFERRED.replace(false) {
        // SAFETY: The outer dispatcher released the borrow and owns the window.
        unsafe { PostMessageW(window, CURSORS_FINISHED, 0, 0) };
    }
    if owns_state && THEME_PACK_COMPLETION_DEFERRED.replace(false) {
        // SAFETY: The outer dispatcher released the borrow and owns the window.
        unsafe { PostMessageW(window, THEME_PACK_FINISHED, 0, 0) };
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
                && desktop.page == Page::Theme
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
            let (opacity, appearance_theme) = appearance::load();
            let dark = appearance_theme.dark();
            *slot.borrow_mut() = Some(Desktop {
                build,
                page: Page::Home,
                collapsed: false,
                opacity,
                appearance_theme,
                dark,
                sidebar_palette: SidebarPalette::read(dark),
                appearance_error: None,
                clock: None,
                clock_error: None,
                dragging_opacity: false,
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
                live: LiveController::new(build),
                advanced: advanced::Advanced::new(build),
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
        // The callback, instance and static UTF-16 class/name all remain valid.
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
        // Request native Windows 11 rounded corners for the borderless M3 shell.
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
    use super::{Instance, io};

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
