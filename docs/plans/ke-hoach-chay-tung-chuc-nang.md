# Kế hoạch chạy và nghiệm thu tuần tự từng chức năng

[Kế hoạch triển khai](./ke-hoach-trien-khai.md) · [Bộ ca QA và BA](./kiem-thu-qa-ba.md) · [TODO](../../TODO.md) · [Quy ước đóng góp](../../CONTRIBUTING.md)

Dự án đã viết mã cho gần hết các mô-đun nhưng chưa có chức năng nào được nghiệm thu trọn vẹn trên máy mục tiêu. Tài liệu này sắp các chức năng **đang có mã** thành một hàng đợi, từ đơn giản tới phức tạp, và chỉ cho chuyển sang chức năng sau khi chức năng trước đã đạt cổng nghiệm thu.

Đây là tài liệu thực thi, không phải tài liệu phạm vi. Phạm vi và điều kiện ra mắt vẫn ở [kế hoạch triển khai](./ke-hoach-trien-khai.md).

## Nguyên tắc

- **Một chức năng tại một thời điểm.** Không mở chức năng thứ hai khi chức năng đang làm chưa đạt cổng. Lỗi tìm được giữa chừng thuộc chức năng đang làm, sửa ngay, không dồn sang sau.
- **Thứ tự theo số lượng thành phần phải đúng cùng lúc**, không theo giá trị với người dùng. Chức năng không ghi gì vào Windows đứng trước. Chức năng phụ thuộc bản dựng đứng cuối.
- **Lỗi chặn thì dừng hàng đợi.** Nếu một chức năng không đạt được cổng vì Windows không cho, ghi lý do, rút nó khỏi bản đầu, rồi mới đi tiếp. Không để nó ở trạng thái nửa vời.
- **Mỗi chức năng một nhánh và một pull request** theo [quy ước đóng góp](../../CONTRIBUTING.md).
- Thứ tự này độc lập với [kế hoạch prompt cho hover và tooltip](./prompt-hover-giao-dien.md). Việc hover là lớp giao diện chạy song song, không nằm trong hàng đợi này.

## Cổng nghiệm thu dùng chung

Một chức năng chỉ được coi là **hoàn thiện** khi đạt đủ cả tám mục dưới đây. Mục nào không áp dụng thì ghi **Không áp dụng** kèm lý do, không bỏ trắng.

1. Ba kiểm tra xanh:

```powershell
cargo fmt --all -- --check
```

```powershell
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings
```

```powershell
cargo test --workspace --locked --target x86_64-pc-windows-msvc
```

2. Mọi ca QA của chức năng đó đạt trên một bản dựng **26H2**, và các ca bắt buộc của nó đạt thêm trên một bản dựng **25H2**.
3. Với chức năng ghi vào Windows: áp dụng, đọc lại giá trị thực tế, rồi khôi phục trả đúng trạng thái ban đầu, gồm cả trạng thái khóa chưa tồn tại.
4. Đóng ứng dụng giữa lúc đang áp dụng, mở lại, khôi phục vẫn đúng. Theo [mốc khôi phục trước mọi thay đổi](./ke-hoach-trien-khai.md#mốc-khôi-phục-trước-mọi-thay-đổi) và ca RV-06, RV-15.
5. Đổi cùng cài đặt từ Windows sau khi ứng dụng đã ghi, ứng dụng báo xung đột trước khi ghi đè.
6. Không hồi quy tài nguyên: PF-01 và PF-02 giữ trong mốc 15 MiB RAM riêng cư trú và 25 MiB đã cam kết khi ở khay.
7. Giao diện của chức năng qua UI-08 ở DPI 100%, 150%, 200% và UI-09 ở chế độ tương phản cao. Khi mục không khả dụng, giao diện nêu rõ lý do.
8. Bằng chứng trước và sau được ghi vào [bộ ca QA và BA](./kiem-thu-qa-ba.md) kèm số bản dựng Windows, theo mẫu dưới.

### Mẫu ghi bằng chứng

```
### <Tên chức năng> ngày <dd/mm/yyyy>

Bản dựng: Windows 11 <phiên bản> x64 <số bản dựng>
Commit: <sha>
Cấu hình: <số màn hình, DPI, phần cứng liên quan>

| Ca | Kết quả | Ghi chú |
|---|---|---|
| XX-01 | Đạt | |
| XX-02 | Không đạt | <lý do, và việc đã làm> |

Trạng thái sau khi khôi phục: <đã về đúng ban đầu, hay còn mục nào chưa>
```

## Giai đoạn 0 — Dựng lại môi trường

Không phải chức năng, nhưng chặn toàn bộ hàng đợi. Máy làm việc hiện không có `cargo` lẫn `rustc`. Từ commit `a8aa713`, bản build còn cần `rc.exe` của Windows SDK.

- [ ] Cài Rust toolchain x64 MSVC, đưa vào PATH
- [ ] Mở Developer PowerShell của Windows SDK, hoặc đặt biến `RC`, để `crates/app/build.rs` gọi được `rc.exe`
- [ ] Ba kiểm tra xanh trên commit hiện tại
- [ ] Build `--release`, mở ứng dụng, đi qua mọi trang một lượt và ghi lại danh sách lỗi giao diện thấy được

**Cổng.** Ba kiểm tra xanh và có bản Release chạy được. Chưa đạt thì không bắt đầu chức năng nào.

## Hàng đợi

| # | Chức năng | Tại sao ở vị trí này | Ca QA | Nhánh gợi ý |
|---|---|---|---|---|
| 1 | Cửa sổ Cài đặt và chạy nền ở khay | Không ghi gì vào Windows. Chỉ LocalAppData và vòng đời cửa sổ | UI-01 đến UI-13 | `qa/cua-so-va-khay` |
| 2 | Lối mở Start và Trung tâm thông báo | Chỉ mở URI của Windows Settings. Không có trạng thái để khôi phục | SN-01 đến SN-04 | `qa/start-thong-bao` |
| 3 | Widget desktop, đồng hồ cố định | Cửa sổ riêng của ứng dụng, không chạm cài đặt hệ thống | WD-01 đến WD-06 | `qa/widget-dong-ho` |
| 4 | Chủ đề Windows | Chức năng ghi hệ thống đầu tiên. Ít khóa, khôi phục rõ ràng | TH-01 đến TH-09 | `qa/chu-de-windows` |
| 5 | Hình nền tĩnh | Một thao tác COM, có đường dự phòng SPI | WP phần tĩnh | `qa/hinh-nen-tinh` |
| 6 | Biểu tượng ứng dụng và thư mục | Nhiều mục, có ranh giới quyền và vị trí hệ thống bị khóa | IC-01 đến IC-13 | `qa/bieu-tuong` |
| 7 | Taskbar, năm tùy chọn và khôi phục | Giao dịch nhiều khóa Registry, định dạng mốc `CWT2` | TS-01 đến TS-10, RV-01 đến RV-16 | `qa/taskbar-nam-tuy-chon` |
| 8 | Hai preset Gọn và Làm việc | Dựng trên chức năng 7. Nhiều mục trong một giao dịch có khóa | PS-01 đến PS-12 | `qa/taskbar-presets` |
| 9 | Hiện nhanh và Hiện Taskbar sau Alt+Tab | Phụ thuộc thời gian thực, cần đo và đối chứng, Raw Input và WinEvent | TB-13 đến TB-25 | `qa/hien-nhanh` |
| 10 | Hình nền động | Tiến trình kết xuất riêng gắn `WorkerW`, Media Foundation | WP phần động | `qa/hinh-nen-dong` |
| 11 | Chế độ Desktop | Nhiều hệ thống con cùng lúc: AppBar, Core Audio, WinRT media, GDI+ | DT-01 đến DT-10 | `qa/che-do-desktop` |
| 12 | Taskbar nâng cao, hiệu ứng nền | Can thiệp bề mặt XAML của Taskbar, phụ thuộc bản dựng | TA-01 đến TA-08 | `qa/taskbar-nang-cao` |
| 13 | Preset File Explorer | Mod phụ thuộc bản dựng, rủi ro cao nhất, cần máy ảo có snapshot | EX-01 đến EX-16 | `qa/preset-explorer` |

Ranh giới quan trọng: **chức năng 1 đến 3 không ghi gì vào Windows**, nên mục 3 đến 5 của cổng chung là Không áp dụng. Từ chức năng 4 trở đi, cổng áp dụng đủ tám mục. Chức năng 12 và 13 còn phải chạy trên máy ảo có snapshot theo [prompt kiểm thử trên máy ảo](./prompt-kiem-thu-may-ao.md).

## Prompt cho từng chức năng

Mỗi khối dưới đây dán được ngay vào một phiên làm việc mới, không cần ngữ cảnh trước. Mỗi chức năng một nhánh theo tên ở bảng hàng đợi. **Cổng riêng** chỉ ghi điều kiện ngoài [cổng chung](#cổng-nghiệm-thu-dùng-chung), không nhắc lại tám mục đó.

Câu kết của mọi prompt giữ nguyên chữ, vì [quy tắc dự án](../../AGENTS.md) yêu cầu cập nhật kế hoạch và bộ ca khi hành vi đổi.

### 1. Cửa sổ Cài đặt và chạy nền ở khay

Lượt đối chiếu đầu tiên sau khi commit `a8aa713` thêm manifest. Chưa ghi gì vào Windows, nên mục 3 đến 5 của cổng chung là Không áp dụng.

```
Trong kho CustomizeWindows, chạy bộ ca UI-01 đến UI-13 cho cửa sổ Cài đặt và chế độ chạy nền ở khay, rồi sửa những lỗi tìm được.

Bối cảnh: commit a8aa713 vừa thêm crates/app/resources/app.manifest khai báo Common Controls v6 và Per-Monitor V2. Đây là lượt đối chiếu đầu tiên sau khi có manifest. Build cần rc.exe, chạy trong Developer PowerShell của Windows SDK hoặc đặt biến RC.

Yêu cầu:
- Build --release, chạy lần lượt UI-01 đến UI-13 theo mô tả trong docs/plans/kiem-thu-qa-ba.md mục "Giao diện native và chạy nền".
- Đối chiếu 7 control Win32 gốc (4 BUTTON, 1 EDIT, 2 STATIC) xem đã ăn theo theme sau khi có manifest hay chưa. Control nào còn vẽ kiểu cũ thì ghi lại, chưa sửa trong lượt này.
- Đối chiếu thanh bên với component Figma ở 224 DIP khi mở và 64 DIP khi thu gọn. Ở chế độ thu gọn, chỉ nút mở rộng còn hiện và mục điều hướng bị bỏ qua khi Tab.
- Kiểm tra mutex một phiên theo UI-05, đăng ký lại biểu tượng khay sau khi Explorer khởi động lại theo UI-04, và khóa rồi mở khóa máy theo UI-12.
- Lỗi nào sửa được trong phạm vi cửa sổ và vòng đời khay thì sửa trong cùng nhánh. Lỗi thuộc chức năng khác thì ghi lại, không sửa.
- Không thêm crate. Không thêm tài nguyên hình ảnh. Không đổi hành vi của trang Taskbar, Hình nền, Biểu tượng hay Chủ đề trong lượt này.
- Ghi bằng chứng vào docs/plans/kiem-thu-qa-ba.md mục "Giao diện native và chạy nền", theo mẫu ở docs/plans/ke-hoach-chay-tung-chuc-nang.md, kèm số bản dựng Windows và sha commit.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Cổng riêng.** Có danh sách control Win32 gốc còn lệch sau manifest, dùng làm đầu vào cho việc sửa vỏ giao diện sau này.

### 2. Lối mở Start và Trung tâm thông báo

Chức năng đơn giản nhất trong hàng đợi. Chỉ mở URI, không có trạng thái để khôi phục.

```
Trong kho CustomizeWindows, chạy bộ ca SN-01 đến SN-04 cho các lối mở Start và Trung tâm thông báo, rồi sửa những lỗi tìm được.

Yêu cầu:
- Chạy SN-01 đến SN-04 theo mô tả trong docs/plans/kiem-thu-qa-ba.md mục "Start và Trung tâm thông báo".
- Kiểm tra từng URI ms-settings mở đúng trang trên 26H2 và 25H2.
- Thử trường hợp URI không mở được, ví dụ chính sách chặn hoặc bản dựng không có trang đó. Giao diện phải nêu lý do, không được im lặng hay báo thành công.
- Xác nhận ứng dụng không ghi bất kỳ giá trị Registry nào trong chức năng này. Nếu có, đó là lỗi, báo lại trước khi sửa.
- Không thêm crate. Không thêm URI nào ngoài danh sách đã có trong mã nguồn.
- Ghi bằng chứng vào docs/plans/kiem-thu-qa-ba.md mục "Start và Trung tâm thông báo", theo mẫu ở docs/plans/ke-hoach-chay-tung-chuc-nang.md, kèm số bản dựng Windows và sha commit.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Cổng riêng.** Xác nhận bằng công cụ theo dõi Registry rằng chức năng không ghi gì.

### 3. Widget desktop, đồng hồ cố định

Cửa sổ riêng của ứng dụng, không chạm cài đặt hệ thống.

```
Trong kho CustomizeWindows, chạy bộ ca WD-01 đến WD-06 cho widget desktop và đồng hồ cố định, rồi sửa những lỗi tìm được.

Yêu cầu:
- Chạy WD-01 đến WD-06 theo mô tả trong docs/plans/kiem-thu-qa-ba.md mục "Widget desktop".
- Đồng hồ phải theo định dạng ngày giờ của Windows. Đổi vùng và đổi định dạng trong Windows lúc ứng dụng đang chạy, đồng hồ phải cập nhật theo.
- Kiểm tra cửa sổ widget không chiếm tiêu điểm của cửa sổ khác và không chặn thao tác chuột lên desktop ở vùng nó không vẽ.
- Đo CPU khi widget hiển thị và khi ẩn. Đồng hồ không được dùng vòng lặp thăm dò ngắn hơn một giây.
- Xác nhận widget tắt hẳn khi người dùng tắt, không để lại cửa sổ hay luồng nào.
- Không thêm crate. Không thêm skin hay script, phần đó còn ở phạm vi nghiên cứu.
- Ghi bằng chứng vào docs/plans/kiem-thu-qa-ba.md mục "Widget desktop", theo mẫu ở docs/plans/ke-hoach-chay-tung-chuc-nang.md, kèm số bản dựng Windows và sha commit.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Cổng riêng.** Có số CPU ở hai trạng thái hiển thị và ẩn.

### 4. Chủ đề Windows

Chức năng ghi vào Windows đầu tiên. Từ đây cổng chung áp dụng đủ tám mục.

```
Trong kho CustomizeWindows, chạy bộ ca TH-01 đến TH-09 cho trang Chủ đề Windows, rồi sửa những lỗi tìm được.

Yêu cầu:
- Chạy TH-01 đến TH-09 theo mô tả trong docs/plans/kiem-thu-qa-ba.md mục "Chủ đề Windows".
- Với từng mục: áp dụng, đọc lại giá trị thực tế, đối chiếu với Windows Settings và với giao diện Windows, rồi khôi phục.
- Khôi phục phải trả về cả trạng thái khóa chưa tồn tại, không chỉ giá trị cũ. Kiểm tra bằng cách xóa khóa trước khi áp dụng lần đầu.
- Chạy ca chính sách khóa tùy chỉnh màu và chủ đề. Giao diện phải nêu rõ mục bị khóa và lý do, không được thử ghi rồi báo lỗi chung.
- Đóng ứng dụng giữa lúc đang áp dụng, mở lại, khôi phục vẫn phải đúng. Theo RV-06 và RV-15.
- Đổi chủ đề từ Windows sau khi ứng dụng đã ghi, rồi áp dụng lại. Ứng dụng phải báo xung đột trước khi ghi đè.
- Không thêm crate. Không mở rộng sang gói chủ đề, con trỏ hay âm thanh, các phần đó ngoài phạm vi bản đầu.
- Ghi bằng chứng vào docs/plans/kiem-thu-qa-ba.md mục "Chủ đề Windows", theo mẫu ở docs/plans/ke-hoach-chay-tung-chuc-nang.md, kèm số bản dựng Windows và sha commit.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Cổng riêng.** Có bằng chứng khôi phục về trạng thái khóa chưa tồn tại, và bằng chứng ca chính sách khóa.

### 5. Hình nền tĩnh

Ba đường thực thi, cả ba phải có bằng chứng.

```
Trong kho CustomizeWindows, chạy các ca hình nền tĩnh trong bộ ca WP, rồi sửa những lỗi tìm được.

Yêu cầu:
- Chạy các ca phần tĩnh theo mô tả trong docs/plans/kiem-thu-qa-ba.md mục "Hình nền tĩnh và động". Các ca thuộc hình nền động ghi Không áp dụng trong lượt này, sẽ chạy ở chức năng 10.
- Kiểm tra cả ba đường: COM IDesktopWallpaper ở điều kiện bình thường; dự phòng SPI_SETDESKWALLPAPER khi COM không khả dụng; và trường hợp nhiều màn hình mà SPI chỉ dùng được với đúng một màn hình.
- Mỗi đường phải có bằng chứng riêng. Nếu không dựng được điều kiện COM không khả dụng trên máy thật, dùng mô phỏng và ghi rõ là mô phỏng.
- Thử ảnh không đọc được, đường dẫn dài, và ảnh trên ổ mạng. Giao diện nêu lý do khi không áp dụng được.
- Khôi phục trả lại đúng hình nền và kiểu hiển thị trước đó, trên từng màn hình.
- Không thêm crate. Không mở rộng sang trình chiếu hay hình nền động.
- Ghi bằng chứng vào docs/plans/kiem-thu-qa-ba.md mục "Hình nền tĩnh và động", theo mẫu ở docs/plans/ke-hoach-chay-tung-chuc-nang.md, kèm số bản dựng Windows và sha commit.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Cổng riêng.** Ba đường thực thi đều có bằng chứng, ghi rõ đường nào là mô phỏng.

### 6. Biểu tượng ứng dụng và thư mục

Nhiều mục, có ranh giới quyền. Trọng tâm là từ chối đúng chỗ, không thất bại giữa đường.

```
Trong kho CustomizeWindows, chạy bộ ca IC-01 đến IC-13 cho trang Biểu tượng, rồi sửa những lỗi tìm được.

Yêu cầu:
- Chạy IC-01 đến IC-13 theo mô tả trong docs/plans/kiem-thu-qa-ba.md mục "Biểu tượng ứng dụng và thư mục".
- Kiểm tra ứng dụng từ chối ngay các vị trí hệ thống và mục dùng chung cần quyền quản trị, kèm câu nêu lý do. Phải từ chối trước khi ghi, không được ghi một phần rồi lỗi.
- Với shortcut dùng IShellLink và thư mục dùng desktop.ini: áp dụng, đọc lại, khôi phục. Khôi phục không được để lại desktop.ini rác hay thuộc tính ẩn còn sót.
- Thử ICO nhiều kích thước, ICO hỏng, và ICO trên đường dẫn dài.
- Chọn nhiều mục rồi khôi phục một phần. Mục nào khôi phục thất bại phải hiện riêng và cho thử lại.
- Đóng ứng dụng giữa lúc đang áp dụng cho nhiều mục, mở lại, khôi phục vẫn đúng.
- Không thêm crate. Không mở rộng sang biểu tượng của ứng dụng đóng gói hay Start.
- Ghi bằng chứng vào docs/plans/kiem-thu-qa-ba.md mục "Biểu tượng ứng dụng và thư mục", theo mẫu ở docs/plans/ke-hoach-chay-tung-chuc-nang.md, kèm số bản dựng Windows và sha commit.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Cổng riêng.** Sau khi khôi phục, không còn desktop.ini nào do ứng dụng tạo, kiểm bằng cách so sánh thư mục trước và sau.

### 7. Taskbar, năm tùy chọn và khôi phục

Chức năng nặng nhất về khôi phục. Ba ca TS-01, TS-02 và TS-07 là điều kiện mở khóa cho chức năng 8.

```
Trong kho CustomizeWindows, chạy bộ ca TS-01 đến TS-10 và bộ ca RV-01 đến RV-16 cho năm tùy chọn Taskbar, rồi sửa những lỗi tìm được.

Bối cảnh: năm tùy chọn gồm căn nút TaskbarAl, gộp nút TaskbarGlomLevel và MMTaskbarGlomLevel, kiểu hiển thị Search SearchboxTaskbarMode, hiện Widgets TaskbarDa, và hiện nút Task View ShowTaskViewButton. Mốc khôi phục dùng định dạng CWT2 và phải đọc được mốc CWT1 cũ.

Yêu cầu:
- Chạy TS-01 đến TS-10 theo mục "Năm tùy chọn Taskbar của bản đầu", và RV-01 đến RV-16 theo mục "Khôi phục và lỗi giữa chừng" trong docs/plans/kiem-thu-qa-ba.md.
- TS-01, TS-02 và TS-07 phải đạt trên một bản dựng của 25H2 và một của 26H2. Ghi rõ số bản dựng từng lượt.
- Mỗi mục: đọc, lưu mốc, ghi, đọc lại xác minh, rồi khôi phục. Mục bị khóa bởi chính sách, lỗi, hoặc thiếu bằng chứng phải báo riêng từng mục.
- Chạy TS-09 bằng cách giả lập bộ chuyển báo ghi thành công nhưng đọc lại giữ giá trị cũ, cho một mục bool và một mục nhiều giá trị. Ứng dụng phải báo mục đó chưa đạt và không đánh dấu lượt áp dụng là thành công.
- Kiểm tra đọc được mốc CWT1 cũ bằng định dạng CWT2, và khôi phục từ mốc cũ đó.
- Kiểm tra RV-06 và RV-15: ghi mốc hoặc đọc lại mốc thất bại thì không thay đổi gì, giao diện nêu lý do.
- Kiểm tra Web Experience Pack của tài khoản trước khi cho chỉnh Widgets, và chính sách Search, Widgets, Task View.
- Không thêm crate. Không nối năm mục vào hai preset trong lượt này, việc đó thuộc chức năng 8.
- Ghi bằng chứng vào docs/plans/kiem-thu-qa-ba.md mục "Năm tùy chọn Taskbar của bản đầu", theo mẫu ở docs/plans/ke-hoach-chay-tung-chuc-nang.md, kèm số bản dựng Windows và sha commit.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Cổng riêng.** Có kết luận đạt hoặc không đạt cho từng mục trên **cả hai** phiên bản, vì đó là đầu vào quyết định nội dung hai preset ở chức năng 8.

### 8. Hai preset Gọn và Làm việc

Chỉ bắt đầu khi chức năng 7 đã đạt cổng. Nội dung preset phụ thuộc kết quả của chức năng 7.

```
Trong kho CustomizeWindows, nối các mục Taskbar đã đạt vào hai preset Gọn và Làm việc, rồi chạy bộ ca PS-01 đến PS-12.

Bối cảnh: danh sách mục được phép chạy trong hai preset hiện để trống, vì TS-01, TS-02 và TS-07 chưa đạt trên cả hai phiên bản mục tiêu. Hai nút preset đang bị khóa kèm câu nêu lý do. Kết quả chức năng 7 trong docs/plans/kiem-thu-qa-ba.md quyết định mục nào được vào preset.

Yêu cầu:
- Đọc kết quả TS-01 đến TS-10 đã ghi trong docs/plans/kiem-thu-qa-ba.md. Chỉ nối vào preset những mục đã đạt trên một bản dựng của mỗi phiên bản mục tiêu.
- Mục nào không đạt thì rút khỏi preset và ghi lý do vào docs/plans/ke-hoach-trien-khai.md, thay vì giữ trong preset ở trạng thái khóa.
- Gọn chọn luôn gộp trên màn hình chính, biểu tượng Search và ẩn Widgets. Làm việc chọn gộp khi thanh đầy trên màn hình chính và hiện Task View. Chỉ gồm các mục đã đạt.
- Mở khóa hai nút preset khi có ít nhất một mục vào được. Nếu không mục nào đạt, giữ khóa và giữ câu nêu lý do.
- Mỗi lượt áp dụng preset dùng một giao dịch có khóa, chỉ một giao dịch Taskbar tại một thời điểm. Trong lúc xử lý, cửa sổ vẫn nhận thao tác điều hướng.
- Chạy PS-01 đến PS-12 theo mục "Hai preset Gọn và Làm việc" trong docs/plans/kiem-thu-qa-ba.md. Gồm áp dụng hai lần, chuyển qua lại hai preset, đóng đột ngột giữa chừng rồi khôi phục, và gỡ cài đặt khi preset đang bật.
- Dải xem trước trên trang Taskbar phải vẽ đúng giá trị sẽ có sau khi bấm Áp dụng, và nhường chỗ cho lưu ý khi hết khoảng trống.
- Không thêm crate. Không thêm tùy chọn Taskbar mới trong lượt này.
- Ghi bằng chứng vào docs/plans/kiem-thu-qa-ba.md mục "Hai preset Gọn và Làm việc", theo mẫu ở docs/plans/ke-hoach-chay-tung-chuc-nang.md, kèm số bản dựng Windows và sha commit.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Cổng riêng.** Hai nút preset không còn ở trạng thái khóa rỗng: hoặc có mục chạy được, hoặc đã rút khỏi bản đầu kèm lý do ghi trong kế hoạch.

### 9. Hiện nhanh và Hiện Taskbar sau Alt+Tab

Chức năng duy nhất cần **đo**, không chỉ cần chạy được. Hiện mới có 25 lượt trên một bản dựng 26H2 và chưa có đối chứng KDE Plasma.

```
Trong kho CustomizeWindows, đo và nghiệm thu chế độ Hiện nhanh cùng công tắc Hiện Taskbar sau Alt+Tab, theo bộ ca TB-13 đến TB-25.

Bối cảnh: prototype đã đo 25 lượt bằng chuột thật trên Windows 11 26H2 x64 bản dựng 26300.9974. Nghiệm thu cần ít nhất 30 lượt mỗi cấu hình, lấy p95, và có số đối chứng KDE Plasma 6. Chưa có số nào trên 25H2.

Yêu cầu:
- Đo ba cấu hình trên cùng phần cứng, màn hình và chuột: KDE Plasma 6 tự ẩn, Windows tự ẩn mặc định, và Windows bật Hiện nhanh. Ít nhất 30 lượt mỗi cấu hình, sau khi taskbar đã ẩn ổn định.
- Hai mốc: phản hồi đầu tiên tính từ lúc con trỏ chạm cạnh đến khung hình đầu tiên có chuyển động; sẵn sàng thao tác tính từ cùng thời điểm đến khi taskbar hiện đầy đủ và nút thử nhận được cú bấm.
- Lấy p95 cho cả hai mốc. Ghi phiên bản Plasma, chế độ tự ẩn, cài đặt hoạt ảnh và tần số màn hình.
- Đo thêm trên ít nhất một bản dựng 25H2.
- Chạy TB-13 đến TB-21: hai màn hình, DPI khác nhau, rê vào rồi rời cạnh nhanh, Snap, và ứng dụng toàn màn hình. Tìm hiện nhầm, nhấp nháy và ảnh hưởng vùng làm việc.
- Chạy TB-17 đo hồi quy RAM và CPU khi bật Hiện nhanh.
- Chạy TB-04: mô phỏng bộ chuyển báo đã nhận lệnh nhưng trạng thái đọc lại giữ nguyên. Ứng dụng phải báo thao tác chưa đạt.
- Chạy TB-22 đến TB-25 cho công tắc Hiện Taskbar sau Alt+Tab. Xác minh hủy đăng ký Raw Input và WinEvent sau khi tắt công tắc, bấm Khôi phục, phát hiện tự ẩn đã tắt, hoặc thoát ứng dụng.
- Xác nhận phiên mới luôn bắt đầu với hai công tắc tắt.
- Không thêm crate. Không thêm vòng lặp thăm dò, chỉ dùng đăng ký theo sự kiện.
- Ghi dữ liệu thô và kết luận vào docs/benchmarks/, và bằng chứng ca vào docs/plans/kiem-thu-qa-ba.md mục "Taskbar và hiệu ứng hệ thống", theo mẫu ở docs/plans/ke-hoach-chay-tung-chuc-nang.md.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Cổng riêng.** Có p95 của cả hai mốc cho ba cấu hình, số đối chứng KDE Plasma, và ngưỡng nghiệm thu đã chốt từ dữ liệu. Thiếu một phiên bản mục tiêu thì chưa đạt điều kiện đóng gói bản đầu.

### 10. Hình nền động

Tiến trình kết xuất riêng. Trọng tâm là tắt sạch và không để lại tiến trình mồ côi.

```
Trong kho CustomizeWindows, chạy các ca hình nền động trong bộ ca WP, rồi sửa những lỗi tìm được.

Bối cảnh: ngày 08/12/2026 renderer x64 đã đọc được một MP4 qua Media Foundation, một GIF hai khung và một chuỗi BMP từ ổ cục bộ. Trên Windows 11 26H2 x64 bản dựng 26300.9974 đã xác nhận Explorer tạo WorkerW và cửa sổ renderer gắn được.

Yêu cầu:
- Chạy các ca phần động theo mô tả trong docs/plans/kiem-thu-qa-ba.md mục "Hình nền tĩnh và động".
- Kiểm tra cả ba nguồn đã thử được: MP4 qua Media Foundation, GIF nhiều khung, và chuỗi BMP.
- Lặp lại trên một bản dựng 25H2. Nếu Explorer không tạo WorkerW như mong đợi, ghi lại và để chức năng dùng hình nền tĩnh, không được treo.
- Xác nhận tiến trình kết xuất tắt hẳn khi tắt chức năng, khi thoát ứng dụng, và khi ứng dụng bị kết thúc đột ngột. Không để lại tiến trình mồ côi.
- Đo riêng phần tăng RAM và CPU của tiến trình kết xuất, và phần tăng của explorer.exe nếu có.
- Thử Explorer khởi động lại trong lúc hình nền động đang chạy. Ứng dụng phải gắn lại hoặc về hình nền tĩnh, kèm câu nêu trạng thái.
- Thử tệp hỏng, codec không có, và tệp trên ổ mạng.
- Khôi phục trả lại đúng hình nền tĩnh trước đó.
- Không thêm crate. Không thêm định dạng nguồn mới.
- Ghi bằng chứng vào docs/plans/kiem-thu-qa-ba.md mục "Hình nền tĩnh và động", theo mẫu ở docs/plans/ke-hoach-chay-tung-chuc-nang.md, kèm số bản dựng Windows và sha commit.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Cổng riêng.** Không còn tiến trình kết xuất nào sau khi tắt, kiểm bằng danh sách tiến trình ở cả ba cách kết thúc. Có số RAM và CPU riêng của tiến trình đó.

### 11. Chế độ Desktop

Nhiều hệ thống con cùng lúc. Chia thành các lượt nhỏ trong cùng một chức năng.

```
Trong kho CustomizeWindows, chạy bộ ca DT-01 đến DT-10 cho Chế độ Desktop, rồi sửa những lỗi tìm được.

Bối cảnh: Chế độ Desktop dùng Win32 AppBar, Core Audio, Windows Media Control qua WinRT, và GDI+ để lấy màu từ hình nền. Ba ô đo sáng, trạng thái pin và thời tiết đã được hoãn tới sau bản đầu.

Yêu cầu:
- Chạy DT-01 đến DT-10 theo mô tả trong docs/plans/kiem-thu-qa-ba.md mục "Chế độ Desktop". Ba ô đã hoãn ghi Không áp dụng kèm lý do.
- AppBar: xác nhận chừa dải cao 48 px ở 100% DPI, chừa vùng làm việc, hạ thứ tự khi Windows báo toàn màn hình, và đăng ký lại khi nhận TaskbarCreated. Tắt chế độ hoặc thoát phải gỡ đăng ký.
- Âm lượng: đọc đầu ra mặc định, tăng giảm theo bước 5%, tắt bật tiếng, và đọc lại giá trị sau khi người dùng chỉnh từ Windows.
- Trình phát: nút bài trước, phát tạm dừng, bài sau theo khả năng của phiên hiện tại. Xác nhận chỉ đọc phiên nhạc khi bảng mở, và chỉ gửi một lệnh tại một thời điểm.
- Màu: lấy từ ảnh nền tĩnh trên màn hình chính, kiểm tra khi Windows báo đổi hình nền và theo chu kỳ một phút. Khi ảnh không đọc được, giao diện dùng bảng tối của mockup.
- Tiêu điểm: khi mở Điều khiển nhanh, tiêu điểm bắt đầu ở ô Wi-Fi, Tab đi theo từng hàng từ trái sang phải rồi qua âm lượng và các nút trình phát khả dụng.
- Sáu ô mở Settings dùng cùng kiểu hiển thị. Đóng bảng bằng Esc hoặc chuyển tiêu điểm.
- Chạy DT-06 đo RAM, CPU, số handle và kích thước bản release. Xác nhận luồng nền lưu màu theo đường dẫn và thời điểm sửa tệp, không đọc lại mỗi khung.
- Chạy DT-09 đối chiếu biểu tượng với tài nguyên Figma, và DT-10 đối chiếu giao diện sau khi có manifest.
- Không thêm crate. Không thêm nguồn dữ liệu cho ba ô đã hoãn.
- Ghi bằng chứng vào docs/plans/kiem-thu-qa-ba.md mục "Chế độ Desktop", theo mẫu ở docs/plans/ke-hoach-chay-tung-chuc-nang.md, kèm số bản dựng Windows và sha commit.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Cổng riêng.** Có số DT-06 cho RAM, CPU, handle và kích thước release. Explorer vẫn chạy làm shell mặc định sau mọi lượt thử.

### 12. Taskbar nâng cao, hiệu ứng nền

Mod phụ thuộc bản dựng. Từ đây phải chạy trên máy ảo có snapshot trước.

```
Trong kho CustomizeWindows, chạy bộ ca TA-01 đến TA-08 cho hiệu ứng nền Taskbar nâng cao, rồi sửa những lỗi tìm được.

Bối cảnh: đây là mod phụ thuộc bản dựng, chỉ được bật trên bản dựng đã có bằng chứng áp dụng, tắt và khôi phục. Chạy trên máy ảo Windows 11 x64 có snapshot trước khi chạy trên máy thật, theo docs/plans/prompt-kiem-thu-may-ao.md.

Yêu cầu:
- Chạy TA-01 đến TA-08 theo mô tả trong docs/plans/kiem-thu-qa-ba.md mục "Hiệu ứng nền Taskbar nâng cao".
- Trước lần can thiệp đầu tiên, mốc phải ghi bản dựng Windows, phiên bản mod, danh sách thay đổi và đường tắt. Xác minh đọc lại được mốc trước khi thay đổi gì.
- Mod không được tự nạp lại ở lần mở sau nếu mốc cho thấy lần trước chưa tắt sạch. Kiểm tra bằng cách kết thúc ứng dụng đột ngột khi mod đang bật.
- Luôn có đường tắt mod không cần cửa sổ chính, qua khay hệ thống. Khởi động lại Explorer phải đưa về giao diện Windows.
- Chỉ đánh dấu bản dựng đủ điều kiện sau khi kiểm thử khôi phục thành công. Ghi số bản dựng và bản cập nhật tích lũy.
- Trên bản dựng chưa xác nhận, tùy chọn phải tắt kèm lý do, và phần Taskbar cơ bản vẫn dùng được.
- Đo phần tăng RAM và CPU của explorer.exe khi mod bật.
- Không thêm crate. Giữ phần phụ thuộc bản dựng trong mô-đun riêng để có thể vô hiệu hóa độc lập.
- Ghi bằng chứng vào docs/plans/kiem-thu-qa-ba.md mục "Hiệu ứng nền Taskbar nâng cao", theo mẫu ở docs/plans/ke-hoach-chay-tung-chuc-nang.md, kèm số bản dựng Windows và sha commit.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Cổng riêng.** Có danh sách bản dựng bật được, và bằng chứng mod không tự nạp lại sau khi tắt không sạch.

### 13. Preset File Explorer

Rủi ro cao nhất. Để cuối vì nếu nó phá Explorer thì mọi chức năng trước đã có bằng chứng sạch.

```
Trong kho CustomizeWindows, chạy bộ ca EX-01 đến EX-16 cho preset File Explorer, rồi sửa những lỗi tìm được.

Bối cảnh: mô-đun này đang ở trạng thái chờ xác nhận bản dựng, chưa có bản dựng nào được đánh dấu đủ điều kiện. Chạy trên máy ảo Windows 11 x64 có snapshot trước khi chạy trên máy thật, theo docs/plans/prompt-kiem-thu-may-ao.md. Khôi phục snapshot giữa các lượt thử.

Yêu cầu:
- Chạy EX-01 đến EX-16 theo mô tả trong docs/plans/kiem-thu-qa-ba.md mục "Preset File Explorer". Ghi số bản dựng và bản cập nhật tích lũy từng lượt.
- Thử đổi màu nền và đường phân cách của dải tab, thanh địa chỉ và thanh lệnh. Cột điều hướng và danh sách tệp giữ giao diện Windows.
- Ưu tiên phần làm được qua API cửa sổ công khai, ví dụ thuộc tính cửa sổ DWM. Nếu phải tích hợp với WinUI của Explorer, giữ phần phụ thuộc bản dựng trong mô-đun riêng để có thể vô hiệu hóa độc lập.
- Xác nhận preset hiển thị trên cửa sổ đang mở và cửa sổ mới. Bật, tắt, rồi bật lại.
- Ctrl+L, điều hướng bằng bàn phím, dải tab và các nút lệnh vẫn hoạt động.
- Sau khi Explorer khởi động lại, người dùng vẫn mở được ứng dụng và tắt được preset. Khởi động lại Explorer phải đưa về giao diện Windows.
- Mốc ghi bản dựng, phiên bản mod, danh sách thay đổi và đường tắt trước lần can thiệp đầu tiên. Luôn có đường tắt qua khay, không cần cửa sổ chính.
- Chỉ đánh dấu bản dựng đủ điều kiện sau khi kiểm thử khôi phục. Trên bản dựng chưa xác nhận hoặc khi gặp xung đột đã biết, Explorer dùng giao diện Windows.
- Đo phần tăng RAM riêng của explorer.exe khi preset bật, mốc tham chiếu là tối đa 15 MiB.
- Thử gỡ cài đặt ứng dụng khi preset đang bật.
- Không thêm crate.
- Ghi bằng chứng vào docs/plans/kiem-thu-qa-ba.md mục "Preset File Explorer", theo mẫu ở docs/plans/ke-hoach-chay-tung-chuc-nang.md, kèm số bản dựng Windows và sha commit.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Cổng riêng.** Ít nhất một bản dựng mục tiêu áp dụng và khôi phục được, đây là điều kiện ra mắt của bản đầu. Nếu không bản dựng nào đạt, rút preset Explorer khỏi bản đầu và ghi lý do vào kế hoạch triển khai.

## Sau khi hết hàng đợi

Khi cả 13 chức năng đạt cổng, phần còn lại của [TODO](../../TODO.md) là đo lại tài nguyên trên bản ứng viên, nghiệm thu BA theo BA-01 đến BA-16, rồi ký số, đóng gói và kiểm thử Smart App Control.

Chức năng nào bị rút khỏi bản đầu thì ghi vào [kế hoạch triển khai](./ke-hoach-trien-khai.md) kèm lý do và bản dựng đã thử, để phần công bố nói đúng những gì bật được.
