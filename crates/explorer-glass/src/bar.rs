//! The command bar above the panes (New, Sort, View), and Home and Gallery in
//! place of a file list. Explorer draws them with WinUI, so there is no paint
//! to catch. The diagnostics service that Visual
//! Studio uses reports every element, a few of them carry the solid background.
//!
//! Nothing here runs before the option is chosen. The service can't be turned
//! off again and only accepts one subscriber, so it is connected once per
//! Explorer process and stays idle afterwards. Elements are only touched on
//! their own thread and only held weakly, a closed window can go away. The
//! service itself keeps all of them. It lets go when an element is taken out
//! of its window, but not when a window is thrown away whole, so everything it
//! has reported is handed back to it shortly afterwards.
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::mem::{ManuallyDrop, MaybeUninit};
use std::ptr::{NonNull, null, null_mut};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicBool, Ordering::*};

use customize_windows_core::explorer_glass::{
    BarPart, BarTree, Registration, bar_control, bar_part, same_theme,
};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::System::Threading::GetCurrentProcessId;
use windows_sys::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};
use windows_sys::core::{BSTR, GUID, HRESULT, w};

use crate::{frame, guard, wide};

type Raw = *mut c_void;

// Shared with the system XAML version of the service, see xamlOM.h.
const UNKNOWN: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);
const FACTORY: GUID = GUID::from_u128(0x00000001_0000_0000_c000_000000000046);
const SITE: GUID = GUID::from_u128(0xfc4801a3_2ba9_11cf_a229_00aa003d7352);
const DIAGNOSTICS: GUID = GUID::from_u128(0x18c9e2b6_3f43_4116_9f2b_ff935d7770d2);
const TREE: GUID = GUID::from_u128(0xa593b11a_d17f_48bb_8f66_83910731c8a5);
const CALLBACK: GUID = GUID::from_u128(0xaa7a8931_80e4_4fec_8f3b_553f87b4966e);
const CALLBACK2: GUID = GUID::from_u128(0xbad9eb88_ae77_4397_b948_5fa2db0a19ea);
// IXamlDiagnosticsTestHooks: as shipped with Windows, and in the public source.
const RELEASE: [GUID; 2] = [
    GUID::from_u128(0x735941a2_3ee3_495a_8da9_972627003075),
    GUID::from_u128(0x7776037b_cbbe_4de1_ad6f_0dbf1d5817b4),
];
const WEAK_SOURCE: GUID = GUID::from_u128(0x00000038_0000_0000_c000_000000000046);
// Microsoft.UI.Xaml, from Microsoft.UI.winmd. WinRT interfaces never change.
const OBJECT: GUID = GUID::from_u128(0xe7beaee7_160e_50f7_8789_d63463f979fa);
const PROPERTY: GUID = GUID::from_u128(0x61ddc651_0383_5d6f_98ce_5c046aaaaa8f);
const PANEL: GUID = GUID::from_u128(0x76a9caa7_a5d4_5061_a325_17c76f66de51);
const CONTROL: GUID = GUID::from_u128(0xc3ae388d_aa36_5e10_acac_98415f47bcc7);
const BRUSH: GUID = GUID::from_u128(0x2de3cb83_1329_5679_88f8_c822bc5442cb);
const SOLID: GUID = GUID::from_u128(0x7b559384_4daa_54f4_91ef_33a23fd816ca);
/// Our own class, only known to the call in `inject`.
const TAP: GUID = GUID::from_u128(0x5f0c7a52_3c0e_4a53_9f6b_0e7d1b0a4c61);

const NOT_FOUND: HRESULT = 0x8007_0490_u32 as HRESULT;

fn same(a: &GUID, b: &GUID) -> bool {
    (a.data1, a.data2, a.data3, a.data4) == (b.data1, b.data2, b.data3, b.data4)
}

/// One owned reference.
struct Com(NonNull<c_void>);

impl Com {
    fn raw(&self) -> Raw {
        self.0.as_ptr()
    }

    /// # Safety
    /// `index` has to be a slot of this interface and `F` its signature.
    unsafe fn slot<F: Copy>(&self, index: usize) -> F {
        const { assert!(size_of::<F>() == size_of::<usize>()) };
        // SAFETY: Every interface starts with a pointer to its table.
        unsafe {
            let table = self.raw().cast::<*const usize>().read();
            std::mem::transmute_copy(&table.add(index).read())
        }
    }

    /// Runs a call that returns a new reference in its last parameter.
    fn from(call: impl FnOnce(*mut Raw) -> HRESULT) -> Option<Self> {
        let mut out = null_mut();
        let hr = call(&mut out);
        NonNull::new(out).filter(|_| hr >= 0).map(Self)
    }

    /// # Safety
    /// `raw` has to be a live interface for the duration of the call.
    unsafe fn ask(raw: Raw, iid: &GUID) -> Option<Self> {
        type Query = unsafe extern "system" fn(Raw, *const GUID, *mut Raw) -> HRESULT;
        // SAFETY: QueryInterface is slot 0 of every interface.
        unsafe {
            let query: Query = std::mem::transmute(raw.cast::<*const usize>().read().read());
            Self::from(|out| query(raw, iid, out))
        }
    }

    fn query(&self, iid: &GUID) -> Option<Self> {
        // SAFETY: self owns a reference.
        unsafe { Self::ask(self.raw(), iid) }
    }

    fn try_is(&self, other: &Self) -> Option<bool> {
        // Only IUnknown pointers identify an object.
        Some(self.query(&UNKNOWN)?.raw() == other.query(&UNKNOWN)?.raw())
    }

    fn is(&self, other: &Self) -> bool {
        self.try_is(other) == Some(true)
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: Release is slot 2 and gives back the owned reference.
        unsafe {
            let release: unsafe extern "system" fn(Raw) -> u32 = self.slot(2);
            release(self.raw());
        }
    }
}

type Get = unsafe extern "system" fn(Raw, *mut Raw) -> HRESULT;

#[link(name = "combase", kind = "raw-dylib")]
unsafe extern "system" {
    fn WindowsCreateString(source: *const u16, length: u32, text: *mut Raw) -> HRESULT;
    fn WindowsDeleteString(text: Raw) -> HRESULT;
    fn RoGetActivationFactory(class: Raw, iid: *const GUID, out: *mut Raw) -> HRESULT;
}

/// Statics of a WinUI class, taken from the module that `element` lives in.
/// Explorer has two generations of XAML loaded under the same file name.
fn statics(element: &Com, class: &str, iid: &GUID) -> Option<Com> {
    let units: Vec<u16> = class.encode_utf16().collect();
    let mut name = null_mut();
    // SAFETY: Buffer and length belong together. The string is deleted after
    // its last use. The export has this fixed signature in every WinRT DLL.
    unsafe {
        if WindowsCreateString(units.as_ptr(), units.len() as u32, &mut name) < 0 {
            return None;
        }
        let mut module = null_mut();
        let table = element.raw().cast::<*const u16>().read();
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            table,
            &mut module,
        );
        let found = (!module.is_null())
            .then(|| GetProcAddress(module, c"DllGetActivationFactory".as_ptr().cast()))
            .flatten()
            .and_then(|export| {
                let factory: Get = std::mem::transmute(export);
                Com::from(|out| factory(name, out))?.query(iid)
            })
            .or_else(|| Com::from(|out| RoGetActivationFactory(name, iid, out)));
        WindowsDeleteString(name);
        found
    }
}

/// Windows.UI.Color is A, R, G, B in memory and not premultiplied.
fn solid(element: &Com, color: u32) -> Option<Com> {
    let factory = statics(element, "Microsoft.UI.Xaml.Media.SolidColorBrush", &SOLID)?;
    // SAFETY: CreateInstanceWithColor. Four bytes travel like an integer.
    unsafe {
        let create: unsafe extern "system" fn(Raw, u32, *mut Raw) -> HRESULT = factory.slot(6);
        Com::from(|out| create(factory.raw(), color, out))
    }
}

/// The Background property of one element.
struct Background {
    object: Com,
    property: Com,
    unset: Com,
}

impl Background {
    fn of(element: &Com, part: BarPart) -> Option<Self> {
        let (class, iid, slot) = match part {
            BarPart::Commands => ("Microsoft.UI.Xaml.Controls.Control", CONTROL, 23),
            _ => ("Microsoft.UI.Xaml.Controls.Panel", PANEL, 6),
        };
        let owner = statics(element, class, &iid)?;
        let general = statics(element, "Microsoft.UI.Xaml.DependencyProperty", &PROPERTY)?;
        // SAFETY: get_BackgroundProperty and get_UnsetValue.
        let (property, unset) = unsafe {
            let background: Get = owner.slot(slot);
            let missing: Get = general.slot(6);
            (
                Com::from(|out| background(owner.raw(), out))?,
                Com::from(|out| missing(general.raw(), out))?,
            )
        };
        Some(Self {
            object: element.query(&OBJECT)?,
            property,
            unset,
        })
    }

    /// The value set on the element itself, or None if a style provides it.
    fn local(&self) -> Option<Option<Com>> {
        // SAFETY: ReadLocalValue.
        let value = unsafe {
            let read: unsafe extern "system" fn(Raw, Raw, *mut Raw) -> HRESULT =
                self.object.slot(9);
            Com::from(|out| read(self.object.raw(), self.property.raw(), out))?
        };
        Some((!value.try_is(&self.unset)?).then_some(value))
    }

    fn set(&self, value: Option<&Com>) -> bool {
        // SAFETY: SetValue takes any WinRT object, ClearValue only the property.
        unsafe {
            match value {
                Some(value) => {
                    let set: unsafe extern "system" fn(Raw, Raw, Raw) -> HRESULT =
                        self.object.slot(7);
                    set(self.object.raw(), self.property.raw(), value.raw()) >= 0
                }
                None => {
                    let clear: unsafe extern "system" fn(Raw, Raw) -> HRESULT = self.object.slot(8);
                    clear(self.object.raw(), self.property.raw()) >= 0
                }
            }
        }
    }
}

/// Our brush on one element, and what it replaced.
struct Shown {
    brush: Com,
    // Both brushes may still be installed if a tint change couldn't be read back.
    prior: Option<Com>,
    color: u32,
    original: Option<Com>,
    // Background of the panes when `original` was drawn.
    ground: u32,
}

impl Shown {
    // An unavailable identity must not be mistaken for an external edit.
    fn owns(&self, value: Option<&Com>) -> Option<bool> {
        let Some(value) = value else {
            return Some(false);
        };
        if value.try_is(&self.brush)? {
            return Some(true);
        }
        match &self.prior {
            Some(prior) => value.try_is(prior),
            None => Some(false),
        }
    }
}

/// IWeakReference of an element.
struct Weak(Com);

impl Weak {
    /// The element with this handle, during or shortly after its report.
    fn of(id: u64) -> Option<Self> {
        let service = &SERVICE.get()?.0;
        // SAFETY: GetIInspectableFromHandle and GetWeakReference, on the
        // thread that owns the element.
        unsafe {
            let object: unsafe extern "system" fn(Raw, u64, *mut Raw) -> HRESULT = service.slot(6);
            let source = Com::from(|out| object(service.raw(), id, out))?.query(&WEAK_SOURCE)?;
            let weak: Get = source.slot(3);
            Com::from(|out| weak(source.raw(), out)).map(Self)
        }
    }

    fn resolve(&self) -> Result<Option<Com>, HRESULT> {
        // SAFETY: IWeakReference::Resolve writes an owned interface on this
        // thread, or null on success for a dead element. A failed call says
        // nothing about liveness, so keep its rollback state.
        unsafe {
            let resolve: unsafe extern "system" fn(Raw, *const GUID, *mut Raw) -> HRESULT =
                self.0.slot(3);
            let mut out = null_mut();
            let hr = resolve(self.0.raw(), &OBJECT, &mut out);
            if hr < 0 {
                return Err(hr);
            }
            Ok(NonNull::new(out).map(Com))
        }
    }
}

struct Control {
    id: u64,
    part: BarPart,
    element: Weak,
    registration: Registration,
}

struct Part {
    registration: Registration,
    element: Weak,
    part: BarPart,
    shown: Option<Shown>,
}

impl Part {
    fn show(&mut self, element: &Com, color: u32, now: u32) -> Option<()> {
        let target = Background::of(element, self.part)?;
        let local = target.local()?;
        let previous = match self.shown.as_ref() {
            Some(shown) if shown.owns(local.as_ref())? => Some(shown),
            _ => None,
        };
        if previous.is_some_and(|shown| {
            shown.color == color && local.as_ref().is_some_and(|value| value.is(&shown.brush))
        }) {
            return Some(());
        }
        if previous.is_none()
            && let Some(value) = &local
        {
            // Leave anything that isn't a plain brush alone.
            value.query(&BRUSH)?;
        }
        // Keep the existing baseline if creating or installing a new brush fails.
        let brush = solid(element, color)?;
        if !self.registration.active() {
            return None;
        }
        let set = target.set(Some(&brush));
        let observed = target.local();
        let installed = match &observed {
            Some(Some(value)) => value.try_is(&brush),
            Some(None) => Some(false),
            None => None,
        };
        if installed == Some(false) {
            // A previous brush may still be there. Its baseline stays intact.
            return None;
        }
        let (original, ground, prior) = if previous.is_some() {
            let old = self.shown.take()?;
            (
                old.original,
                old.ground,
                local.filter(|_| installed.is_none()),
            )
        } else {
            (local, now, None)
        };
        // Even a failed write may have to be taken back.
        self.shown = Some(Shown {
            brush,
            prior,
            color,
            original,
            ground,
        });
        (set && installed == Some(true)).then_some(())
    }

    /// `now` is the current background of the panes.
    fn restore(&mut self, element: &Com, now: Option<u32>) {
        let Some(shown) = &self.shown else {
            return;
        };
        let Some(target) = Background::of(element, self.part) else {
            return;
        };
        let Some(current) = target.local() else {
            return;
        };
        match shown.owns(current.as_ref()) {
            None => return,
            Some(false) => {
                self.shown = None;
                return;
            }
            Some(true) => {}
        }
        // Reading the brush lost its link to the theme. After a change it is
        // the one for the other theme, and new text can't be read on it.
        let mut replacement = None;
        if shown.original.is_some()
            && let Some(now) = now.filter(|&now| !same_theme(now, shown.ground))
        {
            let gray = now as u8;
            let color = match self.part {
                BarPart::Commands => 0,
                _ => u32::from_le_bytes([255, gray, gray, gray]),
            };
            let Some(brush) = solid(element, color) else {
                return;
            };
            replacement = Some(brush);
        }
        let value = replacement.as_ref().or(shown.original.as_ref());
        target.set(value);
        if let Some(current) = target.local()
            && shown.owns(current.as_ref()) == Some(false)
        {
            self.shown = None;
        }
    }
}

thread_local! {
    // Leaked if the thread ends first. By then its XAML is gone, and giving
    // back a reference would call into it.
    static PARTS: RefCell<ManuallyDrop<Vec<Part>>> =
        const { RefCell::new(ManuallyDrop::new(Vec::new())) };
    // Controls around a grid without a name. A handle is the address of the
    // element, so it only means something while that element is alive.
    static CONTROLS: RefCell<ManuallyDrop<Vec<Control>>> =
        const { RefCell::new(ManuallyDrop::new(Vec::new())) };
    // Grids without a name, with their parent. A tree that enters a window is
    // reported from the inside out: the control comes after its grid.
    static ELEMENTS: RefCell<BarTree> = RefCell::default();
    // Everything reported since the last release.
    static REPORTED: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
    static WAITING: Cell<bool> = const { Cell::new(false) };
    static REMOVED: Cell<bool> = const { Cell::new(false) };
}

// XAML can report new elements while it handles one of our calls. Never call
// it, or release anything, while the list is borrowed.
fn take() -> Vec<Part> {
    PARTS.with_borrow_mut(|parts| std::mem::take(&mut **parts))
}

/// Which backgrounds have the requested color now.
#[derive(Clone, Copy, Default)]
pub(crate) struct Found {
    pub root: bool,
    pub page: bool,
    /// One bit for each `BarPart`.
    pub parts: u8,
}

/// Gives the bar of this thread's windows one color, or its own background
/// back. Home and Gallery follow only while `page` is set. `ground` is the
/// current background of the panes.
pub(crate) fn show(color: Option<u32>, page: bool, ground: Option<u32>) -> Found {
    let mut found = Found::default();
    let mut parts = take();
    let mut seen = Vec::new();
    let mut pending = Vec::new();
    // Gallery has one grid inside the other. Only one may add its color.
    let gallery = page
        && parts.iter().any(|p| {
            p.part == BarPart::Gallery
                && p.registration.active()
                && matches!(p.element.resolve(), Ok(Some(_)))
        });
    parts.retain_mut(|part| {
        let element = match part.element.resolve() {
            Ok(Some(element)) => element,
            Ok(None) => return false,
            Err(_) => return true,
        };
        // A detached tab may keep a strong reference. Undo our change before
        // deduplication so a re-added object can save its actual background.
        if !part.registration.active() || color.is_none() {
            part.restore(&element, ground);
            if color.is_some() && part.shown.is_some() {
                pending.push(element);
            }
            return part.registration.active() || part.shown.is_some();
        }
        // If restoration failed, don't capture our own old brush as the
        // baseline of the same object re-entering the tree.
        if pending.iter().any(|old| old.is(&element)) {
            return true;
        }
        // An element that was moved is reported again. The first entry knows
        // what it looked like before.
        let Some(identity) = element.query(&UNKNOWN) else {
            return true;
        };
        if seen.contains(&identity.raw()) {
            return false;
        }
        seen.push(identity.raw());
        match color.zip(ground) {
            Some((color, ground)) if page || !part.part.page() => {
                let own = match part.part {
                    // These lie on the grid of the bar.
                    BarPart::Commands => 0,
                    BarPart::GalleryFrame if gallery => 0,
                    _ => color,
                };
                if part.show(&element, own, ground).is_some() && part.registration.active() {
                    found.root |= part.part == BarPart::Root;
                    found.page |= part.part.page();
                    found.parts |= 1 << part.part as u8;
                }
            }
            _ => part.restore(&element, ground),
        }
        true
    });
    PARTS.with_borrow_mut(|now| {
        parts.append(now);
        **now = parts;
    });
    release();
    found
}

/// A failed write or unreadable local value leaves the original brush in
/// Shown. Include detached tabs and any callbacks that ran during the scan.
pub(crate) fn restore(ground: Option<u32>) -> bool {
    show(None, false, ground);
    PARTS.with_borrow(|parts| parts.iter().all(|part| part.shown.is_none()))
}

/// The window is closing. Its elements go away with it.
pub(crate) fn forget() {
    drop(take());
    drop(CONTROLS.with_borrow_mut(|list| std::mem::take(&mut **list)));
    release();
}

/// Whether the service can let go of what it has reported.
pub(crate) fn holds() -> bool {
    SERVICE.get().is_some_and(|service| service.1.is_none())
}

// The service also reports removals while glass is off, when there may never
// be another show() on this thread. Drop stale weak references here. Keep a
// pending restore even if WinUI has already removed the element from the tree.
fn discard_removed() {
    if !REMOVED.replace(false) {
        return;
    }
    // Release may itself report new elements. As in show(), leave the lists
    // available to callbacks and merge their changes after releasing.
    let mut parts = take();
    parts.retain(|part| part.registration.active() || part.shown.is_some());
    // Empty buffers must not be left in ManuallyDrop at thread shutdown.
    if !parts.is_empty() {
        PARTS.with_borrow_mut(|now| {
            parts.append(now);
            **now = parts;
        });
    }
    let mut controls = CONTROLS.with_borrow_mut(|now| std::mem::take(&mut **now));
    controls.retain(|control| control.registration.active());
    if !controls.is_empty() {
        CONTROLS.with_borrow_mut(|now| {
            controls.append(now);
            **now = controls;
        });
    }
}

/// Hands reported elements back. Never call this inside of a report, XAML is
/// still walking the tree then.
fn release() {
    discard_removed();
    ELEMENTS.with_borrow_mut(BarTree::finish_batch);
    let list = REPORTED.with_borrow_mut(std::mem::take);
    let Some(hooks) = SERVICE.get().and_then(|service| service.1.as_ref()) else {
        return;
    };
    for id in list {
        // SAFETY: UnregisterInstance on the thread that owns the element. A
        // handle the service doesn't know anymore does nothing.
        unsafe {
            let unregister: unsafe extern "system" fn(Raw, u64) -> HRESULT = hooks.slot(3);
            unregister(hooks.raw(), id);
        }
    }
}

unsafe extern "system" fn quiet(_: HWND, _: u32, timer: usize, _: u32) {
    // SAFETY: Ends the timer that is calling.
    unsafe { KillTimer(null_mut(), timer) };
    guard(|| {
        WAITING.set(false);
        release();
    });
}

/// Remembers a report and releases it once this thread has nothing else to do.
/// Works without any of our frames: the service stays connected after the
/// option is turned off.
fn reported(parent: u64, id: u64) {
    let Some(service) = SERVICE.get() else { return };
    if service.1.is_some() {
        REPORTED.with_borrow_mut(|list| list.extend([id, parent].iter().filter(|&&id| id != 0)));
    }
    // SAFETY: A timer of this thread, its procedure is in a pinned module.
    if !WAITING.get() && unsafe { SetTimer(null_mut(), 0, 50, Some(quiet)) } != 0 {
        WAITING.set(true);
    }
}

#[repr(C)]
struct ParentChild {
    parent: u64,
    _child: u64,
    _index: u32,
}

#[repr(C)]
struct Element {
    id: u64,
    file: MaybeUninit<BSTR>,
    _position: MaybeUninit<[u32; 3]>,
    hash: MaybeUninit<BSTR>,
    kind: MaybeUninit<BSTR>,
    name: MaybeUninit<BSTR>,
    _children: MaybeUninit<u32>,
}

struct Text(BSTR);

impl Text {
    fn units(&self) -> &[u16] {
        if self.0.is_null() {
            return &[];
        }
        // SAFETY: A BSTR knows its length and stays allocated with self.
        unsafe { std::slice::from_raw_parts(self.0, SysStringLen(self.0) as usize) }
    }
}

impl Drop for Text {
    fn drop(&mut self) {
        // SAFETY: The service hands these strings over to its callback.
        unsafe { SysFreeString(self.0) };
    }
}

/// The control with this handle, if it is still the same element.
fn control(id: u64) -> Option<BarPart> {
    // Taken out for the calls below, see `take`.
    let mut list = CONTROLS.with_borrow_mut(|list| std::mem::take(&mut **list));
    list.retain(|entry| {
        matches!(entry.element.resolve(), Ok(Some(_))) && entry.registration.active()
    });
    let found = list
        .iter()
        .find(|entry| entry.id == id)
        .map(|entry| entry.part);
    CONTROLS.with_borrow_mut(|now| {
        list.append(now);
        **now = list;
    });
    found
}

fn added(parent: u64, id: u64, kind: &[u16], name: &[u16]) -> Option<()> {
    if let Some(part) = bar_control(kind) {
        if control(id).is_none() {
            let registration = ELEMENTS.with_borrow_mut(|tree| tree.register(id));
            let element = Weak::of(id)?;
            let control = Control {
                id,
                part,
                element,
                registration,
            };
            CONTROLS.with_borrow_mut(|list| list.push(control));
        }
        let grid = ELEMENTS.with_borrow(|tree| tree.child(id));
        return keep(grid?, part);
    }
    if let Some(part) = bar_part(kind, name, None) {
        return keep(id, part);
    }
    // Only a grid can be meant by its parent.
    bar_part(kind, name, Some(BarPart::Root))?;
    match control(parent) {
        Some(part) => keep(id, part),
        None => {
            ELEMENTS.with_borrow_mut(|tree| tree.wait_for_parent(id, parent));
            None
        }
    }
}

fn keep(id: u64, part: BarPart) -> Option<()> {
    let part = Part {
        registration: ELEMENTS.with_borrow_mut(|tree| tree.register(id)),
        element: Weak::of(id)?,
        part,
        shown: None,
    };
    // The deferred release also prunes closed tabs when glass is off.
    PARTS.with_borrow_mut(|parts| parts.push(part));
    // The service is walking the tree right now. Change it afterwards.
    frame::bar_found();
    Some(())
}

// Adapted 2026-12-31 from m417z's VisualTreeWatcher::OnVisualTreeChange
// and CleanupCustomizations (GPLv3). See THIRD_PARTY_NOTICES.md.
unsafe extern "system" fn change(
    _: Raw,
    relation: ParentChild,
    element: Element,
    mutation: u32,
) -> HRESULT {
    if mutation == 0 {
        // SAFETY: All fields are set when an element is added. We own the texts.
        let [_file, _hash, kind, name] = unsafe {
            [element.file, element.hash, element.kind, element.name].map(|t| Text(t.assume_init()))
        };
        guard(|| {
            reported(relation.parent, element.id);
            added(relation.parent, element.id, kind.units(), name.units())
        });
    } else if mutation == 1 {
        // Only Handle is initialized on Remove. Defer all COM work until the
        // owner thread has finished the Leave walk, including unregistering.
        guard(|| {
            reported(0, element.id);
            if ELEMENTS.with_borrow_mut(|tree| tree.remove(element.id)) {
                REMOVED.set(true);
                frame::bar_found();
            }
        });
    }
    S_OK
}

unsafe extern "system" fn state(_: Raw, _: u64, _: u32, _: *const u16) -> HRESULT {
    S_OK
}

#[cfg(test)]
mod tests {
    use super::*;

    fn remove(id: u64) {
        let relation = ParentChild {
            parent: 0,
            _child: 0,
            _index: 0,
        };
        let element = Element {
            id,
            file: MaybeUninit::uninit(),
            _position: MaybeUninit::uninit(),
            hash: MaybeUninit::uninit(),
            kind: MaybeUninit::uninit(),
            name: MaybeUninit::uninit(),
            _children: MaybeUninit::uninit(),
        };
        // SAFETY: Remove supplies only the handle. The callback never
        // dereferences the watcher pointer or reads the unused fields.
        assert_eq!(unsafe { change(null_mut(), relation, element, 1) }, S_OK);
    }

    #[test]
    fn named_grid_cannot_take_the_place_of_an_unnamed_child() {
        let grid: Vec<_> = "Microsoft.UI.Xaml.Controls.Grid".encode_utf16().collect();
        let name: Vec<_> = "UnrelatedLayout".encode_utf16().collect();
        added(10, 11, &grid, &name);
        added(10, 12, &grid, &[]);
        ELEMENTS.with_borrow(|tree| assert_eq!(tree.child(10), Some(12)));
        release();
    }

    #[test]
    fn removed_grid_cannot_shadow_its_replacement_before_parent_arrives() {
        let grid: Vec<_> = "Microsoft.UI.Xaml.Controls.Grid".encode_utf16().collect();
        added(10, 11, &grid, &[]);
        added(20, 21, &grid, &[]);
        remove(11);
        added(10, 12, &grid, &[]);
        ELEMENTS.with_borrow(|tree| assert_eq!(tree.child(10), Some(12)));
        remove(10);
        ELEMENTS.with_borrow(|tree| {
            assert_eq!(tree.child(10), None);
            assert_eq!(tree.child(20), Some(21));
        });
        release();
    }

    #[test]
    fn remove_during_a_scan_invalidates_only_the_old_registration() {
        let first = ELEMENTS.with_borrow_mut(|tree| tree.register(11));
        let other = ELEMENTS.with_borrow_mut(|tree| tree.register(12));
        release();
        remove(11);
        remove(11);
        let replacement = ELEMENTS.with_borrow_mut(|tree| tree.register(11));
        release();
        assert!(!first.active());
        assert!(other.active() && replacement.active());
    }

    #[test]
    fn idle_reports_discard_removed_elements_without_another_paint() {
        // Use only IUnknown::Release on this immortal COM stub. There is no
        // live Explorer frame to drive show() after a tab disappears.
        let stub = || Com(NonNull::from(&WATCHER).cast());
        let register = |id| ELEMENTS.with_borrow_mut(|tree| tree.register(id));
        for id in 1..=50 {
            PARTS.with_borrow_mut(|parts| {
                parts.push(Part {
                    registration: register(id),
                    element: Weak(stub()),
                    part: BarPart::Root,
                    shown: None,
                })
            });
            CONTROLS.with_borrow_mut(|controls| {
                controls.push(Control {
                    id,
                    part: BarPart::Root,
                    element: Weak(stub()),
                    registration: register(id),
                })
            });
            remove(id);
        }
        release();
        assert_eq!(PARTS.with_borrow(|parts| parts.capacity()), 0);
        assert_eq!(CONTROLS.with_borrow(|controls| controls.capacity()), 0);
    }

    #[test]
    fn idle_cleanup_preserves_rollback_and_reused_handles() {
        // As above, these stand-ins are only dropped, never resolved.
        let stub = || Com(NonNull::from(&WATCHER).cast());
        let part = |shown| Part {
            registration: ELEMENTS.with_borrow_mut(|tree| tree.register(11)),
            element: Weak(stub()),
            part: BarPart::Root,
            shown,
        };
        let old = part(Some(Shown {
            brush: stub(),
            prior: None,
            color: 0,
            original: None,
            ground: 0,
        }));
        PARTS.with_borrow_mut(|list| list.push(old));
        remove(11);
        PARTS.with_borrow_mut(|list| list.push(part(None)));
        release();
        let parts = take();
        assert_eq!(parts.len(), 2);
        assert!(parts[0].shown.is_some() && !parts[0].registration.active());
        assert!(parts[1].registration.active());
    }
}

// Objects of a pinned module that exist once. There is nothing to count.
#[repr(C)]
struct Table<M> {
    query: unsafe extern "system" fn(Raw, *const GUID, *mut Raw) -> HRESULT,
    keep: [unsafe extern "system" fn(Raw) -> u32; 2],
    methods: M,
}
#[repr(C)]
struct Fixed<M: 'static>(&'static Table<M>);

unsafe extern "system" fn count(_: Raw) -> u32 {
    1
}

macro_rules! query {
    ($name:ident, $($iid:expr),+) => {
        unsafe extern "system" fn $name(this: Raw, iid: *const GUID, out: *mut Raw) -> HRESULT {
            if iid.is_null() || out.is_null() {
                return E_POINTER;
            }
            // SAFETY: Both pointers are part of the QueryInterface contract.
            unsafe {
                let known = [UNKNOWN, $($iid),+].iter().any(|own| same(own, &*iid));
                *out = if known { this } else { null_mut() };
                if known { S_OK } else { E_NOINTERFACE }
            }
        }
    };
}
query!(factory_query, FACTORY);
query!(tap_query, SITE);
query!(watcher_query, CALLBACK, CALLBACK2);

type Create = unsafe extern "system" fn(Raw, Raw, *const GUID, *mut Raw) -> HRESULT;
type Lock = unsafe extern "system" fn(Raw, i32) -> HRESULT;
type SetSite = unsafe extern "system" fn(Raw, Raw) -> HRESULT;
type GetSite = unsafe extern "system" fn(Raw, *const GUID, *mut Raw) -> HRESULT;
type Change = unsafe extern "system" fn(Raw, ParentChild, Element, u32) -> HRESULT;
type State = unsafe extern "system" fn(Raw, u64, u32, *const u16) -> HRESULT;

static CLASS: Fixed<(Create, Lock)> = Fixed(&Table {
    query: factory_query,
    keep: [count; 2],
    methods: (create, lock),
});
static CONNECTION: Fixed<(SetSite, GetSite)> = Fixed(&Table {
    query: tap_query,
    keep: [count; 2],
    methods: (set_site, get_site),
});
static WATCHER: Fixed<(Change, State)> = Fixed(&Table {
    query: watcher_query,
    keep: [count; 2],
    methods: (change, state),
});

unsafe extern "system" fn create(_: Raw, outer: Raw, iid: *const GUID, out: *mut Raw) -> HRESULT {
    if !outer.is_null() {
        return CLASS_E_NOAGGREGATION;
    }
    // SAFETY: Parameters of IClassFactory::CreateInstance, passed on.
    unsafe { tap_query((&raw const CONNECTION).cast_mut().cast(), iid, out) }
}

unsafe extern "system" fn lock(_: Raw, _: i32) -> HRESULT {
    S_OK
}

unsafe extern "system" fn get_site(_: Raw, _: *const GUID, out: *mut Raw) -> HRESULT {
    if !out.is_null() {
        // SAFETY: The caller's result slot.
        unsafe { *out = null_mut() };
    }
    E_NOINTERFACE
}

/// The service, and its interface for letting go of an element.
struct Service(Com, Option<Com>);
// SAFETY: The service object locks itself. It is called from its own callbacks
// and once from a worker thread, which its Advise method requires.
unsafe impl Send for Service {}
unsafe impl Sync for Service {}

static SERVICE: OnceLock<Service> = OnceLock::new();

unsafe extern "system" fn set_site(_: Raw, site: Raw) -> HRESULT {
    if site.is_null() {
        return S_OK;
    }
    guard(|| {
        // SAFETY: The site is alive during this call.
        let (service, tree) = unsafe { (Com::ask(site, &DIAGNOSTICS)?, Com::ask(site, &TREE)?) };
        let hooks = RELEASE.iter().find_map(|iid| service.query(iid));
        SERVICE.set(Service(service, hooks)).ok()?;
        let tree = Service(tree, None);
        // Advise waits for every XAML thread, this one included.
        std::thread::Builder::new()
            .name("explorer-glass-bar".into())
            .spawn(move || {
                let tree = tree;
                // SAFETY: AdviseVisualTreeChange with an object that is never
                // freed. We don't unsubscribe, the service would clear the
                // pointer while other threads may be using it.
                unsafe {
                    let advise: unsafe extern "system" fn(Raw, Raw) -> HRESULT = tree.0.slot(3);
                    advise(tree.0.raw(), (&raw const WATCHER).cast_mut().cast());
                }
            })
            .ok()
    });
    S_OK
}

/// # Safety
/// COM passes valid class and interface IDs and a writable result.
#[unsafe(no_mangle)]
#[allow(non_snake_case)]
pub unsafe extern "system" fn DllGetClassObject(
    class: *const GUID,
    iid: *const GUID,
    out: *mut Raw,
) -> HRESULT {
    // SAFETY: Checked for null, otherwise guaranteed by the caller.
    unsafe {
        if class.is_null() || !same(&*class, &TAP) {
            return CLASS_E_CLASSNOTAVAILABLE;
        }
        factory_query((&raw const CLASS).cast_mut().cast(), iid, out)
    }
}

#[unsafe(no_mangle)]
#[allow(non_snake_case)]
pub extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}

/// Asks the WinUI runtime of this process to load the class above.
fn inject() -> Option<()> {
    type Initialize = unsafe extern "system" fn(
        *const u16,
        u32,
        *const u16,
        *const u16,
        GUID,
        *const u16,
    ) -> HRESULT;
    let mut path = [0u16; 1024];
    // SAFETY: Only the runtime that Explorer has loaded itself is used, with
    // the documented signature of its export. All texts are terminated.
    unsafe {
        let runtime = GetModuleHandleW(w!("Microsoft.Internal.FrameworkUdk.dll"));
        if runtime.is_null() {
            return None;
        }
        let export = GetProcAddress(runtime, c"InitializeXamlDiagnosticsEx".as_ptr().cast())?;
        let initialize: Initialize = std::mem::transmute(export);
        let mut module = null_mut();
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            inject as *const u16,
            &mut module,
        );
        let len = GetModuleFileNameW(module, path.as_mut_ptr(), path.len() as u32) as usize;
        if len == 0 || len >= path.len() {
            return None;
        }
        // Each XAML thread since Explorer started got the next number.
        for number in 1..=10_000 {
            let endpoint = wide(&format!("WinUIVisualDiagConnection{number}"));
            let hr = initialize(
                endpoint.as_ptr(),
                GetCurrentProcessId(),
                w!(""),
                path.as_ptr(),
                TAP,
                null(),
            );
            if hr != NOT_FOUND {
                return (hr >= 0).then_some(());
            }
        }
    }
    None
}

/// Connects once. A failed attempt can be repeated with the next window.
pub(crate) fn connect() {
    static BUSY: AtomicBool = AtomicBool::new(false);
    if SERVICE.get().is_some() || BUSY.swap(true, AcqRel) {
        return;
    }
    let attempt = || {
        if guard(inject).flatten().is_none() {
            BUSY.store(false, Release);
        }
    };
    let _ = std::thread::Builder::new()
        .name("explorer-glass-connect".into())
        .spawn(attempt);
}
