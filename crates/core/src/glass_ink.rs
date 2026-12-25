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
        if self != Self::Unknown && !whole {
            return self;
        }
        let samples = pixels.len().div_ceil(STEP);
        let count = |test: &dyn Fn(u32) -> bool| {
            let sample = pixels.iter().step_by(STEP);
            sample.filter(|&&p| test(p)).count()
        };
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
        let same = count(&|p| p == candidate);
        let native = neutral(candidate) && same * 2 > clear && same * 50 >= samples;
        // Pictures or a selection can hide most of the known color. After a
        // change of the theme, text can have the color the pane had before.
        let keeps = |old: usize, new: usize| old * 50 >= samples && new <= old * 5;
        let same_color = |a: u32, b: u32| (a ^ b) & 0xffffff == 0;
        match self {
            Self::Native(bg) => {
                let new = if native && candidate != bg { same } else { 0 };
                if keeps(count(&|p| p == bg), new) {
                    return self;
                }
            }
            Self::Flat(bg) => {
                let old = count(&|p| same_color(p, bg));
                let new = if native {
                    Some(candidate)
                } else {
                    background(pixels, None)
                };
                let new = new.filter(|&new| !same_color(new, bg));
                if keeps(old, new.map_or(0, |new| count(&|p| same_color(p, new)))) {
                    return self;
                }
            }
            Self::Unknown => {}
        }
        if native {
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

/// Treats a part of the pane like GDI output. Column headers and the divider
/// between two panes are drawn as opaque images, but never contain a picture
/// that has to stay solid. `columns` and `rows` are half-open.
pub fn clear_alpha(pixels: &mut [u32], width: usize, columns: [usize; 2], rows: [usize; 2]) {
    let [left, right] = columns.map(|x| x.min(width));
    if width == 0 || left >= right {
        return;
    }
    for row in pixels.chunks_exact_mut(width).take(rows[1]).skip(rows[0]) {
        for pixel in &mut row[left..right] {
            *pixel &= 0xffffff;
        }
    }
}

/// Height of the column headers of a file list, zero in the other views. The
/// headers are the only opaque content in the top left corner. Files keep a
/// distance from both edges. `pixels` has to start at that corner.
pub fn header_rows(pixels: &[u32], width: usize) -> usize {
    let opaque = |row: &[u32]| {
        let start = row.iter().take(EDGE).position(|p| p >> 24 == 255);
        start.is_some_and(|x| {
            row.len() >= x + CELL && row[x..x + CELL].iter().all(|p| p >> 24 == 255)
        })
    };
    if width == 0 {
        return 0;
    }
    let mut rows = pixels.chunks_exact(width).map(opaque);
    let Some(top) = rows.by_ref().take(EDGE).position(|found| found) else {
        return 0;
    };
    let height = top + 1 + rows.take(HIGHEST).take_while(|&found| found).count();
    if height < HIGHEST { height } else { 0 }
}

const EDGE: usize = 4;
// Shorter than the space in front of the first name.
const CELL: usize = 12;
// Twice the height at 300% scale. Anything higher isn't a header.
const HIGHEST: usize = 200;

/// Precomputed for one background and tint.
pub struct Ink {
    bg: u32,
    tint: u8,
    fill: u32,
    // Smallest coverage that can turn the background into a given channel.
    cover: [[u8; 256]; 3],
    // The row being painted, as the control drew it.
    line: Vec<u32>,
}

// ClearType spreads one stem over about this many pixels to each side.
const SPREAD: usize = 2;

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
            line: Vec::new(),
        }
    }

    pub fn matches(&self, bg: u32, tint: u8) -> bool {
        self.bg == bg & 0xffffff && self.tint == tint
    }

    /// Replaces the share of the background in one pixel with the material.
    pub fn blend(&self, pixel: u32) -> u32 {
        self.blend_on(pixel, 0)
    }

    /// `below` is the coverage of a selection or picture that GDI text was
    /// drawn on. GDI resets it to zero wherever a glyph touches it.
    fn blend_on(&self, pixel: u32, below: u8) -> u32 {
        if pixel == self.bg {
            return self.fill;
        }
        let [b, g, r, a] = pixel.to_le_bytes();
        let coverage = if a == 0 {
            self.cover[0][usize::from(b)]
                .max(self.cover[1][usize::from(g)])
                .max(self.cover[2][usize::from(r)])
                .max(below)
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

    /// ClearType covers red, green and blue separately. A window has a single
    /// alpha per pixel, so without this every stem keeps colored edges that
    /// only disappear on the original background. Gives the pixel the hue of
    /// its surroundings and keeps its strength. Evenly colored areas and gray
    /// antialiasing don't change.
    fn even(&self, line: &[u32], x: usize) -> u32 {
        let bg = self.bg.to_le_bytes();
        let distance = |pixel: u32| {
            let p = pixel.to_le_bytes();
            [0, 1, 2].map(|i| i32::from(p[i]) - i32::from(bg[i]))
        };
        let own = distance(line[x]);
        if own[0] == own[1] && own[1] == own[2] {
            return line[x];
        }
        let mut around = [0; 3];
        let end = (x + SPREAD + 1).min(line.len());
        for &pixel in line[x.saturating_sub(SPREAD)..end]
            .iter()
            .filter(|&&p| p >> 24 == 0)
        {
            let d = distance(pixel);
            for i in 0..3 {
                around[i] += d[i];
            }
        }
        let same_side = around.iter().all(|&d| d >= 0) || around.iter().all(|&d| d <= 0);
        let total: i32 = around.iter().sum();
        if !same_side || total == 0 {
            return line[x];
        }
        let strength: i32 = own.iter().sum();
        let channel = |i: usize| {
            let d = (around[i] * strength * 2 + total.abs()) / (total * 2);
            (i32::from(bg[i]) + d).clamp(0, 255) as u8
        };
        u32::from_le_bytes([channel(0), channel(1), channel(2), 0])
    }

    /// Finishes whole rows, `width` pixels each.
    pub fn paint(&mut self, pixels: &mut [u32], width: usize) {
        let mut line = std::mem::take(&mut self.line);
        for row in pixels.chunks_mut(width.max(1)) {
            line.clear();
            line.extend_from_slice(row);
            let mut x = 0;
            while x < line.len() {
                if line[x] >> 24 != 0 || line[x] == self.bg {
                    row[x] = self.blend(line[x]);
                    x += 1;
                    continue;
                }
                // One run of GDI output, with whatever it is standing on.
                let start = x;
                while x < line.len() && line[x] >> 24 == 0 && line[x] != self.bg {
                    x += 1;
                }
                let left = start.checked_sub(1).map_or(0, |i| line[i] >> 24);
                let right = line.get(x).map_or(0, |p| p >> 24);
                let below = left.min(right) as u8;
                for i in start..x {
                    row[i] = if below == 255 {
                        line[i] | 0xff000000
                    } else {
                        self.blend_on(self.even(&line, i), below)
                    };
                }
            }
        }
        self.line = line;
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
        Backdrop::Unknown => opaque(pixels),
        Backdrop::Flat(bg) => {
            let mask = Mask::prepare(pixels, width, bg, tint, false, true);
            if mask.and_then(|mask| mask.apply(pixels)).is_none() {
                opaque(pixels);
            }
        }
        Backdrop::Native(bg) => {
            if !ink.as_ref().is_some_and(|ink| ink.matches(bg, tint)) {
                *ink = Some(Ink::new(bg, tint));
            }
            if let Some(ink) = ink {
                ink.paint(pixels, width);
            }
        }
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
        // The dark glass below the other half is never completely clear.
        let ink = Ink::new(DARK, 0);
        let edge = ink.blend(0x008c8c8c);
        let half = 128 + (material(25, 0) >> 24) / 2;
        assert!(edge.to_le_bytes()[3].abs_diff(half as u8) <= 2);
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
    fn white_text_after_a_change_to_dark_is_not_the_old_white_background() {
        // Every fifth to thirtieth pixel is text in the color of the old pane.
        for (alpha, every) in [(0, 30), (0, 12), (0, 7), (0xff000000, 12), (0xff000000, 7)] {
            let pane = |bg: u32, text: u32| -> Vec<u32> {
                (0..100 * 100)
                    .map(|i| alpha | if i % every == 0 { text } else { bg })
                    .collect()
            };
            let light = Backdrop::Unknown.observe(&pane(LIGHT, 0), true);
            let dark = light.observe(&pane(DARK, LIGHT), true);
            let color = |backdrop| match backdrop {
                Backdrop::Native(bg) | Backdrop::Flat(bg) => bg & 0xffffff,
                Backdrop::Unknown => 1,
            };
            assert_eq!((color(light), color(dark)), (LIGHT, DARK), "{every}");
            // And back, although black isn't a color of any pane.
            assert_eq!(color(dark.observe(&pane(LIGHT, 0), true)), LIGHT);
        }
        // Selecting everything leaves the gaps around the rows.
        let rows: Vec<u32> = (0..100 * 100)
            .map(|i| if i % 100 < 80 { 0x002d2d2d } else { DARK })
            .collect();
        let known = Backdrop::Native(DARK);
        assert_eq!(known.observe(&rows, true), known);
        // White documents on a dark pane are pictures, not a new background.
        let papers: Vec<u32> = (0..100 * 100)
            .map(|i| if i % 100 < 92 { 0xffffffff } else { DARK })
            .collect();
        assert_eq!(known.observe(&papers, true), known);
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

    // "N" of a column header, read from a screenshot of a real folder window.
    const CLEARTYPE: [[u8; 3]; 8] = [
        [255, 255, 219],
        [172, 139, 163],
        [159, 178, 212],
        [212, 243, 255],
        [255, 238, 224],
        [212, 194, 181],
        [102, 164, 209],
        [249, 252, 213],
    ];

    fn row(alpha: u32) -> Vec<u32> {
        let text = CLEARTYPE.map(|[r, g, b]| u32::from_le_bytes([b, g, r, 0]) | alpha << 24);
        let edge = [LIGHT | alpha << 24; 8];
        [&edge[..], &text, &edge].concat()
    }

    // Largest difference between two channels, relative to the background.
    fn fringe(row: &[u32], behind: u32) -> i32 {
        row.iter()
            .map(|&p| {
                let c = over(p, behind);
                c.iter().max().unwrap() - c.iter().min().unwrap()
            })
            .max()
            .unwrap()
    }

    #[test]
    fn cleartype_loses_its_colored_edges_and_keeps_its_weight() {
        let mut ink = Ink::new(LIGHT, 0);
        let behind = 0x00878787;
        let before: Vec<u32> = row(0).iter().map(|&p| ink.blend(p)).collect();
        let mut after = row(0);
        ink.paint(&mut after, 24);
        let (old, new) = (fringe(&before, behind), fringe(&after, behind));
        // The text itself is slightly blue, so some difference has to stay.
        assert!(new * 2 < old, "fringe {old} -> {new}");
        // Never brighter than the glass around it: that is what a halo is.
        let glass = over(after[0], behind)[0];
        assert!(
            after
                .iter()
                .all(|&p| over(p, behind).iter().all(|&c| c <= glass + 1))
        );
        // On its original background the row is as dark as it was.
        let sum = |row: &[u32]| row.iter().flat_map(|&p| over(p, LIGHT)).sum::<i32>();
        assert!((sum(&before) - sum(&after)).abs() <= row(0).len() as i32 * 3);
    }

    #[test]
    fn gray_edges_and_even_colors_are_not_touched_by_the_filter() {
        for bg in [DARK, LIGHT] {
            let mut ink = Ink::new(bg, 20);
            let mut pixels = vec![bg; 32];
            pixels[3..6].copy_from_slice(&[0x00909090, 0x00555555, 0x00c0c0c0]);
            pixels[12..24].fill(0x00cce8ff);
            let expected: Vec<u32> = pixels.iter().map(|&p| ink.blend(p)).collect();
            ink.paint(&mut pixels, 32);
            assert_eq!(pixels, expected);
        }
    }

    #[test]
    fn text_on_a_selection_does_not_punch_holes_into_it() {
        let mut ink = Ink::new(LIGHT, 0);
        for alpha in [255, 128] {
            let selected = image([255, 200, 120], alpha, LIGHT);
            let mut pixels = vec![selected; 16];
            pixels[5..8].copy_from_slice(&[0x00a0b4c8, 0x00101010, 0x00c0d0e0]);
            ink.paint(&mut pixels, 16);
            assert!(
                pixels.iter().all(|p| p >> 24 >= u32::from(alpha)),
                "{alpha}"
            );
        }
        // Only touching an icon on one side is ordinary text.
        let mut pixels = vec![LIGHT; 16];
        pixels[..4].fill(0xff336699);
        pixels[4..6].fill(0x00c0c0c0);
        ink.paint(&mut pixels, 16);
        assert!(pixels[4] >> 24 < 80);
    }

    #[test]
    fn opaque_headers_become_glass_while_pictures_below_stay_solid() {
        // Four columns of free space, then cells up to half of the width.
        let mut pixels = vec![LIGHT; 48 * 60];
        for y in 0..20 {
            let line = &mut pixels[y * 48..][..24];
            line.copy_from_slice(&[[0xffffffff; 14].as_slice(), &row(255)[8..18]].concat());
        }
        for y in 30..46 {
            pixels[y * 48 + 6..][..16].fill(0xffffffff);
        }
        let known = Backdrop::Unknown.observe(&pixels, true);
        assert_eq!(known, Backdrop::Native(LIGHT));
        assert_eq!(header_rows(&pixels, 48), 20);
        clear_alpha(&mut pixels, 48, [0, 48], [0, 20]);
        let mut ink = None;
        compose(&mut pixels, 48, known, 0, &mut ink);
        assert_eq!(pixels[0], material(255, 0));
        assert_eq!(pixels[0], pixels[40]);
        assert!(pixels[14..24].iter().any(|p| p >> 24 > 80));
        assert!(pixels[..20 * 48].iter().all(|p| p >> 24 < 255));
        assert_eq!(pixels[30 * 48 + 10], 0xffffffff);
    }

    #[test]
    fn only_the_top_left_corner_counts_as_a_header() {
        // A picture folder scrolled so that a thumbnail crosses the top edge.
        let mut pixels = vec![LIGHT; 64 * 250];
        for y in 0..40 {
            pixels[y * 64 + 10..][..40].fill(0xffffffff);
        }
        assert_eq!(header_rows(&pixels, 64), 0);
        // A pane without any alpha isn't one tall header.
        pixels.fill(0xffffffff);
        assert_eq!(header_rows(&pixels, 64), 0);
        pixels.truncate(64 * 24);
        assert_eq!(header_rows(&pixels, 64), 24);
        assert_eq!(header_rows(&pixels[..8], 8), 0);
        assert_eq!(header_rows(&[], 0), 0);
        clear_alpha(&mut pixels, 64, [60, 90], [20, 90]);
        assert_eq!(pixels.iter().filter(|p| **p == LIGHT).count(), 4 * 4);
    }
}
