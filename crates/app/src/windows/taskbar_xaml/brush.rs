//! Apartment-local Background overrides. Never change UIElement.Opacity.
use super::*;
use customize_windows_core::glass::{Brush, luminosity};
use std::cell::RefCell;
use std::mem::ManuallyDrop;
use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows_sys::w;

const BORDER: GUID = GUID::from_u128(0xb81d1639_e911_4fd7_a4c4_b9c7f008b7fc);
const PANEL: GUID = GUID::from_u128(0xf23d6b5d_8330_47a6_a046_25f509b25232);
const CONTROL: GUID = GUID::from_u128(0x473b305b_877d_4c35_8fca_46a05f96607a);
const BRUSH: GUID = GUID::from_u128(0x8806a321_1e06_422c_a1cc_01696559e021);
const READER: GUID = GUID::from_u128(0x9891c6bd_534f_4955_b85a_8a8dc0dca602);

fn markup(kind: Brush, tint: u8) -> String {
    if kind.acrylic() {
        // HostBackdrop resolved to its opaque fallback in Start. Backdrop is
        // what the Windhawk styling guides use to blur the desktop below these
        // panels. A gray tint only takes color away, the brightness comes from
        // the luminosity. Set it, or the system adds its own on top.
        // Start has no fallback color: a rejected effect stays transparent.
        let fallback = if kind == Brush::Panel {
            r#" FallbackColor="{ThemeResource SystemChromeMediumLowColor}""#
        } else {
            ""
        };
        let own = luminosity(tint);
        format!(
            r#"<AcrylicBrush xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" BackgroundSource="Backdrop" TintColor="{{ThemeResource SystemChromeMediumLowColor}}" TintOpacity="0.{tint:02}" TintLuminosityOpacity="0.{own:02}"{fallback} />"#
        )
    } else {
        r#"<SolidColorBrush xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" Color="Transparent" />"#.into()
    }
}

/// Close to the shell's own panel, and unlike a brush that was read from an
/// element it follows every later change of the theme.
const PANEL_LIKE_THE_SHELL: &str = r#"<AcrylicBrush xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" BackgroundSource="Backdrop" TintColor="{ThemeResource SystemChromeMediumLowColor}" TintOpacity="0.50" TintLuminosityOpacity="0.96" FallbackColor="{ThemeResource SystemChromeMediumLowColor}" />"#;

/// The theme a brush was made for. Reading one loses its link to the theme.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Drawn {
    Light,
    Dark,
    /// Follows the theme by itself, or shows nothing.
    Any,
}

impl Drawn {
    /// Start and quick settings use the theme of the taskbar. None if unknown.
    fn now() -> Option<Self> {
        let mut light = 0u32;
        let mut size = 4;
        // SAFETY: Fixed terminated names. Exactly one DWORD fits the buffer.
        let error = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
                w!("SystemUsesLightTheme"),
                RRF_RT_REG_DWORD,
                null_mut(),
                (&raw mut light).cast(),
                &mut size,
            )
        };
        (error == 0).then_some(if light == 0 { Self::Dark } else { Self::Light })
    }

    /// Whether text of the theme shown now can be read on this brush.
    fn fits(self, now: Option<Self>) -> bool {
        self == Self::Any || now.is_none_or(|now| now == self)
    }
}

thread_local! {
    // Brushes that were given back, with the theme they belong to. The shell
    // may keep one through a change of the theme, and the next session has to
    // know. Leaked with the thread, whose XAML is gone by then.
    static RETURNED: RefCell<ManuallyDrop<Vec<(Ptr, Drawn)>>> =
        const { RefCell::new(ManuallyDrop::new(Vec::new())) };
}
// A few elements, each with one brush per theme.
const MOST: usize = 16;

fn remember(brush: &Ptr, drawn: Drawn) {
    if known(brush).is_some() {
        return;
    }
    let Some(own) = brush.query(&IUnknown::IID) else {
        return;
    };
    let old = RETURNED.with_borrow_mut(|list| {
        list.push((own, drawn));
        (list.len() > MOST).then(|| list.remove(0))
    });
    // Released after the borrow, because XAML may call back.
    drop(old);
}

fn known(brush: &Ptr) -> Option<Drawn> {
    RETURNED.with_borrow(|list| {
        let entry = list.iter().find(|(own, _)| own.same_object(brush))?;
        Some(entry.1)
    })
}

#[test]
fn a_brush_only_returns_to_the_theme_it_was_made_for() {
    for (brush, now, fits) in [
        (Drawn::Light, Some(Drawn::Light), true),
        (Drawn::Light, Some(Drawn::Dark), false),
        (Drawn::Dark, Some(Drawn::Light), false),
        (Drawn::Any, Some(Drawn::Dark), true),
        (Drawn::Dark, None, true),
    ] {
        assert_eq!(brush.fits(now), fits, "{brush:?} {now:?}");
    }
    // Follows the theme, blurs, and is solid while transparency is off.
    assert_eq!(PANEL_LIKE_THE_SHELL.matches("{ThemeResource ").count(), 2);
    assert!(PANEL_LIKE_THE_SHELL.contains("FallbackColor="));
}

fn create(kind: Brush, tint: u8) -> Option<Ptr> {
    let brush = load_markup(&markup(kind, tint))?;
    brush.query(&BRUSH)?;
    Some(brush)
}

fn load_markup(markup: &str) -> Option<Ptr> {
    let factory = activation_factory("Windows.UI.Xaml.Markup.XamlReader", &READER)?;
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
        instance
    }
}

#[test]
#[ignore = "Windows 11 private XAML STA, use tools/test-start-glass.ps1 for the test manifest"]
fn start_brush_on_private_xaml() {
    use windows::Win32::System::WinRT::{RO_INIT_SINGLETHREADED, RoInitialize, RoUninitialize};
    const MANAGER: GUID = GUID::from_u128(0x28258a12_7d82_505b_b210_712b04a58882);
    const CLOSABLE: GUID = GUID::from_u128(0x30d5a829_7fa4_4026_83bb_d75bae4ea99e);
    // SAFETY: This dedicated test thread initializes WinRT, owns all the
    // XAML objects, and releases them before balancing RoInitialize.
    unsafe { RoInitialize(RO_INIT_SINGLETHREADED).unwrap() };
    {
        let factory =
            activation_factory("Windows.UI.Xaml.Hosting.WindowsXamlManager", &MANAGER).unwrap();
        // SAFETY: IWindowsXamlManagerStatics slot 6 returns an owned manager.
        let manager = unsafe {
            let init: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT =
                factory.slot(6);
            com_out(|out| init(factory.raw(), out)).expect("XAML initialization")
        };
        for tint in customize_windows_core::glass::TINTS {
            let border = load_markup(
                r#"<Border xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"/>"#,
            )
            .unwrap();
            let cover = load_markup(r#"<Border xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" Background="Gray"/>"#).unwrap();
            let mut overlay = Background::capture(&cover, Brush::ClearBorder, tint).unwrap();
            assert!(overlay.restore() && !overlay.installed());
            let mut main = Background::capture(&border, Brush::Border, tint).unwrap();
            for _ in 0..2 {
                assert!(main.apply() && main.installed());
                assert!(overlay.apply() && overlay.installed());
                assert!(overlay.restore() && main.restore());
            }
            // Private XAML doesn't require a user theme preference in HKCU.
            // Exercise Start and Quick Settings with both theme transitions.
            for (kind, tag) in [(Brush::Border, "Border"), (Brush::Panel, "Grid")] {
                for (before, after) in [(Drawn::Dark, Drawn::Light), (Drawn::Light, Drawn::Dark)] {
                    let plain = load_markup(&format!(
                        r#"<{tag} xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" Background="Gray"/>"#
                    )).unwrap();
                    let mut main = Background::capture(&plain, kind, tint).unwrap();
                    for now in [None, Some(before), Some(after)] {
                        assert!(main.apply());
                        main.drawn = before;
                        assert!(main.restore_with(|| now) && !main.installed());
                        let left = read(&main.object, &main.property, true).unwrap();
                        assert_eq!(left.same_object(&main.original), now != Some(after));
                        assert!(!left.same_object(&main.brush));
                        if now == Some(after) {
                            assert_eq!(known(&left), Some(Drawn::Any));
                            assert!(main.apply() && main.restore_with(|| Some(before)));
                            let again = read(&main.object, &main.property, true).unwrap();
                            assert!(again.same_object(&left));
                        }
                    }
                }
            }
        }
        let closable = manager.query(&CLOSABLE).unwrap();
        // SAFETY: IClosable.Close is slot 6, invoked on the owning STA.
        unsafe {
            let close: unsafe extern "system" fn(*mut c_void) -> HRESULT = closable.slot(6);
            assert!(succeeded(close(closable.raw())));
        }
    }
    // SAFETY: No XAML interface escapes the block above.
    unsafe { RoUninitialize() };
}

#[test]
fn start_and_quick_settings_blur_the_desktop_at_every_level() {
    for kind in [Brush::Border, Brush::Panel] {
        for (tint, value, own) in [(0, "0.00", "0.64"), (50, "0.50", "0.82")] {
            let acrylic = markup(kind, tint);
            assert!(acrylic.starts_with("<AcrylicBrush "));
            assert!(acrylic.contains(r#"BackgroundSource="Backdrop""#));
            assert!(acrylic.contains(&format!(r#" TintOpacity="{value}""#)));
            assert!(acrylic.contains(&format!(r#" TintLuminosityOpacity="{own}""#)));
        }
    }
    assert!(!markup(Brush::Border, 0).contains("FallbackColor="));
    assert!(markup(Brush::Panel, 0).contains("FallbackColor="));
    assert!(markup(Brush::ClearBorder, 50).contains(r#"Color="Transparent""#));
}

pub(crate) struct Background {
    object: Ptr,
    property: Ptr,
    original: Ptr,
    unset: Ptr,
    brush: Ptr,
    kind: Brush,
    // The theme of `original`.
    drawn: Drawn,
    attempted: bool,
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
            kind,
            drawn: Drawn::Any,
            attempted: false,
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

    pub(crate) fn installed(&self) -> bool {
        self.attempted
            && read(&self.object, &self.property, true).is_some_and(|v| v.same_object(&self.brush))
            && read(&self.object, &self.property, false).is_some_and(|v| v.same_object(&self.brush))
    }

    /// The element carries someone else's value after our write.
    pub(crate) fn superseded(&self) -> bool {
        self.attempted
            && read(&self.object, &self.property, true)
                .is_some_and(|value| !value.same_object(&self.brush))
    }

    pub(crate) fn apply(&mut self) -> bool {
        if self.attempted {
            return self.installed();
        }
        // An overlay can wait for its main background. Until the first write,
        // whatever the shell put there last is the value to give back.
        let Some(current) = read(&self.object, &self.property, true) else {
            return false;
        };
        if !current.same_object(&self.unset) && current.query(&BRUSH).is_none() {
            return false;
        }
        self.drawn = known(&current).or_else(Drawn::now).unwrap_or(Drawn::Any);
        self.original = current;
        // Even a failed SetValue may require rollback.
        self.attempted = true;
        self.set(&self.brush) && self.installed()
    }

    pub(crate) fn restore(&mut self) -> bool {
        self.restore_with(Drawn::now)
    }

    fn restore_with(&mut self, theme: impl FnOnce() -> Option<Drawn>) -> bool {
        if !self.attempted {
            return true;
        }
        let local = || read(&self.object, &self.property, true);
        let Some(current) = local() else { return false };
        if !current.same_object(&self.brush) {
            return true;
        }
        let inherited = self.original.same_object(&self.unset);
        let restored = if inherited {
            // SAFETY: IDependencyObject.ClearValue slot 8 restores style inheritance.
            let cleared = unsafe {
                let clear: unsafe extern "system" fn(*mut c_void, *mut c_void) -> HRESULT =
                    self.object.slot(8);
                succeeded(clear(self.object.raw(), self.property.raw()))
            };
            cleared && local().is_some_and(|v| v.same_object(&self.original))
        } else if !self.drawn.fits(theme()) && self.replace() {
            true
        } else {
            let set = self.set(&self.original);
            remember(&self.original, self.drawn);
            set && local().is_some_and(|v| v.same_object(&self.original))
        };
        if restored {
            self.attempted = false;
        }
        restored
    }

    /// The original brush belongs to the other theme: light text would end up
    /// on a light panel. Leave something readable that follows the theme.
    fn replace(&self) -> bool {
        if !self.kind.acrylic() {
            // A layer above the panel, which has its own background again.
            remember(&self.brush, Drawn::Any);
            return true;
        }
        let Some(panel) = load_markup(PANEL_LIKE_THE_SHELL) else {
            return false;
        };
        remember(&panel, Drawn::Any);
        self.set(&panel)
            && read(&self.object, &self.property, true).is_some_and(|v| v.same_object(&panel))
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
