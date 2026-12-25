//! Glass for a pane that is caught before it reaches the window, while it
//! still has Explorer's own alpha channel. GDI fills and GDI text leave alpha
//! at zero, blended images store their coverage. That separates background,
//! text and pictures without guessing from shapes, so edges stay smooth and
//! every rectangle can be processed on its own.
use crate::glass_mask::{Mask, background, material, neutral};

/// What a pane was drawn on. Survives between paints, most of which only
/// cover a row and can't show the background by themselves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Backdrop {
    #[default]
    Unknown,
    /// The usual case, with coverage in the alpha channel.
    Native(u32),
    /// The control composed into an opaque buffer first. Only the shapes are left.
    Flat(u32),
}

impl Backdrop {
    /// `whole` marks a paint that covers most of the pane. Only that may
    /// replace a known color: a single row can be entirely selected.
    pub fn observe(self, pixels: &[u32], whole: bool) -> Self {
        let samples = pixels.len().div_ceil(STEP);
        let share = |test: &dyn Fn(u32) -> bool| {
            let found = pixels.iter().step_by(STEP).filter(|&&p| test(p)).count();
            found * 50 >= samples
        };
        let still_there = match self {
            Self::Unknown => false,
            Self::Native(bg) => share(&|p| p == bg),
            Self::Flat(bg) => share(&|p| (p ^ bg) & 0xffffff == 0),
        };
        if self != Self::Unknown && (!whole || still_there) {
            return self;
        }
        let mut candidate = 0;
        let (mut votes, mut clear) = (0usize, 0usize);
        for &p in pixels.iter().step_by(STEP).filter(|&&p| p >> 24 == 0) {
            clear += 1;
            if votes == 0 {
                candidate = p;
            }
            if p == candidate {
                votes += 1;
            } else {
                votes -= 1;
            }
        }
        let same = pixels
            .iter()
            .step_by(STEP)
            .filter(|&&p| p == candidate)
            .count();
        if neutral(candidate) && same * 2 > clear && same * 50 >= samples {
            return Self::Native(candidate);
        }
        background(pixels, None).map_or(self, Self::Flat)
    }
}

const STEP: usize = 13;

/// Shows native pixels unchanged where glass isn't possible. GDI's zero alpha
/// would otherwise let the desktop shine through black text.
pub fn opaque(pixels: &mut [u32]) {
    for pixel in pixels {
        *pixel |= 0xff000000;
    }
}

/// Precomputed for one background and tint.
pub struct Ink {
    bg: u32,
    tint: u8,
    fill: u32,
    // Smallest coverage that can turn the background into a given channel.
    cover: [[u8; 256]; 3],
}

impl Ink {
    pub fn new(bg: u32, tint: u8) -> Self {
        let cover = [0, 8, 16].map(|shift| {
            let base = i32::from((bg >> shift) as u8);
            std::array::from_fn(|value| {
                let value = value as i32;
                let (distance, room) = if value > base {
                    (value - base, 255 - base)
                } else {
                    (base - value, base.max(1))
                };
                // Round up. Too little coverage could not reach the color.
                ((distance * 255 + room - 1) / room).min(255) as u8
            })
        });
        Self {
            bg: bg & 0xffffff,
            tint,
            fill: material(bg as u8, tint),
            cover,
        }
    }

    pub fn matches(&self, bg: u32, tint: u8) -> bool {
        self.bg == bg & 0xffffff && self.tint == tint
    }

    /// Replaces the share of the background in one pixel with the material.
    pub fn blend(&self, pixel: u32) -> u32 {
        if pixel == self.bg {
            return self.fill;
        }
        let [b, g, r, a] = pixel.to_le_bytes();
        let coverage = if a == 0 {
            self.cover[0][usize::from(b)]
                .max(self.cover[1][usize::from(g)])
                .max(self.cover[2][usize::from(r)])
        } else {
            a
        };
        if coverage == 255 {
            return pixel | 0xff000000;
        }
        let rest = 255 - i32::from(coverage);
        let part = |value: u8| (rest * i32::from(value) + 127) / 255;
        let bg = self.bg.to_le_bytes();
        let fill = self.fill.to_le_bytes();
        let alpha = i32::from(coverage) + part(fill[3]);
        let channel = |i: usize, value: u8| {
            (i32::from(value) - part(bg[i]) + part(fill[i])).clamp(0, alpha) as u8
        };
        u32::from_le_bytes([channel(0, b), channel(1, g), channel(2, r), alpha as u8])
    }

    pub fn paint(&self, pixels: &mut [u32]) {
        for pixel in pixels {
            *pixel = self.blend(*pixel);
        }
    }
}

/// One finished rectangle, `width` pixels per row. `ink` is reused between
/// calls with the same look.
pub fn compose(
    pixels: &mut [u32],
    width: usize,
    backdrop: Backdrop,
    tint: u8,
    ink: &mut Option<Ink>,
) {
    match backdrop {
        Backdrop::Native(bg) => {
            if !ink.as_ref().is_some_and(|ink| ink.matches(bg, tint)) {
                *ink = Some(Ink::new(bg, tint));
            }
            if let Some(ink) = ink {
                ink.paint(pixels);
            }
        }
        Backdrop::Flat(bg) => {
            let mask = Mask::prepare(pixels, width, bg, tint, false, true);
            if mask.and_then(|mask| mask.apply(pixels)).is_none() {
                opaque(pixels);
            }
        }
        Backdrop::Unknown => opaque(pixels),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glass::TINTS;

    const DARK: u32 = 0x00191919;
    const LIGHT: u32 = 0x00ffffff;

    // What DWM shows for a premultiplied pixel above one uniform color.
    fn over(pixel: u32, behind: u32) -> [i32; 3] {
        let p = pixel.to_le_bytes();
        let b = behind.to_le_bytes();
        [0, 1, 2].map(|i| i32::from(p[i]) + (i32::from(b[i]) * (255 - i32::from(p[3])) + 127) / 255)
    }
    // A blended image pixel as GDI AlphaBlend stores it above a zero-alpha fill.
    fn image(color: [u8; 3], alpha: u8, bg: u32) -> u32 {
        let b = bg.to_le_bytes();
        let mix = |i: usize| {
            ((i32::from(color[i]) * i32::from(alpha)
                + i32::from(b[i]) * (255 - i32::from(alpha))
                + 127)
                / 255) as u8
        };
        u32::from_le_bytes([mix(0), mix(1), mix(2), alpha])
    }

    #[test]
    fn a_backdrop_of_the_original_color_reproduces_the_native_picture() {
        for bg in [DARK, LIGHT, 0x00202020, 0x00f3f3f3] {
            for tint in TINTS {
                let ink = Ink::new(bg, tint);
                let mut worst = 0;
                for i in 0..40_000u32 {
                    let noise = i.wrapping_mul(0x9e37_79b9);
                    let color = noise.to_le_bytes();
                    let text = noise & 0xffffff;
                    let picture = image([color[0], color[1], color[2]], color[3].max(1), bg);
                    for pixel in [text, picture] {
                        let out = ink.blend(pixel);
                        let [b, g, r, a] = out.to_le_bytes();
                        assert!(b <= a && g <= a && r <= a, "not premultiplied");
                        let (shown, native) = (over(out, bg), pixel.to_le_bytes());
                        for k in 0..3 {
                            worst = worst.max((shown[k] - i32::from(native[k])).abs());
                        }
                    }
                }
                assert!(worst <= 2, "bg {bg:06x} tint {tint}: off by {worst}");
            }
        }
    }

    #[test]
    fn background_becomes_the_material_and_solid_content_stays() {
        for (bg, text) in [(DARK, LIGHT), (LIGHT, 0)] {
            for tint in TINTS {
                let ink = Ink::new(bg, tint);
                assert_eq!(ink.blend(bg), material(bg as u8, tint));
                assert_eq!(ink.blend(text), text | 0xff000000);
                assert_eq!(ink.blend(0xff123456), 0xff123456);
                // White paper on a white pane is a picture, not a hole.
                assert_eq!(ink.blend(0xff000000 | bg), 0xff000000 | bg);
            }
        }
    }

    #[test]
    fn text_edges_follow_their_coverage_instead_of_leaving_a_halo() {
        let ink = Ink::new(LIGHT, 0);
        // Half covered black text on white: gray, but half transparent.
        let [_, _, _, alpha] = ink.blend(0x00808080).to_le_bytes();
        assert!((126..=129).contains(&alpha));
        // Above a black desktop the edge has to turn dark with it.
        assert!(over(ink.blend(0x00808080), 0)[0] <= 2);
        let ink = Ink::new(DARK, 0);
        let edge = ink.blend(0x008c8c8c);
        assert!((126..=129).contains(&edge.to_le_bytes()[3]));
        assert!(over(edge, 0)[0] < 0x8c);
    }

    #[test]
    fn the_background_is_found_below_pictures_and_kept_for_single_rows() {
        let mut folder: Vec<u32> = (0..100 * 100u32)
            .map(|i| match i % 100 {
                10..90 => 0xff010000 | (i * 7919) & 0xffffff,
                _ => DARK,
            })
            .collect();
        let known = Backdrop::default().observe(&folder, true);
        assert_eq!(known, Backdrop::Native(DARK));
        // A selected row, then a selection of everything visible.
        let row = vec![0x002d2d2d; 100 * 22];
        assert_eq!(known.observe(&row, false), known);
        folder.fill(0x00ffffff);
        assert_eq!(known.observe(&folder, false), known);
        assert_eq!(known.observe(&folder, true), Backdrop::Native(LIGHT));
        // Colors that can't be a pane never become the background.
        let blue = vec![0x00aa5500; 1000];
        assert_eq!(Backdrop::Unknown.observe(&blue, true), Backdrop::Unknown);
        assert_eq!(known.observe(&blue, true), known);
    }

    #[test]
    fn opaque_buffers_use_shapes_and_unknown_panes_stay_native() {
        let mut pixels = vec![0xff191919; 64 * 64];
        pixels[70] = 0xffeeeeee;
        let backdrop = Backdrop::Unknown.observe(&pixels, true);
        assert_eq!(backdrop, Backdrop::Flat(DARK));
        let mut ink = None;
        compose(&mut pixels, 64, backdrop, 50, &mut ink);
        assert_eq!(pixels[0], material(25, 50));
        assert_eq!(pixels[70], 0xffeeeeee);
        let mut text = vec![0x00aa5500; 100];
        text[5] = 0;
        compose(&mut text, 10, Backdrop::Unknown, 50, &mut ink);
        assert_eq!((text[0], text[5]), (0xffaa5500, 0xff000000));
        assert!(ink.is_none());
        let mut row = vec![DARK; 100];
        compose(&mut row, 10, Backdrop::Native(DARK), 50, &mut ink);
        assert!(row.iter().all(|&p| p == material(25, 50)));
        assert!(ink.is_some_and(|ink| ink.matches(DARK, 50) && !ink.matches(DARK, 20)));
    }
}
