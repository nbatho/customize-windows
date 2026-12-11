//! Native desktop shell. Prototype hooks remain in the laboratory entry point.
mod advanced;
mod appearance;
mod clock;
mod desktop_mode;
mod fast;
mod frame;
mod icons;
mod live;
mod paint;
mod taskbar;
mod theme;
mod wallpaper;

use std::cell::{Cell, RefCell};
use std::io;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::time::{Duration, Instant};

use customize_windows_core::live_wallpaper::Rule;
use customize_windows_core::taskbar::WindowsBuild;
use customize_windows_core::taskbar_settings::{Preset, Setting, Value};
use customize_windows_core::theme::{Setting as ThemeSetting, Value as ThemeValue};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW,
};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_FOCUS, ODS_SELECTED};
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
use paint::{Canvas, Rect, SidebarPalette, Style};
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
pub(super) const LIVE_EVENT: u32 = WM_APP + 12;
pub(super) const LIVE_RECHECK: u32 = WM_APP + 13;
pub(super) const ADVANCED_RECHECK: u32 = WM_APP + 14;
const CLOCK_TIMER_FAILED: u32 = WM_APP + 15;
const WIDTH: i32 = 1180;
const HEIGHT: i32 = 660;
const CAPTION_HEIGHT: i32 = 44;
const SIDEBAR_EXPANDED: i32 = 224;
const SIDEBAR_COLLAPSED: i32 = 64;
const SIDEBAR_INSET: i32 = 8;
const SIDEBAR_TOP: i32 = CAPTION_HEIGHT + 16;
const SIDEBAR_TOGGLE_SIZE: i32 = 32;
const NAV_ROW_TOP: i32 = CAPTION_HEIGHT + 64;
const NAV_ROW_HEIGHT: i32 = 40;
const NAV_ROW_GAP: i32 = 4;
const TRAY_ICON_ID: u32 = 1;
const NIN_KEYSELECT: u32 = NIN_SELECT | 1;
const SLIDER_WIDTH: i32 = 200;
const SLIDER_Y: i32 = 148;
const MIN_OPACITY: u8 = 20;

const NAV: usize = 100;
const START_NOTIFICATIONS: usize = 103;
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
const APPLY_EXPLORER: usize = 122;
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
const FOLLOW_WINDOWS: usize = 139;
const TASKBAR_OPTIONS: [Setting; 6] = [
    Setting::Alignment,
    Setting::Search,
    Setting::Combine,
    Setting::CombineSecondary,
    Setting::Widgets,
    Setting::TaskView,
];
const LAST_TASKBAR_OPTION: usize = TASKBAR_OPTION + TASKBAR_OPTIONS.len() - 1;
const LIVE_NAV: usize = 164;
const LAST_RULE: usize = live::FIRST_RULE + Rule::ALL.len() - 1;
const WIDGETS: usize = 220;
const TOGGLE_CLOCK: usize = 221;
const TOGGLE_DESKTOP_MODE: usize = 222;
const OPEN_START_SETTINGS: usize = 223;
const OPEN_NOTIFICATION_SETTINGS: usize = 224;
const OPEN_EXPLORER: usize = 225;

const NAV_ITEMS: &[(usize, &str, Page)] = &[
    (NAV, "Taskbar", Page::Taskbar),
    (
        advanced::OPEN_ADVANCED,
        "Taskbar nâng cao",
        Page::AdvancedTaskbar,
    ),
    (
        START_NOTIFICATIONS,
        "Start và thông báo",
        Page::StartNotifications,
    ),
    (NAV + 1, "File Explorer", Page::Explorer),
    (WALLPAPER_NAV, "Hình nền", Page::Wallpaper),
    (ICONS_NAV, "Biểu tượng", Page::Icons),
    (THEME_NAV, "Chủ đề Windows", Page::Theme),
    (LIVE_NAV, "Hình nền động", Page::LiveWallpaper),
    (WIDGETS, "Widget desktop", Page::Widgets),
    (NAV + 2, "Chạy nền", Page::Background),
    (APPEARANCE, "Cài đặt", Page::Appearance),
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Page {
    Taskbar,
    AdvancedTaskbar,
    StartNotifications,
    Explorer,
    Wallpaper,
    Icons,
    Theme,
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
    wallpaper: wallpaper::Panel,
    icons: icons::Panel,
    theme: theme::Panel,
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
    Com(i32),
    Shell(u32),
}

fn launch_shell_page(window: HWND, target: &str) -> Result<(), ShellLaunchError> {
    let target = wide(target);
    // SAFETY: COM is opened and balanced on this GUI thread. The target is
    // NUL terminated and ShellExecuteW borrows it and the parent HWND.
    unsafe {
        let flags = (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32;
        let status = CoInitializeEx(null(), flags);
        if status < 0 {
            return Err(ShellLaunchError::Com(status));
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
            Err(ShellLaunchError::Shell(result as u32))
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

enum SettingsLink {
    Start,
    Notifications,
}

impl SettingsLink {
    fn open(self, window: HWND) {
        let policy = read_settings_visibility(HKEY_LOCAL_MACHINE)
            .or_else(|| read_settings_visibility(HKEY_CURRENT_USER));
        if let Err(error) = self.request(policy.as_deref(), |target| {
            launch_shell_page(window, target)
        }) {
            show_shell_error(window, &error);
        }
    }

    fn request(
        self,
        policy: Option<&str>,
        launch: impl FnOnce(&str) -> Result<(), ShellLaunchError>,
    ) -> Result<(), String> {
        let (page, path, target) = match self {
            Self::Start => (
                "Start",
                "Cá nhân hóa > Start",
                "ms-settings:personalization-start",
            ),
            Self::Notifications => (
                "Thông báo",
                "Hệ thống > Thông báo",
                "ms-settings:notifications",
            ),
        };
        if policy.is_some_and(|value| settings_page_hidden(value, target)) {
            return Err(format!(
                "Không thể mở trang {page}. Chính sách Windows đang ẩn mục Cài đặt > {path}."
            ));
        }
        launch(target).map_err(|error| {
            let reason = match error {
                ShellLaunchError::Com(code) => {
                    format!("Không khởi tạo được COM (0x{:08X}).", code as u32)
                }
                ShellLaunchError::Shell(SE_ERR_ACCESSDENIED) => "Windows từ chối truy cập.".into(),
                ShellLaunchError::Shell(
                    SE_ERR_NOASSOC | SE_ERR_ASSOCINCOMPLETE | SE_ERR_FNF | SE_ERR_PNF,
                ) => "Windows không tìm thấy trang hoặc trình mở liên kết Cài đặt.".into(),
                ShellLaunchError::Shell(code) => format!("Windows Shell trả về mã lỗi {code}."),
            };
            format!("Không thể mở trang {page}. {reason}\n\nHãy mở Cài đặt > {path}.")
        })
    }
}

fn read_settings_visibility(root: HKEY) -> Option<String> {
    let read = |data, bytes: &mut u32| {
        // SAFETY: Names are static and NUL terminated. data is null for the
        // size query, or points to a writable buffer with the advertised size.
        unsafe {
            RegGetValueW(
                root,
                w!("Software\\Microsoft\\Windows\\CurrentVersion\\Policies\\Explorer"),
                w!("SettingsPageVisibility"),
                RRF_RT_REG_SZ,
                null_mut(),
                data,
                bytes,
            )
        }
    };
    let mut bytes = 0;
    if read(null_mut(), &mut bytes) != ERROR_SUCCESS {
        return None;
    }
    let mut data = vec![0u16; (bytes as usize).div_ceil(size_of::<u16>())];
    if read(data.as_mut_ptr().cast(), &mut bytes) != ERROR_SUCCESS {
        return None;
    }
    String::from_utf16(data.split(|unit| *unit == 0).next()?).ok()
}

fn settings_page_hidden(policy: &str, target: &str) -> bool {
    let (Some((mode, pages)), Some(identifier)) =
        (policy.split_once(':'), target.strip_prefix("ms-settings:"))
    else {
        return false;
    };
    let listed = pages
        .split(';')
        .any(|page| page.trim().eq_ignore_ascii_case(identifier));
    if mode.trim().eq_ignore_ascii_case("showonly") {
        !listed
    } else if mode.trim().eq_ignore_ascii_case("hide") {
        listed
            || (identifier == "notifications"
                && pages.to_ascii_lowercase().contains("quietmoments"))
    } else {
        false
    }
}

impl Desktop {
    fn busy(&self) -> bool {
        self.taskbar.busy()
            || self.wallpaper.busy()
            || self.icons.busy()
            || self.theme.busy()
            || self.live.active()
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
        self.left(viewport) + 256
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
                if matches!(button.style, Style::Collapse | Style::Nav(_)) {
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

    fn alt_tab_status(&self) -> &'static str {
        if self.switch_event.is_some() {
            "Bật · Thử nghiệm"
        } else if !self.fast.supported() {
            "Bản dựng chưa hỗ trợ"
        } else if self.taskbar.busy() {
            "Đang xử lý…"
        } else if !self.taskbar.auto_hide() {
            "Cần bật và áp dụng tự ẩn Taskbar"
        } else {
            "Tắt · Thử nghiệm"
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
        let right = viewport.width - WIDTH;
        let footer = viewport.height - 46;
        let left = self.left(&viewport);
        let width = viewport.width - 36 - left;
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
            Rect(
                SIDEBAR_INSET,
                SIDEBAR_TOP,
                SIDEBAR_TOGGLE_SIZE,
                SIDEBAR_TOGGLE_SIZE,
            ),
            Style::Collapse,
            true,
        );
        for (index, &(id, label, page)) in NAV_ITEMS.iter().enumerate() {
            add(
                id,
                label,
                Rect(
                    SIDEBAR_INSET,
                    NAV_ROW_TOP + (NAV_ROW_HEIGHT + NAV_ROW_GAP) * index as i32,
                    rail - 2 * SIDEBAR_INSET,
                    NAV_ROW_HEIGHT,
                ),
                Style::Nav(page),
                true,
            );
        }
        add(
            MINIMIZE,
            "Thu nhỏ",
            Rect(1064 + right, 0, 38, 44),
            Style::Caption("−"),
            true,
        );
        add(
            MAXIMIZE,
            "Phóng to hoặc hoàn nguyên cửa sổ",
            Rect(1102 + right, 0, 38, 44),
            Style::Caption("□"),
            true,
        );
        add(
            CLOSE,
            "Đóng cửa sổ",
            Rect(1140 + right, 0, 40, 44),
            Style::Caption("×"),
            true,
        );
        match self.page {
            Page::Taskbar => {
                let half = (width - 12) / 2;
                let presets = !self.taskbar.busy() && !taskbar::PRESET_VERIFIED.is_empty();
                add(
                    COMPACT,
                    "Gọn",
                    Rect(left + 114, 399, 82, 32),
                    Style::Secondary,
                    presets,
                );
                add(
                    WORK,
                    "Làm việc",
                    Rect(left + 204, 399, 104, 32),
                    Style::Secondary,
                    presets,
                );
                add(
                    AUTO_HIDE,
                    taskbar::label(Setting::AutoHide),
                    Rect(left, 118, half, 46),
                    Style::Setting(Setting::AutoHide),
                    self.taskbar.available(Setting::AutoHide),
                );
                add(
                    FAST_REVEAL,
                    self.fast.label(),
                    Rect(left + half + 12, 118, half, 46),
                    Style::FastReveal,
                    !self.taskbar.busy() && self.fast.available(self.auto_hide_selected()),
                );
                add(
                    TRANSPARENCY,
                    taskbar::label(Setting::Transparency),
                    Rect(left, 172, half, 46),
                    Style::Setting(Setting::Transparency),
                    self.taskbar.available(Setting::Transparency),
                );
                add(
                    ALT_TAB,
                    ALT_TAB_LABEL,
                    Rect(left, 280, half, 46),
                    Style::AltTab,
                    self.switch_event.is_some()
                        || (!self.taskbar.busy()
                            && self.fast.supported()
                            && self.taskbar.auto_hide()),
                );
                for (index, setting) in TASKBAR_OPTIONS.into_iter().enumerate() {
                    let (x, y) = match setting {
                        Setting::Alignment => (left, 226),
                        Setting::Combine => (left, 334),
                        _ => {
                            let row = if index == 1 { 1 } else { index - 1 };
                            (left + half + 12, 118 + 54 * row as i32)
                        }
                    };
                    add(
                        TASKBAR_OPTION + index,
                        taskbar::label(setting),
                        Rect(x, y, half, 46),
                        Style::Setting(setting),
                        self.taskbar.available(setting),
                    );
                }
                add(
                    SETTINGS,
                    "Mở cài đặt Windows",
                    Rect(left + width - 162, 399, 156, 32),
                    Style::Quiet,
                    true,
                );
                add(
                    RESTORE,
                    "Khôi phục...",
                    Rect(954 + right, footer, 102, 34),
                    Style::Secondary,
                    true,
                );
                add(
                    APPLY,
                    "Áp dụng",
                    Rect(1065 + right, footer, 79, 34),
                    Style::Primary,
                    self.can_apply(),
                );
            }
            Page::StartNotifications => {
                add(
                    OPEN_START_SETTINGS,
                    "Mở cài đặt Start",
                    Rect(left + 16, 219, 152, 34),
                    Style::Secondary,
                    true,
                );
                add(
                    OPEN_NOTIFICATION_SETTINGS,
                    "Mở cài đặt thông báo",
                    Rect(left + 16, 383, 177, 34),
                    Style::Secondary,
                    true,
                );
            }
            Page::Explorer => {
                add(
                    OPEN_EXPLORER,
                    "Mở File Explorer",
                    Rect(854 + right, footer, 143, 34),
                    Style::Secondary,
                    true,
                );
                add(
                    APPLY_EXPLORER,
                    "Áp dụng preset",
                    Rect(1014 + right, footer, 130, 34),
                    Style::Primary,
                    false,
                );
            }
            Page::AdvancedTaskbar => {
                let editable = self.advanced.can_change_rules(&self.taskbar);
                add(
                    advanced::HOTKEY,
                    "Phím tắt bật/tắt tự ẩn",
                    Rect(left, 142, 214, 38),
                    Style::Choice(self.advanced.hotkey()),
                    self.advanced.supported,
                );
                for (id, rule, label, x) in [
                    (
                        advanced::MAXIMIZED,
                        advanced::Rule::Maximized,
                        "Ẩn khi cửa sổ phóng to",
                        left,
                    ),
                    (
                        advanced::FULLSCREEN,
                        advanced::Rule::Fullscreen,
                        "Tự ẩn khi toàn màn hình",
                        left + 238,
                    ),
                ] {
                    add(
                        id,
                        label,
                        Rect(x, 240, 225, 38),
                        Style::Choice(self.advanced.rule(rule)),
                        editable,
                    );
                }
                add(
                    advanced::OPEN_BASIC,
                    "Về Taskbar",
                    Rect(left, footer, 105, 34),
                    Style::Secondary,
                    true,
                );
                add(
                    advanced::TEMPORARY_RESTORE,
                    "Khôi phục tự ẩn tạm thời",
                    Rect(953 + right, footer, 191, 34),
                    Style::Secondary,
                    self.can_restore_temporary_auto_hide(),
                );
            }
            Page::Widgets => {
                add(
                    TOGGLE_CLOCK,
                    if self.clock.is_some() {
                        "Tắt đồng hồ"
                    } else {
                        "Bật đồng hồ"
                    },
                    Rect(left + 16, 211, 132, 36),
                    Style::Secondary,
                    self.clock_available(),
                );
            }
            Page::Restore => {
                add(
                    BACK,
                    "Về Taskbar",
                    Rect(904 + right, footer, 100, 34),
                    Style::Secondary,
                    true,
                );
                add(
                    RESTORE_SETTINGS,
                    "Khôi phục",
                    Rect(1013 + right, footer, 131, 34),
                    Style::Primary,
                    self.can_restore(),
                );
            }
            Page::Wallpaper => {
                let panel = &self.wallpaper;
                let com = panel.com_available();
                let slide = com && panel.slide().is_some();
                for (id, label, rect, enabled) in [
                    (
                        wallpaper::MONITOR,
                        "Chọn màn hình",
                        Rect(left, 136, 158, 34),
                        com && panel
                            .view
                            .as_ref()
                            .is_some_and(|view| view.monitors.len() > 1),
                    ),
                    (
                        wallpaper::PICTURE,
                        "Chọn ảnh…",
                        Rect(left, 192, 158, 34),
                        panel.enabled(),
                    ),
                    (
                        wallpaper::FOLDER,
                        "Chọn thư mục…",
                        Rect(left + 170, 192, 160, 34),
                        com,
                    ),
                    (
                        wallpaper::POSITION,
                        "Kiểu khớp ảnh",
                        Rect(left, 298, 158, 34),
                        com,
                    ),
                    (wallpaper::COLOR, "Màu nền…", Rect(left, 354, 158, 34), com),
                    (
                        wallpaper::INTERVAL,
                        "Chu kỳ trình chiếu",
                        Rect(left, 410, 158, 34),
                        slide,
                    ),
                    (
                        wallpaper::SHUFFLE,
                        "Đổi thứ tự ảnh",
                        Rect(left, 466, 158, 34),
                        slide,
                    ),
                ] {
                    add(id, label, rect, Style::Secondary, enabled);
                }
                add(
                    wallpaper::REFRESH,
                    "Làm mới",
                    Rect(left, footer, 92, 34),
                    Style::Quiet,
                    panel.supported && !panel.busy(),
                );
                if !panel.status.is_empty() {
                    add(
                        wallpaper::DETAILS,
                        "Chi tiết",
                        Rect(left + 104, footer, 78, 34),
                        Style::Secondary,
                        true,
                    );
                }
                add(
                    wallpaper::RESTORE,
                    "Khôi phục",
                    Rect(921 + right, footer, 112, 34),
                    Style::Secondary,
                    panel.restore_available() && !self.live.active(),
                );
                add(
                    wallpaper::APPLY,
                    "Áp dụng",
                    Rect(1044 + right, footer, 100, 34),
                    Style::Primary,
                    panel.enabled() && !panel.changes.is_empty() && !self.live.active(),
                );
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
                for (id, label, rect, available) in [
                    (
                        icons::SHORTCUT,
                        "Chọn shortcut…",
                        Rect(left, 131, 142, 34),
                        enabled,
                    ),
                    (
                        icons::FOLDER,
                        "Chọn thư mục…",
                        Rect(left + 152, 131, 142, 34),
                        enabled,
                    ),
                    (
                        icons::SAVED,
                        "Mục đã lưu",
                        Rect(left + 304, 131, 104, 34),
                        enabled && !panel.rows.is_empty(),
                    ),
                    (
                        icons::CHOOSE,
                        "Chọn tệp ICO…",
                        Rect(left, 258, 142, 34),
                        enabled,
                    ),
                    (
                        icons::IMPORT,
                        "Nhập bộ ICO…",
                        Rect(left + 152, 258, 142, 34),
                        enabled,
                    ),
                    (
                        icons::LIBRARY,
                        "Bộ ICO đã nhập",
                        Rect(left + 304, 258, 134, 34),
                        enabled && !panel.imported.is_empty(),
                    ),
                    (
                        icons::REFRESH,
                        "Làm mới biểu tượng",
                        Rect(left, 378, 158, 34),
                        enabled && selected,
                    ),
                    (
                        icons::REAPPLY,
                        "Áp dụng lại",
                        Rect(left + 168, 378, 112, 34),
                        enabled && reapply,
                    ),
                    (
                        icons::RESTORE_ALL,
                        "Khôi phục tất cả",
                        Rect(left + 290, 378, 148, 34),
                        enabled && !panel.rows.is_empty(),
                    ),
                    (
                        icons::LIST_REFRESH,
                        "Làm mới danh sách",
                        Rect(left, footer, 146, 34),
                        enabled,
                    ),
                    (
                        icons::DETAILS,
                        "Chi tiết",
                        Rect(left + 156, footer, 80, 34),
                        enabled && !panel.detail.is_empty(),
                    ),
                    (
                        icons::RESTORE,
                        "Khôi phục",
                        Rect(921 + right, footer, 112, 34),
                        enabled && restore,
                    ),
                ] {
                    add(id, label, rect, Style::Secondary, available);
                }
                add(
                    icons::APPLY,
                    "Áp dụng",
                    Rect(1044 + right, footer, 100, 34),
                    Style::Primary,
                    enabled && apply && selected && panel.icon.is_some(),
                );
            }
            Page::Theme => {
                let panel = &self.theme;
                for (setting, y, light, dark, restore) in [
                    (
                        ThemeSetting::Apps,
                        178,
                        theme::APPS_LIGHT,
                        theme::APPS_DARK,
                        theme::APPS_RESTORE,
                    ),
                    (
                        ThemeSetting::System,
                        296,
                        theme::SYSTEM_LIGHT,
                        theme::SYSTEM_DARK,
                        theme::SYSTEM_RESTORE,
                    ),
                ] {
                    let current = panel.current(setting);
                    let editable = panel.editable(setting);
                    for (id, label, x, value) in
                        [(light, "Sáng", left + 14, 1), (dark, "Tối", left + 122, 0)]
                    {
                        let selected = current == Some(ThemeValue::Mode(Some(value)));
                        add(
                            id,
                            label,
                            Rect(x, y, 98, 34),
                            Style::Choice(selected),
                            editable
                                && (!selected || panel.row(setting).is_some_and(|row| row.pending)),
                        );
                    }
                    add(
                        restore,
                        "Khôi phục",
                        Rect(left + 252, y, 112, 34),
                        Style::Secondary,
                        editable && panel.row(setting).is_some_and(|row| row.restore),
                    );
                }
                let color = panel.editable(ThemeSetting::Accent);
                add(
                    theme::COLOR,
                    "Chọn màu…",
                    Rect(left + 14, 432, 104, 34),
                    Style::Secondary,
                    color,
                );
                add(
                    theme::COLOR_APPLY,
                    "Áp dụng",
                    Rect(left + 128, 432, 104, 34),
                    Style::Primary,
                    panel.applies_color(),
                );
                add(
                    theme::COLOR_RESTORE,
                    "Khôi phục",
                    Rect(left + 252, 432, 112, 34),
                    Style::Secondary,
                    color
                        && panel
                            .row(ThemeSetting::Accent)
                            .is_some_and(|row| row.restore),
                );
                add(
                    theme::REFRESH,
                    "Làm mới",
                    Rect(left, footer, 98, 34),
                    Style::Quiet,
                    panel.supported && !panel.busy(),
                );
                add(
                    theme::SETTINGS,
                    "Mở cài đặt Windows",
                    Rect(left + 116, footer, 160, 34),
                    Style::Secondary,
                    !panel.busy(),
                );
                if panel.has_details() {
                    add(
                        theme::DETAILS,
                        "Chi tiết",
                        Rect(left + 288, footer, 82, 34),
                        Style::Secondary,
                        !panel.busy(),
                    );
                }
            }
            Page::LiveWallpaper => {
                let live = &self.live;
                let editable = live.supported && !live.active() && !live.stale;
                add(
                    live::FILE,
                    "Chọn video hoặc GIF…",
                    Rect(left, 130, 165, 34),
                    Style::Secondary,
                    editable,
                );
                add(
                    live::FOLDER,
                    "Chọn thư mục ảnh…",
                    Rect(left + 176, 130, 158, 34),
                    Style::Secondary,
                    editable,
                );
                for (index, rule) in Rule::ALL.into_iter().enumerate() {
                    let column = (index % 2) as i32;
                    let y = 251 + (index / 2) as i32 * 49;
                    let half = (width - 12) / 2;
                    add(
                        live::FIRST_RULE + rule as usize,
                        rule.label(),
                        Rect(left + column * (half + 12), y, half, 39),
                        Style::Choice(live.rules.enabled(rule)),
                        live.supported && !live.stale,
                    );
                }
                add(
                    live::SETTINGS,
                    "Hình nền tĩnh của Windows",
                    Rect(left, footer, 194, 34),
                    Style::Quiet,
                    true,
                );
                if live.stale {
                    add(
                        live::RECOVER,
                        "Dọn mốc phiên trước",
                        Rect(965 + right, footer, 179, 34),
                        Style::Primary,
                        !live.active(),
                    );
                } else {
                    add(
                        live::STOP,
                        "Tắt",
                        Rect(956 + right, footer, 76, 34),
                        Style::Secondary,
                        live.active(),
                    );
                    add(
                        live::START,
                        "Bật thử nghiệm",
                        Rect(1042 + right, footer, 102, 34),
                        Style::Primary,
                        editable && live.source.is_some() && !self.wallpaper.busy(),
                    );
                }
            }
            Page::Background => {
                add(
                    EXIT,
                    "Thoát",
                    Rect(966 + right, footer, 64, 34),
                    Style::Secondary,
                    true,
                );
                add(
                    HIDE,
                    "Thu về khay",
                    Rect(1039 + right, footer, 105, 34),
                    Style::Primary,
                    self.tray,
                );
            }
            Page::Appearance => {
                let slider = self.slider_x(&viewport);
                add(
                    OPACITY_DOWN,
                    "Giảm độ mờ",
                    Rect(slider - 38, SLIDER_Y - 12, 30, 28),
                    Style::Caption("−"),
                    true,
                );
                add(
                    OPACITY_UP,
                    "Tăng độ mờ",
                    Rect(slider + SLIDER_WIDTH + 12, SLIDER_Y - 12, 30, 28),
                    Style::Caption("+"),
                    true,
                );
                add(
                    LIGHT,
                    "Sáng",
                    Rect(left + 15, 246, 108, 36),
                    Style::Choice(self.appearance_theme == appearance::Theme::Light),
                    true,
                );
                add(
                    DARK,
                    "Tối",
                    Rect(left + 133, 246, 108, 36),
                    Style::Choice(self.appearance_theme == appearance::Theme::Dark),
                    true,
                );
                add(
                    FOLLOW_WINDOWS,
                    "Theo Windows",
                    Rect(left + 251, 246, 178, 36),
                    Style::Choice(self.appearance_theme == appearance::Theme::Windows),
                    true,
                );
            }
        }
        if matches!(
            self.page,
            Page::Taskbar | Page::Restore | Page::AdvancedTaskbar
        ) && !self.taskbar.details.is_empty()
        {
            add(
                DETAILS,
                "Chi tiết",
                Rect(824 + right, footer, 72, 34),
                Style::Secondary,
                true,
            );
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
            let focused_id = if self.collapsed {
                SIDEBAR
            } else {
                NAV_ITEMS
                    .iter()
                    .find(|(_, _, candidate)| *candidate == page.sidebar_page())
                    .map_or(SIDEBAR, |(id, _, _)| *id)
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
        if let Some((_, _, page)) = NAV_ITEMS.iter().find(|(item, _, _)| *item == id) {
            self.navigate(window, *page);
            return;
        }
        match id {
            id if self.page == Page::Wallpaper && wallpaper::COMMANDS.contains(&id) => {
                if self.live.active() && matches!(id, wallpaper::APPLY | wallpaper::RESTORE) {
                    return;
                }
                if let Some(button) = self.buttons.iter().find(|button| button.id == id) {
                    self.wallpaper.command(window, button.window, id);
                    self.layout(window);
                }
            }
            id if self.page == Page::Icons && icons::COMMANDS.contains(&id) => {
                if let Some(button) = self.buttons.iter().find(|button| button.id == id) {
                    self.icons.command(window, button.window, id);
                    self.layout(window);
                }
            }
            id if self.page == Page::Theme && theme::COMMANDS.contains(&id) => {
                self.theme.command(window, id);
                self.layout(window);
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
                    live::START if !self.wallpaper.busy() && !self.exit_after_operation => {
                        self.live.start(window);
                    }
                    live::STOP => self.live.stop(window, "Đã tắt hình nền động."),
                    live::RECOVER => self.live.recover(),
                    live::SETTINGS => {
                        if let Err(error) = live::open_settings(window) {
                            self.live.message = error.to_string();
                        }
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
            TASKBAR_OPTION..=LAST_TASKBAR_OPTION if self.page == Page::Taskbar => {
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
            SETTINGS => open_shell_page(
                window,
                "ms-settings:taskbar",
                "Không thể mở trang Taskbar trong Windows Settings.",
            ),
            OPEN_START_SETTINGS | OPEN_NOTIFICATION_SETTINGS
                if self.page == Page::StartNotifications =>
            {
                let link = if id == OPEN_START_SETTINGS {
                    SettingsLink::Start
                } else {
                    SettingsLink::Notifications
                };
                link.open(window);
            }
            OPEN_EXPLORER if self.page == Page::Explorer => open_shell_page(
                window,
                "shell:MyComputerFolder",
                "Không thể mở File Explorer. Hãy thử mở bằng Windows+E.",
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
            AppendMenuW(menu, MF_STRING | MF_GRAYED, 0, w!("Tắt preset Explorer"));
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
                if desktop.page == Page::Theme && visible && desktop.theme.refresh(window) {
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
                    item.itemState & ODS_FOCUS != 0,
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
                page: Page::Taskbar,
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
                wallpaper: wallpaper::Panel::new(super::wallpaper::supported(build)),
                icons: icons::Panel::new(super::icons::supported(build)),
                theme: theme::Panel::new(super::theme::supported(build)),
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
    use super::{
        Instance, SE_ERR_ACCESSDENIED, SE_ERR_NOASSOC, SettingsLink, ShellLaunchError, io,
    };

    #[test]
    fn start_link_reports_denial_and_notifications_can_still_open() {
        let error = SettingsLink::Start
            .request(None, |target| {
                assert_eq!(target, "ms-settings:personalization-start");
                Err(ShellLaunchError::Shell(SE_ERR_ACCESSDENIED))
            })
            .unwrap_err();
        assert!(error.contains("Windows từ chối truy cập."));
        assert!(error.contains("Cài đặt > Cá nhân hóa > Start"));
        assert!(
            SettingsLink::Notifications
                .request(None, |target| {
                    assert_eq!(target, "ms-settings:notifications");
                    Ok(())
                })
                .is_ok()
        );
    }

    #[test]
    fn notifications_link_reports_missing_handler_and_start_can_still_open() {
        let error = SettingsLink::Notifications
            .request(None, |target| {
                assert_eq!(target, "ms-settings:notifications");
                Err(ShellLaunchError::Shell(SE_ERR_NOASSOC))
            })
            .unwrap_err();
        assert!(error.contains("Windows không tìm thấy trang hoặc trình mở liên kết Cài đặt."));
        assert!(error.contains("Cài đặt > Hệ thống > Thông báo"));
        assert!(
            SettingsLink::Start
                .request(None, |target| {
                    assert_eq!(target, "ms-settings:personalization-start");
                    Ok(())
                })
                .is_ok()
        );
    }

    #[test]
    fn settings_visibility_blocks_only_the_hidden_link_before_shell_launch() {
        for policy in ["Hide:Personalization-Start", "showonly:notifications"] {
            let message = SettingsLink::Start
                .request(Some(policy), |_| {
                    panic!("Windows would redirect to Settings Home")
                })
                .unwrap_err();
            assert!(
                message.contains("Chính sách Windows đang ẩn mục Cài đặt > Cá nhân hóa > Start")
            );
            assert!(
                SettingsLink::Notifications
                    .request(Some(policy), |_| Ok(()))
                    .is_ok()
            );
        }
        for policy in ["hide:notifications", "hide:quietmomentsgame"] {
            let message = SettingsLink::Notifications
                .request(Some(policy), |_| {
                    panic!("Windows would redirect to Settings Home")
                })
                .unwrap_err();
            assert!(
                message.contains("Chính sách Windows đang ẩn mục Cài đặt > Hệ thống > Thông báo")
            );
            assert!(
                SettingsLink::Start
                    .request(Some(policy), |_| Ok(()))
                    .is_ok()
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
