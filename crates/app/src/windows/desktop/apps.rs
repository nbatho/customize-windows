use super::*;
use crate::windows::{app_downloads, app_install};
use customize_windows_core::app_catalog::{self, App, CATALOG, CATEGORIES};
use customize_windows_core::app_list::{AppList, MAX_CODE};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, atomic::AtomicBool};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::UI::Controls::EM_LIMITTEXT;

pub(super) const NAV: usize = 600;
const PICK: usize = 601;
const ADD: usize = 602;
const IMPORT: usize = 603;
const COPY: usize = 604;
const PREV: usize = 605;
const NEXT: usize = 606;
const DOWNLOAD: usize = 607;
const FOLDER: usize = 608;
const RETRY: usize = 609;
const STOP: usize = 610;
const CATEGORY: usize = 611;
const RESET: usize = 612;
const INSTALL_FOLDER: usize = 613;
const INSTALL_ALL: usize = 614;
const DOWNLOAD_FOLDER: usize = 615;
const REMOVE: usize = 620;
pub(super) const ROWS: usize = 5;
const INSTALL_ONE: usize = 660;
const INSTALL_LAST: usize = INSTALL_ONE + ROWS - 1;
const REMOVE_LAST: usize = REMOVE + ROWS - 1;
const ID_EDIT: usize = 630;
pub(super) const FILTER_EDIT: usize = ID_EDIT + 2;
pub(super) const CATALOG_ROWS: usize = 8;
const TOGGLE: usize = 640;
const TOGGLE_LAST: usize = TOGGLE + CATALOG_ROWS - 1;
const WEBSITE: usize = 650;
const WEBSITE_LAST: usize = WEBSITE + CATALOG_ROWS - 1;
pub(super) const UPDATE: u32 = WM_APP + 21;

#[derive(Default)]
pub(super) struct Panel {
    pub list: AppList,
    pub page: usize,
    pub message: String,
    pub failed: bool,
    pub edits: [HWND; 3],
    fonts: [EditFont; 3],
    pub browsing: bool,
    pub matches: Vec<&'static App>,
    pub catalog_page: usize,
    category: Option<&'static str>,
    results: Vec<Option<Result<Completed, String>>>,
    pub install_root: Option<PathBuf>,
    pub download_root: Option<PathBuf>,
    installing: bool,
    folder: Option<PathBuf>,
    job: Option<Job>,
}

struct Job {
    updates: Receiver<Event>,
    stop: Arc<AtomicBool>,
}

#[derive(Clone, Copy)]
enum Completed {
    Downloaded,
    Installed,
    Existing,
}

enum Event {
    Ready(PathBuf),
    Starting {
        index: usize,
        position: usize,
        total: usize,
    },
    Finished(usize, Result<Completed, String>),
    Error(String),
}

fn run_batch(
    work: Vec<(usize, String)>,
    stopping: &AtomicBool,
    tx: &mpsc::Sender<Event>,
    wake: impl Fn(),
    mut process: impl FnMut(&str) -> io::Result<Completed>,
) {
    let total = work.len();
    for (offset, (index, id)) in work.into_iter().enumerate() {
        if stopping.load(Ordering::Relaxed) {
            break;
        }
        // The list index identifies the result row. Progress is relative
        // to the selected batch, which can be a retry or a single install.
        let start = Event::Starting {
            index,
            position: offset + 1,
            total,
        };
        if tx.send(start).is_err() {
            break;
        }
        wake();
        let result = process(&id).map_err(|e| e.to_string());
        if tx.send(Event::Finished(index, result)).is_err() {
            break;
        }
    }
}

impl Panel {
    pub(super) fn busy(&self) -> bool {
        self.job.is_some()
    }

    pub(super) fn stop(&self) {
        if let Some(job) = &self.job {
            job.stop.store(true, Ordering::Relaxed);
        }
    }

    pub(super) fn reload(&mut self) {
        if !self.busy() {
            match app_downloads::load() {
                Ok(list) if list != self.list => self.set_list(list),
                Ok(_) => {}
                Err(e) => self.error(format!("Không đọc được danh sách. {e}")),
            }
        }
    }

    fn set_list(&mut self, list: AppList) {
        if !self.edits[1].is_null() && input(self.edits[1]) == self.list.code() {
            // SAFETY: Clear the previous export on its owner thread, preserving
            // any unrelated code the user has already pasted for import.
            unsafe { SetWindowTextW(self.edits[1], w!("")) };
        }
        self.results = list
            .ids()
            .iter()
            .map(|id| {
                let index = self.list.ids().iter().position(|old| old == id)?;
                self.results[index].take()
            })
            .collect();
        self.list = list;
        self.page = self.page.min(self.last_page());
        self.message.clear();
        self.failed = false;
    }

    fn error(&mut self, message: String) {
        self.message = message;
        self.failed = true;
    }

    pub(super) fn last_page(&self) -> usize {
        self.list.ids().len().saturating_sub(1) / ROWS
    }

    pub(super) fn visible(&self) -> impl Iterator<Item = (usize, &String)> {
        self.list
            .ids()
            .iter()
            .enumerate()
            .skip(self.page * ROWS)
            .take(ROWS)
    }

    pub(super) fn status(&self, index: usize) -> (&str, bool) {
        match &self.results[index] {
            Some(Ok(Completed::Downloaded)) => ("Đã tải", false),
            Some(Ok(Completed::Installed)) => ("Đã cài", false),
            Some(Ok(Completed::Existing)) => ("Đã có trên máy", false),
            Some(Err(e)) => (e, true),
            None => ("", false),
        }
    }

    pub(super) fn read_filter(&mut self) {
        self.filter(&input(self.edits[2]));
    }

    fn filter(&mut self, query: &str) {
        let folded = search::fold_vietnamese(query);
        self.matches = CATALOG
            .iter()
            .filter(|app| {
                if self
                    .category
                    .is_some_and(|category| category != app.category)
                {
                    return false;
                }
                let text = search::fold_vietnamese(&format!(
                    "{} {} {} {} {}",
                    app.name,
                    app.id,
                    app.category,
                    app.website,
                    app.source()
                ));
                folded.split_whitespace().all(|word| text.contains(word))
            })
            .collect();
        self.catalog_page = 0;
    }

    pub(super) fn catalog_rows(&self) -> impl Iterator<Item = &'static App> + '_ {
        self.matches
            .iter()
            .skip(self.catalog_page * CATALOG_ROWS)
            .take(CATALOG_ROWS)
            .copied()
    }

    pub(super) fn catalog_last(&self) -> usize {
        self.matches.len().saturating_sub(1) / CATALOG_ROWS
    }

    fn toggle(&mut self, slot: usize) -> io::Result<()> {
        let Some(app) = self.catalog_rows().nth(slot) else {
            return Ok(());
        };
        let mut next = self.list.clone();
        let removed = next.ids().iter().position(|id| id == app.id);
        if let Some(index) = removed {
            next.remove(index);
        } else {
            next.add(app.id)?;
        }
        app_downloads::save(&self.list, &next)?;
        self.set_list(next);
        if removed.is_none() {
            self.page = self.last_page();
        }
        self.message = format!(
            "{} {}.",
            if removed.is_some() {
                "Đã bỏ"
            } else {
                "Đã chọn"
            },
            app.name
        );
        Ok(())
    }

    pub(super) fn buttons(
        &self,
        x: i32,
        w: i32,
        footer: i32,
        mut add: impl FnMut(usize, Cow<'static, str>, Rect, Style, bool),
    ) {
        let ready = !self.busy();
        let has_apps = !self.list.ids().is_empty();
        let right = x + w;
        let text = Style::Text(Surface::Card);
        if self.browsing {
            add(
                CATEGORY,
                self.category.unwrap_or("Tất cả nhóm").into(),
                Rect(x + 14, 139, 152, 32),
                Style::Tonal(Surface::Card),
                true,
            );
            add(
                RESET,
                "Xóa lọc".into(),
                Rect(right - 110, 139, 96, 32),
                text,
                true,
            );
            add(
                PREV,
                "Trước".into(),
                Rect(right - 168, 203, 74, 30),
                text,
                self.catalog_page > 0,
            );
            add(
                NEXT,
                "Sau".into(),
                Rect(right - 88, 203, 74, 30),
                text,
                self.catalog_page < self.catalog_last(),
            );
            for (slot, app) in self.catalog_rows().enumerate() {
                let y = 244 + slot as i32 * 42;
                let selected = self.list.ids().iter().any(|id| id == app.id);
                add(
                    WEBSITE + slot,
                    "Trang hãng".into(),
                    Rect(right - 220, y, 106, 32),
                    text,
                    true,
                );
                add(
                    TOGGLE + slot,
                    if selected { "Bỏ chọn" } else { "Chọn" }.into(),
                    Rect(right - 108, y, 94, 32),
                    if selected {
                        Style::Tonal(Surface::Card)
                    } else {
                        Style::Outlined(Surface::Card)
                    },
                    ready,
                );
            }
            add(
                PICK,
                format!("Xem danh sách ({})", self.list.ids().len()).into(),
                Rect(right - 184, footer, 184, 32),
                Style::Filled(Surface::Footer),
                true,
            );
            return;
        }
        add(
            PICK,
            "Kho bộ cài".into(),
            Rect(x + 14, 139, 152, 32),
            Style::Tonal(Surface::Card),
            ready,
        );
        add(
            ADD,
            "Thêm ID".into(),
            Rect(right - 110, 139, 96, 32),
            Style::Outlined(Surface::Card),
            ready,
        );
        if self.last_page() > 0 {
            add(
                PREV,
                "Trước".into(),
                Rect(right - 168, 203, 74, 30),
                text,
                self.page > 0,
            );
            add(
                NEXT,
                "Sau".into(),
                Rect(right - 88, 203, 74, 30),
                text,
                self.page < self.last_page(),
            );
        }
        for (i, id) in self.visible() {
            let y = 244 + (i % ROWS) as i32 * 40;
            if app_catalog::find(id).is_some() {
                add(
                    WEBSITE + i % ROWS,
                    "Trang hãng".into(),
                    Rect(right - 266, y, 106, 30),
                    text,
                    true,
                );
            }
            add(
                INSTALL_ONE + i % ROWS,
                "Cài…".into(),
                Rect(right - 156, y, 68, 30),
                text,
                ready,
            );
            add(
                REMOVE + i % ROWS,
                "Xóa".into(),
                Rect(right - 84, y, 70, 30),
                text,
                ready,
            );
        }
        add(
            INSTALL_FOLDER,
            "Chọn thư mục…".into(),
            Rect(right - 304, 448, 136, 32),
            Style::Outlined(Surface::Card),
            ready,
        );
        add(
            INSTALL_ALL,
            "Cài danh sách…".into(),
            Rect(right - 158, 448, 144, 32),
            Style::Tonal(Surface::Card),
            ready && has_apps,
        );
        add(
            COPY,
            "Sao chép mã".into(),
            Rect(right - 274, 536, 130, 32),
            Style::Tonal(Surface::Card),
            has_apps,
        );
        add(
            IMPORT,
            "Nhập mã".into(),
            Rect(right - 134, 536, 120, 32),
            Style::Outlined(Surface::Card),
            ready,
        );
        add(
            DOWNLOAD_FOLDER,
            "Nơi tải…".into(),
            Rect(right - 414, footer, 98, 32),
            Style::Text(Surface::Footer),
            ready,
        );
        add(
            FOLDER,
            "Mở thư mục".into(),
            Rect(right - 314, footer, 108, 32),
            Style::Text(Surface::Footer),
            self.folder.is_some(),
        );
        let primary = Style::Filled(Surface::Footer);
        if ready {
            add(
                RETRY,
                "Thử lại".into(),
                Rect(right - 204, footer, 92, 32),
                Style::Text(Surface::Footer),
                !self.installing && self.results.iter().any(|r| matches!(r, Some(Err(_)))),
            );
            add(
                DOWNLOAD,
                "Tải tất cả".into(),
                Rect(right - 110, footer, 110, 32),
                primary,
                has_apps,
            );
        } else {
            add(
                STOP,
                "Dừng sau gói này".into(),
                Rect(right - 180, footer, 180, 32),
                primary,
                self.job
                    .as_ref()
                    .is_some_and(|j| !j.stop.load(Ordering::Relaxed)),
            );
        }
    }

    pub(super) fn sync_edits(&mut self, owner: HWND, show: bool, x: i32, w: i32, scale: f64) {
        let fields = [
            (
                Rect(x + 186, 144, w - 318, 22),
                w!("Hoặc nhập ID WinGet, ví dụ Git.Git"),
            ),
            (
                Rect(x + 24, 541, w - 322, 22),
                w!("Dán mã CW1 từ máy cũ vào đây"),
            ),
            (
                Rect(x + 186, 144, w - 318, 22),
                w!("Tìm tên, nhóm, ID hoặc nguồn tải…"),
            ),
        ];
        for (i, (rect, cue)) in fields.into_iter().enumerate() {
            let edit = &mut self.edits[i];
            let r = rect.scaled(scale);
            // SAFETY: Both EDITs belong to owner on this UI thread. Each hint is a
            // static UTF-16 literal and fonts outlive the child controls.
            unsafe {
                if !show || (i == 2) != self.browsing {
                    if !edit.is_null() {
                        ShowWindow(*edit, SW_HIDE);
                    }
                    continue;
                }
                if edit.is_null() {
                    *edit = CreateWindowExW(
                        0,
                        w!("EDIT"),
                        w!(""),
                        WS_CHILD | WS_TABSTOP | ES_AUTOHSCROLL as u32,
                        0,
                        0,
                        0,
                        0,
                        owner,
                        (ID_EDIT + i) as HMENU,
                        GetModuleHandleW(null()),
                        null(),
                    );
                    if edit.is_null() {
                        continue;
                    }
                    SendMessageW(
                        *edit,
                        EM_LIMITTEXT,
                        if i == 2 { 128 } else { MAX_CODE + 1 },
                        0,
                    );
                    SetWindowSubclass(*edit, Some(edit_hint), 1, cue as usize);
                }
                MoveWindow(*edit, r.left, r.top, r.right - r.left, r.bottom - r.top, 1);
                self.fonts[i].sync(*edit, (13.0 * scale).round().max(10.0) as i32, 500);
                ShowWindow(*edit, SW_SHOWNA);
                InvalidateRect(*edit, null(), 1);
            }
        }
    }

    fn change(&mut self, id: usize) -> io::Result<()> {
        let mut next = self.list.clone();
        let before = next.ids().len();
        match id {
            ADD => next.add(input(self.edits[0]).trim())?,
            IMPORT => next = self.list.merged(&input(self.edits[1]))?,
            REMOVE..=REMOVE_LAST => next.remove(self.page * ROWS + id - REMOVE),
            _ => return Ok(()),
        }
        if next == self.list {
            return Err(io::Error::other(
                "Các ứng dụng trong mã đều đã có trong danh sách.",
            ));
        }
        app_downloads::save(&self.list, &next)?;
        self.set_list(next);
        if self.list.ids().len() > before {
            self.page = before / ROWS;
            self.message = format!(
                "Đã thêm {} ứng dụng. Kiểm tra danh sách trước khi tải.",
                self.list.ids().len() - before
            );
        } else {
            self.message = "Đã xóa khỏi danh sách. Các tệp đã tải vẫn được giữ.".into();
        }
        if matches!(id, ADD | IMPORT) {
            // SAFETY: Synchronous update of the input owned by this UI thread.
            unsafe { SetWindowTextW(self.edits[usize::from(id == IMPORT)], w!("")) };
        }
        Ok(())
    }

    fn copy(&mut self) {
        let code = wide(&self.list.code());
        let edit = self.edits[1];
        // SAFETY: EDIT copies the NUL-terminated string synchronously and
        // handles clipboard ownership. Leave it selected for manual copying.
        unsafe {
            if SetWindowTextW(edit, code.as_ptr()) == 0 {
                self.error("Không thể hiển thị mã sao lưu.".into());
                return;
            }
            SetFocus(edit);
            SendMessageW(edit, EM_SETSEL, 0, -1);
            SendMessageW(edit, WM_COPY, 0, 0);
        }
        if !self.busy() {
            self.failed = false;
            self.message =
                "Dán mã vào nơi an toàn để dùng trên máy mới. Mã chỉ chứa danh sách ứng dụng."
                    .into();
        }
    }

    fn work(&self, action: usize) -> Vec<(usize, String)> {
        self.list
            .ids()
            .iter()
            .enumerate()
            .filter(|(i, _)| match action {
                INSTALL_ONE..=INSTALL_LAST => *i == self.page * ROWS + (action - INSTALL_ONE),
                DOWNLOAD | INSTALL_ALL => true,
                RETRY => !self.installing && matches!(self.results[*i], Some(Err(_))),
                _ => false,
            })
            .map(|(i, id)| (i, id.clone()))
            .collect()
    }

    fn start(&mut self, owner: HWND, action: usize) -> io::Result<()> {
        let retry = action == RETRY;
        let single = (INSTALL_ONE..=INSTALL_LAST).contains(&action);
        let installing = single || action == INSTALL_ALL;
        let work = self.work(action);
        if work.is_empty() {
            return Ok(());
        }
        let root = if installing {
            if self.install_root.is_none() {
                self.install_root = choose_folder(owner, true)?;
            }
            let Some(root) = self.install_root.clone() else {
                return Ok(());
            };
            let ids = work.iter().map(|(_, id)| id.as_str()).collect::<Vec<_>>();
            let destination = if ids.len() == 1 {
                root.join(ids[0]).display().to_string()
            } else {
                format!(
                    "{}\nMỗi ứng dụng dùng một thư mục con theo ID.",
                    root.display()
                )
            };
            let extra = if ids.iter().any(|id| app_catalog::find(id).is_none()) {
                "\nCó ID ngoài kho chưa đối chiếu nguồn. Chỉ cài khi bạn tin cậy các gói này."
            } else {
                ""
            };
            let prompt = format!(
                "Cài {} ứng dụng bằng WinGet?\n\n{}\n\nVị trí yêu cầu\n{destination}\n\nBỏ qua ứng dụng đã có và thư mục đích đã tồn tại. Một số bộ cài có thể dùng vị trí mặc định dù đã chọn thư mục khác.{extra}",
                ids.len(),
                ids.join(", ")
            );
            if !registry_panel::confirm_warning(owner, w!("Xác nhận cài ứng dụng"), &prompt)
            {
                return Ok(());
            }
            Some(root)
        } else {
            self.download_root.clone()
        };
        let (tx, updates) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let hwnd = owner as usize;
        std::thread::Builder::new().spawn(move || {
            let wake = || {
                // SAFETY: Exit is deferred while the receiver lives. Only a
                // scalar notification crosses threads, never data pointers.
                unsafe { PostMessageW(hwnd as HWND, UPDATE, 0, 0) };
            };
            let prepared = if installing {
                root.ok_or_else(|| io::Error::other("Chưa chọn thư mục cài."))
                    .and_then(app_install::prepare)
            } else {
                app_downloads::prepare(root)
            };
            match prepared {
                Ok(root) => {
                    if !installing {
                        let _ = tx.send(Event::Ready(root.clone()));
                    }
                    run_batch(work, &stopping, &tx, wake, |id| {
                        if installing {
                            app_install::install(&root, id).map(|outcome| match outcome {
                                app_install::Outcome::Installed => Completed::Installed,
                                app_install::Outcome::AlreadyInstalled => Completed::Existing,
                            })
                        } else {
                            app_downloads::download(&root, id).map(|()| Completed::Downloaded)
                        }
                    });
                }
                Err(e) => {
                    let _ = tx.send(Event::Error(e.to_string()));
                }
            }
            drop(tx);
            wake();
        })?;
        if !retry && (!single || !self.installing) {
            self.results.fill(None);
        }
        self.installing = installing;
        self.job = Some(Job { updates, stop });
        self.failed = false;
        self.message = "Đang kiểm tra WinGet…".into();
        Ok(())
    }

    pub(super) fn update(&mut self) {
        let Some(job) = &self.job else { return };
        loop {
            match job.updates.try_recv() {
                Ok(Event::Ready(root)) => self.folder = Some(root),
                Ok(Event::Starting {
                    index,
                    position,
                    total,
                }) => {
                    self.results[index] = None;
                    self.message = format!(
                        "Đang {} {} ({position}/{total})",
                        if self.installing { "cài" } else { "tải" },
                        self.list.ids()[index]
                    );
                }
                Ok(Event::Finished(i, result)) => self.results[i] = Some(result),
                Ok(Event::Error(e)) => {
                    self.failed = true;
                    self.message = e;
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(mpsc::TryRecvError::Disconnected) => break,
            }
        }
        self.job = None;
        if !self.failed {
            let ok = self
                .results
                .iter()
                .filter(|r| matches!(r, Some(Ok(_))))
                .count();
            let errors = self
                .results
                .iter()
                .filter(|r| matches!(r, Some(Err(_))))
                .count();
            let pending = self.results.len() - ok - errors;
            self.failed = errors > 0;
            if self.installing {
                let skipped = self
                    .results
                    .iter()
                    .filter(|r| matches!(r, Some(Ok(Completed::Existing))))
                    .count();
                self.message = format!(
                    "Đã cài {} ứng dụng  ·  {skipped} đã có trên máy  ·  {errors} cần kiểm tra  ·  {pending} chưa xử lý",
                    ok - skipped
                );
                return;
            }
            self.message = format!("Đã tải {ok} ứng dụng  ·  {errors} lỗi  ·  {pending} chưa tải");
            if errors > 0 {
                self.message
                    .push_str("  ·  Bấm “Thử lại” để tải riêng các gói lỗi.");
            }
        }
    }
}

impl Desktop {
    pub(super) fn app_command(&mut self, owner: HWND, id: usize) {
        let panel = &mut self.apps;
        match id {
            PICK if !panel.busy() => {
                panel.browsing = !panel.browsing;
                panel.message.clear();
                panel.failed = false;
                if panel.browsing {
                    panel.read_filter();
                }
            }
            CATEGORY => {
                let anchor = self
                    .buttons
                    .iter()
                    .find(|b| b.id == id)
                    .map_or(null_mut(), |b| b.window);
                if let Some(index) = pick_category(owner, anchor) {
                    panel.category = index
                        .checked_sub(1)
                        .and_then(|n| CATEGORIES.get(n).copied());
                    panel.read_filter();
                }
            }
            RESET => {
                panel.category = None;
                // SAFETY: The search field belongs to the currently displayed catalog.
                unsafe { SetWindowTextW(panel.edits[2], w!("")) };
                panel.filter("");
            }
            PREV if panel.browsing => panel.catalog_page = panel.catalog_page.saturating_sub(1),
            NEXT if panel.browsing => {
                panel.catalog_page = (panel.catalog_page + 1).min(panel.catalog_last())
            }
            WEBSITE..=WEBSITE_LAST => {
                let slot = id - WEBSITE;
                let app = if panel.browsing {
                    panel.catalog_rows().nth(slot)
                } else {
                    panel
                        .visible()
                        .nth(slot)
                        .and_then(|(_, id)| app_catalog::find(id))
                };
                if let Some(app) = app {
                    open_shell_page(owner, app.website, "Không mở được trang của nhà phát hành.");
                }
                return;
            }
            PREV => panel.page = panel.page.saturating_sub(1),
            NEXT => panel.page = (panel.page + 1).min(panel.last_page()),
            COPY => panel.copy(),
            STOP => panel.stop(),
            FOLDER => {
                if let Some(folder) = &panel.folder {
                    open_shell_page(
                        owner,
                        &folder.to_string_lossy(),
                        "Không mở được thư mục tải xuống.",
                    );
                }
            }
            _ if panel.busy() || self.exit_after_operation => return,
            INSTALL_FOLDER | DOWNLOAD_FOLDER => match choose_folder(owner, id == INSTALL_FOLDER) {
                Ok(Some(path)) => {
                    if id == INSTALL_FOLDER {
                        panel.install_root = Some(path);
                        if panel.installing {
                            panel.results.fill(None);
                        }
                        panel.message =
                            "Mỗi ứng dụng sẽ dùng một thư mục con riêng theo ID.".into();
                    } else {
                        panel.download_root = Some(path.clone());
                        panel.folder = Some(path);
                        panel.message = "Đã đổi nơi lưu bộ cài cho phiên này.".into();
                    }
                    panel.failed = false;
                }
                Ok(None) => {}
                Err(e) => panel.error(e.to_string()),
            },
            TOGGLE..=TOGGLE_LAST if panel.browsing => {
                if let Err(e) = panel.toggle(id - TOGGLE) {
                    panel.error(e.to_string());
                }
            }
            DOWNLOAD | RETRY | INSTALL_ALL | INSTALL_ONE..=INSTALL_LAST => {
                if !self.build.is_some_and(|b| b.build >= 22000) {
                    panel.error("Cần Windows 11 và WinGet để tải hoặc cài ứng dụng.".into());
                } else if let Err(e) = panel.start(owner, id) {
                    panel.error(e.to_string());
                }
            }
            _ => {
                if let Err(e) = panel.change(id) {
                    panel.error(e.to_string());
                }
            }
        }
        self.layout(owner);
        if matches!(id, PICK | RESET) && self.apps.browsing {
            // SAFETY: Layout created and showed the catalog filter on this thread.
            unsafe { SetFocus(self.apps.edits[2]) };
        }
    }

    pub(super) fn app_input(&mut self, owner: HWND, message: &MSG, ctrl: bool, vk: u16) -> bool {
        if self.page != Page::Apps {
            return false;
        }
        if self.apps.browsing && vk == VK_ESCAPE {
            self.app_command(owner, PICK);
            return true;
        }
        if !self.apps.edits.contains(&message.hwnd) {
            return false;
        }
        if ctrl && vk == b'A' as u16 {
            // SAFETY: The focused control is one of our two live EDIT children.
            unsafe { SendMessageW(message.hwnd, EM_SETSEL, 0, -1) };
            return true;
        }
        if vk == VK_RETURN {
            if self.apps.browsing {
                if self.apps.matches.len() == 1 && message.lParam & (1 << 30) == 0 {
                    self.app_command(owner, TOGGLE);
                }
                return true;
            }
            self.app_command(
                owner,
                if message.hwnd == self.apps.edits[0] {
                    ADD
                } else {
                    IMPORT
                },
            );
            return true;
        }
        false
    }
}

pub(super) fn handles(id: usize) -> bool {
    matches!(id,PICK..=DOWNLOAD_FOLDER | REMOVE..=REMOVE_LAST | TOGGLE..=TOGGLE_LAST | WEBSITE..=WEBSITE_LAST | INSTALL_ONE..=INSTALL_LAST)
}

fn choose_folder(owner: HWND, installing: bool) -> io::Result<Option<PathBuf>> {
    let title = if installing {
        w!("Chọn thư mục cài. Mỗi ứng dụng sẽ có một thư mục con riêng.")
    } else {
        w!("Chọn nơi lưu các bộ cài tải về.")
    };
    let mut name = [0u16; MAX_PATH as usize];
    let info = BROWSEINFOW {
        hwndOwner: owner,
        pszDisplayName: name.as_mut_ptr(),
        lpszTitle: title,
        ulFlags: BIF_RETURNONLYFSDIRS | BIF_NEWDIALOGSTYLE | BIF_EDITBOX,
        ..Default::default()
    };
    // SAFETY: The modal dialog and live owner share this STA. Both the static
    // UTF-16 title and MAX_PATH name buffer live through the synchronous call.
    // Copy out the path within the supplied WCHAR count, then free the PIDL
    // and balance each successful COM initialization on the same thread.
    unsafe {
        if CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) < 0 {
            return Err(io::Error::other("Không mở được hộp chọn thư mục."));
        }
        let item = SHBrowseForFolderW(&info);
        if item.is_null() {
            CoUninitialize();
            return Ok(None);
        }
        let mut path = vec![0u16; 32768];
        let ok = SHGetPathFromIDListEx(item, path.as_mut_ptr(), path.len() as u32, 0);
        CoTaskMemFree(item.cast());
        CoUninitialize();
        let len = path.iter().position(|c| *c == 0).unwrap_or(0);
        if ok == 0 || len == 0 {
            return Err(io::Error::other("Hãy chọn một thư mục trên ổ đĩa."));
        }
        Ok(Some(PathBuf::from(OsString::from_wide(&path[..len]))))
    }
}

fn input(edit: HWND) -> String {
    if edit.is_null() {
        return String::new();
    }
    let mut buf = vec![0; MAX_CODE + 2];
    // SAFETY: The EDIT is owned by this thread. Size includes the terminator.
    let len = unsafe { GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32) };
    String::from_utf16_lossy(&buf[..len as usize])
}

fn pick_category(owner: HWND, anchor: HWND) -> Option<usize> {
    // SAFETY: Both HWNDs belong to this UI thread. Menu strings are copied by
    // AppendMenuW and the popup is destroyed after synchronous tracking.
    unsafe {
        let mut rect = RECT::default();
        if GetWindowRect(anchor, &mut rect) == 0 {
            return None;
        }
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return None;
        }
        for (i, name) in std::iter::once("Tất cả nhóm")
            .chain(CATEGORIES.iter().copied())
            .enumerate()
        {
            AppendMenuW(menu, MF_STRING, i + 1, wide(name).as_ptr());
        }
        let choice = TrackPopupMenu(
            menu,
            TPM_RETURNCMD | TPM_NONOTIFY,
            rect.left,
            rect.bottom,
            0,
            owner,
            null_mut(),
        );
        DestroyMenu(menu);
        (choice as usize).checked_sub(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_filters_category_name_id_and_source_across_pages() {
        let mut panel = Panel::default();
        panel.filter("");
        assert_eq!(panel.matches.len(), CATALOG.len());
        panel.catalog_page = panel.catalog_last();
        assert_eq!(
            panel.catalog_rows().last().unwrap().id,
            CATALOG.last().unwrap().id
        );
        panel.filter("trinh duyet mozilla");
        assert_eq!(panel.catalog_page, 0);
        assert_eq!(panel.matches.len(), 1);
        assert_eq!(panel.matches[0].id, "Mozilla.Firefox");
        panel.category = Some("Tiện ích");
        panel.filter("github.com ip7z");
        assert_eq!(panel.matches[0].id, "7zip.7zip");
        panel.filter("Microsoft.VisualStudioCode");
        assert!(panel.matches.is_empty());
        panel.category = None;
        panel.filter("Microsoft.VisualStudioCode");
        assert_eq!(panel.matches[0].name, "Visual Studio Code");
    }

    #[test]
    fn partial_batch_keeps_successes_and_retries_only_errors() {
        let mut panel = Panel::default();
        let mut list = AppList::default();
        for app in &CATALOG[..=ROWS] {
            list.add(app.id).unwrap();
        }
        panel.set_list(list.clone());
        panel.page = 1;
        assert_eq!(panel.visible().count(), 1);
        let (tx, updates) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        panel.job = Some(Job {
            updates,
            stop: stop.clone(),
        });
        let mut attempted = Vec::new();
        run_batch(
            panel.work(DOWNLOAD),
            &stop,
            &tx,
            || {},
            |id| {
                panel.update();
                assert!(panel.busy());
                attempted.push(id.to_owned());
                if id == CATALOG[0].id {
                    return Err(io::Error::other("offline"));
                }
                panel.stop();
                Ok(Completed::Downloaded)
            },
        );
        assert_eq!(attempted, [CATALOG[0].id, CATALOG[1].id]);
        drop(tx);
        panel.update();
        assert!(!panel.busy());
        assert!(panel.failed);
        assert_eq!(panel.work(RETRY), [(0, CATALOG[0].id.to_string())]);
        assert_eq!(panel.status(1), ("Đã tải", false));
        list.remove(0);
        panel.set_list(list);
        assert_eq!(panel.page, 0);
        assert_eq!(panel.status(0), ("Đã tải", false));
        assert!(panel.work(RETRY).is_empty());
    }

    #[test]
    fn mixed_download_retries_only_the_failed_id_with_batch_relative_progress() {
        let mut panel = Panel::default();
        let mut list = AppList::default();
        for id in ["7zip.7zip", "Example.Unknown", "Git.Git"] {
            list.add(id).unwrap();
        }
        panel.set_list(list);
        for action in [DOWNLOAD, RETRY] {
            let (tx, updates) = mpsc::channel();
            let stop = Arc::new(AtomicBool::new(false));
            panel.job = Some(Job {
                updates,
                stop: stop.clone(),
            });
            let mut attempted = Vec::new();
            run_batch(
                panel.work(action),
                &stop,
                &tx,
                || {},
                |id| {
                    panel.update();
                    attempted.push(id.to_string());
                    if action == RETRY {
                        assert_eq!(panel.message, "Đang tải Example.Unknown (1/1)");
                    } else if id == "Example.Unknown" {
                        return Err(io::Error::other("offline"));
                    }
                    Ok(Completed::Downloaded)
                },
            );
            drop(tx);
            panel.update();
            assert!(!panel.busy());
            if action == DOWNLOAD {
                assert_eq!(attempted, panel.list.ids());
                assert_eq!(panel.status(1), ("offline", true));
            } else {
                assert_eq!(attempted, ["Example.Unknown"]);
                assert_eq!(panel.status(1), ("Đã tải", false));
                assert!(panel.work(RETRY).is_empty());
            }
            assert_eq!(panel.status(0), ("Đã tải", false));
            assert_eq!(panel.status(2), ("Đã tải", false));
        }
    }

    #[test]
    fn cancelled_or_disconnected_batch_never_starts_a_package() {
        for cancelled in [false, true] {
            let (tx, updates) = mpsc::channel();
            if !cancelled {
                drop(updates);
            }
            run_batch(
                vec![(0, "7zip.7zip".into())],
                &AtomicBool::new(cancelled),
                &tx,
                || panic!("unexpected progress notification"),
                |_| panic!("unexpected package operation"),
            );
        }
    }

    #[test]
    fn install_selection_is_scoped_to_the_clicked_row_and_never_retried_as_download() {
        let mut panel = Panel::default();
        let mut list = AppList::default();
        for app in &CATALOG[..ROWS + 2] {
            list.add(app.id).unwrap();
        }
        let backup = list.code();
        panel.set_list(list);
        panel.page = 1;
        panel.install_root = Some(PathBuf::from(r"D:\Apps"));
        panel.download_root = Some(PathBuf::from(r"E:\Downloads"));
        assert_eq!(panel.list.code(), backup);
        assert_eq!(
            panel.work(INSTALL_ONE + 1),
            [(ROWS + 1, CATALOG[ROWS + 1].id.to_string())]
        );
        assert_eq!(panel.work(INSTALL_ALL).len(), ROWS + 2);
        assert!(panel.work(INSTALL_LAST).is_empty());
        panel.installing = true;
        panel.results[0] = Some(Err("unsupported".into()));
        assert!(panel.work(RETRY).is_empty());
        assert_eq!(panel.work(DOWNLOAD).len(), ROWS + 2);
    }

    #[test]
    fn native_edits_round_trip_a_portable_list() {
        let mut panel = Panel::default();
        let mut list = AppList::default();
        for app in &CATALOG[..10] {
            list.add(app.id).unwrap();
        }
        // SAFETY: Hidden parent and EDITs are created, used and destroyed on
        // this test thread before their fonts drop. No clipboard or user files.
        unsafe {
            let owner = CreateWindowExW(
                0,
                w!("STATIC"),
                w!(""),
                WS_POPUP,
                0,
                0,
                1200,
                680,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            assert!(!owner.is_null());
            panel.sync_edits(owner, true, 280, 892, 1.0);
            assert!(panel.edits[..2].iter().all(|e| !e.is_null()));
            SetWindowTextW(panel.edits[0], w!("Git.Git"));
            SetWindowTextW(panel.edits[1], wide(&list.code()).as_ptr());
            panel.browsing = true;
            panel.sync_edits(owner, true, 280, 892, 1.0);
            assert!(!panel.edits[2].is_null());
            SetWindowTextW(panel.edits[2], w!("zalo"));
            panel.read_filter();
            assert_eq!(panel.matches.len(), 1);
            assert_eq!(panel.matches[0].id, "VNGCorp.Zalo");
            panel.sync_edits(owner, false, 280, 892, 1.0);
            panel.browsing = false;
            panel.sync_edits(owner, true, 280, 892, 1.5);
            assert_eq!(input(panel.edits[0]), "Git.Git");
            assert_eq!(AppList::decode(&input(panel.edits[1])).unwrap(), list);
            DestroyWindow(owner);
        }
    }
}
