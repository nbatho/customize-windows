# Prototype Taskbar Hiện nhanh

Bản desktop dùng trực tiếp kết quả thử của bản dựng **26300.9974**. Mở **Taskbar → Tùy chọn bổ sung & Quy tắc tự ẩn → Hiện nhanh, Alt+Tab & nút Taskbar**. Chọn tự ẩn và **Hiện nhanh** rồi bấm **Áp dụng**. Khi tự ẩn đã bật, **Hiện sau Alt+Tab** có hiệu lực ngay. Dùng Ctrl+K để tìm hai tùy chọn. Trên bản dựng khác, cả hai bị khóa. Các lệnh bên dưới dành cho thí nghiệm và chẩn đoán.

## Phạm vi của prototype

Ứng dụng Rust x64 có một cửa sổ Win32 để bật, tắt và khôi phục hành vi tự ẩn. Windows phải bật tự ẩn trước. Khi người dùng bật **Hiện nhanh**, prototype nhận sự kiện chuột qua Raw Input, nhận diện dải kích hoạt đang ẩn và gửi tín hiệu hiện đến taskbar của Explorer. Explorer thực hiện hoạt ảnh trượt của Windows. Tín hiệu nội bộ này được bật thử khi đối số bản dựng khớp cả số build và bản cập nhật của Windows 11 25H2 hoặc 26H2.

Chọn **Tắt và khôi phục** hoặc đóng cửa sổ để ngừng gửi tín hiệu. Prototype đọc trạng thái tự ẩn và điều khiển phần hiện trong phiên hiện tại. Nó không đổi giá trị tự ẩn, Registry hay thiết lập Smart App Control. Trên đường điều khiển bình thường, con trỏ thật tạo sự kiện đầu vào. Prototype đưa về tự ẩn Windows khi tùy chọn tắt, có lỗi gửi tín hiệu hoặc không nhận diện được taskbar phù hợp.

## Kết quả hiện có

| Môi trường | Kết quả |
|---|---|
| Windows 11 26H2 x64, build `26300.9974` | Đã đo **25 lượt bằng chuột thật**. Chế độ Hiện nhanh giảm trung vị thời gian bắt đầu dịch chuyển từ **88,74 ms** xuống **30,45 ms**. Đã đo lại sau khi tắt chế độ nhanh và xác nhận tự ẩn trở lại giá trị ban đầu. [Dữ liệu CSV](benchmarks/2026-12-03-taskbar-26h2-physical.csv) |
| Windows 11 25H2 x64 | Chưa có máy thử phiên bản này. |
| KDE Plasma 6 | Chưa có phiên Plasma trên phần cứng dùng chung để làm đối chứng. |
| Smart App Control **On** | Chưa có gói ký số hoặc máy chạy ở chế độ cưỡng chế. Máy 26H2 đọc được giá trị chế độ Evaluation. CiTool không cấp quyền đọc danh sách chính sách trong phiên này. |

### Phép đo bằng chuột thật ngày 3/12/2026

| Chế độ | Số lượt | Bắt đầu dịch chuyển, trung vị / p95 | Gần vị trí hiện đủ, trung vị / p95 |
|---|---:|---:|---:|
| Windows mặc định | 10 | 88,74 / 151,56 ms | 246,50 / 307,49 ms |
| Hiện nhanh | 10 | 30,45 / 37,77 ms | 186,74 / 193,86 ms |
| Sau khi tắt Hiện nhanh | 5 | 127,94 / 643,37 ms | 280,70 / 801,39 ms |

Trên lượt thử này, trung vị giảm **58,29 ms (66%)** ở mốc bắt đầu dịch chuyển và **59,76 ms (24%)** ở mốc gần hiện đủ. Các phép thử dùng cùng taskbar chính ở cạnh dưới và cùng tệp EXE có SHA-256 `8653c504458ee36ca41eda00f2f0d1b71ba667b49209c7299e2167f9aed5e56f`. Thứ tự thử là mặc định, bật Hiện nhanh rồi tắt Hiện nhanh. Bộ đo nhận sự kiện chuột do Windows báo và loại các sự kiện Windows gắn cờ mô phỏng. Ghi nguyên mọi mẫu, kể cả mẫu chậm sau khi tắt. [Windows mouse event flags](https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-msllhookstruct)

Sau khi đóng prototype, giá trị tự ẩn đọc lại là **tắt**, trùng trạng thái ban đầu. Tiến trình thử đã thoát và tệp khôi phục tạm đã được dọn.

Các mốc trên dựa vào hình học cửa sổ thông qua kích thước phần taskbar nằm trong màn hình. Mốc thứ hai coi taskbar đã gần hiện đủ khi còn cách tối đa 2 pixel theo chiều cao. Loạt mẫu nhỏ mô tả phép thử này, chưa xác nhận mốc khung hình hiển thị, thời điểm nhận cú bấm hoặc so sánh KDE Plasma. [Tiêu chí TB-13 đến TB-21](plans/kiem-thu-qa-ba.md#taskbar-và-hiệu-ứng-hệ-thống) · [Kiểm thử ứng dụng với Smart App Control](https://learn.microsoft.com/en-us/windows/apps/develop/smart-app-control/test-your-app-with-smart-app-control)

## Build và chạy trên máy thử

Chuẩn bị [môi trường Rust và MSVC](installation.md#dành-cho-người-phát-triển). Chạy các lệnh sau từ thư mục gốc:

```powershell
cargo build --locked --release --target x86_64-pc-windows-msvc -p customize-windows
$prototype = '.\target\x86_64-pc-windows-msvc\release\customize-windows.exe'
& $prototype --probe
& $prototype --lab-build 26300.9974
```

Thay số ví dụ bằng build và bản cập nhật chính xác từ `--probe` của máy thử. Bật tự ẩn từ Windows Settings, rồi bấm **Bật Hiện nhanh**. Rê chuột vào cạnh nơi taskbar nằm. Nhấn **Tắt và khôi phục** để thử lại với Windows mặc định. Khi thử ở chế độ chẩn đoán, dùng desktop thử với thanh chính ở cạnh dưới và không có ứng dụng toàn màn hình.

Đánh dấu **Hiện Taskbar sau Alt+Tab** để yêu cầu taskbar của màn hình đích hiện sau khi thả Alt. Đây là tùy chọn riêng và mặc định tắt. Prototype nhận thông báo chuyển ứng dụng của Windows. Bỏ chọn hoặc đóng prototype để ngừng nhận. Nút **Tắt và khôi phục** cũng tắt tùy chọn Alt+Tab khi đang bật Hiện nhanh bằng chuột. [Sự kiện chuyển ứng dụng của Windows](https://learn.microsoft.com/en-us/windows/win32/winauto/event-constants)

## Đo hình học để chẩn đoán

Lệnh sau dùng Python trên Windows để xác nhận đường tín hiệu và ghi thời gian hình học. Bộ đo di chuyển con trỏ trên desktop thử. Với cờ cuối, nó lưu trạng thái, tạm bật tự ẩn nếu cần và trả về trạng thái ban đầu khi kết thúc. Nếu tiến trình bị kết thúc cưỡng bức, dùng giá trị `appbar_flags` trong tệp `.restore.json` để kiểm tra lại tự ẩn trong Windows Settings. Cờ bit thấp `1` nghĩa là tự ẩn đã bật.

```powershell
python tools/measure-taskbar-reveal.py --prototype $prototype --build 26300.9974 --csv target/lab/26h2-geometry.csv --trials 30 --temporarily-enable-auto-hide
```

## So sánh độ phản hồi thực tế

Để lặp lại phép đo hình học bằng chuột thật trên Windows, dùng chế độ `--physical`. Cửa sổ hiển thị từng giai đoạn và số lượt hoàn tất. Rê chuột vào giữa mép dưới màn hình chính, đợi thanh hiện đủ, rồi rê lên và đợi thanh ẩn trước lượt kế tiếp. Dùng tên CSV mới mỗi lần chạy.

```powershell
python tools/measure-taskbar-reveal.py --prototype $prototype --build 26300.9974 --csv target/lab/26h2-physical.csv --physical --trials 30 --restore-trials 30 --temporarily-enable-auto-hide
```

Quay hoặc đo thao tác chuột thật theo TB-13. Dùng cùng màn hình, chuột, tần số làm tươi và phần cứng cho KDE Plasma, Windows mặc định và bản thử. Ghi riêng phiên bản, build, KB và cấu hình mỗi phép đo. Bắt đầu ở cùng cạnh kích hoạt và dùng một nút thử để xác định khi nào taskbar nhận được cú bấm.

Mỗi tập dữ liệu cần ít nhất 30 lượt, một dòng cho mỗi lượt. Dùng đầu đề CSV `trial,first_frame_ms,interactive_ms` và ba tệp riêng cho Plasma, Windows mặc định và Hiện nhanh. Công cụ từ chối cột thừa, mã lượt trống hoặc trùng sau khi bỏ khoảng trắng hai đầu và đường dẫn trỏ tới cùng một tệp. Ghi riêng các lần taskbar không hiện hoặc không nhận cú bấm để đánh giá lỗi chức năng. Dùng dữ liệu hình học để chẩn đoán. Công cụ so sánh nhận dữ liệu đo khung hình và thao tác thật.

```powershell
python tools/compare-taskbar-latency.py --plasma target/lab/plasma.csv --windows-default target/lab/26h2-native.csv --windows-fast target/lab/26h2-fast.csv --refresh-hz 60
python tools/compare-taskbar-latency.py --plasma target/lab/plasma.csv --windows-default target/lab/25h2-native.csv --windows-fast target/lab/25h2-fast.csv --refresh-hz 60
```

Kết quả gồm trung vị và p95 cho hai mốc. Máy thử ứng viên ký số cần trải qua cùng hai phép đo với Smart App Control **On**, sau khi xác minh chữ ký và hash. [Quy trình phát hành](releasing.md)
