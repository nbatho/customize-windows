//! One folder window. Owns the DWM margins below the tab header, finds panes
//! as Explorer creates them and takes everything back on request, or when the
//! application is gone.
use std::cell::{Cell, RefCell};
use std::mem::size_of;
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use customize_windows_core::explorer_glass::{BACKDROP_BASE, Command, MAGIC, Status, bar_color};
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
use crate::{bar, canvas::Canvas, guard, imports, message};

pub(crate) const ID: usize = 0x4357_4547;
// Four pixels at 100% scale. A wider space is something else.
const WIDEST: i32 = 32;
// Read by the application to see which frames are attached.
const ATTACHED: *const u16 = w!("CustomizeWindows.ExplorerGlass.v1");
// Written by the application before it changes the material of a frame.
const MATERIAL: *const u16 = w!("CustomizeWindows.ExplorerBackdrop.v1");

pub(crate) struct Frame {
    hwnd: HWND,
    tint: Cell<u8>,
    // The command bar follows the panes.
    bar: Cell<bool>,
    // Background of the file list, unknown until it was painted.
    ground: Cell<Option<u32>>,
    // First client row of the frame that shows glass. None on pages without
    // a file list or tree, such as Home.
    cut: Cell<Option<i32>>,
    // Top and bottom margin as last sent to DWM.
    margins: Cell<(i32, i32)>,
    // The visible file list and tree.
    panes: Cell<[HWND; 2]>,
    // Rows between the tab's top and the panes while the command bar is clear.
    under: Cell<Option<[i32; 2]>>,
    // Where the space between them was during the last scan.
    divider: Cell<Option<[i32; 4]>>,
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
pub(crate) enum Role {
    List,
    Tree,
    /// A tab, the container of everything below the title bar.
    Tab,
    Other,
}

fn classify(frame: HWND, hwnd: HWND) -> Option<(Kind, Role)> {
    let kind = class(hwnd);
    if !matches!(
        kind.as_str(),
        "ShellTabWindowClass"
            | "DUIViewWndClassName"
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
        return ancestors.is_empty().then_some((Kind::Container, Role::Tab));
    }
    // The tab strip and address bar above are XAML and not ours.
    if ancestors.last().map(String::as_str) != Some("ShellTabWindowClass") {
        return None;
    }
    if kind == "DUIViewWndClassName" {
        return Some((Kind::Container, Role::Other));
    }
    let view = ancestors.iter().any(|name| name == "SHELLDLL_DefView");
    Some(match kind.as_str() {
        "Edit" if view => (Kind::Solid, Role::Other),
        "Edit" => return None,
        "DirectUIHWND" | "SysListView32" if view => (Kind::Glass, Role::List),
        "SysTreeView32" if ancestors.iter().any(|name| name == "NamespaceTreeControl") => {
            (Kind::Glass, Role::Tree)
        }
        "SysHeader32" => (Kind::Plain, Role::Other),
        _ => (Kind::Glass, Role::Other),
    })
}

impl Frame {
    pub fn tint(&self) -> u8 {
        self.tint.get()
    }
    pub fn set_ground(&self, color: u32) {
        if self.ground.replace(Some(color)) != Some(color) && self.bar.get() {
            self.queue_scan();
        }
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
    pub fn note_flat(&self) {
        self.note(|s| s.flat = true);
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

    /// The bar for resizing the tree, in client coordinates of `target`. The
    /// window that draws it is only visible there between the two panes.
    pub fn divider_in(&self, target: HWND) -> Option<RECT> {
        let mut found = [RECT::default(); 2];
        for (hwnd, rect) in self.panes.get().into_iter().zip(&mut found) {
            // SAFETY: Writes one local. Fails for a window that is gone.
            if unsafe { GetWindowRect(hwnd, rect) } == 0 {
                return None;
            }
        }
        // The tree is on the right in mirrored layouts.
        found.sort_by_key(|r| r.left);
        let [a, b] = found;
        let mut line = RECT {
            left: a.right,
            top: a.top.max(b.top),
            right: b.left,
            bottom: a.bottom.min(b.bottom),
        };
        if !(1..=WIDEST).contains(&(line.right - line.left)) || line.top >= line.bottom {
            return None;
        }
        // SAFETY: A RECT is two points. Mirrored windows swap them as needed.
        unsafe { MapWindowPoints(null_mut(), target, (&raw mut line).cast(), 2) };
        Some(line)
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
        let mut panes = [null_mut(); 2];
        let mut around = Vec::new();
        let mut containers = Vec::new();
        for child in descendants(self.hwnd) {
            let Some((kind, role)) = classify(self.hwnd, child) else {
                continue;
            };
            unsafe {
                let mut data = 0;
                if GetWindowSubclass(child, Some(pane::procedure), ID, &mut data) == 0 {
                    let pane = Rc::into_raw(Pane::new(child, kind, role, self.clone()));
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
                if role == Role::Tab {
                    header = origin.y.clamp(0, client.bottom);
                } else if role != Role::Other && (0..client.bottom).contains(&origin.y) {
                    cut = Some(cut.map_or(origin.y, |y| y.min(origin.y)));
                    if role == Role::List {
                        lists = lists.saturating_add(1);
                        panes[0] = child;
                    } else {
                        trees = trees.saturating_add(1);
                        panes[1] = child;
                    }
                } else if kind == Kind::Glass && role == Role::Other {
                    around.push(child);
                }
                if kind == Kind::Container {
                    containers.push(child);
                }
            }
        }
        let glass = self.show_bar();
        let under = cut.filter(|&y| glass && header < y).map(|y| [header, y]);
        self.under.set(under);
        if under.is_some() {
            // Whatever Explorer painted below the bar has to be clear as well.
            cut = Some(header);
        }
        self.note(|s| (s.lists, s.trees, s.bar) = (lists, trees, glass));
        let bottom = cut.map_or(0, |y| client.bottom - y);
        let moved = self.cut.replace(cut) != cut;
        self.extend(header, bottom, false);
        for child in containers {
            self.clear_under(child);
        }
        self.panes.set(panes);
        let place = self
            .divider_in(self.hwnd)
            .map(|r| [r.left, r.top, r.right, r.bottom]);
        let shifted = self.divider.replace(place) != place;
        if moved {
            self.redraw(0);
        } else if shifted {
            // It was painted before we knew where it went.
            for child in around {
                if let Some(line) = self.divider_in(child) {
                    // SAFETY: A window of this thread, the rectangle is copied.
                    unsafe { InvalidateRect(child, &line, 0) };
                }
            }
        }
    }

    /// Explorer fills its containers with white. GDI leaves the alpha of that
    /// at zero and DWM adds it to the glass, so a clear bar would stay white.
    pub fn clear_under(&self, container: HWND) {
        let Some([top, bottom]) = self.under.get() else {
            return;
        };
        let mut client = RECT::default();
        // SAFETY: Windows of this thread. Children and siblings are clipped, so
        // only the container's own pixels in this strip are written.
        unsafe {
            if GetClientRect(self.hwnd, &mut client) == 0 {
                return;
            }
            let mut strip = RECT {
                left: 0,
                top,
                right: client.right,
                bottom,
            };
            MapWindowPoints(self.hwnd, container, (&raw mut strip).cast(), 2);
            let dc = GetDCEx(
                container,
                null_mut(),
                DCX_CACHE | DCX_CLIPCHILDREN | DCX_CLIPSIBLINGS,
            );
            if !dc.is_null() {
                PatBlt(
                    dc,
                    strip.left,
                    strip.top,
                    strip.right - strip.left,
                    strip.bottom - strip.top,
                    BLACKNESS,
                );
                ReleaseDC(container, dc);
            }
        }
    }

    fn show_bar(&self) -> bool {
        if !self.bar.get() {
            return false;
        }
        let tint = self.tint.get();
        match self.ground.get() {
            Some(ground) => bar::show(Some(bar_color(ground, tint))),
            // Clear glass doesn't depend on the theme.
            None if tint == 0 => bar::show(Some(0)),
            None => false,
        }
    }

    // Other windows of this thread may still want it.
    fn restore_bar(&self) {
        if self.bar.replace(false)
            && !FRAMES.with_borrow(|frames| frames.iter().any(|f| f.bar.get()))
        {
            bar::show(None);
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
        self.under.set(None);
        self.restore_bar();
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

/// Explorer created or already had a command bar on this thread.
pub(crate) fn bar_found() {
    FRAMES.with_borrow(|frames| {
        frames
            .iter()
            .filter(|f| f.bar.get())
            .for_each(|f| f.queue_scan());
    });
}

pub(crate) fn attach(hwnd: HWND, tint: u8, owner: u32, with_bar: bool) {
    // SAFETY: Scalar queries. The hook runs on the thread that owns the frame.
    let ours = unsafe { GetWindowThreadProcessId(hwnd, null_mut()) == GetCurrentThreadId() };
    if !ours || find(hwnd).is_some() || class(hwnd) != "CabinetWClass" || !in_explorer() || !pin() {
        return;
    }
    let frame = Rc::new(Frame {
        hwnd,
        tint: Cell::new(tint),
        bar: Cell::new(with_bar),
        ground: Cell::new(None),
        cut: Cell::new(None),
        panes: Cell::new([null_mut(); 2]),
        under: Cell::new(None),
        divider: Cell::new(None),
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
    if with_bar {
        bar::connect();
    }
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
        Command::Attach {
            tint,
            owner,
            bar: with_bar,
        } => {
            watch(owner);
            if with_bar {
                frame.bar.set(true);
                bar::connect();
            } else {
                frame.restore_bar();
            }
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
    if msg == WM_DESTROY {
        // The children, XAML included, are destroyed after this message.
        guard(|| {
            if FRAMES.with_borrow(|frames| frames.iter().all(|f| f.hwnd == hwnd)) {
                bar::forget();
            }
        });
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
