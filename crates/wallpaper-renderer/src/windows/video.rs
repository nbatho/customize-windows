use std::path::Path;
use std::ptr::{NonNull, null, null_mut};
use std::time::Duration;
use std::{ffi::c_void, io};

use windows_sys::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, DIB_RGB_COLORS, HDC, SRCCOPY, StretchDIBits,
};
use windows_sys::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize};
use windows_sys::core::{GUID, HRESULT, PCWSTR};

use super::{check_size, terminated};

const MAJOR_TYPE: GUID = GUID::from_u128(0x48eba18e_f8c9_4687_bf11_0a74c9f96a8f);
const SUBTYPE: GUID = GUID::from_u128(0xf7e34c9a_42e8_4714_b74b_cb29d72c35e5);
const FRAME_SIZE: GUID = GUID::from_u128(0x1652c33d_d6b2_4012_b834_72030849a37d);
const FRAME_RATE: GUID = GUID::from_u128(0xc459a2e8_3d2c_4e44_b132_fee5156c7bb0);
const STRIDE: GUID = GUID::from_u128(0x644b4e48_1e02_4516_b0eb_c01ca9d49ac6);
const VIDEO: GUID = GUID::from_u128(0x73646976_0000_0010_8000_00aa00389b71);
const RGB32: GUID = GUID::from_u128(0x00000016_0000_0010_8000_00aa00389b71);
const PROCESS_VIDEO: GUID = GUID::from_u128(0xfb394f3d_ccf1_42ee_bbb3_f9b845d5681d);
const GUID_NULL: GUID = GUID::from_u128(0);
const VIDEO_STREAM: u32 = 0xffff_fffc;
const ALL_STREAMS: u32 = 0xffff_fffe;
const EOS: u32 = 2;
const STREAM_ERROR: u32 = 1;
const TYPE_CHANGED: u32 = 32;

#[link(name = "mfplat")]
unsafe extern "system" {
    fn MFStartup(version: u32, flags: u32) -> HRESULT;
    fn MFShutdown() -> HRESULT;
    fn MFCreateAttributes(attributes: *mut *mut c_void, initial_size: u32) -> HRESULT;
    fn MFCreateMediaType(media_type: *mut *mut c_void) -> HRESULT;
    fn MFGetStrideForBitmapInfoHeader(format: u32, width: u32, stride: *mut i32) -> HRESULT;
}

#[link(name = "mfreadwrite")]
unsafe extern "system" {
    fn MFCreateSourceReaderFromURL(
        url: PCWSTR,
        attributes: *mut c_void,
        reader: *mut *mut c_void,
    ) -> HRESULT;
}

// x64 PROPVARIANT with VT_I8. The two words hold the x64 union, with value 0.
#[repr(C)]
struct TimeZero {
    tag: u16,
    reserved: [u16; 3],
    value: [u64; 2],
}

#[repr(C)]
struct Unknown {
    _query_and_add_ref: [usize; 2],
    release: unsafe extern "system" fn(*mut c_void) -> u32,
}

#[repr(C)]
struct Attributes {
    base: Unknown,
    _through_compare: [usize; 4],
    get_u32: unsafe extern "system" fn(*mut c_void, *const GUID, *mut u32) -> HRESULT,
    get_u64: unsafe extern "system" fn(*mut c_void, *const GUID, *mut u64) -> HRESULT,
    _through_delete_all: [usize; 12],
    set_u32: unsafe extern "system" fn(*mut c_void, *const GUID, u32) -> HRESULT,
    _set_u64_and_double: [usize; 2],
    set_guid: unsafe extern "system" fn(*mut c_void, *const GUID, *const GUID) -> HRESULT,
}

#[repr(C)]
struct Reader {
    base: Unknown,
    _get_selection: usize,
    set_selection: unsafe extern "system" fn(*mut c_void, u32, i32) -> HRESULT,
    get_native_type: unsafe extern "system" fn(*mut c_void, u32, u32, *mut *mut c_void) -> HRESULT,
    get_type: unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> HRESULT,
    set_type: unsafe extern "system" fn(*mut c_void, u32, *mut u32, *mut c_void) -> HRESULT,
    seek: unsafe extern "system" fn(*mut c_void, *const GUID, *const TimeZero) -> HRESULT,
    read: unsafe extern "system" fn(
        *mut c_void,
        u32,
        u32,
        *mut u32,
        *mut u32,
        *mut i64,
        *mut *mut c_void,
    ) -> HRESULT,
}

#[repr(C)]
struct Sample {
    base: Unknown,
    _through_set_time: [usize; 34],
    duration: unsafe extern "system" fn(*mut c_void, *mut i64) -> HRESULT,
    _through_get_buffer: [usize; 3],
    contiguous: unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> HRESULT,
}

#[repr(C)]
struct Buffer {
    base: Unknown,
    lock: unsafe extern "system" fn(*mut c_void, *mut *mut u8, *mut u32, *mut u32) -> HRESULT,
    unlock: unsafe extern "system" fn(*mut c_void) -> HRESULT,
}

struct Com<T>(NonNull<*const T>);

impl<T> Com<T> {
    // SAFETY: The caller passes a newly acquired reference to the interface T.
    unsafe fn take(raw: *mut c_void) -> io::Result<Self> {
        NonNull::new(raw.cast())
            .map(Self)
            .ok_or_else(|| io::Error::other("Media Foundation không trả giao diện COM."))
    }
    fn raw(&self) -> *mut c_void {
        self.0.as_ptr().cast()
    }
    fn table(&self) -> &T {
        // SAFETY: The first pointer of the live interface points to its vtable.
        unsafe { &**self.0.as_ptr() }
    }
}

impl<T> Drop for Com<T> {
    fn drop(&mut self) {
        // SAFETY: The caller retained exactly one reference on this COM apartment.
        unsafe {
            let table = &*(*self.0.as_ptr()).cast::<Unknown>();
            (table.release)(self.raw());
        }
    }
}

fn check(result: HRESULT) -> io::Result<()> {
    if result < 0 {
        return Err(io::Error::other(format!(
            "Media Foundation báo mã {result:#010x}."
        )));
    }
    Ok(())
}

struct Mf;

impl Mf {
    fn open() -> io::Result<Self> {
        // SAFETY: This thread solely owns the COM apartment and MF session.
        check(unsafe { CoInitializeEx(null(), COINIT_MULTITHREADED as u32) })?;
        if let Err(error) = check(unsafe { MFStartup(0x0002_0070, 0) }) {
            // SAFETY: Unwind the successful COM startup on the same thread.
            unsafe { CoUninitialize() };
            return Err(error);
        }
        Ok(Self)
    }
}

impl Drop for Mf {
    fn drop(&mut self) {
        // SAFETY: The reader and media buffers have been released first.
        unsafe {
            MFShutdown();
            CoUninitialize();
        }
    }
}

pub(super) struct Video {
    reader: Com<Reader>,
    frame: Vec<u8>,
    size: (i32, i32),
    stride: i32,
    delay: Duration,
    default_delay: Duration,
    _session: Mf,
}

impl Video {
    pub(super) fn open(path: &Path) -> io::Result<Self> {
        let session = Mf::open()?;
        let url = terminated(path.as_os_str())?;
        let mut raw = null_mut();
        // SAFETY: Each Windows factory writes one owned interface to raw.
        check(unsafe { MFCreateAttributes(&mut raw, 1) })?;
        let attributes = unsafe { Com::<Attributes>::take(raw) }?;
        check(unsafe { (attributes.table().set_u32)(attributes.raw(), &PROCESS_VIDEO, 1) })?;
        raw = null_mut();
        check(unsafe { MFCreateSourceReaderFromURL(url.as_ptr(), attributes.raw(), &mut raw) })?;
        let reader = unsafe { Com::<Reader>::take(raw) }?;
        let (table, object) = (reader.table(), reader.raw());
        // SAFETY: This reader is live; neither stream call activates audio playback.
        check(unsafe { (table.set_selection)(object, ALL_STREAMS, 0) })?;
        check(unsafe { (table.set_selection)(object, VIDEO_STREAM, 1) })?;
        raw = null_mut();
        check(unsafe { (table.get_native_type)(object, VIDEO_STREAM, 0, &mut raw) })?;
        let native = unsafe { Com::<Attributes>::take(raw) }?;
        dimensions(&native)?;
        raw = null_mut();
        check(unsafe { MFCreateMediaType(&mut raw) })?;
        let media = unsafe { Com::<Attributes>::take(raw) }?;
        check(unsafe { (media.table().set_guid)(media.raw(), &MAJOR_TYPE, &VIDEO) })?;
        check(unsafe { (media.table().set_guid)(media.raw(), &SUBTYPE, &RGB32) })?;
        check(unsafe { (table.set_type)(object, VIDEO_STREAM, null_mut(), media.raw()) })?;
        let mut player = Self {
            reader,
            frame: Vec::new(),
            size: (0, 0),
            stride: 0,
            delay: Duration::ZERO,
            default_delay: Duration::from_millis(33),
            _session: session,
        };
        player.format()?;
        player.next()?;
        Ok(player)
    }

    pub(super) fn size(&self) -> (i32, i32) {
        self.size
    }
    pub(super) fn delay(&self) -> Duration {
        self.delay
    }

    fn format(&mut self) -> io::Result<()> {
        let mut raw = null_mut();
        // SAFETY: The reader returns IMFMediaType (starting with IMFAttributes).
        check(unsafe {
            (self.reader.table().get_type)(self.reader.raw(), VIDEO_STREAM, &mut raw)
        })?;
        let media = unsafe { Com::<Attributes>::take(raw) }?;
        let (width, height) = dimensions(&media)?;
        let mut stride = 0u32;
        let mut fps = 0;
        // SAFETY: These are properly typed outputs of the live media type.
        let status = unsafe { (media.table().get_u32)(media.raw(), &STRIDE, &mut stride) };
        let mut stride = stride as i32;
        if status < 0 {
            check(unsafe { MFGetStrideForBitmapInfoHeader(22, width, &mut stride) })?;
        }
        if stride.unsigned_abs() < width * 4 {
            return Err(io::Error::other("Bước dòng RGB32 không hợp lệ."));
        }
        if unsafe { (media.table().get_u64)(media.raw(), &FRAME_RATE, &mut fps) } >= 0 {
            let numerator = fps >> 32;
            if numerator != 0 {
                self.default_delay = Duration::from_millis(
                    ((fps as u32 as u64 * 1000) / numerator).clamp(16, 10000),
                );
            }
        }
        self.size = (width as i32, height as i32);
        self.stride = stride;
        self.frame.resize(width as usize * height as usize * 4, 0);
        Ok(())
    }

    pub(super) fn next(&mut self) -> io::Result<()> {
        let mut rewound = false;
        for _ in 0..32 {
            let mut raw = null_mut();
            let mut flags = 0;
            // SAFETY: The selected stream and flag/sample outputs are valid.
            check(unsafe {
                (self.reader.table().read)(
                    self.reader.raw(),
                    VIDEO_STREAM,
                    0,
                    null_mut(),
                    &mut flags,
                    null_mut(),
                    &mut raw,
                )
            })?;
            let sample = if raw.is_null() {
                None
            } else {
                Some(unsafe { Com::<Sample>::take(raw) }?)
            };
            if flags & STREAM_ERROR != 0 {
                return Err(io::Error::other("Lỗi luồng video."));
            }
            if flags & TYPE_CHANGED != 0 {
                self.format()?;
            }
            if let Some(sample) = sample {
                self.copy_sample(&sample)?;
                return Ok(());
            }
            if flags & EOS != 0 {
                if rewound {
                    break;
                }
                let start = TimeZero {
                    tag: 20,
                    reserved: [0; 3],
                    value: [0; 2],
                };
                // SAFETY: The GUID and x64 VT_I8 PROPVARIANT specify time zero.
                check(unsafe {
                    (self.reader.table().seek)(self.reader.raw(), &GUID_NULL, &start)
                })?;
                rewound = true;
            }
        }
        Err(io::Error::other("Video không có khung để phát."))
    }

    fn copy_sample(&mut self, sample: &Com<Sample>) -> io::Result<()> {
        let mut time = 0;
        // SAFETY: The sample owns the frame and duration is writable.
        let status = unsafe { (sample.table().duration)(sample.raw(), &mut time) };
        self.delay = if status >= 0 && time > 0 {
            Duration::from_millis((time as u64 / 10000).clamp(16, 10000))
        } else {
            self.default_delay
        };
        let mut raw = null_mut();
        check(unsafe { (sample.table().contiguous)(sample.raw(), &mut raw) })?;
        let buffer = unsafe { Com::<Buffer>::take(raw) }?;
        let mut data = null_mut();
        let mut len = 0;
        // SAFETY: data/len receive the contiguous range. The lock is balanced below.
        check(unsafe { (buffer.table().lock)(buffer.raw(), &mut data, null_mut(), &mut len) })?;
        let row_bytes = self.size.0 as usize * 4;
        let rows = self.size.1 as usize;
        let stride = self.stride.unsigned_abs() as usize;
        let used = stride
            .checked_mul(rows.saturating_sub(1))
            .and_then(|bytes| bytes.checked_add(row_bytes));
        let result =
            if let Some(used) = used.filter(|&used| !data.is_null() && used <= len as usize) {
                // SAFETY: The range fits the live locked buffer and every copied row.
                let bytes = unsafe { std::slice::from_raw_parts(data, used) };
                for (y, dest) in self.frame.chunks_exact_mut(row_bytes).enumerate() {
                    let source = if self.stride < 0 { rows - 1 - y } else { y };
                    let offset = source * stride;
                    dest.copy_from_slice(&bytes[offset..offset + row_bytes]);
                }
                Ok(())
            } else {
                Err(io::Error::other("Bộ đệm video nhỏ hơn kích thước khung."))
            };
        // SAFETY: Balances the successful lock and no slice is used afterward.
        check(unsafe { (buffer.table().unlock)(buffer.raw()) })?;
        result
    }

    pub(super) fn paint(&self, dc: HDC, rect: [i32; 4]) {
        let (width, height) = self.size;
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width,
                biHeight: -height,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB,
                ..BITMAPINFOHEADER::default()
            },
            ..BITMAPINFO::default()
        };
        let [x, y, dw, dh] = rect;
        // SAFETY: frame contains every pixel of a top-down RGB32 DIB.
        unsafe {
            StretchDIBits(
                dc,
                x,
                y,
                dw,
                dh,
                0,
                0,
                width,
                height,
                self.frame.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            )
        };
    }
}

fn dimensions(media: &Com<Attributes>) -> io::Result<(u32, u32)> {
    let mut packed = 0;
    // SAFETY: The live attribute store writes the packed size into packed.
    check(unsafe { (media.table().get_u64)(media.raw(), &FRAME_SIZE, &mut packed) })?;
    let (width, height) = ((packed >> 32) as u32, packed as u32);
    check_size(width, height)?;
    Ok((width, height))
}
