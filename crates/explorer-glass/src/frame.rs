//! One folder window. Owns the DWM margins below the tab header, finds panes
//! as Explorer creates them and takes everything back on request, or when the
//! application is gone.
use std::cell::{Cell, RefCell};
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use customize_windows_core::explorer_glass::{BACKDROP_BASE, Command, MAGIC, Status};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Controls::MARGINS;
use windows_sys::Win32::UI::Shell::{
    DefSubclassProc, GetWindowSubclass, RemoveWindowSubclass, SetWindowSubclass,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::w;

use crate::pane::{self, Kind, Pane};
use crate::{canvas::Canvas, guard, imports, message};

pub(crate) const ID: usize = 0x4357_4547;
// Read by the application to see which frames are attached.
const ATTACHED: *const u16 = w!("CustomizeWindows.ExplorerGlass.v1");
// Written by the application before it changes the material of a frame.
const MATERIAL: *const u16 = w!("CustomizeWindows.ExplorerBackdrop.v1");

pub(crate) struct Frame {
    hwnd: HWND,
    tint: Cell<u8>,
    // First client row of the frame that shows glass. None on pages without
    // a file list or tree, such as Home.
    cut: Cell<Option<i32>>,
    // Top and bottom margin as last sent to DWM.
    margins: Cell<(i32, i32)>,
    queued: Cell<bool>,
    captures: Cell<bool>,
    status: Cell<Status>,
}

thread_local! {
    static FRAMES: RefCell<Vec<Rc<Frame>>> = const { RefCell::new(Vec::new()) };
    static CREATION: Cell<HHOOK> = const { Cell::new(null_mut()) };
}
// Frames of every thread, for the watcher that waits for the application.
static ALL: Mutex<Vec<usize>> = Mutex::new(Vec::new());
static OWNER: AtomicUsize = AtomicUsize::new(0);

fn class(hwnd: HWND) -> String {
    let mut buffer = [0u16; 64];
    // SAFETY: Bounded local buffer.
    let len = unsafe { GetClassNameW(hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
    String::from_utf16_lossy(&buffer[..len.max(0) as usize])
}

fn descendants(hwnd: HWND) -> Vec<HWND> {
    unsafe extern "system" fn collect(child: HWND, list: isize) -> i32 {
        // SAFETY: Synchronous callback with the live vector below.
        unsafe { (*(list as *mut Vec<HWND>)).push(child) };
        1
    }
    let mut list: Vec<HWND> = Vec::new();
    // SAFETY: The enumeration doesn't keep the pointer.
    unsafe { EnumChildWindows(hwnd, Some(collect), (&raw mut list) as isize) };
    list
}

// Inner to outer class names up to the frame, or None outside of it.
fn ancestors(frame: HWND, hwnd: HWND) -> Option<Vec<String>> {
    let mut list = Vec::new();
    // SAFETY: Parent walk over borrowed handles.
    let mut parent = unsafe { GetAncestor(hwnd, GA_PARENT) };
    while !parent.is_null() && list.len() < 32 {
        if parent == frame {
            return Some(list);
        }
        list.push(class(parent));
        parent = unsafe { GetAncestor(parent, GA_PARENT) };
    }
    None
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    List,
    Tree,
    Other,
}

fn classify(frame: HWND, hwnd: HWND) -> Option<(Kind, Role)> {
    let kind = class(hwnd);
    if !matches!(
        kind.as_str(),
        "ShellTabWindowClass"
            | "DirectUIHWND"
            | "SysListView32"
            | "SysTreeView32"
            | "SysHeader32"
            | "Edit"
    ) {
        return None;
    }
    let ancestors = ancestors(frame, hwnd)?;
    if kind == "ShellTabWindowClass" {
        return ancestors
            .is_empty()
            .then_some((Kind::Container, Role::Other));
    }
    // The tab strip and address bar above are XAML and not ours.
    if ancestors.last().map(String::as_str) != Some("ShellTabWindowClass") {
        return None;
    }
    let view = ancestors.iter().any(|name| name == "SHELLDLL_DefView");
    Some(match kind.as_str() {
        "Edit" if view => (Kind::Solid, Role::Other),
        "Edit" => return None,
        "DirectUIHWND" | "SysListView32" if view => (Kind::Glass, Role::List),
        "SysTreeView32" if ancestors.iter().any(|name| name == "NamespaceTreeControl") => {
            (Kind::Glass, Role::Tree)
        }
        _ => (Kind::Glass, Role::Other),
    })
}

impl Frame {
    pub fn tint(&self) -> u8 {
        self.tint.get()
    }
    pub fn captures(&self) -> bool {
        self.captures.get()
    }
    pub fn stop_capturing(&self) {
        self.captures.set(false);
    }
    fn note(&self, change: impl FnOnce(&mut Status)) {
        let mut status = self.status.get();
        change(&mut status);
        self.status.set(status);
    }
    pub fn note_captured(&self) {
        self.note(|s| s.captured = true);
    }
    pub fn note_corrected(&self) {
        self.note(|s| s.corrected = true);
    }
    pub fn note_opaque(&self) {
        self.note(|s| s.opaque = true);
    }

    /// The first glass row in the client coordinates of one of our panes.
    pub fn cut_in(&self, pane: HWND) -> Option<i32> {
        let mut point = POINT {
            x: 0,
            y: self.cut.get()?,
        };
        // SAFETY: Both windows belong to this thread. One point is written.
        unsafe { MapWindowPoints(self.hwnd, pane, &mut point, 1) };
        Some(point.y)
    }

    pub fn queue_scan(&self) {
        if !self.queued.replace(true) {
            // SAFETY: Posted scalars to the frame's own subclass.
            unsafe { PostMessageW(self.hwnd, message(), Command::Scan.encode(), MAGIC) };
        }
    }

    fn scan(self: &Rc<Self>) {
        self.queued.set(false);
        let mut client = RECT::default();
        // SAFETY: Scalar queries on this thread's own windows. Subclass data
        // is one Pane reference that the procedure releases with its window.
        unsafe {
            if IsIconic(self.hwnd) != 0 || GetClientRect(self.hwnd, &mut client) == 0 {
                return;
            }
        }
        let mut cut: Option<i32> = None;
        let mut header = 0;
        let (mut lists, mut trees) = (0u8, 0u8);
        for child in descendants(self.hwnd) {
            let Some((kind, role)) = classify(self.hwnd, child) else {
                continue;
            };
            unsafe {
                let mut data = 0;
                if GetWindowSubclass(child, Some(pane::procedure), ID, &mut data) == 0 {
                    let pane = Rc::into_raw(Pane::new(child, kind, self.clone()));
                    if SetWindowSubclass(child, Some(pane::procedure), ID, pane as usize) == 0 {
                        drop(Rc::from_raw(pane));
                        continue;
                    }
                    if kind != Kind::Container {
                        InvalidateRect(child, null(), 1);
                    }
                }
                if IsWindowVisible(child) == 0 {
                    continue;
                }
                let mut origin = POINT::default();
                MapWindowPoints(child, self.hwnd, &mut origin, 1);
                if kind == Kind::Container {
                    header = origin.y.clamp(0, client.bottom);
                } else if role != Role::Other && (0..client.bottom).contains(&origin.y) {
                    cut = Some(cut.map_or(origin.y, |y| y.min(origin.y)));
                    if role == Role::List {
                        lists = lists.saturating_add(1);
                    } else {
                        trees = trees.saturating_add(1);
                    }
                }
            }
        }
        self.note(|s| (s.lists, s.trees) = (lists, trees));
        let bottom = cut.map_or(0, |y| client.bottom - y);
        let moved = self.cut.replace(cut) != cut;
        self.extend(header, bottom, false);
        if moved {
            self.redraw(0);
        }
    }

    // DwmExtendFrameIntoClientArea replaces all four edges. Explorer's own
    // tab and address bars already need the top one.
    fn extend(&self, top: i32, bottom: i32, force: bool) {
        if self.margins.replace((top, bottom)) == (top, bottom) && !force {
            return;
        }
        let margins = MARGINS {
            cyTopHeight: top,
            cyBottomHeight: bottom,
            ..Default::default()
        };
        // SAFETY: DWM copies the structure during the call.
        unsafe { DwmExtendFrameIntoClientArea(self.hwnd, &margins) };
    }

    // Explorer installs its own margins and material again on activation and
    // theme changes. The caller has already let it do so.
    fn hold(&self) {
        let (top, bottom) = self.margins.get();
        if top != 0 || bottom != 0 {
            self.extend(top, bottom, true);
        }
        if let Some(original) = self.saved_material()
            && self.material() == Some(original)
        {
            self.set_material(DWMSBT_TRANSIENTWINDOW);
        }
    }

    fn saved_material(&self) -> Option<i32> {
        // SAFETY: A scalar the application stored on this HWND.
        let raw = unsafe { GetPropW(self.hwnd, MATERIAL) } as usize;
        let value = i32::try_from(raw.checked_sub(BACKDROP_BASE)?).ok()?;
        ((DWMSBT_AUTO..=DWMSBT_TABBEDWINDOW).contains(&value) && value != DWMSBT_TRANSIENTWINDOW)
            .then_some(value)
    }

    fn material(&self) -> Option<i32> {
        let mut value = -1;
        // SAFETY: The attribute is a 32-bit enum written to a local.
        let hr = unsafe {
            DwmGetWindowAttribute(
                self.hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE as u32,
                (&raw mut value).cast(),
                size_of::<i32>() as u32,
            )
        };
        (hr == 0).then_some(value)
    }

    fn set_material(&self, value: i32) {
        // SAFETY: DWM copies the 32-bit enum during the call.
        unsafe {
            DwmSetWindowAttribute(
                self.hwnd,
                DWMWA_SYSTEMBACKDROP_TYPE as u32,
                (&raw const value).cast(),
                size_of::<i32>() as u32,
            );
        }
    }

    fn redraw(&self, now: u32) {
        let mut tab = null_mut();
        loop {
            // SAFETY: Only invalidates this frame's own tabs. Explorer draws
            // their current contents again.
            unsafe {
                tab = FindWindowExW(self.hwnd, tab, w!("ShellTabWindowClass"), null());
                if tab.is_null() {
                    return;
                }
                RedrawWindow(
                    tab,
                    null(),
                    null_mut(),
                    RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | now,
                );
            }
        }
    }

    fn release(&self, owner_lost: bool) {
        // SAFETY: All windows belong to this thread. Every removed subclass
        // gives back the one reference it owned.
        unsafe {
            for child in descendants(self.hwnd) {
                let mut data = 0;
                if GetWindowSubclass(child, Some(pane::procedure), ID, &mut data) != 0
                    && RemoveWindowSubclass(child, Some(pane::procedure), ID) != 0
                {
                    drop(Rc::from_raw(data as *const Pane));
                }
            }
            let (top, _) = self.margins.get();
            self.cut.set(None);
            self.extend(top, 0, true);
            self.redraw(RDW_UPDATENOW);
            RemovePropW(self.hwnd, ATTACHED);
            if owner_lost && let Some(original) = self.saved_material() {
                if self.material() == Some(DWMSBT_TRANSIENTWINDOW) {
                    self.set_material(original);
                }
                RemovePropW(self.hwnd, MATERIAL);
            }
            RemoveWindowSubclass(self.hwnd, Some(procedure), ID);
        }
        self.forget();
    }

    fn forget(&self) {
        FRAMES.with_borrow_mut(|frames| frames.retain(|f| f.hwnd != self.hwnd));
        if FRAMES.with_borrow(Vec::is_empty) {
            let hook = CREATION.replace(null_mut());
            if !hook.is_null() {
                // SAFETY: Installed by this thread in attach.
                unsafe { UnhookWindowsHookEx(hook) };
            }
            Canvas::release_spares();
        }
        let Ok(mut all) = ALL.lock() else { return };
        all.retain(|frame| *frame != self.hwnd as usize);
        if all.is_empty() {
            imports::remove();
        }
    }
}

fn find(hwnd: HWND) -> Option<Rc<Frame>> {
    FRAMES.with_borrow(|frames| frames.iter().find(|f| f.hwnd == hwnd).cloned())
}

fn in_explorer() -> bool {
    std::env::current_exe().is_ok_and(|path| {
        path.file_name()
            .is_some_and(|name| name.eq_ignore_ascii_case("explorer.exe"))
    })
}

pub(crate) fn attach(hwnd: HWND, tint: u8, owner: u32) {
    // SAFETY: Scalar queries. The hook runs on the thread that owns the frame.
    let ours = unsafe { GetWindowThreadProcessId(hwnd, null_mut()) == GetCurrentThreadId() };
    if !ours || find(hwnd).is_some() || class(hwnd) != "CabinetWClass" || !in_explorer() || !pin() {
        return;
    }
    let frame = Rc::new(Frame {
        hwnd,
        tint: Cell::new(tint),
        cut: Cell::new(None),
        margins: Cell::new((0, 0)),
        queued: Cell::new(false),
        captures: Cell::new(true),
        status: Cell::default(),
    });
    // SAFETY: The procedure lives in a pinned module. The property is a scalar.
    unsafe {
        if SetWindowSubclass(hwnd, Some(procedure), ID, 0) == 0 {
            return;
        }
        if SetPropW(hwnd, ATTACHED, (usize::from(tint) + 1) as _) == 0 {
            RemoveWindowSubclass(hwnd, Some(procedure), ID);
            return;
        }
        if CREATION.get().is_null() {
            // Without it new folders are still found when a pane moves.
            CREATION.set(SetWindowsHookExW(
                WH_CBT,
                Some(created),
                null_mut(),
                GetCurrentThreadId(),
            ));
        }
    }
    FRAMES.with_borrow_mut(|frames| frames.push(frame.clone()));
    if let Ok(mut all) = ALL.lock() {
        all.push(hwnd as usize);
    }
    imports::install();
    watch(owner);
    frame.scan();
}

// Subclasses and import entries point into this module. Keep it loaded until
// Explorer ends, even after the message hook that brought it here is gone.
fn pin() -> bool {
    let mut module = null_mut();
    // SAFETY: The address only identifies this module.
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN,
            procedure as *const u16,
            &mut module,
        ) != 0
    }
}

// Never leave a folder window changed by an application that crashed.
fn watch(owner: u32) {
    if OWNER.swap(owner as usize, Relaxed) == owner as usize {
        return;
    }
    // SAFETY: Only the right to wait is requested. The thread owns the handle.
    let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, owner) } as usize;
    let lost = move || {
        // SAFETY: Waits on the handle above, then posts scalars. A frame that
        // is gone or belongs to a newer owner ignores the message.
        unsafe {
            if process != 0 {
                WaitForSingleObject(process as HANDLE, INFINITE);
                CloseHandle(process as HANDLE);
            }
            let frames = ALL.lock().map(|all| all.clone()).unwrap_or_default();
            for frame in frames {
                PostMessageW(
                    frame as HWND,
                    message(),
                    Command::OwnerLost { owner }.encode(),
                    MAGIC,
                );
            }
        }
    };
    let _ = std::thread::Builder::new()
        .name("explorer-glass-owner".into())
        .spawn(lost);
}

unsafe extern "system" fn created(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == HCBT_CREATEWND as i32 || code == HCBT_DESTROYWND as i32 {
        guard(|| {
            let class = class(wparam as HWND);
            if matches!(
                class.as_str(),
                "DirectUIHWND"
                    | "SysListView32"
                    | "SysTreeView32"
                    | "SysHeader32"
                    | "ShellTabWindowClass"
                    | "Edit"
            ) {
                FRAMES.with_borrow(|frames| frames.iter().for_each(|f| f.queue_scan()));
            }
        });
    }
    // SAFETY: Forward the unchanged parameters.
    unsafe { CallNextHookEx(null_mut(), code, wparam, lparam) }
}

fn command(frame: &Rc<Frame>, command: Command) -> LRESULT {
    match command {
        Command::Attach { tint, owner } => {
            watch(owner);
            if frame.tint.replace(tint) != tint {
                // SAFETY: Scalar property of our own on this frame.
                unsafe { SetPropW(frame.hwnd, ATTACHED, (usize::from(tint) + 1) as _) };
                frame.redraw(0);
            }
            frame.scan();
        }
        Command::Scan => frame.scan(),
        Command::Query => {}
        Command::Detach => frame.release(false),
        Command::OwnerLost { owner } => {
            if OWNER.load(Relaxed) == owner as usize {
                frame.release(true);
            }
        }
    }
    frame.status.get().encode() as LRESULT
}

unsafe extern "system" fn procedure(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    // SAFETY: Unhandled messages go down the chain unchanged.
    let default = || unsafe { DefSubclassProc(hwnd, msg, wparam, lparam) };
    if msg == message() && lparam == MAGIC {
        return guard(|| {
            let frame = find(hwnd)?;
            Some(command(&frame, Command::decode(wparam)?))
        })
        .flatten()
        .unwrap_or(0);
    }
    if msg == WM_NCDESTROY {
        // SAFETY: Last message of this window. Its children are gone already.
        unsafe {
            RemovePropW(hwnd, ATTACHED);
            RemoveWindowSubclass(hwnd, Some(procedure), ID);
        }
        guard(|| find(hwnd).inspect(|frame| frame.forget()));
        return default();
    }
    let result = default();
    match msg {
        WM_NCACTIVATE | WM_ACTIVATE => {
            guard(|| find(hwnd).inspect(|frame| frame.hold()));
        }
        WM_THEMECHANGED
        | WM_SETTINGCHANGE
        | WM_SYSCOLORCHANGE
        | WM_DWMCOMPOSITIONCHANGED
        | WM_DWMCOLORIZATIONCOLORCHANGED
        | WM_DPICHANGED => {
            guard(|| {
                find(hwnd).inspect(|frame| {
                    frame.hold();
                    frame.queue_scan();
                })
            });
        }
        WM_SIZE | WM_SHOWWINDOW => {
            guard(|| find(hwnd).inspect(|frame| frame.queue_scan()));
        }
        _ => {}
    }
    result
}
