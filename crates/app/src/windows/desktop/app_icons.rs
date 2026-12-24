//! Offline app icons keyed by canonical WinGet ID, independent of paging or sorting.
macro_rules! icons {
    ($($id:literal),+ $(,)?) => {
        pub(super) fn lookup(id: &str) -> Option<&'static [u8]> {
            match id {
                $($id => Some(include_bytes!(concat!("../../../assets/desktop/apps/", $id, ".bgra"))),)+
                _ => None,
            }
        }
    };
}

icons! {
    "7zip.7zip",
    "Adobe.Acrobat.Reader.64-bit",
    "Audacity.Audacity",
    "Bitwarden.Bitwarden",
    "BlenderFoundation.Blender",
    "Brave.Brave",
    "CPUID.CPU-Z",
    "Discord.Discord",
    "Docker.DockerDesktop",
    "Dropbox.Dropbox",
    "ElectronicArts.EADesktop",
    "EpicGames.EpicGamesLauncher",
    "Figma.Figma",
    "Foxit.FoxitReader",
    "GIMP.GIMP.3",
    "GOG.Galaxy",
    "Git.Git",
    "GitHub.GitHubDesktop",
    "Google.Chrome",
    "Google.GoogleDrive",
    "HandBrake.HandBrake",
    "Inkscape.Inkscape",
    "JetBrains.Toolbox",
    "KDE.Krita",
    "KeePassXCTeam.KeePassXC",
    "LocalSend.LocalSend",
    "Microsoft.DotNet.DesktopRuntime.8",
    "Microsoft.Edge",
    "Microsoft.OneDrive",
    "Microsoft.PowerToys",
    "Microsoft.Teams",
    "Microsoft.VCRedist.2015+.x64",
    "Microsoft.VisualStudioCode",
    "Microsoft.WindowsTerminal",
    "Mozilla.Firefox",
    "Mozilla.Thunderbird",
    "Notepad++.Notepad++",
    "Notion.Notion",
    "OBSProject.OBSStudio",
    "Obsidian.Obsidian",
    "OpenJS.NodeJS.LTS",
    "Opera.Opera",
    "Postman.Postman",
    "PrimateLabs.Geekbench.6",
    "Python.Python.3.13",
    "RARLab.WinRAR",
    "Rufus.Rufus",
    "ShareX.ShareX",
    "SlackTechnologies.Slack",
    "Spotify.Spotify",
    "SumatraPDF.SumatraPDF",
    "Telegram.TelegramDesktop",
    "TheDocumentFoundation.LibreOffice",
    "Ubisoft.Connect",
    "VNGCorp.Zalo",
    "Valve.Steam",
    "VideoLAN.VLC",
    "Vivaldi.Vivaldi",
    "Zoom.Zoom",
    "voidtools.Everything",
}

#[cfg(test)]
mod tests {
    use super::*;
    use customize_windows_core::app_catalog::CATALOG;

    #[test]
    fn each_catalog_entry_has_a_distinct_premultiplied_icon() {
        let mut seen = std::collections::HashSet::new();
        for app in CATALOG {
            let image = lookup(app.id).expect(app.id);
            assert_eq!(&image[..8], &[32, 0, 0, 0, 32, 0, 0, 0], "{}", app.id);
            assert_eq!(image.len(), 8 + 32 * 32 * 4);
            let mut pixels = image[8..].chunks_exact(4);
            assert!(pixels.clone().any(|px| px[3] > 128), "{}", app.id);
            assert!(
                pixels.all(|px| px[..3].iter().all(|&c| c <= px[3])),
                "{}",
                app.id
            );
            assert!(seen.insert(image), "{}", app.id);
        }
        assert!(lookup("Vendor.Custom").is_none());
    }
}
