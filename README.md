# CustomizeWindows

CustomizeWindows là ứng dụng Windows native viết bằng Rust và Win32 để tùy chỉnh Taskbar và quản lý cửa sổ. Ứng dụng có hồ sơ cá nhân, mốc khôi phục cho các cài đặt được hỗ trợ và chế độ chạy nền trong khay hệ thống.

Giai đoạn 1 tập trung vào Taskbar. Các mô-đun còn lại theo [lộ trình theo mô-đun](docs/plans/ke-hoach-trien-khai.md#lộ-trình-theo-mô-đun).

**Trạng thái dự án.** Bản thử desktop có **Hiện nhanh** trong trang Taskbar trên Windows 11 26H2 x64, bản dựng **26300.9974**. Bật tự ẩn, chọn Hiện nhanh rồi bấm **Áp dụng**. Trang **Cài đặt** chứa chủ đề và độ mờ cửa sổ. [Kết quả và cách chạy prototype](docs/prototype-taskbar.md)

## Phạm vi giai đoạn 1

| Hạng mục | Phạm vi |
|---|---|
| Windows | Nghiệm thu chính trên Windows 11 26H2 x64. Giữ tương thích 25H2 x64 theo từng tính năng. [Phạm vi kiểm thử](docs/plans/kiem-thu-qa-ba.md#chọn-phiên-bản-windows). |
| Taskbar | Tự ẩn theo Windows, **Hiện nhanh** theo bản dựng, căn nút, gộp nút, Search, Widgets và Task View. **Nền Taskbar**, **Ứng dụng** và **Dock & cỡ** có nền và viền theo cửa sổ hoặc tệp .exe, Dock nổi, lề, bo góc, chiều cao khung, cỡ biểu tượng, chiều rộng và khoảng cách nút. [Hướng dẫn](docs/installation.md). Các hiệu ứng mới chờ QA trên Windows 11 26H2 x64 **26300.10248** và **26300.10251**. |
| Khôi phục | Lưu cài đặt trước khi áp dụng, có thao tác khôi phục và thông báo khi phát hiện xung đột. Nếu còn mốc từ trang File Explorer cũ, nút **Khôi phục Explorer** xuất hiện tại đây. |
| Chạy nền | Ứng dụng Win32 có khay hệ thống. QA đo RAM, CPU và dung lượng bản phát hành theo kế hoạch. |
| Phân phối | Bộ cài Win32 tải trực tiếp. Gói phát hành phải được ký Authenticode và kiểm thử với Smart App Control bật. |

## Cài đặt và phát triển

- [Hướng dẫn cài đặt cho người dùng và thiết lập môi trường phát triển](docs/installation.md)
- [Kiến trúc và cấu trúc Cargo workspace](docs/architecture.md)
- [Quy ước nhánh, commit và pull request](CONTRIBUTING.md)
- [Quy tắc làm việc trong workspace](AGENTS.md)
- [Quy trình đóng gói, ký số và phát hành](docs/releasing.md)

## Kế hoạch và QA

- [Kế hoạch triển khai, phạm vi và mốc tài nguyên](docs/plans/ke-hoach-trien-khai.md)
- [Bộ ca QA/BA và ma trận kiểm thử Windows](docs/plans/kiem-thu-qa-ba.md)
