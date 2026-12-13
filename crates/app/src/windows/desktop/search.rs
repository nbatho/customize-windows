//! Instant Ctrl+K setting search index with Vietnamese diacritic-insensitive matching.

use super::Page;
use super::paint::Icon;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ActionKind {
    ToggleTaskbarAutoHide,
    ToggleTaskbarTransparency,
    #[allow(dead_code)]
    ToggleTaskbarFastReveal,
    #[allow(dead_code)]
    ToggleTaskbarAltTab,
    ToggleTaskbarClockSeconds,
    ToggleWmCenter,
    ToggleWmTopmost,
    ToggleWmSmartMax,
    ToggleDesktopMode,
    ToggleClock,
    Navigate(Page),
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
        title: "Tự động ẩn Taskbar",
        subtitle: "Ẩn thanh tác vụ khi không di chuột tới cạnh màn hình.",
        page_tag: "Taskbar  ›  Cơ bản",
        icon: Icon::EyeOff,
        keywords: "tu an auto hide taskbar thanh tac vu",
        action: ActionKind::ToggleTaskbarAutoHide,
    },
    Entry {
        title: "Hiệu ứng trong suốt",
        subtitle: "Bật hoặc tắt hiệu ứng kính mờ toàn hệ thống Windows.",
        page_tag: "Taskbar  ›  Cơ bản",
        icon: Icon::Sparkles,
        keywords: "trong suot transparency acrylic kinh mo taskbar",
        action: ActionKind::ToggleTaskbarTransparency,
    },
    Entry {
        title: "Hiển thị giây đồng hồ khay",
        subtitle: "Hiện giây trên đồng hồ thanh tác vụ (ShowSecondsInSystemClock).",
        page_tag: "Taskbar  ›  Hành vi nâng cao",
        icon: Icon::Clock,
        keywords: "giay dong ho seconds clock khay taskbar",
        action: ActionKind::ToggleTaskbarClockSeconds,
    },
    Entry {
        title: "Tự căn giữa cửa sổ mới",
        subtitle: "Tự đặt cỡ 90%/85%/80% và căn giữa cửa sổ theo vùng làm việc.",
        page_tag: "Quản lý cửa sổ",
        icon: Icon::Monitor,
        keywords: "can giua cua so window manager auto center resize",
        action: ActionKind::ToggleWmCenter,
    },
    Entry {
        title: "Ghim cửa sổ nổi trên cùng",
        subtitle: "Phím tắt Ctrl+Alt+T bật/tắt Always on Top an toàn.",
        page_tag: "Quản lý cửa sổ",
        icon: Icon::Bolt,
        keywords: "ghim cua so always on top topmost ctrl alt t",
        action: ActionKind::ToggleWmTopmost,
    },
    Entry {
        title: "Mở rộng có lề (Smart Maximize)",
        subtitle: "Phím tắt Ctrl+Alt+M phóng to cửa sổ chừa lề thoáng.",
        page_tag: "Quản lý cửa sổ",
        icon: Icon::Sparkles,
        keywords: "mo rong co le smart maximize gap ctrl alt m",
        action: ActionKind::ToggleWmSmartMax,
    },
    Entry {
        title: "Chế độ Desktop (AppBar 48px)",
        subtitle: "Thanh AppBar 3 cụm nổi lấy màu hình nền & Điều khiển nhanh.",
        page_tag: "Widget desktop",
        icon: Icon::Widgets,
        keywords: "che do desktop mode topbar appbar dieu khien nhanh",
        action: ActionKind::ToggleDesktopMode,
    },
    Entry {
        title: "Đồng hồ desktop",
        subtitle: "Hiển thị ngày giờ gọn nhẹ trên desktop theo định dạng Windows.",
        page_tag: "Widget desktop",
        icon: Icon::Clock,
        keywords: "dong ho widget desktop clock ngay gio",
        action: ActionKind::ToggleClock,
    },
    Entry {
        title: "File Explorer & Biểu tượng Desktop",
        subtitle: "Hiện tệp ẩn, đuôi tệp, chế độ thu gọn, LaunchTo This PC và ẩn icon Desktop.",
        page_tag: "File Explorer",
        icon: Icon::Folder,
        keywords: "file explorer tep an duoi tep hidden compact this pc hide icons desktop",
        action: ActionKind::Navigate(Page::Explorer),
    },
    Entry {
        title: "Menu Start · Bố cục & Gợi ý",
        subtitle: "Chọn Nhiều ghim hơn / Mặc định / Nhiều đề xuất và kiểm soát mục gần đây.",
        page_tag: "Menu Start",
        icon: Icon::Start,
        keywords: "menu start layout ghim de xuat recent docs progs",
        action: ActionKind::Navigate(Page::Start),
    },
    Entry {
        title: "Hình nền tĩnh & Đa màn hình",
        subtitle: "Đặt ảnh, trình chiếu thư mục hoặc màu đặc theo từng màn hình.",
        page_tag: "Hình nền",
        icon: Icon::Wallpaper,
        keywords: "hinh nen wallpaper anh trinh chieu mau dac monitor",
        action: ActionKind::Navigate(Page::Wallpaper),
    },
    Entry {
        title: "Chủ đề Windows & Gói .theme",
        subtitle: "Đổi Sáng/Tối, Màu nhấn thanh tiêu đề (DWM), Màu nhấn tự động và áp gói .theme.",
        page_tag: "Chủ đề Windows",
        icon: Icon::Theme,
        keywords: "chu de theme sang toi dark light mau nhan accent title bar auto colorization goi theme pack",
        action: ActionKind::Navigate(Page::Theme),
    },
    Entry {
        title: "Biểu tượng lối tắt, thư mục & hệ thống",
        subtitle: "Đổi icon .lnk, thư mục hoặc This PC, Thùng rác, Mạng, Thư mục người dùng.",
        page_tag: "Biểu tượng",
        icon: Icon::Icons,
        keywords: "bieu tuong icon shortcut lnk thu muc folder ico this pc thung rac recycle bin mang network clsid",
        action: ActionKind::Navigate(Page::Icons),
    },
    Entry {
        title: "Taskbar mở rộng (Aero Peek, End Task, Màn phụ)",
        subtitle: "Màu nhấn Taskbar, Hoạt ảnh, Huy hiệu, Show Desktop, Đa màn hình, Jump List.",
        page_tag: "Taskbar  ›  Mở rộng",
        icon: Icon::Taskbar,
        keywords: "taskbar aero peek end task show desktop hoat anh animations badges man hinh phu multimonitor jump list hover",
        action: ActionKind::Navigate(Page::Taskbar),
    },
    Entry {
        title: "Ứng dụng ngoại lệ Quản lý cửa sổ",
        subtitle: "Thêm hoặc xóa tiến trình (.exe) bỏ qua khi tự căn giữa cửa sổ mới.",
        page_tag: "Quản lý cửa sổ",
        icon: Icon::EyeOff,
        keywords: "ngoai le excluded process window manager quan ly cua so bo qua exe",
        action: ActionKind::Navigate(Page::WindowManager),
    },
    Entry {
        title: "Tùy chỉnh Đồng hồ desktop (4 góc, cỡ chữ, ngày)",
        subtitle: "Chọn góc hiển thị, cỡ chữ Nhỏ/Vừa/Lớn và ẩn/hiện dòng ngày.",
        page_tag: "Widget desktop",
        icon: Icon::Clock,
        keywords: "dong ho desktop clock goc corner co chu font size ngay date widget",
        action: ActionKind::Navigate(Page::Widgets),
    },
    Entry {
        title: "Hồ sơ cấu hình cá nhân (Profiles)",
        subtitle: "Lưu và chuyển nhanh nhiều bộ thiết lập cục bộ an toàn qua giao dịch lưu mốc.",
        page_tag: "Hồ sơ cá nhân",
        icon: Icon::Sparkles,
        keywords: "ho so profile preset luu chuyen bo thiet lap cuc bo",
        action: ActionKind::Navigate(Page::Profiles),
    },
    Entry {
        title: "Con trỏ chuột (.cur / .ani)",
        subtitle: "Chọn bộ con trỏ Windows hoặc gán tệp riêng cho 17 vai trò hệ thống.",
        page_tag: "Con trỏ chuột",
        icon: Icon::Cursor,
        keywords: "con tro chuot cursor cur ani scheme mui ten",
        action: ActionKind::Navigate(Page::Cursors),
    },
    Entry {
        title: "Trung tâm Khôi phục an toàn",
        subtitle: "Xem giá trị Trước / Hiện tại và hoàn tác mọi cài đặt về mốc gốc.",
        page_tag: "An toàn  ›  Khôi phục",
        icon: Icon::Restore,
        keywords: "khoi phuc restore moc lich su hoan tac backup",
        action: ActionKind::Navigate(Page::Restore),
    },
    Entry {
        title: "Cài đặt ứng dụng, Độ mờ & Chạy nền",
        subtitle: "Đổi chủ đề M3 Sáng/Tối, độ mờ cửa sổ 20–100% và hành vi khay hệ thống.",
        page_tag: "Cài đặt ứng dụng",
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
            terms
                .iter()
                .all(|term| haystack.contains(term))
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
    fn empty_query_returns_all_entries() {
        assert_eq!(filter("   ").len(), ENTRIES.len());
    }
}
