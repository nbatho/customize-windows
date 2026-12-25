//! Only recolor the connected background. In particular a file thumbnail
//! containing the same RGB value must not turn into a hole in the window.
pub fn material(gray: u8, tint: u8) -> u32 {
    let a = u32::from(tint.min(100)) * 255 / 100;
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
    let [b, g, r, _] = candidate.to_le_bytes();
    if b != g || g != r || !(16..=52).contains(&g) && g < 238 {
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

// Scanline fill from the outer edges. Foreground, selections, outlines and
// enclosed islands stay untouched. Returns how many background pixels changed.
pub fn mask(
    pixels: &mut [u32],
    width: usize,
    bg: u32,
    mut paint: impl FnMut(usize, usize) -> u32,
) -> usize {
    if width == 0 || pixels.len() % width != 0 || pixels.is_empty() {
        return 0;
    }
    let height = pixels.len() / width;
    let mut seeds = Vec::new();
    for y in 0..height {
        let row = y * width;
        seeds.push(row);
        seeds.push(row + width - 1);
    }
    let mut changed = 0;
    // Use a separate bitmap because the rendered color can equal the source.
    let mut visited = vec![false; pixels.len()];
    while let Some(pos) = seeds.pop() {
        if visited[pos] || pixels[pos] != bg {
            continue;
        }
        let y = pos / width;
        let row = y * width;
        let mut left = pos;
        while left > row && pixels[left - 1] == bg && !visited[left - 1] {
            left -= 1
        }
        let mut right = pos;
        while right + 1 < row + width && pixels[right + 1] == bg && !visited[right + 1] {
            right += 1
        }
        if right - left < 3 && (left == row || right + 1 == row + width) {
            continue;
        }
        for i in left..=right {
            visited[i] = true;
            pixels[i] = paint(i - row, y);
            changed += 1;
        }
        for adjacent in [y.checked_sub(1), (y + 1 < height).then_some(y + 1)]
            .into_iter()
            .flatten()
        {
            let mut in_run = false;
            for x in left - row..=right - row {
                let index = adjacent * width + x;
                let eligible = !visited[index] && pixels[index] == bg;
                if eligible && !in_run {
                    seeds.push(index)
                }
                in_run = eligible;
            }
        }
    }
    for (dst, seen) in pixels.iter_mut().zip(visited) {
        if !seen {
            *dst |= 0xff000000
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn material_opacity_is_limited_to_flat_pixels() {
        for tint in crate::glass::TINTS {
            let fill = material(255, tint);
            let alpha = (u32::from(tint) * 255 / 100) as u8;
            assert_eq!(fill.to_le_bytes(), [alpha; 4]);
            let mut pixels = vec![0x00ffffff; 100];
            pixels[15] = 0x00123456;
            pixels[86] = 0x00202020;
            // The two foreground pixels and the three-pixel strip
            // against the right edge are deliberately kept opaque.
            assert_eq!(mask(&mut pixels, 10, 0x00ffffff, |_, _| fill), 95);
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
        assert_eq!(mask(&mut image, 20, bg, |_, _| 0x800c0c0c), 364);
        assert_eq!(image[126], 0xff191919);
        assert_eq!(image[85], 0xffaaaabb);
        assert_eq!(image[0], 0x800c0c0c);
        assert!(background(&[0xff112233; 400]).is_none());
    }
}
