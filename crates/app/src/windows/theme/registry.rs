use std::cell::Cell;
use std::io;
use std::mem::size_of;
use std::ptr::null_mut;

use customize_windows_core::theme::{Accent, PolicyState, Setting, Value, availability};
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, ERROR_PATH_NOT_FOUND};
use windows_sys::Win32::Graphics::Dwm::DwmGetColorizationColor;
use windows_sys::Win32::System::Registry::*;
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETHIGHCONTRAST, SystemParametersInfoW};
use windows_sys::w;

use crate::windows::registry::{read_dword, registry_result};

const PERSONALIZE: *const u16 =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
const DESKTOP: *const u16 = w!("Control Panel\\Desktop");
const DWM: *const u16 = w!("Software\\Microsoft\\Windows\\DWM");
const SHELL: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\Accent");
const SYSTEM_POLICIES: *const u16 =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Policies\\System");
const EXPLORER_POLICIES: *const u16 =
    w!("Software\\Microsoft\\Windows\\CurrentVersion\\Policies\\Explorer");
const PERSONALIZE_POLICY: *const u16 =
    w!("Software\\Policies\\Microsoft\\Windows\\Personalization");
const APPS: *const u16 = w!("AppsUseLightTheme");
const SYSTEM: *const u16 = w!("SystemUsesLightTheme");
const COLOR_PREVALENCE: *const u16 = w!("ColorPrevalence");
const PALETTE: *const u16 = w!("AccentPalette");
const DWORDS: [(*const u16, *const u16); 6] = [
    (DESKTOP, w!("AutoColorization")),
    (DWM, w!("AccentColor")),
    (DWM, w!("ColorizationColor")),
    (DWM, w!("ColorizationAfterglow")),
    (SHELL, w!("AccentColorMenu")),
    (SHELL, w!("StartColorMenu")),
];
const THEME_POLICY_FLAGS: [(*const u16, *const u16); 4] = [
    (SYSTEM_POLICIES, w!("NoDispAppearancePage")),
    (SYSTEM_POLICIES, w!("NoColorChoice")),
    (SYSTEM_POLICIES, w!("NoVisualStyleChoice")),
    (EXPLORER_POLICIES, w!("NoThemesTab")),
];
const ACCENT_POLICY_FLAGS: [*const u16; 2] =
    [w!("NoChangingStartMenuBackground"), w!("NoChangingColor")];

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

pub(in crate::windows) fn available(setting: Setting) -> io::Result<()> {
    availability(setting, policy_state()?).map_err(io::Error::other)
}

fn policy_state() -> io::Result<PolicyState> {
    let high_contrast = high_contrast()?;
    let mut theme_locked = false;
    for root in [HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE] {
        for (path, name) in THEME_POLICY_FLAGS {
            if policy_flag_enabled(root, path, name)? {
                theme_locked = true;
                break;
            }
        }
        if theme_locked {
            break;
        }
    }
    let mut accent_locked = false;
    for root in [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER] {
        if policy_value_present(root, PERSONALIZE_POLICY, w!("PersonalColors_Accent"))? {
            accent_locked = true;
            break;
        }
        for name in ACCENT_POLICY_FLAGS {
            if policy_flag_enabled(root, PERSONALIZE_POLICY, name)? {
                accent_locked = true;
                break;
            }
        }
        if accent_locked {
            break;
        }
    }
    Ok(PolicyState {
        high_contrast,
        theme_locked,
        accent_locked,
    })
}

fn policy_flag_enabled(root: HKEY, path: *const u16, name: *const u16) -> io::Result<bool> {
    Ok(read_dword(root, path, name)?.unwrap_or(0) != 0)
}

fn policy_value_present(root: HKEY, path: *const u16, name: *const u16) -> io::Result<bool> {
    let (mut kind, mut size) = (0u32, 0u32);
    // SAFETY: Static terminated names with writable type and size outputs. A
    // null data pointer queries existence, value kind and byte length only.
    let status = unsafe {
        RegGetValueW(
            root,
            path,
            name,
            RRF_RT_ANY,
            &mut kind,
            null_mut(),
            &mut size,
        )
    };
    if missing(status) {
        return Ok(false);
    }
    registry_result(status)?;
    if matches!(kind, REG_SZ | REG_EXPAND_SZ) {
        if size == 0 {
            return Ok(false);
        }
        // RegGetValueW with pvData=NULL may over-report pcbData by an extra WCHAR
        // for NUL-termination padding (e.g. 4 bytes for an empty REG_SZ on Win11 26H2).
        // Read the actual UTF-16 buffer and check whether any non-NUL, non-whitespace
        // character is present.
        let mut buf = vec![0u16; (size as usize).div_ceil(size_of::<u16>()).max(1)];
        loop {
            let mut bytes = (buf.len() * size_of::<u16>()) as u32;
            // SAFETY: `buf` is writable with exact byte length `bytes`; static names are NUL-terminated.
            let read_status = unsafe {
                RegGetValueW(
                    root,
                    path,
                    name,
                    RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
                    null_mut(),
                    buf.as_mut_ptr().cast(),
                    &mut bytes,
                )
            };
            if missing(read_status) {
                return Ok(false);
            }
            if read_status == ERROR_MORE_DATA {
                buf.resize(
                    (bytes as usize)
                        .div_ceil(size_of::<u16>())
                        .max(buf.len() * 2),
                    0,
                );
                continue;
            }
            registry_result(read_status)?;
            let units = (bytes as usize) / size_of::<u16>();
            let slice = &buf[..units.min(buf.len())];
            let end = slice.iter().position(|&u| u == 0).unwrap_or(slice.len());
            let text = String::from_utf16_lossy(&slice[..end]);
            return Ok(!text.trim().is_empty());
        }
    }
    Ok(size != 0)
}

fn missing(status: u32) -> bool {
    matches!(status, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND)
}

pub(in crate::windows) fn read(setting: Setting) -> io::Result<Value> {
    match setting {
        Setting::Apps => read_flag(
            PERSONALIZE,
            APPS,
            "Chế độ sáng/tối của Windows chưa được nhận diện.",
        ),
        Setting::System => read_flag(
            PERSONALIZE,
            SYSTEM,
            "Chế độ sáng/tối của Windows chưa được nhận diện.",
        ),
        Setting::TitleBarAccent => read_flag(
            DWM,
            COLOR_PREVALENCE,
            "Trạng thái màu nhấn thanh tiêu đề chưa được nhận diện.",
        ),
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

fn read_flag(path: *const u16, name: *const u16, err_msg: &'static str) -> io::Result<Value> {
    let value = read_dword(HKEY_CURRENT_USER, path, name)?;
    match value {
        None | Some(0 | 1) => Ok(Value::Mode(value)),
        _ => Err(io::Error::other(err_msg)),
    }
}

fn read_palette() -> io::Result<Option<[u8; 32]>> {
    read_palette_at(SHELL)
}

/// The accent ramp Windows keeps for the shell, or `None` when the value is
/// missing or unreadable. Callers that only tint a window treat either as
/// "use the built-in accent" instead of surfacing an error.
pub(in crate::windows) fn accent_ramp() -> Option<[u8; 32]> {
    read_palette().ok().flatten()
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
    wrote: &Cell<bool>,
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
    wrote.set(true);
    if read_dword(HKEY_CURRENT_USER, path, name)? != new {
        return Err(io::Error::other(
            "Đọc lại Registry không khớp. Mốc vẫn còn.",
        ));
    }
    Ok(())
}

pub(in crate::windows) fn write(
    setting: Setting,
    current: Value,
    value: Value,
    wrote: &Cell<bool>,
) -> io::Result<()> {
    // Recheck after the journal has reached disk. A contrast theme or policy
    // could have taken effect even if the stored theme values did not change.
    available(setting)?;
    match (setting, current, value) {
        (Setting::Apps, Value::Mode(old), Value::Mode(new)) => {
            checked_dword(PERSONALIZE, APPS, old, new, wrote)
        }
        (Setting::System, Value::Mode(old), Value::Mode(new)) => {
            checked_dword(PERSONALIZE, SYSTEM, old, new, wrote)
        }
        (Setting::TitleBarAccent, Value::Mode(old), Value::Mode(new)) => {
            checked_dword(DWM, COLOR_PREVALENCE, old, new, wrote)
        }
        (Setting::Accent, Value::Accent(old), Value::Accent(new)) => write_accent(old, new, wrote),
        _ => Err(io::Error::other("Kiểu dữ liệu của mục chủ đề không khớp.")),
    }
}

fn write_accent(old: Accent, new: Accent, wrote: &Cell<bool>) -> io::Result<()> {
    let (previous, desired) = (old.words(), new.words());
    let (mode_path, mode_name) = DWORDS[0];
    // Stop automatic derivation before assigning manual colors. On restore,
    // Windows regains automatic control only after all raw colors are verified.
    if new.automatic == Some(0) {
        checked_dword(mode_path, mode_name, old.automatic, new.automatic, wrote)?;
    }
    for (index, (path, name)) in DWORDS.into_iter().enumerate().skip(1) {
        checked_dword(path, name, previous[index], desired[index], wrote)?;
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
        wrote.set(true);
        if read_palette()? != new.palette {
            return Err(io::Error::other(
                "Đọc lại bảng màu không khớp. Mốc vẫn còn.",
            ));
        }
    }
    if new.automatic != Some(0) {
        checked_dword(mode_path, mode_name, old.automatic, new.automatic, wrote)?;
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

    fn unique_key(prefix: &str) -> TestKey {
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        TestKey(
            format!(
                "Software\\CustomizeWindows.{prefix}-{}-{nonce}",
                std::process::id()
            )
            .encode_utf16()
            .chain([0])
            .collect(),
        )
    }

    #[test]
    fn windows_registry_round_trips_missing_mode_and_palette_in_a_fixture() -> io::Result<()> {
        let key = unique_key("ThemeTest");
        let path = key.0.as_ptr();
        let wrote = Cell::new(false);
        assert_eq!(read_dword(HKEY_CURRENT_USER, path, APPS)?, None);
        assert_eq!(read_palette_at(path)?, None);
        checked_dword(path, APPS, None, Some(0), &wrote)?;
        assert!(wrote.get());
        set(path, PALETTE, REG_BINARY, Some(&[77; 32]))?;
        assert_eq!(read_dword(HKEY_CURRENT_USER, path, APPS)?, Some(0));
        assert_eq!(read_dword(HKEY_CURRENT_USER, path, SYSTEM)?, None);
        assert_eq!(read_palette_at(path)?, Some([77; 32]));
        checked_dword(path, APPS, Some(0), None, &wrote)?;
        set(path, PALETTE, REG_BINARY, None)?;
        assert_eq!(read_dword(HKEY_CURRENT_USER, path, APPS)?, None);
        assert_eq!(read_palette_at(path)?, None);
        Ok(())
    }

    #[test]
    fn policy_readers_detect_flags_and_ignore_empty_string_values() -> io::Result<()> {
        let key = unique_key("ThemePolicyTest");
        let path = key.0.as_ptr();
        let flag = w!("NoColorChoice");
        let accent = w!("PersonalColors_Accent");

        assert!(!policy_flag_enabled(HKEY_CURRENT_USER, path, flag)?);
        assert!(!policy_value_present(HKEY_CURRENT_USER, path, accent)?);

        set(path, flag, REG_DWORD, Some(&0u32.to_le_bytes()))?;
        assert!(!policy_flag_enabled(HKEY_CURRENT_USER, path, flag)?);
        set(path, flag, REG_DWORD, Some(&1u32.to_le_bytes()))?;
        assert!(policy_flag_enabled(HKEY_CURRENT_USER, path, flag)?);

        let empty_sz = 0u16.to_le_bytes();
        set(path, accent, REG_SZ, Some(&empty_sz))?;
        assert!(!policy_value_present(HKEY_CURRENT_USER, path, accent)?);

        let whitespace_sz: Vec<u8> = "   "
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect();
        set(path, accent, REG_SZ, Some(&whitespace_sz))?;
        assert!(!policy_value_present(HKEY_CURRENT_USER, path, accent)?);

        let color_sz: Vec<u8> = "#0078d4"
            .encode_utf16()
            .chain([0])
            .flat_map(u16::to_le_bytes)
            .collect();
        set(path, accent, REG_SZ, Some(&color_sz))?;
        assert!(policy_value_present(HKEY_CURRENT_USER, path, accent)?);
        Ok(())
    }
}
