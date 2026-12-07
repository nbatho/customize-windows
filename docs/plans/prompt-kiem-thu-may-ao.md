# Prompt kiểm thử trên máy ảo VMware

[Kế hoạch triển khai](./ke-hoach-trien-khai.md) · [Bộ ca QA và BA](./kiem-thu-qa-ba.md) · [Prompt theo giai đoạn](./prompt-theo-giai-doan.md)

Tài liệu này dành cho các ca bắt buộc phải chạy trên máy ảo có snapshot theo [ma trận chạy trước đóng gói](./kiem-thu-qa-ba.md#ma-trận-chạy-trước-đóng-gói), cộng phần phủ Windows 11 25H2 mà máy phát triển 26H2 không có. Mỗi mục là một prompt dùng được ngay trong phiên làm việc mới bên trong máy ảo.

## Việc nào thuộc máy ảo

| Nhóm | Ca | Lý do cần máy ảo |
|---|---|---|
| Phủ phiên bản | TS-01 đến TS-10, PS-01 đến PS-12 trên 25H2 | Điều kiện ra mắt đòi kết quả trên cả 25H2 và 26H2. Máy phát triển chỉ có 26H2. |
| Gián đoạn và lỗi | RV-06 đến RV-09, RV-11 đến RV-16, TS-10, PS-10, BA-11 | Cố ý làm hỏng mốc, chặn ghi tệp, buộc tắt ứng dụng giữa chừng. Quay snapshot giữa các lượt. |
| Nhiều tài khoản | SM-05 | Cần hai tài khoản Windows có cấu hình Taskbar khác nhau. |
| Mod Explorer | EX-12, EX-13, EX-15 | Explorer có thể sập. Chỉ thử trên máy có snapshot. |

**Không chạy trên máy ảo.** Đo hai mốc phản hồi của **Hiện nhanh** và đối chứng KDE Plasma, vì máy ảo không có DWM composition và chuột thật như máy vật lý nên số đo vô nghĩa. Kiểm thử Smart App Control với bộ cài đã ký cũng để trên máy thật, vì đó là môi trường người dùng gặp.

## Chuẩn bị máy ảo

Máy phát triển chạy Windows 11 Home nên không có Hyper-V và Windows Sandbox. Dùng VMware Workstation, bật ảo hóa trong BIOS, và tắt nền tảng máy ảo Windows nếu trước đó đã bật cho WSL2.

- Hai máy ảo: **25H2 x64** và **26H2 x64**, mỗi máy một tài khoản người dùng thường, không phải Administrator.
- Ba snapshot mỗi máy, đặt tên để prompt bên dưới gọi đúng tên: `sach` sau khi cài xong Windows và cập nhật, `co-app` sau khi copy bản build vào, `truoc-ca` tạo lại trước mỗi ca gây gián đoạn.
- Tắt cập nhật tự động trong lúc chạy một vòng QA, để số bản dựng không đổi giữa các ca.
- Bật Shared Folders hoặc dùng thư mục chia sẻ qua mạng để đưa bản build vào, không copy mã nguồn và khóa ký vào máy ảo.

Dựng trên máy thật rồi copy đúng một tệp vào máy ảo:

```powershell
cargo build --release --locked --target x86_64-pc-windows-msvc
```

Tệp cần copy là `target\x86_64-pc-windows-msvc\release\customize-windows.exe`. Ghi lại SHA-256 của tệp trên cả hai máy để chắc chắn đang thử đúng bản build.

```powershell
Get-FileHash .\customize-windows.exe -Algorithm SHA256
```

## Lệnh đọc lại trạng thái trong máy ảo

Mọi ca đều phải đọc lại trạng thái thực tế thay vì tin giá trị vừa ghi. Ba lệnh này dùng chung cho cả bộ.

```powershell
Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced' | Select-Object TaskbarAl, TaskbarGlomLevel, MMTaskbarGlomLevel, TaskbarDa, ShowTaskViewButton
```

```powershell
Get-ItemProperty 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Search' | Select-Object SearchboxTaskbarMode
```

```powershell
Format-Hex "$env:LOCALAPPDATA\CustomizeWindows\taskbar-restore-v1.bin"
```

Tệp mốc dài đúng 132 byte và mở đầu bằng `CWT2`. Khóa nào không hiện trong hai lệnh đầu là trạng thái chưa thiết lập, và mốc phải ghi lại đúng như vậy.

## Prompt 1 — Kiểm tra khói và ghi mốc môi trường

Chạy đầu tiên trên mỗi máy ảo, trước mọi ca khác. Mục đích là chắc chắn bản build chạy được và ghi lại bản dựng Windows để gắn vào bằng chứng.

```
Tôi đang ở trong máy ảo VMware chạy Windows 11, tài khoản người dùng thường. Thư mục hiện tại có customize-windows.exe là bản release của dự án CustomizeWindows. Không có mã nguồn ở máy này.

Hãy làm theo thứ tự và báo kết quả từng bước:
1. Ghi phiên bản và số bản dựng Windows, kiến trúc, số màn hình và độ phân giải, chủ đề sáng hay tối.
2. Ghi SHA-256 của customize-windows.exe.
3. Đọc trạng thái ban đầu của năm tùy chọn Taskbar trong Registry và cho biết khóa nào chưa tồn tại. Đọc cả trạng thái tự ẩn của AppBar.
4. Xác nhận chưa có tệp mốc khôi phục trong LocalAppData. Nếu đã có, dừng lại và báo, vì snapshot không sạch.
5. Mở ứng dụng, xác nhận cửa sổ hiện ra và bốn mục thanh bên dùng được, rồi đóng lại mà không bấm Áp dụng.

Chỉ đọc, không ghi bất kỳ cài đặt Windows nào trong prompt này. Kết quả ghi thành bảng để tôi dán vào bằng chứng QA.
```

**Điều kiện xong.** Có số bản dựng, SHA-256, trạng thái ban đầu của năm tùy chọn và xác nhận chưa có tệp mốc. Tạo snapshot `co-app` sau khi bước này đạt.

## Prompt 2 — Bộ ca TS trên bản 25H2

Đây là phần phủ phiên bản mà máy phát triển không làm được. Chạy trên máy ảo 25H2, từ snapshot `co-app`.

```
Tôi đang ở trong máy ảo VMware chạy Windows 11 25H2 x64, tài khoản người dùng thường, có customize-windows.exe ở thư mục hiện tại. Nhiệm vụ là chạy bộ ca TS-01 đến TS-10 cho năm tùy chọn Taskbar và thu bằng chứng.

Năm tùy chọn và khóa Registry tương ứng:
- Căn nút taskbar: TaskbarAl trong HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced, hai mức 0 là căn trái và 1 là căn giữa.
- Gộp nút cửa sổ: TaskbarGlomLevel cùng đường dẫn, ba mức 0, 1, 2. Màn hình phụ dùng MMTaskbarGlomLevel.
- Kiểu hiển thị Search: SearchboxTaskbarMode trong HKCU\Software\Microsoft\Windows\CurrentVersion\Search, bốn mức 0 đến 3.
- Hiện Widgets: TaskbarDa, công tắc.
- Hiện nút Task View: ShowTaskViewButton, công tắc.

Quy ước bắt buộc cho mọi ca:
- Trước khi bấm Áp dụng lần đầu, ghi lại trạng thái ban đầu từng mục, gồm cả khóa chưa tồn tại.
- Sau mỗi lần ghi, đọc lại Registry và đối chiếu thay đổi nhìn thấy trên taskbar. Không lấy giá trị vừa ghi làm bằng chứng.
- Chụp ảnh taskbar trước và sau mỗi thay đổi nhìn thấy được.
- Sau mỗi ca, bấm Khôi phục và xác nhận khóa trở về đúng trạng thái ban đầu, kể cả trở về trạng thái chưa tồn tại.

Chạy lần lượt từng ca, mỗi ca báo thao tác đã làm, kết quả đọc lại được, và trạng thái Đạt, Không đạt hoặc Bị chặn kèm lý do. Ca nào cần giá trị Registry lạ thì đặt trước bằng PowerShell rồi mới mở ứng dụng. Nếu một ca làm taskbar hỏng, dừng lại và báo để tôi quay snapshot.
```

**Điều kiện xong.** Mười ca có trạng thái và bằng chứng. TS-01, TS-02 và TS-07 phải đạt, vì đây là điều kiện để một tùy chọn được vào hai preset.

## Prompt 3 — Các ca gián đoạn và lỗi

Chạy sau Prompt 2, mỗi ca bắt đầu từ snapshot `truoc-ca`. Đây là nhóm làm hỏng dữ liệu có chủ ý, nên không bao giờ chạy trên máy thật.

```
Tôi đang ở trong máy ảo VMware chạy Windows 11, có snapshot để quay lại, tài khoản người dùng thường, có customize-windows.exe ở thư mục hiện tại. Nhiệm vụ là thử các trường hợp lỗi giữa chừng của luồng áp dụng và khôi phục.

Tệp mốc khôi phục nằm ở %LOCALAPPDATA%\CustomizeWindows\taskbar-restore-v1.bin, dài 132 byte, mở đầu bằng CWT2.

Chạy lần lượt các kịch bản sau, mỗi kịch bản báo kết quả rồi dừng để tôi quay snapshot trước khi sang kịch bản kế:
1. Chặn ghi tệp mốc bằng cách giữ khóa độc quyền trên tệp hoặc bỏ quyền ghi của thư mục, rồi bấm Áp dụng. Kỳ vọng là không có cài đặt Windows nào bị ghi và thông báo nêu rõ chưa lưu được mốc.
2. Bấm Áp dụng rồi buộc tắt tiến trình ngay sau khi tệp mốc xuất hiện nhưng trước khi Registry đổi. Mở lại và cho biết ứng dụng hiểu trạng thái đó thế nào.
3. Bấm Áp dụng cho nhiều mục rồi buộc tắt tiến trình ngay sau mục đầu tiên đổi được. Mở lại rồi Khôi phục.
4. Sửa vài byte giữa tệp mốc, mở lại ứng dụng rồi thử Khôi phục. Kỳ vọng là ứng dụng báo không đọc được và không ghi đè cài đặt theo giá trị suy đoán.
5. Đặt trước một giá trị ngoài miền hợp lệ cho mức gộp nút hoặc kiểu Search, ví dụ 9, rồi mở ứng dụng và thử Áp dụng và Khôi phục.
6. Áp dụng xong, đổi một mục từ Settings của Windows, rồi bấm Khôi phục để xem ứng dụng báo xung đột thế nào.
7. Khởi động lại Explorer trong lúc ứng dụng đang mở, rồi thử đọc trạng thái và Khôi phục.

Với mỗi kịch bản, ghi lại thông báo ứng dụng hiển thị nguyên văn, nội dung tệp mốc dạng hex, và trạng thái Registry đọc lại được. Cho biết kịch bản nào để lại cài đặt Windows ở trạng thái dở dang mà không khôi phục được, vì đó là lỗi chặn đóng gói.
```

**Điều kiện xong.** Mỗi kịch bản có thông báo nguyên văn và trạng thái Registry sau đó. Không kịch bản nào để lại cài đặt Windows không khôi phục được.

## Prompt 4 — Ghi kết quả vào tài liệu

Chạy trên máy phát triển sau khi có kết quả từ máy ảo, vì bước này sửa mã nguồn và tài liệu.

```
Trong kho CustomizeWindows, tôi vừa chạy bộ ca TS và nhóm ca gián đoạn trên máy ảo. Kết quả tôi dán bên dưới.

[dán bảng kết quả từ Prompt 1, 2 và 3]

Hãy làm đúng những việc sau:
- Ghi đoạn bằng chứng vào docs/plans/kiem-thu-qa-ba.md theo đúng cách các đoạn bằng chứng hiện có đang viết, gồm phiên bản Windows, số bản dựng và mã ca đã xác nhận.
- Cập nhật trạng thái các ca liên quan. Ca nào chưa chạy thì giữ nguyên, không suy đoán kết quả.
- Nếu TS-01, TS-02 và TS-07 đã đạt trên một bản dựng của cả 25H2 và 26H2 cho một tùy chọn, thêm tùy chọn đó vào PRESET_VERIFIED trong crates/app/src/windows/desktop/taskbar.rs và cập nhật câu nêu lý do ở trang Taskbar.
- Nếu kết quả cho thấy một hành vi khác với tài liệu, sửa mục tương ứng trong docs/plans/ke-hoach-trien-khai.md.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Không thêm tùy chọn nào vào preset nếu chưa có bằng chứng trên cả hai phiên bản.
```

**Điều kiện xong.** Ba kiểm tra đạt. Bằng chứng có trong bộ ca QA. `PRESET_VERIFIED` chỉ chứa tùy chọn đã có bằng chứng trên cả hai phiên bản.
