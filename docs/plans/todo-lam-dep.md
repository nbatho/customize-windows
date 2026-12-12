# TODO — thu phạm vi về đúng phần làm đẹp Windows

[Kế hoạch triển khai](./ke-hoach-trien-khai.md) · [Bộ ca QA/BA](./kiem-thu-qa-ba.md)

Danh sách này là kết quả rà soát mã nguồn ngày 2026-12-12, theo quyết định: app chỉ giữ các mục **làm đẹp Windows** và **tự ghi cài đặt** thay vì mở Windows Settings. Thứ tự dưới đây là thứ tự nên làm, vì nhóm 1 xóa bớt phần mà nhóm 3 khỏi phải mang theo.

Mỗi mục xong thì cập nhật mục liên quan trong kế hoạch triển khai và bộ ca QA/BA trong **cùng một commit**. Bỏ bước này thì QA sẽ báo thiếu tính năng.

## Nhóm 1 — Xóa phần ngoài phạm vi

Đây là phần nhiều việc nhất nhưng là xóa, không phải viết.

- [ ] **Xóa 6 ô Điều khiển nhanh** (Wi-Fi, Bluetooth, VPN, Ánh sáng đêm, Tiết kiệm pin, Chiếu) — `PANEL_LINKS` trong `crates/app/src/windows/desktop/desktop_mode.rs`. Các ô này vẽ như công tắc nhưng chỉ mở Settings và không đọc trạng thái, nên người dùng tưởng bấm là đổi. Không mục nào thuộc phần làm đẹp; VPN, Chiếu và Tiết kiệm pin lại không có API công khai để tự đổi. Xóa cả hàng ô trong bố trí panel, các hằng ID và nhánh xử lý lệnh.
- [ ] **Xóa trang Start và thông báo** khỏi sidebar, hoặc giữ lại chỉ phần Start theo nhóm 3. Phần Thông báo không thuộc phần làm đẹp. Chạm `Page::StartNotifications`, `SettingsLink`, `read_settings_visibility`, `settings_page_hidden` trong `crates/app/src/windows/desktop.rs` và `start_notifications` trong `paint.rs`. Giữ `launch_shell_page` vì các nút khác còn dùng.
- [ ] **Quyết định dứt điểm trang File Explorer.** Trang chỉ có phần vẽ, không có nhánh xử lý nào cho "Preset Xanh chàm", và khung xem trước là chữ cứng `"This PC / Tài liệu"`. Dải tab và thanh địa chỉ là WinUI trong tiến trình `explorer.exe`, muốn đổi màu thật phải inject DLL và sẽ vỡ sau mỗi bản cập nhật Windows. Chọn một trong hai: xóa trang khỏi sidebar, hoặc ghi rõ **không hỗ trợ** ngay trên trang kèm lý do. Không để nguyên dạng mockup.
- [ ] **Xóa ô GPU** trong tab Hiệu năng (`drawer.rs`, hàng `("GPU", "—", None, "Chưa có dữ liệu")`) cho tới khi có nguồn đọc thật. Hai ô CPU và RAM dùng dữ liệu thật, giãn ra chiếm đủ bề ngang.

## Nhóm 2 — Sửa rẻ, đổi vài dòng

- [ ] **Fallback hình nền động trỏ về trang Hình nền của app**, không mở `ms-settings:personalization-background`. App đã có trang Hình nền đầy đủ; hiện đang đẩy người dùng ra ngoài trong khi tính năng nằm ngay bên trong. Bỏ `open_settings` trong `crates/app/src/windows/desktop/live.rs` và chuyển `Page::Wallpaper`.
- [ ] **Vẽ danh sách cửa sổ ở tab Bàn làm việc** hoặc xóa tab. `state.windows` đã có dữ liệu thật và `BAR_WINDOW` đã có ID nút, nhưng `paint` chỉ in một dòng chữ. Đây là vỏ rỗng chứ không phải tính năng chưa xong.
- [ ] **Xem lại điều kiện hỗ trợ hình nền động.** `supported` hiện yêu cầu bản dựng **đúng bằng** một con số duy nhất, nên trang luôn khóa trên gần như mọi máy, kể cả 26300 mới. Hoặc nới theo nhóm bản dựng đã có bằng chứng, hoặc nêu rõ đây là nhánh thử nghiệm ngay trên trang.

## Nhóm 3 — Viết mới

- [ ] **Trang Start tự ghi cài đặt.** Toàn bộ là registry `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced`: `Start_Layout` (0 mặc định, 1 nhiều ghim, 2 nhiều đề xuất), `Start_TrackProgs`, `Start_TrackDocs`, `Start_ShowRecentList`, rồi thông báo đổi cài đặt cho Windows. Theo đúng khuôn `crates/app/src/windows/taskbar_settings.rs`: mốc khôi phục có khóa riêng, ghi và đọc lại trước khi đổi cài đặt, giữ cả trạng thái **chưa thiết lập**, có nút khôi phục riêng và phát hiện xung đột khi Windows đổi cùng mục bên ngoài. Bố cục ghim trong `start2.bin` là dữ liệu nhị phân không có API công khai — nằm ngoài phạm vi, nêu rõ trên giao diện.
- [ ] **Trang Con trỏ chuột.** Mục làm đẹp duy nhất còn lại vừa rẻ vừa khôi phục được sạch: 17 giá trị string trong `HKCU\Control Panel\Cursors` rồi `SystemParametersInfo(SPI_SETCURSORS)`. Theo khuôn `desktop/theme.rs`. Lưu ý QA: đổi con trỏ không cần khởi động lại nhưng vài ứng dụng giữ cache con trỏ tới khi mở lại, dễ bị báo "không ăn" oan.

## Nằm ngoài phạm vi, không làm

Ghi lại để khỏi bàn lại:

- **Màn hình khóa** — chỉ đặt được qua PersonalizationCSP ở `HKLM`, cách đó khóa luôn trang Settings của người dùng và không khôi phục được chắc chắn.
- **Phông chữ hệ thống** — làm bằng `FontSubstitutes`, sai một bước là mất chữ ở màn hình đăng nhập và phải vào Safe Mode để sửa.
- **Bố cục và mục ghim của Start** — dữ liệu nhị phân, không có API công khai, khôi phục không bảo đảm.
- **Bo góc, scrollbar, màu thanh tiêu đề từng ứng dụng** — phụ thuộc bản dựng kiểu Windhawk, vỡ sau mỗi bản cập nhật.
- **Âm thanh hệ thống, thông báo, VPN, Chiếu, Tiết kiệm pin** — không thuộc phần làm đẹp.

## Gói chủ đề `.theme` — làm sau cùng

Không phải tính năng mới mà là một nút áp dụng cả hình nền, màu, con trỏ trong một lần. Chỉ làm sau khi trang Con trỏ xong, vì mốc khôi phục của nó là tổng mốc của các mô-đun kia. Hai mô-đun phải khóa lẫn nhau giống cách hình nền tĩnh đang khóa với hình nền động.
