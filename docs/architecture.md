# Kiến trúc dự án Rust và Win32

## Mẫu kiến trúc

Dùng một ứng dụng desktop theo mô hình **modular monolith**. Tổ chức chức năng theo mô-đun personalize: Taskbar, Explorer, Hình nền, Biểu tượng, Chủ đề, cùng phần khôi phục dùng chung. Mỗi mô-đun có thể bị vô hiệu hóa độc lập khi bản dựng Windows không hỗ trợ. Bên trong, áp dụng **Ports and Adapters** tại các ranh giới cần thay thế khi kiểm thử. Logic quyết định áp dụng, xác minh và khôi phục chạy độc lập với Registry, AppBar và cửa sổ. Cargo workspace cho phép giữ chung tệp khóa phụ thuộc và lệnh build. [Ports and Adapters và nguyên tắc đảo chiều phụ thuộc](https://learn.microsoft.com/en-us/dotnet/architecture/modern-web-apps-azure-architecture/common-web-application-architectures#clean-architecture) · [Cargo workspaces](https://doc.rust-lang.org/cargo/reference/workspaces.html)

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
├── rust-toolchain.toml         # Toolchain và thành phần kiểm tra sau khi đã chốt
├── crates/
│   ├── app/
│   │   ├── src/main.rs        # Khởi động tiến trình và ghép các thành phần
│   │   ├── src/ui/            # Cửa sổ, điều khiển và khay Win32
│   │   ├── src/windows/       # Taskbar, Settings, Explorer, khả năng theo bản dựng
│   │   └── src/state/         # Lưu và đọc dữ liệu khôi phục theo người dùng
│   ├── core/
│   │   ├── src/taskbar/       # Tùy chọn và giao dịch Taskbar
│   │   ├── src/explorer/      # Hợp đồng áp dụng preset và kiểm tra tương thích
│   │   ├── src/wallpaper/     # Hình nền theo màn hình, nguồn nội dung, quy tắc tạm dừng
│   │   ├── src/icons/         # Ánh xạ biểu tượng cho shortcut, thư mục và mục hệ thống
│   │   ├── src/theme/         # Chế độ sáng tối, màu nhấn, con trỏ, âm thanh, gói .theme
│   │   └── src/restore/       # Trạng thái áp dụng, xung đột và khôi phục
│   ├── wallpaper-renderer/   # Tiến trình kết xuất hình nền động, chỉ tạo khi làm mô-đun đó
│   └── explorer-integration/ # Chỉ tạo crate khi thử nghiệm cần DLL riêng
├── installer/                 # Nguồn bộ cài khi đã chọn công cụ đóng gói
└── docs/
    └── plans/                 # Phạm vi, thiết kế đề xuất và các ca QA/BA
```

Đặt unit test cạnh mô-đun cần kiểm. Dùng `crates/core/tests/` hoặc `crates/app/tests/` khi cần kiểm thử qua giao diện công khai của crate. Mở thêm crate khi có ranh giới có thể build hoặc phát hành riêng. Phần Taskbar, khay và khôi phục vẫn chạy trong tiến trình ứng dụng chính. Nếu thử nghiệm Explorer cần DLL, DLL có giao diện hẹp, kiểm tra tương thích riêng và được ký cùng bản phát hành.

## Ranh giới tích hợp Windows

| Thành phần | Trách nhiệm |
|---|---|
| Taskbar | Đọc và đổi tự ẩn qua AppBar. Xác minh cài đặt theo tài khoản bằng cách đọc lại. Phần **Hiện nhanh** kiểm tra khả năng theo bản dựng và hoạt động độc lập với luồng đổi cài đặt. Khi không khả dụng, Taskbar dùng tự ẩn của Windows. |
| Explorer | Kiểm tra bản dựng đã được xác nhận trước khi bắt đầu preset. Quản lý vòng đời đăng ký, các vùng được sửa và giá trị cần khôi phục. |
| Khay | Giữ cửa sổ nhận thông điệp gọn. Tạo giao diện theo nhu cầu và đăng ký lại biểu tượng khi Windows tạo lại taskbar. |
| Chế độ Desktop | Sở hữu một AppBar và bảng điều khiển Win32 trong tiến trình chính. Core Audio đọc và chỉnh âm lượng đầu ra mặc định từ luồng giao diện. Luồng chờ riêng xử lý màu ảnh và phiên phát WinRT, chỉ nhận yêu cầu khi chế độ hoạt động. Thao tác kết nối, hiển thị và nguồn chuyển tới Windows Settings. |
| Hình nền | Đặt và đọc lại hình nền tĩnh qua `IDesktopWallpaper`, dự phòng `SystemParametersInfo`. Hình nền động nằm trong adapter riêng: nhận diện `WorkerW` theo bản dựng, quản lý vòng đời tiến trình kết xuất và áp các quy tắc tạm dừng. Khi adapter này không khả dụng, desktop dùng hình nền tĩnh. |
| Biểu tượng | Đổi biểu tượng shortcut qua `IShellLink`, biểu tượng thư mục qua `desktop.ini`, biểu tượng mục hệ thống qua Registry rồi `SHChangeNotify`. Giữ danh sách mục đã đổi và giá trị gốc để khôi phục. Báo rõ khi cần làm mới cache. |
| Chủ đề | Ghi và đọc lại các khóa Themes, DWM, Cursors và AppEvents. Áp gói `.theme` do ứng dụng tạo thay vì ghi từng khóa khi người dùng chọn cả gói. Đọc lại tên chủ đề đang dùng để xác minh. |
| Dữ liệu cục bộ | Lưu dữ liệu người dùng, cấu hình và mốc khôi phục trong thư mục riêng của ứng dụng theo tài khoản. Thiết kế định dạng có phiên bản để đọc lại dữ liệu cũ. |

Ưu tiên API công khai. Khi cần cơ chế phụ thuộc bản dựng, gom vào adapter có thể vô hiệu hóa độc lập. Tài liệu hóa cách phát hiện khả năng, điều kiện cấp quyền, rủi ro và các ca kiểm thử thật. Dùng Win32 message loop chờ sự kiện và đo thêm tài nguyên phát sinh trong Explorer khi mod hoạt động. [Taskbar và khay Win32](https://learn.microsoft.com/en-us/windows/win32/shell/taskbar) · [Mục tiêu RAM, CPU và dung lượng](plans/ke-hoach-trien-khai.md#ram-cpu-và-dung-lượng)

Với **Hiện nhanh**, kiểm chứng riêng thời gian từ chạm cạnh đến lúc taskbar bắt đầu hiện và đến lúc bấm được. Giữ kiểm tra bản dựng và việc trở về hành vi Windows trong adapter, để các tùy chọn Taskbar vẫn dùng được khi chế độ nhanh tạm ngừng. [Tiêu chí Taskbar hiện nhanh](plans/ke-hoach-trien-khai.md#taskbar-hiện-nhanh)

Với **Nền Taskbar trong suốt**, adapter trong tiến trình ứng dụng kiểm tra bản dựng, nhận diện Explorer và quản lý phiên bằng sự kiện Win32. DLL riêng giữ và trả mốc độ mờ trên luồng sở hữu phần tử XAML. Mốc sống cùng phần tử trong Explorer. Không cần đọc mốc từ đĩa sau khi chính Explorer đã kết thúc. [Hiệu ứng nền Taskbar nâng cao](plans/kiem-thu-qa-ba.md#hiệu-ứng-nền-taskbar-nâng-cao)

## Luồng áp dụng và khôi phục

1. Đọc cấu hình thực tế và kiểm tra khả năng của từng mục.
2. Lưu mốc khôi phục theo từng mục trước khi ghi. Giữ mốc gốc qua các lần áp dụng. Phân biệt mục vốn thiếu giá trị với mục có giá trị mặc định.
3. Áp dụng qua adapter rồi đọc lại. Ghi trạng thái từng mục để lần chạy sau có thể nhận biết thao tác dở dang.
4. Khi khôi phục, so giá trị thực tế với giá trị do ứng dụng áp dụng gần nhất. Nếu đã thay đổi từ Windows, báo xung đột trước khi ghi đè.
5. Giữ dữ liệu cho các mục còn lỗi để người dùng thử lại. Với bản dựng Explorer chưa kiểm chứng, đưa ra thông báo và giữ Taskbar khả dụng.

Kiểm tra quy tắc này với adapter giả lập rồi nghiệm thu trên Windows thật. [Bộ ca QA/BA](plans/kiem-thu-qa-ba.md)
