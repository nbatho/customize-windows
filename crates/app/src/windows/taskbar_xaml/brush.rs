//! Apartment-local Background overrides. Never change UIElement.Opacity.
use super::*;
use customize_windows_core::glass::Brush;

const BORDER: GUID = GUID::from_u128(0xb81d1639_e911_4fd7_a4c4_b9c7f008b7fc);
const PANEL: GUID = GUID::from_u128(0xf23d6b5d_8330_47a6_a046_25f509b25232);
const CONTROL: GUID = GUID::from_u128(0x473b305b_877d_4c35_8fca_46a05f96607a);
const BRUSH: GUID = GUID::from_u128(0x8806a321_1e06_422c_a1cc_01696559e021);
const READER: GUID = GUID::from_u128(0x9891c6bd_534f_4955_b85a_8a8dc0dca602);

fn create(kind: Brush, tint: u8) -> Option<Ptr> {
    let factory = activation_factory("Windows.UI.Xaml.Markup.XamlReader", &READER)?;
    let markup = if kind.acrylic() {
        format!(
            r#"<AcrylicBrush xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" BackgroundSource="HostBackdrop" TintColor="{{ThemeResource SystemChromeMediumLowColor}}" TintOpacity="0.{tint:02}" FallbackColor="{{ThemeResource SystemChromeMediumLowColor}}" />"#
        )
    } else {
        r#"<SolidColorBrush xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" Color="Transparent" />"#.into()
    };
    let units: Vec<_> = markup.encode_utf16().collect();
    let mut text = null_mut();
    // SAFETY: IXamlReaderStatics.Load slot 6 consumes a borrowed HSTRING and
    // returns an owned instance. Only the fixed markup above is parsed.
    unsafe {
        if !succeeded(WindowsCreateString(
            units.as_ptr(),
            units.len() as u32,
            &mut text,
        )) {
            return None;
        }
        let load: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT =
            factory.slot(6);
        let instance = com_out(|out| load(factory.raw(), text, out));
        WindowsDeleteString(text);
        let brush = instance?;
        brush.query(&BRUSH)?;
        Some(brush)
    }
}

pub(crate) struct Background {
    object: Ptr,
    property: Ptr,
    original: Ptr,
    unset: Ptr,
    brush: Ptr,
}

impl Background {
    pub(crate) fn capture(source: &Ptr, kind: Brush, tint: u8) -> Option<Self> {
        let (class, iid, index) = match kind {
            Brush::Border | Brush::ClearBorder => ("Windows.UI.Xaml.Controls.Border", BORDER, 8),
            Brush::Panel | Brush::ClearPanel => ("Windows.UI.Xaml.Controls.Panel", PANEL, 6),
            Brush::ClearScroll => ("Windows.UI.Xaml.Controls.Control", CONTROL, 21),
        };
        let object = source.query(&DEPENDENCY_OBJECT)?;
        let factory = activation_factory(class, &iid)?;
        let dependency =
            activation_factory("Windows.UI.Xaml.DependencyProperty", &PROPERTY_STATICS)?;
        // SAFETY: Static getter indices from Windows.UI.Xaml.winmd. All
        // interfaces and captured values stay on the element's own apartment.
        let (property, unset) = unsafe {
            type Get = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT;
            let get: Get = factory.slot(index);
            let missing: Get = dependency.slot(6);
            (
                com_out(|out| get(factory.raw(), out))?,
                com_out(|out| missing(dependency.raw(), out))?,
            )
        };
        let original = read(&object, &property, true)?;
        if !original.same_object(&unset) {
            original.query(&BRUSH)?;
        }
        Some(Self {
            object,
            property,
            original,
            unset,
            brush: create(kind, tint)?,
        })
    }

    fn set(&self, value: &Ptr) -> bool {
        // SAFETY: IDependencyObject.SetValue uses an IInspectable and the
        // dependency property obtained for this exact element type.
        unsafe {
            let put: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut c_void) -> HRESULT =
                self.object.slot(7);
            succeeded(put(self.object.raw(), self.property.raw(), value.raw()))
        }
    }

    pub(crate) fn apply(&self) -> bool {
        let local = || read(&self.object, &self.property, true);
        local().is_some_and(|v| v.same_object(&self.original))
            && self.set(&self.brush)
            && local().is_some_and(|v| v.same_object(&self.brush))
            && read(&self.object, &self.property, false).is_some_and(|v| v.same_object(&self.brush))
    }

    pub(crate) fn restore(&self) -> bool {
        let local = || read(&self.object, &self.property, true);
        let Some(current) = local() else { return false };
        if !current.same_object(&self.brush) {
            return true;
        }
        let success = if self.original.same_object(&self.unset) {
            // SAFETY: IDependencyObject.ClearValue slot 8 restores style inheritance.
            unsafe {
                let clear: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT =
                    self.object.slot(8);
                succeeded(clear(self.object.raw(), self.property.raw()))
            }
        } else {
            self.set(&self.original)
        };
        success && local().is_some_and(|v| v.same_object(&self.original))
    }
}

fn read(object: &Ptr, property: &Ptr, local: bool) -> Option<Ptr> {
    // SAFETY: ReadLocalValue (9) and GetValue (6) both write an owned
    // IInspectable. A null result is not an acceptable capture.
    unsafe {
        let get: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut *mut c_void) -> HRESULT =
            object.slot(if local { 9 } else { 6 });
        com_out(|out| get(object.raw(), property.raw(), out))
    }
}
