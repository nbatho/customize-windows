mod pictures;
mod video;

use std::cell::RefCell;
use std::ffi::{OsStr, OsString};
use std::io::{self, Read, Write};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::time::Duration;

use customize_windows_core::live_wallpaper::MAX_PIXELS;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::HiDpi::{
    DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

const CLASS: *const u16 = w!("CustomizeWindows.LiveWallpaper");
const TIMER: usize = 1;
const GATE: &[u8; 6] = b"CWLP1\n";

thread_local! {
    static PLAYER: RefCell<Option<Player>> = const { RefCell::new(None) };
    static FAILURE: RefCell<Option<io::Error>> = const { RefCell::new(None) };
}

enum Media {
    Video(video::Video),
    Pictures(pictures::Pictures),
}

impl Media {
    fn open(path: &Path) -> io::Result<Self> {
        if path.is_dir() || extension(path, "gif") {
            Ok(Self::Pictures(pictures::Pictures::open(path)?))
        } else if ["mp4", "m4v", "mov", "wmv", "avi"]
            .iter()
            .any(|kind| extension(path, kind))
        {
            Ok(Self::Video(video::Video::open(path)?))
        } else {
            Err(io::Error::other(
                "Chọn video cục bộ, GIF động hoặc thư mục ảnh.",
            ))
        }
    }
    fn size(&self) -> (i32, i32) {
        match self {
            Self::Video(media) => media.size(),
            Self::Pictures(media) => media.size(),
        }
    }
    fn delay(&self) -> Duration {
        match self {
            Self::Video(media) => media.delay(),
            Self::Pictures(media) => media.delay(),
        }
    }
    fn next(&mut self) -> io::Result<()> {
        match self {
            Self::Video(media) => media.next(),
            Self::Pictures(media) => media.next(),
        }
    }
    fn paint(&self, dc: HDC, rect: [i32; 4]) {
        match self {
            Self::Video(media) => media.paint(dc, rect),
            Self::Pictures(media) => media.paint(dc, rect),
        }
    }
}

#[derive(Clone, Copy)]
struct Layer {
    parent: HWND,
    icons: HWND,
    wallpaper: HWND,
}

impl Layer {
    fn locate() -> io::Result<Self> {
        // SAFETY: These read-only calls look up Shell classes without modifying them.
        unsafe {
            let parent = FindWindowW(w!("Progman"), null());
            if parent.is_null()
                || GetWindowLongW(parent, GWL_EXSTYLE) as u32 & WS_EX_NOREDIRECTIONBITMAP == 0
            {
                return Err(io::Error::other(
                    "Không nhận diện được lớp Progman của desktop thử nghiệm.",
                ));
            }
            let icons = FindWindowExW(parent, null_mut(), w!("SHELLDLL_DefView"), null());
            if icons.is_null() || GetWindowLongW(icons, GWL_EXSTYLE) as u32 & WS_EX_LAYERED == 0 {
                return Err(io::Error::other(
                    "Không nhận diện được lớp biểu tượng của Explorer.",
                ));
            }
            let wallpaper = FindWindowExW(parent, icons, w!("WorkerW"), null());
            if wallpaper.is_null() {
                return Err(io::Error::other(
                    "Không tìm thấy WorkerW phía sau biểu tượng.",
                ));
            }
            let mut explorer_pid = 0;
            let mut icons_pid = 0;
            let explorer = FindWindowW(w!("Shell_TrayWnd"), null());
            let mut parent_pid = 0;
            let mut wallpaper_pid = 0;
            GetWindowThreadProcessId(explorer, &mut explorer_pid);
            GetWindowThreadProcessId(icons, &mut icons_pid);
            GetWindowThreadProcessId(parent, &mut parent_pid);
            GetWindowThreadProcessId(wallpaper, &mut wallpaper_pid);
            if explorer_pid == 0
                || explorer_pid != icons_pid
                || explorer_pid != parent_pid
                || explorer_pid != wallpaper_pid
            {
                return Err(io::Error::other(
                    "Explorer đã đổi trong lúc tìm lớp desktop.",
                ));
            }
            Ok(Self {
                parent,
                icons,
                wallpaper,
            })
        }
    }

    fn owns_layer(self, window: HWND) -> bool {
        // SAFETY: Verify the child remains underneath the actual icon layer.
        unsafe {
            GetParent(window) == self.parent
                && GetWindow(self.icons, GW_HWNDNEXT) == window
                && FindWindowExW(self.parent, window, w!("WorkerW"), null()) == self.wallpaper
        }
    }
}

struct Player {
    layer: Layer,
    media: Media,
    surface: Surface,
}

struct Surface {
    dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    size: (i32, i32),
}

impl Surface {
    fn open(size: (i32, i32)) -> io::Result<Self> {
        if size.0 <= 0 || size.1 <= 0 || i64::from(size.0) * i64::from(size.1) > 32_000_000 {
            return Err(io::Error::other(
                "Vùng kết xuất desktop vượt giới hạn thử nghiệm.",
            ));
        }
        // SAFETY: The screen DC is released on this thread, and the compatible
        // bitmap is selected only into the private memory DC.
        unsafe {
            let screen = GetDC(null_mut());
            if screen.is_null() {
                return Err(io::Error::last_os_error());
            }
            let dc = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, size.0, size.1);
            ReleaseDC(null_mut(), screen);
            if dc.is_null() || bitmap.is_null() {
                if !bitmap.is_null() {
                    DeleteObject(bitmap.cast());
                }
                if !dc.is_null() {
                    DeleteDC(dc);
                }
                return Err(io::Error::other("Không cấp phát được bề mặt desktop."));
            }
            let previous = SelectObject(dc, bitmap.cast());
            if previous.is_null() {
                DeleteObject(bitmap.cast());
                DeleteDC(dc);
                return Err(io::Error::other("Không chọn được bộ đệm vào DC."));
            }
            Ok(Self {
                dc,
                bitmap,
                previous,
                size,
            })
        }
    }

    fn present(&self, window: HWND, media: &Media) -> io::Result<()> {
        let size = SIZE {
            cx: self.size.0,
            cy: self.size.1,
        };
        let bounds = RECT {
            left: 0,
            top: 0,
            right: size.cx,
            bottom: size.cy,
        };
        let source = POINT { x: 0, y: 0 };
        let alpha = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: 0,
        };
        // SAFETY: The DC holds a full frame-sized bitmap; all other inputs
        // stay alive through the synchronous layered update.
        unsafe {
            FillRect(self.dc, &bounds, GetStockObject(BLACK_BRUSH as i32).cast());
        }
        media.paint(self.dc, fill_rect(media.size(), self.size));
        if unsafe {
            UpdateLayeredWindow(
                window,
                null_mut(),
                null(),
                &size,
                self.dc,
                &source,
                0,
                &alpha,
                ULW_ALPHA,
            )
        } == 0
        {
            return Err(io::Error::other(format!(
                "Không trình bày được khung lên desktop. {}",
                io::Error::last_os_error()
            )));
        }
        Ok(())
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        // SAFETY: Restore the original selection before deleting the bitmap and DC.
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap.cast());
            DeleteDC(self.dc);
        }
    }
}

fn fill_rect(source: (i32, i32), target: (i32, i32)) -> [i32; 4] {
    let (w, h) = (i64::from(source.0), i64::from(source.1));
    let (tw, th) = (i64::from(target.0), i64::from(target.1));
    let (dw, dh) = if w * th > h * tw {
        (w * th / h, th)
    } else {
        (tw, h * tw / w)
    };
    [
        ((tw - dw) / 2) as i32,
        ((th - dh) / 2) as i32,
        dw as i32,
        dh as i32,
    ]
}

fn timer(window: HWND, delay: Duration) -> io::Result<()> {
    // SAFETY: This timer belongs to the live renderer window and UI thread.
    if unsafe {
        SetTimer(
            window,
            TIMER,
            delay.as_millis().clamp(16, 60000) as u32,
            None,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn step(window: HWND) -> io::Result<()> {
    PLAYER.with(|slot| {
        let mut slot = slot
            .try_borrow_mut()
            .map_err(|_| io::Error::other("Đang cập nhật khung."))?;
        let player = slot
            .as_mut()
            .ok_or_else(|| io::Error::other("Thiếu tiến trình phát."))?;
        if !player.layer.owns_layer(window) {
            return Err(io::Error::other("Explorer đã đổi vị trí lớp hình nền."));
        }
        let mut bounds = RECT::default();
        // SAFETY: The parent rect output is writable and the attached HWND is valid.
        if unsafe { GetClientRect(player.layer.parent, &mut bounds) } == 0
            || bounds.right <= 0
            || bounds.bottom <= 0
        {
            return Err(io::Error::other(
                "Lớp hình nền không còn kích thước hợp lệ.",
            ));
        }
        let size = (bounds.right, bounds.bottom);
        if player.surface.size != size {
            player.surface = Surface::open(size)?;
        }
        player.media.next()?;
        player.surface.present(window, &player.media)?;
        timer(window, player.media.delay())?;
        Ok(())
    })
}

unsafe extern "system" fn window_proc(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match message {
        WM_NCHITTEST => HTTRANSPARENT as isize,
        WM_ERASEBKGND => 1,
        WM_TIMER if wparam == TIMER => {
            if let Err(error) = step(window) {
                FAILURE.with(|slot| *slot.borrow_mut() = Some(error));
                // SAFETY: This thread owns the renderer window being torn down.
                unsafe { DestroyWindow(window) };
            }
            0
        }
        WM_DESTROY => {
            // SAFETY: The renderer message loop and timer belong to this thread.
            unsafe {
                KillTimer(window, TIMER);
                PostQuitMessage(0);
            }
            0
        }
        _ => {
            // SAFETY: Pass through the original arguments supplied by Windows.
            unsafe { DefWindowProcW(window, message, wparam, lparam) }
        }
    }
}

fn play(media: Media) -> io::Result<()> {
    let layer = Layer::locate()?;
    let mut bounds = RECT::default();
    // SAFETY: Progman is live and the output RECT is writable.
    if unsafe { GetClientRect(layer.parent, &mut bounds) } == 0
        || bounds.right <= 0
        || bounds.bottom <= 0
    {
        return Err(io::Error::other("Không đọc được kích thước desktop."));
    }
    // SAFETY: The module handle has process lifetime.
    let instance = unsafe { GetModuleHandleW(null()) };
    let class = WNDCLASSW {
        lpfnWndProc: Some(window_proc),
        hInstance: instance,
        lpszClassName: CLASS,
        ..WNDCLASSW::default()
    };
    // SAFETY: The class and callback satisfy Win32's ABI.
    if unsafe { RegisterClassW(&class) } == 0 {
        return Err(io::Error::last_os_error());
    }
    let delay = media.delay();
    let surface = Surface::open((bounds.right, bounds.bottom))?;
    PLAYER.with(|slot| {
        *slot.borrow_mut() = Some(Player {
            layer,
            media,
            surface,
        })
    });
    // SAFETY: Create a hidden window owned by this process. Windows may reject
    // direct creation under a window owned by another process.
    let window = unsafe {
        CreateWindowExW(
            WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE,
            CLASS,
            w!(""),
            WS_POPUP | WS_DISABLED,
            0,
            0,
            bounds.right,
            bounds.bottom,
            null_mut(),
            null_mut(),
            instance,
            null(),
        )
    };
    if window.is_null() {
        return Err(io::Error::other(format!(
            "Không tạo được cửa sổ kết xuất. {}",
            io::Error::last_os_error()
        )));
    }
    let setup = || -> io::Result<()> {
        // SAFETY: Place only our own child immediately beneath the icon layer,
        // verify placement while hidden, and show without stealing activation.
        unsafe {
            SetWindowLongW(window, GWL_STYLE, (WS_CHILD | WS_DISABLED) as i32);
            SetParent(window, layer.parent);
            if GetParent(window) != layer.parent
                || SetWindowPos(
                    window,
                    layer.icons,
                    0,
                    0,
                    bounds.right,
                    bounds.bottom,
                    SWP_NOACTIVATE,
                ) == 0
                || !layer.owns_layer(window)
            {
                return Err(io::Error::other(
                    "Không gắn được cửa sổ bên dưới lớp biểu tượng.",
                ));
            }
        }
        PLAYER.with(|slot| {
            let slot = slot.borrow();
            let player = slot
                .as_ref()
                .ok_or_else(|| io::Error::other("Thiếu bộ đệm kết xuất."))?;
            player.surface.present(window, &player.media)
        })?;
        // SAFETY: The bitmap is populated and the child has been verified.
        unsafe {
            if SetWindowPos(
                window,
                null_mut(),
                0,
                0,
                0,
                0,
                SWP_SHOWWINDOW | SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOMOVE | SWP_NOSIZE,
            ) == 0
            {
                return Err(io::Error::other(format!(
                    "Không hiện được lớp kết xuất đã gắn. {}",
                    io::Error::last_os_error()
                )));
            }
        }
        timer(window, delay)?;
        println!("ready {}", window as usize);
        io::stdout().flush()?;
        let mut message = MSG::default();
        loop {
            // SAFETY: GetMessageW writes a complete MSG for this thread.
            let read = unsafe { GetMessageW(&mut message, null_mut(), 0, 0) };
            if read < 0 {
                return Err(io::Error::last_os_error());
            }
            if read == 0 {
                break;
            }
            // SAFETY: The MSG came from this thread's message queue.
            unsafe { DispatchMessageW(&message) };
        }
        // A destroyed desktop parent is an unexpected exit, so the tray can re-evaluate.
        Err(FAILURE
            .with(|slot| slot.borrow_mut().take())
            .unwrap_or_else(|| io::Error::other("Lớp desktop đã đóng.")))
    };
    let result = setup();
    // SAFETY: Failure before or during the loop must tear down this thread's child.
    unsafe {
        if IsWindow(window) != 0 {
            DestroyWindow(window);
        }
    }
    PLAYER.with(|slot| *slot.borrow_mut() = None);
    result
}

fn check_size(width: u32, height: u32) -> io::Result<()> {
    if width == 0
        || height == 0
        || width > 8192
        || height > 8192
        || u64::from(width) * u64::from(height) > MAX_PIXELS
    {
        return Err(io::Error::other(
            "Kích thước khung vượt giới hạn thử nghiệm.",
        ));
    }
    Ok(())
}

fn terminated(value: &OsStr) -> io::Result<Vec<u16>> {
    let mut text: Vec<_> = value.encode_wide().collect();
    if text.contains(&0) || text.len() >= 32768 {
        return Err(io::Error::other("Đường dẫn không hợp lệ."));
    }
    text.push(0);
    Ok(text)
}

fn extension(path: &Path, kind: &str) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(kind))
}

fn local_path(path: &Path) -> io::Result<PathBuf> {
    let absolute = std::fs::canonicalize(path)?;
    let units: Vec<_> = absolute.as_os_str().encode_wide().collect();
    let local = units.strip_prefix(&[92, 92, 63, 92])
        .filter(|units| matches!(units, [drive, 58, 92, ..] if *drive <= 127 && (*drive as u8).is_ascii_alphabetic()))
        .ok_or_else(|| io::Error::other("Hình nền động cần tệp trên ổ cục bộ."))?;
    let root = [local[0], 58, 92, 0];
    // SAFETY: root is a terminated drive root. Reject network and unknown drives.
    let kind = unsafe { GetDriveTypeW(root.as_ptr()) };
    if !matches!(kind, 2 | 3) {
        return Err(io::Error::other("Ổ đĩa không phải ổ cục bộ."));
    }
    Ok(OsString::from_wide(local).into())
}

pub(super) fn run() -> io::Result<()> {
    let mut args = std::env::args_os().skip(1);
    let action = args.next();
    let path = args
        .next()
        .ok_or_else(|| io::Error::other("Thiếu đường dẫn nội dung."))?;
    if args.next().is_some() {
        return Err(io::Error::other(
            "Tham số tiến trình kết xuất không hợp lệ.",
        ));
    }
    if action.as_deref() == Some(OsStr::new("--play")) {
        let mut gate = [0; GATE.len()];
        io::stdin().read_exact(&mut gate)?;
        if &gate != GATE {
            return Err(io::Error::other("Phiên điều khiển không hợp lệ."));
        }
        // SAFETY: Configure DPI awareness before creating any windows.
        unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
        return play(Media::open(&local_path(Path::new(&path))?)?);
    }
    if action.as_deref() == Some(OsStr::new("--probe")) {
        let mut media = Media::open(&local_path(Path::new(&path))?)?;
        let (width, height) = media.size();
        media.next()?;
        println!("decoded {width} {height} {}", media.delay().as_millis());
        return Ok(());
    }
    Err(io::Error::other("Dùng --probe để kiểm tra giải mã."))
}
