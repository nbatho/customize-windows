use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::time::Duration;
use std::{fs, io};

use windows_sys::Win32::Graphics::Gdi::HDC;
use windows_sys::Win32::Graphics::GdiPlus::*;

use super::{check_size, terminated};

const PROPERTY_FRAME_DELAY: u32 = 0x5100;
const PHOTOS: &[&str] = &["png", "jpg", "jpeg", "bmp"];

fn check(code: Status) -> io::Result<()> {
    if code == Ok {
        return std::result::Result::Ok(());
    }
    Err(io::Error::other(format!(
        "GDI+ không đọc hoặc vẽ được ảnh ({code})."
    )))
}

struct Token(usize);

impl Token {
    fn open() -> io::Result<Self> {
        let mut token = 0;
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            ..Default::default()
        };
        // SAFETY: The startup record and token output live through the call.
        check(unsafe { GdiplusStartup(&mut token, &input, null_mut()) })?;
        Result::Ok(Self(token))
    }
}

impl Drop for Token {
    fn drop(&mut self) {
        // SAFETY: All images have been destroyed and this is the startup token.
        unsafe { GdiplusShutdown(self.0) };
    }
}

struct Image {
    raw: *mut GpImage,
    width: i32,
    height: i32,
}

impl Image {
    fn open(path: &Path) -> io::Result<Self> {
        let path = terminated(path.as_os_str())?;
        let mut image = Self {
            raw: null_mut(),
            width: 0,
            height: 0,
        };
        // SAFETY: The filename is terminated and the output is writable.
        check(unsafe { GdipLoadImageFromFile(path.as_ptr(), &mut image.raw) })?;
        if image.raw.is_null() {
            return Err(io::Error::other("Không có ảnh để kết xuất."));
        }
        let (mut width, mut height) = (0, 0);
        // SAFETY: raw is a GDI+ image held by self; outputs are writable.
        check(unsafe { GdipGetImageWidth(image.raw, &mut width) })?;
        check(unsafe { GdipGetImageHeight(image.raw, &mut height) })?;
        check_size(width, height)?;
        image.width = width as i32;
        image.height = height as i32;
        Result::Ok(image)
    }

    fn frame_delays(&self) -> io::Result<Vec<Duration>> {
        let mut count = 0;
        // SAFETY: This GIF image is owned by self and count is writable.
        check(unsafe { GdipImageGetFrameCount(self.raw, &FrameDimensionTime, &mut count) })?;
        if !(2..=10000).contains(&count) {
            return Err(io::Error::other("GIF động cần từ 2 đến 10.000 khung."));
        }
        let mut delays = vec![Duration::from_millis(100); count as usize];
        let mut bytes = 0;
        // SAFETY: Detect the property buffer size, including the ABI header.
        let status = unsafe { GdipGetPropertyItemSize(self.raw, PROPERTY_FRAME_DELAY, &mut bytes) };
        if status != Ok
            || !(std::mem::size_of::<PropertyItem>()..=65536).contains(&(bytes as usize))
        {
            return Result::Ok(delays);
        }
        let mut storage = vec![0usize; (bytes as usize).div_ceil(std::mem::size_of::<usize>())];
        let item = storage.as_mut_ptr().cast::<PropertyItem>();
        // SAFETY: This zeroed buffer is suitably aligned and at least bytes long.
        check(unsafe { GdipGetPropertyItem(self.raw, PROPERTY_FRAME_DELAY, bytes, item) })?;
        let prop = unsafe { &*item };
        let begin = storage.as_ptr() as usize;
        let end = begin + bytes as usize;
        let value = prop.value as usize;
        if value < begin
            || value
                .checked_add(prop.length as usize)
                .is_none_or(|past| past > end)
        {
            return Err(io::Error::other(
                "GIF trả về dữ liệu thời gian không hợp lệ.",
            ));
        }
        // SAFETY: The full property value range was validated against owned storage.
        let data =
            unsafe { std::slice::from_raw_parts(prop.value.cast::<u8>(), prop.length as usize) };
        for (delay, word) in delays.iter_mut().zip(data.chunks_exact(4)) {
            let ms = u32::from_le_bytes([word[0], word[1], word[2], word[3]]).saturating_mul(10);
            *delay = Duration::from_millis(u64::from(ms.clamp(20, 60000)));
        }
        Result::Ok(delays)
    }
}

impl Drop for Image {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            // SAFETY: self owns the image returned by GdipLoadImageFromFile.
            unsafe { GdipDisposeImage(self.raw) };
        }
    }
}

enum Sequence {
    Gif(Vec<Duration>),
    Photos(Vec<PathBuf>),
}

pub(super) struct Pictures {
    image: Image,
    sequence: Sequence,
    index: usize,
    _token: Token,
}

impl Pictures {
    pub(super) fn open(path: &Path) -> io::Result<Self> {
        let token = Token::open()?;
        let (image, sequence) = if path.is_dir() {
            let mut files = Vec::new();
            for entry in fs::read_dir(path)? {
                let entry = entry?;
                if entry.file_type()?.is_file()
                    && PHOTOS
                        .iter()
                        .any(|kind| super::extension(&entry.path(), kind))
                {
                    if files.len() == 500 {
                        return Err(io::Error::other("Chuỗi ảnh tối đa 500 tệp."));
                    }
                    files.push(super::local_path(&entry.path())?);
                }
            }
            files.sort();
            if files.len() < 2 {
                return Err(io::Error::other(
                    "Chọn thư mục có ít nhất hai ảnh PNG, JPEG hoặc BMP.",
                ));
            }
            (Image::open(&files[0])?, Sequence::Photos(files))
        } else {
            let image = Image::open(path)?;
            let delays = image.frame_delays()?;
            (image, Sequence::Gif(delays))
        };
        Result::Ok(Self {
            image,
            sequence,
            index: 0,
            _token: token,
        })
    }

    pub(super) fn size(&self) -> (i32, i32) {
        (self.image.width, self.image.height)
    }

    pub(super) fn delay(&self) -> Duration {
        match &self.sequence {
            Sequence::Gif(delays) => delays[self.index],
            Sequence::Photos(_) => Duration::from_secs(2),
        }
    }

    pub(super) fn next(&mut self) -> io::Result<()> {
        match &self.sequence {
            Sequence::Gif(delays) => {
                self.index = (self.index + 1) % delays.len();
                // SAFETY: The live image belongs to this thread and index is in range.
                check(unsafe {
                    GdipImageSelectActiveFrame(
                        self.image.raw,
                        &FrameDimensionTime,
                        self.index as u32,
                    )
                })?;
            }
            Sequence::Photos(files) => {
                self.index = (self.index + 1) % files.len();
                self.image = Image::open(&files[self.index])?;
            }
        }
        Result::Ok(())
    }

    pub(super) fn paint(&self, dc: HDC, rect: [i32; 4]) {
        let mut graphics = null_mut();
        // SAFETY: The caller retains a live paint DC; the temporary graphics
        // object is destroyed before leaving its scope.
        unsafe {
            if GdipCreateFromHDC(dc, &mut graphics) == Ok && !graphics.is_null() {
                let [x, y, width, height] = rect;
                GdipDrawImageRectI(graphics, self.image.raw, x, y, width, height);
                GdipDeleteGraphics(graphics);
            }
        }
    }
}
