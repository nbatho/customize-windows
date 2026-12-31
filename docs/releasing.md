# Quy trình đóng gói và phát hành

Bản đầu phát hành dưới dạng bộ cài Win32 x64 tải trực tiếp. Trước lần phát hành công khai đầu tiên, người duy trì xác định kênh tải, danh tính nhà phát hành, nhà cung cấp ký số và công cụ đóng gói. Tên gói được đề xuất là `CustomizeWindows-<version>-windows-x64-setup.exe`.

## Phiên bản và tag

- Dùng [Semantic Versioning](https://semver.org/spec/v2.0.0.html) cho phiên bản ứng dụng. Ví dụ, `0.1.0` là bản đầu, `0.1.1` là bản sửa tương thích và `0.2.0` là mốc tính năng tiếp theo. Giai đoạn `0.x` vẫn ghi rõ mọi thay đổi ảnh hưởng dữ liệu cài đặt và khả năng khôi phục.
- Bản thử phát hành có thể dùng hậu tố `-rc.1`. Nếu thay đổi số phiên bản, mã nguồn, cấu hình build hay nội dung gói, tạo ứng viên mới và xác minh lại.
- Gắn tag có chú thích dạng `v<version>` vào đúng commit đã được xác nhận. Ví dụ `v0.1.0`. Sau khi phát hành, dùng phiên bản mới để sửa gói hoặc thay đổi nội dung công bố.

## Trước khi đóng gói

1. Chọn commit ứng viên trên `main`. Ghi commit SHA, phiên bản, target `x86_64-pc-windows-msvc`, phiên bản Rust và Windows SDK, hồ sơ release và `Cargo.lock`.
2. Build release với `--locked` từ workspace sạch. Lưu PDB tương ứng riêng và ghi danh sách tệp thực thi sẽ phân phối.
3. Hoàn thành [bộ ca QA/BA](plans/kiem-thu-qa-ba.md) trên cùng bản build ứng viên. Xác nhận Taskbar trên Windows 11 26H2 x64. Chỉ bổ sung ca trên 25H2 khi có khác biệt đáng kể theo [ma trận QA](plans/kiem-thu-qa-ba.md#chọn-phiên-bản-windows). Kiểm tra **Hiện nhanh** với KDE Plasma trên ít nhất một bản dựng 26H2 và từng bản dựng công bố hỗ trợ. Kiểm tra luồng khôi phục mốc Explorer cũ theo FE-01 và FE-02. Kiểm tra cơ chế mặc định trên bản dựng chưa xác nhận.
4. Lưu bằng chứng QA/BA, tương thích, khôi phục và số đo RAM, CPU, dung lượng. Dừng đóng gói khi ca bắt buộc chưa đạt hoặc có lỗi làm gián đoạn Taskbar, Explorer hay quá trình khôi phục.

## Mã nguồn đi kèm bản phát hành

CustomizeWindows phát hành miễn phí theo [GPL-3.0-only](../LICENSE). Với mỗi gói tải trực tiếp, áp dụng cách cung cấp mã nguồn tại mục 6(d) của GPLv3.

1. Từ đúng commit tạo bản phát hành, chuẩn bị gói mã nguồn tương ứng cho EXE, các DLL và phần cài đặt thuộc phạm vi GPL. Gồm mã đã sửa, bản vá, tệp giao diện, tài nguyên nguồn, manifest, `Cargo.lock`, mã phụ thuộc thuộc phạm vi phải cung cấp và các script cần để biên dịch, cài đặt và chạy. Ghi phiên bản công cụ. Giữ khóa ký, thông tin đăng nhập, PDB và dữ liệu máy thử ngoài gói nguồn.
2. Kiểm tra từ bản giải nén sạch rằng có thể dựng lại ứng dụng và DLL chưa ký theo hướng dẫn. Kiểm kê giấy phép của các thành phần thực sự phân phối, gồm cả phụ thuộc Cargo, mã chuyển sang Rust, biểu tượng và thành phần của trình cài. Giữ thông báo gốc, ghi rõ thay đổi và ngày sửa. Xử lý quyền phân phối tài sản chưa rõ trước khi đưa chúng vào gói.
3. Kèm `LICENSE` và các thông báo bên thứ ba cần thiết trong bản cài và gói nguồn. Đặt liên kết tải mã nguồn đúng phiên bản miễn phí cạnh liên kết tải nhị phân, duy trì quyền truy cập trong suốt thời gian cung cấp bản đó. Kiểm tra cả hai liên kết, ghi commit và SHA-256 của từng gói. Liên kết đến nhánh đang phát triển có thể trỏ sang phiên bản khác.

## Đóng gói và ký số

1. Hoàn thành mọi thay đổi, tài nguyên và metadata phiên bản của các tệp thực thi. Ký Authenticode bằng chứng thư từ nhà cung cấp đáng tin cậy và đóng dấu thời gian RFC 3161 với SHA-256.
2. Ký EXE và DLL của ứng dụng trước khi đưa vào bộ cài. Khi trình gỡ cài đặt được công cụ tạo ra, dùng cơ chế ký của công cụ để trình gỡ cài đặt phân phối cũng có chữ ký. Ký bộ cài đã hoàn thiện sau cùng.
   Đặt `customize_taskbar_xaml.dll` đã ký cạnh `customize-windows.exe`. Kèm [nguồn biểu tượng](../crates/app/assets/desktop/apps/ICON-SOURCES.md) và [giấy phép Dashboard Icons](../crates/app/assets/desktop/apps/LICENSE-Dashboard-Icons.txt). Kiểm tra bật, tắt và khôi phục nền Taskbar bằng chính gói đã ký trên bản dựng hỗ trợ.
3. Xác minh từng thành phần thuộc phạm vi phát hành, tên nhà phát hành, chuỗi tin cậy và dấu thời gian. Ghi SHA-256 của bộ cài sau khi ký. Kiểm thử chính tệp có hash này.
4. Giữ khóa trong hệ thống ký được ủy quyền. Lưu PDB và bằng chứng xác minh cùng mã phiên bản trong kho nội bộ.

Ví dụ đọc chữ ký và hash từ Developer PowerShell có SignTool. Thay đường dẫn bằng đường dẫn ứng viên thực tế và dùng cùng phép xác minh trên mỗi EXE hoặc DLL cần phát hành.

```powershell
$installerPath = '.\CustomizeWindows-0.1.0-windows-x64-setup.exe'
signtool verify /pa /all /v /tw $installerPath
Get-FileHash -LiteralPath $installerPath -Algorithm SHA256
```

Phép xác minh SignTool phải thành công. Xử lý cảnh báo thiếu dấu thời gian trước khi tiếp tục. [Ký ứng dụng cho Smart App Control](https://learn.microsoft.com/en-us/windows/apps/develop/smart-app-control/code-signing-for-smart-app-control) · [Tài liệu SignTool](https://learn.microsoft.com/en-us/windows/win32/seccrypto/signtool)

## Sau khi có bộ cài đã ký

1. Trên máy Windows sạch, đối chiếu hash bộ cài. Xác nhận Smart App Control đang **On**. Có thể dùng `citool.exe -lp` và kiểm tra `VerifiedAndReputableDesktop` đang được thực thi.
2. Trên Windows 11 26H2 x64, chạy bộ cài từ tài khoản thường và kiểm thử khởi chạy, các thiết lập Taskbar, khôi phục, thoát và gỡ cài đặt. Chạy lại phép đo **Hiện nhanh** trên từng bản dựng công bố hỗ trợ. Chỉ lặp luồng cài đặt trên 25H2 khi bộ cài, quyền, chính sách hoặc hành vi trên phiên bản đó có khác biệt đáng kể. Kiểm tra luồng khôi phục mốc Explorer cũ và các điều kiện hỗ trợ tùy chọn Taskbar.
3. Đo dung lượng bộ cài đã ký và dung lượng sau cài đặt trên máy sạch. Nếu một thành phần bị chặn, đối chiếu sự kiện `3077` trong nhật ký Code Integrity với tệp và thời điểm thử.
4. Chỉ công bố bản phát hành khi bộ cài đã ký dùng đúng tệp qua kiểm thử, các ca phát hành đạt và đã có bằng chứng Smart App Control. [Kiểm thử Smart App Control trên bộ cài](https://learn.microsoft.com/en-us/windows/apps/develop/smart-app-control/test-your-app-with-smart-app-control)

## Công bố và xử lý lỗi sau phát hành

- Công bố bộ cài, SHA-256, tên nhà phát hành, phiên bản và danh sách bản dựng hỗ trợ **Hiện nhanh**. Ghi thay đổi, vấn đề đã biết và cách khôi phục. Cập nhật trang tải trong [README](../README.md) khi có địa chỉ chính thức.
- Gắn tag có chú thích cho đúng commit đã build và kiểm thử. Ví dụ chạy sau khi đã xác nhận ứng viên và có remote `origin`:

```powershell
$releaseCommit = Read-Host 'Nhập SHA của commit đã nghiệm thu'
$releaseTag = 'v0.1.0'
git tag -a $releaseTag $releaseCommit -m "Release $releaseTag"
git push origin "refs/tags/$releaseTag"
```

- Nếu phát hiện lỗi nghiêm trọng, dừng phân phối gói bị ảnh hưởng, công bố hướng khôi phục phù hợp và tạo PR sửa. Bản sửa đi qua lại các bước build, QA, ký và kiểm thử bộ cài dưới phiên bản mới.
