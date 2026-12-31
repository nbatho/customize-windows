# CustomizeWindows

CustomizeWindows là phần mềm miễn phí và mã nguồn mở theo [GNU GPL phiên bản 3](LICENSE) (`GPL-3.0-only`). Bạn có thể fork, sửa đổi và phân phối lại theo các điều khoản của giấy phép. Dự án cung cấp miễn phí mã nguồn tương ứng cùng mỗi bản phát hành chính thức.

CustomizeWindows là ứng dụng Windows native viết bằng Rust và Win32 để tùy chỉnh Taskbar và quản lý cửa sổ. Ứng dụng có hồ sơ cá nhân, mốc khôi phục cho các cài đặt được hỗ trợ và chế độ chạy nền trong khay hệ thống.

Giai đoạn 1 tập trung vào Taskbar. Các mô-đun còn lại theo [lộ trình theo mô-đun](docs/plans/ke-hoach-trien-khai.md#lộ-trình-theo-mô-đun).

**Trạng thái dự án.** Bản thử desktop có **Hiện nhanh** trong trang Taskbar trên Windows 11 26H2 x64, bản dựng **26300.9974**. Bật tự ẩn, chọn Hiện nhanh rồi bấm **Áp dụng**. Trang **Cài đặt** chứa chủ đề và độ mờ cửa sổ. [Kết quả và cách chạy prototype](docs/prototype-taskbar.md)

## Mang danh sách ứng dụng sang máy mới

1. Trên máy cũ, mở **Trang chủ → Tải ứng dụng → Kho bộ cài**. Lọc theo nhóm, tìm theo tên hoặc nguồn tải rồi bấm **Chọn** cho từng ứng dụng. Bấm **Xem danh sách** để xem lại. Danh sách tự lưu, tối đa 50 mục.
2. Bấm **Sao chép mã** và giữ toàn bộ mã `CW1` ở nơi bạn mở được trên máy mới. Sao chép lại sau khi sửa danh sách.
3. Trên máy mới, mở cùng tab, dán mã và bấm **Nhập mã**. Các ứng dụng mới được thêm vào danh sách sẵn có. Kiểm tra danh sách rồi chọn tải bộ cài hoặc cài trực tiếp.

**Cài trực tiếp.** Ở **Vị trí cài ứng dụng**, bấm **Chọn thư mục…**, ví dụ `D:\Apps`. Bấm **Cài…** bên cạnh một ứng dụng hoặc **Cài danh sách…**, kiểm tra đường dẫn và xác nhận. WinGet sẽ tải và cài từng gói vào thư mục con theo ID, ví dụ `D:\Apps\Git.Git`. Có thể đổi thư mục trước khi cài ứng dụng tiếp theo. Chương trình bỏ qua ứng dụng đã cài và tránh ghi đè thư mục có sẵn.

Một số bộ cài không hỗ trợ [chọn vị trí qua WinGet](https://learn.microsoft.com/en-us/windows/package-manager/winget/install) hoặc dùng vị trí mặc định. Nếu thấy **Đã cài, cần kiểm tra vị trí**, hãy kiểm tra ứng dụng trong Windows trước khi thử lại. Để gỡ ứng dụng, mở **Cài đặt Windows → Ứng dụng → Ứng dụng đã cài đặt**.

**Chỉ tải bộ cài.** Bấm **Nơi tải…** để đổi thư mục mặc định `Downloads\CustomizeWindows`, sau đó chọn **Tải tất cả**. Bấm **Mở thư mục** để xem tệp hoặc **Thử lại** để tải riêng các gói lỗi. Thư mục tải và vị trí cài được chọn riêng cho phiên hiện tại. Mã sao lưu không chứa hai đường dẫn này.

Kho gồm 60 ứng dụng thuộc 10 nhóm. Bấm **Trang hãng** để mở trang chính thức của từng ứng dụng. Trước khi tải, chương trình đối chiếu địa chỉ bộ cài do [WinGet show](https://learn.microsoft.com/en-us/windows/package-manager/winget/show) cung cấp với máy chủ hoặc kho GitHub đã liệt kê. Nếu nguồn thay đổi, hãy dùng **Trang hãng** để kiểm tra. Gói trong kho chỉ tải bộ cài chính, một số gói có thể cần thêm thành phần khi cài đặt.

Mã chỉ chứa danh sách ứng dụng, có thể đọc được và dùng ngoại tuyến. Quá trình tải cần mạng và [WinGet có lệnh download](https://learn.microsoft.com/en-us/windows/package-manager/winget/download). Nếu thiếu lệnh hoặc WinGet chưa hỗ trợ `--output-locale`, hãy cập nhật App Installer. Với ứng dụng khác, chạy `winget search --source winget "tên ứng dụng"`, chép đúng chữ hoa, chữ thường trong cột ID rồi bấm **Thêm ID**. Các mục **ID ngoài kho** vẫn tải qua WinGet và chưa được đối chiếu nguồn. Kiểm tra danh sách sau khi nhập mã của người khác.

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

- [Prompt hoàn thiện ứng dụng theo từng giai đoạn](docs/plans/prompt-hoan-thien-app.md)
- [Các dự án có thể tận dụng và điều kiện sử dụng](docs/plans/nghien-cuu-tai-su-dung.md)
- [Kế hoạch triển khai, phạm vi và mốc tài nguyên](docs/plans/ke-hoach-trien-khai.md)
- [Bộ ca QA/BA và ma trận kiểm thử Windows](docs/plans/kiem-thu-qa-ba.md)

## Giấy phép và thành phần bên thứ ba

Mã do dự án phát triển áp dụng [GPL-3.0-only](LICENSE), trừ khi có ghi chú riêng. Phần mềm được cung cấp không kèm bảo hành trong phạm vi pháp luật cho phép. Khi phân phối bản đã sửa, hãy giữ các thông báo bản quyền, ghi rõ thay đổi và ngày sửa, kèm giấy phép và cung cấp mã nguồn tương ứng theo GPLv3.

Các thư viện, biểu tượng và tài sản bên thứ ba giữ điều khoản riêng. Xem [nguồn biểu tượng](crates/app/assets/desktop/apps/ICON-SOURCES.md), [giấy phép Dashboard Icons](crates/app/assets/desktop/apps/LICENSE-Dashboard-Icons.txt) và [quy trình phát hành](docs/releasing.md).
