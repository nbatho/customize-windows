use std::ffi::c_void;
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

pub struct Property {
    target: Change,
    written: bool,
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
        let mut entry = Self {
            target,
            written: false,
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
        Some(entry)
    }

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

    fn owns_local(&self, local: &Ptr) -> Option<bool> {
        if local.same_object(&self.unset) {
            return Some(false);
        }
        if let Change::Margin(expected) = self.target {
            return Some(property_thickness(local)? == expected);
        }
        Some((property_double(local)? - self.target.scalar()?).abs() < 1e-6)
    }

    fn matches(&self, local: &Ptr) -> Option<bool> {
        if !self.owns_local(local)? {
            return Some(false);
        }
        // SAFETY: IFrameworkElement.Margin uses a four-double Thickness.
        // All other selected getters receive a pointer to one double.
        unsafe {
            let slot = self.target.slots().1;
            if let Change::Margin(expected) = self.target {
                let mut value = Thickness::default();
                let get: unsafe extern "system" fn(*mut c_void, *mut Thickness) -> HRESULT =
                    self.element.slot(slot);
                return succeeded(get(self.element.raw(), &mut value)).then_some(value == expected);
            }
            let expected = self.target.scalar()?;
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

    pub fn apply(&mut self, opacity: Option<u8>) -> bool {
        let next = match self.target {
            Change::Opacity(_) => match opacity {
                Some(percent) => Change::Opacity(percent),
                None => return false,
            },
            other => other,
        };
        if self.written {
            if self.local().and_then(|v| self.matches(&v)) != Some(true) {
                return false;
            }
            if self.target == next {
                return true;
            }
        }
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
        if !succeeded(hr) {
            return false;
        }
        self.target = next;
        self.written = true;
        self.local().and_then(|v| self.matches(&v)) == Some(true)
    }

    pub fn restore(&mut self) -> bool {
        if !self.written {
            return true;
        }
        let Some(current) = self.local() else {
            return false;
        };
        // A style or animation may mask a successful local write. In that
        // case rollback still owns the override even if effective readback failed.
        match self.owns_local(&current) {
            Some(false) => {
                self.written = false;
                return true;
            }
            None => return false,
            Some(true) => {}
        }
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
        let restored = succeeded(hr)
            && self.local().is_some_and(|value| match &self.original {
                None => value.same_object(&self.unset),
                Some(original) if self.target.scalar().is_some() => property_double(&value)
                    .zip(property_double(original))
                    .is_some_and(|(a, b)| a == b || (a.is_nan() && b.is_nan())),
                Some(original) => property_thickness(&value)
                    .zip(property_thickness(original))
                    .is_some_and(|(a, b)| a == b),
            });
        self.written = !restored;
        restored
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
