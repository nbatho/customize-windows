# Prompt hoàn thiện CustomizeWindows

Dán prompt tổng vào Codex khi mở đúng workspace. Để làm riêng một giai đoạn, dán khối tương ứng bên dưới. [Khảo sát repo và giấy phép](nghien-cuu-tai-su-dung.md) · [Kế hoạch](ke-hoach-trien-khai.md) · [QA/BA](kiem-thu-qa-ba.md)

## Prompt tổng

```text
Hãy lập kế hoạch và triển khai các phần còn thiếu của CustomizeWindows theo
docs/plans/prompt-hoan-thien-app.md. Đọc quy tắc chung và các giai đoạn trong
tệp đó. Đối chiếu HEAD, TODO, kết quả QA mới nhất và mã nguồn trước khi sửa.
Lập bảng gồm vấn đề, bằng chứng, phần tái sử dụng, thay đổi cần làm, ca kiểm
thử và điều kiện hoàn thành. Bỏ qua phần đã có bằng chứng đạt trên bản cần thử.

Sau khi lập bảng, bắt đầu ngay với giai đoạn 1. Thực hiện lần lượt 1 đến 7.
Giai đoạn 8 là nghiên cứu tùy chọn, tách khỏi điều kiện phát hành bản đầu.
CustomizeWindows phát hành miễn phí và mã nguồn mở theo GPL-3.0-only.
Trước khi viết mới, tìm trong workspace rồi đọc mã nguồn các repo được nêu
ở từng giai đoạn. Chủ động dùng lại phần phù hợp qua crate, công cụ, mô-đun
hoặc chuyển mã tương thích sang Rust. Có thể dùng trực tiếp mã GPLv3.
Chọn một lỗi có thể tái hiện, xác định tệp và hàm giải quyết lỗi ở upstream,
thử phần nhỏ nhất và so sánh trước/sau. Nếu bỏ phương án này, nêu lý do
cụ thể và tiếp tục bằng phương án phù hợp hơn. Không cần viết lại toàn bộ.

Ghi nguồn, commit, giấy phép và thay đổi cho từng phần thực sự dùng theo
docs/plans/nghien-cuu-tai-su-dung.md. Giữ thông báo tác giả, ngày sửa và
mã nguồn tương ứng khi phân phối. Kiểm tra riêng tài sản, DLL, Phím tắt
và phụ thuộc. Không tự tạo fork công khai hay đẩy mã lên dịch vụ bên ngoài.

Khi thiếu môi trường kiểm thử, ghi rõ bước còn thiếu, chuẩn bị ca tái hiện
và tiếp tục phần độc lập. Giữ nguyên khóa hỗ trợ trên bản dựng chưa xác nhận.
Không tự công bố bản phát hành. Cuối mỗi giai đoạn, cập nhật bảng tiến độ,
ghi các tệp đã sửa, nguồn đã dùng, lệnh đã chạy, kết quả và rủi ro còn lại.
```

## Quy tắc chung

- Đọc `AGENTS.md`, `docs/plans/ke-hoach-trien-khai.md`, `docs/architecture.md`, `CONTRIBUTING.md`, `TODO.md`, `docs/plans/kiem-thu-qa-ba.md` và `docs/plans/nghien-cuu-tai-su-dung.md`. Ưu tiên phạm vi hiện hành khi gặp mô tả lịch sử. Giữ thay đổi của người dùng.
- Đọc `LICENSE`. Ưu tiên dùng lại mã tương thích với `GPL-3.0-only`, kể cả mã GPLv3 chuyển sang Rust. Chốt commit, kiểm tra giấy phép ở từng tệp, phụ thuộc và tài sản. Với mã chưa rõ quyền, tiếp tục phần độc lập và chọn nguồn thay thế. Ghi kết quả theo mẫu trong tài liệu khảo sát. Bản dùng lại phải qua ca hồi quy và so sánh tài nguyên với bản hiện có.
- Giữ logic quyết định trong core. Đặt Win32, FFI và `unsafe` ở phần tích hợp Windows, giải thích điều kiện an toàn. Giữ vòng lặp chờ sự kiện. Xác minh mốc trước khi ghi cài đặt, đọc lại sau ghi, giữ mốc khi lỗi và tôn trọng thay đổi bên ngoài.
- Dùng hồ sơ biệt lập. Các ca có thể làm gián đoạn Explorer, thay đổi hệ thống hoặc cài/gỡ phần mềm dùng máy thử có snapshot. Ghi riêng mô phỏng và Windows thật, gồm phiên bản, build, DPI, số màn hình và mã ca. Giữ dữ liệu người dùng, ảnh máy thử, khóa ký và PDB ngoài kho.
- Khi sửa hành vi hoặc điều kiện hỗ trợ, cập nhật kế hoạch, QA/BA và tiến độ trong TODO. Khi sửa mã, chạy các lệnh dưới đây và ca chuyên biệt liên quan. Báo riêng ca thất bại, bị bỏ qua hoặc chưa chạy.

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings
cargo test --workspace --locked --target x86_64-pc-windows-msvc
cargo build --release --workspace --locked --target x86_64-pc-windows-msvc
```

## 1. Kính mờ Explorer, Start, Win+A và Win+N

```text
Áp dụng quy tắc chung trong docs/plans/prompt-hoan-thien-app.md. Xử lý GL-17
trước. Đọc lịch sử bản 10–12 trong QA, tools/test-explorer-glass.ps1,
crates/core/src/explorer_glass.rs và crates/explorer-glass/src/{bar,frame}.rs.
Tìm trong Windows 11 File Explorer Styler của Windhawk phần theo dõi cây
XAML, áp lại kiểu và hoàn tác khi thay phần tử. Trong ExplorerBlurMica tìm
phần xử lý nền WinUI và đổi chủ đề. Chọn hàm có thể dùng lại để xử lý lỗi
tái hiện được, giữ điều kiện LGPL của phần liên quan. Kiểm tra phụ thuộc vào
runtime Windhawk trước khi chuyển logic sang DLL Rust. Xác định bản
đang chạy rồi tái hiện trên 26300.9974 nếu có máy thử. Tách lỗi đo do che
cửa sổ hoặc mất tiêu điểm khỏi lỗi lớp nền cha, cọ và phần tử được tạo lại.
Thêm ca hồi quy trước khi sửa nguyên nhân đã xác định.

Đạt GL-17 khi page=true, hơn 48/144 điểm thay đổi theo nền trên từng trang,
sau phóng to giảm tối đa 18 điểm và qua các bước quan sát thủ công. Chạy
lại nếu INCONCLUSIVE. Hồi quy GL-15, GL-16, GL-18 đến GL-20, kiểm tra
Start, Win+A, Win+N, sáng/tối, thu nhỏ, đổi tab và trả nền khi thoát.
Giữ chế độ vẽ trong Explorer ở thử nghiệm nếu còn thiếu bằng chứng.
```

## 2. Khôi phục an toàn

```text
Áp dụng quy tắc chung trong docs/plans/prompt-hoan-thien-app.md. Lập bảng
RV-01 đến RV-17, FE-01, FE-02 và TS-07. Tìm khoảng trống trong các ca sẵn có.
Kiểm tra lỗi ghi mốc, tiến trình dừng giữa hai lần ghi, đổi từ Settings,
khởi động lại Explorer, mở hai phiên, khôi phục lặp và gỡ khi còn mốc.
Tạo lỗi có kiểm soát trong bộ giả lập. Xác nhận từng mục đã trả đúng giá trị
hoặc trạng thái vốn chưa thiết lập. Giữ mốc còn lỗi để thử lại. Tách kết quả
khôi phục trên máy thử khỏi kết quả mô phỏng. Báo rõ điều kiện chặn gỡ an toàn.
```

## 3. Taskbar cơ bản, Hiện nhanh và Alt+Tab

```text
Áp dụng quy tắc chung trong docs/plans/prompt-hoan-thien-app.md. Đối chiếu
TS-01 đến TS-10, TE-01 và FE-03 với Settings cùng Taskbar thật. Chạy TB-13
đến TB-25 trên bản hỗ trợ, kiểm tra khóa riêng trên bản khác. Thử hai màn
hình khác DPI, cạnh chung, Snap, toàn màn hình và Alt+Tab. Kiểm tra đăng ký
và gỡ Raw Input khi tắt, khôi phục và thoát.

Đọc Taskbar auto-hide speed của Windhawk. Nếu chậm ở bước trượt, thử dùng
lại phép tính thời lượng hoạt ảnh trong bản thử biệt lập. Nếu chậm trước
phản hồi đầu tiên, kiểm tra đường nhận sự kiện ở reveal.rs trước. Dùng
tools/measure-taskbar-reveal.py và tools/compare-taskbar-latency.py, kiểm tra
bằng tools/test_taskbar_measurement.py. Thu ít nhất 30 lượt mỗi cấu hình,
tính p95 cho phản hồi đầu tiên và lúc bấm được. So với Windows mặc định,
sau khi tắt và KDE Plasma 6 trên cùng phần cứng. Báo thiếu đối chứng nếu
chưa đo được. Chỉ kết luận theo ngưỡng nghiệm thu có dữ liệu hỗ trợ.
```

## 4. Nền Taskbar, Dock, cỡ và né cửa sổ

```text
Áp dụng quy tắc chung trong docs/plans/prompt-hoan-thien-app.md. Tìm và
thử chuyển phần còn thiếu trong logic chọn trạng thái nền của TranslucentTB,
nhận diện cửa sổ theo màn hình của taskbar-auto-hide-when-maximized và tính
kích thước của taskbar-icon-size sang Rust. Tách phép tính khỏi hook C++,
kiểm tra kết quả bằng dữ liệu mẫu trước khi nối với adapter Win32 hiện có.
Lập bảng TA-01 đến TA-13. Kiểm tra danh sách build trong taskbar_background.rs trước
khi thử. Ưu tiên 26300.10248 và 26300.10251 nếu còn trong phạm vi.
Thử quy tắc .exe, đổi tiêu điểm, phóng to, thu nhỏ, Start, Search, kéo qua
hai màn hình, tự ẩn và nhấn phím tắt. Với từng preset Dock, đối chiếu lề,
viền, góc, chiều cao, kích thước icon, vùng bấm, menu và vùng làm việc.
Kiểm tra khi cây XAML được tạo lại và khi tắt hiệu ứng. Xác nhận Taskbar cơ
bản vẫn dùng được khi mod bị khóa. Ghi rõ build nào đạt từng tính năng.
```

## 5. Quản lý cửa sổ, Trong suốt và Hồ sơ cá nhân

```text
Áp dụng quy tắc chung trong docs/plans/prompt-hoan-thien-app.md. Chạy WM-01
đến WM-10 và PR-01 đến PR-04. Kiểm tra cửa sổ mới, cửa sổ hiện lại, game,
ngoại lệ, viền, Ctrl+Alt+T, Ctrl+Alt+M, Alt+con lăn và độ đậm khi đổi tiêu
điểm bằng ứng dụng thử ở tiến trình khác. Kiểm tra chuyển hồ sơ cũ, lỗi ghi,
tắt tự ẩn khi đang theo dõi Alt+Tab và thoát hẳn. Xác nhận cửa sổ được trả
về trạng thái thích hợp và thay đổi bên ngoài được giữ. Chỉ sửa lỗi trong
phạm vi hiện hành, giữ quyết định dừng mở rộng hai mô-đun đã ghi trong TODO.
```

## 6. Tải ứng dụng, giao diện và hiệu năng

```text
Áp dụng quy tắc chung trong docs/plans/prompt-hoan-thien-app.md. Chạy AD-01
đến AD-11 với WinGet và hai hồ sơ trên hai máy thử. Thử mã CW1, gói ngoài
kho, mất mạng, hủy, thử lại, đường dẫn tiếng Việt, đổi ổ, từ chối UAC và
bộ cài bỏ qua vị trí. Phân biệt tải xong, cài xong và xác minh đúng thư mục.
Chạy UI-01 đến UI-09 ở 100%, 150%, 200%, sáng/tối, tương phản cao, Narrator,
điều hướng bàn phím và khay sau khi Explorer khởi động lại.

Chạy PF-01 đến PF-06 theo QA với tools/measure-taskbar-resources.py và
phép đo bổ sung cần thiết. So riêng app và Explorer khi tắt, bật, khôi phục,
ở khay và sau nhiều vòng mở đóng. Ghi mức chênh RAM, CPU, handle, kích thước
EXE, DLL so với mốc cũ. Để số đo gói ký cho giai đoạn 7 nếu chưa có gói.
```

## 7. Bộ cài, ký số và điều kiện phát hành

```text
Áp dụng quy tắc chung trong docs/plans/prompt-hoan-thien-app.md và đọc
docs/releasing.md. Ưu tiên dùng NSIS và cơ chế ký trình gỡ có sẵn. Tạo script
đóng gói có thể lặp lại, kiểm tra phiên bản EXE, DLL, giấy phép và nguồn
biểu tượng. Thử luồng nâng cấp, mốc chưa khôi phục và DLL còn đang nạp trên
máy thử. Kèm LICENSE, thông báo bên thứ ba và gói mã nguồn tương ứng.
Dựng thử từ gói nguồn sạch. Chuẩn bị liên kết tải mã nguồn miễn phí cạnh
từng gói nhị phân. Chỉ tạo ứng viên phát hành khi các ca bắt buộc đã đạt.

Tách bản thử khỏi gói ký chính thức. Khi có danh tính và chứng thư phù hợp,
ký EXE và DLL, ký trình gỡ trước khi nhúng, ký bộ cài cuối cùng, xác minh
SignTool và ghi SHA-256. Thử đúng gói ký trên máy sạch với Smart App Control
On, kiểm tra cài, bật/tắt, khôi phục, gỡ, dung lượng và độ trễ. Lập bảng
điều kiện đạt, chưa đạt và chưa xác minh theo từng build. Không phát hành
công khai trong tác vụ này.
```

## 8. Nghiên cứu tùy chọn về clipboard iPhone → Windows

```text
Áp dụng quy tắc chung trong docs/plans/prompt-hoan-thien-app.md. Đọc
docs/plans/nghien-cuu-clipboard-dien-thoai.md nếu có. Kiểm tra mã, giấy phép
đúng phiên bản và các hành động trong Phím tắt iOS. Thử nguyên mẫu biệt lập
dùng lại bộ nhận văn bản Rust từ AirDropPro và crate clipboard-win. Đánh giá
tái sử dụng luồng gửi của Clipboard Bridge bản GPLv3 hiện tại. Kiểm tra định
dạng yêu cầu của mỗi dự án trước khi ghép. Thử Copy → kích hoạt Phím tắt →
Ctrl+V với dữ liệu giả, giới hạn văn bản một chiều. Không mở cổng trên máy
chính, không tự đổi tường lửa và không dùng dữ liệu clipboard cá nhân.

Ưu tiên CLIP-01, CLIP-02. Đo số thao tác, số lần hỏi quyền, p95 qua 30 lần
gửi 1 KiB và tỉ lệ lỗi. Đánh giá ghép thiết bị, HTTPS, hủy ghép, nội dung
trùng hoặc đến muộn, clipboard bận, nhật ký và tài nguyên theo CLIP-03 đến
CLIP-05. Nếu thiếu thiết bị, ghi rõ giới hạn. Bàn giao khuyến nghị có nên
tích hợp và phương án kiểm chứng. Giữ tính năng ngoài bản phát hành hiện tại.
```
