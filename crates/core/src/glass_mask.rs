//! Only recolor the connected background. In particular a file thumbnail
//! containing the same RGB value must not turn into a hole in the window.
pub fn material(gray: u8, tint: u8) -> u32 {
    // GDI also supplies black glyphs as 0x00000000. Keep a one-step alpha
    // tag on clear glass so a subsequent scroll cannot erase those pixels.
    let a = (u32::from(tint.min(100)) * 255 / 100).max(1);
    (a << 24) | ((u32::from(gray) * a / 255) * 0x010101)
}

pub fn background(pixels: &[u32]) -> Option<u32> {
    // Explorer uses a flat, neutral, near-black or near-white pane. Locate
    // the majority value without allocating a histogram on every event.
    let mut candidate = 0;
    let mut count = 0;
    for &pixel in pixels.iter().step_by(13) {
        if count == 0 {
            candidate = pixel;
        }
        if pixel == candidate {
            count += 1
        } else {
            count -= 1
        }
    }
    let [b, g, r, a] = candidate.to_le_bytes();
    // A partially transparent gray may be the previous premultiplied
    // material after a tab switch. Never use it as the new native color.
    if !matches!(a, 0 | 255) || b != g || g != r || !(16..=52).contains(&g) && g < 238 {
        return None;
    }
    (pixels
        .iter()
        .step_by(13)
        .filter(|&&p| p == candidate)
        .count()
        * 2
        > pixels.len().div_ceil(13))
    .then_some(candidate)
}

// Classify once, then check the mask against a fresh read of the same
// control. We never cache foreground RGB or copy it from the earlier read.
const CONTENT: u8 = 0;
const FLAT: u8 = 1;
const CONNECTED: u8 = 2;

// During navigation a newly exposed strip of the GDI surface can still be
// zeroed. Making it opaque turns that strip black. Reject a whole blank tile
// while retaining individual black glyphs and thin lines.
fn blank_tile(pixels: &[u32], width: usize) -> bool {
    const SIDE: usize = 16;
    if width < SIDE {
        return false;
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
                return true;
            }
        }
    }
    false
}

/// Repeated WinEvents often arrive without a repaint. Only take this fast
/// path on a marked pane with a known material and no native background left.
pub fn intact(pixels: &[u32], bg: u32, fill: u32) -> bool {
    let mut painted = 0;
    for &pixel in pixels {
        if pixel == fill {
            painted += 1;
        } else if pixel >> 24 != 255 || pixel == bg {
            return false;
        }
    }
    painted > pixels.len() / 3
}

pub struct Mask {
    classes: Vec<u8>,
    width: usize,
    bg: u32,
    previous: Option<u32>,
    fill: u32,
    pub sample: usize,
    pub unchanged: bool,
}

impl Mask {
    pub fn prepare(pixels: &[u32], width: usize, bg: u32, tint: u8, marked: bool) -> Option<Self> {
        if width == 0 || pixels.len() % width != 0 || pixels.is_empty() || blank_tile(pixels, width)
        {
            return None;
        }
        let fill = material(bg as u8, tint);
        let previous = marked.then_some(fill);
        let mut classes: Vec<u8> = pixels
            .iter()
            .map(|&p| {
                if p == bg || Some(p) == previous {
                    FLAT
                } else {
                    CONTENT
                }
            })
            .collect();
        let count = connect(&mut classes, width);
        if count <= pixels.len() / 3 {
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
            sample,
            unchanged: false,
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
            _ => pixel | 0xff000000,
        }
    }

    /// Discard this scratch DIB if a scroll, selection or navigation changed
    /// the foreground silhouette while we were finding the connected regions.
    pub fn apply(&self, pixels: &mut [u32]) -> bool {
        if pixels.len() != self.classes.len() || blank_tile(pixels, self.width) {
            return false;
        }
        for (pixel, &class) in pixels.iter_mut().zip(&self.classes) {
            let flat = *pixel == self.bg || Some(*pixel) == self.previous;
            if flat != (class != CONTENT) {
                return false;
            }
            *pixel = self.output(*pixel, class);
        }
        true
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
        assert_eq!(background(&[material(32, 65); 400]), None);
        let mut pixels = vec![bg; 64 * 64];
        pixels[..16 * 64].fill(0x00778899);
        let mask = Mask::prepare(&pixels, 64, bg, 50, false).unwrap();
        pixels[..16 * 64].fill(0);
        assert!(!mask.apply(&mut pixels));
        assert!(Mask::prepare(&pixels, 64, bg, 50, false).is_none());
        pixels[..16 * 64].fill(bg);
        pixels[..64].fill(0);
        let mask = Mask::prepare(&pixels, 64, bg, 50, false).unwrap();
        assert!(mask.apply(&mut pixels));
        assert_eq!(&pixels[..64], &[0xff000000; 64]);
    }
    #[test]
    fn partial_scroll_is_idempotent_and_uses_the_latest_foreground() {
        for bg in [0x00191919, 0x00ffffff] {
            for tint in crate::glass::TINTS {
                let fill = material(bg as u8, tint);
                let mut pixels = vec![fill; 200];
                pixels[25] = 0xffaabbcc;
                assert!(intact(&pixels, bg, fill));
                pixels[100..].fill(bg);
                pixels[123] = 0x00112233;
                assert!(!intact(&pixels, bg, fill));
                let plan = Mask::prepare(&pixels, 20, bg, tint, true).unwrap();
                assert!(!plan.unchanged);
                pixels[123] = 0x00334455;
                assert!(plan.apply(&mut pixels));
                assert_eq!(pixels[123], 0xff334455);
                assert_eq!(pixels[25], 0xffaabbcc);
                assert_eq!(pixels[124], fill);
                assert!(intact(&pixels, bg, fill));
                assert!(
                    Mask::prepare(&pixels, 20, bg, tint, true)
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
        let plan = Mask::prepare(&pixels, 10, bg, 50, false).unwrap();
        assert!(!plan.apply(&mut pixels[..90]));
        pixels.swap(35, 36);
        assert!(!plan.apply(&mut pixels));
        assert!(Mask::prepare(&pixels, 11, bg, 50, true).is_none());
    }
    #[test]
    fn clear_glass_keeps_black_glyphs_during_partial_redraw() {
        for bg in [0x00191919, 0x00ffffff] {
            let fill = material(bg as u8, 0);
            assert_eq!(fill >> 24, 1);
            let mut pixels = vec![fill; 100];
            pixels[50..].fill(bg);
            pixels[48..52].fill(0);
            let mask = Mask::prepare(&pixels, 10, bg, 0, true).unwrap();
            assert!(mask.apply(&mut pixels));
            assert_eq!(&pixels[48..52], &[0xff000000; 4]);
            assert_eq!(pixels[56], fill);
            assert!(intact(&pixels, bg, fill));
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
            let mask = Mask::prepare(&pixels, 10, 0x00ffffff, tint, false).unwrap();
            assert!(mask.apply(&mut pixels));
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
        let bg = background(&image).unwrap();
        let mask = Mask::prepare(&image, 20, bg, 50, false).unwrap();
        assert!(mask.apply(&mut image));
        assert_eq!(
            image.iter().filter(|&&p| p == material(25, 50)).count(),
            364
        );
        assert_eq!(image[126], 0xff191919);
        assert_eq!(image[85], 0xffaaaabb);
        assert_eq!(image[0], material(25, 50));
        assert!(background(&[0xff112233; 400]).is_none());
    }
}
