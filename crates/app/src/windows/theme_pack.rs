//! Win32 `.theme` pack adapter combining wallpaper, theme colors/mode, and 17 cursor roles.
use std::array::from_fn;
use std::cell::Cell;
use std::fs::{self, File, OpenOptions};
use std::io;
use std::mem::size_of;
use std::os::windows::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;

use customize_windows_core::cursors::{ROLE_COUNT, Role, Snapshot as CursorSnapshot};
use customize_windows_core::theme::{Accent, Setting as ThemeSetting, Value as ThemeValue};
use customize_windows_core::theme_pack::{
    self as transaction, Error, PackRecord, PackSnapshot, PackTransaction, ThemePackSpec,
    parse_theme_ini, render_theme_ini,
};
use windows_sys::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_PATH_NOT_FOUND};
use windows_sys::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_NOEXPAND, RRF_RT_REG_EXPAND_SZ, RRF_RT_REG_SZ,
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    SPI_SETDESKWALLPAPER, SPIF_SENDCHANGE, SPIF_UPDATEINIFILE, SystemParametersInfoW,
};
use windows_sys::w;

use super::cursors;
use super::journal::{directory, write_verified};
use super::registry::registry_result;
use super::shell::notify_shell;
use super::theme;

const THEMES_KEY: *const u16 = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes");
const DESKTOP_KEY: *const u16 = w!("Control Panel\\Desktop");
const FILE: &str = "theme-pack-v1.bin";
const LOCK: &str = "theme-pack.lock";
const GENERATED_THEME: &str = "applied.theme";

fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain([0]).collect()
}

fn read_reg_str(subkey: *const u16, name: *const u16) -> io::Result<Option<String>> {
    let flags = RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ | RRF_NOEXPAND;
    let mut bytes = 0u32;
    // SAFETY: subkey and name are static UTF-16 literals; null buffer queries required size.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey,
            name,
            flags,
            null_mut(),
            null_mut(),
            &mut bytes,
        )
    };
    if matches!(status, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
        return Ok(None);
    }
    registry_result(status)?;
    if bytes == 0 {
        return Ok(Some(String::new()));
    }
    let mut buf = vec![0u16; (bytes as usize).div_ceil(size_of::<u16>())];
    // SAFETY: buf matches the size reported by the first RegGetValueW call.
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            subkey,
            name,
            flags,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut bytes,
        )
    };
    if matches!(status, ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND) {
        return Ok(None);
    }
    registry_result(status)?;
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Ok(Some(String::from_utf16_lossy(&buf[..len])))
}

fn write_reg_str(subkey: *const u16, name: *const u16, value: Option<&str>) -> io::Result<()> {
    // SAFETY: HKCU subkey and value name are static UTF-16 literals; encoded slice is NUL-terminated.
    let status = unsafe {
        match value {
            None => {
                return match RegDeleteKeyValueW(HKEY_CURRENT_USER, subkey, name) {
                    ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(()),
                    status => registry_result(status),
                };
            }
            Some(text) => {
                let encoded = wide(text);
                RegSetKeyValueW(
                    HKEY_CURRENT_USER,
                    subkey,
                    name,
                    REG_SZ,
                    encoded.as_ptr().cast(),
                    (encoded.len() * size_of::<u16>()) as u32,
                )
            }
        }
    };
    registry_result(status)
}

fn read_snapshot() -> io::Result<PackSnapshot> {
    let current_theme = read_reg_str(THEMES_KEY, w!("CurrentTheme"))?;
    let wallpaper = read_reg_str(DESKTOP_KEY, w!("WallPaper"))?;
    let wallpaper_style = read_reg_str(DESKTOP_KEY, w!("WallpaperStyle"))?;
    let tile_wallpaper = read_reg_str(DESKTOP_KEY, w!("TileWallpaper"))?;
    let apps_light = match theme::read_setting(ThemeSetting::Apps)? {
        ThemeValue::Mode(value) => value,
        ThemeValue::Accent(_) => None,
    };
    let system_light = match theme::read_setting(ThemeSetting::System)? {
        ThemeValue::Mode(value) => value,
        ThemeValue::Accent(_) => None,
    };
    let accent = match theme::read_setting(ThemeSetting::Accent)? {
        ThemeValue::Accent(accent) => accent,
        ThemeValue::Mode(_) => Accent::from_words([None; 6], None),
    };
    let cursors = cursors::read_snapshot()?;
    Ok(PackSnapshot {
        current_theme,
        wallpaper,
        wallpaper_style,
        tile_wallpaper,
        apps_light,
        system_light,
        accent,
        cursors,
    })
}

fn apply_wallpaper_part(current: &PackSnapshot, target: &PackSnapshot) -> io::Result<()> {
    if current.wallpaper_style != target.wallpaper_style {
        write_reg_str(
            DESKTOP_KEY,
            w!("WallpaperStyle"),
            target.wallpaper_style.as_deref(),
        )?;
    }
    if current.tile_wallpaper != target.tile_wallpaper {
        write_reg_str(
            DESKTOP_KEY,
            w!("TileWallpaper"),
            target.tile_wallpaper.as_deref(),
        )?;
    }
    let same_path = match (&current.wallpaper, &target.wallpaper) {
        (Some(a), Some(b)) => a.eq_ignore_ascii_case(b),
        (None, None) => true,
        _ => false,
    };
    if !same_path {
        let path_str = target.wallpaper.as_deref().unwrap_or("");
        if !path_str.is_empty() && !Path::new(path_str).exists() {
            return Err(io::Error::new(
                io::ErrorKind::NotFound,
                format!("Không tìm thấy ảnh hình nền \"{path_str}\"."),
            ));
        }
        let encoded = wide(path_str);
        // SAFETY: encoded is a NUL-terminated UTF-16 path (or empty string) valid for the synchronous SPI call.
        if unsafe {
            SystemParametersInfoW(
                SPI_SETDESKWALLPAPER,
                0,
                encoded.as_ptr().cast_mut().cast(),
                SPIF_UPDATEINIFILE | SPIF_SENDCHANGE,
            )
        } == 0
        {
            return Err(io::Error::last_os_error());
        }
        if target.wallpaper.is_none() {
            write_reg_str(DESKTOP_KEY, w!("WallPaper"), None)?;
        }
    }
    Ok(())
}

fn apply_theme_part(current: &PackSnapshot, target: &PackSnapshot) -> io::Result<()> {
    let wrote = Cell::new(false);
    if current.apps_light != target.apps_light {
        theme::write_setting(
            ThemeSetting::Apps,
            ThemeValue::Mode(current.apps_light),
            ThemeValue::Mode(target.apps_light),
            &wrote,
        )?;
    }
    if current.system_light != target.system_light {
        theme::write_setting(
            ThemeSetting::System,
            ThemeValue::Mode(current.system_light),
            ThemeValue::Mode(target.system_light),
            &wrote,
        )?;
    }
    if current.accent != target.accent {
        theme::write_setting(
            ThemeSetting::Accent,
            ThemeValue::Accent(current.accent),
            ThemeValue::Accent(target.accent),
            &wrote,
        )?;
    }
    if wrote.get() {
        notify_shell(w!("ImmersiveColorSet"));
    }
    Ok(())
}

fn apply_snapshot(current: &PackSnapshot, target: &PackSnapshot) -> io::Result<()> {
    apply_wallpaper_part(current, target)?;
    apply_theme_part(current, target)?;
    if current.cursors != target.cursors {
        cursors::write_snapshot(&target.cursors)?;
    }
    if current.current_theme != target.current_theme {
        write_reg_str(
            THEMES_KEY,
            w!("CurrentTheme"),
            target.current_theme.as_deref(),
        )?;
    }
    Ok(())
}

fn invalid() -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        "Mốc khôi phục gói chủ đề .theme không hợp lệ.",
    )
}

fn push_opt_str(out: &mut Vec<u8>, value: Option<&str>) {
    match value {
        None => out.push(0),
        Some(text) => {
            out.push(1);
            let bytes = text.as_bytes();
            out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            out.extend_from_slice(bytes);
        }
    }
}

fn take_opt_str(cursor: &mut &[u8]) -> io::Result<Option<String>> {
    let (&tag, rest) = cursor.split_first().ok_or_else(invalid)?;
    *cursor = rest;
    match tag {
        0 => Ok(None),
        1 => {
            if cursor.len() < 4 {
                return Err(invalid());
            }
            let len = u32::from_le_bytes([cursor[0], cursor[1], cursor[2], cursor[3]]) as usize;
            *cursor = &cursor[4..];
            if cursor.len() < len {
                return Err(invalid());
            }
            let text = std::str::from_utf8(&cursor[..len])
                .map_err(|_| invalid())?
                .to_string();
            *cursor = &cursor[len..];
            Ok(Some(text))
        }
        _ => Err(invalid()),
    }
}

fn push_opt_u32(out: &mut Vec<u8>, value: Option<u32>) {
    match value {
        None => out.push(0),
        Some(number) => {
            out.push(1);
            out.extend_from_slice(&number.to_le_bytes());
        }
    }
}

fn take_opt_u32(cursor: &mut &[u8]) -> io::Result<Option<u32>> {
    let (&tag, rest) = cursor.split_first().ok_or_else(invalid)?;
    *cursor = rest;
    match tag {
        0 => Ok(None),
        1 => {
            if cursor.len() < 4 {
                return Err(invalid());
            }
            let number = u32::from_le_bytes([cursor[0], cursor[1], cursor[2], cursor[3]]);
            *cursor = &cursor[4..];
            Ok(Some(number))
        }
        _ => Err(invalid()),
    }
}

fn encode_snapshot(out: &mut Vec<u8>, snap: &PackSnapshot) {
    push_opt_str(out, snap.current_theme.as_deref());
    push_opt_str(out, snap.wallpaper.as_deref());
    push_opt_str(out, snap.wallpaper_style.as_deref());
    push_opt_str(out, snap.tile_wallpaper.as_deref());
    push_opt_u32(out, snap.apps_light);
    push_opt_u32(out, snap.system_light);
    for word in snap.accent.words() {
        push_opt_u32(out, word);
    }
    match snap.accent.palette {
        None => out.push(0),
        Some(palette) => {
            out.push(1);
            out.extend_from_slice(&palette);
        }
    }
    push_opt_str(out, snap.cursors.scheme.as_deref());
    for path in &snap.cursors.paths {
        push_opt_str(out, path.as_deref());
    }
}

fn decode_snapshot(cursor: &mut &[u8]) -> io::Result<PackSnapshot> {
    let current_theme = take_opt_str(cursor)?;
    let wallpaper = take_opt_str(cursor)?;
    let wallpaper_style = take_opt_str(cursor)?;
    let tile_wallpaper = take_opt_str(cursor)?;
    let apps_light = take_opt_u32(cursor)?;
    let system_light = take_opt_u32(cursor)?;
    let mut words = [None; 6];
    for word in &mut words {
        *word = take_opt_u32(cursor)?;
    }
    let (&palette_tag, rest) = cursor.split_first().ok_or_else(invalid)?;
    *cursor = rest;
    let palette = match palette_tag {
        0 => None,
        1 => {
            if cursor.len() < 32 {
                return Err(invalid());
            }
            let mut bytes = [0u8; 32];
            bytes.copy_from_slice(&cursor[..32]);
            *cursor = &cursor[32..];
            Some(bytes)
        }
        _ => return Err(invalid()),
    };
    let scheme = take_opt_str(cursor)?;
    let mut paths: [Option<String>; ROLE_COUNT] = from_fn(|_| None);
    for entry in &mut paths {
        *entry = take_opt_str(cursor)?;
    }
    Ok(PackSnapshot {
        current_theme,
        wallpaper,
        wallpaper_style,
        tile_wallpaper,
        apps_light,
        system_light,
        accent: Accent::from_words(words, palette),
        cursors: CursorSnapshot { scheme, paths },
    })
}

fn encode_record(record: &PackRecord) -> Vec<u8> {
    let mut out = Vec::with_capacity(1024);
    out.extend_from_slice(b"CWP1");
    out.push(if record.pending { 2 } else { 1 });
    push_opt_str(&mut out, Some(&record.display_name));
    push_opt_str(&mut out, Some(&record.theme_file));
    encode_snapshot(&mut out, &record.original);
    encode_snapshot(&mut out, &record.previous);
    encode_snapshot(&mut out, &record.intended);
    out
}

fn decode_record(bytes: &[u8]) -> io::Result<PackRecord> {
    if bytes.get(..4) != Some(b"CWP1") || bytes.len() < 5 {
        return Err(invalid());
    }
    let pending = match bytes[4] {
        1 => false,
        2 => true,
        _ => return Err(invalid()),
    };
    let mut cursor = &bytes[5..];
    let display_name = take_opt_str(&mut cursor)?.ok_or_else(invalid)?;
    let theme_file = take_opt_str(&mut cursor)?.ok_or_else(invalid)?;
    let original = decode_snapshot(&mut cursor)?;
    let previous = decode_snapshot(&mut cursor)?;
    let intended = decode_snapshot(&mut cursor)?;
    if !cursor.is_empty() {
        return Err(invalid());
    }
    Ok(PackRecord {
        display_name,
        theme_file,
        original,
        previous,
        intended,
        pending,
    })
}

fn read_record(path: &Path) -> io::Result<Option<PackRecord>> {
    match fs::read(path) {
        Ok(bytes) => Ok(Some(decode_record(&bytes)?)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

struct LockedPack {
    path: PathBuf,
    _lock: File,
}

impl LockedPack {
    fn open() -> io::Result<(Self, Option<PackRecord>)> {
        let folder = directory()?;
        fs::create_dir_all(&folder)?;
        let lock = OpenOptions::new()
            .write(true)
            .create(true)
            .truncate(false)
            .share_mode(0)
            .open(folder.join(LOCK))?;
        let path = folder.join(FILE);
        let record = read_record(&path)?;
        Ok((Self { path, _lock: lock }, record))
    }
}

impl PackTransaction for LockedPack {
    fn read(&self) -> io::Result<PackSnapshot> {
        read_snapshot()
    }

    fn apply(&self, current: &PackSnapshot, target: &PackSnapshot) -> io::Result<()> {
        apply_snapshot(current, target)
    }

    fn restore_diff(&self, current: &PackSnapshot, original: &PackSnapshot) -> io::Result<()> {
        // Re-select the original theme path first, then write only keys still differing from original.
        if current.current_theme != original.current_theme {
            write_reg_str(
                THEMES_KEY,
                w!("CurrentTheme"),
                original.current_theme.as_deref(),
            )?;
        }
        let after_theme = read_snapshot()?;
        apply_snapshot(&after_theme, original)
    }

    fn save(&self, record: Option<&PackRecord>) -> io::Result<()> {
        match record {
            None => match fs::remove_file(&self.path) {
                Ok(()) => Ok(()),
                Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
                Err(error) => Err(error),
            },
            Some(record) => write_verified(&self.path, &encode_record(record)),
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct View {
    pub active_name: Option<String>,
    pub pending: bool,
    pub conflict: bool,
}

#[derive(Clone, Debug)]
pub(super) struct RestoreConflict {
    pub observed: Box<PackSnapshot>,
}

pub(super) enum Job {
    Read,
    ApplyFile(PathBuf),
    ApplyCurrent {
        display_name: String,
        apps_light: Option<bool>,
        system_light: Option<bool>,
        accent_rgb: Option<u32>,
    },
    Restore,
    RestoreConfirmed(Box<PackSnapshot>),
}

pub(super) struct Outcome {
    pub view: Option<View>,
    pub message: String,
    pub failed: bool,
    pub conflict: Option<RestoreConflict>,
}

fn build_view(record: &Option<PackRecord>) -> View {
    let conflict = record
        .as_ref()
        .is_some_and(|item| read_snapshot().ok().is_some_and(|cur| item.conflicts(&cur)));
    View {
        active_name: record.as_ref().map(|item| item.display_name.clone()),
        pending: record.as_ref().is_some_and(|item| item.pending),
        conflict,
    }
}

fn check_policies() -> io::Result<()> {
    for setting in ThemeSetting::ALL {
        theme::available(setting)?;
    }
    Ok(())
}

fn validate_spec(spec: &ThemePackSpec) -> io::Result<()> {
    if let Some(cursors) = &spec.cursors {
        for role in Role::ALL {
            cursors::validate_local_cursor_file(cursors.role_path(role))?;
        }
    }
    if let Some(path) = spec.wallpaper_path.as_deref() {
        if !path.is_empty() {
            if path.starts_with("\\\\") {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "Không dùng ảnh hình nền trên đường dẫn mạng (UNC) trong gói .theme.",
                ));
            }
            if !Path::new(path).exists() {
                return Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("Tệp hình nền trong gói .theme không tồn tại: {path}"),
                ));
            }
        }
    }
    Ok(())
}

pub(super) fn execute(job: Job) -> Outcome {
    if matches!(job, Job::Read) {
        return match directory().and_then(|dir| read_record(&dir.join(FILE))) {
            Ok(record) => Outcome {
                view: Some(build_view(&record)),
                message: String::new(),
                failed: false,
                conflict: None,
            },
            Err(error) => Outcome {
                view: None,
                message: error.to_string(),
                failed: true,
                conflict: None,
            },
        };
    }

    let (locked, mut record) = match LockedPack::open() {
        Ok(opened) => opened,
        Err(error) => {
            return Outcome {
                view: None,
                message: format!("Không khóa được mốc gói chủ đề .theme: {error}"),
                failed: true,
                conflict: None,
            };
        }
    };

    let result: Result<String, Error> = match job {
        Job::Read => unreachable!(),
        Job::ApplyFile(path) => (|| {
            check_policies()?;
            let content = fs::read_to_string(&path).map_err(|error| {
                io::Error::new(error.kind(), format!("Không đọc được tệp .theme: {error}"))
            })?;
            let fallback = path
                .file_stem()
                .map(|stem| stem.to_string_lossy().into_owned())
                .unwrap_or_else(|| "Gói chủ đề".into());
            let spec = parse_theme_ini(&content, &fallback)
                .map_err(|reason| io::Error::new(io::ErrorKind::InvalidData, reason))?;
            validate_spec(&spec)?;
            let generated = directory()?.join(GENERATED_THEME);
            write_verified(&generated, render_theme_ini(&spec).as_bytes())?;
            transaction::apply_pack(
                &locked,
                &mut record,
                spec.display_name.clone(),
                generated.display().to_string(),
                &spec,
            )?;
            Ok(format!("Đã áp dụng gói chủ đề \"{}\".", spec.display_name))
        })(),
        Job::ApplyCurrent {
            display_name,
            apps_light,
            system_light,
            accent_rgb,
        } => (|| {
            check_policies()?;
            let current = read_snapshot()?;
            let mut spec = ThemePackSpec::from_snapshot(display_name, &current);
            if let Some(light) = apps_light {
                spec.apps_light = Some(light);
            }
            if let Some(light) = system_light {
                spec.system_light = Some(light);
            }
            if let Some(rgb) = accent_rgb {
                spec.accent_rgb = Some(rgb);
            }
            validate_spec(&spec)?;
            let generated = directory()?.join(GENERATED_THEME);
            write_verified(&generated, render_theme_ini(&spec).as_bytes())?;
            transaction::apply_pack(
                &locked,
                &mut record,
                spec.display_name.clone(),
                generated.display().to_string(),
                &spec,
            )?;
            Ok(format!(
                "Đã tạo và áp dụng gói chủ đề \"{}\".",
                spec.display_name
            ))
        })(),
        Job::Restore => match transaction::restore_pack(&locked, &mut record) {
            Ok(()) => Ok("Đã khôi phục chủ đề gốc và mở khóa các trang tùy biến riêng.".into()),
            Err(Error::Conflict(observed)) => {
                return Outcome {
                    view: Some(build_view(&record)),
                    message:
                        "Một thành phần gói chủ đề đã thay đổi bên ngoài. Xác nhận trước khi khôi phục."
                            .into(),
                    failed: true,
                    conflict: Some(RestoreConflict { observed }),
                };
            }
            Err(error) => Err(error),
        },
        Job::RestoreConfirmed(observed) => {
            transaction::restore_pack_confirmed(&locked, &mut record, &observed)
                .map(|()| "Đã khôi phục chủ đề gốc và mở khóa các trang tùy biến riêng.".into())
        }
    };

    match result {
        Ok(message) => Outcome {
            view: Some(build_view(&record)),
            message,
            failed: false,
            conflict: None,
        },
        Err(error) => Outcome {
            view: Some(build_view(&record)),
            message: error.to_string(),
            failed: true,
            conflict: None,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cwp1_round_trips_full_pack_record_and_rejects_corruption() {
        let mut cursor_snap = CursorSnapshot::windows_default();
        cursor_snap.paths[Role::Arrow as usize] = Some("C:\\Cursors\\a.cur".into());
        let original = PackSnapshot {
            current_theme: Some("C:\\Themes\\aero.theme".into()),
            wallpaper: Some("C:\\Wallpapers\\w.png".into()),
            wallpaper_style: Some("10".into()),
            tile_wallpaper: None,
            apps_light: Some(1),
            system_light: None,
            accent: Accent::from_words([Some(1), None, None, None, None, None], Some([7; 32])),
            cursors: cursor_snap,
        };
        let record = PackRecord {
            display_name: "Test Pack".into(),
            theme_file: "C:\\Local\\applied.theme".into(),
            original: original.clone(),
            previous: original.clone(),
            intended: original,
            pending: true,
        };
        let encoded = encode_record(&record);
        assert_eq!(decode_record(&encoded).unwrap(), record);
        let mut bad = encoded;
        bad[0] = b'X';
        assert!(decode_record(&bad).is_err());
    }
}
