//! Portable, offline app lists. CW1 aliases are permanent across releases.
use std::io;

pub const LIMIT: usize = 50;
pub const MAX_CODE: usize = 5200;

// Retain the original aliases. New entries use full IDs so older releases can import them.
const ALIASES: &[(&str, &str)] = &[
    ("7Z", "7zip.7zip"),
    ("CH", "Google.Chrome"),
    ("FF", "Mozilla.Firefox"),
    ("BR", "Brave.Brave"),
    ("DC", "Discord.Discord"),
    ("TG", "Telegram.TelegramDesktop"),
    ("ZA", "VNGCorp.Zalo"),
    ("ZM", "Zoom.Zoom"),
    ("VL", "VideoLAN.VLC"),
    ("SP", "Spotify.Spotify"),
    ("OB", "OBSProject.OBSStudio"),
    ("ST", "Valve.Steam"),
    ("PT", "Microsoft.PowerToys"),
    ("NP", "Notepad++.Notepad++"),
    ("VS", "Microsoft.VisualStudioCode"),
    ("GT", "Git.Git"),
    ("ND", "OpenJS.NodeJS.LTS"),
    ("WR", "RARLab.WinRAR"),
];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AppList(Vec<String>);

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

// Detect accidental edits and truncated pastes. This does not authenticate a sender.
fn checksum(body: &str) -> u32 {
    body.bytes().fold(0x811c9dc5, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(0x01000193)
    })
}

impl AppList {
    pub fn ids(&self) -> &[String] {
        &self.0
    }

    pub fn remove(&mut self, index: usize) {
        if index < self.0.len() {
            self.0.remove(index);
        }
    }

    pub fn add(&mut self, id: &str) -> io::Result<()> {
        if id.len() > 100
            || !id.contains('.')
            || id.split('.').any(|part| {
                !part.starts_with(|c: char| c.is_ascii_alphanumeric())
                    || !part
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"-_+".contains(&b))
            })
        {
            return Err(invalid(
                "Cần ID WinGet dạng NhàPhátHành.ỨngDụng, ví dụ Git.Git.",
            ));
        }
        if self.0.iter().any(|item| item.eq_ignore_ascii_case(id)) {
            return Err(invalid("Ứng dụng đã có trong danh sách."));
        }
        if self.0.len() >= LIMIT {
            return Err(invalid("Danh sách tối đa 50 ứng dụng."));
        }
        let exact = crate::app_catalog::find(id).map_or(id, |app| app.id);
        self.0.push(exact.to_owned());
        Ok(())
    }

    pub fn code(&self) -> String {
        let tokens = self
            .0
            .iter()
            .map(|id| {
                ALIASES
                    .iter()
                    .find(|(_, key)| key == id)
                    .map_or(id.as_str(), |item| item.0)
            })
            .collect::<Vec<_>>()
            .join(",");
        format!("CW1:{tokens}:{:08X}", checksum(&tokens))
    }

    pub fn decode(code: &str) -> io::Result<Self> {
        let bad = || invalid("Mã sao lưu sai hoặc thiếu. Hãy sao chép lại toàn bộ mã CW1.");
        let (body, check) = code
            .trim()
            .strip_prefix("CW1:")
            .and_then(|s| s.split_once(':'))
            .ok_or_else(bad)?;
        if code.len() > MAX_CODE
            || body.is_empty()
            || check.len() != 8
            || u32::from_str_radix(check, 16).ok() != Some(checksum(body))
        {
            return Err(bad());
        }
        let mut list = Self::default();
        for token in body.split(',') {
            let id = ALIASES
                .iter()
                .find(|item| item.0 == token)
                .map_or(token, |item| item.1);
            list.add(id)?;
        }
        Ok(list)
    }

    pub fn merged(&self, code: &str) -> io::Result<Self> {
        let mut next = self.clone();
        for id in Self::decode(code)?.ids() {
            if !self.0.iter().any(|old| old.eq_ignore_ascii_case(id)) {
                next.add(id)?;
            }
        }
        Ok(next)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cw1_codes_keep_their_meaning_across_versions() {
        let code = "CW1:CH,ZA,7Z:F6FAC8D0";
        let list = AppList::decode(code).unwrap();
        assert_eq!(list.ids(), &["Google.Chrome", "VNGCorp.Zalo", "7zip.7zip"]);
        assert_eq!(list.code(), code);
    }

    #[test]
    fn portable_presets_and_custom_ids() {
        let mut list = AppList::default();
        for (_, id) in ALIASES {
            list.add(id).unwrap();
        }
        list.add("Vendor.Custom_App-1").unwrap();
        assert!(list.code().starts_with("CW1:7Z,CH,FF,"));
        assert_eq!(AppList::decode(&list.code()).unwrap(), list);
        let mut local = AppList::default();
        local.add("google.chrome").unwrap();
        let merged = local.merged(&list.code()).unwrap();
        assert_eq!(merged.ids()[0], "Google.Chrome");
        assert_eq!(merged.ids().len(), list.ids().len());
        assert!(merged.code().len() < MAX_CODE);
    }

    #[test]
    fn rejects_bad_codes_and_unsafe_ids_even_with_valid_checksum() {
        for body in [
            "",
            "-x.y",
            "a..b",
            "a.b --force",
            "a.b/c",
            "a.b\\c",
            "a.b&cmd",
            "a.b\nc.d",
            "a.b,a.B",
            "GT,Git.Git",
            "ZZ",
            "GT,",
        ] {
            assert!(AppList::decode(&format!("CW1:{body}:{:08X}", checksum(body))).is_err());
        }
        let mut list = AppList::default();
        list.add("Git.Git").unwrap();
        let code = list.code();
        for bad in [
            code.replace("GT", "VS"),
            code.replace("CW1", "CW2"),
            code[..code.len() - 1].to_string(),
        ] {
            assert!(list.merged(&bad).is_err());
        }
    }

    #[test]
    fn full_list_round_trips_and_merge_is_atomic() {
        let mut list = AppList::default();
        for i in 0..LIMIT {
            list.add(&format!("a.{i:098}")).unwrap();
        }
        assert!(list.code().len() <= MAX_CODE);
        assert_eq!(AppList::decode(&list.code()).unwrap(), list);
        let mut other = AppList::default();
        other.add("Git.Git").unwrap();
        assert!(other.merged(&list.code()).is_err());
        assert_eq!(other.ids(), &["Git.Git"]);
    }
}
