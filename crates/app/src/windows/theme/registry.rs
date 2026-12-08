use std::io;
use std::mem::size_of;
use std::ptr::null_mut;

use customize_windows_core::theme::{Accent, Setting, Value};
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND};
use windows_sys::Win32::Graphics::Dwm::DwmGetColorizationColor;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETHIGHCONTRAST, SystemParametersInfoW};
use windows_sys::w;

use crate::windows::taskbar_settings::{read_dword, registry_result};

const PERSONALIZE: *const u16 =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
const DESKTOP: *const u16 = w!("Control Panel\\Desktop");
const DWM: *const u16 = w!("Software\\Microsoft\\Windows\\DWM");
const SHELL: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent");
const POLICIES: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Policies\\System");
const PERSONALIZE_POLICY: *const u16 =
    w!("Software\\Policies\\Microsoft\\Windows\\Personalization");
const APPS: *const u16 = w!("AppsUseLightTheme");
const SYSTEM: *const u16 = w!("SystemUsesLightTheme");
const PALETTE: *const u16 = w!("AccentPalette");
const DWORDS: [(*const u16, *const u16); 6] = [
    (DESKTOP, w!("AutoColorization")),
    (DWM, w!("AccentColor")),
    (DWM, w!("ColorizationColor")),
    (DWM, w!("ColorizationAfterglow")),
    (SHELL, w!("AccentColorMenu")),
    (SHELL, w!("StartColorMenu")),
];

pub(in crate::windows) fn high_contrast() -> io::Result<bool> {
    let size = size_of::<HIGHCONTRASTW>() as u32;
    let mut contrast = HIGHCONTRASTW {
        cbSize: size,
        ..HIGHCONTRASTW::default()
    };
    // SAFETY: The structure and advertised byte size match. Only dwFlags is
    // read; User32 retains ownership of the optional scheme pointer.
    if unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            size,
            (&mut contrast as *mut HIGHCONTRASTW).cast(),
            0,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(contrast.dwFlags & HCF_HIGHCONTRASTON != 0)
}

pub(in crate::windows) fn effective_color() -> Option<u32> {
    let (mut color, mut opaque) = (0, 0);
    // SAFETY: Both DWORD and BOOL outputs remain live during the call.
    let status = unsafe { DwmGetColorizationColor(&mut color, &mut opaque) };
    (status >= 0).then_some(color & 0x00ff_ffff)
}

pub(in crate::windows) fn apps_dark() -> bool {
    read_dword(HKEY_CURRENT_USER, PERSONALIZE, APPS)
        .ok()
        .flatten()
        == Some(0)
}

pub(super) fn available(setting: Setting) -> io::Result<()> {
    if high_contrast()? {
        return Err(io::Error::other("Windows đang dùng chủ đề tương phản cao."));
    }
    if read_dword(HKEY_CURRENT_USER, POLICIES, w!("NoDispAppearancePage"))?.unwrap_or(0) != 0 {
        return Err(io::Error::other(
            "Chính sách Windows khóa tùy chỉnh màu và chủ đề.",
        ));
    }
    if setting == Setting::Accent
        && (policy_color_exists()?
            || read_dword(
                HKEY_LOCAL_MACHINE,
                PERSONALIZE_POLICY,
                w!("NoChangingStartMenuBackground"),
            )?
            .unwrap_or(0)
                != 0)
    {
        return Err(io::Error::other(
            "Màu nhấn do chính sách Windows kiểm soát.",
        ));
    }
    Ok(())
}

fn policy_color_exists() -> io::Result<bool> {
    let mut size = 0;
    // SAFETY: Static terminated names with a writable size query. A null
    // data pointer asks only if the managed accent value exists.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PERSONALIZE_POLICY,
            w!("PersonalColors_Accent"),
            RRF_RT_ANY,
            null_mut(),
            null_mut(),
            &mut size,
        )
    };
    if missing(status) {
        return Ok(false);
    }
    registry_result(status)?;
    Ok(size != 0)
}

fn missing(status: u32) -> bool {
    matches!(status, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND)
}

pub(super) fn read(setting: Setting) -> io::Result<Value> {
    match setting {
        Setting::Apps => read_mode(APPS),
        Setting::System => read_mode(SYSTEM),
        Setting::Accent => {
            let mut words = [None; DWORDS.len()];
            for (word, (path, name)) in words.iter_mut().zip(DWORDS) {
                *word = read_dword(HKEY_CURRENT_USER, path, name)?;
            }
            if !matches!(words[0], None | Some(0 | 1)) {
                return Err(io::Error::other(
                    "Chế độ màu nhấn của Windows chưa được nhận diện.",
                ));
            }
            Ok(Value::Accent(Accent::from_words(words, read_palette()?)))
        }
    }
}

fn read_mode(name: *const u16) -> io::Result<Value> {
    let value = read_dword(HKEY_CURRENT_USER, PERSONALIZE, name)?;
    match value {
        None | Some(0 | 1) => Ok(Value::Mode(value)),
        _ => Err(io::Error::other(
            "Chế độ sáng/tối của Windows chưa được nhận diện.",
        )),
    }
}

fn read_palette() -> io::Result<Option<[u8; 32]>> {
    read_palette_at(SHELL)
}

fn read_palette_at(path: *const u16) -> io::Result<Option<[u8; 32]>> {
    let mut data = [0; 32];
    let mut bytes = data.len() as u32;
    // SAFETY: The static names are terminated and the binary buffer has the
    // exact length advertised to RegGetValueW.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            path,
            PALETTE,
            RRF_RT_REG_BINARY,
            null_mut(),
            data.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if missing(status) {
        return Ok(None);
    }
    registry_result(status)?;
    if bytes != data.len() as u32 {
        return Err(io::Error::other(
            "Định dạng bảng màu của Windows chưa được nhận diện.",
        ));
    }
    Ok(Some(data))
}

fn set(path: *const u16, name: *const u16, kind: u32, bytes: Option<&[u8]>) -> io::Result<()> {
    // SAFETY: Each path and name is a terminated constant. The byte slice
    // remains valid through RegSetKeyValueW and matches the specified type.
    let status = unsafe {
        if let Some(bytes) = bytes {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                path,
                name,
                kind,
                bytes.as_ptr().cast(),
                bytes.len() as u32,
            )
        } else {
            let status = RegDeleteKeyValueW(HKEY_CURRENT_USER, path, name);
            if missing(status) {
                return Ok(());
            }
            status
        }
    };
    registry_result(status)
}

fn checked_dword(
    path: *const u16,
    name: *const u16,
    old: Option<u32>,
    new: Option<u32>,
) -> io::Result<()> {
    if old == new {
        return Ok(());
    }
    if read_dword(HKEY_CURRENT_USER, path, name)? != old {
        return Err(io::Error::other(
            "Windows đã đổi một giá trị của mục này. Mốc vẫn còn.",
        ));
    }
    set(
        path,
        name,
        REG_DWORD,
        new.map(u32::to_le_bytes).as_ref().map(<[u8; 4]>::as_slice),
    )?;
    if read_dword(HKEY_CURRENT_USER, path, name)? != new {
        return Err(io::Error::other(
            "Đọc lại Registry không khớp. Mốc vẫn còn.",
        ));
    }
    Ok(())
}

pub(super) fn write(setting: Setting, current: Value, value: Value) -> io::Result<()> {
    // Recheck after the journal has reached disk. A contrast theme or policy
    // could have taken effect even if the stored theme values did not change.
    available(setting)?;
    match (setting, current, value) {
        (Setting::Apps, Value::Mode(old), Value::Mode(new)) => {
            checked_dword(PERSONALIZE, APPS, old, new)
        }
        (Setting::System, Value::Mode(old), Value::Mode(new)) => {
            checked_dword(PERSONALIZE, SYSTEM, old, new)
        }
        (Setting::Accent, Value::Accent(old), Value::Accent(new)) => write_accent(old, new),
        _ => Err(io::Error::other("Kiểu dữ liệu của mục chủ đề không khớp.")),
    }
}

fn write_accent(old: Accent, new: Accent) -> io::Result<()> {
    let (previous, desired) = (old.words(), new.words());
    let (mode_path, mode_name) = DWORDS[0];
    // Stop automatic derivation before assigning manual colors. On restore,
    // Windows regains automatic control only after all raw colors are verified.
    if new.automatic == Some(0) {
        checked_dword(mode_path, mode_name, old.automatic, new.automatic)?;
    }
    for (index, (path, name)) in DWORDS.into_iter().enumerate().skip(1) {
        checked_dword(path, name, previous[index], desired[index])?;
    }
    if old.palette != new.palette {
        if read_palette()? != old.palette {
            return Err(io::Error::other(
                "Bảng màu đã thay đổi bên ngoài. Mốc vẫn còn.",
            ));
        }
        set(
            SHELL,
            PALETTE,
            REG_BINARY,
            new.palette.as_ref().map(<[u8; 32]>::as_slice),
        )?;
        if read_palette()? != new.palette {
            return Err(io::Error::other(
                "Đọc lại bảng màu không khớp. Mốc vẫn còn.",
            ));
        }
    }
    if new.automatic != Some(0) {
        checked_dword(mode_path, mode_name, old.automatic, new.automatic)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TestKey(Vec<u16>);

    impl Drop for TestKey {
        fn drop(&mut self) {
            // SAFETY: This exact, unique test key is terminated and contains no children.
            unsafe { RegDeleteKeyW(HKEY_CURRENT_USER, self.0.as_ptr()) };
        }
    }

    #[test]
    fn windows_registry_round_trips_missing_mode_and_palette_in_a_fixture() -> io::Result<()> {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let key = TestKey(
            format!(
                "Software\\CustomizeWindows.ThemeTest-{}-{nonce}",
                std::process::id()
            )
            .encode_utf16()
            .chain([0])
            .collect(),
        );
        let path = key.0.as_ptr();
        assert_eq!(read_dword(HKEY_CURRENT_USER, path, APPS)?, None);
        assert_eq!(read_palette_at(path)?, None);
        checked_dword(path, APPS, None, Some(0))?;
        set(path, PALETTE, REG_BINARY, Some(&[77; 32]))?;
        assert_eq!(read_dword(HKEY_CURRENT_USER, path, APPS)?, Some(0));
        assert_eq!(read_dword(HKEY_CURRENT_USER, path, SYSTEM)?, None);
        assert_eq!(read_palette_at(path)?, Some([77; 32]));
        checked_dword(path, APPS, Some(0), None)?;
        set(path, PALETTE, REG_BINARY, None)?;
        assert_eq!(read_dword(HKEY_CURRENT_USER, path, APPS)?, None);
        assert_eq!(read_palette_at(path)?, None);
        Ok(())
    }
}
