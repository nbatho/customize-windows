//! Optional AppBar and audio flyout. Resources are created on the first tray toggle.
mod audio;
mod media;
mod palette;

use std::cell::{Cell, RefCell};
use std::io;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::sync::mpsc::{self, Receiver, Sender};

use customize_windows_core::taskbar::WindowsBuild;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Globalization::{GetDateFormatEx, GetTimeFormatEx, TIME_NOSECONDS};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{
    DRAWITEMSTRUCT, EM_SETCUEBANNER, EM_SETLIMITTEXT, ODS_DISABLED, ODS_FOCUS, ODS_SELECTED,
    WM_MOUSELEAVE,
};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    EnableWindow, SetFocus, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_ESCAPE, VK_RETURN,
};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use self::audio::{Change, Volume};
use self::media::{Action, Track};
use self::palette::Palette;
use super::open_shell_page;
use super::paint::{Canvas, Rect};

const BAR_CLASS: *const u16 = w!("CustomizeWindows.TopBar");
const PANEL_CLASS: *const u16 = w!("CustomizeWindows.SoundPanel");
macro_rules! figma_icon {
    ($name:literal) => {
        include_bytes!(concat!("../../../assets/desktop/figma/", $name, ".bgra"))
    };
}
const APPBAR: u32 = WM_APP + 1;
const REFLOW: u32 = WM_APP + 2;
const PALETTE_CHANGED: u32 = WM_APP + 3;
const CLOCK: usize = 1;
const AUDIO_REFRESH: usize = 2;
const COLLECT: usize = 3;
const BAR_HEIGHT: i32 = 48;
const BAR_PADDING: i32 = 16;
const ISLAND_HEIGHT: i32 = 40;
const BUTTON_HEIGHT: i32 = 30;
const ISLAND_INSET: i32 = 8;
const ISLAND_BUTTON_Y: i32 = (BAR_HEIGHT - BUTTON_HEIGHT) / 2;
const BRAND_MARK_SIZE: i32 = 24;
const LEFT_ISLAND_WIDTH: i32 = 80;
const CENTER_ISLAND_WIDTH: i32 = 84;
const CLOCK_WIDTH: i32 = 144;
const STATUS_BUTTONS_WIDTH: i32 = 64;
const STATUS_ICON_STEP: i32 = 34;
const STATUS_DIVIDER_GAP: i32 = 9;
const SYSTEM_SHORTCUTS_WIDTH: i32 = 3 * STATUS_ICON_STEP + 2 * STATUS_DIVIDER_GAP;
const RIGHT_ISLAND_WIDTH: i32 = 2 * ISLAND_INSET + CLOCK_WIDTH + STATUS_BUTTONS_WIDTH;
const PANEL_WIDTH: i32 = 419;
const PANEL_PADDING: i32 = 20;
const PANEL_RADIUS: i32 = 28;
const SEARCH_RADIUS: i32 = 16;
const GROUP_GAP: i32 = 12;
const CHIP_GAP: i32 = 8;
const BUTTON_ICON_SIZE: i32 = 16;
const BUTTON_ICON_GAP: i32 = 6;
const TILE_WIDTH: i32 = 121;
const TILE_HEIGHT: i32 = 66;
const TILE_RADIUS: i32 = 16;
const CONNECTIONS_Y: i32 = 62;
const DISPLAY_Y: i32 = CONNECTIONS_Y + TILE_HEIGHT + GROUP_GAP;
const METER_HEIGHT: i32 = 6;
const VOLUME_STEP_WIDTH: i32 = 74;
const VOLUME_ROW_Y: i32 = DISPLAY_Y + TILE_HEIGHT + GROUP_GAP;
const VOLUME_BUTTONS_Y: i32 = VOLUME_ROW_Y + 24;
const MEDIA_Y: i32 = VOLUME_BUTTONS_Y + BUTTON_HEIGHT + GROUP_GAP;
const MEDIA_HEIGHT: i32 = 44;
const MEDIA_SIDE_BUTTON: i32 = 36;
const PANEL_HEIGHT: i32 = MEDIA_Y + MEDIA_HEIGHT + PANEL_PADDING;
const SEARCH_PANEL_WIDTH: i32 = 440;
const SEARCH_PANEL_HEIGHT: i32 = 147;
const SEARCH_Y: i32 = 56;
const SEARCH_WIDTH: i32 = 264;
const SEARCH_ACTIONS_Y: i32 = SEARCH_Y + BUTTON_HEIGHT + GROUP_GAP;
const SOUND: i32 = 100;
const DOWN: i32 = 101;
const UP: i32 = 102;
const MUTE: i32 = 103;
const PREVIOUS: i32 = 104;
const PLAY: i32 = 105;
const NEXT: i32 = 106;
const APPS: i32 = 107;
const FILES: i32 = 108;
const WIFI: i32 = 109;
const BLUETOOTH: i32 = 110;
const VPN: i32 = 111;
const DISPLAY: i32 = 112;
const NIGHT_LIGHT: i32 = 113;
const POWER: i32 = 114;
const NOTIFICATIONS: i32 = 115;
const FIND: i32 = 116;
const QUERY: i32 = 117;
const SUBMIT_QUERY: i32 = 118;
const QUERY_HINT: &str = "Nhập tên hoặc nội dung tệp…";
const BAR_APPS: i32 = 119;
const BAR_FILES: i32 = 120;
const BAR_WIFI: i32 = 121;
const BAR_VOLUME: i32 = 122;
const BAR_POWER: i32 = 123;
const SEARCH_LINKS: [(i32, *const u16, &str); 2] = [
    (APPS, w!("Ứng dụng"), "shell:AppsFolder"),
    (FILES, w!("Tài liệu"), "shell:Personal"),
];
const PANEL_LINKS: [(i32, *const u16, &str); 6] = [
    (WIFI, w!("Wi-Fi"), "ms-settings:network-wifi"),
    (BLUETOOTH, w!("Bluetooth"), "ms-settings:bluetooth"),
    (VPN, w!("VPN"), "ms-settings:network-vpn"),
    (NIGHT_LIGHT, w!("Ánh sáng đêm"), "ms-settings:nightlight"),
    (POWER, w!("Tiết kiệm pin"), "ms-settings:powersleep"),
    (DISPLAY, w!("Chiếu"), "ms-settings:display"),
];

thread_local! {
    static HOT_BUTTON: Cell<HWND> = const { Cell::new(null_mut()) };
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

enum Request {
    Palette,
    Media(Option<Action>),
}

enum Response {
    Palette(Palette),
    Media(io::Result<Option<Track>>, bool),
}

fn worker(requests: Receiver<Request>, responses: Sender<Response>) {
    let mut cache = palette::Cache::default();
    let mut apartment = None;
    let mut player = None;
    while let Ok(request) = requests.recv() {
        let response = match request {
            Request::Palette => Response::Palette(cache.read()),
            Request::Media(action) => {
                let result = (|| {
                    if apartment.is_none() {
                        apartment = Some(media::Apartment::open()?);
                    }
                    if player.is_none() {
                        player = Some(media::Player::open()?);
                    }
                    player.as_ref().expect("initialized player").read(action)
                })();
                Response::Media(result, action.is_some())
            }
        };
        if responses.send(response).is_err() {
            break;
        }
    }
}

pub(super) struct Mode(HWND);

impl Mode {
    pub(super) fn supported(build: Option<WindowsBuild>) -> bool {
        build.is_some_and(|build| matches!(build.build, 26200 | 26300))
            && crate::windows::native_x64().unwrap_or(false)
    }

    pub(super) fn start() -> io::Result<Self> {
        let (requests, input) = mpsc::channel();
        let (output, responses) = mpsc::channel();
        // SAFETY: Module handle, class name and wndproc have process lifetime.
        let (bar, panel) = unsafe {
            let instance = GetModuleHandleW(null());
            register(instance, BAR_CLASS, 0)?;
            register(instance, PANEL_CLASS, CS_DROPSHADOW)?;
            let bar = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_CONTROLPARENT,
                BAR_CLASS,
                w!("CustomizeWindows · Desktop"),
                WS_POPUP | WS_CLIPCHILDREN,
                0,
                0,
                1,
                1,
                null_mut(),
                null_mut(),
                instance,
                null(),
            );
            if bar.is_null() {
                return Err(io::Error::last_os_error());
            }
            let panel = CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_CONTROLPARENT,
                PANEL_CLASS,
                w!("Điều khiển nhanh"),
                WS_POPUP | WS_CLIPCHILDREN,
                0,
                0,
                1,
                1,
                bar,
                null_mut(),
                instance,
                null(),
            );
            if panel.is_null() {
                let error = io::Error::last_os_error();
                DestroyWindow(bar);
                return Err(error);
            }
            (bar, panel)
        };
        let mode = Self(bar);
        let mut state = State {
            bar,
            panel,
            registered: false,
            docked: None,
            bar_layout: BarLayout::default(),
            fullscreen: false,
            requests,
            responses,
            palette: Palette::fallback(),
            palette_pending: false,
            palette_dirty: false,
            media_pending: false,
            command_pending: false,
            search_open: false,
            volume: None,
            track: None,
            media_status: "Đang tìm trình phát…",
            volume_error: false,
            time: time_text(),
            clock_ticks: 0,
        };
        state.create_controls()?;
        state.register()?;
        state.dock()?;
        std::thread::Builder::new()
            .name("desktop-mode".into())
            .spawn(move || worker(input, output))?;
        state.request_palette();
        // SAFETY: The bar is owned by this GUI thread and its clock timer is scoped to it.
        if unsafe { SetTimer(bar, CLOCK, 5_000, None) } == 0 {
            return Err(io::Error::last_os_error());
        }
        STATE.with(|slot| slot.replace(Some(state)));
        // SAFETY: The window and state are ready for dispatch. Leave the current app focused.
        unsafe { ShowWindow(bar, SW_SHOWNOACTIVATE) };
        Ok(mode)
    }

    pub(super) fn refresh_palette(&self) {
        // SAFETY: Queue a refresh after the owner finishes handling its current message.
        unsafe { PostMessageW(self.0, PALETTE_CHANGED, 0, 0) };
    }

    pub(super) fn shell_restart(&self) -> bool {
        STATE.with(|slot| {
            slot.borrow_mut().as_mut().is_some_and(|state| {
                state.unregister();
                state.register().and_then(|()| state.dock()).is_ok()
            })
        })
    }
}

impl Drop for Mode {
    fn drop(&mut self) {
        // Drop the registration and worker sender before destroying the HWND.
        STATE.with(|slot| drop(slot.take()));
        // SAFETY: The bar and owned popup were created on this GUI thread.
        unsafe { DestroyWindow(self.0) };
    }
}

pub(super) fn dialog_message(message: &MSG) -> bool {
    // Copy the HWNDs first. IsDialogMessage may dispatch synchronously.
    let windows = STATE.with(|slot| slot.borrow().as_ref().map(|state| (state.bar, state.panel)));
    // SAFETY: The window belongs to the current thread. The MSG came from GetMessageW.
    windows.is_some_and(|(bar, panel)| unsafe {
        if message.hwnd == panel || IsChild(panel, message.hwnd) != 0 {
            if message.message == WM_KEYDOWN && message.wParam == usize::from(VK_ESCAPE) {
                PostMessageW(panel, WM_CLOSE, 0, 0) != 0
            } else if message.message == WM_KEYDOWN
                && message.wParam == usize::from(VK_RETURN)
                && message.hwnd == GetDlgItem(panel, QUERY)
            {
                PostMessageW(panel, WM_COMMAND, SUBMIT_QUERY as WPARAM, 0) != 0
            } else {
                IsDialogMessageW(panel, message) != 0
            }
        } else {
            (message.hwnd == bar || IsChild(bar, message.hwnd) != 0)
                && IsDialogMessageW(bar, message) != 0
        }
    })
}

fn register(instance: HINSTANCE, name: *const u16, style: u32) -> io::Result<()> {
    let class = WNDCLASSW {
        style,
        lpfnWndProc: Some(window_proc),
        hInstance: instance,
        // SAFETY: IDC_ARROW names a shared system cursor.
        hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
        lpszClassName: name,
        ..WNDCLASSW::default()
    };
    // SAFETY: The supplied class and callback meet the Win32 ABI and share the module lifetime.
    if unsafe { RegisterClassW(&class) } == 0
        && unsafe { GetLastError() } != ERROR_CLASS_ALREADY_EXISTS
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

struct State {
    bar: HWND,
    panel: HWND,
    registered: bool,
    docked: Option<RECT>,
    bar_layout: BarLayout,
    fullscreen: bool,
    requests: Sender<Request>,
    responses: Receiver<Response>,
    palette: Palette,
    palette_pending: bool,
    palette_dirty: bool,
    media_pending: bool,
    command_pending: bool,
    search_open: bool,
    volume: Option<Volume>,
    track: Option<Track>,
    media_status: &'static str,
    volume_error: bool,
    time: String,
    clock_ticks: u8,
}

#[derive(Default)]
struct BarLayout {
    left: Option<RECT>,
    center: Option<RECT>,
    right: RECT,
    system_shortcuts: bool,
}

impl BarLayout {
    fn new(window: HWND, width: i32, height: i32) -> Self {
        let px = |units| scale(window, units);
        let padding = px(BAR_PADDING);
        let top = (height - px(ISLAND_HEIGHT)) / 2;
        let island = |left, right| RECT {
            left,
            right,
            top,
            bottom: height - top,
        };
        let right_edge = width - padding;
        let system_shortcuts = width >= px(840);
        let right_width = RIGHT_ISLAND_WIDTH
            + if system_shortcuts {
                SYSTEM_SHORTCUTS_WIDTH
            } else {
                0
            };
        let right_start = (right_edge - px(right_width)).max(padding);
        let center_start = (width - px(CENTER_ISLAND_WIDTH)) / 2;
        let center_end = center_start + px(CENTER_ISLAND_WIDTH);
        let left_end = padding + px(LEFT_ISLAND_WIDTH);
        Self {
            left: (left_end + px(CHIP_GAP) <= right_start).then(|| island(padding, left_end)),
            center: (center_start >= left_end + px(CHIP_GAP)
                && center_end + px(CHIP_GAP) <= right_start)
                .then(|| island(center_start, center_end)),
            right: island(right_start, right_edge),
            system_shortcuts,
        }
    }

    fn islands(&self) -> impl Iterator<Item = RECT> {
        [self.left, self.center, Some(self.right)]
            .into_iter()
            .flatten()
    }
}

fn set_bar_region(window: HWND, layout: &BarLayout) -> io::Result<()> {
    // SAFETY: All regions are owned by this GUI thread and use AppBar client
    // coordinates. SetWindowRgn takes ownership only when it succeeds.
    unsafe {
        let combined = CreateRectRgn(0, 0, 0, 0);
        if combined.is_null() {
            return Err(io::Error::last_os_error());
        }
        for rect in layout.islands() {
            let diameter = (rect.bottom - rect.top).min(rect.right - rect.left);
            let part = CreateRoundRectRgn(
                rect.left,
                rect.top,
                rect.right,
                rect.bottom,
                diameter,
                diameter,
            );
            if part.is_null() {
                DeleteObject(combined);
                return Err(io::Error::last_os_error());
            }
            let result = CombineRgn(combined, combined, part, RGN_OR);
            DeleteObject(part);
            if result == 0 {
                DeleteObject(combined);
                return Err(io::Error::other(
                    "Windows không tạo được đường viền thanh desktop.",
                ));
            }
        }
        if SetWindowRgn(window, combined, 1) == 0 {
            let error = io::Error::last_os_error();
            DeleteObject(combined);
            return Err(error);
        }
    }
    Ok(())
}

impl Drop for State {
    fn drop(&mut self) {
        self.unregister();
    }
}

impl State {
    fn appbar(&self) -> APPBARDATA {
        APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: self.bar,
            uCallbackMessage: APPBAR,
            uEdge: ABE_TOP,
            ..APPBARDATA::default()
        }
    }

    fn register(&mut self) -> io::Result<()> {
        // SAFETY: The correctly sized descriptor points to this thread's live AppBar.
        if unsafe { SHAppBarMessage(ABM_NEW, &mut self.appbar()) } == 0 {
            return Err(io::Error::other(
                "Windows không đăng ký được thanh desktop.",
            ));
        }
        self.registered = true;
        Ok(())
    }

    fn unregister(&mut self) {
        if self.registered {
            // SAFETY: Withdraw this specific HWND's registration before destruction.
            unsafe { SHAppBarMessage(ABM_REMOVE, &mut self.appbar()) };
            self.registered = false;
        }
        self.docked = None;
    }

    fn dock(&mut self) -> io::Result<()> {
        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..MONITORINFO::default()
        };
        let mut data = self.appbar();
        // SAFETY: The point is in desktop coordinates (the primary screen contains 0,0);
        // monitor and AppBar structures are sized and live for the shell calls.
        unsafe {
            let primary = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
            if GetMonitorInfoW(primary, &mut monitor) == 0 {
                return Err(io::Error::last_os_error());
            }
            let height = scale(self.bar, BAR_HEIGHT);
            data.rc = monitor.rcMonitor;
            data.rc.bottom = data.rc.top + height;
            SHAppBarMessage(ABM_QUERYPOS, &mut data);
            data.rc.bottom = data.rc.top + height;
            if self
                .docked
                .is_some_and(|rect| EqualRect(&rect, &data.rc) != 0)
            {
                return Ok(());
            }
            if data.rc.right <= data.rc.left
                || data.rc.bottom > monitor.rcMonitor.bottom
                || SHAppBarMessage(ABM_SETPOS, &mut data) == 0
            {
                return Err(io::Error::other(
                    "Windows không cấp được vị trí cho thanh desktop.",
                ));
            }
            let rect = data.rc;
            if SetWindowPos(
                self.bar,
                null_mut(),
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            let mut actual = RECT::default();
            if GetWindowRect(self.bar, &mut actual) == 0 || EqualRect(&actual, &rect) == 0 {
                return Err(io::Error::other(
                    "Không xác minh được vị trí thanh desktop.",
                ));
            }
            let width = data.rc.right - data.rc.left;
            let layout = BarLayout::new(self.bar, width, height);
            set_bar_region(self.bar, &layout)?;
            self.bar_layout = layout;
            self.docked = Some(data.rc);
            self.place_bar_buttons();
            InvalidateRect(self.bar, null(), 0);
            if IsWindowVisible(self.panel) != 0 {
                self.position_panel();
            }
        }
        Ok(())
    }

    fn place_bar_buttons(&self) {
        let px = |units| scale(self.bar, units);
        let layout = &self.bar_layout;
        let left = layout.left.map(|rect| rect.left);
        let center = layout.center.map(|rect| rect.left);
        let right = layout.right.right;
        let first_shortcut = right
            - px(ISLAND_INSET + STATUS_BUTTONS_WIDTH + SYSTEM_SHORTCUTS_WIDTH - STATUS_DIVIDER_GAP);
        for (id, x) in [
            (FIND, left.map(|x| x + px(42))),
            (BAR_FILES, center.map(|x| x + px(ISLAND_INSET))),
            (BAR_APPS, center.map(|x| x + px(46))),
            (BAR_WIFI, layout.system_shortcuts.then_some(first_shortcut)),
            (
                BAR_VOLUME,
                layout
                    .system_shortcuts
                    .then_some(first_shortcut + px(STATUS_ICON_STEP)),
            ),
            (
                BAR_POWER,
                layout
                    .system_shortcuts
                    .then_some(first_shortcut + px(2 * STATUS_ICON_STEP)),
            ),
            (
                NOTIFICATIONS,
                (right - layout.right.left >= px(94))
                    .then(|| right - px(ISLAND_INSET + STATUS_BUTTONS_WIDTH)),
            ),
            (SOUND, Some(right - px(ISLAND_INSET + BUTTON_HEIGHT))),
        ] {
            if let Some(x) = x {
                Self::place(
                    self.bar,
                    id,
                    x,
                    ISLAND_BUTTON_Y,
                    BUTTON_HEIGHT,
                    BUTTON_HEIGHT,
                );
            }
            // SAFETY: The control belongs to this thread's AppBar.
            unsafe {
                ShowWindow(
                    GetDlgItem(self.bar, id),
                    if x.is_some() { SW_SHOWNA } else { SW_HIDE },
                );
            }
        }
    }

    fn create_controls(&self) -> io::Result<()> {
        // SAFETY: Controls are created on the GUI thread and owned by their parent.
        // Each numeric HMENU is a child control ID, not a menu handle.
        let controls = [
            (self.bar, FIND, w!("Tìm kiếm")),
            (self.bar, BAR_FILES, w!("Tài liệu")),
            (self.bar, BAR_APPS, w!("Ứng dụng")),
            (self.bar, BAR_WIFI, w!("Cài đặt Wi-Fi")),
            (self.bar, BAR_VOLUME, w!("Điều khiển âm lượng")),
            (self.bar, BAR_POWER, w!("Cài đặt nguồn")),
            (self.bar, NOTIFICATIONS, w!("Cài đặt thông báo")),
            (self.bar, SOUND, w!("Điều khiển nhanh")),
            (self.panel, SUBMIT_QUERY, w!("Tìm tệp")),
            (self.panel, DOWN, w!("−5%")),
            (self.panel, UP, w!("+5%")),
            (self.panel, MUTE, w!("Tắt tiếng")),
            (self.panel, PREVIOUS, w!("Bài trước")),
            (self.panel, PLAY, w!("Phát / Dừng")),
            (self.panel, NEXT, w!("Bài sau")),
        ];
        let tiles = PANEL_LINKS
            .into_iter()
            .map(|(id, label, _)| (self.panel, id, label));
        let search_links = SEARCH_LINKS
            .into_iter()
            .map(|(id, label, _)| (self.panel, id, label));
        for (parent, id, label) in tiles.chain(controls).chain(search_links) {
            let control = unsafe {
                CreateWindowExW(
                    0,
                    w!("BUTTON"),
                    label,
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW as u32,
                    0,
                    0,
                    1,
                    1,
                    parent,
                    id as HMENU,
                    GetModuleHandleW(null()),
                    null(),
                )
            };
            if control.is_null() {
                return Err(io::Error::last_os_error());
            }
            // SAFETY: The child is live on this thread. The callback is static and
            // removes the subclass during WM_NCDESTROY.
            if unsafe { SetWindowSubclass(control, Some(button_hover), 1, 0) } == 0 {
                return Err(io::Error::other(
                    "Windows không tạo được trạng thái nút desktop.",
                ));
            }
        }
        // SAFETY: The edit control and cue banner are created on the panel's UI thread.
        unsafe {
            let query = CreateWindowExW(
                0,
                w!("EDIT"),
                w!(""),
                WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                0,
                0,
                1,
                1,
                self.panel,
                QUERY as HMENU,
                GetModuleHandleW(null()),
                null(),
            );
            if query.is_null() {
                return Err(io::Error::last_os_error());
            }
            SendMessageW(
                query,
                WM_SETFONT,
                GetStockObject(DEFAULT_GUI_FONT) as WPARAM,
                0,
            );
            let hint: Vec<_> = QUERY_HINT.encode_utf16().chain([0]).collect();
            SendMessageW(query, EM_SETCUEBANNER, 1, hint.as_ptr() as LPARAM);
            SendMessageW(query, EM_SETLIMITTEXT, 512, 0);
            if SetWindowSubclass(query, Some(paint_query_hint), 1, 0) == 0 {
                return Err(io::Error::other(
                    "Windows không tạo được ô tìm kiếm desktop.",
                ));
            }
        }
        Ok(())
    }

    fn place(parent: HWND, id: i32, x: i32, y: i32, width: i32, height: i32) {
        // SAFETY: GetDlgItem looks up the child owned by parent. Sizes use its parent's DPI.
        unsafe {
            MoveWindow(
                GetDlgItem(parent, id),
                x,
                scale(parent, y),
                scale(parent, width),
                scale(parent, height),
                1,
            );
        }
    }

    fn position_panel(&self) {
        let Some(bar) = self.docked else { return };
        let (width, height) = if self.search_open {
            (SEARCH_PANEL_WIDTH, SEARCH_PANEL_HEIGHT)
        } else {
            (PANEL_WIDTH, PANEL_HEIGHT)
        };
        let width = scale(self.bar, width);
        let height = scale(self.bar, height);
        // SAFETY: The popup and controls are owned by this thread.
        unsafe {
            if SetWindowPos(
                self.panel,
                HWND_TOPMOST,
                if self.search_open {
                    bar.left + scale(self.bar, 16)
                } else {
                    bar.right - width - scale(self.bar, BAR_PADDING)
                },
                bar.bottom + scale(self.bar, 12),
                width,
                height,
                SWP_NOACTIVATE,
            ) != 0
            {
                let radius = if self.search_open {
                    SEARCH_RADIUS
                } else {
                    PANEL_RADIUS
                };
                let diameter = scale(self.panel, radius * 2);
                let region = CreateRoundRectRgn(0, 0, width, height, diameter, diameter);
                if !region.is_null() && SetWindowRgn(self.panel, region, 1) == 0 {
                    // Windows takes ownership only when SetWindowRgn succeeds.
                    DeleteObject(region);
                }
            }
        }
        let media_right = PANEL_WIDTH - PANEL_PADDING;
        for (id, x, y, width, height) in [
            (WIFI, PANEL_PADDING, CONNECTIONS_Y, TILE_WIDTH, TILE_HEIGHT),
            (
                BLUETOOTH,
                PANEL_PADDING + TILE_WIDTH + CHIP_GAP,
                CONNECTIONS_Y,
                TILE_WIDTH,
                TILE_HEIGHT,
            ),
            (
                VPN,
                PANEL_PADDING + 2 * (TILE_WIDTH + CHIP_GAP),
                CONNECTIONS_Y,
                TILE_WIDTH,
                TILE_HEIGHT,
            ),
            (
                NIGHT_LIGHT,
                PANEL_PADDING,
                DISPLAY_Y,
                TILE_WIDTH,
                TILE_HEIGHT,
            ),
            (
                POWER,
                PANEL_PADDING + TILE_WIDTH + CHIP_GAP,
                DISPLAY_Y,
                TILE_WIDTH,
                TILE_HEIGHT,
            ),
            (
                DISPLAY,
                PANEL_PADDING + 2 * (TILE_WIDTH + CHIP_GAP),
                DISPLAY_Y,
                TILE_WIDTH,
                TILE_HEIGHT,
            ),
            (
                DOWN,
                PANEL_PADDING,
                VOLUME_BUTTONS_Y,
                VOLUME_STEP_WIDTH,
                BUTTON_HEIGHT,
            ),
            (
                UP,
                PANEL_PADDING + VOLUME_STEP_WIDTH + CHIP_GAP,
                VOLUME_BUTTONS_Y,
                VOLUME_STEP_WIDTH,
                BUTTON_HEIGHT,
            ),
            (
                MUTE,
                PANEL_PADDING + 2 * (VOLUME_STEP_WIDTH + CHIP_GAP),
                VOLUME_BUTTONS_Y,
                111,
                BUTTON_HEIGHT,
            ),
            (
                PREVIOUS,
                media_right - 2 * (MEDIA_SIDE_BUTTON + CHIP_GAP) - MEDIA_HEIGHT,
                MEDIA_Y + 4,
                MEDIA_SIDE_BUTTON,
                MEDIA_SIDE_BUTTON,
            ),
            (
                PLAY,
                media_right - MEDIA_SIDE_BUTTON - CHIP_GAP - MEDIA_HEIGHT,
                MEDIA_Y,
                MEDIA_HEIGHT,
                MEDIA_HEIGHT,
            ),
            (
                NEXT,
                media_right - MEDIA_SIDE_BUTTON,
                MEDIA_Y + 4,
                MEDIA_SIDE_BUTTON,
                MEDIA_SIDE_BUTTON,
            ),
        ] {
            Self::place(self.panel, id, scale(self.panel, x), y, width, height);
            // SAFETY: The child belongs to this panel and is only visible in its own view.
            unsafe {
                ShowWindow(
                    GetDlgItem(self.panel, id),
                    if self.search_open { SW_HIDE } else { SW_SHOWNA },
                );
            }
        }
        for (id, x, y, width, height) in [
            (
                QUERY,
                PANEL_PADDING + 12,
                SEARCH_Y + 7,
                SEARCH_WIDTH - 24,
                18,
            ),
            (
                SUBMIT_QUERY,
                PANEL_PADDING + SEARCH_WIDTH + CHIP_GAP,
                SEARCH_Y,
                120,
                BUTTON_HEIGHT,
            ),
            (APPS, PANEL_PADDING, SEARCH_ACTIONS_Y, 120, BUTTON_HEIGHT),
            (
                FILES,
                PANEL_PADDING + 120 + CHIP_GAP,
                SEARCH_ACTIONS_Y,
                120,
                BUTTON_HEIGHT,
            ),
        ] {
            Self::place(self.panel, id, scale(self.panel, x), y, width, height);
            // SAFETY: The child belongs to this panel and is only visible in its own view.
            unsafe {
                ShowWindow(
                    GetDlgItem(self.panel, id),
                    if self.search_open { SW_SHOWNA } else { SW_HIDE },
                )
            };
        }
    }

    fn show_panel(&mut self) {
        self.search_open = false;
        self.position_panel();
        self.refresh_volume(None);
        self.track = None;
        self.media_status = "Đang tìm trình phát…";
        self.request_media(None);
        self.refresh_controls();
        // SAFETY: The popup is shown because the user activated the bar button.
        unsafe {
            SetWindowTextW(self.panel, w!("Điều khiển nhanh"));
            ShowWindow(self.panel, SW_SHOW);
            SetForegroundWindow(self.panel);
            SetFocus(GetDlgItem(self.panel, WIFI));
            SetTimer(self.panel, AUDIO_REFRESH, 2_000, None);
        }
    }

    fn show_search(&mut self) {
        self.search_open = true;
        self.position_panel();
        // SAFETY: The action originates from the top bar. Refresh only audio while its view is open.
        unsafe {
            KillTimer(self.panel, AUDIO_REFRESH);
            SetWindowTextW(self.panel, w!("Tìm kiếm"));
            InvalidateRect(self.panel, null(), 0);
            ShowWindow(self.panel, SW_SHOW);
            SetForegroundWindow(self.panel);
            SetFocus(GetDlgItem(self.panel, QUERY));
        }
    }

    fn search_files(&self) {
        if !self.search_open {
            return;
        }
        let mut buffer = [0u16; 513];
        // SAFETY: The edit control is owned by the panel and the buffer includes space for NUL.
        let count = unsafe {
            GetWindowTextW(
                GetDlgItem(self.panel, QUERY),
                buffer.as_mut_ptr(),
                buffer.len() as i32,
            )
        };
        let query = String::from_utf16_lossy(&buffer[..count as usize]);
        let query = query.trim();
        if query.is_empty() {
            return;
        }
        let mut uri = String::from("search-ms:query=");
        for byte in query.bytes() {
            if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
                uri.push(char::from(byte));
            } else {
                use std::fmt::Write as _;
                let _ = write!(uri, "%{byte:02X}");
            }
        }
        self.hide_panel();
        open_shell_page(self.bar, &uri, "Windows không mở được kết quả tìm tệp.");
    }

    fn hide_panel(&self) {
        // SAFETY: The panel remains owned by this thread and its refresh timer stops while hidden.
        unsafe {
            KillTimer(self.panel, AUDIO_REFRESH);
            ShowWindow(self.panel, SW_HIDE);
        }
    }

    fn refresh_volume(&mut self, change: Option<Change>) {
        match audio::volume(change) {
            Ok(volume) => {
                self.volume = Some(volume);
                self.volume_error = false;
            }
            Err(_) => {
                self.volume = audio::volume(None).ok();
                self.volume_error = change.is_some();
            }
        }
        self.refresh_controls();
    }

    fn refresh_controls(&self) {
        let muted = self.volume.is_some_and(|volume| volume.muted);
        let track = self.track.as_ref();
        // SAFETY: Child HWNDs belong to the panel and all button strings are terminated literals.
        unsafe {
            for id in [DOWN, UP, MUTE] {
                EnableWindow(GetDlgItem(self.panel, id), self.volume.is_some().into());
            }
            SetWindowTextW(
                GetDlgItem(self.panel, MUTE),
                if muted {
                    w!("Bật tiếng")
                } else {
                    w!("Tắt tiếng")
                },
            );
            for (id, enabled) in [
                (PREVIOUS, track.is_some_and(|track| track.previous)),
                (PLAY, track.is_some_and(|track| track.toggle)),
                (NEXT, track.is_some_and(|track| track.next)),
            ] {
                EnableWindow(GetDlgItem(self.panel, id), enabled.into());
            }
            SetWindowTextW(
                GetDlgItem(self.panel, PLAY),
                if track.is_some_and(|track| track.playing) {
                    w!("Tạm dừng")
                } else {
                    w!("Phát")
                },
            );
            InvalidateRect(self.panel, null(), 0);
        }
    }

    fn request_palette(&mut self) {
        if self.palette_pending {
            self.palette_dirty = true;
        } else {
            self.palette_pending = self.queue(Request::Palette);
        }
    }

    fn request_media(&mut self, action: Option<Action>) {
        // Serialize commands without disabling the focused Win32 button.
        if self.command_pending {
            return;
        }
        if action.is_some() {
            self.command_pending = self.queue(Request::Media(action));
        } else if !self.media_pending {
            self.media_pending = self.queue(Request::Media(action));
        }
    }

    fn queue(&self, request: Request) -> bool {
        // SAFETY: The short collection timer is limited to outstanding worker requests.
        (unsafe { SetTimer(self.bar, COLLECT, 100, None) } != 0)
            && self.requests.send(request).is_ok()
    }

    fn collect(&mut self) {
        while let Ok(response) = self.responses.try_recv() {
            match response {
                Response::Palette(palette) => {
                    self.palette_pending = false;
                    if self.palette != palette {
                        self.palette = palette;
                        // SAFETY: Both windows belong to the mode and remain live.
                        unsafe {
                            for window in [self.bar, self.panel] {
                                RedrawWindow(
                                    window,
                                    null(),
                                    null_mut(),
                                    RDW_INVALIDATE | RDW_ALLCHILDREN,
                                );
                            }
                        }
                    }
                }
                Response::Media(result, command) => {
                    if command {
                        self.command_pending = false;
                    } else {
                        self.media_pending = false;
                    }
                    match result {
                        Ok(track) => {
                            self.track = track;
                            self.media_status = "Chưa có trình phát";
                        }
                        Err(_) => {
                            self.track = None;
                            self.media_status = if command {
                                "Trình phát chưa thực hiện được lệnh."
                            } else {
                                "Không đọc được phiên phát của Windows."
                            };
                        }
                    }
                    self.refresh_controls();
                }
            }
        }
        if !self.palette_pending && std::mem::take(&mut self.palette_dirty) {
            self.request_palette();
        }
        if !self.palette_pending && !self.media_pending && !self.command_pending {
            // SAFETY: Stop this window's result collection timer after its last reply.
            unsafe { KillTimer(self.bar, COLLECT) };
        }
    }

    fn paint(&self, window: HWND) {
        let mut paint = PAINTSTRUCT::default();
        let mut area = RECT::default();
        // SAFETY: BeginPaint/EndPaint are paired, and the DC is scoped to painting this HWND.
        unsafe {
            let dc = BeginPaint(window, &mut paint);
            GetClientRect(window, &mut area);
            if window == self.bar {
                self.paint_bar(dc);
            } else {
                fill(dc, &area, self.palette.background);
                let radius = if self.search_open {
                    SEARCH_RADIUS
                } else {
                    PANEL_RADIUS
                };
                rounded(
                    dc,
                    &area,
                    scale(window, radius * 2),
                    self.palette.panel,
                    Some(self.palette.border),
                );
                self.paint_panel(dc, area.right);
            }
            EndPaint(window, &paint);
        }
    }

    fn paint_bar(&self, dc: HDC) {
        // shortcut: shaped GDI surfaces omit backdrop blur and layered shadows,
        // revisit when a compositor-backed renderer can supply both in one pass.
        let palette = self.palette;
        let px = |units| scale(self.bar, units);
        for island in self.bar_layout.islands() {
            rounded(
                dc,
                &island,
                px(ISLAND_HEIGHT),
                palette.island,
                Some(palette.border),
            );
        }
        if let Some(left) = self.bar_layout.left {
            let x = left.left + px(ISLAND_INSET);
            let y = left.top + px((ISLAND_HEIGHT - BRAND_MARK_SIZE) / 2);
            let mark = RECT {
                left: x,
                top: y,
                right: x + px(BRAND_MARK_SIZE),
                bottom: y + px(BRAND_MARK_SIZE),
            };
            rounded(dc, &mark, px(16), palette.accent, None);
            draw_icon(
                dc,
                self.bar,
                mark,
                12,
                figma_icon!("logo"),
                palette.on_accent,
            );
        }
        let mut clock = self.bar_layout.right;
        clock.left += px(12);
        clock.right -= px(ISLAND_INSET + STATUS_BUTTONS_WIDTH);
        if self.bar_layout.system_shortcuts {
            clock.right -= px(SYSTEM_SHORTCUTS_WIDTH);
            for x in [
                clock.right + px(3),
                self.bar_layout.right.right - px(ISLAND_INSET + STATUS_BUTTONS_WIDTH + 5),
            ] {
                let separator = RECT {
                    left: x,
                    top: self.bar_layout.right.top + px(11),
                    right: x + px(1),
                    bottom: self.bar_layout.right.bottom - px(11),
                };
                fill(dc, &separator, palette.border);
            }
        }
        label(
            self.bar,
            dc,
            &mut clock,
            &self.time,
            (12, FW_MEDIUM),
            palette.ink,
            LabelPlacement::Text(DT_LEFT),
        );
    }

    fn paint_panel(&self, dc: HDC, width: i32) {
        let window = self.panel;
        let palette = self.palette;
        let px = |units| scale(window, units);
        let rect = |inset, top, bottom| RECT {
            left: px(inset),
            top: px(top),
            right: width - px(inset),
            bottom: px(bottom),
        };
        let title = if self.search_open {
            "Tìm kiếm bằng Windows"
        } else {
            "Điều khiển nhanh"
        };
        label(
            window,
            dc,
            &mut rect(
                PANEL_PADDING,
                PANEL_PADDING,
                if self.search_open { 44 } else { 50 },
            ),
            title,
            (16, FW_SEMIBOLD),
            palette.ink,
            LabelPlacement::Text(DT_LEFT),
        );
        if self.search_open {
            let mut query = rect(PANEL_PADDING, SEARCH_Y, SEARCH_Y + BUTTON_HEIGHT);
            query.right = query.left + px(SEARCH_WIDTH);
            rounded(dc, &query, px(24), palette.raised, Some(palette.border));
            return;
        }
        let mut volume_icon = rect(PANEL_PADDING, VOLUME_ROW_Y, VOLUME_ROW_Y + 18);
        volume_icon.right = volume_icon.left + px(18);
        draw_icon(
            dc,
            window,
            volume_icon,
            18,
            figma_icon!("volume"),
            palette.quiet,
        );

        let (value, value_color, value_width) = match self.volume {
            _ if self.volume_error => ("Không đổi được âm lượng".into(), palette.faint, 145),
            Some(v) if v.muted => (format!("{}% · tắt tiếng", v.percent), palette.quiet, 92),
            Some(v) => (format!("{}%", v.percent), palette.quiet, 38),
            None => ("Không có đầu ra".into(), palette.faint, 106),
        };
        let mut value_row = rect(PANEL_PADDING, VOLUME_ROW_Y, VOLUME_ROW_Y + 18);
        value_row.left = value_row.right - px(value_width);
        label(
            window,
            dc,
            &mut value_row,
            &value,
            (12, FW_NORMAL),
            value_color,
            LabelPlacement::Text(DT_RIGHT),
        );
        let meter = RECT {
            left: volume_icon.right + px(GROUP_GAP),
            top: px(VOLUME_ROW_Y + (18 - METER_HEIGHT) / 2),
            right: value_row.left - px(CHIP_GAP),
            bottom: px(VOLUME_ROW_Y + (18 + METER_HEIGHT) / 2),
        };
        rounded(dc, &meter, px(METER_HEIGHT), palette.tonal, None);
        if let Some(volume) = self.volume {
            let right = meter.left + (meter.right - meter.left) * i32::from(volume.percent) / 100;
            rounded(
                dc,
                &RECT { right, ..meter },
                px(METER_HEIGHT),
                if volume.muted {
                    palette.faint
                } else {
                    palette.accent
                },
                None,
            );
        }

        let mut art = rect(PANEL_PADDING, MEDIA_Y, MEDIA_Y + MEDIA_HEIGHT);
        art.right = art.left + px(MEDIA_HEIGHT);
        rounded(dc, &art, px(24), palette.tonal, None);
        draw_icon(dc, window, art, 15, figma_icon!("music"), palette.quiet);
        let (title, detail) = match self.track.as_ref() {
            Some(track) if !track.title.is_empty() => (track.title.as_str(), track.artist.as_str()),
            Some(_) => ("Trình phát hiện tại", ""),
            None => (self.media_status, ""),
        };
        let mut title_row = rect(
            PANEL_PADDING + MEDIA_HEIGHT + GROUP_GAP,
            MEDIA_Y,
            MEDIA_Y + if detail.is_empty() { MEDIA_HEIGHT } else { 25 },
        );
        title_row.right = width
            - px(PANEL_PADDING + 2 * MEDIA_SIDE_BUTTON + MEDIA_HEIGHT + 2 * CHIP_GAP + GROUP_GAP);
        label(
            window,
            dc,
            &mut title_row,
            title,
            (14, FW_SEMIBOLD),
            if self.track.is_some() {
                palette.ink
            } else {
                palette.faint
            },
            LabelPlacement::Text(DT_LEFT),
        );
        let mut artist_row = RECT {
            top: px(MEDIA_Y + 23),
            bottom: px(MEDIA_Y + MEDIA_HEIGHT),
            ..title_row
        };
        label(
            window,
            dc,
            &mut artist_row,
            detail,
            (12, FW_NORMAL),
            palette.quiet,
            LabelPlacement::Text(DT_LEFT),
        );
    }

    fn draw_button(&self, item: &DRAWITEMSTRUCT) {
        let mut area = item.rcItem;
        let palette = self.palette;
        let pressed = item.itemState & ODS_SELECTED != 0;
        let disabled = item.itemState & ODS_DISABLED != 0;
        let hot = !disabled && HOT_BUTTON.with(|button| button.get() == item.hwndItem);
        let id = item.CtlID as i32;
        let bar = matches!(
            id,
            FIND | BAR_FILES | BAR_APPS | BAR_WIFI | BAR_VOLUME | BAR_POWER | NOTIFICATIONS | SOUND
        );
        let media = matches!(id, PREVIOUS | PLAY | NEXT);
        let tile = matches!(id, WIFI | BLUETOOTH | VPN | NIGHT_LIGHT | POWER | DISPLAY);
        let behind = if bar { palette.island } else { palette.panel };
        // WS_CLIPCHILDREN leaves the control's corners for the owner-draw path.
        fill(item.hDC, &area, behind);
        let primary = !disabled
            && (matches!(id, SOUND | PLAY | SUBMIT_QUERY)
                || (id == MUTE && self.volume.is_some_and(|v| v.muted)));
        let (background, color) = if disabled {
            (palette.surface, palette.faint)
        } else if primary {
            (palette.accent, palette.on_accent)
        } else if bar && id != BAR_FILES {
            (palette.island, palette.quiet)
        } else if media {
            (palette.tonal, palette.ink)
        } else {
            (palette.raised, palette.ink)
        };
        let background = palette.button_state(background, color, hot, pressed);
        let stroke = (item.itemState & ODS_FOCUS != 0).then_some(if primary {
            palette.on_accent
        } else {
            palette.focus
        });
        rounded(
            item.hDC,
            &area,
            if tile {
                scale(item.hwndItem, TILE_RADIUS * 2)
            } else {
                area.bottom - area.top
            },
            background,
            stroke,
        );
        let icon = self.button_symbol(id);
        if let Some(icon) = icon.filter(|_| bar || media) {
            let size = match id {
                PLAY => 18,
                PREVIOUS | NEXT => 16,
                _ => 15,
            };
            draw_icon(item.hDC, item.hwndItem, area, size, icon, color);
            return;
        }
        let mut text = [0u16; 64];
        // SAFETY: The draw notification supplies a live button HWND; text owns the output buffer.
        let len = unsafe { GetWindowTextW(item.hwndItem, text.as_mut_ptr(), text.len() as i32) };
        let text = String::from_utf16_lossy(&text[..len as usize]);
        let placement = if tile {
            if let Some(icon) = icon {
                let mut icon_region = area;
                icon_region.top += scale(item.hwndItem, 12);
                icon_region.bottom = icon_region.top + scale(item.hwndItem, 20);
                draw_icon(item.hDC, item.hwndItem, icon_region, 20, icon, color);
            }
            area.top += scale(item.hwndItem, 36);
            area.bottom -= scale(item.hwndItem, 7);
            LabelPlacement::Text(DT_CENTER)
        } else {
            icon.map_or(LabelPlacement::Text(DT_CENTER), LabelPlacement::WithSymbol)
        };
        label(
            item.hwndItem,
            item.hDC,
            &mut area,
            &text,
            (if tile { 11 } else { 12 }, FW_MEDIUM),
            color,
            placement,
        );
    }

    fn button_symbol(&self, id: i32) -> Option<&'static [u8]> {
        macro_rules! symbol {
            ($name:literal) => {
                include_bytes!(concat!(
                    "../../../assets/desktop/material-symbols/",
                    $name,
                    ".bgra"
                ))
            };
        }

        Some(match id {
            FIND => figma_icon!("search"),
            BAR_FILES => figma_icon!("folder"),
            BAR_APPS => figma_icon!("apps"),
            BAR_WIFI => figma_icon!("bar-wifi"),
            BAR_VOLUME => figma_icon!("bar-volume"),
            BAR_POWER => figma_icon!("bar-power"),
            NOTIFICATIONS => figma_icon!("notifications"),
            SOUND => figma_icon!("quick"),
            WIFI => figma_icon!("wifi"),
            BLUETOOTH => figma_icon!("bluetooth"),
            VPN => figma_icon!("vpn"),
            DOWN => symbol!("remove"),
            UP => symbol!("add"),
            MUTE if self.volume.is_some_and(|volume| volume.muted) => symbol!("volume_off"),
            MUTE => symbol!("volume_up"),
            PREVIOUS => figma_icon!("previous"),
            PLAY if self.track.as_ref().is_some_and(|track| track.playing) => figma_icon!("pause"),
            PLAY => symbol!("play_arrow"),
            NEXT => figma_icon!("next"),
            DISPLAY => figma_icon!("display"),
            NIGHT_LIGHT => figma_icon!("night"),
            POWER => figma_icon!("power"),
            _ => return None,
        })
    }
}

fn scale(window: HWND, units: i32) -> i32 {
    // SAFETY: DPI is read from a window owned by this thread.
    let dpi = unsafe { GetDpiForWindow(window) };
    (units * dpi.max(96) as i32 + 48) / 96
}

fn draw_icon(dc: HDC, window: HWND, area: RECT, size: i32, icon: &[u8], color: COLORREF) {
    let size = scale(window, size);
    let x = area.left + (area.right - area.left - size) / 2;
    let y = area.top + (area.bottom - area.top - size) / 2;
    Canvas::new(dc, 1.0, false).bitmap(Rect(x, y, size, size), icon, 255, Some(color));
}

unsafe extern "system" fn button_hover(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    subclass: usize,
    _: usize,
) -> LRESULT {
    HOT_BUTTON.with(|hot| {
        // SAFETY: This callback runs on the button's UI thread. The tracking
        // structure is correctly sized and lives through TrackMouseEvent.
        unsafe {
            match message {
                WM_MOUSEMOVE if hot.get() != window => {
                    let mut tracking = TRACKMOUSEEVENT {
                        cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: window,
                        dwHoverTime: 0,
                    };
                    if TrackMouseEvent(&mut tracking) != 0 {
                        let previous = hot.replace(window);
                        if !previous.is_null() {
                            InvalidateRect(previous, null(), 0);
                        }
                        InvalidateRect(window, null(), 0);
                    }
                }
                WM_MOUSELEAVE | WM_SHOWWINDOW if hot.get() == window => {
                    hot.set(null_mut());
                    InvalidateRect(window, null(), 0);
                }
                WM_NCDESTROY => {
                    if hot.get() == window {
                        hot.set(null_mut());
                    }
                    RemoveWindowSubclass(window, Some(button_hover), subclass);
                }
                _ => {}
            }
        }
    });
    // SAFETY: Continue this same subclass dispatch with its original parameters.
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

unsafe extern "system" fn paint_query_hint(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    subclass: usize,
    _data: usize,
) -> LRESULT {
    // SAFETY: This subclass runs on the edit's owning thread. Remove it before
    // destruction and let the native control handle input, IME and accessibility.
    unsafe {
        if message == WM_NCDESTROY {
            RemoveWindowSubclass(window, Some(paint_query_hint), subclass);
        }
        let result = DefSubclassProc(window, message, wparam, lparam);
        if message == WM_PAINT && GetWindowTextLengthW(window) == 0 {
            let palette =
                STATE.with(|slot| slot.try_borrow().ok()?.as_ref().map(|state| state.palette));
            if let Some(palette) = palette {
                let mut area = RECT::default();
                let dc = GetDC(window);
                if !dc.is_null() {
                    if GetClientRect(window, &mut area) != 0 {
                        let caret_hidden = HideCaret(window) != 0;
                        fill(dc, &area, palette.raised);
                        area.left += scale(window, 2);
                        label(
                            window,
                            dc,
                            &mut area,
                            QUERY_HINT,
                            (12, FW_NORMAL),
                            palette.quiet,
                            LabelPlacement::Text(DT_LEFT),
                        );
                        if caret_hidden {
                            ShowCaret(window);
                        }
                    }
                    ReleaseDC(window, dc);
                }
            }
        }
        result
    }
}

fn time_text() -> String {
    let mut text = [0u16; 64];
    let mut date = [0u16; 64];
    // SAFETY: Null locale and time use the current user's format and local time.
    let len = unsafe {
        GetTimeFormatEx(
            null(),
            TIME_NOSECONDS,
            null(),
            null(),
            text.as_mut_ptr(),
            text.len() as i32,
        )
    };
    let time = String::from_utf16_lossy(&text[..len.saturating_sub(1).max(0) as usize]);
    // SAFETY: Null locale and date use the user's locale and current date.
    // The format is a terminated UTF-16 literal and date is a writable buffer.
    let len = unsafe {
        GetDateFormatEx(
            null(),
            0,
            null(),
            w!("ddd, d/M"),
            date.as_mut_ptr(),
            date.len() as i32,
            null(),
        )
    };
    if len <= 1 {
        return time;
    }
    format!(
        "{time}  ·  {}",
        String::from_utf16_lossy(&date[..len as usize - 1])
    )
}

fn fill(dc: HDC, rect: &RECT, color: COLORREF) {
    // SAFETY: The DC and rect belong to the current paint operation. FillRect
    // does not select the transient brush into the DC.
    unsafe {
        let brush = CreateSolidBrush(color);
        if !brush.is_null() {
            FillRect(dc, rect, brush);
            DeleteObject(brush);
        }
    }
}

fn rounded(dc: HDC, rect: &RECT, diameter: i32, color: COLORREF, stroke: Option<COLORREF>) {
    let diameter = diameter
        .min(rect.right - rect.left)
        .min(rect.bottom - rect.top);
    if diameter <= 0 {
        return;
    }
    // SAFETY: The DC belongs to this paint dispatch. Stock brush and pen handles
    // are borrowed from GDI. RestoreDC restores the caller's selections and colors.
    unsafe {
        let saved = SaveDC(dc);
        if saved == 0 {
            return;
        }
        SelectObject(dc, GetStockObject(DC_BRUSH));
        SetDCBrushColor(dc, color);
        if let Some(stroke) = stroke {
            SelectObject(dc, GetStockObject(DC_PEN));
            SetDCPenColor(dc, stroke);
        } else {
            SelectObject(dc, GetStockObject(NULL_PEN));
        }
        RoundRect(
            dc,
            rect.left,
            rect.top,
            rect.right,
            rect.bottom,
            diameter,
            diameter,
        );
        RestoreDC(dc, saved);
    }
}

enum LabelPlacement {
    Text(u32),
    WithSymbol(&'static [u8]),
}

fn label(
    window: HWND,
    dc: HDC,
    area: &mut RECT,
    text: &str,
    (size, weight): (i32, u32),
    color: COLORREF,
    placement: LabelPlacement,
) {
    if text.is_empty() || area.right <= area.left {
        return;
    }
    let text: Vec<u16> = text.encode_utf16().collect();
    // SAFETY: DrawTextW receives the exact UTF-16 length and no DT_MODIFYSTRING.
    // The previous font is selected back before deleting our font.
    unsafe {
        let font = CreateFontW(
            -scale(window, size),
            0,
            0,
            0,
            weight as i32,
            0,
            0,
            0,
            DEFAULT_CHARSET.into(),
            0,
            0,
            CLEARTYPE_QUALITY.into(),
            0,
            w!("Segoe UI"),
        );
        let previous = if font.is_null() {
            null_mut()
        } else {
            SelectObject(dc, font)
        };
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, color);
        let align = match placement {
            LabelPlacement::Text(align) => align,
            LabelPlacement::WithSymbol(symbol) => {
                place_button_symbol(window, dc, area, &text, color, symbol)
            }
        };
        DrawTextW(
            dc,
            text.as_ptr(),
            text.len() as i32,
            area,
            align | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX,
        );
        if !font.is_null() {
            if !previous.is_null() {
                SelectObject(dc, previous);
            }
            DeleteObject(font);
        }
    }
}

fn place_button_symbol(
    window: HWND,
    dc: HDC,
    area: &mut RECT,
    text: &[u16],
    color: COLORREF,
    symbol: &[u8],
) -> u32 {
    let icon_size = scale(window, BUTTON_ICON_SIZE);
    let gap = scale(window, BUTTON_ICON_GAP);
    let width = area.right - area.left;
    let height = area.bottom - area.top;
    let available = width - icon_size - gap - 2 * scale(window, 6);
    let mut extent = SIZE::default();
    // SAFETY: The draw dispatch owns the DC and has selected the label font.
    // The text slice covers the requested UTF-16 units and extent is writable.
    if available <= 0
        || icon_size > height
        || unsafe { GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut extent) } == 0
    {
        return DT_CENTER;
    }
    let text_width = (extent.cx + 1).min(available);
    let x = area.left + (width - icon_size - gap - text_width) / 2;
    let y = area.top + (height - icon_size) / 2;
    Canvas::new(dc, 1.0, true).bitmap(Rect(x, y, icon_size, icon_size), symbol, 255, Some(color));
    area.left = x + icon_size + gap;
    area.right = area.left + text_width;
    DT_LEFT
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if message == APPBAR && wparam == ABN_POSCHANGED as usize {
        // SAFETY: Queue negotiation after the shell callback and any nested dispatch return.
        unsafe { PostMessageW(window, REFLOW, 0, 0) };
        return 0;
    }
    let handled = STATE.with(|slot| {
        let mut slot = slot.try_borrow_mut().ok()?;
        let state = slot.as_mut()?;
        if window != state.bar && window != state.panel {
            return None;
        }
        match message {
            WM_PAINT => state.paint(window),
            WM_CTLCOLOREDIT if window == state.panel => {
                // SAFETY: WM_CTLCOLOREDIT supplies a live edit DC for this dispatch.
                // The returned DC_BRUSH is a borrowed GDI stock object.
                return Some(unsafe {
                    let dc = wparam as HDC;
                    SetBkColor(dc, state.palette.raised);
                    SetTextColor(dc, state.palette.ink);
                    SetDCBrushColor(dc, state.palette.raised);
                    GetStockObject(DC_BRUSH) as LRESULT
                });
            }
            WM_DRAWITEM => {
                // SAFETY: WM_DRAWITEM contains a DRAWITEMSTRUCT valid for this dispatch.
                state.draw_button(unsafe { &*(lparam as *const DRAWITEMSTRUCT) });
                return Some(1);
            }
            WM_CLOSE if window == state.panel => state.hide_panel(),
            WM_CLOSE => return Some(0), // The tray owns teardown.
            WM_ACTIVATE if window == state.panel && wparam & 0xffff == WA_INACTIVE as usize => {
                state.hide_panel();
            }
            WM_COMMAND
                if window == state.panel
                    && wparam & 0xffff == QUERY as usize
                    && wparam >> 16 == EN_CHANGE as usize =>
            {
                // SAFETY: EN_CHANGE passes the panel's live edit HWND in lparam.
                // Redraw the whole field when the cue disappears or comes back.
                unsafe { InvalidateRect(lparam as HWND, null(), 1) };
            }
            WM_COMMAND if wparam >> 16 == BN_CLICKED as usize => match (wparam & 0xffff) as i32 {
                SOUND | BAR_VOLUME if !state.fullscreen => state.show_panel(),
                FIND if !state.fullscreen => state.show_search(),
                SUBMIT_QUERY => state.search_files(),
                NOTIFICATIONS => open_shell_page(
                    state.bar,
                    "ms-settings:notifications",
                    "Windows không mở được Cài đặt thông báo.",
                ),
                DOWN => state.refresh_volume(Some(Change::Step(-5))),
                UP => state.refresh_volume(Some(Change::Step(5))),
                MUTE => state.refresh_volume(Some(Change::Mute)),
                PREVIOUS => state.request_media(Some(Action::Previous)),
                PLAY => state.request_media(Some(Action::Toggle)),
                NEXT => state.request_media(Some(Action::Next)),
                id => {
                    let id = match id {
                        BAR_FILES => FILES,
                        BAR_APPS => APPS,
                        BAR_WIFI => WIFI,
                        BAR_POWER => POWER,
                        id => id,
                    };
                    let (_, _, target) = SEARCH_LINKS
                        .into_iter()
                        .chain(PANEL_LINKS)
                        .find(|(link, _, _)| *link == id)?;
                    if window == state.panel {
                        state.hide_panel();
                    }
                    open_shell_page(
                        state.bar,
                        target,
                        "Windows không mở được trang này trên thiết bị hiện tại.",
                    );
                }
            },
            APPBAR if wparam == ABN_FULLSCREENAPP as usize => {
                state.fullscreen = lparam != 0;
                if state.fullscreen {
                    state.hide_panel();
                }
                // SAFETY: Follow the shell's z-order notification without activating the bar.
                unsafe {
                    SetWindowPos(
                        state.bar,
                        if state.fullscreen {
                            HWND_BOTTOM
                        } else {
                            HWND_TOPMOST
                        },
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                    );
                }
            }
            REFLOW | WM_DISPLAYCHANGE | WM_DPICHANGED if window == state.bar => {
                let _ = state.dock();
                state.request_palette();
            }
            WM_SETTINGCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED | PALETTE_CHANGED
                if window == state.bar =>
            {
                state.request_palette();
            }
            WM_TIMECHANGE | WM_TIMER
                if window == state.bar && (message == WM_TIMECHANGE || wparam == CLOCK) =>
            {
                let current = time_text();
                if state.time != current {
                    state.time = current;
                    // SAFETY: Invalidate the bar on the owning UI thread.
                    unsafe { InvalidateRect(window, null(), 0) };
                }
                state.clock_ticks = (state.clock_ticks + 1) % 12;
                if state.clock_ticks == 0 {
                    state.request_palette();
                }
            }
            WM_TIMER if window == state.bar && wparam == COLLECT => state.collect(),
            WM_TIMER if window == state.panel && wparam == AUDIO_REFRESH => {
                // SAFETY: Discard queued refreshes after the panel was hidden.
                if unsafe { IsWindowVisible(window) } != 0 {
                    state.refresh_volume(None);
                    state.request_media(None);
                }
            }
            _ => return None,
        }
        Some(0)
    });
    // SAFETY: Unhandled messages keep their original Win32 parameters.
    handled.unwrap_or_else(|| unsafe { DefWindowProcW(window, message, wparam, lparam) })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn work_area() -> RECT {
        let mut area = RECT::default();
        // SAFETY: SPI_GETWORKAREA writes one RECT to this out pointer.
        assert_ne!(
            unsafe {
                SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut area as *mut RECT).cast(), 0)
            },
            0
        );
        area
    }

    fn wait_for_work_area(matches: impl Fn(RECT) -> bool) -> bool {
        // Explorer can publish the updated work area after SHAppBarMessage returns.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        loop {
            if matches(work_area()) {
                return true;
            }
            if std::time::Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }

    #[test]
    #[ignore = "temporarily reserves space on the primary monitor of the interactive desktop"]
    fn desktop_mode_releases_appbar_on_toggle() {
        let before = work_area();
        for _ in 0..2 {
            let mode = Mode::start().expect("register top bar with Explorer");
            let reserved = wait_for_work_area(|area| area.top > before.top);
            drop(mode);
            // SAFETY: Both work-area snapshots are live initialized RECTs.
            let restored = wait_for_work_area(|area| unsafe { EqualRect(&before, &area) } != 0);
            assert!(reserved, "work area did not reserve space for the bar");
            assert!(restored, "work area was not restored");
        }
    }
}
