//! Only our own click-through windows receive a desktop composition target.
//! The compositor samples behind them. No desktop pixels enter the process.
use ::windows::{
    Foundation::{IPropertyValue, PropertyValue},
    Graphics::Effects::{
        IGraphicsEffect, IGraphicsEffect_Impl, IGraphicsEffectSource, IGraphicsEffectSource_Impl,
    },
    System::{DispatcherQueue, DispatcherQueueController},
    UI::{
        Color,
        Composition::{
            CompositionEffectFactoryLoadStatus, CompositionEffectSourceParameter, Compositor,
            Desktop::DesktopWindowTarget,
        },
    },
    Win32::{
        Foundation::{E_FAIL, E_INVALIDARG, E_NOTIMPL, HWND},
        Graphics::Direct2D::{
            CLSID_D2D1GaussianBlur, Common::D2D1_BORDER_MODE_HARD,
            D2D1_GAUSSIANBLUR_OPTIMIZATION_BALANCED,
        },
        System::WinRT::{
            Composition::ICompositorDesktopInterop,
            CreateDispatcherQueueController, DQTAT_COM_NONE, DQTYPE_THREAD_CURRENT,
            DispatcherQueueOptions,
            Graphics::Direct2D::{
                GRAPHICS_EFFECT_PROPERTY_MAPPING, IGraphicsEffectD2D1Interop,
                IGraphicsEffectD2D1Interop_Impl,
            },
            RO_INIT_SINGLETHREADED, RoInitialize, RoUninitialize,
        },
    },
};
use windows_core::{GUID, HSTRING, Interface, PCWSTR, Result, implement};
use windows_numerics::Vector2;
use windows_sys::Win32::Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};

/// The desktop owns the message loop. Keep its dispatcher across rapid
/// stop/start cycles, but never shut down a queue installed by someone else.
pub(in super::super) struct Dispatcher(Option<DispatcherQueueController>);

impl Dispatcher {
    pub(in super::super) fn new() -> Result<Self> {
        // SAFETY: The GUI thread uses STA throughout. Balance even when
        // controller creation fails, after dropping all WinRT references.
        unsafe { RoInitialize(RO_INIT_SINGLETHREADED)? };
        let mut dispatcher = Self(None);
        if DispatcherQueue::GetForCurrentThread().is_err() {
            let options = DispatcherQueueOptions {
                dwSize: size_of::<DispatcherQueueOptions>() as u32,
                threadType: DQTYPE_THREAD_CURRENT,
                apartmentType: DQTAT_COM_NONE,
            };
            // SAFETY: Sized, by-value options on the thread running GetMessage.
            dispatcher.0 = Some(unsafe { CreateDispatcherQueueController(options)? });
        }
        Ok(dispatcher)
    }
}
impl Drop for Dispatcher {
    fn drop(&mut self) {
        if let Some(queue) = self.0.take()
            && let Ok(shutdown) = queue.ShutdownQueueAsync()
        {
            use windows_sys::Win32::UI::WindowsAndMessaging::*;
            // The desktop message loop has exited. A current-thread queue
            // must finish dispatching shutdown work before RoUninitialize.
            // AsyncStatus::Started is 0. Blocking on get() would deadlock.
            let mut quit = None;
            while shutdown.Status().is_ok_and(|status| status.0 == 0) {
                let mut msg = MSG::default();
                // SAFETY: Pump this thread's messages only. No handles are
                // passed to the wait, and the MSG lives through dispatch.
                unsafe {
                    if PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_REMOVE) == 0 {
                        MsgWaitForMultipleObjectsEx(
                            0,
                            std::ptr::null(),
                            50,
                            QS_ALLINPUT,
                            MWMO_INPUTAVAILABLE,
                        );
                    } else if msg.message == WM_QUIT {
                        quit = Some(msg.wParam as i32);
                    } else {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }
            }
            if let Some(code) = quit {
                // SAFETY: Preserve a quit request for any enclosing loop.
                unsafe { PostQuitMessage(code) };
            }
        }
        // SAFETY: Session drops its targets and compositor on this same
        // thread before releasing its successful RoInitialize.
        unsafe { RoUninitialize() };
    }
}

// A single immutable Direct2D effect, using the SDK's typed COM projection
// instead of requiring a Win2D runtime or a custom pixel shader.
#[implement(IGraphicsEffect, IGraphicsEffectSource, IGraphicsEffectD2D1Interop)]
struct Gaussian {
    sigma: f32,
    input: CompositionEffectSourceParameter,
}
impl IGraphicsEffectSource_Impl for Gaussian_Impl {}
impl IGraphicsEffect_Impl for Gaussian_Impl {
    fn Name(&self) -> Result<HSTRING> {
        Ok("Blur".into())
    }
    fn SetName(&self, _: &HSTRING) -> Result<()> {
        Err(E_NOTIMPL.into())
    }
}
impl IGraphicsEffectD2D1Interop_Impl for Gaussian_Impl {
    fn GetEffectId(&self) -> Result<GUID> {
        Ok(CLSID_D2D1GaussianBlur)
    }
    fn GetNamedPropertyMapping(
        &self,
        _: &PCWSTR,
        _: *mut u32,
        _: *mut GRAPHICS_EFFECT_PROPERTY_MAPPING,
    ) -> Result<()> {
        // No named properties are animated.
        Err(E_NOTIMPL.into())
    }
    fn GetPropertyCount(&self) -> Result<u32> {
        Ok(3)
    }
    fn GetProperty(&self, index: u32) -> Result<IPropertyValue> {
        match index {
            0 => PropertyValue::CreateSingle(self.sigma)?,
            1 => PropertyValue::CreateUInt32(D2D1_GAUSSIANBLUR_OPTIMIZATION_BALANCED.0 as u32)?,
            2 => PropertyValue::CreateUInt32(D2D1_BORDER_MODE_HARD.0 as u32)?,
            _ => return Err(E_INVALIDARG.into()),
        }
        .cast()
    }
    fn GetSourceCount(&self) -> Result<u32> {
        Ok(1)
    }
    fn GetSource(&self, index: u32) -> Result<IGraphicsEffectSource> {
        if index != 0 {
            return Err(E_INVALIDARG.into());
        }
        self.input.cast()
    }
}

pub(super) struct Blur(Compositor);
impl Blur {
    pub(super) fn new(_: &Dispatcher) -> Result<Self> {
        use ::windows::Win32::System::WinRT::RoActivateInstance;
        use windows_core::RuntimeName;
        // SAFETY: Activate on the dispatcher STA. A new WinRT lifetime
        // must not reuse a cached factory from a previous apartment.
        unsafe {
            RoActivateInstance(&Compositor::NAME.into())?
                .cast()
                .map(Self)
        }
    }

    pub(super) fn attach(
        &self,
        card: super::HWND,
        size: (i32, i32),
        sigma: f32,
        alpha: u8,
        dark: bool,
    ) -> Result<DesktopWindowTarget> {
        let enabled = 1i32;
        // SAFETY: DWM copies a BOOL. The hidden, app-owned popup outlives
        // this target. No DWM attributes of the foreground host are written.
        unsafe {
            windows_core::HRESULT(DwmSetWindowAttribute(
                card,
                DWMWA_USE_HOSTBACKDROPBRUSH as u32,
                (&enabled as *const i32).cast(),
                size_of::<i32>() as u32,
            ))
            .ok()?;
        }
        let compositor = &self.0;
        let interop: ICompositorDesktopInterop = compositor.cast()?;
        // SAFETY: Called on the popup's owner thread with the live HWND.
        let target = unsafe { interop.CreateDesktopWindowTarget(HWND(card), true)? };
        let name = HSTRING::from("Backdrop");
        let effect: IGraphicsEffect = Gaussian {
            sigma,
            input: CompositionEffectSourceParameter::Create(&name)?,
        }
        .into();
        let factory = compositor.CreateEffectFactory(&effect)?;

        // Shader compilation is asynchronous. A pending factory can already
        // create its brush. Never block the desktop message loop waiting for it.
        factory.ExtendedError()?.ok()?;
        if !matches!(
            factory.LoadStatus()?,
            CompositionEffectFactoryLoadStatus::Success
                | CompositionEffectFactoryLoadStatus::Pending
        ) {
            return Err(E_FAIL.into());
        }
        let brush = factory.CreateBrush()?;
        let backdrop = compositor.CreateHostBackdropBrush()?;
        brush.SetSourceParameter(&name, &backdrop)?;
        let bounds = Vector2 {
            X: size.0 as f32,
            Y: size.1 as f32,
        };
        let root = compositor.CreateSpriteVisual()?;
        root.SetSize(bounds)?;
        root.SetBrush(&brush)?;
        let gray = if dark { 0 } else { 255 };
        let tint = compositor.CreateColorBrushWithColor(Color {
            A: alpha,
            R: gray,
            G: gray,
            B: gray,
        })?;
        let overlay = compositor.CreateSpriteVisual()?;
        overlay.SetSize(bounds)?;
        overlay.SetBrush(&tint)?;
        root.Children()?.InsertAtTop(&overlay)?;
        target.SetRoot(&root)?;
        if target.Root()? != root.cast()?
            || brush.GetSourceParameter(&name)? != backdrop.cast()?
            || tint.Color()?.A != alpha
        {
            return Err(E_FAIL.into());
        }
        Ok(target)
    }
}
impl Drop for Blur {
    fn drop(&mut self) {
        let _ = self.0.Close();
    }
}

#[cfg(test)]
mod tests {
    use super::super::Card;
    use super::*;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    fn popup(style: u32, kind: u32) -> Card {
        // SAFETY: Only test-owned static windows, created and destroyed on
        // this test thread. Card releases any target before its HWND.
        let hwnd = unsafe {
            CreateWindowExW(
                WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW | style,
                windows_sys::w!("STATIC"),
                null(),
                WS_POPUP | kind,
                100,
                100,
                320,
                240,
                null_mut(),
                null_mut(),
                null_mut(),
                null(),
            )
        };
        assert!(!hwnd.is_null());
        Card { hwnd, target: None }
    }

    fn test_card(dark: bool) -> Card {
        Card::create(
            windows_sys::Win32::Foundation::RECT {
                left: 100,
                top: 100,
                right: 420,
                bottom: 340,
            },
            dark,
        )
        .unwrap()
    }

    fn test_layer(blur: &Blur, sigma: f32, alpha: u8, dark: bool) -> Result<Card> {
        let mut card = test_card(dark);
        // SAFETY: Set only this temporary window's scalar alpha.
        assert_ne!(
            unsafe { SetLayeredWindowAttributes(card.hwnd, 0, 255, LWA_ALPHA) },
            0
        );
        card.target = Some(blur.attach(card.hwnd, (320, 240), sigma, alpha, dark)?);
        Ok(card)
    }

    #[test]
    #[ignore = "requires Windows 11 desktop composition, creates hidden test popups only"]
    fn notification_composition_on_private_windows() -> Result<()> {
        // Re-enter WinRT on the same thread to catch stale factories after shutdown.
        for _ in 0..3 {
            let dispatcher = Dispatcher::new()?;
            let blur = Blur::new(&dispatcher)?;
            let _first = test_layer(&blur, 4.0, 165, false)?;
            let _second = test_layer(&blur, 16.0, 165, true)?;
        }
        Ok(())
    }

    #[test]
    #[ignore = "interactive desktop: temporary black/white swatch, no shell windows"]
    fn notification_radius_on_test_edge() -> Result<()> {
        use customize_windows_core::glass::{NOTIFICATION_RADII, notification_sigma};
        use windows_sys::Win32::Foundation::{POINT, RECT};
        use windows_sys::Win32::Graphics::{Dwm::DwmFlush, Gdi::*};
        use windows_sys::Win32::System::SystemServices::SS_NOTIFY;
        use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;
        let dispatcher = Dispatcher::new()?;
        let blur = Blur::new(&dispatcher)?;
        let swatch = popup(0, SS_NOTIFY);
        // SAFETY: Non-activating temporary popups and a message pump local
        // to this test. Only sample the synthetic swatch where hit testing
        // resolves to our own underlying test windows. Never retain an image.
        unsafe {
            let show = |h, x, width| {
                assert_ne!(
                    SetWindowPos(
                        h,
                        HWND_TOPMOST,
                        x,
                        100,
                        width,
                        240,
                        SWP_NOACTIVATE | SWP_SHOWWINDOW
                    ),
                    0
                );
                UpdateWindow(h);
            };
            let sample = || {
                for _ in 0..20 {
                    let mut msg = MSG::default();
                    while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                        TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                    std::thread::sleep(std::time::Duration::from_millis(15));
                }
                assert_eq!(DwmFlush(), 0);
                [160, 240, 252, 268, 280, 360].map(|x| {
                    assert_eq!(
                        WindowFromPoint(POINT { x, y: 220 }),
                        swatch.hwnd,
                        "test swatch obscured"
                    );
                    let dc = GetDC(null_mut());
                    assert!(!dc.is_null());
                    let color = GetPixel(dc, x, 220);
                    ReleaseDC(null_mut(), dc);
                    assert_ne!(color, u32::MAX);
                    (color & 255) as i32
                })
            };
            show(swatch.hwnd, 100, 320);
            // STATIC rectangle styles use theme colors. Paint a single hard
            // edge with stock brushes so neither side depends on the theme.
            let dc = GetDC(swatch.hwnd);
            assert!(!dc.is_null());
            for (left, brush) in [(0, BLACK_BRUSH), (160, WHITE_BRUSH)] {
                let rect = RECT {
                    left,
                    top: 0,
                    right: left + 160,
                    bottom: 240,
                };
                FillRect(dc, &rect, GetStockObject(brush));
            }
            GdiFlush();
            ReleaseDC(swatch.hwnd, dc);
            assert_eq!(sample(), [0, 0, 0, 255, 255, 255]);
            for dark in [true, false] {
                let layer = test_card(dark);
                assert_ne!(SetLayeredWindowAttributes(layer.hwnd, 0, 51, LWA_ALPHA), 0);
                show(layer.hwnd, 100, 320);
                let values = sample();
                eprintln!("Native tint dark={dark}: {values:?}");
                let expected = if dark { [0, 204] } else { [51, 255] };
                assert!(
                    values[0].abs_diff(expected[0]) <= 3 && values[5].abs_diff(expected[1]) <= 3
                );
            }
            let dpi = GetDpiForWindow(swatch.hwnd);
            let measure = |radius| -> Result<i32> {
                let sigma = notification_sigma(radius, dpi).unwrap();
                let card = test_layer(&blur, sigma, 51, true)?;
                let corner = (dpi * 16 / 96) as i32;
                let clip = CreateRoundRectRgn(0, 0, 321, 241, corner, corner);
                assert!(!clip.is_null());
                // As in production, only a successful call transfers the region.
                if SetWindowRgn(card.hwnd, clip, 0) == 0 {
                    DeleteObject(clip);
                    panic!("could not clip test layer");
                }
                show(card.hwnd, 100, 320);
                let values = sample();
                eprintln!("{radius} DIP at {dpi} DPI, sigma {sigma}: {values:?}");
                // Both extremes must still show the same 20% black tint.
                // Sum contrasts at two distances to reduce quantization noise.
                assert!(values[0] <= 3 && values[5].abs_diff(204) <= 3);
                assert!(values.is_sorted() && values[2] > 0 && values[3] < 204);
                Ok((values[3] - values[2]) + (values[4] - values[1]))
            };
            let mut contrasts = Vec::new();
            for radius in NOTIFICATION_RADII.into_iter().filter(|&r| r != 0) {
                contrasts.push(measure(radius)?);
            }
            assert!(
                contrasts.windows(2).all(|pair| pair[1] <= pair[0] + 2),
                "{contrasts:?}"
            );
            assert!(
                contrasts[0] > contrasts.last().unwrap() + 2,
                "edge contrast did not decrease: {contrasts:?}"
            );
            assert_eq!(sample(), [0, 0, 0, 255, 255, 255]);
        }
        Ok(())
    }
}
