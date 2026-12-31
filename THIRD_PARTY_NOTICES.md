# Mã nguồn bên thứ ba

## Windows 11 File Explorer Styler 1.7.2

Tác giả [m417z](https://github.com/m417z), dự án [Windhawk Mods](https://github.com/ramensoftware/windhawk-mods). Tệp [windows-11-file-explorer-styler.wh.cpp](https://github.com/ramensoftware/windhawk-mods/blob/0ea7a51a5eb8591b1bacf44cde540f4b5dffdd0e/mods/windows-11-file-explorer-styler.wh.cpp#L1-L21) tại commit `0ea7a51a5eb8591b1bacf44cde540f4b5dffdd0e` ghi rõ giấy phép [GNU GPL v3.0](LICENSE).

> Source code is published under The GNU General Public License v3.0.

Ngày 31/12/2026, CustomizeWindows chuyển một phần logic C++ sang Rust cho GL-17.

- [OnVisualTreeChange](https://github.com/ramensoftware/windhawk-mods/blob/0ea7a51a5eb8591b1bacf44cde540f4b5dffdd0e/mods/windows-11-file-explorer-styler.wh.cpp#L1953-L2032) và [CleanupCustomizations](https://github.com/ramensoftware/windhawk-mods/blob/0ea7a51a5eb8591b1bacf44cde540f4b5dffdd0e/mods/windows-11-file-explorer-styler.wh.cpp#L9201-L9240) dẫn tới nhánh Remove trong [bar.rs](crates/explorer-glass/src/bar.rs). DLL hoãn trả cọ và trả handle cho tới khi WinUI duyệt xong. Chỉ hoàn tác cọ do CustomizeWindows đặt.
- [GetOrCreateElementId và ForgetElementId](https://github.com/ramensoftware/windhawk-mods/blob/0ea7a51a5eb8591b1bacf44cde540f4b5dffdd0e/mods/windows-11-file-explorer-styler.wh.cpp#L2716-L2760) là cơ sở cho [BarTree](crates/core/src/explorer_glass.rs). Mỗi luồng dùng một dấu hiệu còn hiệu lực cho mỗi handle liên quan, xóa cả quan hệ Grid đang chờ khi phần tử rời cây.

Không nhập runtime, hook, bộ chọn kiểu, chủ đề hoặc tài sản của Windhawk. Khi phân phối, kèm thông báo này, [LICENSE](LICENSE) và mã nguồn tương ứng theo [quy trình phát hành](docs/releasing.md). Xem [kiểm chứng GL-17](docs/plans/kiem-thu-qa-ba.md#kính-mờ-nền-windows). Có thể tắt phần này bằng cách bỏ tùy chọn thanh lệnh. Để gỡ phần chuyển mã, hoàn nguyên cùng lúc phần đăng ký và xử lý Remove trong hai tệp Rust trên.
