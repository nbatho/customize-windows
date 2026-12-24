//! Local app list, WinGet metadata and download-only operations.
use std::ffi::OsString;
use std::fs;
use std::io::{self, Read};
use std::os::windows::ffi::OsStringExt;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::ptr::null_mut;
use std::time::SystemTime;

use customize_windows_core::app_catalog::{self, App};
use customize_windows_core::app_list::{AppList, MAX_CODE};
use windows_sys::Win32::System::Com::CoTaskMemFree;
use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;
use windows_sys::Win32::UI::Shell::{
    FOLDERID_Downloads, FOLDERID_LocalAppData, SHGetKnownFolderPath,
};
use windows_sys::core::GUID;

use super::journal;

const FILE: &str = "apps-v1.txt";
const LOCK: &str = "apps.lock";

fn read_list(path: &Path) -> io::Result<AppList> {
    let file = match fs::File::open(path) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(AppList::default()),
        Err(e) => return Err(e),
    };
    let mut code = String::new();
    file.take(MAX_CODE as u64 + 1).read_to_string(&mut code)?;
    if code == AppList::default().code() {
        return Ok(AppList::default());
    }
    AppList::decode(&code)
}

pub(super) fn load() -> io::Result<AppList> {
    let (dir, _lock) = journal::open_lock(LOCK)?;
    read_list(&dir.join(FILE))
}

pub(super) fn save(previous: &AppList, next: &AppList) -> io::Result<()> {
    let (dir, _lock) = journal::open_lock(LOCK)?;
    let path = dir.join(FILE);
    if read_list(&path)? != *previous {
        return Err(io::Error::other("Danh sách đã thay đổi. Hãy mở lại tab."));
    }
    journal::write_verified(&path, next.code().as_bytes())
}

fn known_folder(id: &GUID) -> io::Result<PathBuf> {
    let mut ptr = null_mut();
    // SAFETY: The shell returns a task-allocated NUL-terminated path for the
    // current user. Copy before freeing it, including any allocation on error.
    unsafe {
        let hr = SHGetKnownFolderPath(id, 0, null_mut(), &mut ptr);
        let result = if hr >= 0 && !ptr.is_null() {
            let mut len = 0;
            while *ptr.add(len) != 0 {
                len += 1;
            }
            let path = OsString::from_wide(std::slice::from_raw_parts(ptr, len));
            Ok(PathBuf::from(path))
        } else {
            Err(io::Error::other(
                "Không tìm thấy thư mục người dùng Windows.",
            ))
        };
        CoTaskMemFree(ptr.cast());
        result
    }
}

pub(super) fn winget() -> io::Result<Command> {
    // Use the Windows app execution alias, never a program from the current directory.
    let alias = known_folder(&FOLDERID_LocalAppData)?.join(r"Microsoft\WindowsApps\winget.exe");
    let mut cmd = Command::new(alias);
    cmd.creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Ok(cmd)
}

pub(super) fn prepare(selected: Option<PathBuf>) -> io::Result<PathBuf> {
    if !winget()?
        .args(["download", "--help"])
        .status()
        .is_ok_and(|s| s.success())
    {
        return Err(io::Error::other(
            "Hãy cài hoặc cập nhật App Installer và bật lệnh winget.exe.",
        ));
    }
    let root = if let Some(path) = selected {
        if !path.is_dir() {
            return Err(io::Error::other("Thư mục tải không còn khả dụng."));
        }
        path
    } else {
        let path = known_folder(&FOLDERID_Downloads)?.join("CustomizeWindows");
        fs::create_dir_all(&path)?;
        path
    };
    Ok(root)
}

fn checked_version<'a>(app: Option<&App>, details: &'a str) -> io::Result<&'a str> {
    let invalid = || io::Error::other("Không rõ nguồn bộ cài");
    // Reject ambiguous fields, including metadata that mimics installer lines.
    let field = |prefix: &str| {
        let mut values = details.lines().filter_map(|line| line.strip_prefix(prefix));
        let value = values.next().ok_or_else(invalid)?.trim();
        if value.is_empty() || values.next().is_some() {
            return Err(invalid());
        }
        Ok(value)
    };
    let version = field("Version:")?;
    let url = field("  Installer Url:")?;
    let hash = field("  Installer SHA256:")?;
    if !url.starts_with("https://") || app.is_some_and(|app| !app.accepts_installer(url)) {
        return Err(io::Error::other("Nguồn tải đã thay đổi"));
    }
    if !version.starts_with(|c: char| c.is_ascii_alphanumeric())
        || !version
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b".-+_".contains(&c))
        || hash.len() != 64
        || !hash.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(invalid());
    }
    Ok(version)
}

fn resolve(app: &App) -> io::Result<String> {
    resolve_package(app.id, false)
}

pub(super) fn resolve_package(id: &str, custom_location: bool) -> io::Result<String> {
    let output = winget()?
        .args([
            "show",
            "--source",
            "winget",
            "--id",
            id,
            "--exact",
            "--disable-interactivity",
            "--output-locale",
            "en-US",
        ])
        .stdout(Stdio::piped())
        .output()?;
    if !output.status.success() {
        return Err(io::Error::other("Kiểm tra mạng và WinGet"));
    }
    let details = String::from_utf8_lossy(&output.stdout);
    let version = checked_version(app_catalog::find(id), &details)?;
    if custom_location && !supports_location(&details) {
        return Err(io::Error::other("Chưa hỗ trợ chọn vị trí"));
    }
    Ok(version.to_owned())
}

// WinGet has default location switches for these installer families. An
// individual installer can still ignore its switch, so verify after install.
fn supports_location(details: &str) -> bool {
    let mut types = details
        .lines()
        .filter_map(|line| line.strip_prefix("  Installer Type: "));
    matches!(
        types.next(),
        Some("inno" | "nullsoft" | "msi" | "wix" | "burn")
    ) && types.next().is_none()
}

fn download_command(id: &str, dir: &Path, version: Option<&str>) -> io::Result<Command> {
    let mut cmd = winget()?;
    cmd.args([
        "download",
        "--id",
        id,
        "--exact",
        "--source",
        "winget",
        "--disable-interactivity",
        "--download-directory",
    ])
    .arg(dir);
    // Pin the version checked above and exclude dependencies with unrelated origins.
    // WinGet performs its normal installer hash check.
    if let Some(version) = version {
        cmd.args(["--version", version, "--skip-dependencies"]);
    }
    Ok(cmd)
}

fn verify(dir: &Path) -> io::Result<()> {
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_file()
            && entry.metadata()?.len() > 0
            && !entry
                .path()
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("yaml"))
        {
            return Ok(());
        }
    }
    Err(io::Error::other("Thiếu bộ cài"))
}

pub(super) fn download(root: &Path, id: &str) -> io::Result<()> {
    let version = app_catalog::find(id).map(resolve).transpose()?;
    // Only validated IDs from AppList. A fresh directory prevents false positives
    // from older files and preserves any prior or interrupted download.
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_millis();
    let dir = root.join(format!("{id}-{stamp}"));
    fs::create_dir(&dir)?;
    let status = download_command(id, &dir, version.as_deref())?.status()?;
    if !status.success() {
        return Err(io::Error::other(format!(
            "WinGet 0x{:08X}",
            status.code().unwrap_or(-1)
        )));
    }
    verify(&dir)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "queries live WinGet metadata for the whole built-in catalog"]
    fn real_catalog_sources() {
        let mut failures = Vec::new();
        for app in app_catalog::CATALOG {
            if let Err(error) = resolve(app) {
                failures.push(format!("{} - {error}", app.id));
            }
        }
        assert!(failures.is_empty(), "{failures:?}");
    }

    #[test]
    fn catalog_requires_unique_origin_version_and_checksum() {
        let app = app_catalog::find("Git.Git").unwrap();
        let details = format!(
            "Version: 2.50.1\r\nInstaller:\r\n  Installer Url: {}v2.50.1/setup.exe\r\n  Installer SHA256: {}",
            app.installer_prefix,
            "a".repeat(64)
        );
        let version = checked_version(Some(app), &details).unwrap();
        let cmd = download_command(app.id, Path::new("test"), Some(version)).unwrap();
        assert_eq!(
            cmd.get_args()
                .skip(cmd.get_args().len() - 3)
                .collect::<Vec<_>>(),
            ["--version", "2.50.1", "--skip-dependencies"]
        );
        for invalid in [
            details.replace("github.com", "github.com.example.org"),
            details.replace("2.50.1", "--force"),
            details.replace("SHA256", "MD5"),
            format!("{details}\n{details}"),
        ] {
            assert!(checked_version(Some(app), &invalid).is_err());
        }
    }

    #[test]
    fn only_known_location_switches_allow_custom_installation() {
        for kind in ["inno", "nullsoft", "msi", "wix", "burn"] {
            assert!(supports_location(&format!(
                "Installer:\r\n  Installer Type: {kind}\r\n"
            )));
        }
        for kind in [
            "exe",
            "msix",
            "portable",
            "zip",
            "unknown",
            "inno\n  Installer Type: msi",
        ] {
            assert!(!supports_location(&format!("  Installer Type: {kind}")));
        }
    }

    #[test]
    #[ignore = "requires network and WinGet, downloads 7-Zip into a temporary folder"]
    fn real_winget_download() {
        assert!(
            winget()
                .unwrap()
                .args(["download", "--help"])
                .status()
                .unwrap()
                .success()
        );
        assert!(known_folder(&FOLDERID_Downloads).unwrap().is_absolute());
        let root = std::env::temp_dir().join(format!("cw winget test {}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let result = download(&root, "7zip.7zip");
        fs::remove_dir_all(root).unwrap();
        result.unwrap();
    }

    #[test]
    fn only_download_exact_id_from_winget() {
        let cmd = download_command("Vendor.Example", Path::new(r"C:\Test Folder"), None).unwrap();
        assert!(Path::new(cmd.get_program()).is_absolute());
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            [
                "download",
                "--id",
                "Vendor.Example",
                "--exact",
                "--source",
                "winget",
                "--disable-interactivity",
                "--download-directory",
                r"C:\Test Folder"
            ]
        );
    }

    #[test]
    fn storage_roundtrip_and_download_verification() {
        let dir = std::env::temp_dir().join(format!("cw-app-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join(FILE);
        let mut list = read_list(&path).unwrap();
        assert!(verify(&dir).is_err());
        fs::write(dir.join("app.yaml"), "metadata").unwrap();
        fs::write(dir.join("app.exe"), []).unwrap();
        assert!(verify(&dir).is_err());
        fs::write(dir.join("app.exe"), "test").unwrap();
        verify(&dir).unwrap();
        list.add("Git.Git").unwrap();
        for next in [list, AppList::default()] {
            journal::write_verified(&path, next.code().as_bytes()).unwrap();
            assert_eq!(read_list(&path).unwrap(), next);
        }
        fs::write(&path, "bad").unwrap();
        assert!(read_list(&path).is_err());
        fs::remove_dir_all(dir).unwrap();
    }
}
