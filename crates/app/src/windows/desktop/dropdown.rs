use std::cell::Cell;
use std::io;
use std::mem::size_of;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::{
    DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DwmSetWindowAttribute,
};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_SELECTED};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SetFocus, VK_ESCAPE, VK_RETURN, VK_SPACE, VK_TAB,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use super::paint::{Canvas, SidebarPalette};
use super::wide;

const CLASS: *const u16 = w!("CustomizeWindows.Dropdown");

struct Popup {
    labels: Vec<String>,
    checked: Option<usize>,
    dark: bool,
    scale: f64,
    colors: SidebarPalette,
    background: HBRUSH,
    dismissed: Cell<bool>,
}

pub(super) fn choose<'a>(
    owner: HWND,
    button: HWND,
    labels: impl Iterator<Item = &'a str>,
    checked: Option<usize>,
    dark: bool,
    align_right: bool,
) -> Option<usize> {
    let labels: Vec<_> = labels.map(str::to_owned).collect();
    let longest = labels.iter().map(|label| label.chars().count()).max()?;
    // SAFETY: The owner and anchor are live on this GUI thread. Every popup
    // HWND is destroyed before its stack state and background brush are freed.
    unsafe {
        let mut anchor = RECT::default();
        if GetWindowRect(button, &mut anchor) == 0 {
            return None;
        }
        let mut monitor = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..MONITORINFO::default()
        };
        if GetMonitorInfoW(
            MonitorFromRect(&anchor, MONITOR_DEFAULTTONEAREST),
            &mut monitor,
        ) == 0
        {
            return None;
        }
        let area = monitor.rcWork;
        let scale = f64::from(GetDpiForWindow(button).max(96)) / 96.0;
        let px = |dip: usize| (dip as f64 * scale).round() as i32;
        let row = px(32);
        let wanted_height = row * labels.len().min(12) as i32 + 2;
        let below = (area.bottom - anchor.bottom).max(0);
        let above = (anchor.top - area.top).max(0);
        let open_above = below < wanted_height && above > below;
        let room = if open_above { above } else { below };
        let height = wanted_height.min(room);
        if height <= 2 || area.right <= area.left {
            return None;
        }
        let width = px((longest * 8 + 48).clamp(180, 520)).min(area.right - area.left);
        let x = if align_right {
            anchor.right - width
        } else {
            anchor.left
        }
        .clamp(area.left, area.right - width);
        let y = if open_above {
            anchor.top - height
        } else {
            anchor.bottom
        };
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(window_proc),
            hInstance: instance,
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            lpszClassName: CLASS,
            ..WNDCLASSW::default()
        };
        if RegisterClassW(&class) == 0
            && io::Error::last_os_error().raw_os_error() != Some(ERROR_CLASS_ALREADY_EXISTS as i32)
        {
            return None;
        }
        let colors = SidebarPalette::read(dark);
        let background = CreateSolidBrush(colors.rail);
        if background.is_null() {
            return None;
        }
        let popup = Popup {
            labels,
            checked,
            dark,
            scale,
            colors,
            background,
            dismissed: Cell::new(false),
        };
        let window = CreateWindowExW(
            WS_EX_TOOLWINDOW,
            CLASS,
            w!("Danh sách lựa chọn"),
            WS_POPUP | WS_CLIPCHILDREN,
            x,
            y,
            width,
            height,
            owner,
            null_mut(),
            instance,
            (&raw const popup).cast(),
        );
        let result = if window.is_null() {
            None
        } else {
            let corner = DWMWCP_DONOTROUND;
            DwmSetWindowAttribute(
                window,
                DWMWA_WINDOW_CORNER_PREFERENCE as u32,
                (&raw const corner).cast(),
                size_of::<i32>() as u32,
            );
            let scroll = if height - 2 < row * popup.labels.len() as i32 {
                WS_VSCROLL
            } else {
                0
            };
            let list = CreateWindowExW(
                0,
                w!("LISTBOX"),
                null(),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | scroll
                    | (LBS_OWNERDRAWFIXED | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT) as u32,
                1,
                1,
                width - 2,
                height - 2,
                window,
                null_mut(),
                instance,
                null(),
            );
            let result = if list.is_null() {
                None
            } else {
                SendMessageW(list, LB_SETITEMHEIGHT, 0, row as LPARAM);
                let loaded = popup.labels.iter().all(|label| {
                    SendMessageW(list, LB_ADDSTRING, 0, wide(label).as_ptr() as LPARAM) >= 0
                });
                if loaded {
                    SendMessageW(list, LB_SETCURSEL, checked.unwrap_or(0), 0);
                    ShowWindow(window, SW_SHOW);
                    SetFocus(list);
                    track_choices(window, list, &popup)
                } else {
                    None
                }
            };
            DestroyWindow(window);
            result
        };
        DeleteObject(background);
        result
    }
}

fn track_choices(window: HWND, list: HWND, popup: &Popup) -> Option<usize> {
    // SAFETY: Both HWNDs belong to this thread and stay live until tracking
    // returns. WM_QUIT is relayed to the main message loop with its exit code.
    unsafe {
        let mut msg = MSG::default();
        while !popup.dismissed.get() {
            match GetMessageW(&mut msg, null_mut(), 0, 0) {
                -1 => return None,
                0 => {
                    PostQuitMessage(msg.wParam as i32);
                    return None;
                }
                _ => {}
            }
            if !popup.dismissed.get() && (msg.hwnd == list || msg.hwnd == window) {
                if msg.message == WM_KEYDOWN {
                    match msg.wParam as u16 {
                        VK_ESCAPE | VK_TAB => return None,
                        VK_RETURN | VK_SPACE => {
                            let item = SendMessageW(list, LB_GETCURSEL, 0, 0) as usize;
                            return (item < popup.labels.len()).then_some(item);
                        }
                        _ => {}
                    }
                }
                if msg.hwnd == list
                    && matches!(msg.message, WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP)
                {
                    let hit = SendMessageW(list, LB_ITEMFROMPOINT, 0, msg.lParam) as u32;
                    let index = (hit & 0xffff) as usize;
                    if hit >> 16 == 0 && index < popup.labels.len() {
                        if msg.message == WM_LBUTTONUP {
                            return Some(index);
                        }
                        if SendMessageW(list, LB_GETCURSEL, 0, 0) != index as isize {
                            SendMessageW(list, LB_SETCURSEL, index, 0);
                        }
                    }
                    if msg.message == WM_LBUTTONDOWN {
                        // Keep the native list box from tracking its own drag selection.
                        continue;
                    }
                }
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        None
    }
}

unsafe extern "system" fn window_proc(
    window: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // SAFETY: WM_NCCREATE supplies the creation packet. GWLP_USERDATA points
    // to Popup until DestroyWindow returns. Its only mutable field uses Cell.
    unsafe {
        if msg == WM_NCCREATE {
            let creation = &*(lparam as *const CREATESTRUCTW);
            SetWindowLongPtrW(window, GWLP_USERDATA, creation.lpCreateParams as isize);
        }
        let popup = GetWindowLongPtrW(window, GWLP_USERDATA) as *const Popup;
        if let Some(popup) = popup.as_ref() {
            match msg {
                WM_ACTIVATE if wparam & 0xffff == WA_INACTIVE as usize => {
                    popup.dismissed.set(true);
                    PostMessageW(window, WM_NULL, 0, 0);
                }
                WM_CLOSE => {
                    popup.dismissed.set(true);
                    return 0;
                }
                WM_CTLCOLORLISTBOX => return popup.background as LRESULT,
                WM_ERASEBKGND => return 1,
                WM_PAINT => {
                    let mut ps = PAINTSTRUCT::default();
                    let dc = BeginPaint(window, &mut ps);
                    let border = CreateSolidBrush(popup.colors.divider);
                    FillRect(dc, &ps.rcPaint, border);
                    DeleteObject(border);
                    EndPaint(window, &ps);
                    return 0;
                }
                WM_DRAWITEM => {
                    let item = &*(lparam as *const DRAWITEMSTRUCT);
                    if let Some(label) = popup.labels.get(item.itemID as usize) {
                        Canvas::new(item.hDC, popup.scale, popup.dark).dropdown_item(
                            item.rcItem,
                            label,
                            popup.checked == Some(item.itemID as usize),
                            item.itemState & ODS_SELECTED != 0,
                            popup.colors,
                        );
                    }
                    return 1;
                }
                _ => {}
            }
        }
        DefWindowProcW(window, msg, wparam, lparam)
    }
}
