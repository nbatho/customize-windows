# Hướng dẫn cài đặt CustomizeWindows

## Dành cho người dùng

**Trạng thái.** Bộ cài sẽ có sau khi bản phát hành đầu tiên hoàn tất QA/BA, ký số và kiểm thử Smart App Control. Các bước dưới đây mô tả luồng cài đặt dự kiến.

### Kiểm tra máy

1. Nhấn **Win + R**, nhập `winver` rồi kiểm tra phiên bản Windows. Bản đầu nhắm tới **Windows 11 25H2 và 26H2**.
2. Mở **Settings > System > About** và xem **System type** để xác nhận máy dùng x64.
3. Xem ghi chú phát hành để biết bản dựng nào bật được **Hiện nhanh**. Khi **Hiện nhanh** chưa hỗ trợ bản dựng của máy, chế độ tự ẩn của Windows vẫn dùng được.

### Tải và cài đặt

1. Tải bộ cài x64 từ trang phát hành được README trỏ đến sau khi có bản công khai.
2. Mở **Properties > Digital Signatures** để kiểm tra chữ ký và đối chiếu tên nhà phát hành với trang tải. Nếu chữ ký thiếu, báo lỗi hoặc tên không khớp, dừng cài và kiểm tra lại nguồn tải.
3. Mở bộ cài đã xác minh, làm theo hướng dẫn trên màn hình rồi mở **CustomizeWindows** từ Start.
4. Mở **Taskbar**, chọn tùy chỉnh và bấm **Áp dụng**. Dùng **Khôi phục** để trở về giá trị cũ. Mở lại ứng dụng từ biểu tượng khay nếu cửa sổ đã đóng xuống khay.
5. Để dùng **Hiện nhanh**, vào mục **Taskbar**, bật **Tự ẩn**, mở nhóm **Hiện nhanh**, chọn **Hiện nhanh** rồi bấm **Áp dụng**. Khi Windows đã bật tự ẩn, có thể bật riêng **Hiện sau Alt+Tab**. Cả hai tính năng thử nghiệm chỉ bật được trên Windows 11 26H2 x64 26300.9974. Tắt riêng **Hiện nhanh** để trở về tốc độ tự ẩn của Windows.
6. Mở **Taskbar → Tùy chọn bổ sung → Nền Taskbar**. XAML chỉ được mở thử nghiệm trên 26300.10248 và 26300.10251. Bằng chứng hiện tại mới xác nhận nền trong suốt cơ bản. Chọn mức nền và viền từ 0 đến 100%. Đặt cả hai về 0% để trong suốt. Bật **Nền thích ứng** để đặt mức nền cho desktop, cửa sổ thường và phóng to. Khi hiệu ứng đang bật, kéo thanh trượt để đổi ngay.
7. Trong **Ứng dụng**, dùng **Thêm tệp .exe…**, chọn mức nền và viền cho từng ứng dụng. Tệp chỉ được dùng để lấy tên. Các tiến trình cùng tên dùng chung quy tắc. Chọn tên ở ô đầu để sửa hoặc xóa quy tắc.
8. Trong **Dock & cỡ**, chọn **Mẫu → Dock nổi**, **Gọn**, **Biểu tượng lớn** hoặc **Windows**. Có thể chỉnh riêng bo góc, hai lề, chiều cao, cỡ biểu tượng, độ rộng và khoảng cách nút. Hình nhỏ minh họa tương quan kích thước. Chiều cao thay đổi trong vùng Windows dành sẵn cho Taskbar.
9. Chọn **Chỉ bật bố cục** để giữ nền Windows hoặc **Bật nền và bố cục** để áp dụng cả quy tắc nền. Nếu nền ở 0%, hãy tăng độ đậm để thấy góc bo. Tắt hiệu ứng trước khi sửa hình dạng và quy tắc. Để chỉ đổi nền, chọn mẫu Windows. **Tắt và khôi phục**, trang **Khôi phục** hoặc thoát hẳn trả lại mốc trước phiên. Thu về khay giữ phiên hoạt động. Cấu hình này không lưu qua lần thoát hẳn.

Có thể đối chiếu mã SHA-256 do nhà phát hành công bố và kiểm tra chữ ký từ PowerShell. Chạy trong thư mục chứa bộ cài và thay tên ví dụ bằng tên tệp đã tải.

```powershell
$installerPath = '.\CustomizeWindows-0.1.0-windows-x64-setup.exe'
Get-AuthenticodeSignature -LiteralPath $installerPath
Get-FileHash -LiteralPath $installerPath -Algorithm SHA256
```

Trạng thái chữ ký cần là `Valid`, nhà phát hành phải khớp với thông tin công bố và hash phải trùng với giá trị của đúng tệp phát hành. Giữ Smart App Control ở chế độ bảo vệ hiện tại. Nếu Windows chặn bộ cài, gửi tên tệp, phiên bản và thông báo chặn cho nhà phát hành. [Kiểm tra Authenticode bằng PowerShell](https://learn.microsoft.com/en-us/powershell/module/microsoft.powershell.security/get-authenticodesignature) · [Smart App Control](https://support.microsoft.com/en-us/windows/security/threat-malware-protection/smart-app-control-frequently-asked-questions)

### Khôi phục và gỡ cài đặt

1. Mở **Cài đặt → Khôi phục** để lấy lại cấu hình trước khi tùy biến. Nếu Windows đã đổi một mục, đối chiếu hai giá trị. Chọn **Không** để giữ thay đổi của Windows hoặc **Có** để trả mục đó về mốc gốc. Khi giá trị đổi trong lúc xác nhận, bấm **Kiểm tra lại mốc** rồi xem lại.
2. Chọn **Thoát** trong menu khay.
3. Mở **Settings > Apps > Installed apps**, chọn **CustomizeWindows** rồi chọn **Uninstall**.

### Kính mờ File Explorer và Win+N

Trên Windows 11 26H2 x64 26300.9974 và 26300.10251, vào **Trang chủ → Kính mờ**. Chọn **Bật hiệu ứng** nếu công tắc Windows đang tắt. Công tắc này dùng chung với Taskbar.

- Chọn **Chỉ khung** hoặc chọn **Màu** ở hàng **Danh sách tệp và thanh bên**, rồi **Áp dụng**. Chọn **Kính trong** để thấy nền phía sau rõ nhất. Cửa sổ Explorer mới tự nhận hiệu ứng. Cửa sổ đang thu nhỏ sẽ nhận hiệu ứng khi hiện lại. **Trả nền gốc** hoàn tác cả khung và hai vùng, đồng thời tắt tự áp dụng.
- Các bảng hỗ trợ cũng có **Kính trong** ở đầu danh sách màu. Windows vẫn quyết định độ trong của nền Acrylic gốc. Với Win+N, chọn thêm bán kính nhòe nếu muốn. Kính trong kết hợp bán kính Gốc giữ nguyên hình ảnh của Windows.
- Ở **Thông báo và lịch**, chọn **Nhòe** và **Màu**, bấm **Áp dụng** rồi nhấn Win+N. Chọn **Khôi phục** ở hàng này trước khi đổi mức. Mức **Gốc** giữ độ nhòe của Windows.

Ứng dụng tự lưu các mức đã áp dụng cho Explorer và Win+N. Thu về khay để giữ hiệu ứng. Thoát hẳn sẽ trả nền gốc tạm thời. Lần mở ứng dụng tiếp theo tự bật lại hai mục đã lưu nếu hiệu ứng Windows đang bật và tương phản cao đang tắt. Chọn **Khôi phục** ở hàng Win+N hoặc **Trả nền các bảng** để bỏ tự bật Win+N. Với Start và Win+A, chọn mức màu, bấm **Áp dụng** rồi mở bảng trong 20 giây. Hai bảng này chỉ dùng trong phiên trên cả hai bản dựng.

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

Hiệu ứng nền Taskbar cần `customize_taskbar_xaml.dll` nằm cạnh `customize-windows.exe` từ cùng lượt build workspace. Khi thử nhiều bản DLL trên cùng máy, chạy từng bản từ thư mục QA riêng vì Explorer có thể giữ tệp đã nạp tới khi khởi động lại. Nếu phiên trước chưa xác nhận khôi phục trên cùng tiến trình Explorer, ứng dụng chặn bật lại hiệu ứng. Lưu công việc trước khi khởi động lại Explorer. Giữ các tệp mốc để đối chiếu nếu có lỗi.
