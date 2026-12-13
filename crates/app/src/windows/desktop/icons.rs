use std::ffi::OsString;
use std::io;
use std::mem::size_of;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::thread::{self, JoinHandle};

use customize_windows_core::icons::{Kind, SystemIcon};
use windows_sys::Win32::Foundation::{HWND, MAX_PATH, RECT};
use windows_sys::Win32::UI::Controls::Dialogs::*;
use windows_sys::Win32::UI::Shell::{
    BIF_NEWDIALOGSTYLE, BIF_RETURNONLYFSDIRS, BROWSEINFOW, SHBrowseForFolderW,
    SHGetPathFromIDListEx,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use super::{ICONS_FINISHED, wide};
use crate::windows::icons::{
    self, Entry, Item, Job, Outcome, Status, SystemEntry, SystemStatus, pick_folder_apartment,
};

pub(super) const SHORTCUT: usize = 151;
pub(super) const FOLDER: usize = 152;
pub(super) const SAVED: usize = 153;
pub(super) const CHOOSE: usize = 154;
pub(super) const IMPORT: usize = 155;
pub(super) const LIBRARY: usize = 156;
pub(super) const LIST_REFRESH: usize = 157;
pub(super) const REFRESH: usize = 158;
pub(super) const REAPPLY: usize = 159;
pub(super) const RESTORE: usize = 160;
pub(super) const APPLY: usize = 161;
pub(super) const DETAILS: usize = 162;
pub(super) const RESTORE_ALL: usize = 163;
pub(super) const TAB_FILES: usize = 430;
pub(super) const TAB_SYSTEM: usize = 431;
pub(super) const SYS_CARD_BASE: usize = 432;
pub(super) const SYS_CARD_LAST: usize = SYS_CARD_BASE + SystemIcon::ALL.len() - 1;
pub(super) const SYS_APPLY: usize = 438;
pub(super) const SYS_RESTORE: usize = 439;
pub(super) const SYS_RESTORE_ALL: usize = 440;
pub(super) const SYS_REFRESH: usize = 441;

pub(super) fn handles_command(id: usize) -> bool {
    (SHORTCUT..=RESTORE_ALL).contains(&id) || (TAB_FILES..=SYS_REFRESH).contains(&id)
}

pub(super) struct Panel {
    pub supported: bool,
    pub system_tab: bool,
    pub rows: Vec<Entry>,
    pub system_rows: Vec<SystemEntry>,
    pub current: Option<Item>,
    pub selected_system: SystemIcon,
    pub icon: Option<PathBuf>,
    pub imported: Vec<PathBuf>,
    pub detail: String,
    pub failed: bool,
    worker: Option<JoinHandle<Outcome>>,
}

impl Panel {
    pub(super) fn new(supported: bool) -> Self {
        Self {
            supported,
            system_tab: false,
            rows: Vec::new(),
            system_rows: Vec::new(),
            current: None,
            selected_system: SystemIcon::ThisPc,
            icon: None,
            imported: Vec::new(),
            detail: if supported {
                String::new()
            } else {
                "Biểu tượng yêu cầu Windows 11 25H2 hoặc 26H2 x64.".into()
            },
            failed: false,
            worker: None,
        }
    }

    pub(super) fn selected_system_entry(&self) -> Option<&SystemEntry> {
        self.system_rows
            .iter()
            .find(|entry| entry.icon == self.selected_system)
    }

    pub(super) fn system_saved_count(&self) -> usize {
        self.system_rows.iter().filter(|e| e.can_restore).count()
    }

    pub(super) fn busy(&self) -> bool {
        self.worker.is_some()
    }

    pub(super) fn enabled(&self) -> bool {
        self.supported && !self.busy()
    }

    pub(super) fn selected_entry(&self) -> Option<&Entry> {
        let selected = self.current.as_ref()?;
        self.rows.iter().find(|row| row.item == *selected)
    }

    pub(super) fn refresh(&mut self, window: HWND) {
        self.start(window, Job::Read);
    }

    fn start(&mut self, window: HWND, job: Job) {
        if !self.enabled() {
            return;
        }
        self.detail.clear();
        self.failed = false;
        let owner = window as usize;
        match thread::Builder::new().spawn(move || {
            let result = icons::execute(job);
            // SAFETY: The UI keeps this window alive until the worker completes.
            unsafe { PostMessageW(owner as HWND, ICONS_FINISHED, 0, 0) };
            result
        }) {
            Ok(worker) => self.worker = Some(worker),
            Err(error) => self.error(error),
        }
    }

    pub(super) fn finish(&mut self) {
        let Some(worker) = self.worker.take() else {
            return;
        };
        let Ok(output) = worker.join() else {
            self.detail = "Thao tác bị gián đoạn. Làm mới danh sách để kiểm tra mốc.".into();
            self.failed = true;
            return;
        };
        if let Some(rows) = output.rows {
            self.rows = rows;
        }
        if let Some(system_rows) = output.system_rows {
            self.system_rows = system_rows;
        }
        if let Some(item) = output.selected {
            self.current = Some(item);
        }
        if let Some(imports) = output.imports {
            self.imported = imports;
        }
        self.detail = output.detail;
        self.failed = output.failed;
    }

    fn error(&mut self, error: io::Error) {
        self.detail = error.to_string();
        self.failed = true;
    }

    fn select_icon(&mut self, path: PathBuf) {
        self.icon = Some(path);
        self.detail.clear();
        self.failed = false;
    }

    pub(super) fn command(&mut self, owner: HWND, button: HWND, id: usize) {
        let result = match id {
            SHORTCUT => {
                pick_file(owner, w!("Shortcut Windows\0*.lnk\0Tất cả tệp\0*.*\0")).map(|path| {
                    if let Some(path) = path {
                        self.start(
                            owner,
                            Job::Select(Item {
                                path,
                                kind: Kind::Shortcut,
                            }),
                        );
                    }
                })
            }
            FOLDER => pick_folder(owner, w!("Chọn thư mục cần đổi biểu tượng")).map(|path| {
                if let Some(path) = path {
                    self.start(
                        owner,
                        Job::Select(Item {
                            path,
                            kind: Kind::Folder,
                        }),
                    );
                }
            }),
            IMPORT => pick_folder(owner, w!("Chọn thư mục chứa bộ ICO")).map(|path| {
                if let Some(path) = path {
                    self.start(owner, Job::Import(path));
                }
            }),
            CHOOSE => pick_file(owner, w!("Tệp biểu tượng ICO\0*.ico\0")).map(|path| {
                if let Some(path) = path {
                    self.select_icon(path);
                }
            }),
            SAVED => {
                let labels = self.rows.iter().map(|entry| {
                    format!(
                        "{} · {} · {}",
                        file_name(&entry.item.path),
                        status_label(entry),
                        entry.item.path.display()
                    )
                });
                if let Some(index) = popup(owner, button, labels) {
                    self.current = self.rows.get(index).map(|entry| entry.item.clone());
                    self.icon = None;
                }
                Ok(())
            }
            LIBRARY => {
                if let Some(path) = popup(
                    owner,
                    button,
                    self.imported.iter().map(|path| file_name(path)),
                )
                .and_then(|index| self.imported.get(index))
                .cloned()
                {
                    self.select_icon(path);
                }
                Ok(())
            }
            LIST_REFRESH => {
                self.refresh(owner);
                Ok(())
            }
            APPLY | REAPPLY if self.current.is_some() => {
                let icon = if id == REAPPLY {
                    self.selected_entry().map(|entry| entry.icon.clone())
                } else {
                    self.icon.clone()
                };
                if let (Some(item), Some(icon)) = (self.current.clone(), icon) {
                    self.start(
                        owner,
                        Job::Apply {
                            item,
                            icon,
                            reapply: id == REAPPLY,
                        },
                    );
                }
                Ok(())
            }
            RESTORE | REFRESH => {
                if let Some(item) = self.current.clone() {
                    self.start(
                        owner,
                        if id == RESTORE {
                            Job::Restore(item)
                        } else {
                            Job::Refresh(item)
                        },
                    );
                }
                Ok(())
            }
            RESTORE_ALL => {
                self.start(owner, Job::RestoreAll);
                Ok(())
            }
            TAB_FILES => {
                self.system_tab = false;
                Ok(())
            }
            TAB_SYSTEM => {
                self.system_tab = true;
                if self.system_rows.is_empty() {
                    self.refresh(owner);
                }
                Ok(())
            }
            SYS_CARD_BASE..=SYS_CARD_LAST => {
                if let Some(&sys) = SystemIcon::ALL.get(id - SYS_CARD_BASE) {
                    self.selected_system = sys;
                    self.detail.clear();
                    self.failed = false;
                }
                Ok(())
            }
            SYS_APPLY => {
                if let Some(ico_path) = self.icon.clone() {
                    self.start(
                        owner,
                        Job::ApplySystem {
                            icon: self.selected_system,
                            ico_path,
                        },
                    );
                }
                Ok(())
            }
            SYS_RESTORE => {
                self.start(owner, Job::RestoreSystem(self.selected_system));
                Ok(())
            }
            SYS_RESTORE_ALL => {
                self.start(owner, Job::RestoreAllSystem);
                Ok(())
            }
            SYS_REFRESH => {
                self.start(owner, Job::RefreshSystem);
                Ok(())
            }
            DETAILS => {
                let text = wide(&self.detail);
                // SAFETY: This modal call uses a live owner and a terminated buffer.
                unsafe {
                    MessageBoxW(
                        owner,
                        text.as_ptr(),
                        w!("Chi tiết biểu tượng"),
                        MB_OK | MB_ICONINFORMATION,
                    )
                };
                Ok(())
            }
            _ => Ok(()),
        };
        if let Err(error) = result {
            self.error(error);
        }
    }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or(path.as_os_str())
        .to_string_lossy()
        .into_owned()
}

pub(super) fn status_label(entry: &Entry) -> &'static str {
    match entry.status {
        Status::Applied if entry.icon_missing => "Thiếu tệp ICO",
        Status::Applied => "Đã áp dụng",
        Status::Reapply => "Cần áp dụng lại",
        Status::Pending => "Lần ghi dở dang",
        Status::Conflict => "Cần kiểm tra mục",
        Status::Missing => "Mục không còn tồn tại",
    }
}

pub(super) fn system_status_label(status: SystemStatus) -> &'static str {
    match status {
        SystemStatus::Default => "Mặc định Windows",
        SystemStatus::Applied => "Đã tùy biến",
        SystemStatus::Pending => "Lần ghi dở dang",
        SystemStatus::Conflict => "Cần kiểm tra",
    }
}

fn popup(owner: HWND, button: HWND, labels: impl Iterator<Item = String>) -> Option<usize> {
    // SAFETY: Win32 copies each text label. The menu and anchor rectangle
    // belong to this GUI thread and the command is returned synchronously.
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        for (index, label) in labels.enumerate() {
            AppendMenuW(menu, MF_STRING, index + 1, wide(&label).as_ptr());
        }
        let mut rect = RECT::default();
        let command = if GetWindowRect(button, &mut rect) != 0 {
            TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_NONOTIFY,
                rect.left,
                rect.bottom,
                0,
                owner,
                null_mut(),
            )
        } else {
            0
        };
        DestroyMenu(menu);
        (command as usize).checked_sub(1)
    }
}

fn pick_file(owner: HWND, filter: *const u16) -> io::Result<Option<PathBuf>> {
    let mut path = vec![0u16; 32768];
    let mut options = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: owner,
        lpstrFilter: filter,
        nFilterIndex: 1,
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        Flags: OFN_EXPLORER
            | OFN_FILEMUSTEXIST
            | OFN_PATHMUSTEXIST
            | OFN_NOCHANGEDIR
            | OFN_NODEREFERENCELINKS,
        ..OPENFILENAMEW::default()
    };
    // SAFETY: Filter and path are live for this modal call. The filter is a
    // static, double-NUL-terminated list supplied by the caller.
    if unsafe { GetOpenFileNameW(&mut options) } != 0 {
        return Ok(Some(as_path(&path)));
    }
    // SAFETY: This reads the common dialog error status on this thread.
    let error = unsafe { CommDlgExtendedError() };
    if error == 0 {
        Ok(None)
    } else {
        Err(io::Error::other(format!(
            "Không mở được hộp chọn tệp. Mã Windows {error:#x}."
        )))
    }
}

fn pick_folder(owner: HWND, title: *const u16) -> io::Result<Option<PathBuf>> {
    let (_apartment, mut output) = pick_folder_apartment()?;
    let mut display_name = [0u16; MAX_PATH as usize];
    let options = BROWSEINFOW {
        hwndOwner: owner,
        pszDisplayName: display_name.as_mut_ptr(),
        lpszTitle: title,
        ulFlags: BIF_NEWDIALOGSTYLE | BIF_RETURNONLYFSDIRS,
        ..BROWSEINFOW::default()
    };
    // SAFETY: The STA and buffers are live. The result uses the COM task allocator.
    output.0 = unsafe { SHBrowseForFolderW(&options) };
    if output.0.is_null() {
        return Ok(None);
    }
    let mut path = vec![0u16; 32768];
    // SAFETY: The PIDL is live and path has the advertised UTF-16 capacity.
    if unsafe { SHGetPathFromIDListEx(output.0, path.as_mut_ptr(), path.len() as u32, 0) } != 0 {
        Ok(Some(as_path(&path)))
    } else {
        Err(io::Error::other("Chọn thư mục có đường dẫn trên ổ đĩa."))
    }
}

fn as_path(path: &[u16]) -> PathBuf {
    let end = path
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(path.len());
    OsString::from_wide(&path[..end]).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selecting_another_icon_clears_previous_error() {
        let mut panel = Panel::new(true);
        panel.select_icon(PathBuf::from("invalid.ico"));
        panel.error(io::Error::other("Tệp ICO không hợp lệ."));

        let valid = PathBuf::from("valid.ico");
        panel.select_icon(valid.clone());

        assert_eq!(panel.icon, Some(valid));
        assert!(panel.detail.is_empty());
        assert!(!panel.failed);
    }
}
