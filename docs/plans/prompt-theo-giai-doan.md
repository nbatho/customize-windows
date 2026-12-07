# Kế hoạch prompt theo từng giai đoạn

[Kế hoạch triển khai](./ke-hoach-trien-khai.md) · [Bộ ca QA và BA](./kiem-thu-qa-ba.md) · [Quy ước đóng góp](../../CONTRIBUTING.md)

Tài liệu này chia phần việc taskbar của bản đầu thành các giai đoạn nhỏ, mỗi giai đoạn một prompt dùng được ngay trong phiên làm việc mới. Phạm vi là năm tùy chọn đã vào bản đầu cộng phần nối vào hai preset, tương ứng [bước 2](./ke-hoach-trien-khai.md#2-xây-dựng-phần-taskbar-bằng-win32) và [bước 3](./ke-hoach-trien-khai.md#3-hoàn-thiện-áp-dụng-và-khôi-phục) của kế hoạch triển khai.

## Cách dùng

- Mỗi giai đoạn là một nhánh và một pull request theo [quy ước đóng góp](../../CONTRIBUTING.md). Tên nhánh gợi ý ghi ở từng mục.
- Giai đoạn nào có ghi thay đổi lên hệ thống đều giữ đúng điều kiện chặn: mốc khôi phục ghi xong và đọc lại được thì mới thực hiện thay đổi đầu tiên, theo [mốc khôi phục trước mọi thay đổi](./ke-hoach-trien-khai.md#mốc-khôi-phục-trước-mọi-thay-đổi) và ca RV-15.
- Chạy đủ ba kiểm tra trước khi kết thúc giai đoạn:

```powershell
cargo fmt --all -- --check
```

```powershell
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings
```

```powershell
cargo test --workspace --locked --target x86_64-pc-windows-msvc
```

- Giai đoạn chỉ xong khi **Điều kiện xong** đạt đủ. Ca cần máy Windows thật được ghi riêng ở cột ca QA, không chặn việc hợp nhất mã nếu đã có kiểm thử giả lập tương ứng.
- Prompt viết cho một phiên không có ngữ cảnh trước. Giữ nguyên câu cuối của mỗi prompt về tài liệu, vì [quy tắc dự án](../../AGENTS.md) yêu cầu cập nhật kế hoạch và bộ ca khi hành vi đổi.
- Thứ tự giai đoạn 0 đến 5 là bắt buộc. Giai đoạn 2, 3 và 4 độc lập với nhau sau khi giai đoạn 1 xong, nên có thể làm song song trên các nhánh riêng nếu không chạm cùng tệp.

## Tổng quan

| Giai đoạn | Nội dung | Nhánh gợi ý | Ca QA liên quan |
|---|---|---|---|
| 0 | Mở `Value` nhận giá trị số và nâng cấp định dạng mốc khôi phục | `refactor/value-so-nguyen` | RV-02, RV-11, TS-02 |
| 1 | Thêm `TaskbarAl` làm mục số đầu tiên, đủ luồng tới giao diện | `feat/taskbar-can-nut` | TS-01, TS-05, TS-07 |
| 2 | Gộp nút cửa sổ, gồm màn hình phụ | `feat/taskbar-gop-nut` | TS-01, TS-03 |
| 3 | Kiểu hiển thị Search | `feat/taskbar-kieu-search` | TS-01, TS-04 |
| 4 | Hiện Widgets và hiện nút Task View, kèm nhận diện khả dụng | `feat/taskbar-widgets-taskview` | TS-01, TS-06 |
| 5 | Nối năm mục vào hai preset Gọn và Làm việc | `feat/taskbar-presets` | PS-01 đến PS-12, TS-09 |
| 6 | Hồi quy giả lập cho lỗi giữa chừng và giá trị lạ | `test/taskbar-truong-hop-bien` | TS-09, TS-10, RV-05, RV-09 |
| 7 | Chạy bộ ca TS trên máy thật và ghi bằng chứng | `docs/ket-qua-ts` | TS-01 đến TS-10 |
| 8 | Đo lại tài nguyên và dung lượng sau khi thêm năm mục | `docs/do-tai-nguyen-taskbar` | PF-01, PF-02, PF-04, PF-06 |

## Giai đoạn 0 — Mở `Value` nhận giá trị số

Năm tùy chọn mới có ba mục dùng DWORD nhiều giá trị, nên `Value` phải mang được số. Việc này chạm định dạng tệp mốc khôi phục, vốn đang mã hóa `Off`, `On` và `Missing` thành `0`, `1` và `2`. Mốc gốc phải đọc lại được sau khi nâng cấp, vì người dùng có thể đang có một lượt áp dụng dở dang.

```
Trong kho CustomizeWindows, mở `Value` trong crates/core/src/taskbar_settings.rs để mang được giá trị DWORD nhiều mức, giữ nguyên ý nghĩa của Missing là khóa chưa tồn tại.

Yêu cầu:
- Thay số lượng cố định 2 trong `Setting::ALL` và `Records` bằng `Setting::ALL.len()`, chưa thêm mục mới nào.
- Sửa mọi chỗ trình biên dịch báo lỗi sau thay đổi, giữ nguyên hành vi hiện tại của AutoHide và Transparency.
- Định dạng tệp mốc khôi phục trong crates/app/src/windows/taskbar_settings.rs phải đánh số phiên bản và vẫn đọc được tệp đã ghi theo định dạng cũ. Chỉ ghi theo định dạng mới.
- Thêm unit test cho hai chiều đọc và ghi của định dạng mới, và một test đọc được dữ liệu định dạng cũ.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Điều kiện xong.** Ba kiểm tra đạt. Có test đọc tệp mốc định dạng cũ. Hành vi của hai mục hiện có không đổi khi thử bằng tay trên máy Windows.

## Giai đoạn 1 — Thêm `TaskbarAl`

Mục số đầu tiên đi hết luồng từ Registry tới giao diện, nên giai đoạn này định hình cách các mục sau được thêm. Làm xong một mục trọn vẹn trước khi thêm mục thứ hai.

```
Trong kho CustomizeWindows, thêm tùy chọn Taskbar "Căn nút taskbar" dùng khóa TaskbarAl trong HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced, với hai mức căn giữa và căn trái.

Yêu cầu:
- Thêm một biến thể vào `Setting`, đi hết luồng đọc, lưu mốc, ghi, đọc lại xác minh và khôi phục như hai mục hiện có.
- Khóa chưa tồn tại là mặc định của Windows. Lưu đúng trạng thái đó vào mốc và khôi phục phải trả khóa về trạng thái chưa thiết lập.
- Sau khi ghi, thông báo thay đổi cho Explorer bằng một helper dùng chung để các mục sau tái sử dụng.
- Hiện mục trên trang Taskbar của cửa sổ desktop, hiển thị trạng thái đọc được gồm cả trạng thái mặc định Windows.
- Thêm unit test cho ánh xạ giá trị và cho quyết định ghi hay bỏ qua khi giá trị đã khớp.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Điều kiện xong.** Ba kiểm tra đạt. Trên máy Windows 11 x64, đổi hai chiều rồi đọc lại khớp Settings. Khôi phục trả khóa về trạng thái trước đó, gồm ca khóa chưa tồn tại. TS-05 ghi kèm một lượt thử với Hiện nhanh đang bật để xác nhận cạnh kích hoạt không đổi.

## Giai đoạn 2 — Gộp nút cửa sổ

```
Trong kho CustomizeWindows, thêm tùy chọn Taskbar "Gộp nút cửa sổ" dùng TaskbarGlomLevel cho màn hình chính và MMTaskbarGlomLevel cho màn hình phụ, với ba mức luôn gộp, gộp khi thanh đầy và không gộp.

Yêu cầu:
- Theo đúng cách mục TaskbarAl đã làm, dùng lại helper thông báo Explorer.
- Hai khóa là hai mục độc lập trong `Setting`, để người dùng đổi màn hình chính mà không đổi màn hình phụ.
- Giao diện nói rõ mục màn hình phụ chỉ có tác dụng khi Windows đang bật taskbar trên mọi màn hình.
- Thêm unit test cho ánh xạ ba mức và cho giá trị nằm ngoài ba mức đó, trường hợp này phải báo trạng thái không nhận diện được chứ không suy đoán mặc định.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Điều kiện xong.** Ba kiểm tra đạt. TS-03 chạy ở cấu hình một và hai màn hình, có ảnh trước và sau cho từng mức.

## Giai đoạn 3 — Kiểu hiển thị Search

```
Trong kho CustomizeWindows, thêm tùy chọn Taskbar "Kiểu hiển thị Search" dùng khóa SearchboxTaskbarMode trong HKCU\Software\Microsoft\Windows\CurrentVersion\Search, với bốn mức ẩn, biểu tượng, ô tìm kiếm và biểu tượng kèm nhãn.

Yêu cầu:
- Theo đúng cách các mục trước đã làm. Lưu ý khóa này nằm ở đường dẫn khác, không thuộc Explorer\Advanced.
- Giao diện nói rõ mức ẩn chỉ ẩn nút trên taskbar, không tắt tính năng tìm kiếm của Windows.
- Thêm unit test cho ánh xạ bốn mức và cho giá trị ngoài miền.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Điều kiện xong.** Ba kiểm tra đạt. TS-04 chạy đủ bốn mức, mỗi mức xác nhận mở được tìm kiếm bằng bàn phím.

## Giai đoạn 4 — Widgets và Task View

Hai mục này là bool nên mã ngắn, nhưng chúng là nơi phần nhận diện khả dụng phải đúng, vì Widgets có thể đã bị gỡ hoặc bị chính sách tắt và nút Task View không có trên mọi bản dựng.

```
Trong kho CustomizeWindows, thêm hai tùy chọn Taskbar bool: "Hiện Widgets" dùng TaskbarDa và "Hiện nút Task View" dùng ShowTaskViewButton, cả hai trong HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced.

Yêu cầu:
- Theo đúng cách các mục trước đã làm.
- Thêm kiểm tra khả dụng cho từng mục. Khi thành phần không có trên máy hoặc bị chính sách tắt, khóa tùy chọn trong giao diện kèm lý do đọc được, và không báo áp dụng thành công khi taskbar không đổi.
- Một mục không khả dụng không được làm lượt áp dụng của các mục còn lại thất bại.
- Thêm unit test cho đường không khả dụng bằng bộ điều hợp giả lập.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Điều kiện xong.** Ba kiểm tra đạt. TS-06 có kết quả trên một máy đã gỡ hoặc tắt Widgets. TS-01 chạy lại cho cả năm mục sau giai đoạn này.

## Giai đoạn 5 — Nối vào hai preset

```
Trong kho CustomizeWindows, nối năm tùy chọn Taskbar đã có vào hai preset Gọn và Làm việc, thay cho trạng thái chờ xác minh hiện tại.

Gọn: gộp cửa sổ theo ứng dụng, Search ở mức biểu tượng, Widgets ẩn.
Làm việc: gộp nút khi thanh đầy, hiện nút Task View.

Yêu cầu:
- Một lượt áp dụng preset là một giao dịch, chạy trên luồng công việc, mỗi mục vẫn được lưu mốc và đọc lại xác minh riêng.
- Lỗi của một mục không làm mất mốc của các mục khác, và thông báo nêu đúng mục bị lỗi.
- Lần áp dụng thứ hai không ghi đè mốc gốc của lần đầu.
- Mục không khả dụng bị loại khỏi preset kèm lý do, và giao diện không báo cả preset đã đạt.
- Thêm unit test cho chọn preset, cho ca lỗi giữa chừng và cho ca áp dụng lại.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Điều kiện xong.** Ba kiểm tra đạt. PS-01 đến PS-12 chạy trên một bản dựng của mỗi phiên bản mục tiêu. RV-03 và RV-04 đạt.

## Giai đoạn 6 — Hồi quy trường hợp biên

```
Trong kho CustomizeWindows, bổ sung kiểm thử giả lập cho các trường hợp biên của năm tùy chọn Taskbar.

Các ca cần có:
- Bộ chuyển báo ghi thành công nhưng đọc lại giữ giá trị cũ, cho một mục bool và một mục nhiều giá trị.
- Registry có sẵn giá trị ngoài miền hợp lệ cho mục nhiều giá trị. Ứng dụng giữ nguyên giá trị hiện tại, lưu được giá trị lạ đó vào mốc và trả lại được khi khôi phục.
- Giá trị bị đổi từ bên ngoài sau khi áp dụng, kiểm tra đường báo xung đột trước khi ghi đè.
- Lỗi một mục trong lúc khôi phục nhiều mục, rồi thử lại.
- Buộc đóng sau khi lưu mốc và trước lần ghi đầu tiên, và sau lần ghi đầu tiên.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/kiem-thu-qa-ba.md với kết quả giả lập đã có.
```

**Điều kiện xong.** Ba kiểm tra đạt. TS-09, TS-10, RV-05, RV-07, RV-08 và RV-09 có kết quả giả lập ghi trong bộ ca.

## Giai đoạn 7 — Chạy bộ ca TS trên máy thật

Giai đoạn này không viết mã sản phẩm. Nó biến các ca đang chờ chạy thành kết quả có bằng chứng, và là điều kiện để năm mục được giữ trong preset.

```
Trong kho CustomizeWindows, chạy bộ ca TS-01 đến TS-10 trong docs/plans/kiem-thu-qa-ba.md trên máy Windows 11 x64 và ghi kết quả.

Yêu cầu:
- Ghi bản dựng và KB Windows, cấu hình màn hình, DPI, giá trị trước và sau của từng khóa, ảnh chụp taskbar trước và sau.
- Với TS-03, TS-04 và TS-10, ghi rõ từng mức đã thử. Với TS-05, ghi kèm số đo độ phản hồi để đối chiếu TB-13.
- Ghi kết quả vào mục Năm tùy chọn Taskbar của bản đầu trong docs/plans/kiem-thu-qa-ba.md theo cùng cách các mục kiểm tra khói khác đã ghi.
- Mục nào không đạt thì nêu lý do và đề xuất rút khỏi preset, không giữ ở trạng thái chưa xác minh.
```

**Điều kiện xong.** TS-01, TS-02 và TS-07 đạt trên một bản dựng của mỗi phiên bản mục tiêu. Các ca còn lại có kết quả hoặc lý do bị chặn.

## Giai đoạn 8 — Đo lại tài nguyên và dung lượng

```
Trong kho CustomizeWindows, đo lại tài nguyên và dung lượng sau khi thêm năm tùy chọn Taskbar, theo các ca PF-01, PF-02, PF-04 và PF-06 trong docs/plans/kiem-thu-qa-ba.md.

Yêu cầu:
- Dùng bản release x64 cùng cấu hình build, ghi cấu hình máy và các tiến trình đo.
- So với mốc tham chiếu trong docs/plans/ke-hoach-trien-khai.md: 15 MiB RAM riêng và 25 MiB bộ nhớ riêng đã cam kết khi ở khay, 0,5% một bộ xử lý logic trong 5 phút chờ, 10 MiB bộ cài và 20 MiB tệp đã cài.
- Nếu vượt mốc, nêu nguồn phát sinh trước khi đề xuất đổi ngưỡng.
- Ghi số đo vào docs/benchmarks và cập nhật mục liên quan trong hai tài liệu kế hoạch.
```

**Điều kiện xong.** Có số đo cho cả bốn ca, đối chiếu với mốc tham chiếu, và ghi rõ ngưỡng đã chốt cùng lý do nếu phát hiện hồi quy.

## Trạng thái triển khai

Mã và kiểm thử giả lập cho giai đoạn 0–6 đã có. Giai đoạn 7 còn chờ đối chiếu Taskbar trên cả hai phiên bản Windows mục tiêu. Giai đoạn 8 đã có kích thước hai bản EXE và mốc Explorer khi ứng dụng chưa chạy. Các lượt đo RAM và CPU của ứng dụng cùng dung lượng bộ cài đã ký vẫn còn chờ. [Kết quả QA](./kiem-thu-qa-ba.md#năm-tùy-chọn-taskbar-của-bản-đầu) · [Đo tài nguyên và dung lượng](../benchmarks/2026-12-05-taskbar-resources.md)

## Sau các giai đoạn

Khi các giai đoạn 0–8 xong, phần taskbar của bản đầu đã đủ cho [bước 5](./ke-hoach-trien-khai.md#5-nghiệm-thu-qa-và-ba-trước-đóng-gói). Hai việc còn lại của bản đầu không thuộc chuỗi này và chạy song song: đo đối chứng KDE Plasma cùng phép đo khung hình của **Hiện nhanh** trên máy 25H2, và preset File Explorer.
