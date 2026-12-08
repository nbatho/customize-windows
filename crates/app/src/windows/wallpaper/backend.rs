use std::collections::BTreeMap;
use std::ffi::OsString;
use std::io;
use std::mem::size_of;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use customize_windows_core::wallpaper::{Layout, Monitor, Position, Scope, Source, State, bmp};
use windows_sys::Win32::Foundation::{
    ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND, ERROR_SUCCESS, MAX_PATH,
};
use windows_sys::Win32::Graphics::Gdi::COLOR_DESKTOP;
use windows_sys::Win32::Graphics::Gdi::{
    DISPLAY_DEVICE_ACTIVE, DISPLAY_DEVICE_PRIMARY_DEVICE, DISPLAY_DEVICEW, EnumDisplayDevicesW,
    GetSysColor,
};
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::Shell::{DSS_DISABLED_BY_REMOTE_SESSION, DSS_ENABLED, DSS_SLIDESHOW};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EDD_GET_DEVICE_INTERFACE_NAME, GetSystemMetrics, SM_CMONITORS, SM_CXSCREEN, SM_CYSCREEN,
    SPI_GETDESKWALLPAPER, SPI_SETDESKWALLPAPER, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE,
    SystemParametersInfoW,
};
use windows_sys::w;

use super::com::{self, Desktop};

const DESKTOP: *const u16 = w!("Control Panel\\Desktop");
const WALLPAPERS: *const u16 =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Wallpapers");
const STYLE: *const u16 = w!("WallpaperStyle");
const TILE: *const u16 = w!("TileWallpaper");

pub(super) enum Backend {
    Com(Desktop),
    Spi,
}

impl Backend {
    pub(super) fn open(fallback: Option<bool>) -> io::Result<Self> {
        if fallback == Some(true) {
            return Ok(Self::Spi);
        }
        match Desktop::open() {
            Ok(com) => Ok(Self::Com(com)),
            Err(_) if fallback.is_none() => Ok(Self::Spi),
            Err(error) => Err(context("Không mở được COM để dùng mốc khôi phục", error)),
        }
    }

    pub(super) fn fallback(&self) -> bool {
        matches!(self, Self::Spi)
    }

    pub(super) fn monitors(&self) -> io::Result<Vec<Monitor>> {
        let monitors = match self {
            Self::Com(com) => com.monitors()?,
            Self::Spi => vec![spi_monitor()?],
        };
        if monitors.is_empty() {
            return Err(io::Error::other("Windows chưa báo màn hình đang kết nối."));
        }
        Ok(monitors)
    }

    pub(super) fn check_topology(&self, expected: &[Monitor]) -> io::Result<()> {
        if self.monitors()? != expected {
            return Err(io::Error::other(
                "Cấu hình màn hình đã đổi. Hãy làm mới và chọn lại.",
            ));
        }
        Ok(())
    }

    pub(super) fn read(&self, monitors: &[Monitor]) -> io::Result<State> {
        let mode = background_type()?;
        let style = layout_value(STYLE)?;
        let tile = layout_value(TILE)?;
        let (source, position, color) = match self {
            Self::Com(com) => {
                if !matches!(mode, Some(0..=2)) {
                    return Err(io::Error::other(
                        "Đổi Windows Spotlight hoặc chế độ nền chưa nhận diện sang Ảnh trong Windows Settings trước.",
                    ));
                }
                let status = com.status()?;
                if status & DSS_DISABLED_BY_REMOTE_SESSION != 0 {
                    return Err(io::Error::other(
                        "Windows đã tạm dừng hình nền trong phiên từ xa.",
                    ));
                }
                let source = if status & DSS_SLIDESHOW != 0 {
                    Source::Slideshow(com.slideshow()?)
                } else if mode == Some(1) || status & DSS_ENABLED == 0 {
                    Source::Solid
                } else {
                    let pictures: io::Result<BTreeMap<_, _>> = monitors
                        .iter()
                        .map(|monitor| {
                            let path = com.picture(&monitor.id)?;
                            if !path.is_absolute() {
                                return Err(io::Error::other(
                                    "Không đọc được ảnh gốc cho một màn hình.",
                                ));
                            }
                            Ok((monitor.id.clone(), path))
                        })
                        .collect();
                    Source::Pictures(pictures?)
                };
                // A cached slideshow flag can lag a Settings change. Refuse a
                // snapshot when these two sources disagree on the active mode.
                let expected_mode = match source {
                    Source::Pictures(_) => 0,
                    Source::Solid => 1,
                    Source::Slideshow(_) => 2,
                };
                if mode != Some(expected_mode) {
                    return Err(io::Error::other(
                        "Windows đang chuyển chế độ hình nền. Hãy làm mới.",
                    ));
                }
                (source, com.position()?, com.color()?)
            }
            Self::Spi => {
                if mode != Some(0) {
                    return Err(io::Error::other(
                        "COM không khả dụng. SPI chỉ dùng được khi Windows đang hiển thị một ảnh BMP dùng chung.",
                    ));
                }
                let path = spi_picture()?;
                validate_bmp(&path)?;
                let registered = desktop_text(w!("Wallpaper"), MAX_PATH as usize)?
                    .map(|text| PathBuf::from(OsString::from_wide(&text)));
                if registered.as_deref() != Some(&path) || hosted_cache(&path)? {
                    return Err(io::Error::other(
                        "SPI không xác nhận được đường dẫn ảnh BMP gốc ngoài bộ nhớ đệm của Windows.",
                    ));
                }
                let position = match (style.as_deref(), tile.as_deref()) {
                    (Some([50]), Some([48])) => Position::Stretch,
                    (Some([54]), Some([48])) => Position::Fit,
                    (Some([49, 48]), Some([48])) => Position::Fill,
                    (Some([50, 50]), Some([48])) => Position::Span,
                    (Some([48]), Some([49])) => Position::Tile,
                    (Some([48]), Some([48])) => Position::Center,
                    _ => {
                        return Err(io::Error::other(
                            "SPI không xác minh được kiểu khớp ảnh hiện tại.",
                        ));
                    }
                };
                // SAFETY: GetSysColor is a read-only desktop color query.
                let color = unsafe { GetSysColor(COLOR_DESKTOP) };
                (
                    Source::Pictures(BTreeMap::from([(monitors[0].id.clone(), path)])),
                    position,
                    color,
                )
            }
        };
        self.check_topology(monitors)?;
        Ok(State {
            source,
            layout: Layout {
                position,
                style,
                tile,
            },
            color,
        })
    }

    pub(super) fn write(
        &self,
        monitors: &[Monitor],
        before: &State,
        target: &State,
        scope: Scope,
        restoring: bool,
    ) -> io::Result<()> {
        let check = || self.check_topology(monitors);
        check()?;
        match self {
            Self::Com(com) => {
                // Leave Span before restoring individual images, or select a
                // shared image before entering Span.
                let leave_span = scope.layout
                    && before.layout.position == Position::Span
                    && target.layout.position != Position::Span;
                if leave_span {
                    com.set_position(target.layout.position)?;
                }
                if scope.source && target.source != before.source {
                    check()?;
                    match &target.source {
                        Source::Pictures(pictures) => {
                            let mut known = match &before.source {
                                Source::Pictures(paths) => Some(paths),
                                _ => None,
                            };
                            let first = pictures
                                .values()
                                .next()
                                .ok_or_else(|| io::Error::other("Thiếu ảnh để áp dụng."))?;
                            let shared = pictures.values().all(|image| image == first);
                            let global = known.is_none()
                                || (before.layout.position == Position::Span && !leave_span);
                            if global {
                                com.set_picture(None, first)?;
                                known = None;
                            }
                            if !global || !shared {
                                for (id, path) in pictures {
                                    if known.is_some_and(|known| known.get(id) == Some(path)) {
                                        continue;
                                    }
                                    check()?;
                                    com.set_picture(Some(id), path)?;
                                }
                            }
                        }
                        Source::Slideshow(slide) => match &before.source {
                            Source::Slideshow(current) if current.items == slide.items => {
                                com.set_slideshow_options(slide)?;
                            }
                            _ => com.set_slideshow(slide)?,
                        },
                        Source::Solid => com.disable_picture()?,
                    }
                }
                if scope.layout && !leave_span && target.layout.position != before.layout.position {
                    check()?;
                    com.set_position(target.layout.position)?;
                }
                if restoring && scope.layout {
                    check()?;
                    restore_layout_value(STYLE, target.layout.style.as_deref())?;
                    restore_layout_value(TILE, target.layout.tile.as_deref())?;
                }
                if scope.color && target.color != before.color {
                    check()?;
                    com.set_color(target.color)?;
                }
            }
            Self::Spi => {
                let Source::Pictures(pictures) = &target.source else {
                    return Err(io::Error::other("SPI chỉ đặt một ảnh dùng chung."));
                };
                if pictures.len() != 1
                    || target.layout != before.layout
                    || target.color != before.color
                {
                    return Err(io::Error::other(
                        "SPI chỉ đặt ảnh, vị trí và màu nền cần COM.",
                    ));
                }
                let path = pictures
                    .values()
                    .next()
                    .ok_or_else(|| io::Error::other("Thiếu ảnh SPI."))?;
                validate_bmp(path)?;
                let path = com::wide(path.as_os_str())?;
                if path.len() > MAX_PATH as usize {
                    return Err(io::Error::other("Đường dẫn ảnh BMP dài hơn giới hạn SPI."));
                }
                // SAFETY: path is a live NUL-terminated UTF-16 BMP filename.
                if unsafe {
                    SystemParametersInfoW(
                        SPI_SETDESKWALLPAPER,
                        0,
                        path.as_ptr().cast_mut().cast(),
                        SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
                    )
                } == 0
                {
                    return Err(io::Error::last_os_error());
                }
            }
        }
        check()
    }
}

pub(super) fn context(action: &str, error: io::Error) -> io::Error {
    io::Error::new(error.kind(), format!("{action}. {error}"))
}

fn background_type() -> io::Result<Option<u32>> {
    let mut value = 0u32;
    let mut length = size_of::<u32>() as u32;
    // SAFETY: Key and value names are terminated. The output is one DWORD.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            WALLPAPERS,
            w!("BackgroundType"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&mut value as *mut u32).cast(),
            &mut length,
        )
    };
    match result {
        ERROR_SUCCESS => Ok(Some(value)),
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(None),
        result => Err(io::Error::from_raw_os_error(result as i32)),
    }
}

fn layout_value(name: *const u16) -> io::Result<Option<Vec<u16>>> {
    desktop_text(name, 128)
}

fn desktop_text(name: *const u16, capacity: usize) -> io::Result<Option<Vec<u16>>> {
    let mut value = vec![0u16; capacity];
    let mut length = (value.len() * size_of::<u16>()) as u32;
    // SAFETY: The UTF-16 output capacity matches length, and name is one of
    // the static, NUL-terminated registry names used by this adapter.
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            DESKTOP,
            name,
            RRF_RT_REG_SZ,
            null_mut(),
            value.as_mut_ptr().cast(),
            &mut length,
        )
    };
    match result {
        ERROR_SUCCESS => {
            let units = length as usize / size_of::<u16>();
            if units == 0
                || units > value.len()
                || value[units - 1] != 0
                || value[..units - 1].contains(&0)
            {
                return Err(io::Error::other("Giá trị kiểu khớp ảnh không hợp lệ."));
            }
            value.truncate(units - 1);
            Ok(Some(value))
        }
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(None),
        result => Err(io::Error::from_raw_os_error(result as i32)),
    }
}

fn restore_layout_value(name: *const u16, value: Option<&[u16]>) -> io::Result<()> {
    if layout_value(name)?.as_deref() == value {
        return Ok(());
    }
    // SAFETY: The names are static and terminated. Setting REG_SZ copies the
    // local buffer synchronously, including its terminator and matching size.
    let status = unsafe {
        if let Some(value) = value {
            let text: Vec<_> = value.iter().copied().chain([0]).collect();
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                DESKTOP,
                name,
                REG_SZ,
                text.as_ptr().cast(),
                (text.len() * size_of::<u16>()) as u32,
            )
        } else {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, DESKTOP, name)
        }
    };
    if status != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(status as i32));
    }
    Ok(())
}

fn spi_monitor() -> io::Result<Monitor> {
    // SAFETY: GetSystemMetrics uses documented read-only indices.
    let count = unsafe { GetSystemMetrics(SM_CMONITORS) };
    if count != 1 {
        return Err(io::Error::other(
            "COM không khả dụng. SPI yêu cầu đúng một màn hình.",
        ));
    }
    let device = || DISPLAY_DEVICEW {
        cb: size_of::<DISPLAY_DEVICEW>() as u32,
        ..Default::default()
    };
    let mut adapter = device();
    let mut index = 0;
    // SAFETY: Each output structure is writable, with cb initialized exactly.
    unsafe {
        while EnumDisplayDevicesW(null(), index, &mut adapter, 0) != 0 {
            if adapter.StateFlags & DISPLAY_DEVICE_PRIMARY_DEVICE != 0 {
                let mut display = device();
                if EnumDisplayDevicesW(
                    adapter.DeviceName.as_ptr(),
                    0,
                    &mut display,
                    EDD_GET_DEVICE_INTERFACE_NAME,
                ) != 0
                    && display.StateFlags & DISPLAY_DEVICE_ACTIVE != 0
                {
                    let end = display
                        .DeviceID
                        .iter()
                        .position(|&unit| unit == 0)
                        .unwrap_or(display.DeviceID.len());
                    if end > 0 {
                        return Ok(Monitor {
                            id: OsString::from_wide(&display.DeviceID[..end]),
                            bounds: [
                                0,
                                0,
                                GetSystemMetrics(SM_CXSCREEN),
                                GetSystemMetrics(SM_CYSCREEN),
                            ],
                        });
                    }
                }
                break;
            }
            index += 1;
        }
    }
    Err(io::Error::other("SPI không nhận diện được màn hình chính."))
}

fn spi_picture() -> io::Result<PathBuf> {
    let mut text = [0u16; MAX_PATH as usize];
    // SAFETY: uiParam passes buffer capacity in UTF-16 code units.
    if unsafe { SystemParametersInfoW(SPI_GETDESKWALLPAPER, MAX_PATH, text.as_mut_ptr().cast(), 0) }
        == 0
    {
        return Err(io::Error::last_os_error());
    }
    let end = text
        .iter()
        .position(|&unit| unit == 0)
        .unwrap_or(text.len());
    Ok(OsString::from_wide(&text[..end]).into())
}

pub(super) fn validate_bmp(path: &Path) -> io::Result<()> {
    if !path.is_absolute() || !bmp(path) || !path.is_file() {
        return Err(io::Error::other(
            "SPI yêu cầu ảnh gốc và ảnh mới là tệp BMP còn tồn tại.",
        ));
    }
    Ok(())
}

fn hosted_cache(path: &Path) -> io::Result<bool> {
    let themes = std::env::var_os("APPDATA")
        .filter(|value| !value.is_empty())
        .map(|value| PathBuf::from(value).join("Microsoft/Windows/Themes"))
        .ok_or_else(|| {
            io::Error::other("SPI không xác định được bộ nhớ đệm hình nền của Windows.")
        })?;
    let before = std::fs::canonicalize(path)?;
    // A user who has never changed a theme can lack the cache directory.
    match std::fs::canonicalize(themes) {
        Ok(themes) => Ok(before.starts_with(themes)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

#[cfg(test)]
#[test]
#[ignore = "requires an interactive Windows 11 desktop with an identified background mode"]
fn reads_the_real_desktop_without_changing_settings() -> io::Result<()> {
    let backend = Backend::open(Some(false))?;
    let monitors = backend.monitors()?;
    let state = backend.read(&monitors)?;
    let mode = match state.source {
        Source::Pictures(_) => "picture",
        Source::Solid => "solid",
        Source::Slideshow(_) => "slideshow",
    };
    println!(
        "mode={mode} displays={} position={:?}",
        monitors.len(),
        state.layout.position
    );
    Ok(())
}
