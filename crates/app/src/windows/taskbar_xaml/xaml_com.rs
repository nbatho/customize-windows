use std::ffi::c_void;
#[path = "brush.rs"]
pub(crate) mod brush;
use std::ptr::{NonNull, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};

use windows_sys::Win32::Foundation::{E_NOINTERFACE, E_POINTER, S_OK};
use windows_sys::core::{GUID, HRESULT};

pub fn succeeded(hr: HRESULT) -> bool {
    hr >= 0
}

pub struct Ptr(NonNull<c_void>);

pub struct DiagnosticPtr(pub Ptr);

// SAFETY: Only for the process-local diagnostic service, whose Advise entry
// point supports the worker thread and routes callbacks to the XAML apartments.
unsafe impl Send for DiagnosticPtr {}

impl DiagnosticPtr {
    pub fn into_inner(self) -> Ptr {
        self.0
    }
}

impl Ptr {
    pub fn raw(&self) -> *mut c_void {
        self.0.as_ptr()
    }

    /// Read a function pointer with the exact signature of this interface slot.
    pub unsafe fn slot<F: Copy>(&self, index: usize) -> F {
        // SAFETY: The caller identifies a present slot and its ABI type. Each
        // COM object starts with a pointer to that interface's vtable.
        unsafe {
            std::mem::transmute_copy(&self.raw().cast::<*const usize>().read().add(index).read())
        }
    }

    pub fn query(&self, iid: &GUID) -> Option<Self> {
        // SAFETY: self owns a live COM interface.
        unsafe { IUnknown::query(self.raw(), iid) }
    }

    fn same_object(&self, other: &Self) -> bool {
        self.query(&IUnknown::IID)
            .zip(other.query(&IUnknown::IID))
            .is_some_and(|(left, right)| left.raw() == right.raw())
    }
}

impl Drop for Ptr {
    fn drop(&mut self) {
        // SAFETY: The pointer owns one reference and Release is IUnknown slot 2.
        unsafe {
            let release: unsafe extern "system" fn(*mut c_void) -> u32 = self.slot(2);
            release(self.raw());
        }
    }
}

pub fn com_out(call: impl FnOnce(*mut *mut c_void) -> HRESULT) -> Option<Ptr> {
    let mut value = null_mut();
    if succeeded(call(&mut value)) {
        NonNull::new(value).map(Ptr)
    } else {
        None
    }
}

pub struct IUnknown;

impl IUnknown {
    const IID: GUID = GUID::from_u128(0x00000000_0000_0000_c000_000000000046);

    pub unsafe fn query(object: *mut c_void, iid: &GUID) -> Option<Ptr> {
        // SAFETY: Caller borrows a valid COM object; QueryInterface is first.
        unsafe {
            let slot = object.cast::<*const *const c_void>().read().read();
            let query: unsafe extern "system" fn(_, _, _) -> HRESULT = std::mem::transmute(slot);
            com_out(|out| query(object, iid, out))
        }
    }
}

pub trait ComInterface: Sized {
    const IID: GUID;
    const OTHER_IID: Option<GUID> = None;
    type Methods: 'static;
    const METHODS: Self::Methods;
}

#[repr(C)]
pub struct VTable<M> {
    query: unsafe extern "system" fn(*mut c_void, *const GUID, *mut *mut c_void) -> HRESULT,
    add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
    release: unsafe extern "system" fn(*mut c_void) -> u32,
    methods: M,
}

#[repr(C)]
pub struct ComBox<T: ComInterface> {
    vtable: *const VTable<T::Methods>,
    methods: VTable<T::Methods>,
    refs: AtomicU32,
    pub data: T,
}

impl<T: ComInterface> ComBox<T> {
    const VTABLE: VTable<T::Methods> = VTable {
        query: Self::query,
        add_ref: Self::add_ref,
        release: Self::release,
        methods: T::METHODS,
    };

    pub fn allocate(data: T) -> Ptr {
        let object = Box::leak(Box::new(Self {
            vtable: std::ptr::null(),
            methods: Self::VTABLE,
            refs: AtomicU32::new(1),
            data,
        }));
        object.vtable = &object.methods;
        Ptr(NonNull::from(object).cast())
    }

    pub unsafe fn expose(data: T, iid: *const GUID, out: *mut *mut c_void) -> HRESULT {
        let object = Self::allocate(data);
        // SAFETY: The factory forwards the ABI pointers and the object owns a ref.
        unsafe { Self::query(object.raw(), iid, out) }
    }

    unsafe extern "system" fn query(
        object: *mut c_void,
        iid: *const GUID,
        out: *mut *mut c_void,
    ) -> HRESULT {
        if iid.is_null() || out.is_null() {
            return E_POINTER;
        }
        // SAFETY: COM supplies the IID and its writable interface result.
        let requested = unsafe {
            *out = null_mut();
            iid.read()
        };
        if guid_eq(&requested, &T::IID)
            || guid_eq(&requested, &IUnknown::IID)
            || T::OTHER_IID.is_some_and(|value| guid_eq(&requested, &value))
        {
            // SAFETY: All exposed interfaces share the same IUnknown prefix.
            unsafe {
                Self::add_ref(object);
                *out = object;
            }
            S_OK
        } else {
            E_NOINTERFACE
        }
    }

    unsafe extern "system" fn add_ref(object: *mut c_void) -> u32 {
        // SAFETY: The caller holds a reference to this ComBox.
        unsafe { &*object.cast::<Self>() }
            .refs
            .fetch_add(1, Ordering::Relaxed)
            + 1
    }

    unsafe extern "system" fn release(object: *mut c_void) -> u32 {
        // SAFETY: The caller consumes an existing reference. Only the final
        // releaser takes ownership of the Box and no other reference can use it.
        let remaining = unsafe { &*object.cast::<Self>() }
            .refs
            .fetch_sub(1, Ordering::AcqRel)
            - 1;
        if remaining == 0 {
            unsafe { drop(Box::from_raw(object.cast::<Self>())) };
        }
        remaining
    }
}

#[link(name = "combase", kind = "raw-dylib")]
unsafe extern "system" {
    fn WindowsCreateString(source: *const u16, length: u32, text: *mut *mut c_void) -> HRESULT;
    fn WindowsDeleteString(text: *mut c_void) -> HRESULT;
    fn RoGetActivationFactory(
        text: *mut c_void,
        iid: *const GUID,
        out: *mut *mut c_void,
    ) -> HRESULT;
}

const UI_ELEMENT: GUID = GUID::from_u128(0x676d0be9_b65c_41c6_ba40_58cf87f201c1);
const UI_ELEMENT_STATICS: GUID = GUID::from_u128(0x58d3573b_f52c_45be_988b_a5869564873c);
const DEPENDENCY_OBJECT: GUID = GUID::from_u128(0x5c526665_f60e_4912_af59_5fe0680f089d);
const PROPERTY_STATICS: GUID = GUID::from_u128(0x49e5f28f_8259_4d5c_aae0_83d56dbb68d9);
const PROPERTY_VALUE: GUID = GUID::from_u128(0x4bd682dd_7554_40e9_9a9b_82654ede7e62);

fn activation_factory(class: &str, iid: &GUID) -> Option<Ptr> {
    let input: Vec<u16> = class.encode_utf16().collect();
    let mut text = null_mut();
    // SAFETY: The buffer and its explicit length are valid. XAML has already
    // initialized WinRT on this callback thread. Delete the HSTRING after use.
    unsafe {
        if !succeeded(WindowsCreateString(
            input.as_ptr(),
            input.len() as u32,
            &mut text,
        )) {
            return None;
        }
        let factory = com_out(|out| RoGetActivationFactory(text, iid, out));
        WindowsDeleteString(text);
        factory
    }
}

fn property_type(value: &Ptr) -> Option<u32> {
    let value = value.query(&PROPERTY_VALUE)?;
    let mut kind = 0;
    // SAFETY: IPropertyValue slot 6 is get_Type and writes a PropertyType enum.
    unsafe {
        let get: unsafe extern "system" fn(*mut c_void, *mut u32) -> HRESULT = value.slot(6);
        succeeded(get(value.raw(), &mut kind)).then_some(kind)
    }
}

// GUIDs and slots from Windows.UI.Xaml.winmd. Each setter immediately follows
// its getter. Only Thickness has a non-scalar ABI in this list.
const FRAMEWORK: GUID = GUID::from_u128(0xa391d09b_4a99_4b7c_9d8d_6fa5d01f6fbf);
const FRAMEWORK_STATICS: GUID = GUID::from_u128(0x48383032_fbeb_4f8a_aed2_ee21fb27a57b);
const RECTANGLE: GUID = GUID::from_u128(0x855bc230_8a11_4e18_a136_4bc21c7827b0);
const RECTANGLE_STATICS: GUID = GUID::from_u128(0x9f25aa53_bb3a_4c3c_89db_6fbc0d1fa0cc);

#[repr(C)]
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Thickness {
    pub left: f64,
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Change {
    Opacity(u8),
    Width(u8),
    Height(u8),
    RadiusX(u8),
    RadiusY(u8),
    Margin(Thickness),
}

impl Change {
    fn slots(self) -> (usize, usize) {
        match self {
            Self::Opacity(_) => (30, 9),
            Self::Width(_) => (10, 15),
            Self::Height(_) => (11, 17),
            Self::RadiusX(_) => (6, 6),
            Self::RadiusY(_) => (7, 8),
            Self::Margin(_) => (18, 31),
        }
    }

    fn scalar(self) -> Option<f64> {
        match self {
            Self::Opacity(value) => Some(f64::from(value) / 100.0),
            Self::Width(value)
            | Self::Height(value)
            | Self::RadiusX(value)
            | Self::RadiusY(value) => Some(f64::from(value)),
            Self::Margin(_) => None,
        }
    }
}

// Keep the decision to write or roll back independent of COM. The handle
// and its captured local box stay on the owning XAML apartment.
pub(super) trait LocalProperty {
    type Value;

    fn local(&self) -> Option<Self::Value>;
    fn is_original(&self, local: &Self::Value, target: Change) -> bool;
    fn owns_local(&self, local: &Self::Value, target: Change) -> Option<bool>;
    fn effective_matches(&self, target: Change) -> Option<bool>;
    fn put(&self, next: Change) -> bool;
    fn reset(&self) -> bool;
}

pub(super) struct Property<A = Xaml> {
    access: A,
    target: Change,
    attempted: bool,
    prior_opacity: Option<u8>,
}

impl<A: LocalProperty> Property<A> {
    fn new(access: A, target: Change) -> Self {
        Self {
            access,
            target,
            attempted: false,
            prior_opacity: None,
        }
    }

    pub(super) fn apply_all(properties: &mut [Self], opacity: Option<u8>) -> bool {
        properties
            .iter_mut()
            .all(|property| property.apply(opacity))
    }

    pub(super) fn restore_all(properties: &mut Vec<Self>) -> bool {
        // A failed reset must not block rollback of any other property.
        properties.retain_mut(|property| !property.restore());
        properties.is_empty()
    }

    fn matches(&self) -> bool {
        self.access
            .local()
            .and_then(|local| self.access.owns_local(&local, self.target))
            == Some(true)
            && self.access.effective_matches(self.target) == Some(true)
    }

    fn apply(&mut self, opacity: Option<u8>) -> bool {
        let next = match self.target {
            Change::Opacity(_) => match opacity {
                Some(percent) => Change::Opacity(percent),
                None => return false,
            },
            other => other,
        };
        if self.attempted {
            if !self.matches() {
                return false;
            }
            if self.target == next {
                return true;
            }
        } else if !self
            .access
            .local()
            .is_some_and(|local| self.access.is_original(&local, self.target))
        {
            // A preceding setter (e.g. Width) may have changed this local
            // value (Height) since capture. Do not overwrite the new value.
            return false;
        }

        // Even a failing setter may have changed the local value. Only
        // opacity can change again during a session. Keep both candidates
        // on failure until rollback can read which one is actually present.
        let success = self.access.put(next);
        self.prior_opacity = match self.target {
            Change::Opacity(old) if self.attempted && !success => Some(old),
            _ => None,
        };
        self.target = next;
        self.attempted = true;
        success && self.matches()
    }

    fn restore(&self) -> bool {
        if !self.attempted {
            return true;
        }
        let Some(current) = self.access.local() else {
            return false;
        };
        // A style or animation can mask the effective value. Only the
        // local override determines whether this session still owns it.
        let mut owned = self.access.owns_local(&current, self.target);
        if owned == Some(false)
            && let Some(old) = self.prior_opacity
        {
            owned = self.access.owns_local(&current, Change::Opacity(old));
        }
        match owned {
            Some(false) => true,
            None => false,
            Some(true) => {
                self.access.reset()
                    && self
                        .access
                        .local()
                        .is_some_and(|value| self.access.is_original(&value, self.target))
            }
        }
    }
}

pub(super) struct Xaml {
    element: Ptr,
    object: Ptr,
    property: Ptr,
    original: Option<Ptr>,
    unset: Ptr,
}

impl Property {
    pub fn capture(source: &Ptr, target: Change) -> Option<Self> {
        let (class, iid, statics) = match target {
            Change::Opacity(_) => ("Windows.UI.Xaml.UIElement", UI_ELEMENT, UI_ELEMENT_STATICS),
            Change::RadiusX(_) | Change::RadiusY(_) => (
                "Windows.UI.Xaml.Shapes.Rectangle",
                RECTANGLE,
                RECTANGLE_STATICS,
            ),
            _ => (
                "Windows.UI.Xaml.FrameworkElement",
                FRAMEWORK,
                FRAMEWORK_STATICS,
            ),
        };
        let element = source.query(&iid)?;
        let object = source.query(&DEPENDENCY_OBJECT)?;
        let factory = activation_factory(class, &statics)?;
        let dependency =
            activation_factory("Windows.UI.Xaml.DependencyProperty", &PROPERTY_STATICS)?;
        // SAFETY: The interface and static property slot are selected together.
        // Both getters write owned WinRT interface pointers into com_out.
        let (property, unset) = unsafe {
            let get: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT =
                factory.slot(target.slots().0);
            let missing: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT =
                dependency.slot(6);
            (
                com_out(|out| get(factory.raw(), out))?,
                com_out(|out| missing(dependency.raw(), out))?,
            )
        };
        let mut entry = Xaml {
            element,
            object,
            property,
            original: None,
            unset,
        };
        let local = entry.local()?;
        if !local.same_object(&entry.unset) {
            // Refuse expressions and bindings rather than replacing their source.
            if matches!(target, Change::Margin(_)) {
                property_thickness(&local)?;
            } else if property_type(&local) != Some(9) {
                return None;
            }
            entry.original = Some(local);
        }
        Some(Self::new(entry, target))
    }
}

impl LocalProperty for Xaml {
    type Value = Ptr;

    fn local(&self) -> Option<Ptr> {
        // SAFETY: IDependencyObject.ReadLocalValue writes a boxed local value
        // or the singleton UnsetValue. The owning XAML thread holds all refs.
        unsafe {
            let read: unsafe extern "system" fn(
                *mut c_void,
                *mut c_void,
                *mut *mut c_void,
            ) -> HRESULT = self.object.slot(9);
            com_out(|out| read(self.object.raw(), self.property.raw(), out))
        }
    }

    fn is_original(&self, local: &Ptr, target: Change) -> bool {
        match &self.original {
            None => local.same_object(&self.unset),
            Some(original) if target.scalar().is_some() => property_double(local)
                .zip(property_double(original))
                .is_some_and(|(a, b)| a == b || (a.is_nan() && b.is_nan())),
            Some(original) => property_thickness(local)
                .zip(property_thickness(original))
                .is_some_and(|(a, b)| a == b),
        }
    }

    fn owns_local(&self, local: &Ptr, target: Change) -> Option<bool> {
        if local.same_object(&self.unset) {
            return Some(false);
        }
        if let Change::Margin(expected) = target {
            return Some(property_thickness(local)? == expected);
        }
        Some((property_double(local)? - target.scalar()?).abs() < 1e-6)
    }

    fn effective_matches(&self, target: Change) -> Option<bool> {
        // SAFETY: IFrameworkElement.Margin uses a four-double Thickness.
        // All other selected getters receive a pointer to one double.
        unsafe {
            let slot = target.slots().1;
            if let Change::Margin(expected) = target {
                let mut value = Thickness::default();
                let get: unsafe extern "system" fn(*mut c_void, *mut Thickness) -> HRESULT =
                    self.element.slot(slot);
                return succeeded(get(self.element.raw(), &mut value)).then_some(value == expected);
            }
            let expected = target.scalar()?;
            let mut value = 0.0;
            let get: unsafe extern "system" fn(*mut c_void, *mut f64) -> HRESULT =
                self.element.slot(slot);
            if !succeeded(get(self.element.raw(), &mut value)) {
                return None;
            }
            // Opacity can round through a single-precision XAML backing value.
            Some((value - expected).abs() < 1e-6)
        }
    }

    fn put(&self, next: Change) -> bool {
        // SAFETY: Each interface was queried at capture and its property type
        // stays fixed. Setters take Thickness by value or one double on x64.
        let hr = unsafe {
            let slot = next.slots().1 + 1;
            if let Change::Margin(value) = next {
                let put: unsafe extern "system" fn(*mut c_void, Thickness) -> HRESULT =
                    self.element.slot(slot);
                put(self.element.raw(), value)
            } else {
                let put: unsafe extern "system" fn(*mut c_void, f64) -> HRESULT =
                    self.element.slot(slot);
                put(self.element.raw(), next.scalar().unwrap_or_default())
            }
        };
        succeeded(hr)
    }

    fn reset(&self) -> bool {
        // SAFETY: On the owning apartment, restore the exact local box or
        // clear the local override. References remain alive through the call.
        let hr = unsafe {
            if let Some(original) = &self.original {
                let set: unsafe extern "system" fn(
                    *mut c_void,
                    *mut c_void,
                    *mut c_void,
                ) -> HRESULT = self.object.slot(7);
                set(self.object.raw(), self.property.raw(), original.raw())
            } else {
                let clear: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT =
                    self.object.slot(8);
                clear(self.object.raw(), self.property.raw())
            }
        };
        succeeded(hr)
    }
}

fn property_thickness(value: &Ptr) -> Option<Thickness> {
    // WinRT parameterized IID for IReference<Windows.UI.Xaml.Thickness>.
    const BOXED: GUID = GUID::from_u128(0xa19f7ba8_d8cd_5df2_ab44_fefd26644484);
    let boxed = value.query(&BOXED)?;
    let mut result = Thickness::default();
    // SAFETY: QueryInterface established the exact closed generic interface.
    // Slot 6 writes its value into one caller-owned ABI Thickness.
    unsafe {
        let get: unsafe extern "system" fn(*mut c_void, *mut Thickness) -> HRESULT = boxed.slot(6);
        succeeded(get(boxed.raw(), &mut result)).then_some(result)
    }
}

fn property_double(value: &Ptr) -> Option<f64> {
    let value = value.query(&PROPERTY_VALUE)?;
    let mut number = 0.0;
    // SAFETY: IPropertyValue slot 16 is GetDouble and writes a double value.
    unsafe {
        let get: unsafe extern "system" fn(*mut c_void, *mut f64) -> HRESULT = value.slot(16);
        succeeded(get(value.raw(), &mut number)).then_some(number)
    }
}

pub fn guid_eq(left: &GUID, right: &GUID) -> bool {
    left.data1 == right.data1
        && left.data2 == right.data2
        && left.data3 == right.data3
        && left.data4 == right.data4
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[derive(Clone, Copy, Default, PartialEq)]
    enum Fault {
        #[default]
        None,
        Unreadable,
        BeforeWrite,
        AfterWrite,
        Masked,
        Reset,
        IgnoreReset,
    }

    #[derive(Default)]
    struct Slot {
        value: Cell<Option<Change>>,
        fault: Cell<Fault>,
        writes: Cell<usize>,
        resets: Cell<usize>,
    }

    impl Slot {
        fn capture(&self, target: Change) -> Property<Fake<'_>> {
            Property::new(
                Fake {
                    slot: self,
                    original: self.value.get(),
                },
                target,
            )
        }
    }

    struct Fake<'a> {
        slot: &'a Slot,
        original: Option<Change>,
    }

    impl LocalProperty for Fake<'_> {
        type Value = Option<Change>;

        fn local(&self) -> Option<Self::Value> {
            (self.slot.fault.get() != Fault::Unreadable).then(|| self.slot.value.get())
        }

        fn is_original(&self, local: &Self::Value, _: Change) -> bool {
            *local == self.original
        }

        fn owns_local(&self, local: &Self::Value, target: Change) -> Option<bool> {
            Some(*local == Some(target))
        }

        fn effective_matches(&self, target: Change) -> Option<bool> {
            Some(self.slot.fault.get() != Fault::Masked && self.slot.value.get() == Some(target))
        }

        fn put(&self, next: Change) -> bool {
            self.slot.writes.set(self.slot.writes.get() + 1);
            if self.slot.fault.get() == Fault::BeforeWrite {
                return false;
            }
            self.slot.value.set(Some(next));
            self.slot.fault.get() != Fault::AfterWrite
        }

        fn reset(&self) -> bool {
            self.slot.resets.set(self.slot.resets.get() + 1);
            match self.slot.fault.get() {
                Fault::Reset => false,
                Fault::IgnoreReset => true,
                _ => {
                    self.slot.value.set(self.original);
                    true
                }
            }
        }
    }

    #[test]
    fn icon_failure_restores_written_dimensions_and_preserves_unset_values() {
        for fault in [Fault::BeforeWrite, Fault::AfterWrite, Fault::Masked] {
            let width = Slot::default();
            let height = Slot::default();
            width.value.set(Some(Change::Width(16)));
            let mut icon = vec![
                width.capture(Change::Width(24)),
                height.capture(Change::Height(24)),
            ];
            height.fault.set(fault);
            assert!(!Property::apply_all(&mut icon, None));
            assert!(width.value.get() == Some(Change::Width(24)));
            assert!(Property::restore_all(&mut icon));
            assert!(icon.is_empty());
            assert!(width.value.get() == Some(Change::Width(16)));
            assert!(height.value.get().is_none());
            assert_eq!(
                height.resets.get(),
                usize::from(fault != Fault::BeforeWrite)
            );
        }
    }

    #[test]
    fn initial_write_rechecks_local_value_and_keeps_external_margin() {
        let height = Slot::default();
        let margin = Slot::default();
        let external = Change::Margin(Thickness {
            bottom: 7.0,
            ..Default::default()
        });
        let mut frame = vec![
            margin.capture(Change::Margin(Thickness::default())),
            height.capture(Change::Height(40)),
        ];
        assert!(frame[0].apply(None));
        height.value.set(Some(Change::Height(42)));
        assert!(!frame[1].apply(None));
        assert_eq!(height.writes.get(), 0);
        margin.value.set(Some(external));
        assert!(Property::restore_all(&mut frame));
        assert!(margin.value.get() == Some(external));
        assert!(height.value.get() == Some(Change::Height(42)));
        assert_eq!(margin.resets.get() + height.resets.get(), 0);
    }

    #[test]
    fn rollback_retries_only_unverified_properties() {
        for fault in [Fault::Unreadable, Fault::Reset, Fault::IgnoreReset] {
            let x = Slot::default();
            let y = Slot::default();
            let mut radius = vec![
                x.capture(Change::RadiusX(12)),
                y.capture(Change::RadiusY(12)),
            ];
            assert!(Property::apply_all(&mut radius, None));
            x.fault.set(fault);
            assert!(!Property::restore_all(&mut radius));
            assert_eq!(radius.len(), 1);
            assert!(y.value.get().is_none());
            x.fault.set(Fault::None);
            assert!(Property::restore_all(&mut radius));
            assert!(x.value.get().is_none());
            assert_eq!(y.resets.get(), 1);
        }
    }

    #[test]
    fn failed_opacity_update_keeps_both_possible_overrides_until_readable() {
        for fault in [Fault::BeforeWrite, Fault::AfterWrite] {
            let slot = Slot::default();
            slot.value.set(Some(Change::Opacity(100)));
            let mut fill = vec![slot.capture(Change::Opacity(35))];
            assert!(Property::apply_all(&mut fill, Some(35)));
            assert!(Property::apply_all(&mut fill, Some(35)));
            assert_eq!(slot.writes.get(), 1);
            slot.fault.set(fault);
            assert!(!Property::apply_all(&mut fill, Some(85)));
            slot.fault.set(Fault::Unreadable);
            assert!(!Property::restore_all(&mut fill));
            slot.fault.set(Fault::None);
            assert!(Property::restore_all(&mut fill));
            assert!(slot.value.get() == Some(Change::Opacity(100)));
        }
    }

    #[test]
    fn external_opacity_stops_refresh_and_is_not_reset() {
        let slot = Slot::default();
        let mut fill = vec![slot.capture(Change::Opacity(0))];
        assert!(Property::apply_all(&mut fill, Some(35)));
        slot.value.set(Some(Change::Opacity(65)));
        assert!(!Property::apply_all(&mut fill, Some(85)));
        assert!(Property::restore_all(&mut fill));
        assert!(slot.value.get() == Some(Change::Opacity(65)));
        assert_eq!(slot.writes.get(), 1);
        assert_eq!(slot.resets.get(), 0);
    }
}
