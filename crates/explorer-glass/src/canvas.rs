//! Off-screen pixels for one paint. A list repaints rows of the same width all
//! the time, so the last few buffers stay with the thread.
use std::cell::RefCell;
use std::ptr::null_mut;
use windows_sys::Win32::Graphics::Gdi::*;

const KEEP: usize = 2;
// Large monitors allocate per paint instead of holding memory in Explorer.
const KEEP_BYTES: usize = 8 << 20;
const LIMIT: i64 = 40_000_000;

pub(crate) struct Canvas {
    pub dc: HDC,
    bitmap: HBITMAP,
    previous: HGDIOBJ,
    bits: *mut u32,
    width: i32,
    height: i32,
}

thread_local! {
    static SPARE: RefCell<Vec<Canvas>> = const { RefCell::new(Vec::new()) };
}

impl Canvas {
    pub fn take(width: i32, height: i32) -> Option<Self> {
        if width <= 0 || height <= 0 || i64::from(width) * i64::from(height) > LIMIT {
            return None;
        }
        let spare = SPARE.with_borrow_mut(|spare| {
            let i = spare
                .iter()
                .position(|c| c.width == width && c.height >= height)?;
            Some(spare.swap_remove(i))
        });
        spare.or_else(|| Self::create(width, height))
    }

    fn create(width: i32, height: i32) -> Option<Self> {
        // SAFETY: A bounded top-down 32-bit DIB on a private DC. Each partial
        // failure releases what was created before it.
        unsafe {
            let dc = CreateCompatibleDC(null_mut());
            if dc.is_null() {
                return None;
            }
            let mut info = BITMAPINFO::default();
            info.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
            info.bmiHeader.biWidth = width;
            info.bmiHeader.biHeight = -height;
            info.bmiHeader.biPlanes = 1;
            info.bmiHeader.biBitCount = 32;
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                DeleteDC(dc);
                return None;
            }
            let previous = SelectObject(dc, bitmap);
            if previous.is_null() {
                DeleteObject(bitmap);
                DeleteDC(dc);
                return None;
            }
            Some(Self {
                dc,
                bitmap,
                previous,
                bits: bits.cast(),
                width,
                height,
            })
        }
    }

    /// The first `height` rows, without gaps between them.
    pub fn pixels(&mut self, height: i32) -> &mut [u32] {
        let len = self.width as usize * height.clamp(0, self.height) as usize;
        // SAFETY: The DIB holds width * self.height initialized pixels. Flush
        // batched GDI output before the CPU looks at it. The borrow keeps the
        // canvas from being drawn on meanwhile.
        unsafe {
            GdiFlush();
            std::slice::from_raw_parts_mut(self.bits, len)
        }
    }

    pub fn give_back(self) {
        let size = |c: &Canvas| c.width as usize * c.height as usize * 4;
        SPARE.with_borrow_mut(|spare| {
            let kept: usize = spare.iter().map(size).sum();
            if spare.len() < KEEP && kept + size(&self) <= KEEP_BYTES {
                spare.push(self);
            } else if size(&self) <= KEEP_BYTES {
                // Prefer the size in use now over one from an old layout.
                spare.clear();
                spare.push(self);
            }
        });
    }

    pub fn release_spares() {
        SPARE.with_borrow_mut(Vec::clear);
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        // SAFETY: Created above on this thread and released exactly once.
        unsafe {
            SelectObject(self.dc, self.previous);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
