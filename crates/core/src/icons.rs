use std::io;
use std::path::PathBuf;

pub const MAX_ICON_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_INI_BYTES: usize = 256 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Shortcut,
    Folder,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Location {
    pub path: Vec<u16>,
    pub index: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ini {
    pub bytes: Vec<u8>,
    pub attributes: u32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Image {
    Shortcut(Location),
    Folder { ini: Option<Ini>, read_only: bool },
}

impl Image {
    pub fn kind(&self) -> Kind {
        match self {
            Self::Shortcut(_) => Kind::Shortcut,
            Self::Folder { .. } => Kind::Folder,
        }
    }

    fn between(&self, before: &Self, after: &Self) -> bool {
        match (self, before, after) {
            (
                Self::Folder {
                    ini: actual,
                    read_only,
                },
                Self::Folder {
                    ini: old,
                    read_only: old_flag,
                },
                Self::Folder {
                    ini: new,
                    read_only: new_flag,
                },
            ) => {
                if read_only != old_flag && read_only != new_flag {
                    return false;
                }
                match (actual, old, new) {
                    (Some(actual), Some(old), Some(new)) => {
                        (actual.bytes == old.bytes || actual.bytes == new.bytes)
                            && (actual.attributes == old.attributes
                                || actual.attributes == new.attributes)
                    }
                    _ => actual == old || actual == new,
                }
            }
            _ => self == before || self == after,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
    pub path: PathBuf,
    pub icon: PathBuf,
    pub original: Image,
    pub expected: Image,
    pub previous: Option<Image>,
}

impl Record {
    pub fn can_restore(&self, current: &Image) -> bool {
        current == &self.original
            || self
                .previous
                .as_ref()
                .map_or(current == &self.expected, |before| {
                    current.between(before, &self.expected)
                })
    }

    pub fn needs_reapply(&self, current: &Image) -> bool {
        self.previous.is_none()
            && self.expected.kind() == Kind::Shortcut
            && current.kind() == Kind::Shortcut
            && current != &self.expected
    }
}

pub fn is_ico(bytes: &[u8]) -> bool {
    if bytes.len() > MAX_ICON_BYTES || !bytes.starts_with(&[0, 0, 1, 0]) {
        return false;
    }
    let Some(count) = bytes.get(4..6) else {
        return false;
    };
    let count = u16::from_le_bytes([count[0], count[1]]) as usize;
    let directory_end = 6 + 16 * count;
    if !(1..=256).contains(&count) || directory_end > bytes.len() {
        return false;
    }
    bytes[6..directory_end].chunks_exact(16).all(|entry| {
        let number = |start| {
            u32::from_le_bytes([
                entry[start],
                entry[start + 1],
                entry[start + 2],
                entry[start + 3],
            ]) as usize
        };
        let length = number(8);
        let offset = number(12);
        length != 0
            && offset >= directory_end
            && offset
                .checked_add(length)
                .is_some_and(|end| end <= bytes.len())
    })
}

pub fn update_ini(input: &str, icon_path: &str) -> io::Result<String> {
    if input.contains('\0') || icon_path.contains(['\0', '\n', '\r', ',', '%']) {
        return Err(io::Error::other(
            "Đường dẫn hoặc nội dung desktop.ini không phù hợp.",
        ));
    }
    let mut output = String::new();
    let mut in_info = false;
    let mut found_info = false;
    let add_icon = |target: &mut String| {
        if !target.is_empty() && !target.ends_with('\n') {
            target.push_str("\r\n");
        }
        target.push_str("IconResource=");
        target.push_str(icon_path);
        target.push_str(",0\r\n");
    };
    for line in input.split_inclusive('\n') {
        let text = line.trim();
        if text.starts_with('[') && text.ends_with(']') {
            if in_info {
                add_icon(&mut output);
            }
            in_info = text.eq_ignore_ascii_case("[.ShellClassInfo]");
            if in_info && found_info {
                return Err(io::Error::other(
                    "desktop.ini chứa nhiều mục .ShellClassInfo.",
                ));
            }
            found_info |= in_info;
        }
        if in_info
            && text.split_once('=').is_some_and(|(key, _)| {
                ["IconResource", "IconFile", "IconIndex"]
                    .iter()
                    .any(|name| key.trim().eq_ignore_ascii_case(name))
            })
        {
            continue;
        }
        output.push_str(line);
    }
    if !found_info {
        if !output.is_empty() && !output.ends_with('\n') {
            output.push_str("\r\n");
        }
        output.push_str("[.ShellClassInfo]\r\n");
    }
    if in_info || !found_info {
        add_icon(&mut output);
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_only_icon_keys_in_shell_class_info() {
        let ini = "; ghi chú\r\n[.shellclassinfo]\r\nInfoTip=Nhạc\r\nIconFile=old.ico\r\nIconIndex=4\r\n[ViewState]\r\nIconFile=keep\r\n";
        let result = update_ini(ini, "C:\\Ảnh\\nhạc.ico").unwrap();
        assert_eq!(
            result,
            "; ghi chú\r\n[.shellclassinfo]\r\nInfoTip=Nhạc\r\nIconResource=C:\\Ảnh\\nhạc.ico,0\r\n[ViewState]\r\nIconFile=keep\r\n"
        );
    }

    #[test]
    fn interrupted_folder_restore_accepts_only_its_own_old_and_new_values() {
        let folder = |value: u8, attributes: u32, read_only| Image::Folder {
            ini: Some(Ini {
                bytes: vec![value],
                attributes,
            }),
            read_only,
        };
        let old = folder(1, 0, false);
        let new = folder(2, 6, true);
        assert!(folder(2, 0, false).between(&old, &new));
        assert!(!folder(3, 6, true).between(&old, &new));
    }

    #[test]
    fn rejects_ico_entries_that_exceed_the_file() {
        let mut bytes = vec![0; 23];
        bytes[2] = 1;
        bytes[4] = 1;
        bytes[14] = 1;
        bytes[18] = 22;
        assert!(is_ico(&bytes));
        bytes[14] = 2;
        assert!(!is_ico(&bytes));
    }
}
