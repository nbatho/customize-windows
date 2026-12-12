use std::path::Path;
use std::ptr::{null, null_mut};
use std::time::SystemTime;

use windows_sys::Win32::Foundation::COLORREF;
use windows_sys::Win32::Graphics::Dwm::DwmGetColorizationColor;
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipBitmapGetPixel, GdipCreateBitmapFromScan0, GdipDeleteGraphics, GdipDisposeImage,
    GdipDrawImageRectI, GdipGetImageGraphicsContext, GdipLoadImageFromFile, GdiplusShutdown,
    GdiplusStartup, GdiplusStartupInput, GpImage, Ok as GDIP_OK,
};

use super::super::paint::m3;
use crate::windows::wallpaper::primary_picture;

const fn rgb(hex: u32) -> COLORREF {
    (hex & 0xff) << 16 | (hex & 0xff00) | (hex >> 16 & 0xff)
}

fn mix(base: COLORREF, tint: COLORREF, weight: u32) -> COLORREF {
    let blend = |shift: u32| {
        let a = base >> shift & 255;
        let b = tint >> shift & 255;
        ((a * (100 - weight) + b * weight + 50) / 100) << shift
    };
    blend(0) | blend(8) | blend(16)
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Palette {
    pub background: COLORREF,
    pub island: COLORREF,
    pub panel: COLORREF,
    pub surface: COLORREF,
    pub raised: COLORREF,
    pub tonal: COLORREF,
    pub border: COLORREF,
    pub ink: COLORREF,
    pub quiet: COLORREF,
    pub faint: COLORREF,
    pub accent: COLORREF,
    pub on_accent: COLORREF,
    pub focus: COLORREF,
}

impl Palette {
    pub const DRAWER: Self = Self {
        background: rgb(0xfbf7f5),
        island: rgb(0xefe4df),
        panel: rgb(0xfbf7f5),
        surface: rgb(0xefe4df),
        raised: rgb(0xf2e9e5),
        tonal: rgb(0xe4d2cb),
        border: rgb(0xe5d2c9),
        ink: rgb(0x2c2220),
        quiet: rgb(0x6e5d58),
        faint: rgb(0x786862),
        accent: rgb(0x5c342b),
        on_accent: rgb(0xffffff),
        focus: rgb(0x5c342b),
    };

    const DARK: Self = Self {
        background: rgb(m3::SURFACE),
        island: rgb(m3::LOW),
        panel: rgb(m3::CONTAINER),
        surface: rgb(m3::HIGHEST),
        raised: rgb(m3::HIGH),
        tonal: rgb(m3::TONAL),
        border: rgb(m3::OUTLINE_VARIANT),
        ink: rgb(m3::INK),
        quiet: rgb(m3::QUIET),
        faint: rgb(m3::OUTLINE),
        accent: rgb(m3::PRIMARY),
        on_accent: rgb(m3::ON_PRIMARY),
        focus: rgb(m3::PRIMARY),
    };

    pub fn from_argb(color: u32) -> Self {
        let tint = rgb(color);
        let base = Self::DARK;
        let accent = mix(base.accent, tint, 20);
        Self {
            background: mix(base.background, tint, 5),
            island: mix(base.island, tint, 7),
            panel: mix(base.panel, tint, 8),
            surface: mix(base.surface, tint, 12),
            raised: mix(base.raised, tint, 11),
            tonal: mix(base.tonal, tint, 12),
            border: mix(base.border, tint, 13),
            accent,
            focus: accent,
            ..base
        }
    }

    pub fn button_state(self, fill: COLORREF, ink: COLORREF, hot: bool, pressed: bool) -> COLORREF {
        mix(
            fill,
            ink,
            if pressed {
                12
            } else if hot {
                8
            } else {
                0
            },
        )
    }

    pub fn fallback() -> Self {
        let mut color = 0;
        let mut opaque = 0;
        // SAFETY: DWM writes both outputs into live, correctly sized variables.
        if unsafe { DwmGetColorizationColor(&mut color, &mut opaque) } >= 0 {
            // Keep the mockup's fallback surfaces exact and carry the Windows tint in focus.
            Self {
                focus: mix(Self::DARK.accent, rgb(color), 32),
                ..Self::DARK
            }
        } else {
            Self::DARK
        }
    }
}

#[derive(Default)]
pub(super) struct Cache {
    image: Option<(std::path::PathBuf, SystemTime, Option<u32>)>,
}

impl Cache {
    pub fn read(&mut self) -> Palette {
        let Some(path) = primary_picture() else {
            self.image = None;
            return Palette::fallback();
        };
        let modified = path.metadata().and_then(|metadata| metadata.modified());
        if let (Ok(modified), Some((cached, timestamp, color))) = (&modified, &self.image) {
            if *cached == path && timestamp == modified {
                return color.map_or_else(Palette::fallback, Palette::from_argb);
            }
        }
        let color = sample(&path);
        self.image = modified.ok().map(|timestamp| (path, timestamp, color));
        color.map_or_else(Palette::fallback, Palette::from_argb)
    }
}

struct GdiPlus(usize);

impl Drop for GdiPlus {
    fn drop(&mut self) {
        // SAFETY: The token comes from one successful startup on this worker.
        unsafe { GdiplusShutdown(self.0) };
    }
}

struct Image(*mut GpImage);

impl Drop for Image {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: The wrapper is the sole owner of this decoded image.
            unsafe { GdipDisposeImage(self.0) };
        }
    }
}

fn sample(path: &Path) -> Option<u32> {
    use std::os::windows::ffi::OsStrExt;

    let path: Vec<_> = path.as_os_str().encode_wide().chain([0]).collect();
    let input = GdiplusStartupInput {
        GdiplusVersion: 1,
        ..GdiplusStartupInput::default()
    };
    let mut token = 0;
    // SAFETY: Startup gets initialized inputs and a writable token out pointer.
    if unsafe { GdiplusStartup(&mut token, &input, null_mut()) } != GDIP_OK {
        return None;
    }
    let _session = GdiPlus(token);
    let mut source = Image(null_mut());
    let mut scaled = null_mut();
    const SIDE: i32 = 24;
    // PixelFormat32bppARGB from Gdipluspixelformats.h. Null scan0 lets GDI+ own the pixels.
    const ARGB32: i32 = 0x0026_200a;
    // SAFETY: The path is terminated and both outputs are initialized writable pointers.
    if unsafe { GdipLoadImageFromFile(path.as_ptr(), &mut source.0) } != GDIP_OK
        || unsafe { GdipCreateBitmapFromScan0(SIDE, SIDE, 0, ARGB32, null(), &mut scaled) }
            != GDIP_OK
    {
        return None;
    }
    let _bitmap = Image(scaled.cast());
    let mut graphics = null_mut();
    // SAFETY: scaled is a live GDI+ bitmap. Release its graphics before reading pixels.
    if unsafe { GdipGetImageGraphicsContext(scaled.cast(), &mut graphics) } != GDIP_OK {
        return None;
    }
    let drawn = unsafe {
        let result = GdipDrawImageRectI(graphics, source.0, 0, 0, SIDE, SIDE);
        GdipDeleteGraphics(graphics);
        result
    };
    if drawn != GDIP_OK {
        return None;
    }
    let mut colors = [[0u32; 4]; 64];
    for y in 0..SIDE {
        for x in 0..SIDE {
            let mut pixel = 0;
            // SAFETY: The coordinates are inside the bitmap and pixel is a writable ARGB.
            if unsafe { GdipBitmapGetPixel(scaled, x, y, &mut pixel) } != GDIP_OK
                || pixel >> 24 < 128
            {
                continue;
            }
            let red = pixel >> 16 & 255;
            let green = pixel >> 8 & 255;
            let blue = pixel & 255;
            let saturation = red.max(green).max(blue) - red.min(green).min(blue);
            let bucket = ((red >> 6) * 16 + (green >> 6) * 4 + (blue >> 6)) as usize;
            let weight = 16 + saturation;
            let total = &mut colors[bucket];
            total[0] += weight;
            total[1] += red * weight;
            total[2] += green * weight;
            total[3] += blue * weight;
        }
    }
    let [weight, red, green, blue] = colors.into_iter().max_by_key(|bucket| bucket[0])?;
    (weight != 0).then(|| ((red / weight) << 16) | ((green / weight) << 8) | (blue / weight))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fallback_keeps_mockup_tokens_with_or_without_dwm_tint() {
        let palette = Palette::fallback();
        assert_eq!(palette.background, 0x181214);
        assert_eq!(palette.island, 0x201b1d);
        assert_eq!(palette.panel, 0x261f21);
        assert_eq!(palette.surface, 0x3b3436);
        assert_eq!(palette.raised, 0x30292b);
        assert_eq!(palette.tonal, 0x58444a);
        assert_eq!(palette.border, 0x4f4549);
        assert_eq!(palette.ink, 0xe9e0e6);
        assert_eq!(palette.quiet, 0xd0c4ca);
        assert_eq!(palette.faint, 0x998f93);
        assert_eq!(palette.accent, 0xffbcd0);
        assert_eq!(palette.on_accent, 0x721e38);
    }

    #[test]
    fn wallpaper_tints_surfaces_and_preserves_text_roles() {
        let base = Palette::DARK;
        let tinted = Palette::from_argb(0xffd17b25);
        assert_ne!(tinted.panel, base.panel);
        assert_ne!(tinted.accent, base.accent);
        assert_eq!(tinted.focus, tinted.accent);
        assert_eq!(tinted.ink, base.ink);
        assert_eq!(tinted.quiet, base.quiet);
        assert_eq!(tinted.faint, base.faint);
        assert_eq!(tinted.on_accent, base.on_accent);
    }
}
