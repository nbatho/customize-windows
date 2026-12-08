use std::ffi::{OsStr, OsString};
use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Read, Write};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicUsize, Ordering};

use customize_windows_core::icons::{
    Image, Ini, Kind, Location, MAX_ICON_BYTES, MAX_INI_BYTES, is_ico, update_ini,
};
use windows_sys::Win32::Foundation::MAX_PATH;
use windows_sys::Win32::Globalization::{CP_ACP, MB_ERR_INVALID_CHARS, MultiByteToWideChar};
use windows_sys::Win32::Storage::FileSystem::*;
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, IMAGE_ICON, LR_LOADFROMFILE, LoadImageW,
};
use windows_sys::core::GUID;

use super::com::{Link, known_folder};

pub(super) const INI_FLAGS: u32 =
    FILE_ATTRIBUTE_HIDDEN | FILE_ATTRIBUTE_SYSTEM | FILE_ATTRIBUTE_ARCHIVE;
const SETTABLE_FLAGS: u32 = INI_FLAGS
    | FILE_ATTRIBUTE_READONLY
    | FILE_ATTRIBUTE_TEMPORARY
    | FILE_ATTRIBUTE_OFFLINE
    | FILE_ATTRIBUTE_NOT_CONTENT_INDEXED;

pub(super) fn wide(path: &OsStr) -> io::Result<Vec<u16>> {
    let mut wide: Vec<_> = path.encode_wide().collect();
    if wide.contains(&0) || wide.len() >= MAX_PATH as usize {
        return Err(io::Error::other(
            "Đường dẫn chứa ký tự lạ hoặc vượt giới hạn của Windows Shell.",
        ));
    }
    wide.push(0);
    Ok(wide)
}

fn canonical(path: &Path) -> io::Result<PathBuf> {
    let path = fs::canonicalize(path)?;
    let full: Vec<_> = path.as_os_str().encode_wide().collect();
    // Shell Link and IconResource use the usual fully qualified DOS path.
    let Some(path) = full.strip_prefix(&[92, 92, 63, 92]) else {
        return Err(io::Error::other("Chọn mục trên ổ đĩa cục bộ."));
    };
    if !matches!(path, [drive, 58, 92, ..] if (*drive as u8).is_ascii_alphabetic()) {
        return Err(io::Error::other("Chọn mục trên ổ đĩa cục bộ."));
    }
    let path = PathBuf::from(OsString::from_wide(path));
    wide(path.as_os_str())?;
    Ok(path)
}

fn regular(path: &Path) -> io::Result<Metadata> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return Err(io::Error::other(
            "Mục là điểm chuyển hướng hoặc tệp chưa tải về.",
        ));
    }
    Ok(metadata)
}

fn root_contains(id: &GUID, path: &Path) -> io::Result<bool> {
    match canonical(&known_folder(id)?) {
        Ok(root) => Ok(path.starts_with(&root)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(error) => Err(error),
    }
}

pub(super) fn target(path: &Path, kind: Kind) -> io::Result<PathBuf> {
    let metadata = regular(path)?;
    let path = canonical(path)?;
    if path.parent().is_none()
        || root_contains(&FOLDERID_Windows, &path)?
        || root_contains(&FOLDERID_ProgramFiles, &path)?
        || root_contains(&FOLDERID_ProgramFilesX86, &path)?
    {
        return Err(io::Error::other(
            "Chọn tệp shortcut hoặc thư mục cá nhân. Vị trí hệ thống bị khóa.",
        ));
    }
    if root_contains(&FOLDERID_ProgramData, &path)?
        || root_contains(&FOLDERID_PublicDesktop, &path)?
    {
        return Err(io::Error::other(
            "Mục dùng chung cần quyền quản trị và bị khóa trong ứng dụng.",
        ));
    }
    match kind {
        Kind::Shortcut => {
            if !metadata.is_file() || !extension(&path, "lnk") {
                return Err(io::Error::other(
                    "Chọn tệp shortcut .lnk. Ứng dụng và gói MSIX có thể dùng shortcut riêng.",
                ));
            }
            if !root_contains(&FOLDERID_Desktop, &path)?
                && !root_contains(&FOLDERID_Programs, &path)?
            {
                return Err(io::Error::other(
                    "Chọn shortcut trong Desktop hoặc Start của tài khoản hiện tại.",
                ));
            }
            if metadata.file_attributes() & FILE_ATTRIBUTE_READONLY != 0 {
                return Err(io::Error::other("Shortcut ở chế độ chỉ đọc."));
            }
        }
        Kind::Folder if !metadata.is_dir() => return Err(io::Error::other("Chọn một thư mục.")),
        Kind::Folder => {}
    }
    Ok(path)
}

pub(super) fn extension(path: &Path, expected: &str) -> bool {
    path.extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case(expected))
}

pub(super) fn read_limited(path: &Path, limit: usize) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    File::open(path)?
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > limit {
        return Err(io::Error::other("Tệp vượt giới hạn dung lượng hỗ trợ."));
    }
    Ok(bytes)
}

pub(super) fn validate_icon(path: &Path) -> io::Result<PathBuf> {
    if !regular(path)?.is_file() || !extension(path, "ico") {
        return Err(io::Error::other("Chọn một tệp .ico."));
    }
    let path = canonical(path)?;
    if !is_ico(&read_limited(&path, MAX_ICON_BYTES)?) {
        return Err(io::Error::other("Tệp ICO không hợp lệ hoặc vượt 8 MiB."));
    }
    let name = wide(path.as_os_str())?;
    // SAFETY: The path is terminated and LoadImage owns the returned private icon.
    let icon = unsafe { LoadImageW(null_mut(), name.as_ptr(), IMAGE_ICON, 0, 0, LR_LOADFROMFILE) };
    if icon.is_null() {
        return Err(io::Error::other(
            "Windows không đọc được hình trong tệp ICO.",
        ));
    }
    // SAFETY: LR_SHARED was omitted, so the handle must be destroyed by this caller.
    unsafe { DestroyIcon(icon) };
    Ok(path)
}

fn ini_path(folder: &Path) -> io::Result<PathBuf> {
    let mut actual = None;
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_name().eq_ignore_ascii_case("desktop.ini") {
            if actual.is_some() {
                return Err(io::Error::other(
                    "Thư mục có nhiều tệp trùng tên desktop.ini.",
                ));
            }
            actual = Some(entry.path());
        }
    }
    Ok(actual.unwrap_or_else(|| folder.join("desktop.ini")))
}

pub(super) fn read(path: &Path, kind: Kind) -> io::Result<Image> {
    match kind {
        Kind::Shortcut => {
            regular(path)?;
            Ok(Image::Shortcut(Link::load(path)?.icon()?))
        }
        Kind::Folder => {
            let folder = regular(path)?;
            let path = ini_path(path)?;
            let ini = match regular(&path) {
                Ok(meta)
                    if meta.is_file() && meta.file_attributes() & FILE_ATTRIBUTE_READONLY == 0 =>
                {
                    Some(Ini {
                        bytes: read_limited(&path, MAX_INI_BYTES)?,
                        attributes: meta.file_attributes() & INI_FLAGS,
                    })
                }
                Ok(_) => {
                    return Err(io::Error::other(
                        "desktop.ini ở chế độ chỉ đọc hoặc có kiểu tệp không hỗ trợ.",
                    ));
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => return Err(error),
            };
            Ok(Image::Folder {
                ini,
                read_only: folder.file_attributes() & FILE_ATTRIBUTE_READONLY != 0,
            })
        }
    }
}

pub(super) fn requested(current: &Image, icon: &Path) -> io::Result<Image> {
    let wide_icon = wide(icon.as_os_str())?;
    match current {
        Image::Shortcut(_) => Ok(Image::Shortcut(Location {
            path: wide_icon[..wide_icon.len() - 1].to_vec(),
            index: 0,
        })),
        Image::Folder { ini, .. } => {
            let icon = icon
                .to_str()
                .ok_or_else(|| io::Error::other("Windows không đọc được đường dẫn ICO."))?;
            let input = ini
                .as_ref()
                .map(|ini| decode_ini(&ini.bytes))
                .transpose()?
                .unwrap_or_default();
            let text = update_ini(&input, icon)?;
            let bytes: Vec<_> = [0xff, 0xfe]
                .into_iter()
                .chain(text.encode_utf16().flat_map(u16::to_le_bytes))
                .collect();
            if bytes.len() > MAX_INI_BYTES {
                return Err(io::Error::other(
                    "Tệp desktop.ini mới vượt giới hạn dung lượng.",
                ));
            }
            Ok(Image::Folder {
                ini: Some(Ini {
                    bytes,
                    attributes: INI_FLAGS,
                }),
                read_only: true,
            })
        }
    }
}

fn decode_ini(bytes: &[u8]) -> io::Result<String> {
    let bad = || io::Error::other("Không đọc được mã hóa desktop.ini.");
    if let Some(text) = bytes.strip_prefix(&[0xff, 0xfe]) {
        if text.len() % 2 != 0 {
            return Err(bad());
        }
        let text: Vec<_> = text
            .chunks_exact(2)
            .map(|unit| u16::from_le_bytes([unit[0], unit[1]]))
            .collect();
        return String::from_utf16(&text).map_err(|_| bad());
    }
    if let Some(text) = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]) {
        return String::from_utf8(text.to_vec()).map_err(|_| bad());
    }
    if bytes.is_empty() {
        return Ok(String::new());
    }
    let size = bytes.len() as i32;
    // SAFETY: The byte length is bounded by MAX_INI_BYTES. Query the
    // required UTF-16 buffer before writing the decoded ANSI characters.
    let capacity = unsafe {
        MultiByteToWideChar(
            CP_ACP,
            MB_ERR_INVALID_CHARS,
            bytes.as_ptr(),
            size,
            null_mut(),
            0,
        )
    };
    if capacity <= 0 {
        return Err(bad());
    }
    let mut text = vec![0; capacity as usize];
    // SAFETY: text has exactly the output capacity returned by the query.
    let copied = unsafe {
        MultiByteToWideChar(
            CP_ACP,
            MB_ERR_INVALID_CHARS,
            bytes.as_ptr(),
            size,
            text.as_mut_ptr(),
            capacity,
        )
    };
    if copied != capacity {
        return Err(bad());
    }
    String::from_utf16(&text).map_err(|_| bad())
}

pub(super) fn write(path: &Path, before: &Image, after: &Image) -> io::Result<()> {
    match (before, after) {
        (Image::Shortcut(_), Image::Shortcut(icon)) => {
            let file = read_limited(path, MAX_ICON_BYTES)?;
            let temporary = Staged::create(path.parent().unwrap(), "lnk")?;
            let original_attributes = regular(path)?.file_attributes();
            Link::load(path)?.save_icon(icon, &temporary.0)?;
            if Link::load(&temporary.0)?.icon()? != *icon {
                return Err(io::Error::other(
                    "Không xác minh được biểu tượng trong bản tạm của shortcut.",
                ));
            }
            temporary.sync()?;
            if read_limited(path, MAX_ICON_BYTES)? != file || read(path, Kind::Shortcut)? != *before
            {
                return Err(io::Error::other(
                    "Shortcut đã đổi trong lúc chuẩn bị ghi. Hãy mở lại mục.",
                ));
            }
            set_flags(
                &temporary.0,
                SETTABLE_FLAGS,
                original_attributes & SETTABLE_FLAGS,
            )?;
            temporary.commit(path, true)?;
        }
        (
            Image::Folder {
                ini: old,
                read_only: old_flag,
            },
            Image::Folder {
                ini: new,
                read_only: new_flag,
            },
        ) => {
            let file = ini_path(path)?;
            if old != new {
                match new {
                    Some(ini) => {
                        let temporary = Staged::create(path, "tmp")?;
                        {
                            let mut file = OpenOptions::new().write(true).open(&temporary.0)?;
                            file.write_all(&ini.bytes)?;
                            file.sync_all()?;
                        }
                        set_flags(&temporary.0, INI_FLAGS, ini.attributes)?;
                        if read(path, Kind::Folder)? != *before {
                            return Err(io::Error::other(
                                "desktop.ini đã đổi trong lúc chuẩn bị ghi.",
                            ));
                        }
                        temporary.commit(&file, old.is_some())?;
                        set_flags(&file, INI_FLAGS, ini.attributes)?;
                    }
                    None => {
                        if read(path, Kind::Folder)? != *before {
                            return Err(io::Error::other("desktop.ini đã đổi trước khi xóa."));
                        }
                        fs::remove_file(file)?;
                    }
                }
            }
            if old_flag != new_flag {
                set_flags(
                    path,
                    FILE_ATTRIBUTE_READONLY,
                    if *new_flag {
                        FILE_ATTRIBUTE_READONLY
                    } else {
                        0
                    },
                )?;
            }
        }
        _ => return Err(io::Error::other("Kiểu mục không khớp mốc khôi phục.")),
    }
    Ok(())
}

fn set_flags(path: &Path, mask: u32, wanted: u32) -> io::Result<()> {
    let actual = regular(path)?.file_attributes();
    if actual & mask == wanted {
        return Ok(());
    }
    let changed = (actual & SETTABLE_FLAGS & !mask) | wanted;
    let flags = if changed == 0 {
        FILE_ATTRIBUTE_NORMAL
    } else {
        changed
    };
    let path = wide(path.as_os_str())?;
    // SAFETY: The path stays terminated through this call. Only the supported
    // attribute bits are passed so compression and encryption remain untouched.
    if unsafe { SetFileAttributesW(path.as_ptr(), flags) } == 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

struct Staged(PathBuf);

impl Staged {
    fn create(folder: &Path, extension: &str) -> io::Result<Self> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        for _ in 0..16 {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let path = folder.join(format!(".cw-icon-{}-{id}.{extension}", std::process::id()));
            wide(path.as_os_str())?;
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(_) => return Ok(Self(path)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::other(
            "Không đặt được tên tệp tạm trong thư mục đích.",
        ))
    }

    fn sync(&self) -> io::Result<()> {
        OpenOptions::new().write(true).open(&self.0)?.sync_all()
    }

    fn commit(&self, path: &Path, exists: bool) -> io::Result<()> {
        let staged = wide(self.0.as_os_str())?;
        let target = wide(path.as_os_str())?;
        // SAFETY: Both paths are terminated and in the same directory.
        // ReplaceFile preserves the existing file's security and named streams.
        let result = unsafe {
            if exists {
                ReplaceFileW(target.as_ptr(), staged.as_ptr(), null(), 0, null(), null())
            } else {
                MoveFileExW(staged.as_ptr(), target.as_ptr(), MOVEFILE_WRITE_THROUGH)
            }
        };
        if result == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

pub(super) fn refresh(path: &Path) -> io::Result<()> {
    for (event, path) in [
        (SHCNE_UPDATEITEM, path),
        (SHCNE_UPDATEDIR, path.parent().unwrap_or(path)),
    ] {
        let path = wide(path.as_os_str())?;
        // SAFETY: SHCNF_PATHW takes a live, terminated path for the call.
        unsafe { SHChangeNotify(event as i32, SHCNF_PATHW, path.as_ptr().cast(), null()) };
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};

    fn fixture() -> io::Result<PathBuf> {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let folder = std::env::temp_dir().join(format!(
            "cw-icon-test-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed),
        ));
        std::fs::create_dir(&folder)?;
        Ok(folder)
    }

    fn location(path: &Path, index: i32) -> io::Result<Location> {
        let mut path = wide(path.as_os_str())?;
        path.pop();
        Ok(Location { path, index })
    }

    #[test]
    fn real_shortcut_with_missing_target_round_trips_its_original_icon() -> io::Result<()> {
        let _apartment = super::super::com::Apartment::open()?;
        let dir = fixture()?;
        let link = dir.join("test.lnk");
        let missing_target = dir.join("never-created.exe");
        let original_icon = Location {
            path: Vec::new(),
            index: 0,
        };
        Link::create_fixture(&link, &missing_target, &original_icon)?;
        let original = read(&link, Kind::Shortcut)?;
        assert_eq!(original, Image::Shortcut(original_icon));
        let custom = Image::Shortcut(location(&dir.join("new.ico"), 0)?);
        write(&link, &original, &custom)?;
        assert_eq!(read(&link, Kind::Shortcut)?, custom);
        write(&link, &custom, &original)?;
        assert_eq!(read(&link, Kind::Shortcut)?, original);
        fs::remove_file(link)?;
        fs::remove_dir(dir)?;
        Ok(())
    }

    #[test]
    fn real_folder_preserves_existing_ini_and_removes_only_own_new_ini() -> io::Result<()> {
        let dir = fixture()?;
        let ini = dir.join("desktop.ini");
        let icon = dir.join("test.ico");
        let empty = read(&dir, Kind::Folder)?;
        let new = requested(&empty, &icon)?;
        write(&dir, &empty, &new)?;
        assert_eq!(read(&dir, Kind::Folder)?, new);
        write(&dir, &new, &empty)?;
        assert!(!ini.exists());
        let raw = b"; original\r\n[.ShellClassInfo]\r\nInfoTip=Keep me\r\nIconFile=old.ico\r\n";
        fs::write(&ini, raw)?;
        let original = read(&dir, Kind::Folder)?;
        let changed = requested(&original, &icon)?;
        write(&dir, &original, &changed)?;
        assert_eq!(read(&dir, Kind::Folder)?, changed);
        let text = decode_ini(&fs::read(&ini)?)?;
        assert!(text.contains("InfoTip=Keep me\r\n"));
        assert!(!text.contains("IconFile=old.ico"));
        write(&dir, &changed, &original)?;
        assert_eq!(read(&dir, Kind::Folder)?, original);
        assert_eq!(fs::read(&ini)?, raw);
        fs::remove_file(ini)?;
        fs::remove_dir(dir)?;
        Ok(())
    }

    #[test]
    fn reapply_after_a_shortcut_update_restores_the_new_baseline() -> io::Result<()> {
        use super::super::{Item, apply, restore, store::Journal};

        let _apartment = super::super::com::Apartment::open()?;
        let dir = fixture()?;
        let path = dir.join("app.lnk");
        let target = dir.join("app.exe");
        let icon = dir.join("sample.ico");
        let mut data = vec![0; 22 + 40 + 16 * 16 * 4 + 16 * 4];
        let image_len = (data.len() - 22) as u32;
        data[..14].copy_from_slice(&[0, 0, 1, 0, 1, 0, 16, 16, 0, 0, 1, 0, 32, 0]);
        data[14..18].copy_from_slice(&image_len.to_le_bytes());
        data[18] = 22;
        data[22] = 40;
        data[26] = 16;
        data[30] = 32;
        data[34] = 1;
        data[36] = 32;
        data[62..62 + 16 * 16 * 4].fill(255);
        fs::write(&icon, data)?;

        let first = location(&dir.join("first.ico"), 3)?;
        let updated = location(&dir.join("installer.ico"), -17)?;
        Link::create_fixture(&path, &target, &first)?;
        let item = Item {
            path: path.clone(),
            kind: Kind::Shortcut,
        };
        let journal = Journal::at(dir.clone())?;
        let mut records = journal.read()?;
        apply(&journal, &mut records, &item, &icon, false)?;
        assert_eq!(journal.read()?[&path].original, Image::Shortcut(first));

        Link::create_fixture(&path, &target, &updated)?;
        let current = read(&path, Kind::Shortcut)?;
        assert!(journal.read()?[&path].needs_reapply(&current));
        assert!(restore(&journal, &mut records, &item).is_err());
        apply(&journal, &mut records, &item, &icon, true)?;
        assert_eq!(
            journal.read()?[&path].original,
            Image::Shortcut(updated.clone())
        );
        fs::remove_file(&icon)?;
        restore(&journal, &mut records, &item)?;
        assert_eq!(read(&path, Kind::Shortcut)?, Image::Shortcut(updated));
        assert!(journal.read()?.is_empty());

        drop(journal);
        fs::remove_file(path)?;
        fs::remove_file(dir.join("icons.bin"))?;
        fs::remove_file(dir.join("icons.lock"))?;
        fs::remove_dir(dir)?;
        Ok(())
    }
}
