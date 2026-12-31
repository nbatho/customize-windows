//! One folder window. Owns the DWM margins below the tab header, finds panes
//! as Explorer creates them and takes everything back on request, or when the
//! application is gone.
use std::cell::{Cell, RefCell};
use std::mem::size_of;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use std::rc::Rc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use customize_windows_core::explorer_glass::{
    BACKDROP_BASE, BarSession, Command, MAGIC, Status, bar_color, light, plain, window_light,
};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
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
// WinUI content inside a window. It has nothing to paint on its own.
const ISLAND: &str = "Microsoft.UI.Content.DesktopChildSiteBridge";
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
    bar: BarSession,
    // Backgrounds of the file list and the tree, as last painted.
    grounds: Cell<[Option<u32>; 2]>,
    // The theme of the window. Not every pane has to follow it, see `fits`.
    light: Cell<Option<bool>>,
    // Reminders since this setting has changed.
    setting: Cell<Option<bool>>,
    // The setting has changed since the glass was turned on.
    changed: Cell<bool>,
    // A reminder was sent and the panes still have different themes.
    pending: Cell<bool>,
    reminded: Cell<u8>,
    waiting: Cell<bool>,
    // First client row of the frame that shows glass. None without a file
    // list, tree or page.
    cut: Cell<Option<i32>>,
    // Top and bottom margin as last sent to DWM.
    margins: Cell<(i32, i32)>,
    // The visible file list and tree.
    panes: Cell<[HWND; 2]>,
    // Rows between the tab's top and the panes while the command bar is clear.
    under: Cell<Option<[i32; 2]>>,
    // Home or Gallery while their own background is clear.
    pages: RefCell<Vec<HWND>>,
    // Where the space between them was during the last scan.
    divider: Cell<Option<[i32; 4]>>,
    queued: Cell<bool>,
    captures: Cell<bool>,
    status: Cell<Status>,
}

// The first goes to the frame, the others to the pane.
const REMINDERS: u8 = 3;

/// The setting for the theme of applications, which Explorer's windows follow.
fn apps_light() -> Option<bool> {
    let mut value = 0u32;
    let mut size = 4;
    // SAFETY: Fixed terminated names. Exactly one DWORD fits the buffer.
    let error = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut value).cast(),
            &mut size,
        )
    };
    match error {
        ERROR_SUCCESS => Some(value != 0),
        // Windows is light until somebody chooses.
        ERROR_FILE_NOT_FOUND => Some(true),
        _ => None,
    }
}

const LATE: usize = ID + 1;

unsafe extern "system" fn late(hwnd: HWND, _: u32, id: usize, _: u32) {
    // SAFETY: Ends the timer that is calling.
    unsafe { KillTimer(hwnd, id) };
    guard(|| find(hwnd).inspect(|frame| frame.clear_late()));
}

unsafe extern "system" fn remind(hwnd: HWND, _: u32, id: usize, _: u32) {
    // SAFETY: Ends the timer that is calling.
    unsafe { KillTimer(hwnd, id) };
    guard(|| find(hwnd).inspect(|frame| frame.remind()));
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

fn classify(frame: HWND, hwnd: HWND, kind: &str) -> Option<(Kind, Role)> {
    if !matches!(
        kind,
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
    Some(match kind {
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
    pub fn set_ground(&self, role: Role, color: u32) {
        let mut grounds = self.grounds.get();
        let own = match role {
            Role::List => &mut grounds[0],
            Role::Tree => &mut grounds[1],
            _ => return,
        };
        if own.replace(color) != Some(color) {
            self.grounds.set(grounds);
            self.judge();
            self.queue_scan();
        }
    }

    /// Decides which theme the window has now. Panes that were painted for
    /// another answer are painted again.
    fn judge(&self) {
        let [list, tree] = self.grounds.get();
        // Home and Gallery replace the list, its color is from before.
        let list = list.filter(|_| !self.panes.get()[0].is_null());
        // Right after a change, a window that is late everywhere looks like
        // one that another program keeps in that theme. Only believe that
        // while nothing has changed.
        let frame = self.dark_frame().filter(|_| !self.changed.get());
        let light = window_light(apps_light(), list, tree, frame.map(|dark| !dark));
        if self.light.replace(light) != light {
            self.redraw(0);
            self.queue_scan();
        }
    }

    /// Whether a pane with this background has the theme of the window.
    pub fn fits(&self, ground: u32) -> bool {
        self.light.get().is_none_or(|own| own == light(ground))
    }

    /// Background for everything that isn't painted by a pane.
    fn ground(&self) -> Option<u32> {
        let own = self.grounds.get().into_iter().flatten();
        let mut own = own.filter(|&ground| self.fits(ground));
        own.next().or_else(|| self.light.get().map(plain))
    }

    fn dark_frame(&self) -> Option<bool> {
        let mut value = -1;
        // SAFETY: A 32-bit BOOL written to a local. Fails where DWM only
        // accepts this attribute and doesn't return it.
        let hr = unsafe {
            DwmGetWindowAttribute(
                self.hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
                (&raw mut value).cast(),
                size_of::<i32>() as u32,
            )
        };
        (hr == 0 && (0..=1).contains(&value)).then_some(value == 1)
    }

    /// Explorer has left something in the old theme. Remind it, a few times
    /// and only after it had the time to finish on its own.
    pub fn note_mixed(&self) {
        if self.reminded.get() < REMINDERS && !self.waiting.replace(true) {
            // SAFETY: A timer of this window with a procedure of this module.
            unsafe { SetTimer(self.hwnd, ID, 400, Some(remind)) };
        }
    }

    fn remind(&self) {
        self.waiting.set(false);
        let mixed = self.mixed();
        // SAFETY: Scalar queries.
        let shown = unsafe { IsWindowVisible(self.hwnd) != 0 && IsIconic(self.hwnd) == 0 };
        // Painting a minimized window again comes back to `note_mixed`.
        let Some(&first) = mixed.first().filter(|_| shown) else {
            return;
        };
        let count = self.reminded.get();
        self.reminded.set(count + 1);
        self.pending.set(true);
        self.note(|s| s.reminders = s.reminders.saturating_add(1));
        // The same message that Windows sends to the frame when the theme
        // changes. If that isn't enough, tell the windows down to the pane.
        let mut targets = vec![self.hwnd];
        if count > 0 {
            let mut path = Vec::new();
            let mut next = first;
            while !next.is_null() && next != self.hwnd && path.len() < 32 {
                path.push(next);
                // SAFETY: Parent walk over borrowed handles.
                next = unsafe { GetAncestor(next, GA_PARENT) };
            }
            targets = path.into_iter().rev().collect();
        }
        for target in targets {
            // SAFETY: Windows of this thread, a target that is gone by now
            // fails. The text is constant and only read during the call.
            unsafe {
                let area = w!("ImmersiveColorSet") as LPARAM;
                SendMessageW(target, WM_SETTINGCHANGE, 0, area);
                if count > 0 {
                    SendMessageW(target, WM_THEMECHANGED, 0, 0);
                }
            }
        }
        self.redraw(0);
    }

    /// Visible panes in the other theme. Those of hidden tabs can wait.
    fn mixed(&self) -> Vec<HWND> {
        let mut found = self.followed(|pane| pane.mixed());
        // SAFETY: Scalar query.
        found.retain(|&pane| unsafe { IsWindowVisible(pane) } != 0);
        found
    }

    /// All followed windows for which `test` holds.
    fn followed(&self, test: impl Fn(&Pane) -> bool) -> Vec<HWND> {
        let mut found = descendants(self.hwnd);
        found.retain(|&child| {
            let mut data = 0;
            // SAFETY: Set by follow and valid while the subclass exists.
            unsafe {
                GetWindowSubclass(child, Some(pane::procedure), ID, &mut data) != 0
                    && test(&*(data as *const Pane))
            }
        });
        found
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

    /// Follows a window of this frame with a subclass. Does nothing if it is
    /// followed already. Returns whether it is new, or None without success.
    fn follow(self: &Rc<Self>, child: HWND, kind: Kind, role: Role) -> Option<bool> {
        // SAFETY: Windows of this thread. Subclass data is one Pane reference
        // that the procedure releases with its window.
        unsafe {
            let mut data = 0;
            if GetWindowSubclass(child, Some(pane::procedure), ID, &mut data) != 0 {
                return Some(false);
            }
            let pane = Rc::into_raw(Pane::new(child, kind, role, self.clone()));
            if SetWindowSubclass(child, Some(pane::procedure), ID, pane as usize) == 0 {
                drop(Rc::from_raw(pane));
                return None;
            }
        }
        Some(true)
    }

    /// Top row of an island that takes the place of the file list. The command
    /// bar and the title bar are islands as well, but only a few rows high.
    fn page_top(&self, island: HWND, header: i32, bottom: i32) -> Option<i32> {
        let mut r = RECT::default();
        // SAFETY: Scalar queries, one local rectangle is written.
        unsafe {
            if IsWindowVisible(island) == 0 || GetClientRect(island, &mut r) == 0 {
                return None;
            }
            MapWindowPoints(island, self.hwnd, (&raw mut r).cast(), 2);
        }
        let tall = (r.bottom.min(bottom) - r.top) * 2 > bottom - header;
        (r.top >= header && tall && r.left != r.right).then_some(r.top)
    }

    /// Home and Gallery, with everything around them followed: any of these
    /// windows can paint its white background below them again.
    fn find_pages(
        self: &Rc<Self>,
        islands: Vec<HWND>,
        header: i32,
        bottom: i32,
    ) -> Vec<(HWND, i32)> {
        let mut pages = Vec::new();
        for island in islands {
            let Some(tab) = ancestors(self.hwnd, island) else {
                continue;
            };
            let page = self.page_top(island, header, bottom);
            if tab.last().map(String::as_str) == Some("ShellTabWindowClass") {
                // Reports when it is shown, moved or hidden.
                self.follow(island, Kind::Container, Role::Other);
            }
            let Some(top) = page else { continue };
            // SAFETY: Parent walk over borrowed handles, ends at the frame.
            let mut parent = unsafe { GetAncestor(island, GA_PARENT) };
            while !parent.is_null() && parent != self.hwnd {
                self.follow(parent, Kind::Container, Role::Other);
                parent = unsafe { GetAncestor(parent, GA_PARENT) };
            }
            pages.push((island, top));
        }
        pages
    }

    fn scan(self: &Rc<Self>) {
        self.queued.set(false);
        let mut client = RECT::default();
        // SAFETY: Scalar queries on this thread's own windows.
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
        let mut islands = Vec::new();
        for child in descendants(self.hwnd) {
            let name = class(child);
            if name == ISLAND {
                islands.push(child);
            }
            let Some((kind, role)) = classify(self.hwnd, child, &name) else {
                continue;
            };
            let Some(new) = self.follow(child, kind, role) else {
                continue;
            };
            // SAFETY: Windows of this thread, see above.
            unsafe {
                if new && kind != Kind::Container {
                    InvalidateRect(child, null(), 1);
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
        let mut pages = if self.bar.enabled() {
            self.find_pages(islands, header, client.bottom)
        } else {
            Vec::new()
        };
        let mut found = self.show_bar(cut.is_some(), !pages.is_empty());
        if !found.page {
            pages.clear();
        }
        if cut.is_none() {
            // The tree can be turned off. Without glass below it, a clear bar
            // would be black.
            cut = pages.iter().map(|page| page.1).min();
            if cut.is_none() && found.root {
                found = self.show_bar(false, false);
            }
        }
        let glass = found.root;
        let pages: Vec<HWND> = pages.into_iter().map(|page| page.0).collect();
        self.pages.replace(pages);
        let under = cut.filter(|&y| glass && header < y).map(|y| [header, y]);
        self.under.set(under);
        if under.is_some() {
            // Whatever Explorer painted below the bar has to be clear as well.
            cut = Some(header);
        }
        let mixed = !self.mixed().is_empty();
        let repaired = !mixed && self.pending.replace(false);
        self.note(|s| {
            s.mixed = mixed;
            s.repairs = s.repairs.saturating_add(u8::from(repaired));
            (s.lists, s.trees) = (lists, trees);
            (s.bar, s.page, s.parts) = (glass, found.page, found.parts);
            s.held = bar::holds();
        });
        let bottom = cut.map_or(0, |y| client.bottom - y);
        let moved = self.cut.replace(cut) != cut;
        self.extend(header, bottom, false);
        for child in containers {
            self.clear_under(child);
        }
        // A page that has grown covers white rows of its parent, and neither
        // of them has to paint again for that.
        self.clear_pages();
        if under.is_some() || !self.pages.borrow().is_empty() {
            // SAFETY: A timer of this window with a procedure of this module.
            unsafe { SetTimer(self.hwnd, LATE, 300, Some(late)) };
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

    /// Explorer can also paint a background without a message that we see, just
    /// after it has opened or moved something. Look once more.
    fn clear_late(&self) {
        for container in self.followed(|pane| pane.contains_panes()) {
            self.clear_under(container);
        }
        self.clear_pages();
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

    /// The same for whatever lies below Home or Gallery. The island covers
    /// these pixels with its own content, so nothing visible is written.
    pub fn clear_pages(&self) {
        let Ok(pages) = self.pages.try_borrow() else {
            return;
        };
        for &island in pages.iter() {
            let mut r = RECT::default();
            // SAFETY: Windows of this thread. A handle that is gone fails.
            unsafe {
                if GetClientRect(island, &mut r) == 0 {
                    continue;
                }
                let dc = GetDCEx(island, null_mut(), DCX_CACHE | DCX_CLIPSIBLINGS);
                if !dc.is_null() {
                    PatBlt(dc, 0, 0, r.right, r.bottom, BLACKNESS);
                    ReleaseDC(island, dc);
                }
            }
        }
    }

    /// `panes` and `page` tell where there is glass to show.
    fn show_bar(&self, panes: bool, page: bool) -> bar::Found {
        // Never the color of a pane that was left in the old theme.
        let ground = self.ground();
        if !self.bar.enabled() || ground.is_none() {
            return bar::Found::default();
        }
        let color = ground.filter(|_| panes || page);
        let color = color.map(|ground| bar_color(ground, self.tint.get()));
        bar::show(color, page, ground)
    }

    /// Explorer is about to change the theme. That can take seconds, and the
    /// material below the panes changes first. Until Explorer paints again,
    /// the old text would be on glass of the other theme: make it solid now.
    fn brace(&self) {
        if apps_light() != self.setting.get() {
            self.renew();
            self.redraw(RDW_UPDATENOW);
        }
    }

    /// The theme may be another one. Explorer often tells only this window.
    fn renew(&self) {
        // Not for every message, `remind` sends some of them itself.
        let setting = apps_light();
        if self.setting.replace(setting) != setting {
            self.changed.set(true);
            self.reminded.set(0);
        }
        self.followed(|pane| {
            pane.renew();
            false
        });
        self.judge();
        self.redraw(0);
    }

    // Other windows of this thread may still want it.
    fn restore_bar(&self) -> bool {
        self.bar.stop(|| {
            FRAMES.with_borrow(|frames| frames.iter().any(|f| f.bar.enabled()))
                || bar::restore(self.ground())
        })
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
        // Keep the subclass and both HWND markers until WinUI confirms the
        // rollback. After an owner crash there is no caller to retry once.
        if !self.restore_bar() && !(owner_lost && self.restore_bar()) {
            return;
        }
        self.under.set(None);
        self.pages.take();
        self.reminded.set(REMINDERS);
        // SAFETY: All windows belong to this thread. Every removed subclass
        // gives back the one reference it owned.
        unsafe {
            KillTimer(self.hwnd, ID);
            KillTimer(self.hwnd, LATE);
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
            .filter(|f| f.bar.enabled())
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
        bar: BarSession::new(with_bar),
        grounds: Cell::default(),
        light: Cell::new(None),
        setting: Cell::new(apps_light()),
        changed: Cell::new(false),
        pending: Cell::new(false),
        reminded: Cell::new(0),
        waiting: Cell::new(false),
        cut: Cell::new(None),
        panes: Cell::new([null_mut(); 2]),
        under: Cell::new(None),
        pages: RefCell::default(),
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
        if !watch(owner, Some(hwnd)) {
            // No drawing has started. Leave the application's backdrop
            // marker intact so its fallback can still restore the window.
            RemovePropW(hwnd, ATTACHED);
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
    imports::install();
    frame.judge();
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
fn watch(owner: u32, new_frame: Option<HWND>) -> bool {
    if owner == 0 {
        return false;
    }
    // Publish the owner and frame together. Even if the process exits during
    // spawn, the worker cannot snapshot ALL before this registration.
    let Ok(mut all) = ALL.lock() else {
        return false;
    };
    if OWNER.load(Relaxed) != owner as usize {
        if !start_wait(owner) {
            return false;
        }
        OWNER.store(owner as usize, Relaxed);
    }
    if let Some(hwnd) = new_frame {
        all.push(hwnd as usize);
    }
    true
}

#[test]
fn failed_owner_wait_cannot_publish_a_frame_or_poison_a_retry() {
    // A failed open must never mark this PID as already monitored.
    for owner in [0, u32::MAX, u32::MAX] {
        assert!(!watch(owner, Some(null_mut())));
        assert_eq!(OWNER.load(Relaxed), 0);
        assert!(ALL.lock().unwrap().is_empty());
    }
}

fn start_wait(owner: u32) -> bool {
    // SAFETY: A successful OpenProcess returns one owned, non-pseudo handle.
    // The closure drops it even if the OS refuses to create the worker.
    let process = unsafe {
        let handle = OpenProcess(PROCESS_SYNCHRONIZE, 0, owner);
        if handle.is_null() {
            return false;
        }
        OwnedHandle::from_raw_handle(handle)
    };
    let lost = move || {
        // SAFETY: Waits on the handle above, then posts scalars. A frame that
        // is gone or belongs to a newer owner ignores the message.
        unsafe {
            WaitForSingleObject(process.as_raw_handle(), INFINITE);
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
    std::thread::Builder::new()
        .name("explorer-glass-owner".into())
        .spawn(lost)
        .is_ok()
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
                    | ISLAND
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
            if !watch(owner, None) {
                return 0;
            }
            // Finish a pending rollback before switching modes. A zero reply
            // is a failed attach, not a valid status for the new mode.
            if (!with_bar || !frame.bar.enabled()) && !frame.restore_bar() {
                return 0;
            }
            if with_bar {
                frame.bar.enable();
                bar::connect();
            } else {
                frame.pages.take();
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
    if matches!(msg, WM_THEMECHANGED | WM_SETTINGCHANGE | WM_SYSCOLORCHANGE) {
        guard(|| find(hwnd).inspect(|frame| frame.brace()));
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
                    if matches!(msg, WM_THEMECHANGED | WM_SETTINGCHANGE | WM_SYSCOLORCHANGE) {
                        frame.renew();
                    }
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
