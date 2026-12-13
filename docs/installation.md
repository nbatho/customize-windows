# Hướng dẫn cài đặt CustomizeWindows

## Dành cho người dùng

**Trạng thái.** Bộ cài sẽ có sau khi bản phát hành đầu tiên hoàn tất QA/BA, ký số và kiểm thử Smart App Control. Các bước dưới đây mô tả luồng cài đặt dự kiến.

### Kiểm tra máy

1. Nhấn **Win + R**, nhập `winver` rồi kiểm tra phiên bản Windows. Bản đầu nhắm tới **Windows 11 25H2 và 26H2**.
2. Mở **Settings > System > About** và xem **System type** để xác nhận máy dùng x64.
3. Xem ghi chú phát hành để biết bản dựng nào bật được **Hiện nhanh** và preset File Explorer. Khi **Hiện nhanh** chưa hỗ trợ bản dựng của máy, chế độ tự ẩn của Windows vẫn dùng được.

### Tải và cài đặt

1. Tải bộ cài x64 từ trang phát hành được README trỏ đến sau khi có bản công khai.
2. Mở **Properties > Digital Signatures** để kiểm tra chữ ký và đối chiếu tên nhà phát hành với trang tải. Nếu chữ ký thiếu, báo lỗi hoặc tên không khớp, dừng cài và kiểm tra lại nguồn tải.
3. Mở bộ cài đã xác minh, làm theo hướng dẫn trên màn hình rồi mở **CustomizeWindows** từ Start.
4. Chọn **Taskbar** hoặc **File Explorer**, chọn tùy chỉnh và bấm **Áp dụng**. Dùng **Khôi phục** để trở về giá trị cũ. Mở lại ứng dụng từ biểu tượng khay nếu cửa sổ đã đóng xuống khay.
5. Để dùng **Hiện nhanh**, vào mục **Taskbar**, bật **Tự ẩn** rồi bật **Hiện nhanh** nếu tùy chọn khả dụng. Tắt riêng **Hiện nhanh** để trở về tốc độ tự ẩn của Windows.
6. Để làm trong suốt riêng nền thanh tác vụ, mở **Taskbar → Tùy chọn bổ sung → Nền Taskbar** và bật **Nền Taskbar trong suốt**. Bản dựng đã kiểm tra áp dụng và khôi phục là Windows 11 26H2 x64 **26300.10248**. Tắt công tắc hoặc thoát ứng dụng để khôi phục nền.

Có thể đối chiếu mã SHA-256 do nhà phát hành công bố và kiểm tra chữ ký từ PowerShell. Chạy trong thư mục chứa bộ cài và thay tên ví dụ bằng tên tệp đã tải.

```powershell
$installerPath = '.\CustomizeWindows-0.1.0-windows-x64-setup.exe'
Get-AuthenticodeSignature -LiteralPath $installerPath
Get-FileHash -LiteralPath $installerPath -Algorithm SHA256
```

Trạng thái chữ ký cần là `Valid`, nhà phát hành phải khớp với thông tin công bố và hash phải trùng với giá trị của đúng tệp phát hành. Giữ Smart App Control ở chế độ bảo vệ hiện tại. Nếu Windows chặn bộ cài, gửi tên tệp, phiên bản và thông báo chặn cho nhà phát hành. [Kiểm tra Authenticode bằng PowerShell](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.security/get-authenticodesignature) · [Smart App Control](https://support.microsoft.com/en-us/windows/security/threat-malware-protection/smart-app-control-frequently-asked-questions)

### Khôi phục và gỡ cài đặt

1. Mở ứng dụng và chạy **Khôi phục** nếu muốn lấy lại cấu hình trước khi tùy biến. Xử lý mục ứng dụng báo xung đột hoặc cần thử lại.
2. Chọn **Thoát** trong menu khay.
3. Mở **Settings > Apps > Installed apps**, chọn **CustomizeWindows** rồi chọn **Uninstall**.

## Dành cho người phát triển

1. Cài Visual Studio hoặc Visual Studio Build Tools với workload **Desktop development with C++**, bộ công cụ MSVC x64 và Windows SDK.
2. Cài Rust bằng [rustup](https://rustup.rs/) rồi mở lại PowerShell. Môi trường build dự kiến là `x86_64-pc-windows-msvc`. Sau khi có `rust-toolchain.toml`, dùng toolchain đã pin trong dự án.
3. Mở Developer PowerShell của Visual Studio để bộ liên kết MSVC và trình biên dịch tài nguyên `rc.exe` của Windows SDK có trong PATH. Có thể đặt biến `RC` thành đường dẫn đầy đủ tới `rc.exe` nếu SDK được bố trí riêng. Từ thư mục gốc của dự án, kiểm tra môi trường. [Thiết lập Rust trên Windows](https://learn.microsoft.com/en-us/windows/dev-environment/rust/setup)

```powershell
rustup show
rustc --version
cargo --version
Get-Command rc.exe
rustup target add x86_64-pc-windows-msvc
rustup component add rustfmt clippy
```

Khi đã có `Cargo.toml` và `Cargo.lock`, build từ thư mục gốc. Tên package ứng dụng dự kiến là `customize-windows`.

```powershell
cargo build --workspace --locked --target x86_64-pc-windows-msvc
cargo run --locked --target x86_64-pc-windows-msvc -p customize-windows
cargo build --release --workspace --locked --target x86_64-pc-windows-msvc
```

Mặc định, Cargo lưu đầu ra theo target trong `target/x86_64-pc-windows-msvc/` ở thư mục gốc workspace. Kiểm chứng thao tác thay đổi Settings và Explorer trên máy thử Windows 11 x64 với snapshot trước khi thử nghiệm. [Quy ước kiểm tra và PR](../CONTRIBUTING.md) · [Bộ ca QA/BA](plans/kiem-thu-qa-ba.md)

Trang **Hình nền động** cần `customize-wallpaper-renderer.exe` nằm cùng thư mục với `customize-windows.exe`. Lệnh build workspace tạo cả hai tệp ở cùng hồ sơ debug hoặc release.

Hiệu ứng nền Taskbar cần `customize_taskbar_xaml.dll` nằm cạnh `customize-windows.exe`. Lệnh build workspace tạo DLL. Khi thử nhiều bản DLL trên cùng máy, chạy từng bản từ thư mục QA riêng vì Explorer có thể giữ tệp đã nạp tới khi khởi động lại.
