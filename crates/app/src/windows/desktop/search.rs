//! Instant Ctrl+K setting search index with Vietnamese diacritic-insensitive matching.

use super::paint::Icon;
use super::{
    Page, TASKBAR_APPS_GROUP, TASKBAR_BACKGROUND_GROUP, TASKBAR_DISPLAY_GROUP, TASKBAR_DOCK_GROUP,
    TASKBAR_MONITORS_GROUP, TASKBAR_RULES_GROUP,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ActionKind {
    ToggleTaskbarAutoHide,
    ToggleTaskbarTransparency,
    ToggleTaskbarFastReveal,
    ToggleTaskbarAltTab,
    ToggleTaskbarClockSeconds,
    ToggleWmCenter,
    ToggleWmTopmost,
    ToggleWmSmartMax,
    Navigate(Page),
    NavigateTaskbarGroup(usize),
}

#[derive(Clone, Copy)]
pub(super) struct Entry {
    pub title: &'static str,
    pub subtitle: &'static str,
    pub page_tag: &'static str,
    pub icon: Icon,
    pub keywords: &'static str,
    pub action: ActionKind,
}

pub(super) const ENTRIES: &[Entry] = &[
    Entry {
        title: "Kính mờ cho File Explorer, Start Menu và bảng hệ thống",
        subtitle: "Chỉ làm mờ nền, giữ nguyên nội dung cửa sổ.",
        page_tag: "Trang chủ  ›  Kính mờ",
        icon: Icon::Sparkles,
        keywords: "acrylic glass blur win+a win+n thong bao lich ban kinh lam nhoe cai dat nhanh thanh ben danh sach tep",
        action: ActionKind::Navigate(Page::Glass),
    },
    Entry {
        title: "Tự động ẩn Taskbar",
        subtitle: "Ẩn thanh tác vụ khi không di chuột tới cạnh màn hình.",
        page_tag: "Trang chủ  ›  Thanh tác vụ",
        icon: Icon::EyeOff,
        keywords: "tu an auto hide taskbar thanh tac vu",
        action: ActionKind::ToggleTaskbarAutoHide,
    },
    Entry {
        title: "Độ trong suốt cửa sổ",
        subtitle: "Đặt mức theo tiêu điểm, ứng dụng hoặc Alt + con lăn chuột.",
        page_tag: "Trang chủ  ›  Trong suốt",
        icon: Icon::Opacity,
        keywords: "opacity transparency do mo cua so focus alt wheel con lan chuot .exe",
        action: ActionKind::Navigate(Page::Transparency),
    },
    Entry {
        title: "Hiệu ứng trong suốt",
        subtitle: "Bật hoặc tắt hiệu ứng kính mờ toàn hệ thống Windows.",
        page_tag: "Trang chủ  ›  Thanh tác vụ",
        icon: Icon::Sparkles,
        keywords: "trong suot transparency acrylic kinh mo taskbar",
        action: ActionKind::ToggleTaskbarTransparency,
    },
    Entry {
        title: "Hiện nhanh Taskbar",
        subtitle: "Chạm cạnh màn hình khi tự ẩn. Bấm Áp dụng để xác nhận.",
        page_tag: "Trang chủ  ›  Thanh tác vụ",
        icon: Icon::Bolt,
        keywords: "fast reveal tu an chuot mep man hinh",
        action: ActionKind::ToggleTaskbarFastReveal,
    },
    Entry {
        title: "Hiện Taskbar sau Alt+Tab",
        subtitle: "Hiện thanh tác vụ khi chuyển cửa sổ. Cần bật tự ẩn trước.",
        page_tag: "Trang chủ  ›  Thanh tác vụ",
        icon: Icon::Keyboard,
        keywords: "alt tab alttab switch tu an",
        action: ActionKind::ToggleTaskbarAltTab,
    },
    Entry {
        title: "Hiển thị giây đồng hồ khay",
        subtitle: "Hiện giây trên đồng hồ thanh tác vụ (ShowSecondsInSystemClock).",
        page_tag: "Trang chủ  ›  Thanh tác vụ",
        icon: Icon::Clock,
        keywords: "giay dong ho seconds clock khay taskbar",
        action: ActionKind::ToggleTaskbarClockSeconds,
    },
    Entry {
        title: "Tự căn giữa cửa sổ mới",
        subtitle: "Tự căn giữa cửa sổ mới, với mức gần toàn màn hình 98%.",
        page_tag: "Trang chủ  ›  Quản lý cửa sổ",
        icon: Icon::Monitor,
        keywords: "can giua cua so window manager auto center resize",
        action: ActionKind::ToggleWmCenter,
    },
    Entry {
        title: "Ghim cửa sổ nổi trên cùng",
        subtitle: "Phím tắt Ctrl+Alt+T bật/tắt Always on Top an toàn.",
        page_tag: "Trang chủ  ›  Quản lý cửa sổ",
        icon: Icon::Bolt,
        keywords: "ghim cua so always on top topmost ctrl alt t",
        action: ActionKind::ToggleWmTopmost,
    },
    Entry {
        title: "Mở rộng có lề (Smart Maximize)",
        subtitle: "Phím tắt Ctrl+Alt+M phóng to cửa sổ chừa lề thoáng.",
        page_tag: "Trang chủ  ›  Quản lý cửa sổ",
        icon: Icon::Sparkles,
        keywords: "mo rong co le smart maximize gap ctrl alt m",
        action: ActionKind::ToggleWmSmartMax,
    },
    Entry {
        title: "Hiển thị Taskbar",
        subtitle: "Màu nhấn, hoạt ảnh, huy hiệu, Show Desktop, Aero Peek và End Task.",
        page_tag: "Trang chủ  ›  Thanh tác vụ",
        icon: Icon::Taskbar,
        keywords: "taskbar aero peek end task show desktop mau nhan hoat anh animations badges huy hieu",
        action: ActionKind::NavigateTaskbarGroup(TASKBAR_DISPLAY_GROUP),
    },
    Entry {
        title: "Taskbar trên màn hình phụ và menu",
        subtitle: "Chọn nút hiện trên màn hình phụ, độ trễ hình thu nhỏ và số mục Jump List.",
        page_tag: "Trang chủ  ›  Thanh tác vụ",
        icon: Icon::Monitor,
        keywords: "man phu da man hinh multimonitor jump list thumbnail hover",
        action: ActionKind::NavigateTaskbarGroup(TASKBAR_MONITORS_GROUP),
    },
    Entry {
        title: "Quy tắc tự ẩn Taskbar",
        subtitle: "Mở các quy tắc né cửa sổ, tự ẩn khi phóng to hoặc toàn màn hình và phím tắt tự ẩn.",
        page_tag: "Trang chủ  ›  Thanh tác vụ",
        icon: Icon::EyeOff,
        keywords: "quy tac intelligent hide dodge fullscreen hotkey phim tat ne cua so",
        action: ActionKind::NavigateTaskbarGroup(TASKBAR_RULES_GROUP),
    },
    Entry {
        title: "Nền Taskbar theo ứng dụng",
        subtitle: "Chọn tệp .exe để đặt mức nền và viền riêng cho ứng dụng.",
        page_tag: "Trang chủ  ›  Thanh tác vụ",
        icon: Icon::Sparkles,
        keywords: "quy tac theo ung dung exe app rules",
        action: ActionKind::NavigateTaskbarGroup(TASKBAR_APPS_GROUP),
    },
    Entry {
        title: "Dock nổi và kích thước Taskbar",
        subtitle: "Bo góc, chỉnh lề, chiều cao, kích thước biểu tượng và nút.",
        page_tag: "Trang chủ  ›  Thanh tác vụ",
        icon: Icon::Taskbar,
        keywords: "dock noi bo goc khoang cach chieu cao co icon kich thuoc bo cuc",
        action: ActionKind::NavigateTaskbarGroup(TASKBAR_DOCK_GROUP),
    },
    Entry {
        title: "Nền Taskbar trong suốt và thích ứng",
        subtitle: "Chỉnh độ đậm nền, viền và các mức theo cửa sổ đang dùng.",
        page_tag: "Trang chủ  ›  Thanh tác vụ",
        icon: Icon::Sparkles,
        keywords: "nen thanh tac vu background transparent adaptive dynamic do mo vien phong to",
        action: ActionKind::NavigateTaskbarGroup(TASKBAR_BACKGROUND_GROUP),
    },
    Entry {
        title: "Ứng dụng ngoại lệ Quản lý cửa sổ",
        subtitle: "Thêm hoặc xóa tiến trình (.exe) bỏ qua khi tự căn giữa cửa sổ mới.",
        page_tag: "Trang chủ  ›  Quản lý cửa sổ",
        icon: Icon::EyeOff,
        keywords: "ngoai le excluded process window manager quan ly cua so bo qua exe",
        action: ActionKind::Navigate(Page::WindowManager),
    },
    Entry {
        title: "Tải ứng dụng từ mã sao lưu",
        subtitle: "Chọn ứng dụng, sao chép mã và tải các bộ cài trên máy mới.",
        page_tag: "Trang chủ  ›  Tải ứng dụng",
        icon: Icon::Sparkles,
        keywords: "winget backup code list app danh sach kho bo cai nguon chinh thuc winutil vi tri cai dat thu muc noi tai install location",
        action: ActionKind::Navigate(Page::Apps),
    },
    Entry {
        title: "Hồ sơ cấu hình cá nhân (Profiles)",
        subtitle: "Lưu và chuyển nhanh nhiều bộ thiết lập cục bộ an toàn qua giao dịch lưu mốc.",
        page_tag: "Cài đặt  ›  Hồ sơ cá nhân",
        icon: Icon::Sparkles,
        keywords: "ho so profile preset luu chuyen bo thiet lap cuc bo",
        action: ActionKind::Navigate(Page::Profiles),
    },
    Entry {
        title: "Trung tâm Khôi phục an toàn",
        subtitle: "Xem giá trị Trước / Hiện tại và hoàn tác mọi cài đặt về mốc gốc.",
        page_tag: "Cài đặt  ›  Khôi phục",
        icon: Icon::Restore,
        keywords: "khoi phuc restore moc lich su hoan tac backup",
        action: ActionKind::Navigate(Page::Restore),
    },
    Entry {
        title: "Cài đặt ứng dụng, Độ mờ & Chạy nền",
        subtitle: "Đổi chủ đề M3 Sáng/Tối, độ mờ cửa sổ 20–100% và hành vi khay hệ thống.",
        page_tag: "Cài đặt  ›  Ứng dụng",
        icon: Icon::Settings,
        keywords: "cai dat settings do mo opacity khay tray chay nen giao dien",
        action: ActionKind::Navigate(Page::Appearance),
    },
];

pub(super) fn fold_vietnamese(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars().flat_map(char::to_lowercase) {
        let mapped = match ch {
            'à' | 'á' | 'ả' | 'ã' | 'ạ' | 'ă' | 'ằ' | 'ắ' | 'ẳ' | 'ẵ' | 'ặ' | 'â' | 'ầ' | 'ấ'
            | 'ẩ' | 'ẫ' | 'ậ' => 'a',
            'đ' => 'd',
            'è' | 'é' | 'ẻ' | 'ẽ' | 'ẹ' | 'ê' | 'ề' | 'ế' | 'ể' | 'ễ' | 'ệ' => {
                'e'
            }
            'ì' | 'í' | 'ỉ' | 'ĩ' | 'ị' => 'i',
            'ò' | 'ó' | 'ỏ' | 'õ' | 'ọ' | 'ô' | 'ồ' | 'ố' | 'ổ' | 'ỗ' | 'ộ' | 'ơ' | 'ờ' | 'ớ'
            | 'ở' | 'ỡ' | 'ợ' => 'o',
            'ù' | 'ú' | 'ủ' | 'ũ' | 'ụ' | 'ư' | 'ừ' | 'ứ' | 'ử' | 'ữ' | 'ự' => {
                'u'
            }
            'ỳ' | 'ý' | 'ỷ' | 'ỹ' | 'ỵ' => 'y',
            other => other,
        };
        out.push(mapped);
    }
    out
}

pub(super) fn filter(query: &str) -> Vec<usize> {
    let folded = fold_vietnamese(query);
    let terms: Vec<&str> = folded.split_whitespace().collect();
    if terms.is_empty() {
        return (0..ENTRIES.len()).collect();
    }
    ENTRIES
        .iter()
        .enumerate()
        .filter_map(|(idx, entry)| {
            let haystack = format!(
                "{} {} {} {}",
                fold_vietnamese(entry.title),
                fold_vietnamese(entry.subtitle),
                fold_vietnamese(entry.page_tag),
                entry.keywords
            );
            // Keep the mouse terms together: after accent folding, "trỏ"
            // would otherwise match "trong" next to an unrelated "con lăn".
            if terms.windows(2).any(|pair| pair == ["con", "tro"]) && !haystack.contains("con tro")
            {
                return None;
            }
            // Match partial words from their start. Keep punctuation inside
            // terms such as Alt+Tab and .exe when checking the boundary.
            terms
                .iter()
                .all(|term| {
                    haystack
                        .match_indices(*term)
                        .any(|(start, _)| !haystack[..start].ends_with(char::is_alphanumeric))
                })
                .then_some(idx)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vietnamese_diacritic_insensitive_search_matches_auto_hide() {
        let with_marks = filter("tự ẩn");
        let without_marks = filter("tu an");
        assert!(!with_marks.is_empty());
        assert_eq!(with_marks, without_marks);
        assert!(
            with_marks
                .iter()
                .any(|&i| ENTRIES[i].title.contains("Tự động ẩn"))
        );
    }

    #[test]
    fn reveal_actions_are_searchable_independently() {
        for (query, action) in [
            ("hien nhanh", ActionKind::ToggleTaskbarFastReveal),
            ("alt tab", ActionKind::ToggleTaskbarAltTab),
            ("Alt+Tab", ActionKind::ToggleTaskbarAltTab),
        ] {
            assert!(ENTRIES[filter(query)[0]].action == action);
        }
    }

    #[test]
    fn app_list_search_opens_the_download_tab() {
        for query in [
            "backup code",
            "mã sao lưu",
            "tai ung dung",
            "winget",
            "kho bộ cài",
            "nguon chinh thuc",
        ] {
            assert!(ENTRIES[filter(query)[0]].action == ActionKind::Navigate(Page::Apps));
        }
    }

    #[test]
    fn transparency_opens_its_own_tab() {
        for query in [
            "trong suot cua so",
            "alt con lăn",
            "opacity focus",
            "con lăn chuột",
        ] {
            assert!(ENTRIES[filter(query)[0]].action == ActionKind::Navigate(Page::Transparency));
        }
    }

    #[test]
    fn empty_query_returns_all_entries() {
        assert_eq!(filter("   ").len(), ENTRIES.len());
    }

    #[test]
    fn taskbar_search_matches_word_prefixes_and_executable_extensions() {
        for (query, group) in [
            ("chỉnh độ đậm", TASKBAR_BACKGROUND_GROUP),
            ("nen thich u", TASKBAR_BACKGROUND_GROUP),
            ("quy tac .exe", TASKBAR_APPS_GROUP),
            ("Biểu tượng", TASKBAR_DOCK_GROUP),
            ("bieu tuong", TASKBAR_DOCK_GROUP),
        ] {
            let results = filter(query);
            assert_eq!(results.len(), 1, "{query}");
            assert!(ENTRIES[results[0]].action == ActionKind::NavigateTaskbarGroup(group));
        }
    }

    #[test]
    fn shell_surface_search_opens_only_the_glass_page() {
        for query in [
            "File Explorer",
            "Menu Start",
            "Win+A",
            "Win+N",
            "bán kính làm nhòe",
            "kinh mo nen",
        ] {
            let hits = filter(query);
            assert_eq!(hits.len(), 1, "{query}");
            assert!(ENTRIES[hits[0]].action == ActionKind::Navigate(Page::Glass));
        }
    }

    #[test]
    fn retired_pages_do_not_appear_in_search() {
        for query in [
            "LaunchTo",
            "Ẩn biểu tượng desktop",
            "Hình nền",
            "Chủ đề Windows",
            "Biểu tượng Desktop",
            "Con trỏ chuột",
            "Widget desktop",
            "Chế độ Desktop",
            "Đồng hồ desktop",
        ] {
            assert!(filter(query).is_empty(), "Unexpected results for {query}");
        }
    }
}
