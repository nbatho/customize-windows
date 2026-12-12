use std::ffi::OsString;
use std::io;
use std::mem::size_of;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::ptr::null_mut;
use std::thread::{self, JoinHandle};

use customize_windows_core::wallpaper::{
    Changes, Monitor, Position, Slideshow, Source, SourceChoice, State,
};
use windows_sys::Win32::Foundation::{HWND, MAX_PATH, RECT};
use windows_sys::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Shell::{
    BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, SHBrowseForFolderW,
    SHGetPathFromIDListEx,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use crate::windows::wallpaper::{self as service, Job, Outcome, View};

use super::{WALLPAPER_FINISHED, wide};

pub(super) const MONITOR: usize = 140;
pub(super) const PICTURE: usize = 141;
pub(super) const FOLDER: usize = 142;
pub(super) const POSITION: usize = 143;
pub(super) const COLOR: usize = 144;
pub(super) const INTERVAL: usize = 145;
pub(super) const SHUFFLE: usize = 146;
pub(super) const REFRESH: usize = 147;
pub(super) const RESTORE: usize = 148;
pub(super) const APPLY: usize = 149;
pub(super) const DETAILS: usize = 150;
pub(super) const COMMANDS: std::ops::RangeInclusive<usize> = MONITOR..=DETAILS;

const INTERVALS: [(u32, &str); 6] = [
    (60_000, "1 phút"),
    (600_000, "10 phút"),
    (1_800_000, "30 phút"),
    (3_600_000, "1 giờ"),
    (21_600_000, "6 giờ"),
    (86_400_000, "1 ngày"),
];

pub(super) fn position_label(position: Position) -> &'static str {
    match position {
        Position::Center => "Giữa",
        Position::Tile => "Lát",
        Position::Stretch => "Kéo giãn",
        Position::Fit => "Vừa khung",
        Position::Fill => "Lấp đầy",
        Position::Span => "Trải rộng",
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ActiveSource {
    Picture,
    Slideshow,
    Solid,
}

pub(super) struct Panel {
    pub supported: bool,
    pub view: Option<View>,
    pub changes: Changes,
    pub monitor: Option<OsString>,
    pub status: String,
    worker: Option<JoinHandle<Outcome>>,
}

impl Panel {
    pub(super) fn new(supported: bool) -> Self {
        Self {
            supported,
            view: None,
            changes: Changes::default(),
            monitor: None,
            status: if supported {
                String::new()
            } else {
                "Hình nền tĩnh yêu cầu Windows 11 25H2 hoặc 26H2 x64.".into()
            },
            worker: None,
        }
    }

    pub(super) fn busy(&self) -> bool {
        self.worker.is_some()
    }

    pub(super) fn enabled(&self) -> bool {
        self.view.is_some() && !self.busy()
    }

    pub(super) fn com_available(&self) -> bool {
        self.enabled() && self.view.as_ref().is_some_and(|view| !view.fallback)
    }

    pub(super) fn restore_available(&self) -> bool {
        self.enabled() && self.view.as_ref().is_some_and(|view| view.saved)
    }

    pub(super) fn refresh(&mut self, window: HWND) {
        self.start(window, Job::Read);
    }

    fn start(&mut self, window: HWND, job: Job) {
        if !self.supported || self.busy() {
            return;
        }
        self.status.clear();
        let owner = window as usize;
        match thread::Builder::new().spawn(move || {
            let result = service::execute(job);
            // SAFETY: The UI keeps its window alive until this worker completes.
            unsafe { PostMessageW(owner as HWND, WALLPAPER_FINISHED, 0, 0) };
            result
        }) {
            Ok(worker) => self.worker = Some(worker),
            Err(error) => self.status = format!("Không mở được luồng xử lý hình nền. {error}"),
        }
    }

    pub(super) fn finish(&mut self) -> Option<State> {
        let worker = self.worker.take()?;
        let Ok(outcome) = worker.join() else {
            self.status = "Xử lý hình nền bị gián đoạn. Hãy làm mới để kiểm tra mốc.".into();
            return None;
        };
        self.status = outcome.status;
        if outcome.succeeded && !self.status.is_empty() {
            self.changes = Changes::default();
        }
        if self
            .view
            .as_ref()
            .zip(outcome.view.as_ref())
            .is_some_and(|(previous, next)| previous.monitors != next.monitors)
        {
            self.monitor = None;
            // This image was staged before the topology changed. Ask the
            // user to select it again instead of silently retargeting it.
            if matches!(self.changes.source, Some(SourceChoice::Picture { .. })) {
                self.changes.source = None;
            }
        }
        self.view = outcome.view;
        outcome.conflict
    }

    pub(super) fn restore(&mut self, window: HWND, observed: Option<State>) {
        if let Some(view) = &self.view {
            self.start(
                window,
                Job::Restore {
                    monitors: view.monitors.clone(),
                    observed,
                },
            );
        }
    }

    pub(super) fn selected_color(&self) -> Option<u32> {
        self.changes
            .color
            .or_else(|| self.view.as_ref().map(|view| view.state.color))
    }

    pub(super) fn selected_position(&self) -> Option<Position> {
        self.changes
            .position
            .or_else(|| self.view.as_ref().map(|view| view.state.layout.position))
    }

    pub(super) fn active_source(&self) -> ActiveSource {
        match (
            &self.changes.source,
            self.view.as_ref().map(|view| &view.state.source),
        ) {
            (Some(SourceChoice::Slideshow(_)), _) => ActiveSource::Slideshow,
            (Some(SourceChoice::Picture { .. }), _) => ActiveSource::Picture,
            (None, _) if self.changes.color.is_some() => ActiveSource::Solid,
            (None, Some(Source::Slideshow(_))) => ActiveSource::Slideshow,
            (None, Some(Source::Solid)) => ActiveSource::Solid,
            _ => ActiveSource::Picture,
        }
    }

    pub(super) fn slide(&self) -> Option<&Slideshow> {
        match &self.changes.source {
            Some(SourceChoice::Slideshow(slide)) => Some(slide),
            Some(SourceChoice::Picture { .. }) => None,
            None => match &self.view.as_ref()?.state.source {
                Source::Slideshow(slide) => Some(slide),
                _ => None,
            },
        }
    }

    pub(super) fn monitor_text(&self) -> String {
        self.monitor
            .as_ref()
            .and_then(|id| {
                self.view
                    .as_ref()?
                    .monitors
                    .iter()
                    .enumerate()
                    .find(|(_, monitor)| &monitor.id == id)
            })
            .map(|(index, monitor)| monitor_name(index, monitor))
            .unwrap_or_else(|| "Tất cả màn hình".into())
    }

    pub(super) fn interval_text(&self) -> Option<String> {
        let interval = self.slide()?.interval;
        Some(
            INTERVALS
                .iter()
                .find(|(value, _)| *value == interval)
                .map_or_else(
                    || format!("{} giây", interval / 1000),
                    |(_, label)| (*label).into(),
                ),
        )
    }

    pub(super) fn command(&mut self, window: HWND, button: HWND, id: usize) {
        let result = match id {
            REFRESH => {
                self.refresh(window);
                Ok(())
            }
            RESTORE => {
                self.restore(window, None);
                Ok(())
            }
            APPLY => {
                if let Some(view) = &self.view {
                    self.start(
                        window,
                        Job::Apply {
                            monitors: view.monitors.clone(),
                            changes: self.changes.clone(),
                        },
                    );
                }
                Ok(())
            }
            DETAILS => {
                show_details(window, &self.status);
                Ok(())
            }
            MONITOR => {
                if let Some(view) = &self.view {
                    let mut labels = vec!["Tất cả màn hình".into()];
                    labels.extend(
                        view.monitors
                            .iter()
                            .enumerate()
                            .map(|(index, monitor)| monitor_name(index, monitor)),
                    );
                    let selected = view
                        .monitors
                        .iter()
                        .position(|monitor| Some(&monitor.id) == self.monitor.as_ref())
                        .map_or(0, |index| index + 1);
                    if let Some(item) = popup(
                        window,
                        button,
                        labels.iter().map(String::as_str),
                        Some(selected),
                    ) {
                        self.monitor = item
                            .checked_sub(1)
                            .and_then(|index| view.monitors.get(index))
                            .map(|monitor| monitor.id.clone());
                        if let Some(SourceChoice::Picture { monitor, .. }) =
                            &mut self.changes.source
                        {
                            *monitor = self.monitor.clone();
                        }
                    }
                }
                Ok(())
            }
            PICTURE => pick_picture(window, self.view.as_ref().is_some_and(|view| view.fallback))
                .map(|path| {
                    if let Some(path) = path {
                        self.changes.source = Some(SourceChoice::Picture {
                            monitor: self.monitor.clone(),
                            path,
                        });
                        self.status.clear();
                    }
                }),
            FOLDER => pick_folder(window).map(|folder| {
                if let Some(folder) = folder {
                    self.changes.source = Some(SourceChoice::Slideshow(Slideshow {
                        items: vec![folder],
                        interval: self.slide().map_or(INTERVALS[0].0, |slide| slide.interval),
                        shuffle: self.slide().is_some_and(|slide| slide.shuffle),
                    }));
                    self.status.clear();
                }
            }),
            POSITION => {
                let selected = self.selected_position().map(|position| position as usize);
                if let Some(item) = popup(
                    window,
                    button,
                    Position::ALL.into_iter().map(position_label),
                    selected,
                ) {
                    self.changes.position = Position::ALL.get(item).copied();
                    self.status.clear();
                }
                Ok(())
            }
            INTERVAL => {
                if let Some(mut slide) = self.slide().cloned() {
                    let selected = INTERVALS
                        .iter()
                        .position(|(interval, _)| *interval == slide.interval);
                    if let Some(item) = popup(
                        window,
                        button,
                        INTERVALS.iter().map(|(_, label)| *label),
                        selected,
                    ) {
                        slide.interval = INTERVALS[item].0;
                        self.changes.source = Some(SourceChoice::Slideshow(slide));
                        self.status.clear();
                    }
                }
                Ok(())
            }
            SHUFFLE => {
                if let Some(mut slide) = self.slide().cloned() {
                    slide.shuffle = !slide.shuffle;
                    self.changes.source = Some(SourceChoice::Slideshow(slide));
                    self.status.clear();
                }
                Ok(())
            }
            COLOR => pick_color(window, self.selected_color().unwrap_or(0)).map(|color| {
                if let Some(color) = color {
                    self.changes.color = Some(color);
                    self.status.clear();
                }
            }),
            _ => Ok(()),
        };
        if let Err(error) = result {
            self.status = error.to_string();
        }
    }
}

fn monitor_name(index: usize, monitor: &Monitor) -> String {
    let [left, top, right, bottom] = monitor.bounds;
    format!(
        "Màn hình {} · {} × {} ({left}, {top})",
        index + 1,
        right - left,
        bottom - top
    )
}

fn popup<'a>(
    window: HWND,
    button: HWND,
    labels: impl Iterator<Item = &'a str>,
    checked: Option<usize>,
) -> Option<usize> {
    // SAFETY: These are temporary menu resources owned by the UI thread. Win32
    // copies the label buffers, and returns a command without posting WM_COMMAND.
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        for (index, label) in labels.enumerate() {
            let flags = MF_STRING
                | if checked == Some(index) {
                    MF_CHECKED
                } else {
                    0
                };
            AppendMenuW(menu, flags, index + 1, wide(label).as_ptr());
        }
        let mut anchor = RECT::default();
        let selected = if GetWindowRect(button, &mut anchor) != 0 {
            TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY,
                anchor.left,
                anchor.bottom,
                0,
                window,
                null_mut(),
            )
        } else {
            0
        };
        DestroyMenu(menu);
        (selected as usize).checked_sub(1)
    }
}

fn dialog_result(success: i32, operation: &str) -> io::Result<bool> {
    if success != 0 {
        return Ok(true);
    }
    // SAFETY: This is the documented status query after a common dialog fails.
    let code = unsafe { CommDlgExtendedError() };
    if code == 0 {
        Ok(false)
    } else {
        Err(io::Error::other(format!(
            "{operation}. Mã hộp thoại Windows {code:#x}."
        )))
    }
}

fn pick_picture(window: HWND, fallback: bool) -> io::Result<Option<PathBuf>> {
    let mut path = vec![0u16; 32768];
    let filter = if fallback {
        w!("Ảnh BMP\0*.bmp\0")
    } else {
        w!("Tệp ảnh\0*.jpg;*.jpeg;*.png;*.bmp;*.gif;*.tif;*.tiff\0")
    };
    let mut options = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: window,
        lpstrFilter: filter,
        nFilterIndex: 1,
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER,
        ..OPENFILENAMEW::default()
    };
    // SAFETY: The owner HWND is live and all filter and output buffers stay
    // available until the modal dialog returns.
    if dialog_result(
        unsafe { GetOpenFileNameW(&mut options) },
        "Không mở được hộp chọn ảnh",
    )? {
        let end = path
            .iter()
            .position(|&unit| unit == 0)
            .unwrap_or(path.len());
        return Ok(Some(OsString::from_wide(&path[..end]).into()));
    }
    Ok(None)
}

fn pick_folder(window: HWND) -> io::Result<Option<PathBuf>> {
    // SAFETY: The UI thread initializes an STA for this dialog, balancing it
    // below. The PIDL belongs to the task allocator and is freed once.
    unsafe {
        let status = CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32);
        if status < 0 {
            return Err(io::Error::from_raw_os_error(status));
        }
        let mut display_name = [0u16; MAX_PATH as usize];
        let options = BROWSEINFOW {
            hwndOwner: window,
            pszDisplayName: display_name.as_mut_ptr(),
            lpszTitle: w!("Chọn thư mục ảnh trình chiếu"),
            ulFlags: BIF_NEWDIALOGSTYLE | BIF_RETURNONLYFSDIRS,
            ..BROWSEINFOW::default()
        };
        let list = SHBrowseForFolderW(&options);
        let result = if list.is_null() {
            Ok(None)
        } else {
            let mut path = vec![0u16; 32768];
            let success = SHGetPathFromIDListEx(list, path.as_mut_ptr(), path.len() as u32, 0);
            CoTaskMemFree(list.cast());
            if success != 0 {
                let end = path
                    .iter()
                    .position(|&unit| unit == 0)
                    .unwrap_or(path.len());
                Ok(Some(OsString::from_wide(&path[..end]).into()))
            } else {
                Err(io::Error::other(
                    "Thư mục phải có đường dẫn trên hệ thống tệp.",
                ))
            }
        };
        CoUninitialize();
        result
    }
}

fn pick_color(window: HWND, initial: u32) -> io::Result<Option<u32>> {
    let mut custom = [0; 16];
    let mut options = CHOOSECOLORW {
        lStructSize: size_of::<CHOOSECOLORW>() as u32,
        hwndOwner: window,
        rgbResult: initial,
        lpCustColors: custom.as_mut_ptr(),
        Flags: CC_RGBINIT | CC_FULLOPEN,
        ..CHOOSECOLORW::default()
    };
    // SAFETY: Win32 writes into the 16 COLORREF slots for this modal call.
    Ok(dialog_result(
        unsafe { ChooseColorW(&mut options) },
        "Không mở được hộp chọn màu",
    )?
    .then_some(options.rgbResult))
}

pub(super) fn confirm_restore(window: HWND) -> bool {
    // SAFETY: This modal dialog uses static, terminated strings and a live owner.
    unsafe {
        MessageBoxW(
            window,
            w!(
                "Hình nền đã thay đổi kể từ lần ghi trước hoặc thao tác trước bị gián đoạn. Bạn có muốn đưa các mục đã lưu về trạng thái gốc?"
            ),
            w!("Xác nhận khôi phục hình nền"),
            MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
        ) == IDYES
    }
}

fn show_details(window: HWND, message: &str) {
    let text = wide(message);
    // SAFETY: The UTF-16 buffer lives until the dialog closes.
    unsafe {
        MessageBoxW(
            window,
            text.as_ptr(),
            w!("Chi tiết hình nền"),
            MB_OK | MB_ICONINFORMATION,
        )
    };
}
