//! Reviewed product pages and package-specific HTTPS installer URL prefixes.
//! The backup format carries only package IDs. Never accept URLs from an import.
pub struct App {
    pub name: &'static str,
    pub id: &'static str,
    pub category: &'static str,
    pub website: &'static str,
    pub installer_prefix: &'static str,
}

impl App {
    pub fn accepts_installer(&self, url: &str) -> bool {
        let Some(rest) = url.strip_prefix(self.installer_prefix) else {
            return false;
        };
        !rest.is_empty()
            && !rest.contains('\\')
            && !rest.chars().any(|c| c.is_control() || c.is_whitespace())
            && !rest.split(['/', '?', '#']).any(|s| matches!(s, "." | ".."))
            && !["%2e", "%2f", "%5c"]
                .iter()
                .any(|s| rest.to_ascii_lowercase().contains(s))
    }

    pub fn source(&self) -> &'static str {
        let prefix = &self.installer_prefix["https://".len()..];
        prefix
            .strip_suffix("/releases/download/")
            .unwrap_or_else(|| prefix.split('/').next().unwrap_or_default())
    }
}

pub fn find(id: &str) -> Option<&'static App> {
    CATALOG.iter().find(|app| app.id.eq_ignore_ascii_case(id))
}

macro_rules! catalog {
    ($($group:literal => [$(($name:literal, $id:literal, $website:literal, $prefix:literal),)+],)+) => {
        pub const CATEGORIES: &[&str] = &[$($group,)+];
        pub const CATALOG: &[App] = &[$($(App {
            category: $group, name: $name, id: $id,
            website: concat!("https://", $website),
            installer_prefix: concat!("https://", $prefix),
        },)+)+];
    };
}

catalog! {
    "Trình duyệt" => [
        ("Google Chrome", "Google.Chrome", "www.google.com/chrome/", "dl.google.com/dl/chrome/"),
        ("Firefox", "Mozilla.Firefox", "www.mozilla.org/firefox/", "download-installer.cdn.mozilla.net/pub/firefox/"),
        ("Brave", "Brave.Brave", "brave.com/download/", "github.com/brave/brave-browser/releases/download/"),
        ("Opera", "Opera.Opera", "www.opera.com/download", "get.geo.opera.com/pub/opera/desktop/"),
        ("Vivaldi", "Vivaldi.Vivaldi", "vivaldi.com/download/", "downloads.vivaldi.com/stable/"),
        ("Microsoft Edge", "Microsoft.Edge", "www.microsoft.com/edge/download", "download.microsoft.com/download/"),
    ],
    "Liên lạc" => [
        ("Discord", "Discord.Discord", "discord.com/download", "stable.dl2.discordapp.net/distro/app/stable/"),
        ("Telegram", "Telegram.TelegramDesktop", "desktop.telegram.org/", "github.com/telegramdesktop/tdesktop/releases/download/"),
        ("Zalo", "VNGCorp.Zalo", "zalo.me/pc", "res-zaloapp-aka-jpt.zdn.vn/win/"),
        ("Zoom", "Zoom.Zoom", "zoom.us/download", "zoom.us/client/"),
        ("Thunderbird", "Mozilla.Thunderbird", "www.thunderbird.net/", "download-installer.cdn.mozilla.net/pub/thunderbird/"),
        ("Slack", "SlackTechnologies.Slack", "slack.com/downloads/windows", "downloads.slack-edge.com/desktop-releases/windows/"),
        ("Microsoft Teams", "Microsoft.Teams", "www.microsoft.com/microsoft-teams/download-app", "teamsinstaller.public.onecdn.static.microsoft/production-windows-x64/"),
    ],
    "Văn phòng" => [
        ("LibreOffice", "TheDocumentFoundation.LibreOffice", "www.libreoffice.org/download/download-libreoffice/", "download.documentfoundation.org/libreoffice/stable/"),
        ("SumatraPDF", "SumatraPDF.SumatraPDF", "www.sumatrapdfreader.org/download-free-pdf-viewer", "www.sumatrapdfreader.org/dl/rel/"),
        ("Obsidian", "Obsidian.Obsidian", "obsidian.md/download", "github.com/obsidianmd/obsidian-releases/releases/download/"),
        ("Notion", "Notion.Notion", "www.notion.com/desktop", "desktop-release.notion-static.com/"),
        ("Adobe Acrobat Reader", "Adobe.Acrobat.Reader.64-bit", "get.adobe.com/reader/", "ardownload3.adobe.com/pub/adobe/acrobat/"),
        ("Foxit PDF Reader", "Foxit.FoxitReader", "www.foxit.com/pdf-reader/", "cdn01.foxitsoftware.com/product/reader/"),
    ],
    "Lưu trữ" => [
        ("OneDrive", "Microsoft.OneDrive", "www.microsoft.com/microsoft-365/onedrive/download", "oneclient.sfx.ms/Win/Installers/"),
        ("Google Drive", "Google.GoogleDrive", "www.google.com/drive/download/", "dl.google.com/release2/drive-file-stream/"),
        ("Dropbox", "Dropbox.Dropbox", "www.dropbox.com/install", "edge.dropboxstatic.com/dbx-releng/"),
        ("LocalSend", "LocalSend.LocalSend", "localsend.org/download", "github.com/localsend/localsend/releases/download/"),
    ],
    "Tiện ích" => [
        ("7-Zip", "7zip.7zip", "7-zip.org/download.html", "github.com/ip7z/7zip/releases/download/"),
        ("WinRAR", "RARLab.WinRAR", "www.rarlab.com/download.htm", "www.rarlab.com/rar/"),
        ("PowerToys", "Microsoft.PowerToys", "github.com/microsoft/PowerToys/releases", "github.com/microsoft/PowerToys/releases/download/"),
        ("Bitwarden", "Bitwarden.Bitwarden", "bitwarden.com/download/", "github.com/bitwarden/clients/releases/download/"),
        ("KeePassXC", "KeePassXCTeam.KeePassXC", "keepassxc.org/download/", "github.com/keepassxreboot/keepassxc/releases/download/"),
        ("Everything", "voidtools.Everything", "www.voidtools.com/downloads/", "www.voidtools.com/"),
        ("Rufus", "Rufus.Rufus", "rufus.ie/", "github.com/pbatard/rufus/releases/download/"),
        ("ShareX", "ShareX.ShareX", "getsharex.com/", "github.com/ShareX/ShareX/releases/download/"),
        ("Windows Terminal", "Microsoft.WindowsTerminal", "github.com/microsoft/terminal/releases", "github.com/microsoft/terminal/releases/download/"),
    ],
    "Lập trình" => [
        ("Notepad++", "Notepad++.Notepad++", "notepad-plus-plus.org/downloads/", "github.com/notepad-plus-plus/notepad-plus-plus/releases/download/"),
        ("Visual Studio Code", "Microsoft.VisualStudioCode", "code.visualstudio.com/download", "vscode.download.prss.microsoft.com/dbazure/download/stable/"),
        ("Git", "Git.Git", "gitforwindows.org/", "github.com/git-for-windows/git/releases/download/"),
        ("Node.js LTS", "OpenJS.NodeJS.LTS", "nodejs.org/en/download", "nodejs.org/dist/"),
        ("GitHub Desktop", "GitHub.GitHubDesktop", "desktop.github.com/", "desktop.githubusercontent.com/releases/"),
        ("Docker Desktop", "Docker.DockerDesktop", "www.docker.com/products/docker-desktop/", "desktop.docker.com/win/"),
        ("Python 3.13", "Python.Python.3.13", "www.python.org/downloads/windows/", "www.python.org/ftp/python/"),
        ("Postman", "Postman.Postman", "www.postman.com/downloads/", "dl.pstmn.io/download/version/"),
        ("JetBrains Toolbox", "JetBrains.Toolbox", "www.jetbrains.com/toolbox-app/", "download.jetbrains.com/toolbox/"),
    ],
    "Đồ họa" => [
        ("GIMP", "GIMP.GIMP.3", "www.gimp.org/downloads/", "download.gimp.org/gimp/"),
        ("Inkscape", "Inkscape.Inkscape", "inkscape.org/release/", "media.inkscape.org/dl/resources/file/"),
        ("Blender", "BlenderFoundation.Blender", "www.blender.org/download/", "download.blender.org/release/"),
        ("Krita", "KDE.Krita", "krita.org/en/download/", "download.kde.org/stable/krita/"),
        ("Figma", "Figma.Figma", "www.figma.com/downloads/", "desktop.figma.com/win/build/"),
    ],
    "Đa phương tiện" => [
        ("VLC", "VideoLAN.VLC", "www.videolan.org/vlc/", "download.videolan.org/pub/videolan/vlc/"),
        ("Spotify", "Spotify.Spotify", "www.spotify.com/download/windows/", "download.scdn.co/"),
        ("OBS Studio", "OBSProject.OBSStudio", "obsproject.com/download", "github.com/obsproject/obs-studio/releases/download/"),
        ("Audacity", "Audacity.Audacity", "www.audacityteam.org/download/windows/", "github.com/audacity/audacity/releases/download/"),
        ("HandBrake", "HandBrake.HandBrake", "handbrake.fr/downloads.php", "github.com/HandBrake/HandBrake/releases/download/"),
    ],
    "Trò chơi" => [
        ("Steam", "Valve.Steam", "store.steampowered.com/about/", "cdn.akamai.steamstatic.com/client/installer/"),
        ("Epic Games Launcher", "EpicGames.EpicGamesLauncher", "store.epicgames.com/download", "epicgames-download1.akamaized.net/Builds/UnrealEngineLauncher/Installers/"),
        ("GOG Galaxy", "GOG.Galaxy", "www.gog.com/galaxy", "content-system.gog.com/open_link/"),
        ("Ubisoft Connect", "Ubisoft.Connect", "www.ubisoft.com/ubisoft-connect", "static3.cdn.ubi.com/orbit/launcher_installer/"),
        ("EA app", "ElectronicArts.EADesktop", "www.ea.com/ea-app", "origin-a.akamaihd.net/EA-Desktop-Client-Download/"),
    ],
    "Hệ thống" => [
        ("Geekbench 6", "PrimateLabs.Geekbench.6", "www.geekbench.com/download/", "cdn.geekbench.com/"),
        ("CPU-Z", "CPUID.CPU-Z", "www.cpuid.com/softwares/cpu-z.html", "download.cpuid.com/cpu-z/"),
        ("Visual C++ Runtime x64", "Microsoft.VCRedist.2015+.x64", "learn.microsoft.com/cpp/windows/latest-supported-vc-redist", "download.visualstudio.microsoft.com/download/pr/"),
        (".NET Desktop Runtime 8", "Microsoft.DotNet.DesktopRuntime.8", "dotnet.microsoft.com/download/dotnet/8.0", "download.microsoft.com/download/"),
    ],
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_list::{AppList, LIMIT};

    #[test]
    fn catalog_entries_are_unique_and_portable() {
        for (i, app) in CATALOG.iter().enumerate() {
            assert!(
                !CATALOG[..i]
                    .iter()
                    .any(|other| other.id.eq_ignore_ascii_case(app.id))
            );
            assert!(app.website.starts_with("https://"));
            assert!(app.installer_prefix.ends_with('/'));
            assert!(app.accepts_installer(&format!("{}1.2/file%20name.exe", app.installer_prefix)));
        }
        for batch in CATALOG.chunks(LIMIT) {
            let mut list = AppList::default();
            for app in batch {
                list.add(app.id).unwrap();
            }
            assert_eq!(AppList::decode(&list.code()).unwrap(), list);
        }
    }

    #[test]
    fn restricts_shared_hosts_and_rejects_lookalikes() {
        let app = find("7zip.7zip").unwrap();
        assert!(app.accepts_installer(
            "https://github.com/ip7z/7zip/releases/download/26.06/7z2606-x64.msi"
        ));
        for url in [
            "http://github.com/ip7z/7zip/releases/download/setup.exe",
            "https://github.com.example.org/ip7z/7zip/releases/download/setup.exe",
            "https://github.com@evil.org/ip7z/7zip/releases/download/setup.exe",
            "https://github.com/someone/7zip/releases/download/setup.exe",
            "https://github.com/ip7z/7zip/releases/download/../../../other",
            "https://github.com/ip7z/7zip/releases/download/%2e%2E/other",
        ] {
            assert!(!app.accepts_installer(url));
        }
        assert!(find("Example.Custom").is_none());
        assert!(
            !find("Google.Chrome")
                .unwrap()
                .accepts_installer("https://dl.google.com/release2/drive-file-stream/setup.exe")
        );
    }
}
