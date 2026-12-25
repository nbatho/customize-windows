//! Only recolor the connected background. In particular a file thumbnail
//! containing the same RGB value must not turn into a hole in the window.
pub fn material(gray: u8, tint: u8) -> u32 {
    // GDI also supplies black glyphs as 0x00000000. Keep a one-step alpha
    // tag on clear glass so a subsequent scroll cannot erase those pixels.
    let a = (strength(gray, tint) * 255 / 100).max(1);
    (a << 24) | ((u32::from(gray) * a / 255) * 0x010101)
}

/// Share of a pane's own color in its glass, in percent. The dark material of
/// DWM lets a bright desktop shine through until it is a middle gray, on which
/// white names and gray dates can't be read. The dark levels start higher and
/// end at the same 80. Light panes are readable at every level.
pub fn strength(gray: u8, tint: u8) -> u32 {
    let tint = u32::from(tint.min(100));
    if gray < LIGHT { 64 + tint / 5 } else { tint }
}

// GDI leaves alpha at zero while buffered paints write 255, so a dark pane can
// carry its background with either value. White is also common inside pictures
// and paper icons. There the alpha is the only thing telling them apart.
pub fn native(pixel: u32, bg: u32) -> bool {
    if bg as u8 >= LIGHT {
        return pixel == bg;
    }
    matches!(pixel >> 24, 0 | 255) && (pixel ^ bg) & 0xffffff == 0
}
const LIGHT: u8 = 238;

/// Explorer's panes are near-black or near-white, never colored or mid-gray.
pub fn neutral(color: u32) -> bool {
    let [b, g, r, _] = color.to_le_bytes();
    b == g && g == r && ((16..=52).contains(&g) || g >= LIGHT)
}

/// `hint` is the background already confirmed on the other pane or before a
/// navigation. Pictures can cover most of a folder, so it needs a smaller share.
pub fn background(pixels: &[u32], hint: Option<u32>) -> Option<u32> {
    // Explorer uses a flat, neutral, near-black or near-white pane. Locate
    // the majority value without allocating a histogram on every event.
    // A partially transparent gray may be the previous premultiplied
    // material after a tab switch. Never use it as the new native color.
    let key = |&p: &u32| match p >> 24 {
        0 | 255 if p as u8 >= LIGHT => Some(p),
        0 | 255 => Some(p & 0xffffff),
        _ => None,
    };
    let mut candidate = None;
    let mut count = 0;
    for color in pixels.iter().step_by(13).map(key) {
        if count == 0 {
            candidate = color;
        }
        if color == candidate {
            count += 1
        } else {
            count -= 1
        }
    }
    let share = |bg: u32| {
        pixels
            .iter()
            .step_by(13)
            .filter(|&&p| native(p, bg))
            .count()
    };
    let samples = pixels.len().div_ceil(13);
    candidate
        .filter(|bg| neutral(*bg) && share(*bg) * 2 > samples)
        .or_else(|| hint.filter(|bg| share(*bg) * MIN_SHARE > samples))
}

// Thumbnails can leave only the gaps between them. The color was confirmed
// separately, so this only guards against a pane that is still loading.
const MIN_SHARE: usize = 8;

/// Repeated WinEvents often arrive without a repaint. Recognize our own last
/// output from one number, without keeping any window pixels between events.
pub fn digest(pixels: &[u32]) -> u64 {
    pixels.iter().fold(pixels.len() as u64, |sum, &pixel| {
        (sum.rotate_left(5) ^ u64::from(pixel)).wrapping_mul(0x517c_c1b7_2722_0a95)
    })
}

// Classify once, then check the mask against a fresh read of the same
// control. We never cache foreground RGB or copy it from the earlier read.
const CONTENT: u8 = 0;
const FLAT: u8 = 1;
const CONNECTED: u8 = 2;
const BLANK: u8 = 3;

const SIDE: usize = 16;

// During navigation a newly exposed strip of the GDI surface can still be
// zeroed. Making it opaque turns that strip black. Find whole blank tiles
// while ignoring individual black glyphs and thin lines.
fn blank_tiles(pixels: &[u32], width: usize) -> Vec<usize> {
    let mut tiles = Vec::new();
    if width < SIDE {
        return tiles;
    }
    for (row, line) in pixels.chunks_exact(width).enumerate().step_by(SIDE) {
        let Some(tile) = pixels.get(row * width..(row + SIDE) * width) else {
            break;
        };
        for (x, run) in line.chunks_exact(SIDE).enumerate() {
            if run[0] == 0
                && tile
                    .chunks_exact(width)
                    .all(|line| line[x * SIDE..(x + 1) * SIDE].iter().all(|&p| p == 0))
            {
                tiles.push(row * width + x * SIDE);
            }
        }
    }
    tiles
}

// Tiles sit on a fixed grid. Follow the zeroed area up to its real edge, or
// the remainder would become a black outline.
fn mark_blank(pixels: &[u32], classes: &mut [u8], width: usize) -> bool {
    let mut stack = Vec::new();
    for tile in blank_tiles(pixels, width) {
        for y in 0..SIDE {
            let start = tile + y * width;
            classes[start..start + SIDE].fill(BLANK);
            stack.extend(start..start + SIDE);
        }
    }
    let found = !stack.is_empty();
    while let Some(i) = stack.pop() {
        let x = i % width;
        for next in [
            (x > 0).then(|| i - 1),
            (x + 1 < width).then_some(i + 1),
            i.checked_sub(width),
            (i + width < pixels.len()).then_some(i + width),
        ]
        .into_iter()
        .flatten()
        {
            if pixels[next] == 0 && classes[next] != BLANK {
                classes[next] = BLANK;
                stack.push(next);
            }
        }
    }
    found
}

pub struct Mask {
    classes: Vec<u8>,
    width: usize,
    bg: u32,
    previous: Option<u32>,
    fill: u32,
    settled: bool,
    pub sample: usize,
    pub unchanged: bool,
    /// Zeroed areas were left clear. Look again, then pass `settled`.
    pub blank: bool,
}

/// Half-open bounds of the pixels that changed: left, top, right, bottom.
pub type Area = [usize; 4];

impl Mask {
    /// `settled` accepts areas that stay black across the caller's retries as
    /// content, such as a dark thumbnail, instead of a strip still to be drawn.
    pub fn prepare(
        pixels: &[u32],
        width: usize,
        bg: u32,
        tint: u8,
        marked: bool,
        settled: bool,
    ) -> Option<Self> {
        if width == 0 || pixels.len() % width != 0 || pixels.is_empty() {
            return None;
        }
        let fill = material(bg as u8, tint);
        let previous = marked.then_some(fill);
        let mut classes: Vec<u8> = pixels
            .iter()
            .map(|&p| {
                if native(p, bg) || Some(p) == previous {
                    FLAT
                } else {
                    CONTENT
                }
            })
            .collect();
        let blank = !settled && mark_blank(pixels, &mut classes, width);
        let count = connect(&mut classes, width);
        if count * MIN_SHARE <= pixels.len() {
            return None;
        }
        let start = pixels.len() * 3 / 4;
        let sample = (start..pixels.len())
            .chain(0..start)
            .find(|&i| classes[i] == CONNECTED)?;
        let mut mask = Self {
            classes,
            width,
            bg,
            previous,
            fill,
            settled,
            sample,
            unchanged: false,
            blank,
        };
        mask.unchanged = marked
            && pixels
                .iter()
                .zip(&mask.classes)
                .all(|(&p, &c)| mask.output(p, c) == p);
        Some(mask)
    }

    fn output(&self, pixel: u32, class: u8) -> u32 {
        match class {
            CONNECTED => self.fill,
            FLAT => self.bg | 0xff000000,
            BLANK => 0,
            _ => pixel | 0xff000000,
        }
    }

    /// Discard this scratch DIB if a scroll, selection or navigation changed
    /// the foreground silhouette while we were finding the connected regions.
    /// The caller only writes the returned area back to the window.
    pub fn apply(&self, pixels: &mut [u32]) -> Option<Area> {
        if pixels.len() != self.classes.len()
            || (!self.settled
                && blank_tiles(pixels, self.width)
                    .into_iter()
                    .any(|tile| self.classes[tile] != BLANK))
        {
            return None;
        }
        let mut area: Option<Area> = None;
        let rows = pixels
            .chunks_exact_mut(self.width)
            .zip(self.classes.chunks_exact(self.width));
        for (y, (line, classes)) in rows.enumerate() {
            let (mut first, mut last) = (self.width, 0);
            for (x, (pixel, &class)) in line.iter_mut().zip(classes).enumerate() {
                let flat = native(*pixel, self.bg) || Some(*pixel) == self.previous;
                let same = match class {
                    BLANK => *pixel == 0,
                    CONTENT => !flat,
                    _ => flat,
                };
                if !same {
                    return None;
                }
                let output = self.output(*pixel, class);
                if output != *pixel {
                    *pixel = output;
                    first = first.min(x);
                    last = x + 1;
                }
            }
            if last > 0 {
                let [left, top, right, _] = area.unwrap_or([first, y, last, y]);
                area = Some([left.min(first), top, right.max(last), y + 1]);
            }
        }
        Some(area.unwrap_or_default())
    }
}

// Scanline fill from the outer edges. A byte per pixel doubles as the
// visited flag and the classification for the final validation pass.
fn connect(classes: &mut [u8], width: usize) -> usize {
    let height = classes.len() / width;
    let mut seeds = Vec::with_capacity(2 * height);
    for y in 0..height {
        let row = y * width;
        seeds.push(row);
        seeds.push(row + width - 1);
    }
    let mut changed = 0;
    while let Some(pos) = seeds.pop() {
        if classes[pos] != FLAT {
            continue;
        }
        let y = pos / width;
        let row = y * width;
        let mut left = pos;
        while left > row && classes[left - 1] == FLAT {
            left -= 1
        }
        let mut right = pos;
        while right + 1 < row + width && classes[right + 1] == FLAT {
            right += 1
        }
        if right - left < 3 && (left == row || right + 1 == row + width) {
            continue;
        }
        classes[left..=right].fill(CONNECTED);
        changed += right - left + 1;
        for adjacent in [y.checked_sub(1), (y + 1 < height).then_some(y + 1)]
            .into_iter()
            .flatten()
        {
            let mut in_run = false;
            for x in left - row..=right - row {
                let index = adjacent * width + x;
                let eligible = classes[index] == FLAT;
                if eligible && !in_run {
                    seeds.push(index)
                }
                in_run = eligible;
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn never_reuse_tinted_gray_or_black_out_unfinished_tiles() {
        let bg = 0x00202020;
        assert_eq!(background(&[material(32, 65); 400], None), None);
        let mut pixels = vec![bg; 64 * 64];
        pixels[..16 * 64].fill(0x00778899);
        let mask = Mask::prepare(&pixels, 64, bg, 50, false, false).unwrap();
        pixels[..16 * 64].fill(0);
        assert!(mask.apply(&mut pixels).is_none());
        // The strip stays clear while the rest of the pane becomes glass.
        let mask = Mask::prepare(&pixels, 64, bg, 50, false, false).unwrap();
        assert!(mask.blank);
        assert_eq!(mask.apply(&mut pixels), Some([0, 16, 64, 64]));
        assert!(pixels[..16 * 64].iter().all(|&p| p == 0));
        assert!(pixels[16 * 64..].iter().all(|&p| p == material(32, 50)));
        pixels.fill(bg);
        pixels[..64].fill(0);
        let mask = Mask::prepare(&pixels, 64, bg, 50, false, false).unwrap();
        assert!(mask.apply(&mut pixels).is_some());
        assert_eq!(&pixels[..64], &[0xff000000; 64]);
    }
    #[test]
    fn partial_scroll_is_idempotent_and_uses_the_latest_foreground() {
        for bg in [0x00191919, 0x00ffffff] {
            for tint in crate::glass::TINTS {
                let fill = material(bg as u8, tint);
                let mut pixels = vec![fill; 200];
                pixels[25] = 0xffaabbcc;
                let painted = digest(&pixels);
                pixels[100..].fill(bg);
                pixels[123] = 0x00112233;
                assert_ne!(digest(&pixels), painted);
                let plan = Mask::prepare(&pixels, 20, bg, tint, true, false).unwrap();
                assert!(!plan.unchanged);
                pixels[123] = 0x00334455;
                // Only the exposed half goes back to the window.
                assert_eq!(plan.apply(&mut pixels), Some([0, 5, 20, 10]));
                assert_eq!(pixels[123], 0xff334455);
                assert_eq!(pixels[25], 0xffaabbcc);
                assert_eq!(pixels[124], fill);
                assert!(
                    Mask::prepare(&pixels, 20, bg, tint, true, false)
                        .unwrap()
                        .unchanged
                );
            }
        }
    }

    #[test]
    fn never_commit_a_stale_mask_or_reuse_it_after_a_resize() {
        let bg = 0x00191919;
        let mut pixels = vec![bg; 100];
        pixels[35] = 0x00335566;
        let plan = Mask::prepare(&pixels, 10, bg, 50, false, false).unwrap();
        assert!(plan.apply(&mut pixels[..90]).is_none());
        pixels.swap(35, 36);
        assert!(plan.apply(&mut pixels).is_none());
        assert!(Mask::prepare(&pixels, 11, bg, 50, true, false).is_none());
    }
    #[test]
    fn clear_glass_keeps_black_glyphs_during_partial_redraw() {
        for bg in [0x00191919, 0x00ffffff] {
            let fill = material(bg as u8, 0);
            assert_eq!(fill >> 24, if bg == 0x00ffffff { 1 } else { 163 });
            let mut pixels = vec![fill; 100];
            pixels[50..].fill(bg);
            pixels[48..52].fill(0);
            let mask = Mask::prepare(&pixels, 10, bg, 0, true, false).unwrap();
            assert!(mask.apply(&mut pixels).is_some());
            assert_eq!(&pixels[48..52], &[0xff000000; 4]);
            assert_eq!(pixels[56], fill);
        }
    }

    #[test]
    fn dark_and_light_panes_stay_readable_on_any_desktop() {
        let light = |v: f64| {
            let v = v / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        let contrast = |a: f64, b: f64| {
            let (a, b) = (light(a) + 0.05, light(b) + 0.05);
            (a / b).max(b / a)
        };
        // What DWM shows below clear glass on a black and a white desktop,
        // measured on 26300.9974 in GL-15 and with the painter before it.
        for (bg, name, second, least, desktops) in [
            (25.0, 255.0, 160.0, 4.5, [53.0, 145.0]),
            (255.0, 0.0, 109.0, 3.0, [135.0, 227.0]),
        ] {
            for tint in crate::glass::TINTS {
                let own = f64::from(strength(bg as u8, tint)) / 100.0;
                assert!(own <= 0.8);
                for below in desktops {
                    let glass = bg * own + below * (1.0 - own);
                    // Gray text keeps its coverage, see glass_ink.
                    let cover: f64 = (second - bg) / (name - bg);
                    let gray = glass * (1.0 - cover) + name * cover;
                    assert!(contrast(name, glass) >= 4.5, "{bg} {tint} {below}");
                    let found = contrast(gray, glass);
                    assert!(found >= least, "{bg} {tint} {below}: {found:.2}");
                }
            }
        }
    }

    #[test]
    fn material_opacity_is_limited_to_flat_pixels() {
        for tint in crate::glass::TINTS {
            let fill = material(255, tint);
            let alpha = (u32::from(tint) * 255 / 100).max(1) as u8;
            assert_eq!(fill.to_le_bytes(), [alpha; 4]);
            let mut pixels = vec![0x00ffffff; 100];
            pixels[15] = 0x00123456;
            pixels[86] = 0x00202020;
            // The two foreground pixels and the three-pixel strip
            // against the right edge are deliberately kept opaque.
            let mask = Mask::prepare(&pixels, 10, 0x00ffffff, tint, false, false).unwrap();
            assert!(mask.apply(&mut pixels).is_some());
            assert_eq!(pixels.iter().filter(|&&p| p == fill).count(), 95);
            assert_eq!(&pixels[87..90], &[0xffffffff; 3]);
            assert_eq!(pixels[14], fill);
            assert_eq!(pixels[15], 0xff123456);
            assert_eq!(pixels[86], 0xff202020);
        }
    }

    #[test]
    fn preserve_foreground_and_matching_icon_interiors() {
        let mut image = vec![0x00191919; 400];
        for y in 4..10 {
            for x in 5..11 {
                image[y * 20 + x] = 0xffaaaabb;
            }
        }
        image[126] = 0x00191919;
        let bg = background(&image, None).unwrap();
        let mask = Mask::prepare(&image, 20, bg, 50, false, false).unwrap();
        assert!(mask.apply(&mut image).is_some());
        assert_eq!(
            image.iter().filter(|&&p| p == material(25, 50)).count(),
            364
        );
        assert_eq!(image[126], 0xff191919);
        assert_eq!(image[85], 0xffaaaabb);
        assert_eq!(image[0], material(25, 50));
        assert!(background(&[0xff112233; 400], None).is_none());
    }

    #[test]
    fn dark_panes_accept_both_native_alphas_without_opaque_patches() {
        // GDI on top, a buffered paint of the same color below.
        let mut pixels = vec![0x00191919; 64 * 64];
        pixels[..16 * 64].fill(0xff191919);
        let bg = background(&pixels, None).unwrap();
        assert_eq!(bg, 0x00191919);
        let mask = Mask::prepare(&pixels, 64, bg, 50, false, false).unwrap();
        assert!(mask.apply(&mut pixels).is_some());
        assert!(pixels.iter().all(|&p| p == material(25, 50)));
    }

    #[test]
    fn opaque_white_pictures_on_a_light_pane_stay_opaque() {
        let mut pixels = vec![0x00ffffff; 64 * 64];
        for y in 10..40 {
            pixels[y * 64 + 10..y * 64 + 40].fill(0xffffffff);
        }
        let bg = background(&pixels, None).unwrap();
        let mask = Mask::prepare(&pixels, 64, bg, 0, false, false).unwrap();
        assert!(mask.apply(&mut pixels).is_some());
        assert_eq!(pixels.iter().filter(|&&p| p == 0xffffffff).count(), 900);
        assert_eq!(pixels[0], material(255, 0));
    }

    #[test]
    fn a_black_thumbnail_delays_only_its_own_area_and_ends_up_solid() {
        let bg = 0x00191919;
        let fill = material(25, 50);
        // Deliberately off the tile grid, including the edges of the picture.
        let picture = |i: usize| (37..91).contains(&(i / 128)) && (41..99).contains(&(i % 128));
        let mut pixels: Vec<u32> = (0..128 * 128)
            .map(|i| if picture(i) { 0 } else { bg })
            .collect();
        let first = Mask::prepare(&pixels, 128, bg, 50, false, false).unwrap();
        assert!(first.blank);
        assert!(first.apply(&mut pixels).is_some());
        for (i, &p) in pixels.iter().enumerate() {
            assert_eq!(p, if picture(i) { 0 } else { fill });
        }
        // Nothing arrived for that area across the retries, so it is content.
        let last = Mask::prepare(&pixels, 128, bg, 50, true, true).unwrap();
        assert!(!last.blank);
        assert_eq!(last.apply(&mut pixels), Some([41, 37, 99, 91]));
        for (i, &p) in pixels.iter().enumerate() {
            assert_eq!(p, if picture(i) { 0xff000000 } else { fill });
        }
        let next = Mask::prepare(&pixels, 128, bg, 50, true, false).unwrap();
        assert!(next.unchanged && !next.blank);
    }

    #[test]
    fn picture_folders_reuse_a_confirmed_background_but_never_guess_one() {
        let bg = 0x00191919;
        let mut pixels: Vec<u32> = (0..100 * 100u32)
            .map(|i| match i % 100 {
                20..80 => 0xff010000 | (i * 7919) & 0xffffff,
                _ => bg,
            })
            .collect();
        assert_eq!(background(&pixels, None), None);
        assert_eq!(background(&pixels, Some(bg)), Some(bg));
        assert_eq!(background(&pixels, Some(0x00202020)), None);
        let mask = Mask::prepare(&pixels, 100, bg, 50, false, false).unwrap();
        assert!(mask.apply(&mut pixels).is_some());
        assert_eq!(pixels[0], material(25, 50));
    }
}
