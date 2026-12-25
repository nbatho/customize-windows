# Kiến trúc dự án Rust và Win32

## Mẫu kiến trúc

Dùng một ứng dụng desktop theo mô hình **modular monolith**. Tổ chức chức năng theo mô-đun personalize: Taskbar, khôi phục mốc Explorer cũ, Hình nền, Biểu tượng, Chủ đề, cùng phần khôi phục dùng chung. Mỗi mô-đun có thể bị vô hiệu hóa độc lập khi bản dựng Windows không hỗ trợ. Bên trong, áp dụng **Ports and Adapters** tại các ranh giới cần thay thế khi kiểm thử. Logic quyết định áp dụng, xác minh và khôi phục chạy độc lập với Registry, AppBar và cửa sổ. Cargo workspace cho phép giữ chung tệp khóa phụ thuộc và lệnh build. [Ports and Adapters và nguyên tắc đảo chiều phụ thuộc](https://learn.microsoft.com/en-us/dotnet/architecture/modern-web-apps-azure-architecture/common-web-application-architectures#clean-architecture) · [Cargo workspaces](https://doc.rust-lang.org/cargo/reference/workspaces.html)

Một thao tác đi theo hướng:

```text
Giao diện và khay Win32
        │ yêu cầu áp dụng hoặc khôi phục
        ▼
Core: tùy chọn, điều kiện tương thích, trạng thái khôi phục
        │ hợp đồng đọc, áp dụng, xác minh và lưu
        ▼
Adapter: Taskbar, cài đặt Windows, hình nền, biểu tượng, chủ đề,
         dữ liệu cục bộ, Explorer
        │
        ▼
Windows và lưu trữ trong tài khoản hiện tại
```

Hình nền động là ngoại lệ duy nhất về tiến trình: nó chạy trong một tiến trình kết xuất riêng do tiến trình khay khởi động và theo dõi. Lý do là nó giữ decoder, dùng GPU và có thể dừng bất thường, nên không được nằm cùng tiến trình giữ trạng thái khôi phục. Hai tiến trình chỉ trao đổi lệnh bật, tắt, tạm dừng và báo trạng thái.

Ứng dụng ghép các adapter vào core lúc khởi động hoặc khi chức năng được bật. Chiều phụ thuộc mã nguồn đi từ ứng dụng và phần triển khai adapter về core. Core giữ các giá trị và lỗi có kiểu rõ ràng. Giao diện hiển thị kết quả thao tác cùng thông tin tương thích.

## Cấu trúc thư mục dự kiến

```text
CustomizeWindows/
├── Cargo.toml                  # Workspace, phiên bản chung và profile release
├── Cargo.lock                  # Phiên bản phụ thuộc dùng để build ứng dụng
├── crates/
│   ├── app/
│   │   ├── src/main.rs        # Khởi động tiến trình và ghép các thành phần
│   │   ├── src/windows/       # Taskbar, khôi phục mốc Explorer cũ, Quản lý cửa sổ, Hồ sơ, Khôi phục
│   │   └── src/windows/desktop/ # Cửa sổ, điều khiển, vẽ giao diện và khay Win32
│   ├── explorer-glass/        # DLL vẽ kính trong File Explorer, thử nghiệm
│   └── core/
│       ├── src/taskbar.rs     # Logic tương thích bản dựng và hiện nhanh Taskbar
│       ├── src/taskbar_settings.rs # Giao dịch cài đặt Taskbar
│       ├── src/explorer_settings.rs # Giải mã và khôi phục cài đặt Explorer cũ
│       ├── src/window_manager.rs # Quy tắc hình học, ngoại lệ và Viền cửa sổ
│       ├── src/profiles.rs    # Mã hóa và xác thực hồ sơ cá nhân cục bộ
│       └── src/setting_tx.rs  # Hợp đồng lưu mốc trước khi ghi và khôi phục dùng chung
└── docs/
    └── plans/                 # Phạm vi, thiết kế đề xuất và các ca QA/BA
```

Đặt unit test cạnh mô-đun cần kiểm. Dùng `crates/core/tests/` hoặc `crates/app/tests/` khi cần kiểm thử qua giao diện công khai của crate. Mở thêm crate khi có ranh giới có thể build hoặc phát hành riêng. Phần Taskbar, khay và khôi phục vẫn chạy trong tiến trình ứng dụng chính. Nếu thử nghiệm Explorer cần DLL, DLL có giao diện hẹp, kiểm tra tương thích riêng và được ký cùng bản phát hành.

## Ranh giới tích hợp Windows

| Thành phần | Trách nhiệm |
|---|---|
| Taskbar | Đọc và đổi tự ẩn qua AppBar. Xác minh cài đặt theo tài khoản bằng cách đọc lại. Phần **Hiện nhanh** kiểm tra khả năng theo bản dựng và hoạt động độc lập với luồng đổi cài đặt. Khi không khả dụng, Taskbar dùng tự ẩn của Windows. |
| Khôi phục Explorer cũ | Đọc mốc CWE1, kiểm tra tương thích, khôi phục có xác nhận khi xung đột và đọc lại Registry. |
| Kính trong Explorer | DLL riêng, nạp theo từng khung khi người dùng chọn. Nhận bốn lệnh gắn, hỏi trạng thái, tháo và đổi màu qua một thông điệp đã đăng ký. Tự tháo khi ứng dụng kết thúc. Phép tính điểm ảnh nằm trong core. |
| Khay | Giữ cửa sổ nhận thông điệp gọn. Tạo giao diện theo nhu cầu và đăng ký lại biểu tượng khi Windows tạo lại taskbar. |
| Chế độ Desktop | Sở hữu một AppBar và bảng điều khiển Win32 trong tiến trình chính. Core Audio đọc và chỉnh âm lượng đầu ra mặc định từ luồng giao diện. Luồng chờ riêng xử lý màu ảnh và phiên phát WinRT, chỉ nhận yêu cầu khi chế độ hoạt động. Thao tác kết nối, hiển thị và nguồn chuyển tới Windows Settings. |
| Hình nền | Đặt và đọc lại hình nền tĩnh qua `IDesktopWallpaper`, dự phòng `SystemParametersInfo`. Hình nền động nằm trong adapter riêng: nhận diện `WorkerW` theo bản dựng, quản lý vòng đời tiến trình kết xuất và áp các quy tắc tạm dừng. Khi adapter này không khả dụng, desktop dùng hình nền tĩnh. |
| Biểu tượng | Đổi biểu tượng shortcut qua `IShellLink`, biểu tượng thư mục qua `desktop.ini`, biểu tượng mục hệ thống qua Registry rồi `SHChangeNotify`. Giữ danh sách mục đã đổi và giá trị gốc để khôi phục. Báo rõ khi cần làm mới cache. |
| Chủ đề | Ghi và đọc lại các khóa Themes, DWM, Cursors và AppEvents. Áp gói `.theme` do ứng dụng tạo thay vì ghi từng khóa khi người dùng chọn cả gói. Đọc lại tên chủ đề đang dùng để xác minh. |
| Dữ liệu cục bộ | Lưu dữ liệu người dùng, cấu hình và mốc khôi phục trong thư mục riêng của ứng dụng theo tài khoản. Thiết kế định dạng có phiên bản để đọc lại dữ liệu cũ. |

Ưu tiên API công khai. Khi cần cơ chế phụ thuộc bản dựng, gom vào adapter có thể vô hiệu hóa độc lập. Tài liệu hóa cách phát hiện khả năng, điều kiện cấp quyền, rủi ro và các ca kiểm thử thật. Dùng Win32 message loop chờ sự kiện và đo thêm tài nguyên phát sinh trong Explorer khi mod hoạt động. [Taskbar và khay Win32](https://learn.microsoft.com/en-us/windows/win32/shell/taskbar) · [Mục tiêu RAM, CPU và dung lượng](plans/ke-hoach-trien-khai.md#ram-cpu-và-dung-lượng)

Với **Hiện nhanh**, kiểm chứng riêng thời gian từ chạm cạnh đến lúc taskbar bắt đầu hiện và đến lúc bấm được. Giữ kiểm tra bản dựng và việc trở về hành vi Windows trong adapter, để các tùy chọn Taskbar vẫn dùng được khi chế độ nhanh tạm ngừng. [Tiêu chí Taskbar hiện nhanh](plans/ke-hoach-trien-khai.md#taskbar-hiện-nhanh)

Với **Nền Taskbar và Dock**, core chọn mức theo tên tiến trình và trạng thái cửa sổ, kiểm tra giới hạn kích thước và mã hóa cấu hình. Adapter xác minh Windows, tiến trình Explorer và quản lý phiên. Cửa sổ cài đặt và quy tắc tự ẩn dùng chung WinEvent. EXE chỉ chuyển các mức và kích thước qua một từ 64 bit, không đưa tên hay đường dẫn ứng dụng vào Explorer. DLL giữ mốc cho từng thuộc tính trên luồng XAML sở hữu. Thay đổi mức nền không cần đăng ký lại cây. Hình dạng cố định trong phiên. Khi Explorer kết thúc, các phần tử và mốc trong bộ nhớ kết thúc cùng tiến trình. [Ca QA hiệu ứng](plans/kiem-thu-qa-ba.md#hiệu-ứng-nền-taskbar-nâng-cao)

## Luồng áp dụng và khôi phục

1. Đọc cấu hình thực tế và kiểm tra khả năng của từng mục.
2. Lưu mốc khôi phục theo từng mục trước khi ghi. Giữ mốc gốc qua các lần áp dụng. Phân biệt mục vốn thiếu giá trị với mục có giá trị mặc định.
3. Áp dụng qua adapter rồi đọc lại. Ghi trạng thái từng mục để lần chạy sau có thể nhận biết thao tác dở dang.
4. Khi khôi phục, so giá trị thực tế với giá trị do ứng dụng áp dụng gần nhất. Nếu đã thay đổi từ Windows, báo xung đột trước khi ghi đè.
5. Giữ dữ liệu cho các mục còn lỗi để người dùng thử lại. Với bản dựng Explorer chưa kiểm chứng, đưa ra thông báo và giữ Taskbar khả dụng.

Kiểm tra quy tắc này với adapter giả lập rồi nghiệm thu trên Windows thật. [Bộ ca QA/BA](plans/kiem-thu-qa-ba.md)
