//! Explicit, confirmed installs. Download-only commands do not enter this module.
use super::{app_downloads, journal};
use customize_windows_core::app_list::AppList;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf, Prefix};
use std::process::Command;
use std::time::SystemTime;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Outcome {
    Installed,
    AlreadyInstalled,
}

pub(super) fn prepare(root: PathBuf) -> io::Result<PathBuf> {
    let local_drive = matches!(root.components().next(), Some(Component::Prefix(p)) if matches!(p.kind(), Prefix::Disk(_)));
    if !local_drive || !root.is_absolute() || !root.is_dir() {
        return Err(io::Error::other(
            "Hãy chọn một thư mục có sẵn trên ổ đĩa của máy.",
        ));
    }
    let help = app_downloads::winget()?
        .args(["install", "--help"])
        .stdout(std::process::Stdio::piped())
        .output()?;
    let text = String::from_utf8_lossy(&help.stdout);
    if !help.status.success()
        || ![
            "--location",
            "--no-upgrade",
            "--skip-dependencies",
            "--disable-interactivity",
        ]
        .iter()
        .all(|flag| text.contains(flag))
    {
        return Err(io::Error::other(
            "Cần cập nhật WinGet trong App Installer để chọn vị trí cài.",
        ));
    }
    Ok(root)
}

fn installed(id: &str) -> io::Result<bool> {
    let status = app_downloads::winget()?
        .args([
            "list",
            "--id",
            id,
            "--exact",
            "--source",
            "winget",
            "--disable-interactivity",
        ])
        .status()?;
    match status.code().map(|n| n as u32) {
        Some(0) => Ok(true),
        // APPINSTALLER_CLI_ERROR_NO_APPLICATIONS_FOUND. All other failures
        // mean the baseline is unknown and must not be treated as absent.
        Some(0x8a150014) => Ok(false),
        _ => Err(io::Error::other("Không đọc được trạng thái cài")),
    }
}

fn destination(root: &Path, id: &str) -> io::Result<PathBuf> {
    // Reuse the same identifier grammar as the backup parser before using
    // an imported ID as a single path component.
    AppList::default().add(id)?;
    let target = root.join(id);
    match fs::symlink_metadata(&target) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(target),
        Err(e) => Err(e),
        Ok(_) => Err(io::Error::other("Thư mục đích đã tồn tại")),
    }
}

fn install_command(id: &str, version: &str, target: &Path) -> io::Result<Command> {
    let mut cmd = app_downloads::winget()?;
    cmd.args([
        "install",
        "--id",
        id,
        "--exact",
        "--source",
        "winget",
        "--version",
        version,
        "--no-upgrade",
        "--skip-dependencies",
        "--disable-interactivity",
        "--location",
    ])
    .arg(target);
    Ok(cmd)
}

pub(super) fn install(root: &Path, id: &str) -> io::Result<Outcome> {
    if installed(id)? {
        return Ok(Outcome::AlreadyInstalled);
    }
    let version = app_downloads::resolve_package(id, true)?;
    let target = destination(root, id)?;
    let (dir, _lock) = journal::open_lock("apps-install.lock")?;
    let history = dir.join("install-history");
    fs::create_dir_all(&history)?;
    let stamp = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    let record = history.join(format!("{stamp}-{id}.txt"));
    let mut cmd = install_command(id, &version, &target)?;
    run_recorded(&record, id, &version, &target, || {
        let status = cmd.status()?;
        if !status.success() {
            return Err(io::Error::other(format!(
                "WinGet 0x{:08X}",
                status.code().unwrap_or(-1)
            )));
        }
        installed(id)
    })
}

fn run_recorded(
    record: &Path,
    id: &str,
    version: &str,
    target: &Path,
    run_and_check: impl FnOnce() -> io::Result<bool>,
) -> io::Result<Outcome> {
    let baseline = format!(
        "CWAI1\nid={id}\nversion={version}\ntarget={}\nprevious=absent\n",
        target.display()
    );
    let write = |state: &str| {
        journal::write_verified(record, format!("{baseline}state={state}\n").as_bytes())
    };
    write("pending")?;
    let result = run_and_check().and_then(|present| {
        if !present {
            return Err(io::Error::other("Chưa xác nhận đã cài"));
        }
        if !fs::read_dir(target).is_ok_and(|mut files| matches!(files.next(), Some(Ok(_)))) {
            return Err(io::Error::other("Đã cài, cần kiểm tra vị trí"));
        }
        Ok(Outcome::Installed)
    });
    match &result {
        Ok(_) => write("installed")?,
        Err(e) => write(&format!("check-required\nerror={e}"))?,
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "read-only WinGet preflight, requires App Installer and network"]
    fn real_install_preflight() {
        prepare(std::env::temp_dir()).unwrap();
        assert!(!installed("Example.ListProbeNotInstalled").unwrap());
        let version = app_downloads::resolve_package("Git.Git", true).unwrap();
        assert!(!version.is_empty());
    }

    #[test]
    fn location_is_one_argument_with_no_upgrade_or_override() {
        let target = Path::new(r"D:\Ứng dụng & Dev\Git.Git");
        let cmd = install_command("Git.Git", "2.50.1", target).unwrap();
        let args = cmd.get_args().collect::<Vec<_>>();
        assert_eq!(
            args,
            [
                "install",
                "--id",
                "Git.Git",
                "--exact",
                "--source",
                "winget",
                "--version",
                "2.50.1",
                "--no-upgrade",
                "--skip-dependencies",
                "--disable-interactivity",
                "--location",
                r"D:\Ứng dụng & Dev\Git.Git"
            ]
        );
    }

    #[test]
    fn separate_targets_and_journal_survive_partial_installation() {
        let dir = std::env::temp_dir().join(format!("cw-install-test-{}", std::process::id()));
        fs::create_dir(&dir).unwrap();
        let target = destination(&dir, "Git.Git").unwrap();
        assert_ne!(target, destination(&dir, "7zip.7zip").unwrap());
        assert!(destination(&dir, r"..\outside.app").is_err());
        let record = dir.join("attempt.txt");
        let run =
            |f: &dyn Fn() -> io::Result<bool>| run_recorded(&record, "Git.Git", "1", &target, f);
        assert!(run(&|| Ok(false)).is_err());
        assert!(run(&|| Ok(true)).is_err());
        assert!(
            fs::read_to_string(&record)
                .unwrap()
                .contains("check-required")
        );
        assert_eq!(
            run(&|| {
                assert!(fs::read_to_string(&record)?.contains("state=pending"));
                fs::create_dir(&target)?;
                fs::write(target.join("test.txt"), "sample")?;
                Ok(true)
            })
            .unwrap(),
            Outcome::Installed
        );
        assert!(destination(&dir, "Git.Git").is_err());
        assert!(
            fs::read_to_string(record)
                .unwrap()
                .contains("state=installed")
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn no_install_if_baseline_cannot_be_saved() {
        let result = run_recorded(Path::new(""), "Git.Git", "1", Path::new(""), || {
            panic!("must not run")
        });
        assert!(result.is_err());
    }
}
