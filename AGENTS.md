# Quy tắc làm việc trong CustomizeWindows

Áp dụng cho toàn bộ workspace. Đọc [kế hoạch triển khai](docs/plans/ke-hoach-trien-khai.md) trước khi thay đổi hành vi sản phẩm. Dùng [kiến trúc](docs/architecture.md) để chọn chỗ đặt mã và [hướng dẫn đóng góp](CONTRIBUTING.md) cho nhánh, commit, PR.

## Mã nguồn và hành vi

- Giữ giao diện Win32 và logic ứng dụng tách khỏi chi tiết Registry, AppBar và tích hợp Explorer. Dùng logic hiện có trước khi thêm abstraction hoặc crate.
- Đặt lời gọi Win32, FFI và `unsafe` trong phần tích hợp Windows. Giải thích điều kiện an toàn liên quan đến con trỏ, kích thước cấu trúc, vòng đời handle, callback và luồng sở hữu.
- Chỉ sửa các cài đặt cần cho thao tác người dùng yêu cầu. Lưu mốc khôi phục trước lần ghi đầu tiên. Kiểm tra trạng thái thực tế sau thao tác và giữ dữ liệu để khôi phục khi thao tác dở dang.
- Kiểm tra phiên bản Windows và khả năng của từng tùy chọn trước khi áp dụng. Mod Explorer chỉ hoạt động trên bản dựng đã có bằng chứng bật, tắt và khôi phục. Giao diện Taskbar vẫn dùng được khi mod Explorer không khả dụng.
- Giữ vòng lặp chạy nền chờ sự kiện và chỉ khởi tạo tài nguyên khi cần. Với thay đổi ảnh hưởng RAM, CPU, phụ thuộc hoặc kích thước gói, ghi lại tác động và ca kiểm thử liên quan.
- Khi sửa hành vi hoặc điều kiện hỗ trợ, cập nhật các mục liên quan trong [kế hoạch triển khai](docs/plans/ke-hoach-trien-khai.md) và [bộ ca QA/BA](docs/plans/kiem-thu-qa-ba.md).

## Kiểm tra và bàn giao

- Chạy các kiểm tra phù hợp ở [hướng dẫn đóng góp](CONTRIBUTING.md) khi mã nguồn đã có. Ghi rõ lệnh đã chạy và ca cần máy Windows hoặc tương tác thủ công.
- Với Taskbar, Explorer, dữ liệu khôi phục hoặc bộ cài, ghi phiên bản Windows, số bản dựng và mã ca QA/BA đã xác nhận. Kết quả giả lập giúp kiểm tra lỗi giữa chừng. Kết quả trên Explorer thật xác nhận tương thích.
- Giữ khóa ký, thông tin đăng nhập, dữ liệu người dùng và bản chụp máy thử ngoài kho mã. Bảo quản gói phát hành, bằng chứng QA và PDB theo [quy trình phát hành](docs/releasing.md).
