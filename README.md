# CustomizeWindows

CustomizeWindows là ứng dụng Windows native dự kiến viết bằng Rust và Win32 để tùy biến phần personalize của Windows: hình nền tĩnh và hình nền động, biểu tượng ứng dụng và thư mục, chủ đề hệ thống, Taskbar và diện mạo File Explorer. Mỗi mục có thể khôi phục từ giao diện, và ứng dụng chạy nền trong khay hệ thống.

Giai đoạn 1 làm Taskbar và File Explorer. Các mô-đun còn lại theo [lộ trình theo mô-đun](docs/plans/ke-hoach-trien-khai.md#lộ-trình-theo-mô-đun).

**Trạng thái dự án.** Bản thử desktop có **Hiện nhanh** trong trang Taskbar trên Windows 11 26H2 x64, bản dựng **26300.9974**. Bật tự ẩn, chọn Hiện nhanh rồi bấm **Áp dụng**. Trang **Cài đặt** chứa chủ đề và độ mờ cửa sổ. [Kết quả và cách chạy prototype](docs/prototype-taskbar.md)

Trên Windows 11 25H2 hoặc 26H2 x64, bấm chuột phải vào biểu tượng dưới khay và chọn **Chế độ Desktop** để mở thanh trên màn hình chính. **Điều khiển nhanh** có âm lượng, nhạc và lối mở các trang kết nối, hiển thị và nguồn của Windows. Chọn lại mục trong khay để đóng thanh và trả lại vùng làm việc. [Phạm vi và tương thích](docs/plans/ke-hoach-trien-khai.md#chế-độ-desktop)

## Phạm vi giai đoạn 1

| Hạng mục | Phạm vi |
|---|---|
| Windows | Windows 11 25H2 và 26H2 x64. |
| Taskbar | Tự ẩn theo Windows, **Hiện nhanh** theo bản dựng, căn nút, gộp nút, Search, Widgets và Task View. **Nền Taskbar trong suốt** có trong phần tùy chọn bổ sung trên Windows 11 26H2 x64 bản dựng **26300.10248**. |
| File Explorer | Một preset cho dải tab, thanh địa chỉ và thanh lệnh. Chỉ bật trên các bản dựng được kiểm thử. |
| Khôi phục | Lưu cài đặt trước khi áp dụng, có thao tác khôi phục và thông báo khi phát hiện xung đột. |
| Chạy nền | Ứng dụng Win32 có khay hệ thống. QA đo RAM, CPU và dung lượng bản phát hành theo kế hoạch. |
| Phân phối | Bộ cài Win32 tải trực tiếp. Gói phát hành phải được ký Authenticode và kiểm thử với Smart App Control bật. |
| Giai đoạn sau | Hình nền tĩnh và động, biểu tượng, chủ đề Windows, Taskbar nâng cao. Start, Trung tâm thông báo và widget desktop ở mức nghiên cứu vì Windows không có API công khai cho diện mạo. |

## Cài đặt và phát triển

- [Hướng dẫn cài đặt cho người dùng và thiết lập môi trường phát triển](docs/installation.md)
- [Kiến trúc và cấu trúc Cargo workspace](docs/architecture.md)
- [Quy ước nhánh, commit và pull request](CONTRIBUTING.md)
- [Quy tắc làm việc trong workspace](AGENTS.md)
- [Quy trình đóng gói, ký số và phát hành](docs/releasing.md)

## Kế hoạch và QA

- [Kế hoạch triển khai, phạm vi và mốc tài nguyên](docs/plans/ke-hoach-trien-khai.md)
- [Bộ ca QA/BA và ma trận kiểm thử Windows](docs/plans/kiem-thu-qa-ba.md)
