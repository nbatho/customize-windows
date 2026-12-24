# TODO — thu phạm vi về đúng phần làm đẹp Windows

[Kế hoạch triển khai](./ke-hoach-trien-khai.md) · [Bộ ca QA/BA](./kiem-thu-qa-ba.md)

Danh sách này là kết quả rà soát mã nguồn ngày 2026-12-12, theo quyết định: app chỉ giữ các mục **làm đẹp Windows** và **tự ghi cài đặt** thay vì mở Windows Settings. Thứ tự dưới đây là thứ tự nên làm, vì nhóm 1 xóa bớt phần mà nhóm 3 khỏi phải mang theo.

Mỗi mục xong thì cập nhật mục liên quan trong kế hoạch triển khai và bộ ca QA/BA trong **cùng một commit**. Bỏ bước này thì QA sẽ báo thiếu tính năng.

## Nhóm 1 — Xóa phần ngoài phạm vi

Đây là phần nhiều việc nhất nhưng là xóa, không phải viết.

- [x] **Xóa 6 ô Điều khiển nhanh** (Wi-Fi, Bluetooth, VPN, Ánh sáng đêm, Tiết kiệm pin, Chiếu) — `PANEL_LINKS` trong `crates/app/src/windows/desktop/desktop_mode.rs`. Đã xóa cùng nút Cài đặt thông báo, thu gọn chiều cao bảng về phần âm lượng + trình phát và chuyển tiêu điểm ban đầu sang `−5%`.
- [x] **Xóa trang Start và thông báo** khỏi sidebar, hoặc giữ lại chỉ phần Start theo nhóm 3. Đã xóa `Page::StartNotifications`, `SettingsLink`, `read_settings_visibility`, `settings_page_hidden` và `start_notifications` trong `paint.rs` (giữ `launch_shell_page` cho các nút khác); trang Start tự ghi cài đặt được viết mới ở nhóm 3.
- [x] **Quyết định dứt điểm trang File Explorer.** Đã gỡ trang mockup và trang tùy chọn File Explorer khỏi ứng dụng. Trang Khôi phục có thể hoàn tác các thay đổi còn mốc từ bản cũ.
- [x] **Xóa ô GPU** trong tab Hiệu năng (`drawer.rs`) và giãn hai ô CPU, RAM chiếm đều toàn bề ngang.

## Nhóm 2 — Sửa rẻ, đổi vài dòng

- [x] **Fallback hình nền động trỏ về trang Hình nền của app**, không mở `ms-settings:personalization-background`. Đã bỏ `open_settings` trong `crates/app/src/windows/desktop/live.rs`, đổi thành nút **Mở Hình nền tĩnh** chuyển `Page::Wallpaper`.
- [x] **Vẽ danh sách cửa sổ ở tab Bàn làm việc**. Các nút thẻ cửa sổ (`drawer::WINDOWS`) đã được làm mới danh sách ngay khi mở tab, bổ sung viền nhấn + trạng thái **Đang trước mặt** và thẻ trạng thái trống rõ ràng khi không có cửa sổ.
- [x] **Xem lại điều kiện hỗ trợ hình nền động.** Đã nới từ bản dựng cố định `26300.9974` sang nhóm bản dựng mục tiêu Windows 11 25H2/26H2 x64 (`26200 | 26300`), ghi đúng build/revision thực vào mốc `live-wallpaper.bin`, gắn nhãn **THỬ NGHIỆM · HIỂN THỊ** và giữ cơ chế tự về hình nền tĩnh khi gắn `WorkerW` thất bại.

## Nhóm 3 — Viết mới

- [x] **Trang Start tự ghi cài đặt.** Đã triển khai `crates/core/src/start_settings.rs`, `crates/app/src/windows/start_settings.rs`, `crates/app/src/windows/desktop/start.rs` và `Page::Start` cho 4 khóa `HKCU\...\Explorer\Advanced` (`Start_Layout`, `Start_TrackProgs`, `Start_TrackDocs`, `Start_ShowRecentList`), mốc `start-restore-v1.bin` có khóa riêng, giữ trạng thái chưa thiết lập, phát hiện/xác nhận xung đột và ghi chú rõ `start2.bin` nằm ngoài phạm vi.
- [x] **Trang Con trỏ chuột.** Đã triển khai `crates/core/src/cursors.rs`, `crates/app/src/windows/cursors.rs`, `crates/app/src/windows/desktop/cursors.rs` và `Page::Cursors` đọc/ghi đủ 17 giá trị trong `HKCU\Control Panel\Cursors` + `SystemParametersInfo(SPI_SETCURSORS)`, kiểm tra `.cur`/`.ani`, chọn bộ Windows hoặc từng vai trò, mốc `cursors-restore-v1.bin` có khóa, xác nhận xung đột và ghi rõ lưu ý cache con trỏ ứng dụng.

## Nằm ngoài phạm vi, không làm

Ghi lại để khỏi bàn lại:

- **Màn hình khóa** — chỉ đặt được qua PersonalizationCSP ở `HKLM`, cách đó khóa luôn trang Settings của người dùng và không khôi phục được chắc chắn.
- **Phông chữ hệ thống** — làm bằng `FontSubstitutes`, sai một bước là mất chữ ở màn hình đăng nhập và phải vào Safe Mode để sửa.
- **Bố cục và mục ghim của Start** — dữ liệu nhị phân, không có API công khai, khôi phục không bảo đảm.
- **Bo góc, scrollbar, màu thanh tiêu đề từng ứng dụng** — phụ thuộc bản dựng kiểu Windhawk, vỡ sau mỗi bản cập nhật.
- **Âm thanh hệ thống, thông báo, VPN, Chiếu, Tiết kiệm pin** — không thuộc phần làm đẹp.

## Gói chủ đề `.theme` — làm sau cùng

- [x] **Gói chủ đề `.theme`.** Đã triển khai `crates/core/src/theme_pack.rs`, `crates/app/src/windows/theme_pack.rs`, `crates/app/src/windows/desktop/theme_pack.rs` và tích hợp vào trang **Chủ đề Windows** (chọn tệp `.theme` hoặc áp gói từ cấu hình hiện tại, cảnh báo phạm vi trước khi áp dụng, không đụng bộ âm thanh, mốc tổng hợp `theme-pack-v1.bin` có khóa độc quyền, khóa chéo với Hình nền tĩnh / Hình nền động / Màu lẻ / Con trỏ chuột, khôi phục chủ đề gốc + các khóa còn lệch và xác nhận xung đột).
