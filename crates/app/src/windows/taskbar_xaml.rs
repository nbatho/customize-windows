#![cfg(all(windows, target_arch = "x86_64"))]

#[path = "taskbar_xaml_protocol.rs"]
mod protocol;
#[path = "taskbar_xaml/xaml_com.rs"]
mod xaml_com;

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::MaybeUninit;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock};

use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::System::Memory::{FILE_MAP_WRITE, OpenFileMappingW};
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::{BOOL, BSTR, GUID, HRESULT, w};

use customize_windows_core::glass::{Brush, Surface};
use customize_windows_core::taskbar::TaskbarLayout;
use protocol::{
    CLSID, FAILED, READY, RESTORE_FAILED, RESTORED, RETRY, STOP, WATCH_REJECTED, event_name,
};
use xaml_com::{
    Change, ComBox, ComInterface, IUnknown, Property, Ptr, Thickness, com_out, succeeded,
};

const FACTORY: GUID = GUID::from_u128(0x00000001_0000_0000_c000_000000000046);
const SITE: GUID = GUID::from_u128(0xfc4801a3_2ba9_11cf_a229_00aa003d7352);
const DIAGNOSTICS: GUID = GUID::from_u128(0x18c9e2b6_3f43_4116_9f2b_ff935d7770d2);
const TREE: GUID = GUID::from_u128(0xa593b11a_d17f_48bb_8f66_83910731c8a5);
const CALLBACK: GUID = GUID::from_u128(0xaa7a8931_80e4_4fec_8f3b_553f87b4966e);
const CALLBACK2: GUID = GUID::from_u128(0xbad9eb88_ae77_4397_b948_5fa2db0a19ea);
const RESTORE: u32 = WM_APP + 1;
const REFRESH: u32 = WM_APP + 2;
const WINDOW_CLASS: *const u16 = w!("CustomizeWindows.TaskbarXaml.Restore.V3");

#[repr(C)]
struct ParentChild {
    parent: u64,
    _child: u64,
    _index: u32,
}

#[repr(C)]
struct SourceInfo {
    file: BSTR,
    _line: u32,
    _column: u32,
    _position: u32,
    hash: BSTR,
}

#[repr(C)]
struct Element {
    id: u64,
    source: MaybeUninit<SourceInfo>,
    kind: MaybeUninit<BSTR>,
    name: MaybeUninit<BSTR>,
    _children: MaybeUninit<u32>,
}

struct Bstr(BSTR);

impl Bstr {
    fn units(&self) -> &[u16] {
        if self.0.is_null() {
            return &[];
        }
        // SAFETY: The BSTR owns the length prefix and its UTF-16 allocation.
        unsafe { std::slice::from_raw_parts(self.0, SysStringLen(self.0) as usize) }
    }

    fn is(&self, text: &str) -> bool {
        self.units().iter().copied().eq(text.encode_utf16())
    }
}

impl Drop for Bstr {
    fn drop(&mut self) {
        // SAFETY: Each transferred BSTR is freed once. SysFreeString accepts NULL.
        unsafe { SysFreeString(self.0) };
    }
}

struct Events {
    glass: Option<(Surface, u8)>,
    levels: protocol::Levels,
    change: OwnedHandle,
    owner: OwnedHandle,
    stop: OwnedHandle,
    ready: OwnedHandle,
    restored: OwnedHandle,
    failed: OwnedHandle,
    watch_rejected: OwnedHandle,
    restore_failed: OwnedHandle,
    retry: OwnedHandle,
}

impl Events {
    fn snapshot(&self) -> Option<(TaskbarLayout, Option<[u8; 2]>)> {
        TaskbarLayout::decode(
            self.levels
                .word()
                .load(std::sync::atomic::Ordering::Acquire),
        )
    }

    fn open(data: &str) -> Option<Self> {
        let (owner, token) = data.split_once('-')?;
        let owner = owner.parse::<u32>().ok().filter(|owner| *owner != 0)?;
        if token.len() != 32 || !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return None;
        }
        let event = |name| {
            // SAFETY: The name is terminated. A successful result owns a new handle.
            own(unsafe {
                OpenEventW(
                    PROCESS_SYNCHRONIZE | EVENT_MODIFY_STATE,
                    0,
                    event_name(data, name).as_ptr(),
                )
            })
        };
        // SAFETY: Only wait access is requested for the controller process.
        let owner = own(unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, owner) })?;
        // SAFETY: Open only the session's mapping. The name lives through the call.
        let mapping = own(unsafe {
            OpenFileMappingW(
                FILE_MAP_WRITE,
                0,
                event_name(data, protocol::LEVELS).as_ptr(),
            )
        })?;
        let levels = protocol::Levels::map(mapping)?;
        let glass = Surface::decode(levels.word().load(std::sync::atomic::Ordering::Acquire));
        if let Some((surface, _)) = glass {
            let path = std::env::current_exe().ok()?;
            if !path
                .to_string_lossy()
                .to_ascii_lowercase()
                .ends_with(&format!("\\{}", surface.image().to_ascii_lowercase()))
            {
                return None;
            }
        }
        let result = Self {
            glass,
            levels,
            change: event(protocol::CHANGE)?,
            owner,
            stop: event(STOP)?,
            ready: event(READY)?,
            restored: event(RESTORED)?,
            failed: event(FAILED)?,
            watch_rejected: event(WATCH_REJECTED)?,
            restore_failed: event(RESTORE_FAILED)?,
            retry: event(RETRY)?,
        };
        if glass.is_some() {
            let connected = event(protocol::GLASS_CONNECTED)?;
            // SAFETY: Private manual-reset event opened with EVENT_MODIFY_STATE.
            // No XAML object can be touched before the owner sees this signal.
            if unsafe { SetEvent(connected.as_raw_handle()) } == 0 {
                return None;
            }
            if signaled(&result.stop) {
                signal(&result.restored);
                return None;
            }
        }
        Some(result)
    }
}

fn own(handle: HANDLE) -> Option<OwnedHandle> {
    // SAFETY: Non-null handles passed here were opened by this process.
    (!handle.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(handle) })
}

fn signal(event: &OwnedHandle) {
    // SAFETY: The event remains open and has EVENT_MODIFY_STATE access.
    unsafe { SetEvent(event.as_raw_handle()) };
}

fn signaled(handle: &OwnedHandle) -> bool {
    // SAFETY: The handle remains open for this nonblocking wait.
    unsafe { WaitForSingleObject(handle.as_raw_handle(), 0) == WAIT_OBJECT_0 }
}

fn wait(handles: &[&OwnedHandle]) -> u32 {
    let raw: Vec<_> = handles
        .iter()
        .map(|handle| handle.as_raw_handle())
        .collect();
    // SAFETY: The caller keeps each handle open and the small array stays valid.
    unsafe { WaitForMultipleObjects(raw.len() as u32, raw.as_ptr(), 0, INFINITE) }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Frame,
    Background,
    Button,
    IconPanel,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Role {
    Glass(Brush),
    Fill,
    Stroke,
    Frame,
    Button,
    Icon,
}

impl Role {
    fn changes(self, layout: TaskbarLayout, levels: Option<[u8; 2]>) -> Vec<Change> {
        let mut changes = Vec::new();
        match self {
            Self::Fill | Self::Stroke => {
                if let Some(pair) = levels {
                    changes.push(Change::Opacity(pair[usize::from(self == Self::Stroke)]));
                }
                if self == Self::Fill && layout.radius != 0 {
                    changes.extend([
                        Change::RadiusX(layout.radius),
                        Change::RadiusY(layout.radius),
                    ]);
                }
            }
            Self::Frame => {
                if layout.gap != 0 || layout.inset != 0 {
                    changes.push(Change::Margin(Thickness {
                        left: layout.inset.into(),
                        top: 0.0,
                        right: layout.inset.into(),
                        bottom: layout.gap.into(),
                    }));
                }
                if layout.height != 0 {
                    changes.push(Change::Height(layout.height));
                }
            }
            Self::Button => {
                if layout.button != 0 {
                    changes.push(Change::Width(layout.button));
                }
                if layout.spacing != 0 {
                    let side = f64::from(layout.spacing) / 2.0;
                    changes.push(Change::Margin(Thickness {
                        left: side,
                        right: side,
                        ..Default::default()
                    }));
                }
            }
            Self::Icon if layout.icon != 0 => {
                changes.extend([Change::Width(layout.icon), Change::Height(layout.icon)])
            }
            _ => {}
        }
        changes
    }
}

struct Layer {
    background: Option<xaml_com::brush::Background>,
    events: Arc<Events>,
    properties: Vec<Property>,
    role: Role,
    // The glass surface's own background, see Surface::is_main.
    main: bool,
}

impl Layer {
    fn apply(&mut self, levels: Option<[u8; 2]>) -> bool {
        if let Some(background) = &mut self.background {
            return background.apply();
        }
        let opacity = levels.map(|pair| pair[usize::from(self.role == Role::Stroke)]);
        Property::apply_all(&mut self.properties, opacity)
    }

    fn restore(&mut self) -> bool {
        if let Some(background) = &mut self.background {
            return background.restore();
        }
        Property::restore_all(&mut self.properties)
    }
}

// Start may add its overlay before the main Border, or keep it alive while
// replacing the Border. Win+A lists its media card before the main region.
// Only change them in this session and apartment after reading back a live
// main brush. Keep their original local values.
fn sync_overlays(layers: &mut HashMap<u64, Layer>, events: &Arc<Events>) -> bool {
    let ready = layers.values().any(|layer| {
        Arc::ptr_eq(&layer.events, events)
            && layer.main
            && layer
                .background
                .as_ref()
                .is_some_and(|brush| brush.installed())
    });
    layers
        .values_mut()
        .filter(|layer| {
            Arc::ptr_eq(&layer.events, events)
                && matches!(layer.role, Role::Glass(_))
                && !layer.main
        })
        .all(|overlay| {
            if ready {
                // The media card gets a new background from the shell with each
                // track. Leave that one alone instead of ending the session.
                overlay.apply(None)
                    || overlay
                        .background
                        .as_ref()
                        .is_some_and(|brush| brush.superseded())
            } else {
                overlay.restore()
            }
        })
}

thread_local! {
    // XAML objects and their captured values are acquired and released on
    // their own apartment, including when Explorer creates a second tray.
    static BASELINES: RefCell<HashMap<u64, Layer>> = RefCell::new(HashMap::new());
}

#[derive(Default)]
struct Mailboxes {
    acrylic: AtomicUsize,
    overlays: AtomicUsize,
    windows: Mutex<Vec<usize>>,
    closing: AtomicBool,
    fills: AtomicUsize,
    strokes: AtomicUsize,
    frames: AtomicUsize,
    buttons: AtomicUsize,
    icons: AtomicUsize,
}

impl Mailboxes {
    fn count(&self, role: Role) -> &AtomicUsize {
        match role {
            Role::Glass(kind) if kind.acrylic() => &self.acrylic,
            Role::Glass(_) => &self.overlays,
            Role::Fill => &self.fills,
            Role::Stroke => &self.strokes,
            Role::Frame => &self.frames,
            Role::Button => &self.buttons,
            Role::Icon => &self.icons,
        }
    }

    fn supports(&self, events: &Events) -> bool {
        if events.glass.is_some() {
            return self.acrylic.load(Relaxed) > 0;
        }
        let Some((layout, levels)) = events.snapshot() else {
            return false;
        };
        self.supports_snapshot(layout, levels)
    }

    fn supports_snapshot(&self, layout: TaskbarLayout, levels: Option<[u8; 2]>) -> bool {
        ((levels.is_none() && layout.radius == 0) || self.fills.load(Relaxed) > 0)
            && (levels.is_none_or(|pair| pair[1] == 0) || self.strokes.load(Relaxed) > 0)
            && (!layout.frame() || self.frames.load(Relaxed) > 0)
            && ((layout.button == 0 && layout.spacing == 0) || self.buttons.load(Relaxed) > 0)
            && (layout.icon == 0 || self.icons.load(Relaxed) > 0)
    }
    fn refresh(&self) -> bool {
        let Ok(windows) = self.windows.lock().map(|windows| windows.clone()) else {
            return false;
        };
        windows.into_iter().all(|target| {
            let mut result = 0;
            // SAFETY: A wakeup carries no data. Only the owning XAML thread
            // reads the current session and accesses the corresponding objects.
            unsafe {
                let hwnd = target as HWND;
                IsWindow(hwnd) == 0
                    || (SendMessageTimeoutW(
                        hwnd,
                        REFRESH,
                        0,
                        0,
                        SMTO_ABORTIFHUNG | SMTO_BLOCK,
                        2000,
                        &mut result,
                    ) != 0
                        && result == 1)
            }
        })
    }

    fn add_current(&self) -> bool {
        // SAFETY: GetCurrentThreadId returns the current callback thread's identity.
        let thread = unsafe { GetCurrentThreadId() };
        let Ok(mut windows) = self.windows.lock() else {
            return false;
        };
        if self.closing.load(Relaxed) {
            return false;
        }
        // SAFETY: Entries are private HWNDs created here and destroyed by restore().
        if windows.iter().any(|window| unsafe {
            GetWindowThreadProcessId(*window as HWND, null_mut()) == thread
        }) {
            return true;
        }
        let Some(instance) = restore_class() else {
            return false;
        };
        // SAFETY: This thread owns the new message-only window. No pointer data is sent.
        let window = unsafe {
            CreateWindowExW(
                0,
                WINDOW_CLASS,
                null(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                null_mut(),
                instance,
                null(),
            )
        };
        if window.is_null() {
            return false;
        }
        windows.push(window as usize);
        true
    }

    fn restore(&self) -> bool {
        self.closing.store(true, Relaxed);
        let Ok(mut windows) = self.windows.lock() else {
            return false;
        };
        // Do not hold the lock while sending synchronous messages into XAML.
        let current = std::mem::take(&mut *windows);
        drop(windows);
        let remaining: Vec<_> = current
            .into_iter()
            .filter(|window| {
                let mut result = 0;
                // SAFETY: Each target is a private message-only window on a XAML
                // thread. The message carries no pointers and is safe on timeout.
                unsafe {
                    let window = *window as HWND;
                    IsWindow(window) != 0
                        && (SendMessageTimeoutW(
                            window,
                            RESTORE,
                            0,
                            0,
                            SMTO_ABORTIFHUNG | SMTO_BLOCK,
                            2000,
                            &mut result,
                        ) == 0
                            || result != 1)
                }
            })
            .collect();
        let complete = remaining.is_empty();
        if let Ok(mut windows) = self.windows.lock() {
            *windows = remaining;
        }
        complete
    }
}

fn restore_class() -> Option<HINSTANCE> {
    static INSTANCE: OnceLock<Option<usize>> = OnceLock::new();
    let instance = INSTANCE.get_or_init(|| {
        let mut module = null_mut();
        // SAFETY: The address identifies this DLL. Pin it so Explorer can always
        // dispatch a restore window or release an outstanding COM reference.
        unsafe {
            if GetModuleHandleExW(
                GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_PIN,
                restore_proc as *const u16,
                &mut module,
            ) == 0
            {
                return None;
            }
            let class = WNDCLASSW {
                lpfnWndProc: Some(restore_proc),
                hInstance: module,
                lpszClassName: WINDOW_CLASS,
                ..Default::default()
            };
            (RegisterClassW(&class) != 0).then_some(module as usize)
        }
    });
    instance.map(|module| module as HINSTANCE)
}

unsafe extern "system" fn restore_proc(
    window: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if msg == REFRESH {
        return BASELINES
            .try_with(|baselines| {
                baselines.try_borrow_mut().is_ok_and(|mut layers| {
                    let Some(first) = layers.values().next() else {
                        return true;
                    };
                    let events = first.events.clone();
                    if signaled(&events.stop) || signaled(&events.owner) || signaled(&events.failed)
                    {
                        return false;
                    }
                    events.snapshot().is_some_and(|(_, levels)| {
                        layers
                            .values_mut()
                            .filter(|layer| matches!(layer.role, Role::Fill | Role::Stroke))
                            .all(|layer| Arc::ptr_eq(&events, &layer.events) && layer.apply(levels))
                    })
                }) as LRESULT
            })
            .unwrap_or(0);
    }
    if msg == RESTORE {
        let restored = BASELINES
            .try_with(|baselines| {
                let Ok(mut baselines) = baselines.try_borrow_mut() else {
                    return false;
                };
                baselines.retain(|_, value| !value.restore());
                if baselines.is_empty() {
                    *baselines = HashMap::new();
                    true
                } else {
                    false
                }
            })
            .unwrap_or(false);
        if restored {
            // SAFETY: The callback executes on this window's owning XAML thread.
            unsafe { DestroyWindow(window) };
            return 1;
        }
        return 0;
    }
    // SAFETY: Unhandled parameters are passed unchanged to the default procedure.
    unsafe { DefWindowProcW(window, msg, wparam, lparam) }
}

struct Watcher {
    // XAML Diagnostics calls the watcher back on the thread of each element.
    diagnostics: Ptr,
    events: Arc<Events>,
    mailboxes: Arc<Mailboxes>,
    ancestors: Mutex<HashMap<u64, (u64, Kind)>>,
}

impl ComInterface for Watcher {
    const IID: GUID = CALLBACK2;
    const OTHER_IID: Option<GUID> = Some(CALLBACK);
    type Methods = WatchMethods;
    const METHODS: Self::Methods = WatchMethods {
        change,
        state_changed,
    };
}

#[repr(C)]
struct WatchMethods {
    change: unsafe extern "system" fn(*mut ComBox<Watcher>, ParentChild, Element, u32) -> HRESULT,
    state_changed: unsafe extern "system" fn(*mut ComBox<Watcher>, u64, u32, *const u16) -> HRESULT,
}

unsafe extern "system" fn state_changed(
    _: *mut ComBox<Watcher>,
    _: u64,
    _: u32,
    _: *const u16,
) -> HRESULT {
    S_OK
}

unsafe extern "system" fn change(
    this: *mut ComBox<Watcher>,
    relation: ParentChild,
    element: Element,
    mutation: u32,
) -> HRESULT {
    // SAFETY: The callback registration owns this object throughout the call.
    let watcher = unsafe { &(*this).data };
    if mutation == 1 {
        if watcher.mailboxes.closing.load(Relaxed) {
            return S_OK;
        }
        // Only the handle is initialized on Remove.
        if let Ok(mut ancestors) = watcher.ancestors.lock() {
            ancestors.remove(&element.id);
        }
        let _ = BASELINES.try_with(|baselines| {
            if let Ok(mut baselines) = baselines.try_borrow_mut() {
                if let Some(previous) = baselines.get_mut(&element.id) {
                    if previous.restore() {
                        watcher.mailboxes.count(previous.role).fetch_sub(1, Relaxed);
                        baselines.remove(&element.id);
                        if watcher.events.glass.is_some()
                            && !sync_overlays(&mut baselines, &watcher.events)
                        {
                            signal(&watcher.events.failed);
                        }
                    } else {
                        signal(&watcher.events.failed);
                    }
                }
            }
        });
        return S_OK;
    }
    if mutation != 0 {
        return S_OK;
    }
    // SAFETY: On Add, the callback receives initialized, owned BSTR fields.
    let (kind, name, _file, _hash) = unsafe {
        let source = element.source.assume_init();
        (
            Bstr(element.kind.assume_init()),
            Bstr(element.name.assume_init()),
            Bstr(source.file),
            Bstr(source.hash),
        )
    };
    if watcher.mailboxes.closing.load(Relaxed) {
        return S_OK;
    }
    let (role, main) = if let Some((surface, _)) = watcher.events.glass {
        if name.units().is_empty() || name.units().len() > 64 || kind.units().len() > 96 {
            return S_OK;
        }
        let name = String::from_utf16_lossy(name.units());
        let Some(brush) = surface.brush(&String::from_utf16_lossy(kind.units()), &name) else {
            return S_OK;
        };
        (Role::Glass(brush), surface.is_main(&name))
    } else {
        let Ok(mut ancestors) = watcher.ancestors.lock() else {
            signal(&watcher.events.failed);
            return S_OK;
        };
        let node = if kind.is("Taskbar.TaskbarFrame") {
            Kind::Frame
        } else if kind.is("Taskbar.TaskbarBackground") {
            Kind::Background
        } else if kind.is("Taskbar.TaskListButton") {
            Kind::Button
        } else if name.is("IconPanel") || kind.is("Taskbar.TaskListLabeledButtonPanel") {
            Kind::IconPanel
        } else {
            Kind::Other
        };
        ancestors.insert(element.id, (relation.parent, node));
        let role = if node == Kind::Frame {
            Role::Frame
        } else if node == Kind::Button && belongs_to_frame(&ancestors, relation.parent, &[]) {
            Role::Button
        } else if name.is("Icon")
            && belongs_to_frame(
                &ancestors,
                relation.parent,
                &[Kind::IconPanel, Kind::Button],
            )
        {
            Role::Icon
        } else if (name.is("BackgroundFill") || name.is("BackgroundStroke"))
            && kind.is("Windows.UI.Xaml.Shapes.Rectangle")
            && belongs_to_frame(&ancestors, relation.parent, &[Kind::Background])
        {
            if name.is("BackgroundFill") {
                Role::Fill
            } else {
                Role::Stroke
            }
        } else {
            return S_OK;
        };
        (role, false)
    };
    let snapshot = if watcher.events.glass.is_some() {
        Some((TaskbarLayout::default(), None))
    } else {
        watcher.events.snapshot()
    };
    let Some((layout, levels)) = snapshot else {
        signal(&watcher.events.failed);
        return S_OK;
    };
    let changes = role.changes(layout, levels);
    if changes.is_empty() && watcher.events.glass.is_none() {
        return S_OK;
    }
    let _ = BASELINES.try_with(|baselines| {
        let Ok(mut baselines) = baselines.try_borrow_mut() else {
            return;
        };
        if baselines.contains_key(&element.id) {
            return;
        }
        if signaled(&watcher.events.stop)
            || signaled(&watcher.events.owner)
            || signaled(&watcher.events.failed)
        {
            return;
        }
        if !watcher.mailboxes.add_current() {
            signal(&watcher.events.failed);
            return;
        }
        // SAFETY: IXamlDiagnostics slot 6 resolves this live callback handle.
        let resolved = unsafe {
            let get: unsafe extern "system" fn(*mut c_void, u64, *mut *mut c_void) -> HRESULT =
                watcher.diagnostics.slot(6);
            com_out(|out| get(watcher.diagnostics.raw(), element.id, out))
        };
        let background = if let (Role::Glass(kind), Some((_, tint))) = (role, watcher.events.glass)
        {
            let Some(value) = resolved
                .as_ref()
                .and_then(|source| xaml_com::brush::Background::capture(source, kind, tint))
            else {
                // Leave bindings and unsupported controls unchanged.
                return;
            };
            Some(value)
        } else {
            None
        };
        let Some(properties) = resolved.and_then(|source| {
            changes
                .into_iter()
                .map(|change| Property::capture(&source, change))
                .collect::<Option<Vec<_>>>()
        }) else {
            signal(&watcher.events.failed);
            return;
        };
        // Capture every original local value before writing any property.
        let layer = baselines.entry(element.id).or_insert(Layer {
            background,
            events: watcher.events.clone(),
            properties,
            role,
            main,
        });
        watcher.mailboxes.count(role).fetch_add(1, Relaxed);
        // An overlay must never be cleared by itself if the platform
        // skipped or rejected the main Acrylic background.
        let glass = watcher.events.glass.is_some();
        if ((!glass || main) && !layer.apply(levels))
            || (glass && !sync_overlays(&mut baselines, &watcher.events))
        {
            signal(&watcher.events.failed);
        } else if main {
            signal(&watcher.events.ready);
        }
    });
    S_OK
}

fn belongs_to_frame(
    nodes: &HashMap<u64, (u64, Kind)>,
    mut parent: u64,
    mut required: &[Kind],
) -> bool {
    for _ in 0..48 {
        let Some(&(next, kind)) = nodes.get(&parent) else {
            return false;
        };
        if kind == Kind::Frame {
            return required.is_empty();
        }
        if required.first() == Some(&kind) {
            required = &required[1..];
        }
        parent = next;
    }
    false
}

fn monitor(diagnostics: Ptr, tree: Ptr, events: Arc<Events>) {
    let mailboxes = Arc::new(Mailboxes::default());
    let watcher = ComBox::allocate(Watcher {
        diagnostics,
        events: events.clone(),
        mailboxes: mailboxes.clone(),
        ancestors: Mutex::new(HashMap::new()),
    });
    // SAFETY: IVisualTreeService slots 3 and 4 pair the subscription and
    // removal. XAML marshals callbacks onto each element's owning thread.
    let advise = unsafe {
        let call: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT = tree.slot(3);
        call(tree.raw(), watcher.raw())
    };
    if advise == E_UNEXPECTED {
        signal(&events.watch_rejected);
    }
    if !succeeded(advise) || (events.glass.is_none() && !mailboxes.supports(&events)) {
        signal(&events.failed);
    }
    if events.glass.is_none() && !signaled(&events.failed) {
        signal(&events.ready);
    }
    // Stop, owner exit and failure have priority over a burst of slider changes.
    while wait(&[&events.stop, &events.owner, &events.failed, &events.change]) == WAIT_OBJECT_0 + 3
    {
        if !mailboxes.supports(&events) || !mailboxes.refresh() {
            if !signaled(&events.stop) {
                signal(&events.failed);
            }
            break;
        }
    }
    mailboxes.closing.store(true, Relaxed);
    let mut subscribed = succeeded(advise);
    let mut restore = || {
        if subscribed {
            // SAFETY: This is the same live service, callback and worker thread
            // that registered the subscription. Keep the reference for retry.
            let unadvise = unsafe {
                let call: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT =
                    tree.slot(4);
                call(tree.raw(), watcher.raw())
            };
            subscribed = !succeeded(unadvise);
        }
        let restored = mailboxes.restore();
        restored && !subscribed
    };
    while !restore() {
        signal(&events.restore_failed);
        // Keep the restore point live for retry. If the owner already exited,
        // the baselines still belong to their XAML windows until Explorer exits.
        if wait(&[&events.retry, &events.owner]) != WAIT_OBJECT_0 {
            if !restore() {
                return;
            }
            break;
        }
    }
    signal(&events.restored);
}

#[derive(Default)]
struct Tap(Mutex<Option<Arc<Events>>>);

impl ComInterface for Tap {
    const IID: GUID = SITE;
    type Methods = SiteMethods;
    const METHODS: Self::Methods = SiteMethods { set_site, get_site };
}

#[repr(C)]
struct SiteMethods {
    set_site: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT,
    get_site: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
}

unsafe extern "system" fn get_site(
    _: *mut c_void,
    _: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    if !out.is_null() {
        // SAFETY: COM supplies a writable result slot.
        unsafe { *out = null_mut() };
    }
    E_NOINTERFACE
}

unsafe extern "system" fn set_site(this: *mut c_void, site: *mut c_void) -> HRESULT {
    // SAFETY: COM retains the site object throughout the call.
    let tap = unsafe { &(*this.cast::<ComBox<Tap>>()).data };
    let Ok(mut current) = tap.0.lock() else {
        return E_FAIL;
    };
    if let Some(events) = current.take() {
        signal(&events.failed);
    }
    if site.is_null() {
        return S_OK;
    }
    // SAFETY: SetSite borrows an IUnknown for the duration of this call.
    let Some(diagnostics) = (unsafe { IUnknown::query(site, &DIAGNOSTICS) }) else {
        return E_NOINTERFACE;
    };
    let mut data = null();
    // SAFETY: IXamlDiagnostics slot 10 returns an owned BSTR.
    let hr = unsafe {
        let get_data: unsafe extern "system" fn(*mut c_void, *mut BSTR) -> HRESULT =
            diagnostics.slot(10);
        get_data(diagnostics.raw(), &mut data)
    };
    let data = Bstr(data);
    if !succeeded(hr) {
        return hr;
    }
    let Some(events) = Events::open(&String::from_utf16_lossy(data.units())).map(Arc::new) else {
        return E_FAIL;
    };
    let Some(tree) = diagnostics.query(&TREE) else {
        signal(&events.failed);
        signal(&events.restored);
        return E_NOINTERFACE;
    };
    // XAML's diagnostic service expects Advise from a worker. Only the
    // diagnostics interfaces cross threads, never a UI element or brush.
    let diagnostic_arg = xaml_com::DiagnosticPtr(diagnostics);
    let tree_arg = xaml_com::DiagnosticPtr(tree);
    let worker_events = events.clone();
    match std::thread::Builder::new()
        .name("taskbar-xaml".into())
        .spawn(move || {
            monitor(
                diagnostic_arg.into_inner(),
                tree_arg.into_inner(),
                worker_events,
            );
        }) {
        Ok(_) => {
            *current = Some(events);
            S_OK
        }
        Err(_) => {
            signal(&events.failed);
            signal(&events.restored);
            E_FAIL
        }
    }
}

struct ClassFactory;

impl ComInterface for ClassFactory {
    const IID: GUID = FACTORY;
    type Methods = ClassMethods;
    const METHODS: Self::Methods = ClassMethods { create, lock };
}

#[repr(C)]
struct ClassMethods {
    create: unsafe extern "system" fn(
        *mut c_void,
        *mut c_void,
        *const GUID,
        *mut *mut c_void,
    ) -> HRESULT,
    lock: unsafe extern "system" fn(*mut c_void, BOOL) -> HRESULT,
}

unsafe extern "system" fn create(
    _: *mut c_void,
    outer: *mut c_void,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    if !outer.is_null() {
        return CLASS_E_NOAGGREGATION;
    }
    // SAFETY: COM supplies the requested IID and an output address.
    unsafe { ComBox::expose(Tap::default(), iid, out) }
}

unsafe extern "system" fn lock(_: *mut c_void, _: BOOL) -> HRESULT {
    S_OK
}

/// # Safety
/// COM supplies valid GUID pointers and a writable interface output.
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(
    clsid: *const GUID,
    iid: *const GUID,
    out: *mut *mut c_void,
) -> HRESULT {
    if clsid.is_null() || out.is_null() {
        return E_POINTER;
    }
    // SAFETY: These non-null pointers follow the COM export contract.
    unsafe {
        *out = null_mut();
        if !xaml_com::guid_eq(&clsid.read(), &CLSID) {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        ComBox::expose(ClassFactory, iid, out)
    }
}

#[unsafe(no_mangle)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}

#[cfg(test)]
mod tests {
    use super::*;

    const DOCK: TaskbarLayout = TaskbarLayout {
        radius: 16,
        inset: 12,
        gap: 4,
        height: 40,
        icon: 24,
        button: 40,
        spacing: 6,
    };
    const ROLES: [Role; 5] = [
        Role::Fill,
        Role::Stroke,
        Role::Frame,
        Role::Button,
        Role::Icon,
    ];

    #[test]
    fn layout_only_preserves_opacity_and_targets_the_expected_dimensions() {
        for role in ROLES {
            assert!(role.changes(TaskbarLayout::default(), None).is_empty());
        }
        assert!(Role::Fill.changes(DOCK, None) == [Change::RadiusX(16), Change::RadiusY(16)]);
        assert!(Role::Stroke.changes(DOCK, None).is_empty());
        assert!(
            Role::Frame.changes(DOCK, None)
                == [
                    Change::Margin(Thickness {
                        left: 12.0,
                        top: 0.0,
                        right: 12.0,
                        bottom: 4.0
                    }),
                    Change::Height(40),
                ]
        );
        assert!(
            Role::Button.changes(DOCK, None)
                == [
                    Change::Width(40),
                    Change::Margin(Thickness {
                        left: 3.0,
                        right: 3.0,
                        ..Default::default()
                    }),
                ]
        );
        assert!(Role::Icon.changes(DOCK, None) == [Change::Width(24), Change::Height(24)]);
        let levels = Some([75, 15]);
        assert!(
            Role::Fill.changes(DOCK, levels)
                == [
                    Change::Opacity(75),
                    Change::RadiusX(16),
                    Change::RadiusY(16)
                ]
        );
        assert!(Role::Stroke.changes(DOCK, levels) == [Change::Opacity(15)]);
    }

    #[test]
    fn missing_required_target_blocks_the_session_until_it_returns() {
        let mailboxes = Mailboxes::default();
        let levels = Some([75, 15]);
        for role in ROLES {
            mailboxes.count(role).store(1, Relaxed);
        }
        for role in ROLES {
            mailboxes.count(role).store(0, Relaxed);
            assert!(!mailboxes.supports_snapshot(DOCK, levels));
            assert_eq!(
                mailboxes.supports_snapshot(DOCK, None),
                role == Role::Stroke
            );
            mailboxes.count(role).store(1, Relaxed);
            assert!(mailboxes.supports_snapshot(DOCK, levels));
        }
    }

    #[test]
    fn icon_requires_a_button_and_panel_inside_the_same_frame() {
        let mut nodes = HashMap::from([
            (1, (0, Kind::Frame)),
            (2, (1, Kind::Button)),
            (3, (2, Kind::Other)),
            (4, (3, Kind::IconPanel)),
        ]);
        let required = &[Kind::IconPanel, Kind::Button];
        assert!(belongs_to_frame(&nodes, 4, required));
        assert!(!belongs_to_frame(&nodes, 3, required));
        assert!(!belongs_to_frame(&nodes, 4, &[Kind::Background]));
        nodes.remove(&2);
        assert!(!belongs_to_frame(&nodes, 4, required));
        nodes.insert(2, (4, Kind::Button));
        assert!(!belongs_to_frame(&nodes, 4, required));
    }
}
