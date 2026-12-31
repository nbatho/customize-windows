# Bộ kiểm thử QA và BA trước đóng gói

[Kế hoạch triển khai](./ke-hoach-trien-khai.md)

Bộ kiểm thử này dùng để nghiệm thu bản build Rust và Win32 trước khi tạo bộ cài. Các kết quả đã xác nhận được ghi trong từng nhóm.

Ưu tiên Taskbar và khôi phục. Các ca hình nền, biểu tượng shortcut và thư mục, chủ đề, Start, widget, Desktop và trang File Explorer cũ chỉ giữ để tra cứu lịch sử. Ghi **Không áp dụng** cho tính năng đã gỡ. Giữ FE-01, FE-02 cho mốc cũ. Phân biệt logo trong kho ứng dụng (AD-11) với chức năng đổi biểu tượng đã gỡ. [Lộ trình theo mô-đun](./ke-hoach-trien-khai.md#lộ-trình-theo-mô-đun)

## Chọn phiên bản Windows

**Windows 11 26H2 x64 là môi trường nghiệm thu chính.** Quy tắc này áp dụng cho các vòng QA mới, kể cả khi một kịch bản cũ yêu cầu chạy đủ hai phiên bản. Giữ nguyên kết quả lịch sử.

- Nếu thay đổi chỉ liên quan bố cục, nội dung, xử lý chung hoặc sửa lỗi không phụ thuộc phiên bản, bỏ qua lượt chạy lặp trên 25H2. Ghi **Không áp dụng** cho lượt bổ sung kèm lý do. Không ghi **Đạt** cho phiên bản chưa thử.
- Chạy thêm trên 25H2 khi có khác biệt đáng kể về API, giá trị Registry, AppBar, Explorer, chính sách, quyền cài đặt, khả năng khôi phục hoặc lỗi chỉ tái hiện trên phiên bản đó. Chỉ chạy các ca liên quan. Ví dụ, nếu Search thay đổi miền giá trị trên 25H2, chạy lại TS-01, TS-02, TS-04, TS-07 và TS-10 cho Search.
- Hiện nhanh, Alt+Tab và nền Taskbar cần bằng chứng bật, tắt và khôi phục trên đúng bản dựng trước khi mở hỗ trợ. Khi không mở hỗ trợ trên 25H2, dùng một bản dựng 26H2 chưa được xác nhận để kiểm tra trạng thái khóa và đường dự phòng.

**Áp dụng hiện tại.** Giao diện và cấu hình Taskbar cơ bản dùng chung đường xử lý cho họ 26200 và 26300. Bỏ qua lượt lặp 25H2 cho giai đoạn 1 và 2. Chưa mở hỗ trợ tín hiệu Explorer trên 25H2 ở giai đoạn 3. Các ca còn thiếu trên 26H2 vẫn giữ nguyên trạng thái.

## Cách dùng bộ kiểm thử

- **BA** xác nhận luồng người dùng, trạng thái không tương thích và cách ứng dụng giải thích lỗi. **QA** chạy ma trận, xác nhận kết quả Windows thực tế, thu bằng chứng, ghi lỗi và kiểm thử lại sau khi sửa.

- Trước vòng QA, ghi mã bản build ứng viên và các giả định về phạm vi. Với mỗi lượt chạy, ghi mã ca, bản build ứng dụng, phiên bản và bản dựng Windows, KB, cấu hình màn hình hoặc chủ đề có liên quan, kết quả thực tế, ảnh hoặc log, và mã lỗi.

- Trạng thái dùng khi chạy gồm **Chưa chạy**, **Đạt**, **Không đạt**, **Bị chặn** và **Không áp dụng**. Ghi lý do với hai trạng thái cuối. Xác nhận lý do cho mỗi ca không áp dụng theo ma trận bên dưới.

- Dùng ảnh chụp trước và sau cho thay đổi giao diện. Với cài đặt Taskbar, đọc lại trạng thái và đối chiếu Settings hoặc hành vi thực tế. Cất bằng chứng theo mã ca để BA có thể rà lại.

## Ma trận chạy trước đóng gói

| Môi trường | Ca cần chạy |
|---|---|
| Windows 11 26H2 x64, tài khoản thường | Kiểm tra nhanh khi có bản build mới. Chạy toàn bộ ca Taskbar và khôi phục có liên quan trước khi đóng gói. |
| Windows 11 25H2 x64, có điều kiện | Chỉ chạy ca bị ảnh hưởng theo quy tắc chọn phiên bản ở trên. |
| Windows 11 26H2 x64 với hồ sơ thử đã có mốc Explorer cũ | Chạy FE-01, FE-02 và PR-01. Kiểm tra hồ sơ sạch theo BA-04. |
| Một bản dựng x64 chưa được kiểm chứng preset, trong phạm vi hệ điều hành mục tiêu | Chạy ca mod không khả dụng, cấu hình cũ sau cập nhật và hồi quy Taskbar. Nếu cả hai bản dựng hiện dùng đều được xác nhận, dùng một KB hoặc bản dựng chưa có trong danh sách. |
| Hai màn hình, ít nhất hai mức DPI và các chế độ sáng, tối, tương phản cao | Chạy các ca có liên quan đến màn hình, giao diện, khả năng đọc và hành vi taskbar. |
| Phần cứng dùng để so sánh KDE Plasma và Windows | Giữ chuột, màn hình, DPI hoặc tỷ lệ hiển thị tương đương và tần số làm tươi. Đo chế độ Hiện nhanh trên từng bản dựng công bố hỗ trợ. Có ca bản dựng chưa xác nhận để kiểm tra tự ẩn mặc định. |
| Máy ảo có snapshot và bản build kiểm thử có thể giả lập lỗi | Thử trạng thái thiếu, lỗi quyền truy cập, tắt ứng dụng giữa chừng và lỗi áp dụng hoặc khôi phục. Quay lại snapshot giữa các kịch bản gây gián đoạn. Cách dựng máy ảo và prompt cho từng nhóm ca ghi ở [prompt kiểm thử trên máy ảo](./prompt-kiem-thu-may-ao.md). |
| Explorer thật trên bản dựng thử nghiệm XAML và một bản dựng chưa xác nhận | Chạy TA-01 đến TA-04, TA-10 đến TA-13 và RV-15, RV-16. Ghi bản dựng, KB, DPI, trạng thái trong suốt, khả năng thao tác và ảnh trước/sau. |
| Hai máy thử có WinGet, máy dùng để cài có snapshot và nhiều ổ | Chạy AD-01 đến AD-11. Đối chiếu CW1 giữa hai máy. Kiểm tra UAC, vị trí cài, nhật ký và gỡ đúng gói. |
| Windows 11 26H2 x64 dành cho đo tài nguyên | Chạy cùng bản release, DPI, số cửa sổ Explorer và thư mục mẫu. Đo Explorer khi bật preset trên bản dựng đã kiểm chứng. |

## Ca kiểm thử theo yêu cầu

| Yêu cầu | Ca nghiệm thu và kiểm thử liên quan |
|---|---|
| Tự ẩn, hiện nhanh, Alt+Tab và hiệu ứng Windows | BA-02 đến BA-03, TB-01 đến TB-25 |
| Năm tùy chọn Taskbar của bản đầu | BA-04 đến BA-06, TS-01 đến TS-10, RV-02, RV-05 |
| Khôi phục Explorer cũ và đọc hồ sơ cũ | FE-01, FE-02, PR-01 |
| Kho bộ cài, danh sách ứng dụng, mã sao lưu, tải và chọn vị trí cài | AD-01 đến AD-11, UI-06, UI-08 |
| Giao diện Explorer theo bản dựng | Không áp dụng (đã rút trang mockup File Explorer khỏi thanh bên vì WinUI trong `explorer.exe` cần inject DLL; giữ bộ ca BA-08 đến BA-09, EX-01 đến EX-16 để tham chiếu nếu sau này mở lại) |
| Khôi phục và thông báo lỗi | BA-06 đến BA-07, BA-11, RV-01 đến RV-17 |
| Giao diện native, chạy nền và khả năng tiếp cận | BA-10, BA-12, UI-01 đến UI-13 |
| RAM, CPU khi chạy nền và dung lượng tệp | PF-01 đến PF-06 và bước đo bộ cài sau khi ký |
| Hiệu ứng nền và bố cục Taskbar theo bản dựng | TA-01 đến TA-04, TA-10 đến TA-13, UI-08 |
| Hành vi tự ẩn Taskbar nâng cao | TA-05 đến TA-09 |
| Windows mục tiêu và tài khoản người dùng | SM-01 đến SM-06, ma trận môi trường |
| Bộ cài tải trực tiếp và Smart App Control | Kiểm tra sau khi có bộ cài đã ký |

## Chiến lược tự động hóa

Chạy unit test Rust cho điều kiện bật theo bản dựng, lưu baseline và phát hiện xung đột. Dùng bộ điều hợp giả lập cho các ca lỗi, thứ tự nút bấm, cập nhật một phần và thử lại. Trên máy Windows tương tác, dùng tự động hóa giao diện khi điều khiển có thể được định danh ổn định. Kiểm tra trực tiếp các kết quả thị giác, thao tác trên khay, DPI, bàn phím và các cửa sổ Explorer thật.

## Nghiệm thu BA

| Mã | Thao tác | Kết quả mong đợi |
|---|---|---|
| BA-01 | Mở lần đầu trên máy đã có cấu hình Taskbar riêng. | Ứng dụng hiển thị trạng thái hiện tại. Chỉ mở ứng dụng chưa làm thay đổi Windows. |
| BA-02 | Bật **Tự ẩn** và **Hiện nhanh** trên bản dựng tương thích rồi rê chuột vào cạnh. Tắt Hiện nhanh và thử lại. | Chế độ Hiện nhanh phản hồi theo tiêu chí đo. Khi tắt, taskbar dùng tự ẩn của Windows. Giao diện cho thấy chế độ đang hoạt động. |
| BA-03 | Bật rồi tắt **Hiệu ứng trong suốt của Windows**. | Nhãn và mô tả nói rõ hiệu ứng có thể áp dụng cho các bề mặt Windows khác. Trạng thái ứng dụng khớp với Settings. |
| BA-04 | Ở tỷ lệ 100% và 150%, kiểm tra thanh bên khi mở và thu gọn, Trang chủ, menu khay và bộ lọc Khôi phục. Dùng **Ctrl+K** tìm các mục đã gỡ, gồm File Explorer, rồi mở các trang đang hỗ trợ. | Thanh bên có sáu mục trong hai nhóm. Trên hồ sơ sạch, File Explorer vắng mặt ở thanh bên, Trang chủ, Ctrl+K và trang Khôi phục. Trang chủ, Ctrl+K, menu khay và bộ lọc Khôi phục chỉ hiển thị các mục đang hỗ trợ. Khi đổi trang, vùng nội dung chỉ hiện điều khiển của trang đang chọn. |
| BA-05 | Chọn chế độ gộp nút khi thanh đầy rồi bấm Áp dụng. Mở ít cửa sổ rồi mở đủ để chật thanh. | Khi còn chỗ, nút có nhãn. Khi đầy, Windows gộp nút theo ứng dụng. |
| BA-06 | Ghi cấu hình ban đầu. Đổi gộp nút và Search, bấm Áp dụng rồi đổi một mục lần nữa. Bấm Khôi phục. | Taskbar trở về cấu hình trước lần áp dụng đầu tiên. Người dùng thấy kết quả khôi phục. |
| BA-07 | Đổi một cài đặt trong Windows sau khi áp dụng từ ứng dụng rồi bấm Khôi phục. | Ứng dụng báo rõ cài đặt bị thay đổi bên ngoài trước khi ghi đè. Các mục khác vẫn có thể khôi phục. |
| BA-08 | Bật preset Explorer trên bản đã kiểm chứng. Dùng tab, thanh địa chỉ và nút lệnh. | Ba vùng phía trên đổi diện mạo. Người dùng vẫn mở, điều hướng và thao tác tệp bình thường. |
| BA-09 | Mở mục Explorer trên bản Windows chưa kiểm chứng. | Ứng dụng giải thích vì sao preset chưa bật được. Các điều khiển Taskbar vẫn dùng được. |
| BA-10 | Đóng cửa sổ ra khay, mở lại từ khay rồi dùng lệnh Thoát. | Người dùng phân biệt được đóng cửa sổ và thoát ứng dụng. Mở lại từ khay giữ đúng trạng thái. |
| BA-11 | Tạo một lỗi có kiểm soát trong lúc áp dụng hoặc khôi phục. | Thông báo nêu mục gặp lỗi và cách thử lại. Giao diện hiển thị đúng trạng thái đã áp dụng. |
| BA-12 | Hoàn thành các luồng trên bằng tài khoản thường và bàn phím. | Có thể tìm, dùng và khôi phục các tùy chọn. Hộp thoại và thông báo dùng câu dễ hiểu. |
| BA-13 | Chọn ảnh cho từng màn hình trong cấu hình hai màn hình, đổi kiểu khớp ảnh rồi Khôi phục. | Mỗi màn hình nhận đúng ảnh và kiểu đã chọn. Khôi phục trả về hình nền trước đó, kể cả khi đó là trình chiếu. |
| BA-14 | Bật hình nền động bằng một video cục bộ, mở một ứng dụng toàn màn hình, rút sạc, rồi tắt hình nền động. | Hình nền động tạm dừng theo từng quy tắc và giao diện nói rõ lý do đang tạm dừng. Khi tắt, desktop trở về hình nền tĩnh trước đó. |
| BA-15 | Đổi biểu tượng của một shortcut và một thư mục, rồi Khôi phục. | Biểu tượng mới hiện sau khi làm mới. Khôi phục trả về biểu tượng gốc. Người dùng hiểu vì sao có mục không đổi được biểu tượng. |
| BA-16 | Lần lượt đổi sáng/tối và màu nhấn thủ công. Khôi phục từng mục. | Người dùng thấy thay đổi đúng mục đã chọn và hiểu kết quả khôi phục. Hình nền, con trỏ và âm thanh giữ theo cấu hình trước đó. |

BA-04 trên Windows 11 26H2 x64 **26300.10248** với bản Release và hồ sơ QA riêng: kiểm tra điều khiển Win32 đang hiển thị ở Trang chủ, thanh bên và trang Khôi phục. Sáu mục đã gỡ cùng các lối bật widget trên Trang chủ đều vắng mặt. Tìm Taskbar vẫn có kết quả và chín truy vấn liên quan đến các mục đã gỡ đều không có kết quả. Menu khay đã rà trong mã. Các mức DPI khác chờ kiểm tra trực quan.

## Kiểm tra bản build và môi trường

| Mã | Thao tác | Kết quả mong đợi |
|---|---|---|
| SM-01 | Ghi kết quả build và bộ kiểm tra Rust. Chạy build x64 với lockfile trên môi trường sạch. | Build chạy được. Định dạng, lint, unit test và integration test theo cấu hình dự án đều đạt. |
| SM-02 | Chỉ khi có khác biệt ảnh hưởng cài đặt hoặc khởi chạy, chạy bản ứng viên trên máy sạch 25H2 x64 bằng tài khoản thường. | Cửa sổ, hai nhóm cài đặt và khay mở được. Không xuất hiện yêu cầu quyền quản trị trong luồng sử dụng. |
| SM-03 | Mở ứng dụng trên máy sạch 26H2 x64 bằng tài khoản thường. | Các chức năng cơ bản mở được và trạng thái đọc được khớp Windows. |
| SM-04 | Ghi bản dựng, KB và trạng thái khả dụng của các tùy chọn mục tiêu trên mỗi máy. | Có bằng chứng để làm lại phép thử. Danh sách bản dựng hỗ trợ Explorer khớp kết quả kiểm chứng. |
| SM-05 | Thử hai tài khoản Windows có tùy chọn Taskbar khác nhau. | Mỗi tài khoản đọc và khôi phục cấu hình của chính mình. |
| SM-06 | Thử giao diện trên một máy dùng ngôn ngữ khác máy phát triển. | Chuỗi và nút hiển thị đúng. Các phép kiểm tra dựa vào trạng thái, không nhầm vì nhãn Windows đã dịch. |

### Kiểm tra bảo vệ mốc Taskbar ngày 24/12/2026

Windows 11 Pro 26H2 x64 **26300.9974**, VMware, một màn hình 96 DPI, nhánh `feat/low-risk-customizer`, nền `fff2945`. Dùng Rust 1.100.1, Windows SDK 10.0.26100.0 và rust-lld. Mỗi lượt QA đặt `LOCALAPPDATA` tạm trong tiến trình thử. Không ghi cài đặt Windows, di chuột, khởi động lại Explorer, nạp DLL vào Explorer hoặc chạy WinGet. Không mở thêm bản dựng hỗ trợ.

| Ca | Đã xác nhận | Còn lại |
|---|---|---|
| SM-01, SM-04, PF-06 | Định dạng, check, Clippy, Release và 127 test Rust đạt, gồm 81 ứng dụng, 38 core và 8 DLL. Sáu test Python đạt. Tệp EXE và DLL đều là PE x64. DLL xuất đúng `DllGetClassObject` và `DllCanUnloadNow`, không sinh thư viện nhập. | Loại 4 test tạo khóa HKCU tạm. Không chạy 6 ca chuyên biệt. Cần link.exe để kiểm tra LNK4104. |
| TA-06, TA-07, TB-24 | Duyệt 8 tổ hợp quy tắc × 8 trạng thái cửa sổ khi ổn định và ở hai bước xử lý toàn màn hình. Dùng HWND Win32 ẩn để kiểm tra vùng phủ đủ, thiếu 1 pixel, màn hình liền kề và loại trừ chính Taskbar. | Cần quan sát chuyển tiêu điểm, Snap và toàn màn hình với Taskbar thật trên hai màn hình. |
| TA-08, RV-06 đến RV-11 | Thay AppBar bằng tệp trạng thái trong thư mục thử. Tiến trình con thoát mã 42 trước hoặc sau từng bước ghi khi bật và khi trả tự ẩn. Đọc lại CWT2 trên đĩa, khôi phục hai lần và kiểm tra mốc rỗng. Thử mốc bị chặn ghi, sai mục, chuyển trạng thái vô lý, tự ẩn vốn bật, thay đổi bên ngoài và lượt chính chưa hoàn tất. Mốc chính hỏng chặn yêu cầu bật nhưng mốc tạm hợp lệ vẫn khôi phục độc lập. | Chạy lại với AppBar thật trên máy có snapshot. |
| TA-13 | Dùng bộ giả lập cho thuộc tính XAML. Thử Width thành công rồi Height lỗi trước hoặc sau ghi, giá trị hiển thị bị che, Height thay đổi trước ghi, Margin và Opacity đổi ngoài phiên. Khi khôi phục, thử lỗi đọc, lỗi ghi trả và báo thành công nhưng đọc lại sai. Chỉ giữ mục chưa xác minh để thử lại. | Chưa kiểm tra COM, giao diện và cây XAML được tạo lại trên 26300.10248, 26300.10251. |
| RV-05, TS-07 | Trong lúc xác nhận Search, thay mốc căn nút và thêm mốc Widgets. Cả hai mục bị bỏ qua. Search và Task View được khôi phục. Lượt sau dùng đúng mốc vừa đọc lại. | Cần thay đổi từ Settings thật. |
| RV-15, RV-16 | Thử cắt CWX1 ở mọi vị trí trong nội dung bắt buộc. Thời điểm tạo còn một phần chữ số, thiếu trường, sai bố cục, sai hướng dẫn khôi phục hoặc bị chặn ghi đều không cho thay tệp. Thử lại được sau khi bỏ chặn với mốc hợp lệ và tiến trình Explorer giả đã đổi. | Còn buộc đóng với DLL thật. |
| TB-13 | Mẫu tổng hợp 100 Hz kiểm tra p95 ở ngưỡng một khung hình và vượt ngưỡng 0,01 ms riêng từng chỉ số. Từ chối tệp dùng lại, mã lượt trống hoặc lặp, cột thừa và số liệu thiếu. | Chưa có dữ liệu thực tế của ba cấu hình trên cùng phần cứng. |
| AD-03, AD-04 | Dùng vòng xử lý gói của ứng dụng với hàm tải giả lập. Kiểm tra lỗi giữa hai gói thành công, thử lại đúng một ID, tiến độ 1/1, dừng sau gói đang tải và hủy trước gói đầu. | Cần thử WinGet, mạng, khay và UAC trên máy thử. |
| RV-11, RV-17 | Bản Release trên desktop Win32 biệt lập đọc 19 mốc Taskbar giả, sang trang 2. Cắt 1 byte CWT2 rồi đọc lại, nhãn còn 0, nút Chi tiết hiện, phân trang ẩn và Khôi phục bị khóa. Trả tệp hợp lệ rồi đọc lại đủ 19, phân trang trở lại. Tệp mốc tự ẩn tạm thời không đổi. | Không bấm khôi phục và không sửa mốc của tài khoản. |
| AD-01, AD-02, AD-05, AD-07 | Ba lần mở trang Tải ứng dụng của bản Release trên desktop biệt lập, dùng hai hồ sơ tạm. Thử thêm trùng ID khác hoa thường, chuyển trang, xóa, lọc tên tiếng Việt không dấu và nguồn GitHub, chọn lại và mở lại danh sách. Nhập CW1 có ID ngoài kho vào hồ sơ đã có một ID trùng. Mã bị cắt, sai phiên bản, có đối số hoặc 51 mục không đổi danh sách. Khi tệp danh sách hỏng, thêm ID không ghi đè tệp. | Hai hồ sơ cùng máy, đặt nội dung trực tiếp vào ô nhập. Còn clipboard và máy thứ hai. |
| PF-01, PF-06 | [183 mẫu biệt lập trên bản trung gian và đối chiếu ngắn với bản cuối](../benchmarks/2026-12-24-taskbar-resources.md#pf-01-khi-mở-trên-desktop-biệt-lập). | Còn đo dài trên desktop có Explorer với đúng bản cuối. |

Các lệnh kiểm tra trên toolchain cục bộ, Cargo ngoại tuyến và hồ sơ tạm riêng.

```powershell
cargo fmt --all -- --check
cargo check --workspace --locked --target x86_64-pc-windows-msvc
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings
cargo test --workspace --locked --target x86_64-pc-windows-msvc --quiet -- --skip isolated_hkcu --skip failed_journal_replacement_preserves_existing_baseline
cargo build --release --workspace --locked --target x86_64-pc-windows-msvc
python -B -m unittest discover -s tools -p "test*.py"
```

### Hồi quy Taskbar và khôi phục ngày 24/12/2026

Windows 11 Pro 26H2 x64 **26300.9974**, VMware, KB5137299 và KB5135565, một màn hình 96 DPI, WinGet 1.30.320. Nhánh `feat/low-risk-customizer`, nền `0d9959e` cùng các thay đổi chưa commit. Không lặp trên 25H2 vì chưa mở hỗ trợ mới. Chưa nghiệm thu phát hành.

| Ca | Bằng chứng | Phần còn thiếu |
|---|---|---|
| SM-01, SM-04 | Rust 1.100.1, Windows SDK 10.0.26100.0, rust-lld. Từ 98 lên 107 test mặc định đạt. Ba ca WinGet chạy riêng đều đạt. Năm test công cụ đo đạt. | Chạy lại bằng MSVC link.exe để đối chiếu LNK4104. Không chạy hai ca XAML trên bản dựng này. |
| TS-01, TS-02, TS-03, TS-04, TS-07, TS-09, TS-10 | HKCU tạm của bộ test đã đi hai chiều qua mọi lựa chọn của 18 mục Registry. Đọc CWT2, khôi phục về trạng thái thiếu giá trị và trả đúng DWORD lạ. Trên Release, chọn căn nút rồi hủy, Esc đóng danh sách gộp chính, Search và gộp phụ, lần lượt có 3, 4, 4 dòng. | Không áp dụng lên Registry Explorer của tài khoản. Chờ đối chiếu Settings và hình ảnh Taskbar, hai màn hình, phím tắt, chính sách và khởi động lại Explorer theo TS-01 đến TS-08. |
| TA-03, TA-10 đến TA-13 | Đi qua bảy nhóm Taskbar. XAML bị khóa riêng trên 26300.9974. Nút căn và gộp vẫn dùng được. | Cần 26300.10248 và 26300.10251 cho nền, viền, bố cục, quy tắc và khôi phục thật. |
| TA-09, một phần TA-08 | Chạy riêng `dodge_keeps_the_same_footprint_during_native_auto_hide` trên Explorer thật sau khi đo tài nguyên. Trước và sau, Release `--probe` đều nhận diện Taskbar, `auto_hide=false`. Chờ 600 ms khi bật, đọc được On và vùng Taskbar chính không đổi. Khôi phục xong, CWT2 tạm 308 byte với toàn bộ phần bản ghi bằng 0. | Không di chuyển chuột, không thử kéo cửa sổ, Snap, màn hình phụ hay tương tác với các cài đặt Windows khác. |
| RV-01 đến RV-04, RV-07 đến RV-10 | Tiến trình con dùng khóa HKCU biệt lập thoát mã 42 ngay trước hoặc sau khi ghi Search ở lượt áp dụng thứ hai. Tiến trình cha đọc mốc dở từ đĩa, khôi phục Search và gộp nút hai lần. Hai giá trị trở về trạng thái thiếu và không còn bản ghi. Có thêm test mô phỏng thử lại từng mục lỗi. | Chờ sự cố trong giao diện thật với snapshot. |
| RV-05, RV-11 | Hồ sơ tạm chứa mốc xung đột giả. Chọn **Không** trên hộp thoại Release giữ nguyên tệp và giá trị căn nút thật. Cắt một byte rồi kiểm tra lại mốc, nút Khôi phục bị khóa. Test xác nhận **Có** chỉ áp dụng đúng giá trị và bản ghi đã duyệt. | Chờ đổi từ Settings sau lần áp dụng thật. |
| RV-06, RV-13, RV-15, RV-16 | Đã chặn thay tệp CWT2 bằng khóa độc quyền, kiểm tra lỗi đọc lại và sai byte, lỗi trước đăng ký, khóa trùng và mốc CWX1 với PID và thời điểm tạo mô phỏng. Dùng sự kiện Win32 riêng để kiểm tra giữ tài nguyên khi thử lại, giải phóng sau xác nhận và bỏ qua thông báo bật đến muộn. | Chờ thử lỗi trên cả ba công tắc và buộc đóng khi DLL hoạt động. |
| AD-01 đến AD-03, AD-05 đến AD-10 | WinGet đối chiếu nguồn 60/60, tải 7-Zip vào thư mục tạm, kiểm tra điều kiện cài. Release nhận `CW1:CH,ZA,7Z:F6FAC8D0`, giữ tệp khi nhập mã bị cắt, lọc `trinh duyet mozilla` còn một dòng. Test thư mục con rỗng và tệp 0 byte giữ CWAI1 ở trạng thái cần kiểm tra. | Chưa cài hay gỡ gói. Còn UAC, hai máy, nhiều ổ, tải hỗn hợp, kiểm tra logo ở các DPI và đo khi tải. |
| UI-01 đến UI-03, PF-01 đến PF-06 | [Bằng chứng đo trên 26300.9974](../benchmarks/2026-12-24-taskbar-resources.md). | Chưa nghiệm thu menu khay bằng tay, Narrator, tương phản cao, DPI 150%/200% hay tài nguyên khi bật XAML. |

Các lệnh chạy từ gốc dự án với toolchain cục bộ. Ba test WinGet cần quyền truy cập App Installer và mạng. Không chạy tất cả ca bị bỏ qua trong một lệnh.

```powershell
cargo fmt --all -- --check
cargo check --workspace --locked --target x86_64-pc-windows-msvc
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings
cargo test --workspace --locked --target x86_64-pc-windows-msvc
cargo test --workspace --locked --target x86_64-pc-windows-msvc real_ -- --ignored --test-threads=1
cargo build --release --workspace --locked --target x86_64-pc-windows-msvc
python -B -m unittest discover -s tools -p "test*.py"
```

Ca riêng TA-09 đã chạy bằng `cargo test --workspace --locked --target x86_64-pc-windows-msvc dodge_keeps_the_same_footprint_during_native_auto_hide -- --ignored --test-threads=1`. Chỉ trong tiến trình QA, đặt `LOCALAPPDATA` và `CUSTOMIZE_WINDOWS_TASKBAR_DODGE_QA_PROFILE` cùng trỏ tới một thư mục tạm mới. Ca này tạm đổi tự ẩn thật. Trong sáu ca chuyên biệt, bốn ca đạt, hai ca XAML chưa chạy.

### Hồi quy không ghi cài đặt Windows ngày 24/12/2026

Windows 11 Pro 26H2 x64 **26300.9974**, 96 DPI, một màn hình, nền `fb7f78e` cùng thay đổi phân trang. Dùng Rust 1.100.1, SDK 10.0.26100.0 và rust-lld. Mỗi tiến trình QA dùng `LOCALAPPDATA` tạm. Không thay đổi tự ẩn, ghi cài đặt Windows, khởi động lại Explorer hoặc nạp DLL vào Explorer.

| Ca | Bằng chứng trong lượt này | Giới hạn |
|---|---|---|
| SM-01, SM-04 | Định dạng, check, Clippy và Release đạt. 111 test Rust đạt, gồm 70 ứng dụng, 38 core và 3 DLL. Năm test Python đạt. | Loại 4 test ghi HKCU tạm. Không chạy 6 test chuyên biệt. |
| TA-10 | Hai quy tắc .exe ghi đè cả nền và viền. Thử chọn lại tên khác hoa thường ASCII, xóa, tên trống, cửa sổ thường, phóng to, desktop, nền cố định và thích ứng. | Còn chuyển tiêu điểm và đọc tiến trình thật trên bản hỗ trợ XAML. |
| TA-11, TA-12 | Kiểm tra 4 preset với và không có mức nền. Duyệt 2.116.800 tổ hợp của 7 trường Dock, kiểm tra giới hạn chiều cao, kích thước nút và giải mã. Kiểm tra cả gói sai miền. DLL tạo đúng cặp bán kính, lề, chiều cao, kích thước nút và biểu tượng. Chỉ bố cục không đặt Opacity. | Chưa đo hình học, vùng bấm, DPI hay tự ẩn khi bật bố cục. |
| TA-13 | Với cấu hình cần đủ 5 loại đích, bỏ lần lượt từng loại khiến kiểm tra khả năng hỗ trợ thất bại. Đã thử cây thiếu nút cha, sai nhánh hoặc có chu trình. | Chưa thử lỗi ghi COM và hoàn tác thuộc tính trên Explorer thật. |
| RV-12, RV-13 | Desktop Win32 thử biệt lập không có `Shell_TrayWnd`. Mở Release lần hai khi đang xem 25 mốc giả. Tiến trình sau thoát mã 0, cửa sổ đầu giữ nguyên PID, HWND và tệp mốc, tiếp tục chuyển trang được. | Chưa thử Explorer thật khởi động lại hoặc bấm hai lệnh ghi sát nhau. |
| RV-14 | Giả lập `PermissionDenied` sau lưu mốc, lần lượt cho cả 19 mục ở bước ghi khi áp dụng và khôi phục. Kiểm tra đúng nhãn lỗi, 18 mục còn lại, mốc chờ, thử lại và trả đủ trạng thái gốc. | Bộ điều hợp giả lập theo yêu cầu của ca. |
| RV-17 | Release đọc 19 mốc CWT2, 5 mốc CWE1 và 1 mốc CWB1 giả. Kiểm tra nhãn bộ lọc, trạng thái hai nút qua 3 trang tổng và 2 trang Taskbar, ẩn nút ở nhóm ngắn. Thay tệp CWT2 giả khi đang ở trang 3, đọc lại còn 7 mốc tổng. So khớp byte cả ba tệp khi thoát. Test bố cục duyệt 0–40 mốc ở ba chiều cao, mỗi mốc xuất hiện đúng một lần. | Chỉ điều hướng và đọc lại, không nhấn khôi phục. Còn kiểm tra giao diện ở DPI cao theo UI-08. |
| PF-03, PF-06 | [20 vòng mở và thu về khay, kích thước bản dựng](../benchmarks/2026-12-24-taskbar-resources.md#pf-03-sau-khi-thêm-phân-trang). | Chưa bật XAML. |

Các lệnh kiểm tra từ gốc kho với toolchain cục bộ và Cargo ngoại tuyến. Dùng bộ lọc dưới đây để bỏ bốn ca có tạo khóa Registry tạm trong phiên này.

```powershell
cargo fmt --all -- --check
cargo check --workspace --locked --target x86_64-pc-windows-msvc
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings
cargo test --workspace --locked --target x86_64-pc-windows-msvc --quiet -- --skip isolated_hkcu --skip failed_journal_replacement_preserves_existing_baseline
cargo build --release --workspace --locked --target x86_64-pc-windows-msvc
python -B -m unittest discover -s tools -p "test*.py"
```

### Kết quả nhánh `qa/feature-integration` ngày 08/12/2026

**SM-01 đạt trên máy chạy kiểm tra.** Ứng viên gồm commit nền `9296ac6` và các bản sửa định dạng Rust, lint renderer trong commit ghi kết quả này. Môi trường là Windows 11 Pro 26H2 x64, bản dựng **26300.9974**, Rust **1.100.1**. Các lệnh build và test dùng target MSVC với trình liên kết LLVM đi kèm Rust và thư viện Windows SDK 10.0.26100/MSVC đặt trong `target/qa-tools`.

| Lệnh đã chạy sau khi sửa | Kết quả |
|---|---|
| `cargo fmt --all -- --check` | Đạt. |
| `cargo clippy --offline --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings` | Đạt. |
| `cargo build --workspace --locked --target x86_64-pc-windows-msvc` | Đạt. Tạo EXE ứng dụng và EXE renderer ở chế độ debug. |
| `cargo test --workspace --locked --target x86_64-pc-windows-msvc` | 42 đạt, 0 lỗi, 1 bỏ qua mặc định. Gồm 17 test ứng dụng và 25 test core đạt. |
| `cargo build --release --workspace --locked --target x86_64-pc-windows-msvc` | Đạt. Tạo EXE ứng dụng và EXE renderer ở chế độ release. |

**Test đọc hình nền thực tế bị chặn.** Lượt chạy riêng bằng `cargo test -p customize-windows --locked --target x86_64-pc-windows-msvc reads_the_real_desktop_without_changing_settings -- --ignored --nocapture` dừng vì Windows đang dùng Spotlight hoặc chế độ nền chưa nhận diện. Chạy lại trên desktop tương tác dùng chế độ **Ảnh (Picture)** để xác nhận đường đọc hình nền của WP-01.

#### Ca thủ công còn chờ trên ứng viên

| Phạm vi | Mã ca và điều kiện |
|---|---|
| Môi trường, UI và khay | **SM-02 đến SM-06, UI-01 đến UI-13, BA-10, BA-12**. Dùng tài khoản thường trên Windows 11 26H2 x64. Kiểm tra trực tiếp khay, Explorer khởi động lại, bàn phím, Narrator, DPI và tương phản cao. UI-11 cần ứng viên preset Explorer. |
| Taskbar và khôi phục | **BA-01 đến BA-07, BA-11, TB-01 đến TB-25, TS-01 đến TS-10, RV-01 đến RV-17, TA-05 đến TA-08**. Chạy phần còn cần đối chiếu trên Windows thật, gồm Settings, Hiện nhanh, Alt+Tab, phím tắt, nhiều màn hình và luồng áp dụng/khôi phục. Dùng máy ảo có snapshot cho lỗi giữa chừng và các ca lỗi có kiểm soát. Các thao tác cần bật preset Explorer chờ ứng viên preset. |
| Start, thông báo và Explorer | **SN-01 đến SN-04, EX-13, EX-14, EX-16, BA-09**. Kiểm tra đường mở Settings và Explorer, trạng thái preset bị khóa cùng hồi quy Taskbar. **BA-08, EX-01 đến EX-12, EX-15** chờ ứng viên preset trên bản dựng đã xác nhận. **TA-01 và TA-03** đã kiểm tra thuộc tính XAML trên 26H2 26300.10248. Phần đối chiếu giao diện và tài nguyên còn chờ. |
| Hình nền, biểu tượng, chủ đề và widget | **BA-13 đến BA-16, WP-01 đến WP-14, IC-01 đến IC-13, TH-01 đến TH-09, WD-01 đến WD-06** theo phạm vi tính năng. Xác nhận thay đổi thị giác, khôi phục, đăng nhập lại và các cấu hình màn hình, pin hoặc Remote Desktop tương ứng. Với renderer, kiểm tra MP4, GIF và chuỗi ảnh hiển thị thực tế trên desktop. |
| Tài nguyên và bộ cài | **PF-01 đến PF-08** theo phạm vi bản release. Ca xác minh chữ ký, Smart App Control, cài đặt và gỡ cài đặt chờ bộ cài đã ký. |

### Lượt kiểm tra tương tác trên `e08c286` ngày 08/12/2026

Thử bản release x64 trên Windows 11 Pro 26H2 **26300.9974**, **KB5132061**, trong máy ảo VMware hiện tại với 8 bộ xử lý logic, 8 GiB RAM, một màn hình và giao diện Windows tiếng Anh. Dùng LocalAppData riêng cho CustomizeWindows và tệp mẫu cục bộ. Phạm vi của lượt này là các thao tác đã ghi trong bảng. Ma trận 25H2, các cấu hình bổ sung và nghiệm thu BA vẫn chờ kết quả.

| Mã ca | Kết quả quan sát trên 26300.9974 |
|---|---|
| SM-03, SM-04, SM-06, BA-01 | Mở bản release bằng hồ sơ ứng dụng mới, đọc được trạng thái Taskbar và đi tới các trang tính năng trên Windows giao diện tiếng Anh. Đã ghi phiên bản và bản dựng. Máy ảo hiện tại chưa đáp ứng điều kiện máy sạch của SM-03. |
| BA-03, TB-09, TS-01, RV-01, RV-10, UI-13 | Áp dụng **Trong suốt** và **Căn nút** trong cùng lượt. Registry từ `EnableTransparency=1`, `TaskbarAl=1` thành `0`, `0`. Trang Khôi phục hiển thị cả hai mốc. Sau Khôi phục, hai giá trị về `1`, `1` và nút Khôi phục bị khóa khi hết mục đã lưu. Đã thử Taskbar sau khi xem phần Explorer chưa hỗ trợ. |
| TB-20, TB-22, TB-23 | Trên bản sau sửa, bật Hiện nhanh bằng **Áp dụng** và bật riêng **Hiện Taskbar sau Alt+Tab**. Cả hai hiện mốc riêng trên trang Khôi phục. Khôi phục tắt cả hai và `--probe` vẫn đọc tự ẩn của Windows là bật. Lượt này chưa đo phản ứng khi rê mép hoặc khi thực sự chuyển ứng dụng. |
| TA-05 | Đăng ký **Ctrl+Alt+Shift+F9**. Hai lần nhấn riêng khi cửa sổ đang mở chuyển Tự ẩn bật → tắt → bật. Sau khi hủy đăng ký, nhấn lại giữ trạng thái bật. Các nhánh giữ phím, dùng từ khay và xung đột tổ hợp còn chờ. |
| TA-06, UI-08 | Trên bản sau sửa và một màn hình, đặt mốc tự ẩn tắt, bật quy tắc phóng to rồi phóng to cửa sổ Settings. AppBar đọc bật và mốc tạm thời được tạo. Hoàn nguyên kích thước Settings trả AppBar về tắt. Tắt quy tắc, dùng Khôi phục trên Taskbar và đọc lại mốc ban đầu là bật. Nhãn **Tự ẩn khi toàn màn hình** hiển thị đủ khi cửa sổ ứng dụng ở kích thước mặc định và khi phóng to. |
| BA-09, EX-13, EX-16 | Bản xem trước **Xanh chàm** liệt kê dải tab, thanh địa chỉ và thanh lệnh, nêu bản dựng `26300.9974` và khóa nút preset. **Mở File Explorer** đưa cửa sổ **This PC** với giao diện Windows ra trước. Quay lại Taskbar mở được trang Khôi phục. |
| SN-01, SN-02 | Hai nút mở đúng **Personalization > Start** và **System > Notifications**. Đã đối chiếu nội dung hướng dẫn và giao diện Settings. Chưa chạy đủ các tổ hợp trạng thái Không làm phiền, chính sách thiết bị và bố trí Start. |
| BA-14, WP-06, WP-07, WP-10, WP-14 | `--probe` giải mã MP4 960 × 544, GIF hai khung và thư mục hai BMP. Bật GIF qua trang Hình nền động tạo một renderer con và mốc `live-wallpaper.bin`. Trang Hình nền tĩnh khóa áp dụng và khôi phục đúng lý do khi GIF đang chạy. Kết thúc renderer mẫu, ứng dụng chính vẫn chạy, xóa mốc và cho bật lại. Bật lại rồi tắt bằng giao diện báo đã trở về nền Windows. Chưa đối chiếu từng khung hình trên desktop thật và chiều khóa thao tác ngược của WP-14. [Nguồn video MP4 mẫu](https://developer.mozilla.org/en-US/docs/Web/HTML/Reference/Elements/video) |
| IC-01, IC-06 | ICO hỏng bị từ chối và số mục đã lưu giữ ở 0. Áp ICO hợp lệ cho shortcut mẫu, đọc bằng Windows thấy `fixture.ico,0`. Khôi phục trả đúng `shell32.dll,3`. Bản nền còn hiển thị lỗi của ICO cũ khi vừa chọn tệp hợp lệ. Kiểm tra lại trên bản release tối ưu sau sửa xác nhận thông báo biến mất ngay khi chọn tệp mới, trước nút Áp dụng. Thử lại cả áp dụng và khôi phục thành công. |
| BA-16, TH-01 | Đổi riêng chế độ ứng dụng sang tối rồi Khôi phục. Lặp với riêng chế độ hệ thống. Cặp DWORD `AppsUseLightTheme/SystemUsesLightTheme` lần lượt là `0/1`, `1/1`, `1/0`, `1/1`. Lượt này xác nhận thao tác Win32 và đọc lại. Ca giá trị ban đầu chưa có và đối chiếu đầy đủ các bề mặt Windows vẫn còn. |
| BA-10, UI-01 đến UI-03, UI-05, UI-10, WD-01 | Trang Chạy nền báo biểu tượng khay đã đăng ký. **Thu về khay** ẩn cửa sổ. Khởi chạy EXE lần hai mở lại đúng cửa sổ và PID cũ sau lượt đo ở khay. Bấm **Thoát** từ trang Chạy nền kết thúc tiến trình. Nút đồng hồ chuyển từ **Bật đồng hồ** sang **Tắt đồng hồ** rồi trở lại **Bật đồng hồ** khi thử hai thao tác. Còn thao tác trực tiếp từ menu khay và kiểm tra widget trên desktop. |
| PF-01, PF-02, PF-04 | Bản nền `e08c286` đang mở giao diện có một mẫu RAM riêng **11,125 MiB** và bộ nhớ riêng đã cam kết **15,816 MiB**. Ở khay với Hiện nhanh, preset và widget tắt, lấy 31 mẫu trong **303 giây**. Tiến trình ứng dụng có RAM riêng trung vị/cao nhất **10,848/11,047 MiB**, bộ nhớ riêng **15,430/15,727 MiB**, CPU **0,01031%** một bộ xử lý logic. Explorer cùng lượt có **100,551/100,949 MiB**, **206,629/207,082 MiB** và CPU **2,96516%**. Dữ liệu thô ở `target/qa-interactive-20261208-144151/tray-resources.csv`, SHA-256 `616DFFAA4284279F7525B109FBE6396056F54DFC263134776C8AB2B78ACB03DC`. Còn thiếu lượt lặp và các trạng thái đối chứng. |
| PF-06 | Trên bản sau sửa, release chuẩn tạo hai EXE ứng dụng và renderer **1.304.576 + 214.528 byte**. Release thử với `opt-level=z`, LTO và một codegen unit tạo **1.005.056 + 185.344 byte**, giảm **21,64%** tổng dung lượng EXE. Bản tối ưu đã mở được giao diện và qua lượt thử Taskbar, ICO, khôi phục và thoát ở trên. Bản chuẩn báo `NotSigned`. Dung lượng bộ cài và tệp cài đặt chờ gói đã ký. |

Đã sửa nhãn **Tự ẩn khi toàn màn hình** từng bị cắt ở cửa sổ mặc định và thông báo lỗi ICO còn sót sau khi chọn tệp khác. Chạy lại `cargo fmt --all -- --check`, `cargo clippy --offline --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings`, `cargo test --offline --workspace --locked --target x86_64-pc-windows-msvc` và `cargo build --offline --workspace --locked --target x86_64-pc-windows-msvc` ở debug và release. Bộ test sau sửa có **43 đạt, 0 lỗi, 1 bỏ qua**. Test đọc hình nền thật vẫn cần desktop ở chế độ **Ảnh**.

#### Phần còn chờ sau lượt tương tác

| Mã ca hoặc phần còn lại | Trạng thái và lý do |
|---|---|
| SM-02, SM-03 đến SM-06 và phần phủ 25H2 của các nhóm | Chưa có máy Windows 11 25H2 trong phiên hiện tại. Hồ sơ ứng dụng riêng giúp thử lần mở đầu trên máy 26H2 đang dùng, còn máy sạch, tài khoản Windows thứ hai và ma trận thiết bị quản lý cần môi trường riêng. |
| BA-02 đến BA-07, TB-01 đến TB-25, TS-01 đến TS-10, PS-01 đến PS-12 | Còn phần hiển thị thực tế của Taskbar và Settings, máy đa màn hình, đo chuột và khung hình có đối chứng KDE, trình tự Alt+Tab và hồi quy trên bản dựng khác. Widgets bị khóa do thiếu Windows Web Experience Pack. Hai preset đang khóa theo điều kiện TS-01, TS-02, TS-07 trên cả hai phiên bản. |
| BA-08, EX-01 đến EX-12, EX-15, UI-11, TB-21, các nhánh mod Explorer của RV-15 và RV-16 | Bị chặn do ứng viên chỉ có bản xem trước. Cần mod Explorer có bản dựng đã xác nhận, cùng máy có snapshot cho luồng xung đột hoặc khởi động lại. EX-14 còn cần cấu hình cũ và kịch bản cập nhật Windows. |
| SN-01 đến SN-04, BA-10 đến BA-12, UI-01 đến UI-13 | Còn các biến thể chính sách, Không làm phiền, từ chối mở Settings, thao tác trực tiếp menu khay, Narrator, DPI 150%/200%, tương phản cao, khóa hoặc ngủ rồi mở lại. Ca gián đoạn Explorer cần snapshot. |
| BA-13, WP-01 đến WP-05, WP-13 | Chế độ nền hiện tại chưa được backend nhận diện và Windows Settings báo Windows chưa kích hoạt để cá nhân hóa. Cần máy thử đặt sẵn Ảnh hoặc trình chiếu, thêm màn hình và công cụ thử nhánh mất COM cho WP-13. |
| BA-14, WP-06 đến WP-12, WP-14 | Còn xác nhận hình ảnh kết xuất thật, chiều khóa thao tác ngược, pin, Remote Desktop, toàn màn hình độc quyền và bản dựng ngoài phạm vi. WP-09, WP-11 cần môi trường có snapshot hỗ trợ khởi động lại Explorer, đăng xuất hoặc buộc dừng ứng dụng chính. |
| BA-15, IC-01 đến IC-13 | Còn đối chiếu biểu tượng trong Explorer, vị trí Desktop/Start, bộ đệm, tệp quá lớn, cập nhật ứng dụng thật và các vị trí dùng chung bằng tài khoản thường. IC-04 cần phần mở rộng biểu tượng hệ thống. IC-08 cần snapshot cho ca dừng giữa chừng. |
| BA-16, TH-01 đến TH-09 | Còn màu nhấn tự động/thủ công, tương phản cao, chủ đề đã lưu, xung đột khi sửa ngoài ứng dụng và giá trị Registry ban đầu chưa có. TH-03 đến TH-05 và TH-09 chờ phần mở rộng tương ứng. |
| TA-01 đến TA-08, RV-01 đến RV-17 | TA-01 và TA-03 còn kiểm tra giao diện Taskbar và khởi động lại Explorer. TA-02 chờ nền thích ứng và TA-04 chờ số đo. TA-05 đến TA-07 còn khay, giữ hoặc tranh chấp phím, Snap, toàn màn hình và màn hình phụ. TA-08 và các ca gián đoạn hoặc chỉnh dữ liệu khôi phục cần snapshot xác nhận được. Các test Rust đã chạy các nhánh giả lập lưu mốc, gián đoạn ghi, đọc lại sai và phục hồi một phần. |
| WD-01 đến WD-06 | Còn phần quan sát widget và menu khay, định dạng vùng và múi giờ, mốc qua nửa đêm, ngủ/thức, tương tác với shortcut phía dưới, Windows+D, điều kiện nhiều màn hình và tiêm lỗi Win32. WD-05 cần lượt đo đủ hai trạng thái bật/tắt. |
| PF-01 đến PF-08, bộ cài | PF-01, PF-02 và PF-04 còn cần đủ ba lượt ở các trạng thái trên bản release cuối và máy 25H2. PF-03 và PF-05 chờ ứng viên preset Explorer, PF-07 và PF-08 cần lượt đo GPU và pin trên thiết bị phù hợp. Phần bộ cài của PF-06, cài, gỡ, chữ ký và Smart App Control bị chặn do chưa có bộ cài đã ký. |

### Kiểm tra build và giao diện ngày 11/12/2026

Máy thử dùng Windows 11 26H2 Pro x64 **26300.9974**. Dùng lại Rust **1.100.1** x64 MSVC trong `target/qa-tools`, linker LLD và `rc.exe` từ Windows SDK **10.0.26100.3916**. Bản thử là `e4b4f7d` cộng thay đổi tài nguyên và giao diện trong workspace. Kiểm tra đã chạy:

```powershell
cargo fmt --all -- --check
cargo check --workspace --locked --offline --target x86_64-pc-windows-msvc
cargo clippy --workspace --all-targets --locked --offline --target x86_64-pc-windows-msvc -- -D warnings
cargo test --workspace --locked --offline --target x86_64-pc-windows-msvc
cargo test --locked --offline --target x86_64-pc-windows-msvc -p customize-windows desktop_mode_releases_appbar_on_toggle -- --ignored
cargo build --release --workspace --locked --offline --target x86_64-pc-windows-msvc
```

| Ca | Kết quả và phần còn chờ |
|---|---|
| Build, UI-08, UI-09, DT-10 | 47 test mặc định đạt, 2 ca tương tác chạy riêng. Mở Release và chuyển qua 11 mục thanh bên. Đã thấy đủ nhãn **Theo Windows** ở cả Sáng và Tối. Dải xem trước Taskbar dùng bảng màu tối và dòng giờ đọc được. Khung Taskbar tối trong Figma dùng một cột. Bản chạy dùng hai cột với các tùy chọn bổ sung và dải xem trước. Hai preset khóa theo điều kiện TS. Còn các biến thể DPI, so đủ điều khiển native, bàn phím và tương phản cao. |
| TS-09, TB-04, RV-06 | Kiểm thử giả lập xác nhận ghi báo thành công nhưng đọc lại sai ở cả công tắc và DWORD. Trường hợp không lưu được mốc giữ thiết lập chưa đổi. Chưa thay thế các ca thao tác và lỗi trên máy mục tiêu, gồm RV-15. |
| TB-20 | Bật rồi tắt riêng Hiện nhanh bằng **Áp dụng**. Ứng dụng xác nhận tắt sau khi đọc lại đăng ký chuột và tự ẩn vẫn bật. Còn đường **Khôi phục** và cấu hình ban đầu tự ẩn tắt. |
| TB-22 đến TB-25 | Bật và tắt được công tắc Alt+Tab ngay trên giao diện khi Hiện nhanh đang tắt. Còn xác minh Taskbar thực sự hiện khi chuyển tiêu điểm, gồm khay, toàn màn hình và màn hình phụ. |
| UI-13, Explorer | Bản thử hiển thị số bản dựng và khóa **Áp dụng preset**. Danh sách tệp trong bản xem trước đọc được sau khi bỏ dòng chú thích chồng lên. Nút **Mở File Explorer** mở This PC với giao diện Windows. Còn xác nhận preset thật trên máy có snapshot. |
| DT-01, DT-02, DT-09 | Ca tương tác AppBar đạt hai lần dành chỗ rồi trả đúng vùng làm việc. Phép thử chờ tối đa 2 giây cho Explorer cập nhật trạng thái sau lời gọi AppBar. Còn luồng menu khay, so bảng Điều khiển nhanh với Figma và ca DT-03 đến DT-09. |
| WP, WD | Ca chỉ đọc hình nền gặp chế độ nền chưa nhận diện. Trang Hình nền hiển thị hướng dẫn đổi sang Ảnh. Nút đồng hồ trên trang Widget đổi trạng thái bật rồi tắt. Còn kiểm tra kết xuất thực tế và các ca nghiệm thu trên hai bản Windows. |
| RV-02 | Bộ test đọc được mốc `CWT1` và xác nhận `CWT2` giữ giá trị thiếu và miền DWORD. |

`mt.exe` trích và xác thực manifest trong EXE. Windows đọc được phiên bản `0.1.0` và biểu tượng 32 × 32 từ PE. EXE Release là **1.676.800 byte**, tăng **36.864 byte** so với bản nền cùng toolchain. Thay đổi tài nguyên không thêm crate hay tiến trình nền. SHA-256 của EXE là `50087569FD4269F5AC001A80BA5A3479A0723AC648C11F6EDC8A60991ADB46DB`.

Các lượt đo độ trễ với chuột thật và KDE Plasma, hồi quy tài nguyên, ma trận Windows 11 25H2, ca gián đoạn trên máy có snapshot và bộ cài đã ký vẫn cần bằng chứng riêng.

## Taskbar và hiệu ứng hệ thống

### Kiểm tra giai đoạn 3 trên Windows 11 26H2 x64 26300.10251

- **TB-18, TB-25**. Bản Release chạy ẩn với LocalAppData riêng. Điều hướng tới Taskbar và kiểm tra trạng thái điều khiển Win32. Hiện nhanh và Alt+Tab bị khóa. Tự động ẩn, Search, Task View và giây đồng hồ khả dụng. Widgets bị khóa riêng. Lệnh --probe nhận diện Taskbar và tự ẩn tắt. Còn đối chiếu hiển thị trực quan.
- **TB-14, TB-15, TB-20, TB-23, TB-24**. Kiểm thử Rust giả lập hai màn hình có chiều cao Taskbar khác nhau, chạm cạnh chung và rời nhanh. Dùng cửa sổ nhận thông điệp để kiểm tra 20 vòng đăng ký và gỡ chuột Win32, xen kẽ nhánh Áp dụng và dừng. Đọc lại sau từng vòng và sau khi hủy đối tượng. Kiểm tra WinEvent hoạt động độc lập, bỏ sự kiện cũ hoặc cửa sổ không còn giữ tiêu điểm. Không gửi tín hiệu hiện tới Explorer của máy thử.
- **TB-17**. Đo tham khảo khi cửa sổ ẩn, hai chức năng bị khóa. 16 mẫu trong 15 giây, RAM riêng đỉnh 1,707 MiB, commit đỉnh 2,480 MiB, CPU ghi nhận 0,00000% một bộ xử lý logic. EXE 958.976 byte, không thêm phụ thuộc hoặc vòng thăm dò. Vẫn cần đo ứng dụng và Explorer sau 20 lượt hiện/ẩn thật.
- **TB-13**. Bốn ca Python kiểm tra dữ liệu 30 mẫu, p95, mốc lỗi, xung đột và Explorer khởi động lại. Các mẫu kiểm thử không dùng làm số đo nghiệm thu. Chưa có đối chứng KDE Plasma 6, Windows 25H2 hoặc số liệu khung hình và bấm thật trên 26H2. TB-16, TB-19, TB-21, TB-22 và các phần tương tác còn lại cần môi trường phù hợp.

### Kịch bản kiểm thử


Kiểm tra khói trên Windows 11 26H2 x64, bản dựng 26300.9974, đã xác nhận trạng thái AppBar tự ẩn tắt → bật → tắt và giá trị Registry trong suốt bật → tắt → bật. Đã kiểm tra mốc gốc cho cả hai mục, thoát rồi mở lại ứng dụng trước khi khôi phục, và đọc lại hai giá trị gốc. Kết quả xác nhận phần trạng thái hệ thống của TB-01, TB-02, TB-09 và đường lưu/mở lại/khôi phục tương ứng của RV-01. Ca TB-04 và RV-06 đã có kiểm thử giả lập. Vẫn cần đối chiếu thủ công hành vi khi rê mép Taskbar, trạng thái trong Settings và thay đổi thị giác, cùng kết quả trên Windows 11 25H2.

| Mã | Thao tác | Kết quả mong đợi |
|---|---|---|
| TB-01 | Chụp trạng thái taskbar lúc tự ẩn đang tắt rồi bật bằng ứng dụng. | Trạng thái được đọc lại đúng. Taskbar tự ẩn và xuất hiện khi chạm mép theo hành vi Windows. |
| TB-02 | Bắt đầu khi tự ẩn đang bật rồi tắt trong ứng dụng. | Taskbar hiển thị ổn định theo Windows và giá trị trong Settings chuyển sang tắt. |
| TB-03 | Bật và tắt tự ẩn trực tiếp trong Settings. Mở lại nhóm Taskbar. | Công tắc hiển thị trạng thái mới đọc được thay vì cấu hình cũ. |
| TB-04 | Mô phỏng bộ chuyển Win32 báo đã nhận lệnh nhưng trạng thái đọc lại giữ nguyên. | Ứng dụng kiểm tra trạng thái thực tế và báo thao tác chưa đạt. |
| TB-05 | Thử khi taskbar hoặc Explorer tạm vắng mặt trong lúc áp dụng. | Giao diện vẫn phản hồi. Tùy chọn báo chưa sẵn sàng hoặc cho thử lại khi shell trở lại. |
| TB-06 | Đổi tự ẩn qua hai màn hình đang bật hiển thị taskbar. | Mỗi màn hình có hành vi theo thiết lập Windows. Ứng dụng khôi phục giá trị hệ thống chính xác. |
| TB-07 | Rút rồi cắm lại màn hình phụ khi tự ẩn đang bật. | Trạng thái hiển thị được cập nhật. Ứng dụng không tự áp dụng lại tùy chọn khác. |
| TB-08 | Mở cửa sổ Snap, cửa sổ phóng to và một ứng dụng toàn màn hình. | Hành vi tự ẩn theo Windows. Sau khi thoát toàn màn hình, người dùng lấy lại taskbar bình thường. |
| TB-09 | Bật rồi tắt trong suốt với thiết lập hệ thống mặc định. | Giá trị đã đọc khớp Settings. Có thay đổi thị giác ở bề mặt Windows cho phép hiệu ứng. |
| TB-10 | Thử trong suốt với sáng, tối và tương phản cao. | Ứng dụng hiển thị đúng cấu hình. Khi Windows hạn chế hiệu ứng, không báo thành công về mặt thị giác sai. |
| TB-11 | Đổi hiệu ứng trong suốt từ Windows rồi trở lại ứng dụng. | Giao diện đọc lại đúng giá trị. Tùy chọn khôi phục nhận biết nếu giá trị đã đổi bên ngoài. |
| TB-12 | Bấm đổi nhanh nhiều lần rồi kiểm tra giá trị chốt. | Giá trị cuối cùng mà ứng dụng xác nhận khớp Settings và giao diện Windows. |
| TB-13 | Đo ít nhất 30 lượt ở mỗi cấu hình: KDE Plasma tự ẩn, Windows tự ẩn mặc định và Windows bật Hiện nhanh. Đo trên từng bản dựng công bố Hiện nhanh. | Có số đo p95 từ chạm cạnh đến khung hình đầu và đến lúc taskbar hiện hoàn toàn, nhận được cú bấm. Đối chiếu cả hai với mốc KDE theo kế hoạch. |
| TB-14 | Đo Hiện nhanh khi dùng hai màn hình với DPI khác nhau. Rê đến cạnh của từng màn hình có taskbar và thử qua cạnh chung. | Thanh trên màn hình đích xuất hiện đúng. Ghi độ trễ riêng từng màn hình. Khu vực ngoài cạnh kích hoạt vẫn thao tác bình thường. |
| TB-15 | Rê sát cạnh nhưng chưa chạm, chạm rồi rời nhanh và chạm lại liên tiếp. | Taskbar phản hồi với ứng xử đã định ở cạnh. Không nhấp nháy, kẹt ở trạng thái lưng chừng hoặc hiện ở sai màn hình. |
| TB-16 | Thử Hiện nhanh với cửa sổ Snap, cửa sổ phóng to và ứng dụng toàn màn hình. Sau đó quay về desktop. | Taskbar xuất hiện đúng khi chạm cạnh trong các trường hợp hỗ trợ. Ứng dụng toàn màn hình và vùng làm việc không bị gián đoạn ngoài hành vi Windows. |
| TB-17 | Lặp 20 vòng hiện rồi ẩn taskbar. Đo app và Explorer sau khi quay về trạng thái chờ. | Các vòng không kẹt và không có hoạt động lặp bất thường lúc chờ. Ghi chênh lệch CPU và RAM so với tự ẩn mặc định. |
| TB-18 | Mở app trên bản dựng khác 26300.9974 hoặc qua giả lập kiến trúc. | Hiện nhanh bị khóa và ứng dụng giải thích lý do. Tự ẩn theo Windows và các chức năng Taskbar tương thích vẫn dùng được. |
| TB-19 | Khởi động lại Explorer khi Hiện nhanh đang bật. Kiểm tra khi shell chưa sẵn sàng và sau khi ổn định. | Tự ẩn mặc định vẫn là hành vi dự phòng. Sau kiểm tra tương thích, chức năng có thể hoạt động hoặc báo lý do chưa khả dụng. |
| TB-20 | Bật Hiện nhanh bằng Áp dụng khi Windows đang tự ẩn. Thử tắt bằng Áp dụng, bật lại rồi bấm Khôi phục. Lặp với tự ẩn vốn tắt và bật cùng Hiện nhanh. | Gỡ đăng ký chuột được xác minh sau mỗi đường tắt. Hai cách tắt giữ tự ẩn của Windows nếu ứng dụng chưa đổi giá trị này. Khi khôi phục cả một thay đổi tự ẩn, Windows trở về giá trị ban đầu. |
| TB-21 | Trên bản dựng hỗ trợ cả hai, bật preset Explorer cùng Hiện nhanh rồi thử Taskbar và khôi phục từng tính năng. | Hai tính năng độc lập. Nếu phát hiện xung đột, giao diện báo đúng và vẫn cho khôi phục. |
| TB-22 | Trên desktop build 26300.9974 x64, bật tự ẩn rồi bấm công tắc Alt+Tab. Giữ con trỏ giữa màn hình và chuyển giữa hai cửa sổ thường. Thu về khay và lặp lại. | Taskbar hiện sau khi thả Alt và cửa sổ đích giữ tiêu điểm cả khi ứng dụng ở khay. |
| TB-23 | Giữ Hiện nhanh bằng chuột ở trạng thái tắt. Bật tùy chọn Alt+Tab rồi chuyển cửa sổ. Bỏ chọn Alt+Tab và lặp lại. Bật lại, mở trang Khôi phục, kiểm tra dòng Alt+Tab rồi bấm Khôi phục. | Tùy chọn Alt+Tab chạy riêng và ngừng gửi yêu cầu ngay khi bỏ chọn hoặc Khôi phục. Cài đặt tự ẩn do Windows quản lý vẫn giữ nguyên nếu ứng dụng chưa đổi nó. |
| TB-24 | Chuyển qua một cửa sổ toàn màn hình, sau đó chuyển qua cửa sổ thường trên màn hình có taskbar riêng. | Taskbar không đè cửa sổ toàn màn hình. Khi cửa sổ đích thông thường và có taskbar tự ẩn, thanh của màn hình đích được chọn. |
| TB-25 | Thử bật khi tự ẩn tắt, tắt tự ẩn khi Alt+Tab đã bật, thoát từ khay rồi mở lại. Thử trên một bản dựng chưa hỗ trợ. | Công tắc yêu cầu tự ẩn đang bật, tự tắt khi tự ẩn ngừng, mặc định tắt ở phiên mới và bị khóa kèm lý do trên bản dựng ngoài phạm vi. |

Ngày 07/12/2026, bản dựng x64 chạy trên Windows 11 26H2 **26300.9974** với Explorer đang chạy và tự ẩn đang tắt theo `--probe`. Kiểm thử tự động đăng ký WinEvent thật và dùng cửa sổ nhận thông điệp thử để xác nhận thông báo xếp hàng từ lần bật cũ bị bỏ qua sau khi bật lại. TB-22 đến TB-25 vẫn chờ thao tác trên Taskbar thật, gồm máy có hai màn hình và bản Windows 11 25H2 x64 để thử giới hạn tương thích.

Với ca TB-13, ghi phần cứng, phiên bản Plasma, bản dựng và KB Windows, kiểu hoạt ảnh, tần số màn hình, số lượt hợp lệ và cách ghi thời điểm chạm cạnh. Dùng quay tốc độ cao hoặc đo sự kiện có thể đối chiếu khung hình. Kiểm tra cú bấm vào một nút thử, và báo thời gian đến lúc tương tác được cùng với thời gian hiện hình. [Cách đo độ phản hồi](./ke-hoach-trien-khai.md#đo-độ-phản-hồi)

[Kết quả đo prototype bằng chuột thật trên 26H2](../prototype-taskbar.md#phép-đo-bằng-chuột-thật-ngày-3122026) gồm 10 lượt mặc định, 10 lượt Hiện nhanh và 5 lượt sau khi tắt. Hai mốc hiện có dựa vào hình học cửa sổ. Chỉ cập nhật TB-13 sang **Đạt** sau khi có phép đo khung hình và thao tác nhận được trên từng bản dựng công bố hỗ trợ, kèm số đo đối chứng KDE Plasma.

Kiểm tra phần trạng thái của TB-20 trên Windows 11 26H2 x64, bản dựng 26300.9974, đã xác nhận đăng ký chuột khi bật và gỡ đăng ký khi tắt bằng Áp dụng hoặc bằng Khôi phục. Hai thao tác tắt giữ tự ẩn ở trạng thái bật khi ứng dụng chỉ đổi Hiện nhanh. Kiểm tra bật cùng tự ẩn cũng trả tự ẩn về trạng thái tắt ban đầu khi khôi phục cả hai. Một trong hai lượt chuột mô phỏng xác nhận thanh hiện và ẩn ở mép, lượt còn lại con trỏ không tới vị trí yêu cầu. Phần thao tác bằng chuột thật và đo độ trễ vẫn cần thực hiện trên cửa sổ desktop mới.

## Năm tùy chọn Taskbar của bản đầu

### Windows 11 26H2 x64 26300.10251, khóa HKCU biệt lập

Bản làm việc dựa trên 14b0ded. Chỉ ghi vào khóa tạm riêng dưới HKCU và mốc thử CWT2 trong thư mục tạm. Không đổi cài đặt Taskbar người dùng, không gửi thông báo áp dụng hoặc khởi động lại Explorer. Không dùng kết quả dưới đây làm bằng chứng tương thích 25H2.

| Ca | Đã xác minh | Còn lại |
|---|---|---|
| TS-01 | Trên bản Release, đổi căn nút rồi hủy. Ba danh sách Search, gộp chính và gộp phụ nhận Esc để bỏ chọn, Space để tạo thay đổi chờ áp dụng. Đọc lại sáu DWORD thử theo cả hai chiều. | Đối chiếu Settings, Taskbar và Win+Tab. |
| TS-02 | Sau khi nạp lại CWT2, khôi phục sáu giá trị HKCU thử về trạng thái thiếu. | Kiểm tra trên cấu hình người dùng thử riêng. |
| TS-03 | Gộp chính và phụ nhận đủ 0, 1, 2. Đổi gộp chính giữ nguyên giá trị phụ. | Hai màn hình và thanh đầy. |
| TS-04 | Search nhận đủ 0–3. Ảnh Release hiển thị hướng dẫn Win+S khi ẩn nút. | Nhấn Win+S và xem từng dạng trên Explorer. |
| TS-05 | Hiện nhanh khóa đúng trên bản dựng này. | Thử căn nút khi Hiện nhanh hoạt động ở hai DPI trên bản hỗ trợ. |
| TS-06 | Widgets bị khóa kèm lý do thiếu Windows Web Experience Pack. Task View và Search vẫn khả dụng. | Tình huống chính sách chặn từng mục. |
| TS-07 | Giả lập gộp nút đổi sau khi chọn. Giữ thay đổi ngoài, tiếp tục ghi Search. | Thử thay đổi từ Settings. |
| TS-08 | Nạp lại mốc từ tệp sau từng lần áp dụng và khôi phục. | Khởi động lại Explorer và ứng dụng trong môi trường thử. |
| TS-09 | Giả lập ghi thành công nhưng đọc sai ở công tắc và DWORD, giữ mốc của mục lỗi. | Đạt phần giả lập. |
| TS-10 | DWORD Search 4294967295 trong khóa thử được trả lại chính xác. Căn nút lạ không bị xem là Giữa. | Kiểm tra giao diện trên ảnh máy thử có giá trị lạ. |

### Kịch bản nghiệm thu


Bộ ca này áp cho năm tùy chọn của bản đầu gồm **Căn nút taskbar** (`TaskbarAl`), **Gộp nút cửa sổ** (`TaskbarGlomLevel` và `MMTaskbarGlomLevel`), **Kiểu hiển thị Search** (`SearchboxTaskbarMode`), **Hiện Widgets** (`TaskbarDa`) và **Hiện nút Task View** (`ShowTaskViewButton`). Bộ ca TS kiểm tra từng mục ở mức đọc, ghi, xác minh và khôi phục. Bộ ca PS kiểm tra kết quả nhìn thấy của các mục thuộc cấu hình **Gọn** hoặc **Làm việc**. [Mô tả từng khóa](./ke-hoach-trien-khai.md#mở-rộng-tùy-biến-taskbar)

Quy ước chung cho mọi ca trong bảng: sau mỗi lần ghi, đọc lại trạng thái thực tế và đối chiếu với giao diện Windows hoặc trang Settings, không lấy giá trị vừa ghi làm bằng chứng. Khóa chưa tồn tại là trạng thái mặc định của Windows, ghi lại đúng như vậy vào mốc khôi phục. Trên máy thử Windows 11 26H2 x64 bản dựng 26300, bốn trong năm mục chưa có giá trị khi bắt đầu, nên ca TS-02 áp cho hầu hết mục. Chạy cả bảng trên 26H2 x64. Áp dụng quy tắc chọn phiên bản cho các ca bổ sung.

| Mã | Thao tác | Kết quả mong đợi |
|---|---|---|
| TS-01 | Với từng mục trong năm mục, đổi giá trị theo cả hai chiều rồi đọc lại và đối chiếu Settings cùng Taskbar thật. Với Search và gộp nút trên màn hình chính/phụ, mở danh sách bằng chuột hoặc phím Space, chọn một mục ở cuối danh sách và thử Esc. Với Task View, thử Win+Tab sau khi ẩn nút. | Danh sách đánh dấu mục đang hiển thị. Chọn một mục chỉ tạo thay đổi chờ áp dụng, Esc đóng danh sách, và chọn lại giá trị gốc bỏ thay đổi đang chờ. Sau Áp dụng, giá trị đọc lại khớp với Settings và Taskbar. Win+Tab vẫn hoạt động. |
| TS-02 | Chọn các mục chưa có giá trị trong Registry trên máy thử. Áp dụng rồi Khôi phục. | Mốc khôi phục ghi đúng trạng thái chưa thiết lập. Sau khi khôi phục, khóa trở về trạng thái chưa thiết lập thay vì giá trị mặc định do ứng dụng ghi. Kết quả đối chiếu với RV-02. |
| TS-03 | Lần lượt đặt ba mức gộp nút ở cấu hình một màn hình, rồi lặp ở cấu hình hai màn hình có bật taskbar trên mọi màn hình. | Màn hình chính theo `TaskbarGlomLevel` và màn hình phụ theo `MMTaskbarGlomLevel`. Mức gộp khi thanh đầy chỉ gộp sau khi hết chỗ. Ứng dụng không đổi mức của màn hình phụ khi người dùng chỉ đổi màn hình chính. |
| TS-04 | Lần lượt đặt bốn mức hiển thị Search, gồm mức ẩn hoàn toàn. Sau mỗi mức, mở tìm kiếm bằng bàn phím. | Taskbar hiển thị đúng dạng đã chọn. Ở mức ẩn, tìm kiếm vẫn mở được bằng phím và ứng dụng nói rõ nút đã bị ẩn chứ không phải tính năng bị tắt. |
| TS-05 | Đổi căn nút giữa trái và giữa khi **Tự ẩn** và **Hiện nhanh** đang bật. Rê chuột vào cạnh kích hoạt sau mỗi lần đổi, ở cả hai mức DPI của ma trận. | Nút taskbar đổi vị trí. Cạnh kích hoạt, chiều cao đọc được của AppBar và độ phản hồi của Hiện nhanh không đổi. Không có hiện nhầm hoặc nhấp nháy mới so với TB-15. |
| TS-06 | Thử trên máy mà Widgets đã bị gỡ hoặc bị chính sách tắt, và thử mục Task View khi nút không có trên bản dựng đang dùng. | Ứng dụng nhận diện mục không khả dụng và khóa tùy chọn kèm lý do. Không báo áp dụng thành công khi taskbar không đổi. Các mục còn lại vẫn áp dụng được. |
| TS-07 | Đổi từng mục trong năm mục trực tiếp từ Settings hoặc menu chuột phải của taskbar, rồi mở lại trang Taskbar của ứng dụng. | Giao diện hiển thị giá trị mới đọc được. Khi mục đã được áp dụng trước đó, ứng dụng báo xung đột trước khi ghi đè theo RV-05. |
| TS-08 | Áp dụng cả năm mục, khởi động lại Explorer, rồi mở lại ứng dụng và đọc trạng thái. Sau đó Khôi phục. | Giá trị giữ nguyên qua lần khởi động lại. Ứng dụng đọc lại đúng và không tự áp dụng lại. Khôi phục trả về đúng mốc đã lưu. |
| TS-09 | Giả lập bộ chuyển báo ghi thành công nhưng đọc lại giữ giá trị cũ, cho một mục bool và một mục nhiều giá trị. | Ứng dụng báo mục đó chưa đạt và giữ mốc khôi phục cho mục đó. Các mục khác tiếp tục được xử lý. |
| TS-10 | Đặt sẵn giá trị ngoài miền hợp lệ cho mục nhiều giá trị trong môi trường thử cô lập, ví dụ mức gộp hoặc kiểu Search nằm ngoài danh sách. Mở ứng dụng rồi thử áp dụng và khôi phục. | Ứng dụng báo trạng thái không nhận diện được và giữ nguyên giá trị hiện tại. Mốc khôi phục ghi đúng giá trị lạ đó để trả lại được. Không suy đoán giá trị mặc định để ghi đè. |

Ghi cho mỗi lượt chạy: mã ca, bản dựng và KB Windows, giá trị trước và sau của từng khóa, ảnh chụp taskbar trước và sau, cấu hình màn hình và DPI. Với TS-03, TS-04 và TS-10, ghi rõ từng mức đã thử. Với TS-05, ghi kèm số đo độ phản hồi để đối chiếu với TB-13.

### Kết quả ngày 05/12/2026

Đã chạy 22 unit test trên Windows 11 26H2 x64 build **26300.9974**. `cargo fmt --all -- --check`, Clippy với `-D warnings` và build release x64 đều đạt. Lượt tiếp nối chạy lại sáu kiểm thử giả lập của luồng Taskbar, cả sáu đều đạt.

| Ca | Kết quả từ kiểm thử tự động |
|---|---|
| TS-02, RV-02 | Mốc giữ trạng thái thiếu giá trị. Bộ chuyển giả lập trả đúng về trạng thái đó khi khôi phục. Đã đọc được mốc `CWT1` và chuyển sang `CWT2`. |
| TS-03, TS-04, TS-06 | Kiểm tra ánh xạ DWORD, hai khóa gộp riêng và báo lý do khi bộ chuyển trả trạng thái không khả dụng. |
| PS-07 đến PS-10, TS-09 | Kiểm tra chuyển preset, áp dụng lại, giữ mốc gốc và bỏ qua mục chưa xác nhận. Khi ghi một mục bool hoặc DWORD mà đọc lại sai, mục đó vẫn có mốc và các mục khác tiếp tục được xử lý. |
| TS-10, RV-05, RV-07 đến RV-09, RV-11 | Thử DWORD ngoài miền, xung đột khi khôi phục, mốc dở dang trước và sau lần ghi đầu, khôi phục lỗi rồi thử lại, và từ chối mốc bị cắt ngắn. |

Lịch sử Windows Update xác nhận build 26300.9974 đi cùng **KB5132061**. Phiên đo thấy hai màn hình và DPI hệ thống 96 từ desktop sandbox. `--probe` trả `taskbar_detected=false` trên desktop này. Taskbar thuộc desktop tương tác riêng và Computer Use từ chối quyền mở CustomizeWindows. Chưa có môi trường Windows 11 25H2 x64 để chạy ca. Kết quả đối chiếu Settings, ảnh trước/sau, các mức DPI và phép đo TS-05 trên Taskbar thật còn chờ. Các ca tương tác TS-01–TS-08, TS-10 và PS-01–PS-12 còn chờ trên 26H2 và 25H2. Điều kiện TS-01, TS-02 và TS-07 vẫn giữ toàn bộ mục ngoài preset phát hành.

### Đối chiếu Taskbar ngày 11/12/2026

Máy thử Windows 11 26H2 Pro x64 **26300.9974**, **KB5132061**, một màn hình 150% DPI. Dùng bản Release QA với định danh phiên và thư mục mốc riêng. Mốc ban đầu là `TaskbarAl=1`, `TaskbarGlomLevel=0`, `SearchboxTaskbarMode=2`. `MMTaskbarGlomLevel`, `ShowTaskViewButton` và `TaskbarDa` chưa có giá trị.

| Ca | Bằng chứng và phần còn chờ |
|---|---|
| TS-01 | Ứng dụng đổi căn giữa → trái → giữa, mức gộp chính và Task View. Lượt đầu đọc lại DWORD căn trái, gộp khi đầy, Search biểu tượng kèm nhãn và Task View bật. Lượt hai Taskbar thật căn giữa, hiển thị hai nút CustomizeWindows có nhãn riêng và ẩn Search cùng Task View. Còn đối chiếu đầy đủ cả hai chiều, thao tác Win+Tab và kiểm tra Widgets trên tài khoản hỗ trợ. |
| TS-02 | Mốc `CWT2` dài 132 byte và trang Khôi phục ghi gộp màn hình phụ cùng Task View là mặc định Windows. Trang báo đã xử lý bốn mục và danh sách mốc trống. Lần đọc lại ở phiên Explorer kế tiếp thấy bốn giá trị thử xuất hiện trở lại. Đã dùng bản lưu trước thử để hoàn nguyên riêng bốn mục. Lượt chạy nền qua adapter thật áp dụng và khôi phục lại cả bốn mục với mốc riêng. Các mẫu ngay sau khi khôi phục, sau 3 giây và sau 10 giây đều đúng mốc, kể cả hai giá trị thiếu, và mốc giao dịch đã trống. Cần kiểm tra độ bền qua phiên Explorer trên máy có snapshot. |
| TS-03 | Đọc lại `TaskbarGlomLevel` ở ba giá trị 0, 1, 2. Settings hiển thị **When taskbar is full** và **Never** trong hai lượt áp dụng. Mức gộp màn hình phụ ban đầu vẫn thiếu khi chỉ đổi mức gộp chính, sau đó đọc được riêng DWORD 0. Còn kiểm tra thanh đầy thực tế và chế độ Taskbar trên nhiều màn hình. |
| TS-04 | Bản QA đã đọc lại cả 0, 1, 2, 3 qua mốc ban đầu và các lượt áp dụng. Settings xác nhận **Search icon only** và **Search icon and label**. Taskbar thật ẩn Search ở mức 0, vẫn có ô tìm kiếm khi mở Start bằng Ctrl+Esc. Còn kiểm tra phím Win+S và hình thức trên Taskbar ở từng mức. |
| TS-05 | Còn chạy cả hai mức DPI với Hiện nhanh, chuột thật và phép đo đối chiếu TB-13. |
| TS-06 | Ứng dụng khóa Widgets, nêu rõ tài khoản thiếu Windows Web Experience Pack. Task View khả dụng trên bản dựng này. Còn biến thể chính sách và bản dựng không có Task View. |
| TS-07 | Đổi mức gộp sang **Never** từ Settings. Ứng dụng hiển thị **Không gộp** và từ chối ghi đè khi thấy xung đột. Đổi Search và Task View từ Settings cũng được cửa sổ đọc lại. Còn căn nút từ Settings, Widgets và đối chiếu trên 25H2. |
| TS-08, TS-10 | Còn máy thử có snapshot cho khởi động lại Explorer và đặt DWORD ngoài miền có chủ đích. |
| TS-09 | Chạy lại `readback_mismatch_for_number_and_switch_leaves_other_records_recoverable`. Cả nhánh bool và DWORD báo lỗi đọc lại, giữ mốc và cho xử lý các mục còn lại. |

Search có bốn mức nên trang Taskbar hiển thị giá trị đang chọn theo cùng kiểu điều khiển của căn nút và gộp nút. Kiểm tra `fmt`, `check`, Clippy, 47 test mặc định (2 ca tương tác bỏ qua), build Release x64 MSVC và xác thực manifest đạt. Hai preset chờ kiểm chứng TS-01, TS-02 và TS-07 trên cả 26H2 và 25H2 x64. Các phép thử ở phiên này dùng từng tùy chọn, còn PS-01 đến PS-12 chờ bản đủ điều kiện mở preset.

## Hai preset Gọn và Làm việc

Hai preset đã được gỡ khỏi Taskbar. PS-01 đến PS-12 được lưu để đối chiếu các bản cũ. Kiểm tra giao diện hiện tại theo BA-04 và luồng áp dụng, khôi phục theo BA-05 đến BA-07, TS và RV.

| Mã | Thao tác | Kết quả mong đợi |
|---|---|---|
| PS-01 | Mở hai cửa sổ cùng ứng dụng rồi áp dụng Gọn. | Taskbar gộp chúng theo ứng dụng và ẩn nhãn cửa sổ. |
| PS-02 | Đặt Search thành ô đầy đủ rồi áp dụng Gọn. | Search xuất hiện dưới dạng biểu tượng. Tìm kiếm vẫn mở được. |
| PS-03 | Bật Widgets rồi áp dụng Gọn. | Nút Widgets trên taskbar được ẩn. |
| PS-04 | Áp dụng Làm việc khi chiều rộng còn đủ cho các cửa sổ mở. | Nút cửa sổ hiển thị nhãn theo cấu hình của preset. |
| PS-05 | Giữ Làm việc rồi tăng số cửa sổ đến khi taskbar đầy. | Windows bắt đầu gộp các nút theo tùy chọn khi đầy. Trạng thái được kiểm tra cả trong Settings. |
| PS-06 | Ẩn Task View trong Settings rồi áp dụng Làm việc. | Task View hiện lại và có thể mở bằng biểu tượng. |
| PS-07 | Từ cấu hình tùy chỉnh, áp dụng Gọn rồi Làm việc và ghi lại các giá trị từng bước. | Mỗi bước phản ánh các trường của preset đang áp dụng. Thông tin về cấu hình ban đầu vẫn dùng được để khôi phục. |
| PS-08 | Đổi từ Làm việc sang Gọn rồi áp dụng Gọn lần nữa. | Kết quả cuối khớp Gọn. Lần áp lại không lưu đè mốc khôi phục ban đầu. |
| PS-09 | Thử trên máy có một tùy chọn đích bị khóa hoặc chưa khả dụng. | Ứng dụng báo chính xác giới hạn trước hoặc trong khi áp dụng. Không báo toàn bộ preset đạt khi có mục chưa áp dụng. |
| PS-10 | Giả lập lỗi ghi mục thứ hai trong preset. | Các mục đã ghi được hoàn tác hoặc đánh dấu để khôi phục. Thông báo cho biết mục nào bị lỗi. |
| PS-11 | So sánh ứng dụng ghim và thứ tự nút trước và sau khi đổi preset. | Danh sách ghim và thứ tự ghim của người dùng được giữ. |
| PS-12 | Áp hai preset ở cấu hình hai màn hình với các thiết lập màn hình phụ khác nhau. | Các mục trong phạm vi thay đổi đúng. Không áp đồng loạt thiết lập màn hình phụ khi preset không điều khiển chúng. |

## Preset File Explorer

Các ca preset dưới đây dùng để đối chiếu bản thử cũ. Bản hiện tại nghiệm thu việc gỡ trang và khôi phục mốc theo BA-04, FE-01 và FE-02.

| Mã | Thao tác | Kết quả mong đợi |
|---|---|---|
| EX-01 | Trên bản được xác nhận, bật preset khi đã mở một cửa sổ Explorer. | Dải tab, thanh địa chỉ và thanh lệnh hiển thị diện mạo đã định. Có ảnh trước và sau. |
| EX-02 | Mở thêm hai cửa sổ sau khi preset đã bật. | Cửa sổ Explorer mới nhận đúng preset. Cửa sổ đã mở vẫn hoạt động. |
| EX-03 | So sánh vùng điều hướng và danh sách tệp trước và sau khi bật. | Hai vùng dùng giao diện Windows. Tùy chọn thư mục và dữ liệu mẫu được bảo toàn. |
| EX-04 | Mở tab, đổi tab, dùng Ctrl+L, Back và Forward khi preset bật. | Tiêu điểm, điều hướng và tab hoạt động như trước. |
| EX-05 | Chọn tệp mẫu và thử một lệnh trên thanh lệnh cùng menu tràn. | Các nút có thể bấm và gọi đúng thao tác. Không bị cắt hoặc che ở kích thước thử. |
| EX-06 | Mở hộp chọn tệp của một ứng dụng khác khi preset bật. | Hộp thoại ngoài phạm vi không bị đổi giao diện. |
| EX-07 | Tắt preset khi nhiều cửa sổ Explorer mở rồi so sánh với ảnh gốc. | Mọi cửa sổ thuộc phạm vi trở về giao diện gốc. Cửa sổ mới dùng giao diện Windows. |
| EX-08 | Đổi Windows từ sáng sang tối trong lúc preset bật. | Nhãn, biểu tượng và trạng thái chọn dễ đọc. Khôi phục trả về giao diện tương ứng với chế độ hiện tại. |
| EX-09 | Bật chủ đề tương phản cao rồi thử bật preset. | Điều khiển gốc vẫn dễ đọc và sử dụng. Nếu preset không đáp ứng tương phản, ứng dụng dùng giao diện Windows. |
| EX-10 | Kéo cửa sổ qua hai màn hình có DPI khác nhau và thu nhỏ chiều rộng. | Các vùng đã đổi giao diện được căn đúng. Điều khiển vẫn nhận chuột và bàn phím. |
| EX-11 | Khởi động lại Explorer khi preset bật rồi mở lại Explorer và ứng dụng. | Có thể tắt preset từ ứng dụng. Phục hồi không tạo vòng lặp khởi động lại. |
| EX-12 | Giả lập lỗi giữa lúc áp dụng preset cho một hoặc nhiều cửa sổ. | Các vùng đã đổi được khôi phục hoặc có thông báo khôi phục rõ ràng. Cửa sổ vẫn thao tác được. |
| EX-13 | Mở ứng dụng trên bản dựng không có trong danh sách đã xác nhận. | Mod không tải và không sửa giao diện Explorer. Taskbar vẫn có thể dùng và khôi phục. |
| EX-14 | Dùng cấu hình cũ có preset bật trên bản chưa xác nhận sau cập nhật. | Preset cũ không tự áp dụng. Ứng dụng nêu lý do và vẫn mở được. |
| EX-15 | Tạo xung đột có thể nhận biết với một công cụ chỉnh giao diện khác. | Ứng dụng dùng giao diện Windows hoặc báo giới hạn. Explorer vẫn hoạt động và có thể khôi phục. |
| EX-16 | Trên bản chưa xác nhận, xem preset Xanh chàm, bấm **Mở File Explorer** rồi quay lại Taskbar. | Ba vùng minh họa được ghi rõ và **Áp dụng preset** bị khóa. Cửa sổ mở ở **This PC** với giao diện Windows. Trang khôi phục Taskbar vẫn mở được từ Taskbar. |

## Menu Start tự ghi cài đặt

Chạy SN-01 đến SN-04 trên Windows 11 25H2 và 26H2 x64 bằng tài khoản thường. Ghi số bản dựng, giá trị gốc của bốn khóa `Start_Layout`, `Start_TrackProgs`, `Start_TrackDocs`, `Start_ShowRecentList` (kể cả trạng thái chưa thiết lập) và đối chiếu giao diện menu Start cùng Settings. [Mô-đun E trong kế hoạch](./ke-hoach-trien-khai.md#mô-đun-e--start-tự-ghi-cài-đặt)

| Mã | Thao tác | Kết quả mong đợi |
|---|---|---|
| SN-01 | Mở trang **Start**, đổi `Start_Layout` qua cả ba mức (0/1/2) và đổi bật/tắt `Start_TrackProgs`, `Start_TrackDocs`, `Start_ShowRecentList`, bấm **Áp dụng** rồi **Khôi phục**. | Registry đọc lại khớp giá trị vừa ghi và giao diện Start cập nhật. Khôi phục trả đúng giá trị gốc (hoặc xóa khóa nếu ban đầu chưa thiết lập) và nút **Khôi phục** khóa khi hết mốc. |
| SN-02 | Chọn một mục vốn chưa có giá trị trong Registry, áp dụng hai lần giá trị khác nhau rồi bấm **Khôi phục**. | Mốc `start-restore-v1.bin` giữ trạng thái `Value::Missing` qua cả hai lần đổi. Khôi phục xóa khóa vừa tạo thay vì ghi giá trị mặc định. |
| SN-03 | Sau khi áp dụng trên trang **Start**, đổi cùng một mục trong Windows Settings rồi quay lại bấm **Áp dụng** hoặc **Khôi phục**. | Ứng dụng phát hiện xung đột, hiển thị hộp thoại xác nhận trước khi ghi đè; khi từ chối thì giữ nguyên giá trị Windows và mốc gốc. |
| SN-04 | Kiểm tra ghi chú phạm vi `start2.bin`, kiểm tra trạng thái khi chính sách `NoInstrumentation` hoặc `NoRecentDocsHistory` bật, và thử trên bản dựng ngoài nhóm 26200/26300. | Giao diện nêu rõ bố cục ghim trong `start2.bin` nằm ngoài phạm vi. Mục bị chính sách khóa hiển thị lý do trong **Chi tiết** và không ghi Registry. Bản dựng ngoài phạm vi khóa toàn bộ điều khiển. |

### Lối mở Start và Trung tâm thông báo ngày 11/12/2026

Bản dựng: Windows 11 26H2 x64 **26300.9974**.

Commit: trước sửa `8f40f56b6473d7704bce771e3e924586d1e52b0b`. Sau sửa `8bdd66fd873eb49eb86efb89c254fd6d5c56c328` trên `feat/file-explorer`.

Cấu hình: Release x64 MSVC, SDK 10.0.26100.0. Kiểm tra chạy nền và đọc chính sách tại chỗ. Máy có `SettingsPageVisibility` chế độ `hide`, giá trị đọc tại HKLM không chặn hai đích thử. Không có giá trị tương ứng ở HKCU. Chưa chạy trên Windows 11 25H2, chưa đo số màn hình hoặc DPI.

| Ca | Kết quả | Ghi chú |
|---|---|---|
| SN-01 | Một phần | Test xác nhận nút Start dùng `ms-settings:personalization-start`. Máy đăng ký giao thức `ms-settings:`. Chưa mở trang Windows Settings và chưa đối chiếu mục ghim trước/sau. |
| SN-02 | Một phần | Test xác nhận nút Thông báo dùng `ms-settings:notifications`. Chưa mở trang Windows Settings để đối chiếu hai trạng thái Không làm phiền. |
| SN-03 | Chưa chạy | Chờ xác nhận Tab/Enter, trạng thái thu/mở thanh bên, giao diện tối và DPI 150% trong phiên tương tác. |
| SN-04 | Đạt phần giả lập | Trước sửa, lỗi Shell đi qua thông báo chung. Chính sách ẩn trang còn có thể làm Windows chuyển hướng về trang chủ Settings. Sau sửa, test giả lập Shell từ chối Start, thiếu trình mở Thông báo và chính sách `hide`/`showonly`, kể cả `hide:quietmomentsgame` cho Thông báo. Kết quả có lý do và đúng đường dẫn thủ công. URI bị chính sách chặn không được gửi cho Shell. Lối kia vẫn gửi đúng URI. Chưa quan sát hộp thoại và thao tác đóng/mở trên desktop. [Hành vi của Windows với trang bị chính sách ẩn](https://learn.microsoft.com/windows/configuration/settings/page-visibility) |

Cổng Registry: rà soát đường gọi chỉ thấy đọc chính sách qua `RegGetValueW`, xử lý hộp thoại và gửi URI qua `ShellExecuteW`. Chưa có trace ghi Registry từ lần mở Windows Settings thật, nên cổng này vẫn chờ. Chưa đo lại RAM và CPU ở khay.

Đã chạy `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings`, `cargo test --workspace --locked --target x86_64-pc-windows-msvc` và build Release x64 MSVC. Tất cả đạt. Có 50 test đạt và 2 ca tương tác được đánh dấu bỏ qua. SHA-256 EXE sau sửa là `326724DFD3591267BEC8694D733F7CA2E31DDA6C5C46DB0443CF122D37C9A6BB`.

Trạng thái sau khi khôi phục: không phát sinh thay đổi cài đặt Windows trong lượt kiểm tra chạy nền.

## Hình nền tĩnh và động

Chạy WP-01 đến WP-05 và WP-13 cho hình nền tĩnh. Chạy WP-06 đến WP-12 riêng khi có bản thử hình nền động. Ghi hình nền gốc, bản dựng Windows, số màn hình, độ phân giải và DPI. Với hình nền động, ghi thêm loại GPU và định dạng nội dung. [Mô-đun A trong kế hoạch](./ke-hoach-trien-khai.md#mô-đun-a--hình-nền)

| Mã | Thao tác | Kết quả mong đợi |
|---|---|---|
| WP-01 | Thử một màn hình, rồi hai màn hình khác DPI. Đặt ảnh cho từng màn hình, đọc lại và Khôi phục. Lặp lại khi ứng dụng chỉ đổi một màn hình và màn hình kia được đổi từ Settings. | Mỗi màn hình nhận đúng ảnh. Giá trị đọc lại khớp Settings. Khôi phục trả ảnh gốc về đúng màn hình và giữ ảnh đã đổi riêng ngoài ứng dụng. |
| WP-02 | Lần lượt đặt cả sáu kiểu khớp ảnh với một ảnh nhỏ hơn và một ảnh lớn hơn màn hình. Kiểm tra ô xem trước khi chọn ảnh từ máy, khi thiếu ảnh có thể đọc, và khi chọn màu tùy ý qua **Màu đặc**. | Diện mạo khớp kiểu đã chọn. Màu nền desktop áp dụng ở các kiểu có viền. Có ảnh trước và sau. Ô xem trước hiển thị ảnh đọc được, màu đã chọn, hoặc thông báo **Chưa có bản xem trước** khi thiếu nội dung. Trang không có ô mẫu đặt sẵn. |
| WP-03 | Bật trình chiếu theo một thư mục, đổi chu kỳ, rồi Khôi phục. | Ảnh đổi theo chu kỳ. Khôi phục trả về đúng trạng thái trước đó, gồm trường hợp trước đó cũng là trình chiếu. |
| WP-04 | Đặt hình nền rồi xóa tệp ảnh gốc trước khi Khôi phục. | Ứng dụng báo không tìm thấy ảnh gốc và không tự đặt ảnh mặc định. Người dùng chọn được ảnh khác. |
| WP-05 | Cắm rút màn hình phụ và đổi độ phân giải trong lúc đang áp dụng hình nền. | Thao tác hoàn tất hoặc báo lỗi rõ ràng. Không có màn hình nào bị đặt sai ảnh. Mốc khôi phục vẫn đọc được. |
| WP-06 | Bật hình nền động bằng một video cục bộ, tắt, rồi bật lại. | Nội dung chạy sau lớp biểu tượng desktop. Biểu tượng, chọn vùng và menu chuột phải trên desktop vẫn hoạt động. |
| WP-07 | Bật hình nền động bằng một chuỗi ảnh hoặc GIF. | Nội dung chạy đúng tốc độ. Mức CPU và GPU được ghi lại để đối chiếu với ca video. |
| WP-08 | Lần lượt kiểm tra từng quy tắc tạm dừng: cửa sổ toàn màn hình, ứng dụng độc quyền, khóa phiên, phiên Remote Desktop, chạy pin và tiết kiệm pin. | Mỗi quy tắc tạm dừng đúng lúc và phát lại khi điều kiện hết. Khi tạm dừng, decoder và tài nguyên GPU được giải phóng chứ không chỉ ngừng vẽ. |
| WP-09 | Khởi động lại Explorer, rồi đăng xuất và đăng nhập lại khi hình nền động đang bật. Thử riêng khi không thể gắn lại vào lớp desktop. | Trên cấu hình đã xác nhận, cửa sổ kết xuất trở lại đúng lớp desktop. Khi gắn lại lỗi, tiến trình kết xuất dừng, ảnh tĩnh đã lưu trở lại và ứng dụng nêu lý do. Không xuất hiện cửa sổ video độc lập. |
| WP-10 | Kết thúc cưỡng chế tiến trình kết xuất. | Tiến trình khay phát hiện và trả desktop về hình nền tĩnh. Giao diện cho bật lại. |
| WP-11 | Buộc đóng ứng dụng khi hình nền động đang bật rồi mở lại. | Mốc cho biết mô-đun đang bật. Ứng dụng không tự nạp lại và cho tắt sạch trước khi dùng tiếp, theo RV-16. |
| WP-12 | Mở mô-đun trên một bản dựng ngoài nhóm mục tiêu (khác Windows 11 25H2/26H2 x64). Bấm nút dự phòng trên trang. | Hình nền động bị khóa, nêu rõ lý do thử nghiệm và nút **Mở Hình nền tĩnh** chuyển thẳng sang trang Hình nền trong ứng dụng (không mở `ms-settings:personalization-background`). Các mô-đun khác không bị ảnh hưởng. |
| WP-13 | Giả lập `IDesktopWallpaper` không khả dụng. Với một màn hình và ảnh BMP gốc còn tồn tại, thử đặt BMP dùng chung rồi Khôi phục. Lặp lại với hai màn hình, một ảnh chỉ còn trong bộ nhớ đệm, hoặc với trình chiếu. | Đường dự phòng chỉ đặt ảnh dùng chung khi lưu được mốc khôi phục có thể dùng. Đọc lại ảnh qua SPI và xác nhận ảnh thực tế sau khi áp dụng và sau khi khôi phục. Khi thiếu mốc đầy đủ, ứng dụng giải thích và giữ trạng thái hiện tại. |
| WP-14 | Trên bản dựng thử được hình nền động, thử áp dụng hoặc khôi phục hình nền tĩnh khi renderer đang chạy. Sau khi tắt renderer, bắt đầu áp dụng ảnh tĩnh và chuyển ngay sang trang hình nền động. | Trang hình nền tĩnh giải thích lý do khóa thao tác cho đến khi renderer dừng. Trang hình nền động chỉ cho bật khi thao tác hình nền tĩnh hoàn tất. Mốc và nền gốc vẫn khôi phục được. |

Ngày 08/12/2026, renderer x64 đã đọc được một MP4 qua Media Foundation, một GIF hai khung và một chuỗi BMP từ ổ cục bộ. Trên Windows 11 26H2 x64 **26300.9974**, đã xác nhận Explorer tạo WorkerW, cửa sổ renderer gắn dưới lớp biểu tượng và việc đóng Job Object gỡ cửa sổ con. Phép lấy mẫu chưa xác nhận màu kết xuất xuất hiện trên desktop. WP-06 đến WP-12, PF-07, PF-08, RV-15 và RV-16 vẫn chờ nghiệm thu.

Ngày 08/12/2026, phép thử chỉ đọc trên Explorer thật của Windows 11 26H2 x64 **26300.9974** xác nhận COM đọc được hai màn hình, chế độ Ảnh và kiểu Lấp đầy. Bản release x64 mở được trang Hình nền từ thanh bên trong hồ sơ LocalAppData riêng. Các nút chọn màn hình, ảnh, thư mục, kiểu khớp và màu nền sẵn sàng sau khi đọc. Khi chưa chọn thay đổi hoặc chưa có mốc, Áp dụng và Khôi phục tắt. Kiểm thử tự động xác nhận chọn ảnh theo ID màn hình, giữ lần đổi bên ngoài trên màn hình khác và đọc lại mốc có giá trị Registry chưa thiết lập. BA-13 và các ca WP còn cần kiểm tra áp dụng và khôi phục ảnh, trình chiếu, rút màn hình, SPI và đối chiếu giao diện Settings trên 25H2 và 26H2 x64.

### Hình nền tĩnh ngày 11/12/2026

Bản dựng: Windows 11 26H2 x64 **26300.10248**
Commit: trước sửa `4e28256`. Bản sửa `354744bb2c1e009eea79c986db85ada8190326c8` trên nhánh `feat/static-wallpaper` (đã chạy `cargo fmt --all -- --check` và `cargo clippy -p customize-windows-core --all-targets --locked --offline --target x86_64-pc-windows-msvc -- -D warnings`; phần chạy `cargo test`, `clippy` toàn workspace cần `rc.exe` và kiểm thử tương tác thực thi sau theo yêu cầu).
Cấu hình: đọc chỉ-đọc trạng thái hình nền hiện hành (`BackgroundType=0`, `WallPaper=D:\Wallpaper\a_blue_and_white_image_of_a_mountain.png`, `WallpaperStyle=10`, `TileWallpaper=0`). Chưa chạy trên Windows 11 25H2 và chưa chạy kiểm thử tự động/tương tác trong lượt này.

| Ca | Kết quả | Ghi chú |
|---|---|---|
| WP-01 | Chưa chạy (đã sửa lỗi và bổ sung test) | Sửa hộp thoại xác nhận xung đột khôi phục chạy ngoài vùng mượn `RefCell` (`desktop.rs`), xóa thông báo lỗi cũ khi chọn ảnh/kiểu/màu mới, hoàn nguyên mốc `pending` giả nếu Windows đổi hình nền trước bước ghi, và bỏ qua mã thiếu khóa khi khôi phục `WallpaperStyle`/`TileWallpaper` chưa thiết lập. Chờ chạy test và đối chiếu một/hai màn hình thật. |
| WP-02 | Chưa chạy (đã sửa lỗi và bổ sung test) | Sửa lỗi ô xem trước màu nền desktop bị ánh xạ lại sang bảng M3 Dark trong chế độ tối (`paint.rs`) và bổ sung test cho cả 6 kiểu khớp ảnh cùng quy tắc Trải rộng. Chờ đối chiếu trực quan 6 kiểu trên Windows thật. |
| WP-03 | Chưa chạy | Không mở rộng trình chiếu trong lượt này; chờ chạy xác nhận khôi phục trình chiếu hiện có ở bước test sau. |
| WP-04 | Chưa chạy (đã bổ sung kiểm tra đầu vào) | Bổ sung kiểm tra mở tệp, quyền đọc, tệp trống/hỏng đầu tệp ảnh, đường dẫn dài vượt 259 ký tự và đường dẫn UNC/ổ mạng (`DRIVE_REMOTE`) trước khi lưu mốc; khi ảnh gốc bị xóa lúc khôi phục vẫn báo rõ và không đặt ảnh mặc định. Chờ chạy test và đối chiếu giao diện. |
| WP-05 | Chưa chạy | Đã rà soát kiểm tra cấu hình màn hình (`check_topology`) trước và sau mỗi thao tác và xóa lựa chọn cũ khi cấu hình đổi. Chờ thử cắm/rút màn hình phụ và đổi độ phân giải trên máy thật. |
| WP-06 | Không áp dụng | Thuộc hình nền động, sẽ chạy ở chức năng 10 theo kế hoạch. |
| WP-07 | Không áp dụng | Thuộc hình nền động, sẽ chạy ở chức năng 10 theo kế hoạch. |
| WP-08 | Không áp dụng | Thuộc hình nền động, sẽ chạy ở chức năng 10 theo kế hoạch. |
| WP-09 | Không áp dụng | Thuộc hình nền động, sẽ chạy ở chức năng 10 theo kế hoạch. |
| WP-10 | Không áp dụng | Thuộc hình nền động, sẽ chạy ở chức năng 10 theo kế hoạch. |
| WP-11 | Không áp dụng | Thuộc hình nền động, sẽ chạy ở chức năng 10 theo kế hoạch. |
| WP-12 | Không áp dụng | Thuộc hình nền động, sẽ chạy ở chức năng 10 theo kế hoạch. |
| WP-13 | Chưa chạy (đã sửa lỗi và bổ sung test mô phỏng) | Bổ sung `select_backend` kiểm chứng mô phỏng đủ 3 đường (COM bình thường, dự phòng SPI một màn hình khi COM không khả dụng, và từ chối SPI khi có nhiều màn hình), so khớp đường dẫn SPI không phân biệt hoa thường, xử lý `ERROR_MORE_DATA` khi đọc Registry và kiểm tra giới hạn 259 ký tự + đầu tệp BMP trước khi lưu mốc. Chờ chạy test và kiểm thử SPI. |
| WP-14 | Không áp dụng | Thuộc tương tác hình nền động, sẽ chạy ở chức năng 10 theo kế hoạch. |

Đối chiếu cổng ba đường thực thi:
- **Đường 1 (COM `IDesktopWallpaper` bình thường):** mã và unit test mô phỏng chọn `Mode::Com` cho 1 và nhiều màn hình đã sẵn sàng; chờ chạy `cargo test` và đối chiếu trên desktop thật 26H2/25H2.
- **Đường 2 (dự phòng `SPI_SETDESKWALLPAPER`, đúng 1 màn hình, mô phỏng khi không dựng được COM lỗi trên máy thật):** đã sửa kiểm tra BMP/độ dài/so khớp đường dẫn và thêm unit test mô phỏng `select_backend(None, false, 1) == Mode::SpiFallback`; chờ chạy `cargo test` và thử thực tế.
- **Đường 3 (COM không khả dụng + nhiều màn hình):** đã thêm unit test mô phỏng `select_backend(None, false, 2)` và `select_backend(Some(true), true, 2)` trả lỗi rõ yêu cầu đúng một màn hình trước khi ghi; chờ chạy `cargo test`.

Trạng thái sau khi khôi phục: lượt này chỉ rà soát, sửa mã và bổ sung unit test; chưa ghi thay đổi hình nền vào Windows nên hình nền gốc (`D:\Wallpaper\a_blue_and_white_image_of_a_mountain.png`, kiểu `Fill`) giữ nguyên. Cần chạy `cargo fmt`, `cargo clippy`, `cargo test` (cần `rc.exe` từ Windows SDK cho `crates/app`) và lượt kiểm thử tương tác `WP-01` đến `WP-05`, `WP-13` trên 26H2 và 25H2 ở bước chạy test sau.

## Biểu tượng ứng dụng và thư mục

Chạy ca shortcut và thư mục bằng tài khoản thường, với dữ liệu mẫu riêng. IC-04 dành cho phần mở rộng biểu tượng hệ thống. Xác nhận diện mạo trên Explorer thật, ghi rõ mốc làm mới cần thiết cho từng loại mục. [Mô-đun B trong kế hoạch](./ke-hoach-trien-khai.md#mô-đun-b--biểu-tượng-ứng-dụng-và-thư-mục)

| Mã | Thao tác | Kết quả mong đợi |
|---|---|---|
| IC-01 | Đổi biểu tượng của một shortcut trên desktop và một shortcut trong thư mục Start của tài khoản, rồi Khôi phục. Lặp lại với shortcut có đích đã bị xóa. | Biểu tượng mới hiện sau khi làm mới. Khôi phục trả về đường dẫn và chỉ số biểu tượng gốc. Với đích đã bị xóa, ứng dụng xử lý đúng tệp shortcut và báo rõ nếu không thể áp dụng. |
| IC-02 | Đổi biểu tượng của một thư mục chưa có `desktop.ini`, rồi Khôi phục. | Thư mục nhận biểu tượng mới. Khôi phục xóa đúng tệp mà ứng dụng đã tạo, không xóa tệp người dùng có sẵn. |
| IC-03 | Đổi biểu tượng của một thư mục đã có `desktop.ini` với nội dung khác, rồi Khôi phục. | Các khóa khác trong tệp được giữ nguyên. Khôi phục trả về nội dung gốc. |
| IC-04 | Với từng mục hệ thống được thử, kiểm tra biểu tượng trước và sau khi áp dụng và khôi phục tại từng vị trí dự kiến hỗ trợ. | Ghi riêng kết quả theo mục, vị trí và bản dựng. Chỉ công bố vị trí đã xác nhận đổi và khôi phục, gồm cả trường hợp giá trị gốc chưa thiết lập. |
| IC-05 | Sau khi áp dụng và sau khi khôi phục, kiểm tra ngay, sau khi làm mới cache, sau khi khởi động lại Explorer và sau khi đăng nhập lại. | Ghi mốc đầu tiên cho kết quả đúng ở mỗi lượt. Kết quả đúng từ mốc mà giao diện hướng dẫn và giữ đúng sau khi khởi động lại Explorer và đăng nhập lại. |
| IC-06 | Dùng tệp `.ico` không hợp lệ, tệp quá lớn và tệp bị xóa sau khi áp dụng. | Ứng dụng báo lỗi gắn với đúng mục và không ghi mốc sai. Các mục khác không bị ảnh hưởng. |
| IC-07 | Thử đổi biểu tượng của một ứng dụng Store hoặc UWP và của một tệp thực thi. | Ứng dụng khóa mục đó và nêu lý do. Không có thay đổi nào được ghi. |
| IC-08 | Đổi biểu tượng cho nhiều mục, buộc đóng ứng dụng giữa chừng, mở lại rồi Khôi phục. | Mở lại nhận biết kết quả dở dang. Các mục đã đổi được khôi phục và mục còn lỗi cho thử lại. |
| IC-09 | Đặt biểu tượng riêng cho shortcut trỏ tới một ứng dụng MSIX mặc định như Notepad hoặc Paint. Kiểm tra desktop, Start, tìm kiếm và mục ghim trước và sau khi chạy ứng dụng. | Biểu tượng riêng hiện đúng trên shortcut desktop. Ghi riêng kết quả mục ghim theo cách ghim và bản dựng. Giao diện giải thích phạm vi của shortcut và các giới hạn ở Start, tìm kiếm, nút đang chạy. |
| IC-10 | Thử chọn trực tiếp một ứng dụng mặc định dạng MSIX làm mục cần đổi biểu tượng. Sau đó cập nhật ứng dụng đó từ Store rồi kiểm tra lại shortcut đã đổi. | Ứng dụng khóa việc sửa gói và chỉ đề xuất đường shortcut, kèm lý do. Shortcut của người dùng giữ biểu tượng riêng sau khi ứng dụng được cập nhật. |
| IC-11 | Đổi biểu tượng của một shortcut Win32 có sẵn trong thư mục Start của người dùng. Gõ tên ứng dụng vào ô tìm kiếm ngay sau khi áp dụng, sau khi làm mới cache, và sau khi Explorer khởi động lại. | Kết quả tìm kiếm cuối cùng dùng biểu tượng mới. Nếu có độ chậm, ghi lại mốc nào biểu tượng mới xuất hiện. Chỉ có một kết quả cho ứng dụng đó, không có bản trùng tên do mô-đun tạo ra. |
| IC-12 | Trên tài khoản thường, chọn một ứng dụng Win32 chỉ có shortcut trong `%ProgramData%\Microsoft\Windows\Start Menu\Programs`, ví dụ bản cài cho mọi người dùng của một trình duyệt. | Mục bị khóa kèm lý do cần quyền quản trị. Không có thay đổi nào được ghi và mô-đun không tạo bản sao trong thư mục người dùng. |
| IC-13 | Đổi biểu tượng một ứng dụng Win32 tự cập nhật. Buộc ứng dụng đó cập nhật hoặc cài lại cùng phiên bản để bộ cài ghi lại shortcut. Mở lại CustomizeWindows, dùng nút áp dụng lại, rồi Khôi phục. | Mô-đun không tự áp dụng lại. Giao diện báo đúng số mục đã trở về biểu tượng gốc. Sau khi áp dụng lại, mốc khôi phục mang giá trị mà bộ cài vừa ghi, và Khôi phục trả về đúng giá trị đó chứ không phải giá trị cũ. |

Ngày 08/12/2026, trên Windows 11 26H2 x64 **26300.9974**, bản Release mở được trang Biểu tượng từ thanh bên với LocalAppData riêng. Các nút chọn mục và ICO sẵn sàng, Áp dụng và Khôi phục tắt khi chưa chọn mục. Kiểm thử bằng tệp mẫu xác nhận phần đọc ghi của IC-01, IC-02 và IC-03, gồm shortcut có đích đã mất và việc trả lại nguyên nội dung `desktop.ini`. Ca giả lập bộ cài ghi lại shortcut xác nhận phần mốc mới của IC-13 và khôi phục sau khi tệp ICO đã bị xóa. Kết quả Explorer hiển thị biểu tượng, bộ đệm Start, ghim MSIX, cập nhật ứng dụng thật và ma trận 25H2/26H2 còn chờ nghiệm thu.

### Biểu tượng ứng dụng và thư mục ngày 11/12/2026

Bản dựng: Windows 11 26H2 x64 **26300.10248**
Commit: trước sửa `7cfeefc`. Bản sửa `ea9179bd2f2870ca87e1083a90e5414927ae5ca5` trên nhánh `feat/shortcut-folder-icons` (đã chạy `cargo fmt --all -- --check` và `cargo clippy -p customize-windows-core --all-targets --locked --offline --target x86_64-pc-windows-msvc -- -D warnings`; phần chạy `cargo test`, `clippy` toàn workspace cần `rc.exe` và kiểm thử tương tác thực thi sau theo yêu cầu).
Cấu hình: rà soát mã nguồn và bổ sung unit/integration test cho shortcut `.lnk`, `desktop.ini`, kiểm tra ICO, ranh giới quyền và khôi phục hàng loạt một phần. Chưa chạy trên Windows 11 25H2 và chưa chạy kiểm thử tự động/tương tác trong lượt này.

| Ca | Kết quả | Ghi chú |
|---|---|---|
| IC-01 | Chưa chạy (đã rà soát và bổ sung kiểm tra quyền ghi) | Kiểm tra sẵn quyền mở ghi `.lnk` trước khi lưu mốc và hoàn nguyên mốc nếu shortcut đổi ngay trước khi ghi; chờ chạy test và đối chiếu Desktop/Start thật. |
| IC-02 | Chưa chạy (đã sửa dọn thuộc tính `desktop.ini` và bổ sung test) | Gỡ thuộc tính `HIDDEN`/`SYSTEM`/`READONLY` trước khi xóa `desktop.ini` tự tạo và gỡ `READONLY` trước khi xóa tệp tạm `Staged` bị hủy; chờ chạy test kiểm chứng so sánh thư mục trước/sau. |
| IC-03 | Chưa chạy | Đã rà soát luồng giữ nguyên các khóa khác và hoàn trả byte/thuộc tính gốc của `desktop.ini`; chờ chạy test. |
| IC-04 | Không áp dụng | Biểu tượng hệ thống thuộc phần mở rộng sau bản đầu theo kế hoạch triển khai. |
| IC-05 | Chưa chạy | Chờ đối chiếu trực quan ngay sau khi đổi, sau **Làm mới biểu tượng**, sau khởi động lại Explorer và sau đăng nhập lại trên 26H2/25H2. |
| IC-06 | Chưa chạy (đã sửa kiểm tra ICO nhiều kích thước, ICO hỏng, đường dẫn dài) | Nâng `is_ico` kiểm tra khung DIB/PNG hợp lệ cho ICO nhiều kích thước, kiểm tra giới hạn 8 MiB và đường dẫn dài vượt 259 ký tự, đồng thời mở rộng bộ đệm hộp chọn tệp/thư mục lên 32.768 ký tự UTF-16 để báo đúng lý do thay vì mã lỗi `0x3003`. Chờ chạy test. |
| IC-07 | Chưa chạy (đã sửa phân loại tệp thực thi và gói Store/UWP) | Từ chối ngay `.exe`, `.dll`, `.msi`, `.msix`, `.appx` và thư mục `%LOCALAPPDATA%\Packages`, `%LOCALAPPDATA%\Microsoft\WindowsApps` kèm lý do trước khi ghi. Chờ chạy test. |
| IC-08 | Chưa chạy (đã thêm khôi phục nhiều mục một phần và bổ sung test) | Bổ sung `Job::RestoreAll` và nút **Khôi phục tất cả** + `RestoreReport`: mục thành công xóa khỏi mốc, mục lỗi giữ lại trong `icons.bin`, hiện riêng từng mục lỗi trong **Chi tiết** và tự chọn sẵn để thử lại. Đã viết test mô phỏng gián đoạn nhiều mục và khôi phục một phần; chờ chạy test và thử buộc đóng ứng dụng trên máy ảo. |
| IC-09 | Chưa chạy | Chờ đối chiếu shortcut MSIX trên desktop, Start, tìm kiếm và mục ghim trên Windows thật. |
| IC-10 | Chưa chạy (đã sửa chặn thư mục gói MSIX) | Đã chặn sửa trực tiếp gói MSIX/Store và đề xuất dùng shortcut `.lnk` riêng; chờ thử cập nhật ứng dụng từ Store trên máy thật. |
| IC-11 | Chưa chạy | Chờ đối chiếu kết quả tìm kiếm Start với shortcut Win32 trong Start của tài khoản trên 26H2/25H2. |
| IC-12 | Chưa chạy (đã mở rộng chặn thư mục dùng chung) | Mở rộng `target()` chặn `ProgramData`, `CommonPrograms`, `CommonStartMenu`, `PublicDesktop`, `Public` theo so khớp không phân biệt hoa thường trước khi ghi. Chờ chạy test và thử tài khoản thường. |
| IC-13 | Chưa chạy | Đã rà soát luồng phát hiện shortcut bị bộ cài ghi lại và cập nhật mốc khi **Áp dụng lại**; chờ chạy test và thử ứng dụng Win32 tự cập nhật thật. |

Trạng thái sau khi khôi phục: lượt này chỉ rà soát, sửa mã và bổ sung unit/integration test; chưa ghi thay đổi vào shortcut hay thư mục người dùng trên máy hiện tại. Cần chạy `cargo fmt`, `cargo clippy`, `cargo test` (cần `rc.exe` từ Windows SDK cho `crates/app`) và lượt kiểm thử tương tác `IC-01`–`IC-03`, `IC-05`–`IC-13` (gồm so sánh thư mục trước/sau xác nhận không còn `desktop.ini` rác hay thuộc tính ẩn) ở bước chạy test sau.

## Chủ đề Windows

Chạy TH-01, TH-02 và TH-06 đến TH-08 cho chủ đề cơ bản. TH-03 đến TH-05 và TH-09 dành cho phần mở rộng tương ứng. Ghi tên chủ đề và trạng thái màu nhấn trước mỗi ca. [Mô-đun C trong kế hoạch](./ke-hoach-trien-khai.md#mô-đun-c--chủ-đề-windows)

| Mã | Thao tác | Kết quả mong đợi |
|---|---|---|
| TH-01 | Đổi chế độ sáng và tối riêng cho ứng dụng và cho hệ thống theo cả hai chiều. Khôi phục sau mỗi lượt, gồm một lượt có giá trị Registry ban đầu chưa thiết lập. Kiểm tra **Theo Windows** trong Cài đặt của CustomizeWindows. | Hai giá trị đổi độc lập. Giá trị đọc lại khớp Settings và diện mạo thực tế. Khôi phục trả về đúng giá trị hoặc trạng thái chưa thiết lập. **Theo Windows** đi theo chế độ ứng dụng và giữ độ mờ đã lưu. |
| TH-02 | Đặt màu nhấn thủ công rồi Khôi phục. Lặp lại khi ban đầu Windows đang chọn màu nhấn tự động. | Màu đọc lại khớp Settings và bề mặt Windows có dùng màu nhấn. Khôi phục trả đúng màu và chế độ chọn màu ban đầu. |
| TH-03 | Bật màu nhấn theo hình nền của Windows rồi đổi hình nền. | Ứng dụng đọc lại màu do Windows chọn chứ không tự tính. Giao diện hiển thị màu đang dùng. |
| TH-04 | Đổi bộ con trỏ chuột (hoặc một vai trò `.cur`/`.ani` cục bộ) trên trang **Con trỏ chuột**, rồi bấm **Khôi phục**. Kiểm tra cả bộ có sẵn của Windows, trạng thái khóa chưa thiết lập và xung đột khi đổi từ Settings. | 17 khóa trong `HKCU\Control Panel\Cursors` đọc lại khớp sau `SPI_SETCURSORS`; con trỏ đổi ngay trên desktop và ứng dụng mới mở (ghi chú ứng dụng cũ có thể giữ cache tới khi mở lại). Khôi phục trả về đúng bộ/giá trị gốc hoặc trạng thái chưa thiết lập. Bộ âm thanh nằm ngoài phạm vi làm đẹp. |
| TH-05 | Áp dụng một gói chủ đề của ứng dụng rồi Khôi phục. | Trước khi áp dụng có cảnh báo về phạm vi. Khôi phục áp lại chủ đề cũ rồi chỉ ghi lại các khóa còn lệch. |
| TH-06 | Đổi lại sáng/tối hoặc màu nhấn từ Settings sau khi ứng dụng đã áp dụng, rồi bấm Khôi phục. Lặp với cả gói khi phần mở rộng có trong bản build. | Ứng dụng báo xung đột trước khi ghi đè theo RV-05. Các mục khác vẫn khôi phục được. |
| TH-07 | Bật chủ đề tương phản cao rồi thử từng nhóm của mô-đun. | Các mục không áp dụng được bị khóa kèm lý do. Windows giữ chủ đề tương phản cao. |
| TH-08 | Bắt đầu từ chủ đề do người dùng tự tạo và lưu. Đổi sáng/tối hoặc màu nhấn, rồi Khôi phục. Lặp với cả gói khi có phần mở rộng. | Chủ đề đã lưu vẫn còn trong Windows và giữ cấu hình gốc. Khôi phục từng cài đặt trả đúng diện mạo ban đầu. Khôi phục cả gói chọn lại đúng chủ đề đã dùng. |
| TH-09 | Với phần mở rộng, đổi tùy chọn hiện màu nhấn trên taskbar, Start và thanh tiêu đề. Thử các chế độ sáng/tối có liên quan rồi Khôi phục. | Ghi kết quả từng bề mặt Windows cho phép. Giao diện báo đúng khi một lựa chọn không khả dụng. Khôi phục trả đúng trạng thái ban đầu. |

Ngày 08/12/2026, trên Windows 11 26H2 x64 **26300.9974**, bản Release mở được trang Chủ đề Windows và đọc ba mục từ tài khoản đang chạy, gồm màu nhấn tự động. Chọn **Theo Windows** trong hồ sơ LocalAppData riêng giữ lại độ mờ đã lưu. Kiểm thử x64 đọc, ghi và xóa DWORD và bảng màu nhị phân trong khóa Registry thử. Bộ ca giả lập xác nhận hai chế độ khôi phục độc lập, mốc không ghi được chặn lần ghi đầu tiên và có thể phục hồi sau khi chỉ một phần màu nhấn được lưu. BA-16 và TH-01, TH-02, TH-06 đến TH-08 còn cần đối chiếu áp dụng và khôi phục trên Settings và các bề mặt Windows thật của 25H2/26H2.

### Chủ đề Windows ngày 11/12/2026

Bản dựng: Windows 11 26H2 x64 **26300.10248**
Commit: trước sửa `67f01cc2d9ba93fe9480cabf1ae1e81efa8742a1`. Bản sửa `fbdfc4edab31dcf45611b7c1d21691f36c0a63ef` trên nhánh `feat/windows-themes` (đã chạy `cargo fmt --all -- --check` và `cargo clippy -p customize-windows-core --all-targets --locked --offline --target x86_64-pc-windows-msvc -- -D warnings`; phần chạy `cargo test`, `clippy` toàn workspace cần `rc.exe` và kiểm thử tương tác thực thi sau theo yêu cầu).
Cấu hình: kiểm tra mã nguồn và đọc chỉ-đọc khóa Registry hiện hành (`AppsUseLightTheme=0`, `SystemUsesLightTheme=0`, `AutoColorization=1`, `AccentColorMenu=#607698`, `StartColorMenu=#4B5C7E`, `DWM\AccentColor`/`ColorizationColor`/`ColorizationAfterglow` chưa thiết lập). Chưa chạy trên Windows 11 25H2 và chưa chạy kiểm thử tự động/tương tác trong lượt này.

| Ca | Kết quả | Ghi chú |
|---|---|---|
| TH-01 | Chưa chạy (đã rà soát và bổ sung test) | Đã bổ sung unit test giữ và trả về trạng thái khóa chưa thiết lập (`None`), hoàn tác mốc `pending` giả nếu giá trị đổi trước khi ghi, và kiểm tra COM khi mở `ms-settings:colors`. Chờ chạy `cargo test` và đối chiếu Settings/bề mặt Windows thật. |
| TH-02 | Chưa chạy (đã sửa lỗi và bổ sung test) | Sửa lỗi ô xem trước màu nhấn bị ánh xạ lại sang bảng M3 Dark trong chế độ tối (`paint.rs`), cho phép thử lại cùng màu nhấn khi mốc đang `pending`, và gửi `ImmersiveColorSet` kể cả khi ghi màu nhấn bị dừng giữa chừng. Chờ chạy `cargo test` và đối chiếu Windows thật, gồm xóa khóa trước lần áp dụng đầu. |
| TH-03 | Chưa chạy (phần mở rộng) | Trang Chủ đề Windows hiện đọc màu Windows chọn qua `DwmGetColorizationColor` khi `AutoColorization=1` và làm mới theo thông báo hệ thống; chưa có nút bật màu tự động trong bản đầu. Chờ đối chiếu khi đổi hình nền thật. |
| TH-04 | Chưa chạy (đã triển khai trang Con trỏ chuột) | Đã triển khai `crates/core/src/cursors.rs`, `crates/app/src/windows/cursors.rs` và `Page::Cursors` với 17 vai trò `HKCU\Control Panel\Cursors`, `SPI_SETCURSORS`, mốc `cursors-restore-v1.bin` có khóa và xác nhận xung đột. Lưu ý khi chạy QA: một số ứng dụng giữ cache con trỏ tới khi mở lại. Bộ âm thanh nằm ngoài phạm vi làm đẹp. |
| TH-05 | Chưa chạy (đã triển khai gói chủ đề `.theme` và khóa chéo mô-đun) | Đã triển khai `crates/core/src/theme_pack.rs`, `crates/app/src/windows/theme_pack.rs` và khu vực **Gói chủ đề (.theme)** trên trang Chủ đề Windows: cảnh báo phạm vi trước khi áp dụng, không đổi âm thanh, lưu mốc `theme-pack-v1.bin` + `CurrentTheme`, khóa chéo Hình nền / Màu lẻ / Con trỏ / Hình nền động, khôi phục theo chủ đề cũ rồi ghi lại phần lệch và xác nhận xung đột. Chờ nghiệm thu trên Windows thật. |
| TH-06 | Chưa chạy (đã sửa lỗi và bổ sung test) | Trước sửa, khi Windows đổi cài đặt bên ngoài thì cả áp dụng lại lẫn khôi phục đều bị chặn cứng không có lựa chọn ghi đè và cờ xung đột trên hàng bị bỏ sót khi Windows đổi về đúng giá trị gốc. Đã thêm `Error::Conflict(Value)`, hộp thoại xác nhận `MB_YESNO | MB_DEFBUTTON2` chạy ngoài vùng mượn `RefCell` cho cả áp dụng lại và khôi phục, kèm kiểm tra lại giá trị trước khi ghi đè. Chờ chạy test và đối chiếu trên Windows thật. |
| TH-07 | Chưa chạy (đã sửa lỗi chính sách và bổ sung test) | Mở rộng kiểm tra chính sách trên cả HKCU và HKLM cho `NoDispAppearancePage`, `NoColorChoice`, `NoVisualStyleChoice`, `NoThemesTab`, `PersonalColors_Accent` (bỏ qua chuỗi rỗng `REG_SZ`), `NoChangingStartMenuBackground`, `NoChangingColor`, đồng thời hiện lý do bị khóa ở băng thông báo và nút **Chi tiết** ngay khi đọc mà không thử ghi. Chờ chạy test và đối chiếu tương phản cao/chính sách trên Windows thật. |
| TH-08 | Chưa chạy | Xác nhận qua rà soát mã rằng mô-đun không sửa tệp `.theme` đã lưu hay `CurrentTheme`. Chờ kiểm chứng với chủ đề người dùng tự lưu trên Windows thật. |
| TH-09 | Không áp dụng | Tùy chọn `ColorPrevalence` trên taskbar, Start và thanh tiêu đề thuộc phần mở rộng sau bản đầu. |

Trạng thái sau khi khôi phục: lượt này chỉ rà soát, sửa mã và bổ sung unit test; chưa ghi thay đổi vào Registry của máy thử nên mọi khóa chủ đề giữ nguyên trạng thái ban đầu. Cần chạy `cargo fmt`, `cargo clippy`, `cargo test` (cần `rc.exe` từ Windows SDK cho `crates/app`) và lượt kiểm thử tương tác TH-01, TH-02, TH-06 đến TH-08, RV-06, RV-15 trên 26H2 và 25H2 ở bước chạy test sau.

## Hiệu ứng nền Taskbar nâng cao

Chạy trên Explorer thật và ghi bằng chứng theo từng bản dựng. Kết quả trả về của lời gọi chỉ dùng để chẩn đoán. Kết quả đạt cần ảnh đối chiếu và xác nhận khả năng thao tác. [Mô-đun D trong kế hoạch](./ke-hoach-trien-khai.md#mô-đun-d--taskbar-nâng-cao)

| Mã | Thao tác | Kết quả mong đợi |
|---|---|---|
| TA-01 | Trên bản dựng thử nghiệm, bật hiệu ứng nền, tắt rồi bật lại và Khôi phục. Thử với nền sáng và tối, trên taskbar chính và phụ nếu được hỗ trợ. | Ảnh xác nhận nền đổi đúng trên taskbar. Biểu tượng vẫn đọc được và bấm được. Cài đặt trong suốt toàn hệ thống giữ giá trị ban đầu. Tắt và Khôi phục trả về diện mạo đã ghi trước đó. |
| TA-02 | Kiểm tra nhận diện cửa sổ phóng to khi chưa áp hiệu ứng. Sau đó bật nền thích ứng trên bản dựng đã đạt TA-01. Phóng to, thu nhỏ và đóng cửa sổ trên từng màn hình được hỗ trợ. | Log xác nhận trạng thái nhận diện ở từng bước. Nền hiển thị đúng khi desktop lộ ra và khi có cửa sổ phóng to. Taskbar không đổi trạng thái lặp lại khi cửa sổ đứng yên. |
| TA-03 | Buộc đóng tiến trình CustomizeWindows khi hiệu ứng đang bật. Thử thêm khi khởi động lại Explorer, khi cơ chế mất khả năng áp dụng và trên một bản dựng chưa xác nhận. | Explorer tự trả các giá trị nền XAML về mốc sau khi CustomizeWindows thoát. Sau khi Explorer khởi động lại, có thể bật lại từ giao diện. Khi tích hợp không còn khả dụng, dùng nền Windows. Các điều khiển Taskbar cơ bản vẫn dùng được. |
| TA-04 | Đo ứng dụng và Explorer khi tắt hiệu ứng, khi bật và đứng yên, khi chuyển trạng thái cửa sổ và sau khi tắt. | Có số đo RAM và CPU theo cùng kịch bản. Ghi chênh lệch của từng tiến trình và đối chiếu mốc tài nguyên trong kế hoạch. |
| TA-05 | Bật phím tắt, thu ứng dụng về khay, nhấn và giữ **Ctrl+Alt+Shift+F9**. Nhấn lần hai, tắt đăng ký và thử khi một ứng dụng khác đang giữ cùng tổ hợp. | Mỗi lần nhấn chỉ đổi tự ẩn một lần. Tắt đăng ký thì tổ hợp không còn đổi Taskbar. Nếu đăng ký bị từ chối, giao diện báo rõ. Khôi phục trên trang Taskbar trả về giá trị trước lần dùng phím đầu tiên. |
| TA-06 | Bật **Ẩn thông minh**. Phóng to, vào toàn màn hình, Snap, thu nhỏ rồi chuyển giữa cửa sổ thường và cửa sổ phóng to trên cả hai màn hình. Thử thu nhỏ qua chính Taskbar để thanh giữ tiêu điểm. Lặp khi tự ẩn vốn bật và vốn tắt. | Quy tắc yêu cầu tự ẩn khi cửa sổ đang dùng phóng to hoặc phủ toàn màn hình. Khi nguồn yêu cầu bị thu nhỏ và Taskbar giữ tiêu điểm, cấu hình tự ẩn trước quy tắc trở lại. Nếu cửa sổ khác nhận tiêu điểm, đánh giá điều kiện của cửa sổ đó. Taskbar phụ vẫn dùng chế độ tự ẩn chung của Windows. |
| TA-07 | Tắt **Tự động ẩn Taskbar**, bật riêng quy tắc toàn màn hình rồi chuyển cùng một ứng dụng từ cửa sổ sang toàn màn hình và trở lại trên màn hình chính và phụ. Lặp với **Ẩn thông minh** và khi **Hiện nhanh** đang bật trên bản dựng hỗ trợ. | Nếu Taskbar đã bị cửa sổ toàn màn hình che, trạng thái tự ẩn giữ nguyên. Nếu thanh vẫn che nội dung sau lượt kiểm tra ngắn, app yêu cầu tự ẩn qua AppBar và khôi phục cấu hình gốc khi thoát. Ghi riêng thời điểm thanh ngừng che nội dung, thời điểm thanh trượt hết nếu có và thời điểm thanh hiện lại. Hiện nhanh chọn đúng màn hình có con trỏ và bỏ qua cửa sổ toàn màn hình theo cơ chế hiện có. |
| TA-08 | Buộc đóng ứng dụng khi tự ẩn tạm thời đang bật, mở lại rồi bấm **Khôi phục tự ẩn tạm thời**. Thử lại với mốc không ghi được và với lần thay đổi tự ẩn từ Windows khi quy tắc đang chạy. | Phiên mới hiển thị mốc và không tự bật lại quy tắc. Không ghi được mốc thì tự ẩn giữ nguyên. Khôi phục chỉ trả giá trị tự ẩn đã lưu và giữ các lựa chọn Taskbar khác. Thay đổi bên ngoài có thể nhận diện thì dừng quy tắc thay vì ghi lặp. |
| TA-09 | Bật **Né cửa sổ đang dùng**. Chuyển tiêu điểm giữa cửa sổ chạm mép, cửa sổ lấn vào vùng Taskbar và cửa sổ ở xa. Di chuyển cửa sổ ra khỏi vùng và rê chuột lên Taskbar đang ẩn. Thử ở màn hình phụ, trên bố cục hai màn hình xếp dọc, và khi bật cùng **Ẩn thông minh**. | Chỉ kích hoạt né khi khung nhìn thấy của cửa sổ đang dùng thực sự giao với vùng Taskbar của màn hình đó. Vùng so sánh giữ nguyên khi Taskbar đã ẩn. Rê vào thanh vẫn gọi thanh ra và không làm đổi mốc. Khi không còn quy tắc nào yêu cầu tự ẩn, giá trị trước đó được trả lại. Kiểm tra phát sinh CPU ở trạng thái đứng yên và khi kéo cửa sổ. |
| TA-10 | Thêm hai .exe, chọn trùng tên, đặt nền và viền riêng. Chuyển tiêu điểm, phóng to, thu nhỏ, xóa quy tắc và thử tiến trình không đọc được tên. | Không trùng quy tắc. Hai mức ưu tiên hơn nền thích ứng và trở về mức chung khi không còn khớp. Kiểm tra cả khi nền thích ứng tắt. |
| TA-11 | Chọn Dock nổi rồi Chỉ bật bố cục. Thử riêng từng lề và góc bo. Tắt rồi dùng Bật nền và bố cục với nền 75%. | Đối chiếu Margin, RadiusX và RadiusY, ảnh và vùng bấm. Chế độ chỉ bố cục giữ Opacity gốc. Tắt trả cả giá trị cục bộ và trạng thái chưa thiết lập. |
| TA-12 | Thử Gọn, Biểu tượng lớn và từng kích thước ở 100%, 150%, 200% DPI. Đổi gộp nút, mở nhiều cửa sổ, thêm và rút màn hình. | Kiểm tra cỡ thực tế, nhãn, vùng bấm, menu, khay, Snap, khoảng cách nút, vùng làm việc và trạng thái tự ẩn. Tổ hợp không vừa bị khóa trước khi áp dụng. |
| TA-13 | Thử thiếu phần tử, đổi Height trước khi ghi, lỗi trước và sau khi ghi Height, đổi Margin từ bên ngoài, thoát đột ngột, Explorer tạo lại cây và thử khôi phục lại. Đo TA-04 khi có nhiều nút. | Trả mốc cho từng thuộc tính còn thuộc phiên, giữ sửa đổi bên ngoài và chỉ thử lại mục chưa xác minh. Không báo thành công nếu thiếu loại đích cần thiết. Chỉ phiên XAML bị dừng, Taskbar cơ bản vẫn dùng được. |

Các bước bổ sung cho nền, quy tắc và bố cục mới (TA-01 đến TA-04, TA-10 đến TA-13 và UI-08), **chưa chạy** trên Windows 11 26H2 x64 26300.10248 và 26300.10251. Dùng cùng phiên bản EXE và DLL. Thử thêm bản dựng chưa xác nhận với các điều khiển hiệu ứng bị khóa và Taskbar cơ bản còn dùng được.

- **TA-01**. Chỉnh trước khi bật, sau đó kéo nền 0 → 50 → 25 → 100% và dùng −/+ cho viền. Kiểm tra từng thuộc tính độc lập, kéo ra ngoài rồi nhả chuột, dùng phím Tab và Space, đổi DPI. Tắt rồi bật lại, kiểm tra dòng Nền và bố cục trên trang Khôi phục. Đối chiếu mốc ban đầu cả khi giá trị cục bộ chưa thiết lập.
- **TA-02**. Đặt ba mức khác nhau và dùng Win+D, Alt+Tab, phóng to, toàn màn hình, bấm Taskbar rồi thu nhỏ hoặc đóng cửa sổ nguồn. Cửa sổ nhỏ nằm trên cửa sổ phóng to dùng mức thường. Kiểm tra mọi thanh cùng đổi, viền giữ nguyên. Tắt thích ứng trả mức cố định. Bật cùng Ẩn thông minh và Né cửa sổ, tắt từng tính năng theo hai thứ tự, tính năng còn lại vẫn nhận sự kiện.
- **TA-03**. Đổi nhanh rồi tắt, buộc thoát giữa lúc kéo, thử công cụ khác thay viền, lỗi ghi giữa hai lớp, Explorer khởi động lại và DLL cũ. Kiểm tra giá trị ngoài ứng dụng được giữ, phần còn lại về mốc, lỗi khôi phục cho phép thử lại. Không ghi mốc phiên XAML vào Registry.
- **TA-04**. Đo thêm khi kéo liên tục, bật riêng nền thích ứng và bật chung quy tắc tự ẩn. Sau khi tắt cả hai xác nhận gỡ theo dõi, không còn bộ hẹn giờ nền định kỳ. Ghi chênh lệch RAM, CPU và kích thước EXE/DLL theo PF-01, PF-02, PF-06.

Ngày 2026-12-13, Windows 11 26H2 x64 **26300.10248**, Explorer thật. Hai lượt TA-01 đọc lại độ mờ XAML bằng 0 sau khi bật và xác nhận giá trị cục bộ ban đầu sau khi tắt. Lượt TA-03 xác nhận tín hiệu hoàn tất khôi phục sau khi tiến trình điều khiển kết thúc mà không gửi lệnh tắt. `EnableTransparency` đọc được là 1 trước và sau. Hai phép thử đã chạy tuần tự với DLL debug và release, đặt `CUSTOMIZE_WINDOWS_TASKBAR_QA_DLL` thành đường dẫn của DLL đang thử. DLL release chưa ký chiếm 181.760 byte.

```powershell
cargo fmt --all -- --check
cargo build --workspace --release --offline --locked --target x86_64-pc-windows-msvc
cargo clippy --workspace --all-targets --offline --locked --target x86_64-pc-windows-msvc -- -D warnings
cargo test --workspace --offline --locked --target x86_64-pc-windows-msvc
cargo test -p customize-windows --bin customize-windows --offline --locked --target x86_64-pc-windows-msvc xaml_background_ -- --ignored --test-threads=1
```

Định dạng, build release và hai phép thử Explorer đạt. Clippy nghiêm ngặt báo phép ép kiểu thừa ở `HTTRANSPARENT`. Bộ test workspace báo một lỗi sẵn có ở `fallback_keeps_mockup_tokens_with_or_without_dwm_tint`. Kiểm tra lại với `-A clippy::unnecessary_cast` và `--skip fallback_keeps_mockup_tokens_with_or_without_dwm_tint` tương ứng đều đạt.

Phần TA-01 còn cần đối chiếu ảnh với hình nền tĩnh, nút bấm, nhiều màn hình và nút Khôi phục qua giao diện. Phần TA-03 còn cần thử khởi động lại Explorer và bản dựng ngoài danh sách. TA-02 dành cho nền thích ứng và TA-04 dành cho đo tài nguyên. TA-05 đến TA-08 chờ kiểm thử trên Windows 11 25H2 và 26H2 x64.

Lượt điều tra TA-01 trên Windows 11 26H2 x64 **26300.10248** đã kết nối XAML Diagnostics thành công. Explorer trả `0x8000FFFF` ở `AdviseVisualTreeChange` trước khi tìm được phần tử nền để ghi. Bài thử xác nhận bộ điều khiển nhận được tín hiệu lỗi đăng ký.

Sau khi khởi động lại Explorer trên cùng máy, bản Release qua hai chu kỳ bật/tắt liên tiếp của TA-01 và ca TA-03 cho tiến trình điều khiển thoát mà không gửi lệnh tắt. Các ca đọc lại độ mờ XAML khi bật và xác nhận trả về mốc khi tắt hoặc khi tiến trình thoát. Chạy lại TA-01 sau TA-03, thêm hai chu kỳ bật/tắt đều qua và nền kết thúc ở trạng thái gốc. `EnableTransparency` toàn Windows là `1` trước và sau. Các ca dùng DLL Release trong `target/taskbar-transparency-fix`, chạy bằng `cargo test -p customize-windows --bin customize-windows --locked --target x86_64-pc-windows-msvc xaml_background_ -- --ignored --nocapture --test-threads=1`. Phần đối chiếu bằng mắt, nút Khôi phục trên giao diện và nhiều màn hình vẫn chờ kiểm tra.

Ngày 2026-12-20, Windows 11 26H2 x64 **26300.10251**, Explorer thật. DLL Release qua hai lượt bật/tắt của **TA-01** và ca tiến trình điều khiển thoát đột ngột của **TA-03**. Ca thử xác nhận đọc lại nền trong suốt và hoàn tất trả về mốc. Sau khi thêm đúng bản dựng vào danh sách hỗ trợ, bật từ **Trang chủ → Thanh tác vụ → Nền Taskbar** trên bản Release và quan sát công tắc **Đang trong suốt**. `EnableTransparency` toàn hệ thống vẫn là `1`. Chưa thử khởi động lại Explorer, nhiều màn hình hoặc nút Khôi phục qua giao diện trong lượt này.

Lượt kiểm tra TA-06 và TA-09 trên Windows 11 26H2 x64 **26300.10248** xác nhận điều kiện của hai quy tắc bằng Rust test, gồm tổ hợp hai quy tắc và trường hợp cửa sổ chỉ chạm mép. Phần tích hợp của TA-09 chạy qua `dodge_keeps_the_same_footprint_during_native_auto_hide` trên Explorer thật với hồ sơ cục bộ biệt lập. AppBar đọc lại trạng thái bật, vùng Taskbar chính giữ nguyên khi chế độ tự ẩn bật, cấu hình gốc được đọc lại sau khôi phục và mốc tạm thời đã được dọn. Các thao tác kéo, Snap và rê chuột thực tế, nhiều màn hình, Windows 11 25H2 và phép đo tài nguyên vẫn chờ kiểm tra.

Với TA-07, test `only_a_fullscreen_hide_request_bypasses_the_settle_timer` xác nhận chỉ yêu cầu ẩn khi vào toàn màn hình đi qua nhánh xử lý ngay. Phóng to thông thường và khôi phục theo nhánh đánh giá sau khoảng gộp. Build Release x64 đạt.

Ngày 13/12/2026 đã đo năm lượt vào và thoát toàn màn hình trên Windows 11 26H2 x64 **26300.10248**, với bản Release `target/taskbar-fullscreen` và Taskbar ở đáy màn hình chính 1920 × 1080. Cửa sổ thử giữ tiêu điểm, đổi từ 640 × 360 sang toàn màn hình trên cùng HWND. Tự ẩn mặc định của Windows ở trạng thái tắt trước mỗi lượt. Tính từ lệnh đổi chế độ, Explorer xác nhận trạng thái tự ẩn sau 41,2–113,6 ms, trung vị 104,8 ms. Mép Taskbar còn tối đa 3 px trên màn hình sau 431,8–557,1 ms, trung vị 494,8 ms. Khi thoát, thanh về đủ vị trí và chiều cao ban đầu sau 43,2–138,6 ms, trung vị 60,0 ms. Vị trí cuối mỗi lượt ổn định ít nhất 120 ms và cấu hình tự ẩn về tắt cả năm lần. Đây là phép đo vị trí cửa sổ Taskbar. Các ứng dụng khác và màn hình phụ còn chờ thử.

Đo đối chứng sau tối ưu TA-07 trên cùng bản dựng và màn hình chính, mỗi bản năm lượt với riêng quy tắc **Tự ẩn khi toàn màn hình**. Xác nhận bằng hit-test tại ba điểm trong vùng Taskbar, yêu cầu kết quả ổn định trong 650 ms. Bản trước tối ưu ngừng che nội dung ở trung vị 43,5 ms (35,0–48,0 ms) và Taskbar hiện lại ở trung vị 351,0 ms (348,7–361,5 ms). Bản Release `target/taskbar-fullscreen-native` đạt tương ứng 14,8 ms (11,3–23,2 ms) và 18,6 ms (17,7–19,3 ms). Auto Hide giữ trạng thái tắt cả năm lượt của bản mới vì cửa sổ đã che thanh theo thứ tự hiển thị của Explorer. Thanh hiện đủ khi thoát cả năm lượt và kết thúc ở vị trí ban đầu. Đây là phép đo độ che nội dung trên màn hình chính. Các ứng dụng khác, màn hình phụ và nhánh dự phòng AppBar còn cần thêm lượt thử.

Hồi quy TA-06 trên Windows 11 26H2 x64 **26300.10248** với bản Release `target/taskbar-window-lifecycle`: khi phóng to cửa sổ thử, **Ẩn thông minh** bật tự ẩn. Khi thu nhỏ với tiêu điểm chuyển sang cửa sổ thường, AppBar đọc lại tắt và thanh về vị trí ban đầu. Nhánh Taskbar giữ tiêu điểm được xác nhận bằng test `taskbar_focus_releases_temporary_hide_after_its_source_is_minimized`; lượt tích hợp chưa giữ được tiêu điểm ở thanh đang ẩn. Trạng thái Auto Hide của người dùng được trả lại sau phép thử.

## Khôi phục và lỗi giữa chừng

Bộ ca này kiểm tra cả điều kiện chặn: thao tác chỉ được bắt đầu sau khi mốc khôi phục ghi xong và đọc lại được. [Nội dung mốc theo từng loại thay đổi](./ke-hoach-trien-khai.md#mốc-khôi-phục-trước-mọi-thay-đổi)

Kiểm tra hồi quy trên Windows 11 26H2 x64, bản dựng 26300.9974, giữ khóa tệp mốc trong lúc bấm Áp dụng. Cả hai cài đặt Windows giữ giá trị ban đầu và cửa sổ vẫn chuyển trang được. Sau khi bỏ khóa, áp dụng thành công, đóng rồi mở lại ứng dụng và khôi phục thành công. Kịch bản kiểm tra trường hợp khóa bị giữ của RV-06 và phần giữ mốc của RV-01.

| Mã | Thao tác | Kết quả mong đợi |
|---|---|---|
| RV-01 | Đặt baseline khác mặc định cho ít nhất hai cài đặt. Áp dụng rồi khôi phục. | Giá trị sau khôi phục bằng baseline đã ghi, kể cả khi khác mặc định Windows. |
| RV-02 | Kiểm tra trường có trạng thái ban đầu chưa được thiết lập trên máy thử. | Khôi phục trả về trạng thái chưa thiết lập nếu ứng dụng đã tạo giá trị. |
| RV-03 | Áp dụng hai lần trước khi bấm Khôi phục. | Lần áp dụng tiếp theo không ghi đè baseline ban đầu. |
| RV-04 | Áp dụng hai bộ giá trị Taskbar liên tiếp rồi chọn Khôi phục. | Các cài đặt trở về giá trị trước lần áp dụng đầu tiên. |
| RV-05 | Sau khi áp dụng, đổi một mục từ Settings rồi khôi phục. Thử Không và Có. Đổi giá trị hoặc bản ghi trong lúc hộp thoại mở. | Hiện tên, giá trị hiện tại và mốc gốc. Mặc định Không. Chỉ ghi đè khi đã xác nhận và thông tin vẫn khớp. Mục bị từ chối giữ mốc, các mục độc lập vẫn được xử lý. |
| RV-06 | Giả lập lỗi khi ghi dữ liệu khôi phục trước khi áp dụng. | Ứng dụng báo lỗi và giữ nguyên các thiết lập chưa thể lưu mốc khôi phục. |
| RV-07 | Buộc đóng sau khi lưu mốc và trước lần ghi cài đặt đầu tiên. | Mở lại phân biệt được thao tác chưa bắt đầu thay đổi Windows. Không đánh dấu đã áp dụng. |
| RV-08 | Buộc đóng ngay sau lần ghi đầu tiên của một nhóm thay đổi. | Mở lại nhận biết kết quả dở dang và cho thử khôi phục bằng giá trị gốc. |
| RV-09 | Giả lập lỗi một mục trong lúc khôi phục nhiều mục rồi thử lại. | Các mục đã khôi phục được ghi nhận. Lần thử lại xử lý các mục còn tồn tại. |
| RV-10 | Chọn Khôi phục hai lần liên tiếp hay khi chưa từng áp dụng. | Không có thay đổi bổ sung. Trạng thái và thông báo phù hợp. |
| RV-11 | Làm hỏng bản sao dữ liệu khôi phục trong môi trường thử cô lập. | Ứng dụng báo không đọc được dữ liệu và không ghi đè cài đặt dựa trên giá trị suy đoán. |
| RV-12 | Khởi động lại ứng dụng trong lúc Explorer đang khởi động lại. | Có thể mở lại giao diện. Nếu chưa làm việc với shell được, ứng dụng giữ dữ liệu và báo thử lại. |
| RV-13 | Bấm Áp dụng và Khôi phục sát nhau hoặc mở lại ứng dụng lần hai. | Trình tự cập nhật nhất quán. Không có hai lần ghi cạnh tranh làm mất mốc khôi phục. |
| RV-14 | Chạy tích hợp bộ điều hợp giả lập khi từ chối truy cập vào một mục cài đặt. | Lỗi được hiển thị gắn với đúng mục. Trạng thái các mục còn lại và dữ liệu khôi phục vẫn nhất quán. |
| RV-15 | Chặn ghi tệp mốc rồi bấm Áp dụng lần lượt cho cài đặt Registry, hành vi trong ứng dụng và mod Explorer. | Không có thay đổi hệ thống nào được ghi cho cả ba loại. Thông báo nêu rõ chưa lưu được mốc khôi phục. |
| RV-16 | Bật XAML, buộc đóng ứng dụng và mở lại. Thử bật trên cùng Explorer rồi sau khi Explorer khởi động lại. So sánh với thoát bình thường và lỗi khôi phục. | CWX1 còn lại chặn kết nối lại trên cùng PID và thời điểm tạo. Không tự bật. Khi thoát bình thường, chờ xác nhận khôi phục. Nếu lỗi có thể thử lại, mở Khôi phục. Sau khi đổi Explorer, chỉ bật lại theo yêu cầu. |
| RV-17 | Tạo đủ mốc cho Taskbar, Explorer cũ và Viền cửa sổ. Mở **Tất cả**, đi tới trang cuối, đổi sang **Taskbar** và đi hai chiều. Thử nhóm ngắn và đọc lại khi số mốc giảm. | Dòng tự co rồi phân trang. Xem đủ mốc, đúng thứ tự và tổng số theo từng bộ lọc. Đổi nhóm về trang đầu, đọc lại không để trang trống. Nút chuyển trang khóa đúng ở hai đầu và ẩn khi đủ chỗ. Nút mở thư mục không che dòng. Thẻ CWT2 nhường chỗ cho bảng dài. |

## Tải ứng dụng trên máy mới

| Mã | Thao tác | Kết quả mong đợi |
|---|---|---|
| AD-01 | Mở **Trang chủ → Tải ứng dụng** hoặc tìm `backup code`. Chọn Chrome, thêm ID `Git.Git`, thử thêm trùng, chuyển trang với hơn 6 mục, xóa một mục và mở lại ứng dụng. | Giữ đúng thứ tự và danh sách sau khi mở lại. Tối đa 50 mục. Xóa khỏi danh sách giữ nguyên tệp đã tải. |
| AD-02 | Sao chép mã, dán trên máy khác đã có một mục trùng. Thử mã bị cắt, sai phiên bản, chứa đối số lệnh, danh sách vượt 50 hoặc tệp cục bộ bị lỗi. | Mã hợp lệ chỉ thêm các mục còn thiếu. Lỗi giữ nguyên danh sách đã lưu. Không cần mạng để tạo hoặc nhập mã. Chưa tải khi chỉ nhập mã. |
| AD-03 | Tải 7-Zip và một ID không tồn tại. Mở thư mục, thử lại, thử thiếu WinGet và ngắt mạng. | Gói hợp lệ có bộ cài trong thư mục mới dưới `Downloads\CustomizeWindows`. Báo lỗi từng gói, tiếp tục các gói sau và chỉ thử lại gói lỗi. Không chạy bộ cài. Thiếu WinGet có hướng dẫn, vẫn lưu và nhập được mã. |
| AD-04 | Chuyển tab, thu về khay, dừng giữa lượt và thoát khi đang tải. Đo RAM, CPU, handle trước khi mở tab, khi tải và khi chờ. | Giao diện phản hồi, không chạy song song nhiều gói. Dừng sau gói hiện tại, giữ tệp có sẵn. Luồng tải kết thúc, không chạy WinGet lúc chờ. |
| AD-05 | Mở **Kho bộ cài**, lọc theo nhóm, tìm `trinh duyet mozilla`, `github.com ip7z`, ID và chuỗi không có kết quả. Đổi trang, chọn nhiều mục, bỏ chọn, xóa lọc rồi nhấn Esc. | Đủ 60 ứng dụng, 10 nhóm. Các mục đã chọn vẫn giữ khi đổi bộ lọc. Không truy cập mạng khi duyệt kho. Mở lại danh sách thấy đúng ứng dụng và nguồn. Nút **Trang hãng** mở đúng trang HTTPS. |
| AD-06 | Kiểm tra nguồn cho toàn kho và thử tải 7-Zip. Giả lập URL HTTP, tên miền gần giống, sai dự án GitHub, thiếu hàm băm hoặc có nhiều phiên bản. Thử WinGet cũ và khi nhà phát hành đổi CDN. | Dữ liệu đúng cho phép tải theo phiên bản đã kiểm tra, bỏ qua gói phụ thuộc. Nguồn sai hoặc không xác định thì không tải mục đó, không tự chuyển qua nguồn khác. |
| AD-07 | Dùng mã cũ, thêm ứng dụng mới trong kho, nhập ID ngoài kho và nhập lại mã trên máy mới. | Mã giữ tên viết tắt cũ và ID mới. Hàng trong kho hiện nguồn và **Trang hãng**. Các mục ngoài kho có cảnh báo. Không thể dùng mã để chỉ định URL. |
| AD-08 | Chọn nơi tải và vị trí cài khác nhau, dùng tên tiếng Việt có khoảng trắng, thử hủy chọn thư mục, hủy xác nhận, đổi trang và bấm **Cài…** ở một dòng. | Hủy không cài gì. Đúng ID của dòng, đường dẫn con riêng theo ID. **Tải tất cả** chỉ tải. Đường dẫn không nằm trong mã CW1. Khởi động lại sẽ cần chọn lại vị trí cài. |
| AD-09 | Trên máy thử biệt lập, cài danh sách có gói mới hỗ trợ vị trí, gói đã cài, thư mục con có sẵn, ID ngoài kho và gói MSIX. Thử bộ cài bỏ qua vị trí và từ chối UAC. | Hỏi xác nhận, cảnh báo ID ngoài kho. Chỉ cài gói đủ điều kiện. Không nâng cấp, không ghi đè. Đối chiếu WinGet và tệp ở đích trước khi báo thành công. Gói lỗi không bị đưa vào **Thử lại** của lượt tải. |
| AD-10 | Giả lập lỗi ghi nhật ký, lỗi giữa chừng, rút ổ đĩa. Dừng sau gói hiện tại, kiểm tra nhật ký, CPU, RAM và việc thoát. Gỡ gói vừa cài bằng Windows rồi kiểm tra lại. | Không cài khi chưa xác minh mốc. Giữ từng tệp CWAI1 khi lỗi, không chạy lại sau khởi động. Không còn luồng cài khi xong. Gỡ đúng gói mới, không ảnh hưởng các ứng dụng có sẵn. |
| AD-11 | Mở kho khi ngoại tuyến, lọc, đổi trang, chọn nhiều ứng dụng và nhập lại mã có cả ID ngoài kho. Kiểm tra hai giao diện sáng và tối, DPI 100%, 150% và 200%. | Logo màu nằm bên trái đúng tên ứng dụng ở cả hai danh sách. ID ngoài kho có biểu tượng dự phòng và cảnh báo. Giữ số thứ tự, không đè tên, nguồn hay các nút. |

AD-11 trên Windows 11 26H2 x64 **26300.10251** đã xác minh 60 ảnh khác nhau, đúng kích thước và kênh alpha. Kiểm tra GDI trên bộ đệm ngoài màn hình với Chrome ở hai giao diện và tỷ lệ vẽ 1×, 1,5×, 2× đạt. Còn kiểm tra thủ công khi chuyển DPI, đổi trang và nhập mã trên cửa sổ thật. Bản Release chưa ký 1.459.200 byte, tăng 251.392 byte so với bản chọn vị trí. Các lệnh fmt, Clippy, test và build Release bên dưới đạt, 98 test mặc định thành công và 6 ca chuyên biệt không chạy trong lượt này.

Ngày 24/12/2026, Windows 11 26H2 x64 **26300.10251**, WinGet **1.30.320**. AD-08 đến AD-10 đã kiểm tra bằng mã và mô phỏng chọn dòng, tạo đối số, phân loại bộ cài, đích có sẵn, nhật ký và kết quả dở dang. Đã đọc `winget install --help`, loại gói Git và Discord bằng `winget show`, và mã trả về cho ID giả bằng `winget list`. Chưa kiểm tra hộp chọn thư mục bằng tay, UAC, cài và gỡ thật, nhiều ổ đĩa hoặc mức sử dụng tài nguyên. Bản Release chưa ký 1.207.808 byte, tăng 20.992 byte so với bản kho 60 mục trước khi thêm chọn vị trí.

Lượt kiểm tra bản chọn vị trí trong sandbox đạt 94 test, bỏ qua 6 ca chuyên biệt và lọc 2 ca Taskbar cần ghi HKCU thử nghiệm. Lệnh đã chạy gồm `cargo fmt --all -- --check`, Clippy và build Release như bên dưới, cùng `cargo test --workspace --locked --target x86_64-pc-windows-msvc -- --skip isolated_hkcu`. Ca `real_install_preflight` cần chạy riêng trên máy có WinGet với `-- --ignored` và chỉ đọc thông tin.

Kiểm tra một phần ngày 24/12/2026 trên Windows 11 26H2 x64 **26300.10251**, WinGet **1.30.320**. AD-01 và AD-02 đã kiểm tra bộ mã, tệp tạm, hai ô EDIT Win32 và đối chiếu đủ 18 ID bằng `winget search --exact`. AD-03 đã chạy `cargo test --workspace --locked --target x86_64-pc-windows-msvc real_winget_download -- --ignored` để tải và xác minh 7-Zip trong thư mục tạm, sau đó dọn tệp. AD-03 và AD-04 đã mô phỏng nhận kết quả từng gói, dừng và chọn gói lỗi. Còn kiểm tra thủ công clipboard trên hai máy, lượt tải hỗn hợp, lỗi môi trường, khay, thoát, DPI và số đo tài nguyên.

Mã mẫu AD-02 là `CW1:CH,ZA,7Z:F6FAC8D0` cho Chrome, Zalo và 7-Zip. Với bản mở rộng kho ngày 24/12/2026 trên cùng máy, 91 test mặc định đạt. Hai ca WinGet chạy riêng đều đạt, còn 3 ca cần Explorer tương tác. AD-05 và AD-07 đã kiểm tra tìm kiếm, ô lọc Win32, phân trang, định dạng mã và toàn bộ ID trong kho. AD-06 đã đối chiếu siêu dữ liệu WinGet cho 60/60 mục và tải thật riêng 7-Zip. Còn thử thủ công từng trang hãng, thao tác chọn nhiều mục trên hai máy, WinGet cũ, các gói còn lại và các mức DPI. EXE Release chưa ký có 1.186.816 byte, tăng 42.496 byte so với bản 18 gợi ý trên cùng toolchain.

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings
cargo test --workspace --locked --target x86_64-pc-windows-msvc
cargo test --workspace --locked --target x86_64-pc-windows-msvc app_downloads::tests::real_ -- --ignored
cargo build --release --workspace --locked --target x86_64-pc-windows-msvc
```

## Giao diện native và chạy nền

### Đối chiếu bản Release 26H2 x64 26300.10251

Bản làm việc dựa trên 14b0ded, hồ sơ LocalAppData thử riêng. Kiểm tra một phần UI-06, UI-08 và UI-09 với cửa sổ 1200 × 680. Đối chiếu ảnh Cài đặt và tìm kiếm sáng/tối với [khung Cài đặt Figma](https://www.figma.com/design/f2YdZuXl84Rxt7ujsdbd93?node-id=165-2107). Các nút kiểm tra có kiểu BS_OWNERDRAW, nhãn dùng GDI. Ô tìm kiếm có gợi ý đọc được trên cả hai nền. Xác nhận đổi tối → sáng, giảm độ mờ còn 96%, chọn Thoát hẳn và đọc lại ba byte 96, 0, 0. Kiểm tra Đo lại hiển thị RAM riêng và CPU. Giữ màu nhấn Windows, thanh bên sáu trang và các nút ±. Chưa triển khai khởi động cùng Windows từ mẫu thiết kế. Còn kiểm tra Narrator, tương phản cao và màn hình DPI khác nhau.

Chạy cargo check, fmt, Clippy, test và build Release theo CONTRIBUTING.md. 77 kiểm thử đạt, 3 ca Explorer bỏ qua. EXE 960.000 byte, tăng 1.024 byte so với bản giai đoạn 3. Không thêm vòng thăm dò. Còn cảnh báo LNK4104 ở DLL XAML.


Trên build 26300.9974, bật tự ẩn rồi thu nhỏ CustomizeWindows bằng nút tiêu đề hoặc menu hệ thống. Taskbar đang ẩn hiện lên để thấy nút ứng dụng được đánh dấu. Mở lại cửa sổ để xác nhận Windows có thể tự ẩn tiếp và đọc lại giá trị tự ẩn. Lặp với Hiện nhanh theo chuột đang tắt, thao tác thu về khay, Taskbar đã hiện và khi cửa sổ toàn màn hình nhận tiêu điểm.

Kiểm tra hồi quy trên Windows 11 26H2 x64 build 26300.9974 xác nhận nút Thu nhỏ làm Taskbar hiện khi Hiện nhanh tắt. Khi mở lại cửa sổ, Taskbar tự ẩn và giá trị tự ẩn vẫn bật. Kiểm tra dùng một cửa sổ riêng để giữ phiên CustomizeWindows đang chạy.

Ba lượt hồi quy trên Windows 11 26H2 x64, bản dựng 26300.9974, xác nhận năm lần khởi chạy đồng thời chỉ tạo một cửa sổ, 12 vòng chuyển giữa bốn trang mỗi lượt, kéo cạnh qua phép kiểm tra vị trí con trỏ, thay đổi kích thước theo hai tỷ lệ và phóng to rồi hoàn nguyên. Đã thu cửa sổ về khay, mở lại bằng lần khởi chạy tiếp theo và thoát từ giao diện. Kết quả bao phủ luồng khởi chạy lại của UI-01, UI-02, UI-05 và một phần UI-03. Các ca DPI khác màn hình, thao tác trực tiếp trên menu khay và Explorer khởi động lại vẫn cần máy thử tương tác.

Trên bản dựng 26300.9974, kiểm tra tự động đọc alpha của cửa sổ Win32 từ 209 xuống 204 khi giảm Opacity từ 82% xuống 80%.

Kiểm tra các mục thanh bên cùng trang Khôi phục mở từ nút ở chân trang Taskbar, thu/mở thanh bên, mở trang Taskbar của Windows và kiểm tra trạng thái Explorer chưa hỗ trợ. Trong **Cài đặt**, kéo thanh độ mờ hoặc dùng nút tăng/giảm và kiểm tra thanh tiêu đề, thanh bên, các nút và nền cùng đổi độ mờ. Chọn **Sáng** hoặc **Tối**, thoát rồi mở lại để kiểm tra lưu lựa chọn. Kiểm tra phạm vi 20–100%, điều hướng bàn phím và thao tác ở mức mờ nhất. Trang Khôi phục khóa nút khi chưa có mục cần khôi phục. Trên trang Taskbar, kiểm tra dòng tóm tắt số mục có thể khôi phục, và dải xem trước đổi theo từng lựa chọn đang chờ: căn trái hoặc căn giữa, bốn kiểu Search, ba mức gộp nút, ẩn hiện Widgets và Task View. Khi có lưu ý hoặc thông báo lỗi chiếm chỗ, dải xem trước ẩn đi và phần chữ vẫn đọc đủ. Nếu hệ thống không đăng ký được biểu tượng khay, ứng dụng khóa nút **Thu về khay** và cho phép đóng để thoát.

Kiểm tra khói trên Windows 11 26H2 x64, bản dựng 26300.9974, đã chuyển qua bốn trang, kiểm tra nút áp dụng Explorer bị khóa, thu cửa sổ về khay, mở lại cửa sổ đang chạy bằng lần khởi chạy thứ hai và thoát từ trang Chạy nền. Kết quả xác nhận một phần UI-01, UI-02, UI-03 và UI-05. Kiểm thử trực tiếp biểu tượng và menu khay, khởi động lại Explorer, Narrator, độ tương phản và các mức DPI vẫn cần thực hiện theo bảng bên dưới.

Ngày 07/12/2026, kiểm tra thanh bên trên Windows 11 26H2 x64, bản dựng 26300.9974, ở 96 DPI và với hồ sơ ứng dụng biệt lập. Theo UI-06, xác nhận thứ tự Tab khi mở và thu gọn, điều hướng đến bốn trang và tiêu điểm Taskbar trên trang Khôi phục. Theo UI-08, xác nhận thu/mở ở cửa sổ 820 × 500 pixel. Theo UI-09, kiểm tra ảnh GDI Sáng/Tối, vạch mục chọn và thao tác ở độ mờ 20%. Các mức DPI 150% và 200%, Narrator, đổi màu nhấn, tương phản cao và độ tương phản sau khi Windows trộn cửa sổ 20% với nền desktop vẫn cần kiểm tra trên máy tương tác.

| Mã | Thao tác | Kết quả mong đợi |
|---|---|---|
| UI-01 | Mở ứng dụng rồi đóng cửa sổ theo thao tác chạy nền đã thiết kế. | Cửa sổ ẩn, biểu tượng khay vẫn hiện và có thể mở lại. |
| UI-02 | Từ khay, mở ứng dụng rồi kiểm tra trạng thái sau khi Settings vừa đổi. | Hiện một cửa sổ và trạng thái mới nhất của Windows. |
| UI-03 | Mở phiên mới cho từng cách thoát. Dùng **Cài đặt → Ứng dụng → Thoát ứng dụng**, nút đóng khi chọn **Thoát hẳn**, rồi **Thoát** từ menu khay. Lặp lại sau khi ghim cửa sổ thử theo WM-03. Kiểm tra mã thoát và mở lại ứng dụng. | Mỗi tiến trình kết thúc với mã 0, không có lỗi hủy dữ liệu luồng. Biểu tượng khay biến mất, cửa sổ thử được gỡ ghim và các thao tác khôi phục đã phát sinh được xử lý theo luồng đã định. Mở lại được phiên mới. |
| UI-04 | Khởi động lại Explorer khi ứng dụng ở khay. | Biểu tượng xuất hiện lại một lần. Menu mở và hoạt động. |
| UI-05 | Mở ứng dụng lần hai từ Start khi một phiên đang chạy. | Cửa sổ của phiên hiện tại được đưa ra. Có một phiên quản lý cài đặt. |
| UI-06 | Dùng Tab, Shift+Tab và Enter để chuyển giữa **Trang chủ** và **Cài đặt**, rồi lần lượt mở các tab con. Thu gọn thanh bên và lặp lại. Tìm **hồ sơ cá nhân**, **khôi phục** và **quy tac tu an** bằng Ctrl+K, chọn bằng phím mũi tên và Enter. | Thanh bên giữ hai mục điều hướng và báo số mốc ở **Cài đặt**. Trang chủ có **Thanh tác vụ**, **Quản lý cửa sổ**, **Trong suốt**, **Kính mờ** và **Tải ứng dụng**. Cài đặt có **Ứng dụng**, **Hồ sơ cá nhân** và **Khôi phục**. Tiêu điểm rõ và đi vào tab đang chọn. Tìm kiếm tiếng Việt có dấu và không dấu mở đúng tab hoặc nhóm. Esc quay lại vị trí trước đó. |
| UI-06 · Tìm kiếm | Tìm **Hình nền**, **hinh nen**, **Biểu tượng Desktop**, **Biểu tượng**, **bieu tuong**, **nen thich u**, **quy tac .exe** và **Alt+Tab**. | Ba truy vấn đầu không có kết quả. Hai truy vấn biểu tượng Taskbar chỉ dẫn tới **Dock & cỡ**. Ba truy vấn cuối lần lượt tìm được nền thích ứng, quy tắc ứng dụng và Hiện Taskbar sau Alt+Tab. |
| UI-07 | Dùng Narrator đọc nhóm chức năng, công tắc và thông báo lỗi. | Tên, trạng thái điều khiển và lý do mục không khả dụng được đọc rõ. |
| UI-08 | Đặt DPI 100%, 150% và 200%, dùng màn hình có DPI khác và thử kích thước tối thiểu (1200 × 680 DIP chuẩn, thanh bên 252 / 64 DIP). Dùng chuột và bàn phím đổi giữa tám tab con ở Trang chủ và Cài đặt. | Các nhãn, thẻ và nút đọc được, không chồng lên nhau. Tab đang chọn, trạng thái rê chuột và tiêu điểm nhìn rõ. Mép thanh bên bám biên nội dung và vùng kéo tiêu đề nằm bên phải thanh bên. |
| UI-08 · Taskbar | Ở kích thước tối thiểu, chuyển qua bảy nhóm **Tùy chọn bổ sung** bằng chuột và Enter. Dùng Tab và Shift+Tab tới các điều khiển khả dụng. Đổi một tùy chọn nhưng chưa áp dụng, mở tab Quản lý cửa sổ, rồi quay lại Thanh tác vụ. Dùng nút **Khôi phục Taskbar** để mở Khôi phục. | Bảy nút nhóm luôn hiện trên cùng một hàng. Mỗi nút mở ngay các tùy chọn của nhóm, kể cả **Tự ẩn**, **Nền Taskbar**, **Ứng dụng** và **Dock & cỡ**. Mục chưa được hỗ trợ vẫn khóa và có lý do. Chân trang luôn dùng được và giữ số thay đổi đang chờ khi quay lại Thanh tác vụ. Nút Khôi phục Taskbar mở **Cài đặt → Khôi phục**. |
| UI-09 | Thử chế độ sáng, tối và tương phản cao cho cửa sổ chính. Mở dropdown trên trang Taskbar bằng chuột và bàn phím, kể cả khi cửa sổ sát đáy màn hình. Đổi màu nhấn trong Windows khi ứng dụng đang mở. | Dropdown và ô chọn có góc vuông, dùng bảng màu của ứng dụng hoặc bảng tương phản cao của Windows. Dấu chọn và hàng đang trỏ đến đều đọc rõ. Danh sách nằm trong vùng làm việc. Esc hoặc bấm ra ngoài đóng danh sách và giữ nguyên mục chọn. Thanh bên tiếp tục phân biệt được mục đang chọn và tiêu điểm. |
| UI-10 | Mở lại cửa sổ lần đầu sau khi để ứng dụng chờ ở khay. | Cửa sổ hiển thị đầy đủ các điều khiển và đọc đúng trạng thái Windows. |
| UI-11 | Khi preset Explorer bật, mở rồi đóng lặp lại cửa sổ chính và menu khay. | Cửa sổ và menu vẫn dùng được, chỉ có một biểu tượng khay và trạng thái preset nhất quán. |
| UI-12 | Thử khi máy khóa rồi mở khóa, hoặc ngủ rồi thức dậy. | Khay và cửa sổ mở lại được. Trạng thái được đọc lại mà không nhân đôi biểu tượng. |
| UI-13 | Xem thông báo trên bản chưa hỗ trợ Explorer, rồi dùng áp dụng và khôi phục Taskbar. | Người dùng hiểu phần nào đang khả dụng và hoàn tất Taskbar bình thường. |
| UI-14 | Mở lần lượt mọi trang ở chủ đề Sáng, Tối và tương phản cao, đặt cạnh Settings của Windows 11 để so sánh. Ở 100%, 125%, 150% và 200%, xem công tắc bật, tắt và không khả dụng trong Trang chủ, Taskbar và kết quả tìm kiếm. | Nút, ô chọn và ô nhập bo 4 DIP; thẻ, bảng và khối mở rộng bo 8 DIP; công tắc, huy hiệu và chip lọc giữ dạng viên thuốc. Mép thanh và núm công tắc mịn, núm tắt ở trái và núm bật ở phải. Vùng bấm phủ cả hàng và mục không khả dụng vẫn bị khóa. Nền cửa sổ, thanh bên, thẻ, viền, chữ chính/phụ và màu nhấn khớp bảng màu hệ thống Windows 11. Chế độ tương phản cao vẫn lấy màu từ `GetSysColor`. Đổi màu nhấn trong Settings của Windows khi cửa sổ đang mở để kiểm tra màu nhấn cập nhật ngay, ở cả hai chủ đề. |
| UI-15 | Kéo cửa sổ về nhỏ nhất ở 100%, 150% và 200% DPI. Gây một lỗi nhiều dòng ở trang File Explorer, Start, Biểu tượng và Con trỏ (ví dụ chặn ghi Registry) rồi đọc thông báo. Phóng to rồi thu nhỏ để xem icon 16 DIP. | Cửa sổ không thu nhỏ quá 1200 × 680 DIP trừ khi vùng làm việc của màn hình nhỏ hơn, nên chữ 11 DIP không bao giờ nhỏ hơn 11 px. Thông báo dài xuống dòng trong vùng ba dòng, không bị cắt bằng dấu ba chấm và không mất dòng thứ hai. Icon thu nhỏ từ ảnh 36 px không còn răng cưa rõ. |
| UI-16 | Rê chuột lên nút **Phóng to** rồi giữ khoảng một giây, chọn một ô trong bảng bố cục. Bấm nút để phóng to và bấm lại để hoàn nguyên. Rê từ nút sang nút **Thu nhỏ**, sang vùng nội dung và ra ngoài cửa sổ. Dùng Tab tới nút rồi bấm Space. Lặp lại khi cửa sổ đang phóng to và ở 150% DPI. | Bảng **Snap Layouts** của Windows 11 hiện ra và chọn ô nào thì cửa sổ vào đúng ô đó. Nút vẫn sáng khi rê vào, tắt sáng khi rời đi (không còn sáng kẹt), con trỏ là bàn tay như hai nút kia, và không có nút viền hệ thống cũ nào vẽ chồng lên. Bấm chuột và Space cho cùng kết quả phóng to/hoàn nguyên. Kéo thanh tiêu đề ở vùng bên trái ba nút vẫn di chuyển được cửa sổ. |

### Hồi quy thoát ứng dụng và tìm kiếm ngày 24/12/2026

Windows 11 Pro 26H2 x64 **26300.9974**, 96 DPI, hồ sơ tạm riêng cho từng tiến trình. Trước sửa, **Thoát ứng dụng** trả `0xC0000409` khi bộ quản lý cửa sổ truy cập dữ liệu luồng đã bị hủy. Sau sửa, kiểm tra bằng thông điệp Win32 cho các kết quả sau.

| Ca | Kết quả |
|---|---|
| UI-01, UI-03 | Debug và Release thu về khay rồi mở lại được. Nút **Thoát ứng dụng** và nút đóng khi chọn **Thoát hẳn** đều kết thúc với mã 0. Trên Release, mở menu khay bằng thông điệp, xác nhận mục **Thoát** đang được chọn rồi gửi Enter. Tiến trình trả mã 0 khi cửa sổ đang hiện và khi đã thu về khay. Chưa kiểm tra bằng chuột trên biểu tượng khay hoặc khi còn cửa sổ ghim theo WM-03. |
| BA-04, UI-06, UI-08 | Release không trả kết quả cho “Hình nền”, “hinh nen”, “Biểu tượng Desktop” hoặc “File Explorer”. “Biểu tượng” và “bieu tuong” chỉ trả về Dock. Chọn kết quả mở đúng **Dock & cỡ**. Tìm được `quy tac .exe`, `nen thich ung` và `Alt+Tab`. Cả bảy nhóm còn truy cập được. Hủy được thay đổi đang chờ sau khi chuyển tab. |

EXE Release x64 tăng từ 973.824 lên 976.384 byte với cùng toolchain và `rust-lld`. DLL giữ nguyên kích thước 195.072 byte. Không thêm phụ thuộc, luồng hoặc bộ hẹn giờ. Chưa đo lại RAM và CPU. Tự ẩn vẫn tắt và `EnableTransparency` vẫn bằng 1. Không bật phiên XAML trong lượt này.

### Kiểm tra điều hướng gộp trên Windows 11 26H2 x64, bản dựng 26300.10251

Kiểm tra một phần **UI-06** và **UI-08** bằng thông điệp Win32 trên bản Debug có tên phiên và thư mục LocalAppData riêng. Xác nhận hai mục thanh bên ở chế độ mở và thu gọn, năm tab con, chuyển tab bằng Enter, năm nhóm tùy chọn cùng các nút quy tắc tự ẩn, tìm kiếm không dấu mở đúng nhóm, và nút Khôi phục Taskbar mở tab Khôi phục. Một thay đổi hiệu ứng trong suốt chưa áp dụng vẫn chờ sau khi chuyển qua tab Quản lý cửa sổ rồi quay lại, và có thể hủy. Kiểm tra này không ghi cài đặt Windows. Chưa xác nhận Narrator, thao tác chuột và Tab thực tế ở các mức DPI khác nhau, hoặc áp dụng và khôi phục trên Explorer thật.

### Cửa sổ Cài đặt và chạy nền ở khay ngày 11/12/2026

Bản dựng: Windows 11 26H2 x64 **26300.9974**.

Commit: trước sửa `a7be6ad4e0cde9eea71732082601069aa8e48bf6` (chứa manifest từ `a8aa713`). Sau sửa `131c742ebd6874a7b5ed9decb620e2d3122f2b63` trên `feat/win32-sidebar`.

Cấu hình: bản Release x64 MSVC, SDK 10.0.26100.0 qua biến `RC`, LocalAppData riêng cho lần mở thử. Kiểm tra tự động chạy nền dùng 96, 144 và 192 DPI làm đầu vào kiểm thử bố cục. Chưa đo số màn hình và DPI vật lý trong lượt này.

| Ca | Kết quả | Ghi chú |
|---|---|---|
| UI-01 | Một phần | Bản Release trước sửa tạo cửa sổ. Yêu cầu đóng cửa sổ làm cửa sổ biến mất và tiến trình vẫn chạy. Chưa quan sát biểu tượng khay hoặc mở lại từ biểu tượng. |
| UI-02 | Chưa chạy | Cần dùng menu khay thật và đối chiếu một thay đổi từ Windows Settings. |
| UI-03 | Chưa chạy | Đã dọn tiến trình QA sau khi ẩn. Cần xác nhận mục **Thoát** trong menu khay và biểu tượng biến mất. |
| UI-04 | Đã sửa qua rà soát mã, chờ nghiệm thu | Trước sửa, thông điệp `TaskbarCreated` có thể bị bỏ qua trong vòng xử lý lồng của menu. Sau sửa, ứng dụng xử lý thông điệp khi thoát khỏi lần xử lý ngoài và đặt lại phiên bản giao thức khay. Chưa khởi động lại Explorer thật để đếm biểu tượng và kiểm tra menu. |
| UI-05 | Một phần | Test Win32 chạy nền xác nhận lần mở sau nhận biết mutex theo phiên đã tồn tại, và mở lại được sau khi đóng hết handle. Chưa kiểm tra chuyển tiêu điểm từ lần mở thứ hai qua Start. |
| UI-06 | Đã sửa qua rà soát mã, chờ nghiệm thu | Ở trạng thái thu gọn, mã ẩn toàn bộ nút điều hướng và giữ nút **Mở rộng thanh bên**. Khay đăng ký thông báo phiên bản 4 và xử lý kích hoạt bằng Enter/Space, menu ngữ cảnh theo vị trí biểu tượng. Chưa xác nhận thứ tự Tab, dấu tiêu điểm và menu bằng bàn phím trên bản sau sửa. |
| UI-07 | Chưa chạy | Cần phiên Windows tương tác với Narrator để xác nhận tên, trạng thái và nội dung lỗi được đọc. |
| UI-08 | Đạt phần phép đo tự động | Trước sửa, mã dùng 232 đơn vị cho trạng thái mở và co giãn cả hai chiều rộng theo cửa sổ. Sau sửa, kiểm tra ở ba kích thước cửa sổ cho 224/64 px tại 96 DPI, 336/96 px tại 144 DPI và 448/128 px tại 192 DPI. Biến trong Figma xác nhận chế độ **Mở** 224 và **Thu gọn** 64. Ở chế độ thu gọn, biến ẩn nhóm điều hướng và chỉ hiện nút mở rộng. Nút có kích thước 32 × 32, hàng cao 40 với khoảng cách 4. Cần xác nhận chuyển màn hình, kích thước tối thiểu, nhãn và vị trí nút trên bản chạy. [Component Figma](https://www.figma.com/design/gOMs4CxljjW3AFqMOLuf1C/CustomizeWindows?node-id=57-1603) |
| UI-09 | Chưa chạy | Chưa đối chiếu Sáng, Tối, tương phản cao và thông báo đổi màu nhấn trên desktop. Xem bảng kiểm manifest bên dưới. |
| UI-10 | Chưa chạy | Cần để bản Release chờ trong khay rồi mở lại bằng biểu tượng thật. |
| UI-11 | Bị chặn | Chưa có preset Explorer hoạt động trên ứng viên trên bản dựng này. |
| UI-12 | Chưa chạy | Khóa và mở khóa phiên Windows cần người dùng quản lý phiên tương tác. Chưa xác nhận đọc lại trạng thái và số biểu tượng sau mở khóa. |
| UI-13 | Một phần | Các test dùng dữ liệu giả lập cho Taskbar đạt, gồm ghi trước khi áp dụng, đọc lại và khôi phục. Chưa quan sát thông báo Explorer hoặc áp dụng và khôi phục Taskbar thật trong lượt này. |

Trích tài nguyên `RT_MANIFEST` số 1 bằng `mt.exe` trước và sau sửa. Cả hai bản khai báo Common Controls **6.0.0.0** và **PerMonitorV2**. SHA-256 của EXE sau sửa là `73A5F943957FAABCA1F6368CCF023152632BB77013F663AB9952A1719813315B`.

| Control Win32 trong mã | Đối chiếu sau manifest |
|---|---|
| BUTTON **Bật Hiện nhanh** trong prototype | `BS_PUSHBUTTON` do Windows vẽ. Chờ quan sát theme trên EXE. |
| BUTTON **Hiện Taskbar sau Alt+Tab** trong prototype | `BS_AUTOCHECKBOX` do Windows vẽ. Chờ quan sát theme trên EXE. |
| BUTTON trong cửa sổ chính | Các nút dùng `BS_OWNERDRAW` và được ứng dụng vẽ bằng GDI. Manifest giữ nguyên đường vẽ này. |
| BUTTON trong bảng Chế độ Desktop | Các nút dùng `BS_OWNERDRAW` và được ứng dụng vẽ bằng GDI. Manifest giữ nguyên đường vẽ này. |
| EDIT tìm kiếm trong bảng Chế độ Desktop | Windows xử lý nhập liệu. Ứng dụng vẽ nền và chữ gợi ý khi ô trống. Chờ quan sát theme trực tiếp ở cả hai trạng thái. |
| STATIC trạng thái trong prototype | Windows vẽ nhãn. Chờ quan sát theme trên EXE. |
| STATIC của phép thử chuyển tác vụ | Cửa sổ nhận thông điệp `HWND_MESSAGE` trong test, không có bề mặt hiển thị để so theme. |

Đã chạy `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings`, `cargo test --workspace --locked --target x86_64-pc-windows-msvc` và `cargo build --release --locked --offline --target x86_64-pc-windows-msvc`. Tất cả đạt. Test sau sửa có 47 đạt và 2 ca tương tác được đánh dấu bỏ qua. Tác động tài nguyên của bản sửa chờ đo theo PF-01, PF-02 và PF-06.

Trạng thái sau khi khôi phục: đã dừng tiến trình QA. Lượt này không áp dụng thay đổi cài đặt Windows, không khởi động lại Explorer và không khóa phiên Windows. Chưa nghiệm thu trọn bộ UI-01 đến UI-13.

## Widget desktop

Chạy WD-01 đến WD-06 trên Windows 11 25H2 và 26H2 x64. Ghi phiên bản, số bản dựng, DPI, định dạng vùng và cấu hình màn hình. Các ca dưới đây chờ kiểm thử.

| Mã | Thao tác | Kết quả mong đợi |
|---|---|---|
| WD-01 | Bật đồng hồ từ trang **Widget desktop**, thu ứng dụng về khay, tắt và bật lại qua menu khay, rồi thoát và mở lại. | Mỗi lần bật có đúng một đồng hồ. Thu về khay giữ widget hoạt động. Tắt hoặc thoát dọn cửa sổ và bộ hẹn giờ. Phiên mới mặc định tắt. |
| WD-02 | Quan sát qua một lần đổi phút và qua nửa đêm. Đổi định dạng 12/24 giờ, vùng và múi giờ, rồi đưa Windows vào chế độ ngủ và đánh thức. | Ngày giờ khớp giờ địa phương và định dạng Windows, cập nhật ở đầu phút hoặc sau khi hệ thống báo thay đổi. |
| WD-03 | Đặt một shortcut dưới widget, sau đó thử bấm, kéo chọn và mở menu ngữ cảnh tại vị trí đó. Mở thêm cửa sổ thường và thử Windows+D. | Cửa sổ ứng dụng khác có thể che widget. Chuột đến được biểu tượng và desktop. Widget không lấy tiêu điểm hay xuất hiện trong Alt+Tab hoặc Taskbar. Ghi lại trạng thái hiển thị của widget khi chuyển qua Windows+D. |
| WD-04 | Đổi màn hình chính, thử DPI 100%, 150%, 200%, đổi vùng làm việc và bật chủ đề tương phản cao. | Đồng hồ nằm gọn ở góc trên bên phải vùng làm việc của màn hình chính. Ngày giờ vẫn đọc được và màu bám cài đặt tương phản Windows. |
| WD-05 | Đo RAM và CPU trong 10 phút khi tắt rồi bật widget với ứng dụng ở khay. Sau đó tắt lại, đối chiếu chu kỳ thức dậy và kích thước bản release với bản nền. | Khi bật, chỉ làm mới theo phút và sự kiện. Khi tắt lại, không còn lượt thức dậy do widget. Ghi chênh lệch RAM, CPU và dung lượng theo PF-01, PF-02 và PF-06. |
| WD-06 | Mở trên bản dựng ngoài phạm vi. Trên bản dựng mục tiêu, giả lập lỗi tạo cửa sổ hoặc bộ hẹn giờ rồi thử bật lại. | Bản ngoài phạm vi khóa nút và nêu điều kiện. Khi khởi tạo lỗi, không để lại cửa sổ hay trạng thái bật và lần thử lại vẫn khả dụng. |

### Widget desktop và đồng hồ ngày 11/12/2026

Bản dựng: Windows 11 26H2 x64 **26300.9974**.

Commit: trước sửa `0b3666e0d40cdac0eb79778e3880f6427e2cfe51`. Bản sửa định dạng và vòng đời `4acbe7763bb953c472e18e5f9f02c8cb7ed82526`. Bản sửa nhịp hẹn giờ `6b487c444ed7c98461c618117944a0bc76e163f1` trên `feat/system-tray`.

Cấu hình: Release x64 MSVC, SDK 10.0.26100.0. Một màn hình, 144 DPI (150%), vùng làm việc đo từ widget 2558 × 1383 px. Vùng `en-US`, Giờ ngắn `h:mm tt`, Ngày ngắn `M/d/yyyy`, múi giờ `SE Asia Standard Time`. Test Win32 chạy trên các desktop cô lập trong cùng phiên Windows, máy người dùng không chuyển desktop. Chưa chạy trên Windows 11 25H2.

| Ca | Kết quả | Ghi chú |
|---|---|---|
| WD-01 | Một phần | Test Win32 bật/tắt widget thật hai lần, kiểm tra cửa sổ hiển thị và HWND bị hủy khi tắt. Kiểm tra widget không có cửa sổ sở hữu Win32, nên việc ẩn cửa sổ Cài đặt không áp dụng quy tắc ẩn cửa sổ sở hữu cho widget. Chưa thử bật qua menu khay thật hoặc thoát rồi mở lại ứng dụng qua giao diện. |
| WD-02 | Một phần | Sau sửa, test định dạng Giờ ngắn 12/24 giờ và đổi ngày tại nửa đêm bằng đầu vào giả lập. Test cửa sổ gửi thông báo đổi giờ và thức dậy trong desktop cô lập. Kiểm tra quy tắc lập lịch với độ trễ tối thiểu 1 giây. Chưa đổi vùng, múi giờ hoặc cho máy ngủ thật. |
| WD-03 | Một phần | Đọc style của HWND thật và thấy đủ `WS_EX_NOACTIVATE`, `WS_EX_TOOLWINDOW`, `WS_EX_LAYERED`, `WS_EX_TRANSPARENT`. `WindowFromPoint` tại tâm widget trả về đúng cửa sổ thử xếp bên dưới trong desktop cô lập. Chưa thử bấm, kéo, menu ngữ cảnh, Alt+Tab hoặc Windows+D trên desktop người dùng. |
| WD-04 | Một phần | Ở 144 DPI, cửa sổ đo được 402 × 167 px, cách cạnh phải và cạnh trên của vùng làm việc 36 px, nằm hoàn toàn trong vùng làm việc. Chưa thử 100%, 200%, đổi màn hình chính hoặc tương phản cao. |
| WD-05 | Đạt phần đo widget cô lập | Lượt đầu trên `4acbe77` có 12 thông điệp hẹn giờ tới HWND widget khi bật (15,625 ms CPU), vượt ngưỡng test 9–11 lượt. Sau sửa, phép đo 10 phút ghi đúng 10 lượt timer khi bật, cách nhau 59,976–60,029 giây, và 0 lượt khi tắt. Còn đo tiến trình ứng dụng đầy đủ khi ở khay thật. |
| WD-06 | Đạt phần giả lập lỗi hẹn giờ | Tiêm lỗi khi lập bộ hẹn giờ sau khi đã có HWND. Kiểm tra cửa sổ đã bị hủy và lần bật lại thành công. Chưa chạy trên bản dựng ngoài phạm vi hoặc tiêm lỗi CreateWindowEx. |

WD-05 chạy song song hai mẫu `isolated_clock_cpu_off` và `isolated_clock_cpu_on` trong hai tiến trình kiểm thử Release và hai desktop riêng. Mẫu tắt bắt đầu sau khi tạo rồi hủy widget. CPU là chênh lệch `GetProcessTimes` trong 10 phút. RAM là trung bình 30 lần lấy mẫu mỗi 20 giây. Working set trong bảng gồm cả trang bộ nhớ chia sẻ.

| Trạng thái | Lượt timer | CPU ghi nhận | Bộ nhớ riêng đã cam kết | Working set |
|---|---:|---:|---:|---:|
| Tắt | 0 | 0,000 ms | 1.509 KiB | 8.713 KiB |
| Bật | 10 | 0,000 ms | 1.813 KiB | 9.624 KiB |

Đã chạy `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings`, `cargo test --workspace --locked --target x86_64-pc-windows-msvc` và build Release x64 MSVC. Có 52 test đạt trong bộ mặc định, 6 test bỏ qua theo đánh dấu, trong đó bốn test đồng hồ trên desktop cô lập chạy riêng. EXE sau sửa có 1.693.184 byte, giảm 2.048 byte so với bản nền 1.695.232 byte. SHA-256 EXE sau sửa là `FA0C89A34C5C87389E11AB11D4C06CDF9863148744441C7801106F25D77E309D`.

Trạng thái sau khi khôi phục: lượt này dùng cửa sổ thử cô lập và không thay đổi cài đặt Windows.

## Chế độ Desktop

| Ca | Thao tác | Kết quả mong đợi |
|---|---|---|
| DT-01 | Mở qua luồng bình thường, bật/tắt từ khay hai lần, rồi thử Thoát khi đang bật. | Dấu chọn phản ánh trạng thái. Cửa sổ phóng to chừa chỗ khi bật và trở về vùng làm việc ban đầu khi tắt. Taskbar và Explorer vẫn dùng được. |
| DT-02 | Đổi màn hình chính, DPI và độ phân giải. Thử một ứng dụng toàn màn hình rồi khởi động lại Explorer. | Top bar trở lại đúng cạnh trên màn hình chính và tách khỏi ứng dụng toàn màn hình. Khay và phần dành chỗ chỉ xuất hiện một lần sau khi Explorer khởi động lại. |
| DT-03 | Mở bảng và đối chiếu mức âm lượng với Windows. Thử ±5%, tắt/bật tiếng, đổi thiết bị đầu ra và rút thiết bị trong khi bảng mở. | Điều khiển tác động lên đầu ra mặc định và giá trị đọc lại khớp với Windows. Khi thiếu thiết bị, các nút âm lượng ngừng hoạt động. |
| DT-04 | Dùng trình phát hỗ trợ điều khiển hệ thống và thử các nút tương ứng. Dừng trình phát, kiểm tra nút bị khóa và đóng bảng bằng Esc. | Tên bài và nghệ sĩ khớp dữ liệu phiên phát. Các nút khả dụng điều khiển đúng phiên, và việc mất phiên được cập nhật khi bảng mở. |
| DT-05 | Đổi giữa hai ảnh nền khác màu, chế độ trình chiếu và màu đặc. | Top bar và bảng pha màu ảnh nhất quán. Khi không đọc được ảnh, màu nền và chữ khớp mockup. Nếu DWM trả màu, viền focus được pha theo màu Windows. |
| DT-06 | Lặp 20 vòng bật/tắt từ khay. So RAM, CPU và số handle khi tắt, khi chỉ hiện thanh, và khi mở bảng. So dung lượng EXE release cùng cấu hình. | Không tăng tài nguyên qua mỗi vòng sau làm nóng. Ghi riêng chi phí thanh và bảng, cùng chênh lệch dung lượng EXE. |
| DT-07 | Mở các lối tắt **Ứng dụng** và **Tài liệu** từ bảng Tìm kiếm. Xác nhận bảng Điều khiển nhanh chỉ còn điều khiển âm lượng và phiên phát (không còn 6 ô Wi-Fi/Bluetooth/VPN/Chiếu/Ánh sáng đêm/Tiết kiệm pin hay nút Cài đặt thông báo) và tiêu điểm ban đầu đặt ở nút `−5%`. | Hai lối tắt Tìm kiếm mở đúng `shell:AppsFolder` và `shell:Personal`, báo lỗi nếu Windows từ chối mở và đóng bảng sau khi chọn. Bảng Điều khiển nhanh gọn và không mở Windows Settings. |
| DT-08 | Từ **Tìm kiếm**, nhập tên tệp có dấu và ký tự `&`, nhấn Enter. Lặp với truy vấn trống và bằng nút **Tìm tệp**. | Kết quả trong File Explorer tương ứng với nội dung nhập. Truy vấn trống giữ bảng mở. Esc đóng bảng. |
| DT-09 | Trên Windows 11 25H2 và 26H2 x64 ở 100% và 150% DPI, đối chiếu [prototype Desktop](https://www.figma.com/design/f2YdZuXl84Rxt7ujsdbd93?node-id=128-286). Mở, thu nhỏ và đóng các ứng dụng. Thử bấm khoảng trống giữa cụm, giảm chiều ngang, tắt tiếng và dùng Tab. | AppBar dành dải 48 px. Đồng hồ đứng riêng tại tâm khi thanh thu gọn. Cụm trái nhận các cửa sổ đang mở, nút Windows mở danh sách ứng dụng. Cụm phải mở Điều khiển nhanh, kể cả ở chiều rộng hẹp. Chỉ báo cửa sổ trước mặt và tiêu điểm đọc được ở cả hai mức DPI. |
| DT-10 | Kiểm tra cửa sổ chính ở giao diện M3 Dark mặc định (1200 × 620 DIP, thanh bên 232/64 DIP) và đối chiếu các trang đang có trên thanh bên theo BA-04. Thử thanh bên thu gọn, chuyển giữa các trang, kiểm tra công tắc, hộp chọn, trạng thái chưa hỗ trợ (giảm độ mờ 55%) và các nút Áp dụng / Khôi phục. | Thanh bên toàn chiều cao, thanh tiêu đề 48 DIP, chân cửa sổ 52 DIP và các hàng SettingRow khớp bảng màu M3 Dark/Light. Công tắc và giá trị phản ánh trạng thái thực tế hoặc giá trị đang chờ áp dụng. Nhãn, giá trị và lý do không khả dụng còn đọc được khi thay đổi DPI và kích thước. |
| DT-11 | Bấm tên bài và đồng hồ. Chuyển qua bốn tab của bảng Tổng quan Desktop, đổi tháng qua thiết lập ngày máy thử, đổi phiên phát, đo CPU và RAM, chọn cửa sổ rồi thử Esc và đưa chuột ra ngoài. | Bảng nền kem mở ở giữa. Lịch đánh dấu ngày địa phương. Phiên phát và CPU/RAM lấy dữ liệu từ Windows; tab Hiệu năng chỉ hiển thị hai thẻ CPU và RAM giãn đều toàn bề ngang (không còn ô GPU trống). Tab Bàn làm việc làm mới danh sách cửa sổ khi mở, hiển thị thẻ cửa sổ thật kèm trạng thái đang trước mặt hoặc thẻ trống rõ ràng khi chưa có cửa sổ, và chuyển được tiêu điểm tới cửa sổ còn tồn tại. Đóng bảng trả lại đồng hồ và nút bài hát. |

Lượt đồng bộ bố cục Desktop mới chưa chạy kiểm thử tự động hoặc tương tác theo yêu cầu. Kết quả theo bản dựng ở các mục dưới ghi cho những lượt trước.

Đã chạy phần kiểm tra giữ và trả vùng làm việc của DT-01 trên Windows 11 26H2 x64, bản dựng **26300.10248**, trước lượt đồng bộ giao diện Figma. Ca tự động bật/tắt AppBar hai lần và đọc lại vùng làm việc sau mỗi lần. Luồng menu khay và các ca DT-02 đến DT-08 chờ lượt thử tương tác. Trên 25H2 vẫn cần xác nhận toàn bộ ca.

Lượt đối chiếu mockup ngày 10/12/2026 trên Windows 11 26H2 x64 **26300.10248** đã chạy `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings` và `cargo test --workspace --locked --target x86_64-pc-windows-msvc`. Cả ba đạt, với 45 test qua và 2 test tích hợp desktop được đánh dấu bỏ qua. Test tự động xác nhận token fallback và cách pha màu. DT-05 và DT-09 vẫn cần đối chiếu bằng mắt trên desktop Windows thật.

Ở bản có icon, bổ sung cho DT-09 việc đối chiếu canh giữa icon và nhãn ở 100% và 150% DPI, trạng thái phát/tạm dừng, tắt/bật tiếng và màu icon khi nút bị khóa. Bản release đã được build; lượt này chưa chạy test tự động hoặc kiểm tra tương tác.

Lượt đồng bộ Desktop Suite lần này đã chạy `cargo fmt --all -- --check` và `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings`. Build `cargo build --release --locked --target x86_64-pc-windows-msvc` thành công. Không chạy `cargo test` theo yêu cầu. DT-01, DT-02, DT-05, DT-07, DT-09 và DT-10 cần kiểm tra trực tiếp trên desktop Windows sau thay đổi hình khối và bố cục.

Ngày 11/12/2026, lượt tiếp theo đã mở bản Release có manifest trên Windows 11 26H2 x64 **26300.9974** và mở lại khung Chế độ Desktop trong Figma. Kiểm tra tương tác dừng khi phiên Computer Use nhận phím Esc từ bàn phím vật lý, trước khi quan sát AppBar, bảng Điều khiển nhanh hoặc cửa sổ prototype. Giữ DT-09 ở trạng thái chờ đối chiếu trực tiếp.

Rà mã cho thấy thanh Desktop có 8 `BUTTON` và bảng bật lên có 15 `BUTTON`, đều dùng `BS_OWNERDRAW`. Ô tìm kiếm là `EDIT` native, nhận màu nền và chữ từ `WM_CTLCOLOREDIT`. Cửa sổ prototype mở bằng `--lab-build` có một nút, một checkbox và một nhãn `STATIC` do Windows vẽ. `STATIC` của bộ nhận sự kiện Alt+Tab là cửa sổ nhận thông điệp. Khi tiếp tục DT-09, kiểm tra ô nhập và chữ gợi ý ở cả hai mức DPI, cùng tiêu điểm và trạng thái khóa của các nút. Rà ba control của prototype riêng với giao diện phát hành.

#### Đối chiếu giao diện Chế độ Desktop ngày 11/12/2026

Chạy trên Windows 11 26H2 Pro x64 **26300.9974**. Kích thước ở lượt này lấy từ ảnh của công cụ theo đơn vị logic. Giá trị DPI từ HWND được ghi riêng trong lượt DT-09 bên dưới. Thanh Desktop, Điều khiển nhanh và ô Tìm kiếm được quan sát bằng bản Release dựng riêng trong `target`. Bản quan sát dùng cùng manifest, mã vẽ và control, có điểm mở bảng phục vụ QA và kiểu cửa sổ cho phép công cụ nhận diện. Bản Release chuẩn được dùng để kiểm tra prototype và xác thực manifest.

| Ca | Quan sát và kết quả sau sửa |
|---|---|
| DT-09 · Thanh Desktop | Quan sát dải 48 px, ba cụm cao 40 px, cụm giữa ở tâm và chỉ báo tiêu điểm ở nút Tìm kiếm. Khung Figma có thêm chấm chỉ trang và lối tắt ở hai cụm đầu. Bản đầu hiển thị các lối tắt có chức năng theo phạm vi đã chốt. |
| DT-09 · Điều khiển nhanh | Bảng 419 × 348 px có góc bo, sáu ô kết nối và hiển thị theo lưới 3 × 2, thanh âm lượng và hàng trình phát. Bản chạy có nút chỉnh âm lượng theo bước 5%. Sau sửa, đọc đủ nhãn **−5%**, **+5%** và **Chưa có trình phát**. Ô Wi-Fi dùng cùng kiểu với các lối mở Settings. Tiêu điểm bắt đầu ở Wi-Fi, Tab sang Bluetooth, Shift+Tab quay lại và bỏ qua các nút trình phát bị khóa. Kiểm tra tắt tiếng rồi bật tiếng lại bằng Space ở mức 67%. Esc đóng bảng. |
| DT-07, DT-09 · Tìm kiếm | Chữ gợi ý của `EDIT` khó đọc trên nền tối. Sau sửa, chữ gợi ý đọc được và vẫn xuất hiện trong mô tả của cây trợ năng. Gõ tiếng Việt làm gợi ý biến mất, Ctrl+A rồi Backspace làm gợi ý hiện lại. Esc đóng bảng. |
| UI-06 · Prototype `--lab-build 26300.9974` | Trước sửa, Tab giữ tiêu điểm ở cửa sổ. Trên bản Release chuẩn sau sửa, Tab tới **Bật Hiện nhanh** rồi tới checkbox Alt+Tab. Shift+Tab quay lại nút. Nút, checkbox và nhãn đọc được trong cây trợ năng, cùng nền hệ thống. |

Đối chiếu theo [khung Chế độ Desktop trong Figma](https://www.figma.com/design/f2YdZuXl84Rxt7ujsdbd93?node-id=2-27). DT-09 còn chờ lượt 150% DPI và Windows 11 25H2, ca kích thước hẹp, thao tác xuyên qua khoảng giữa các cụm và phiên phát nhạc đang hoạt động.

`cargo fmt --all -- --check`, `cargo check`, Clippy cho toàn bộ target, `cargo test` và build Release x64 MSVC đạt theo các lệnh ở lượt ngày 11/12. Bộ mặc định có 47 test đạt và 2 ca tương tác bỏ qua. Manifest trích từ EXE xác thực bằng `mt.exe`. EXE **1.678.336 byte**, tăng **1.536 byte** so với bản đã nhúng tài nguyên trước lượt này. Sửa giao diện không thêm crate, luồng hoặc bộ hẹn giờ. SHA-256 của EXE là `27DE403CA6FC3ED822D8359B82A91377C2513577587555F34DA3D7E84849405E`.

#### DT-09 · DPI, chiều ngang hẹp và điều khiển nhạc trên 26H2

Kiểm tra trên Windows 11 26H2 Pro x64 **26300.9974**. Dùng bản Release quan sát để nhận diện AppBar và bảng nổi, đọc kích thước Win32 và đặt cửa sổ nhận click bên dưới. Phiên phát thử dùng Media Session của Microsoft Edge với ba bài dựng từ tệp cục bộ. Đã thoát bản quan sát và đóng phiên nhạc thử.

| Phần | Kết quả trên 26H2 |
|---|---|
| DPI 150% | Màn hình **2558 × 1383**, 60 Hz. Win32 đọc **144 DPI**. Dải AppBar cao **72 px vật lý**, các cụm cao **60 px**, cụm giữa có tâm đúng giữa dải. Bảng là **629 × 522 px vật lý**. Lưới hai hàng, biểu tượng, văn bản, viền tiêu điểm và biểu tượng phát/tạm dừng đọc được. |
| Chiều ngang hẹp | Đổi màn hình thật sang **800 × 600**. Windows dùng **96 DPI** ở độ phân giải này. Ba cụm còn tách rời, các lối tắt phụ ẩn và vẫn thấy nút Điều khiển nhanh. Bảng mở và nằm trong màn hình. Giới hạn riêng cửa sổ thử ở **520 DIP** trên màn hình 144 DPI xác nhận cụm giữa ẩn, nút Điều khiển nhanh vẫn thấy và nhận tiêu điểm, và bảng vẫn nằm trong chiều ngang thử. Ở 520 DIP, bảng được mở bằng điểm mở của công cụ QA. Hoàn nguyên và xác nhận lại **2558 × 1383 ở 150%**, cùng các lối tắt phụ hiện trở lại. |
| Click xuyên khoảng trống | Điểm giữa hai cụm trái và giữa ở **(680, 108)** theo pixel vật lý nằm trong hình chữ nhật AppBar. `WindowFromPoint` trả HWND của cửa sổ phía dưới, và cửa sổ đó nhận `WM_LBUTTONUP` khi bấm. |
| Nhạc và tiêu điểm | Tạm dừng bài 2, phát lại, chuyển sang bài 3 bằng **Bài sau** rồi về bài 2 bằng **Bài trước**. Tên bài, nghệ sĩ và ký hiệu phát/tạm dừng cập nhật. Sau khi đóng phiên phát, mở lại bảng thấy **Chưa có trình phát** và ba nút nhạc khóa. Tái hiện bằng bàn phím: Space trên **Bài sau** làm tiêu điểm biến mất cả sau khi lệnh xong. Bản sửa giữ trạng thái khả dụng theo trình phát, chặn gửi thêm lệnh đang chờ và giữ tiêu điểm khi đổi bài hoặc tạm dừng. Đã thử lại bằng Space và Shift+Tab. |

Trên **Windows 11 25H2 x64**, DT-09 còn chờ đối chiếu ở 100% và 150%, thử chiều ngang hẹp, click xuyên khoảng trống, focus, tắt tiếng, phiên nhạc hoạt động và đóng phiên phát. Ghi bản dựng và KB của máy chạy.

Bản Release chuẩn qua `cargo fmt --all -- --check`, `cargo check`, Clippy, `cargo test` (47 đạt, 2 bỏ qua theo mặc định), build Release x64 MSVC và xác thực manifest bằng `mt.exe`. EXE **1.678.336 byte**, SHA-256 `37ECF873A7A7BEAD59AB7A3854376316DD3AF8E60C588570B0047079CC2CFC6E`.

## RAM, CPU và dung lượng trước đóng gói

Dùng bản release x64 có cùng cấu hình build. Ghi phiên bản Windows, KB, số bộ xử lý logic, RAM, DPI và các tiến trình ứng dụng. Đối với RAM và CPU, đợi trạng thái ổn định rồi lấy số đo trong 5 phút, lặp 3 lần và báo trung vị cùng giá trị cao nhất quan sát được. Với Explorer, giữ cùng số cửa sổ, thư mục và màn hình ở lượt đối chứng và lượt bật preset. Ghi riêng các lần Explorer đổi PID hoặc có hoạt động nền gây nhiễu. Đối chiếu số liệu với [mốc tham chiếu trong kế hoạch](./ke-hoach-trien-khai.md#ram-cpu-và-dung-lượng).

Ngày 05/12/2026 đã đo hai EXE x64 cùng mã nguồn cho phần dung lượng của PF-06 và hoàn thành ba lượt đối chứng 5 phút của PF-02 khi ứng dụng chưa chạy. PF-01, PF-04 và các trạng thái còn lại của PF-02 chờ phiên desktop có thể đưa ứng dụng về khay. Lượt PF-02 có preset bật cần thêm bản hỗ trợ preset Explorer. Chưa có bộ cài đã ký và chưa kiểm tra giao diện của bản tối ưu kích thước. [Số đo và cấu hình build](../benchmarks/2026-12-05-taskbar-resources.md)

### RAM

| Mã | Thao tác | Kết quả mong đợi |
|---|---|---|
| PF-01 | Đo `PrivateWorkingSetSize` và `PrivateUsage` của ứng dụng khi mở giao diện rồi thu về khay với Hiện nhanh và preset Explorer tắt. | Có số đo riêng ở hai trạng thái để đối chiếu với mục tiêu ở khay là 15 MiB RAM riêng và 25 MiB bộ nhớ riêng đã cam kết. |
| PF-02 | Đo `explorer.exe` khi ứng dụng chưa chạy, khi ứng dụng ở khay với preset tắt, khi bật preset và sau khôi phục. | Ghi RAM riêng và bộ nhớ riêng đã cam kết cho từng trạng thái. So phần tăng RAM riêng của Explorer khi bật preset với mốc 15 MiB. |
| PF-03 | Sau lượt làm nóng, lặp 20 vòng mở và đóng cửa sổ, bật và khôi phục preset. Lấy mẫu ở cùng trạng thái sau mỗi vòng. | RAM riêng, bộ nhớ riêng đã cam kết và số handle ổn định sau làm nóng. Có dữ liệu để điều tra nếu thấy tăng liên tục. |

### CPU khi chạy nền

| Mã | Thao tác | Kết quả mong đợi |
|---|---|---|
| PF-04 | Để ứng dụng chờ ở khay, tắt Hiện nhanh và preset Explorer. Tính CPU từ chênh lệch thời gian user và kernel trên cùng khoảng 5 phút. | So với mốc trung bình 0,5% của một bộ xử lý logic. Nếu có hoạt động lặp không giải thích được, lấy trace WPR/WPA để xác định nguồn. |
| PF-05 | Bật preset Explorer, đo khi chờ rồi thực hiện một lượt mở cửa sổ và chuyển tab như nhau ở trạng thái preset bật và tắt. | Có số đo cho ứng dụng và Explorer, đồng thời mở cửa sổ và chuyển tab vẫn phản hồi. Sau lượt thao tác, CPU trở lại mức chờ ổn định. |
| PF-07 | Đo CPU, GPU và RAM của tiến trình kết xuất ở ba trạng thái phát, tạm dừng và tắt, với cùng tệp nội dung và độ phân giải. | Có số đo cho từng trạng thái. Khi tạm dừng, RAM và tài nguyên GPU trở về gần mức vừa khởi động. Khi tắt, tiến trình không còn tồn tại. |
| PF-08 | Trên máy chạy pin, đo mức tiêu thụ trong 30 phút với hình nền động bật, hình nền động tạm dừng theo quy tắc pin, và hình nền động tắt. | Có ba số đo so sánh được. Quy tắc tạm dừng theo pin làm giảm mức tiêu thụ về gần lượt tắt. |

### Dung lượng

| Mã | Thao tác | Kết quả mong đợi |
|---|---|---|
| PF-06 | So bản release chuẩn với các cấu hình tối ưu kích thước. Ghi kích thước EXE, DLL, tài nguyên và runtime trong danh sách tệp sẽ đóng gói. Chạy kiểm tra nhanh trên ứng viên nhỏ hơn. | Có kích thước và cấu hình build đối chiếu được. Cấu hình được chọn đủ chức năng và còn PDB khớp bản build trong kho nội bộ. |

## Điều kiện cho phép đóng gói

- BA xác nhận các luồng áp dụng, khôi phục, chạy nền, thông báo trên bản chưa tương thích. QA chạy lại các ca quan trọng với cùng bản build ứng viên được bàn giao để đóng gói.

- Tất cả ca bắt buộc áp dụng cho bản phát hành phải đạt. Dừng đóng gói nếu Explorer hoặc Taskbar bị gián đoạn, áp dụng sai phạm vi, mất khả năng khôi phục, hoặc preset bắt buộc chưa hoạt động theo phạm vi đã thống nhất. Với lỗi nhỏ về hình thức, ghi ảnh hưởng và quyết định của BA/QA trước khi tiếp tục.

- Có bảng tổng hợp theo bản dựng Windows và danh sách lỗi còn mở. Mỗi lỗi đã sửa cần ca kiểm thử lại và hồi quy ở các luồng liên quan.
- Kèm dữ liệu độ phản hồi và danh sách bản dựng đạt **Hiện nhanh**. Phải có ít nhất một bản dựng 26H2 x64 đạt.
- Năm tùy chọn Taskbar của bản đầu phải đạt TS-01, TS-02 và TS-07 trên 26H2 x64 và các ca bổ sung nếu có khác biệt đáng kể. Ghi lý do cho từng mục chưa đạt.
- Đính kèm số đo của PF-01 đến PF-06. Đối chiếu mốc đề xuất với kết quả bản thử và ghi ngưỡng nghiệm thu đã chốt cùng lý do nếu phát hiện hồi quy tài nguyên.
- Với bản phát hành sau giai đoạn 1, đối chiếu ca bắt buộc với phạm vi trong bảng yêu cầu. Với hình nền động hoặc hiệu ứng nền taskbar, ghi danh sách bản dựng đã đạt trên Explorer thật và kết quả khi cơ chế không khả dụng.

## Kiểm tra sau khi có bộ cài đã ký

Xác minh chữ ký, nhà phát hành và dấu thời gian. Ghi SHA-256 của đúng gói đã ký để đối chiếu với gói dùng khi kiểm thử và phát hành. Trên máy thử sạch, dùng `citool.exe -lp` để xác nhận `VerifiedAndReputableDesktop` có `Is Currently Enforced` là `true`. Chạy lại cài đặt, khởi chạy, áp dụng tùy chọn Taskbar, khôi phục, thoát và gỡ cài đặt. Nếu một tệp bị chặn, đối chiếu với sự kiện `3077` trong nhật ký Code Integrity. Kết quả chức năng trước đóng gói và kết quả Smart App Control trên bộ cài có chữ ký là hai mốc nghiệm thu. [Quy trình kiểm thử Smart App Control](https://learn.microsoft.com/en-us/windows/apps/develop/smart-app-control/test-your-app-with-smart-app-control)

Trên từng bản dựng công bố hỗ trợ Hiện nhanh, bật **Hiện nhanh**, đo lại theo TB-13 trên ứng viên đã ký và tắt để xác nhận trở về tự ẩn của Windows.

Đo kích thước đúng bộ cài đã ký và tổng dung lượng tệp do ứng dụng cài trên máy sạch. So với hai mốc tham chiếu 10 MiB và 20 MiB. Ghi dữ liệu người dùng và log ở mục riêng để so sánh các lần phát hành.

## Kính mờ nền Windows

### Explorer thật trên 26300.10251 ngày 31/12/2026

Windows 11 26H2 x64, VMware, một màn hình 1920 × 1080, 96 DPI. Giao diện ứng dụng sáng, hiệu ứng trong suốt bật, tương phản cao tắt. Mã trên nền `d8c8a3a` cùng ba bản sửa GL-16 và GL-17 bên dưới. Chạy `./tools/test-explorer-glass.ps1 -Run` bằng Rust 1.101.0, MSVC x64, SDK 10.0.26100.0 và rust-lld. Dùng hồ sơ tạm và cửa sổ riêng chứa 40 tệp mẫu.

| Ca tự động | Kết quả |
|---|---|
| GL-15 | Đạt cả 50%, 20%, 80%. Danh sách và thanh bên cùng báo `captured: true`, `opaque: false`. Chuyển nền đen sang trắng cho C3 → F1, 9F → E9, E7 → F9. Mỗi lượt tháo đều trả nền trắng gốc và vật liệu 4. |
| GL-16 | Đạt ở 20%. `bar: true`, `held: false`, cả ba điểm chuyển 9F → E9. Tắt riêng thanh lệnh rồi tháo thành công. |
| GL-17 Home | Đạt ở 20%. Đúng định danh Home, `page: true`, `parts: 7`. Lần mở 139/144, sau thu nhỏ kích thước còn 760 × 480 rồi tăng lên 980 × 620 vẫn 139/144. |
| GL-17 Gallery | Đạt ở 20%. Đúng định danh Gallery, `page: true`, `parts: 27`. Trước và sau đổi kích thước đều 80/144. |

Cả bốn lượt đo trang đều có tiêu điểm, hai nền đối chứng hợp lệ, không giảm điểm và đạt ngưỡng trên 48/144. Hai trang đều tháo và trả vật liệu thành công. Tiến trình Explorer ban đầu vẫn chạy, cửa sổ mẫu đã đóng, thư mục mẫu đã dọn. Đã thấy cả hai lựa chọn thử nghiệm trong menu **Vẽ** của ứng dụng mở bằng `-Run`. DLL có thể còn trong bộ nhớ Explorer sau khi tháo.

**Lượt giao diện tối trên cùng máy ảo.** Giữ nguyên màu hệ thống, lưu giá trị `AppsUseLightTheme` rồi chuyển từ 1 sang 0. Chạy lại bốn phép thử của script bằng cùng gói Release trong thư mục mẫu mới. Đã đọc lại giá trị 1 sau khi hoàn tất.

| Ca tự động | Kết quả ở giao diện tối |
|---|---|
| GL-15 | Đạt. Nền ban đầu #191919, vật liệu 4. Ở mức 50%, 20%, 80%, cả hai vùng lần lượt cho 20 → 38, 21 → 3F, 1F → 31 trên nền đen và trắng (mỗi kênh RGB, hệ 16). Cả ba lần đều có `captured: true`, `mixed: false` và tháo thành công. |
| GL-16 | Đạt ở 20%. Cả ba điểm của thanh lệnh cho 22 → 40, `bar: true`, `held: false`. |
| GL-17 | Đạt ở 20%. Home 137/144 và Gallery 80/144, không đổi sau khi tăng kích thước. Cả hai báo `page: true` và `mixed: false`. |

**GL-15 và GL-16, buộc dừng ứng dụng.** Chạy hai lần với hồ sơ tạm, lần lượt lưu Trong Explorer và Cả thanh lệnh ở 20%. Mỗi lần mở một thư mục mẫu trước khi chạy ứng dụng, mở thêm một thư mục sau đó. Cả hai cửa sổ cùng tiến trình Explorer đều nhận DWM 3, đủ danh sách và thanh bên. `glass_status --ignored --nocapture` xác nhận `bar` theo chế độ, `held: false` và `mixed: false`.

Sau khi đối chiếu đường dẫn, PID và thời điểm khởi chạy của ứng dụng thử, dùng `Stop-Process -InputObject $app -Force`. Tính từ lúc bắt đầu yêu cầu dừng, lần đầu quan sát thấy cả hai cửa sổ trả DWM 4 và gỡ cả hai mốc là 37 ms với Trong Explorer và 32 ms với Cả thanh lệnh. Đây là số đo từng lượt, gồm cả thời gian gọi lệnh và lấy mẫu. Sau 2 giây, cả bốn lượt kiểm tra vẫn giữ đúng HWND và PID, `glass_status` không còn khung gắn DLL, `inspect_glass_layout` báo `backdrop=Some(4) saved=None panes=false`. Không yêu cầu khởi động lại Explorer. Chưa đo thời điểm từng điểm ảnh được vẽ lại.

**GL-06 đến GL-08, bảng hệ thống thật.** Dùng cùng `glass-test.exe` với hồ sơ riêng, chạy `shell_glass_live_round_trip` cho Start và Quick, `notification_live_round_trip` cho Notifications, mỗi lệnh kèm `--ignored --nocapture --test-threads=1`.

- Start báo đã áp dụng, đang trả và đã trả (1 → 2 → 3). Win+A hết hạn 20 giây khi chưa mở bảng, trả `UNAVAILABLE` (2 → 4). Chạy lại và mở bảng từ cụm âm lượng trên thanh tác vụ trong thời hạn GL-06, nhận 1 → 2 → 3 và đạt sau 8,14 giây. Chưa xác nhận GL-18 qua nhiều chủ đề.
- Win+N đạt ở 96 DPI với ba cặp màu và bán kính 65%/0 DIP, 65%/24 DIP và 0%/24 DIP. Mỗi lần có hai lớp sau bảng, cho phép nhấp xuyên, alpha lần lượt 165, 255 và 255. Sau mỗi lần trả đều còn 0 lớp. Chưa đo ở 144 DPI hay đo chuyển sắc và tải GPU.

**GL-19 và phần RAM của GL-16, đo thăm dò trong một phiên đăng nhập.** Lượt đầu chạy từng thư mục bằng `explorer.exe` tạo nhiều tiến trình và bị gián đoạn ở chế độ Trong Explorer sau 30 cửa sổ. Loại số đo này. Chạy lại từ đầu bằng `Shell.Application.Open` trên cùng PID Explorer, mỗi chế độ dùng một cửa sổ giữ mở và một hồ sơ riêng khi chạy ứng dụng. Với mỗi cửa sổ mới, xác nhận vật liệu và hai vùng ở chế độ kính, sau đó đóng đúng cửa sổ mẫu. Ghi tổng `PrivateMemorySize64` và `HandleCount` của mọi explorer.exe sau 60 giây ở mỗi mốc 20, 40 và 50. Kính ở 20%. Đơn vị RAM là MiB, tính chênh lệch trước khi làm tròn.

| Chế độ theo thứ tự chạy | Ban đầu | Sau 20 | Sau 40 | Tăng sau 40 | Handle đầu → sau 40 |
|---|---:|---:|---:|---:|---:|
| Tắt ứng dụng | 176,21 | 213,26 | 220,68 | +44,47 | 5.265 → 5.925 |
| Trong Explorer | 217,98 | 219,73 | 233,80 | +15,82 | 6.065 → 6.812 |
| Cả thanh lệnh | 234,45 | 238,04 | 239,08 | +4,63 | 6.971 → 7.675 |

Sau 50 cửa sổ với Cả thanh lệnh còn 231,04 MiB và 7.883 handle. Ở mốc 40, RAM riêng của ứng dụng là 2,12 MiB với Trong Explorer và 2,11 MiB với Cả thanh lệnh. Mức tăng của Explorer ở hai chế độ thấp hơn đối chứng 28,65 và 39,84 MiB. Cùng PID đã nạp DLL trước đó, bộ nhớ đệm và tài nguyên có thể tích lũy giữa các lượt. Không suy ra bật kính tiết kiệm RAM. Cả ba lượt đều tăng số handle. Khoảng 10 giây sau khi đóng các cửa sổ mẫu cuối cùng còn 7.486 handle. Cần tách ảnh hưởng của công cụ đo và lặp lại ở ba phiên đăng nhập riêng để nghiệm thu ngưỡng 15 MiB.

Buộc dừng ứng dụng sau mỗi lượt bật kính với hai cửa sổ mẫu còn mở. Cả hai lượt đều có `held: false`, gỡ mốc và trả DWM 4 trên cùng HWND và PID, quan sát được sau 35 ms (Trong Explorer, 40 cửa sổ) và 41 ms (Cả thanh lệnh, 50 cửa sổ).

**GL-20, trạng thái khi đổi chủ đề.** Năm cửa sổ thư mục mẫu ở Details, chuyển màu ứng dụng xen kẽ 20 lần khi tắt ứng dụng rồi 20 lần với Cả thanh lệnh 20%. Đợi 5 giây sau khi phát thông báo đổi màu rồi đọc trạng thái. Đóng và mở lại cửa sổ thứ năm sau các lượt 5, 10 và 15 ở cả hai chế độ. Một cửa sổ thu nhỏ từ lượt 3 trong đối chứng và từ lượt 1 khi bật kính.

- Cờ giao diện tối của khung DWM khớp 100/100 ở mỗi chế độ. Khi bật kính, cả 100 lần đọc đều có DWM 3, đủ danh sách và cây thư mục, `bar: true`, `mixed: false` và `held: false`. Các bộ đếm `reminders` và `repairs` đều bằng 0. Chưa đo độ tương phản từng nhóm chữ trên nền đen và trắng hay thử chuyển thẻ trong chuỗi. Không dùng cờ DWM để suy ra màu từng vùng ở đối chứng.
- Buộc dừng ứng dụng sau lượt 20. Sau 141 ms đã quan sát được cả năm cửa sổ trả DWM 4 và gỡ mốc, kể cả cửa sổ thu nhỏ. Kiểm tra sau 2 giây vẫn giữ nguyên HWND và PID.

**GL-17, thoát trên Home và Gallery ở giao diện tối.** Hai cửa sổ từ thư mục mẫu đi tới Home và Gallery, trở về thư mục rồi mở hai trang theo thứ tự ngược lại. Trên trang có `page: true`, về thư mục có đủ hai vùng và `page: false`. Thanh lệnh ở cả hai cửa sổ đều có kính. Buộc dừng ứng dụng khi đang mở đồng thời hai trang. Quan sát cả hai trả DWM 4 và gỡ mốc sau 91 ms. Sau 2 giây vẫn đúng PID và giao diện tối. Đã đóng các cửa sổ thử và trả màu ứng dụng về sáng.

**Trạng thái cuối phiên.** Sau các lượt đổi màu, Win+A và Home/Gallery, đã dọn 9 bộ tệp mẫu. Chỉ còn cửa sổ Explorer thu nhỏ ban đầu, DWM 4, không có mốc và không còn khung nào báo gắn kính. Màu ứng dụng, màu hệ thống và hiệu ứng trong suốt đều về giá trị ban đầu là 1. Tiến trình Explorer ban đầu còn 294,50 MiB và 8.527 handle. Đây là số đo sau nhiều loại thao tác liên tiếp, cần theo dõi riêng với phiên đối chứng sạch để xác định nguồn tăng tài nguyên.

Cần kiểm tra chuyển thẻ, thao tác tệp, nhiều màn hình khác DPI, các phần còn thiếu của GL-18 đến GL-20 và thử lại trên 26300.9974. Chưa thêm bản dựng vào `native::VERIFIED`.

### GL-19 dài hạn theo phiên đăng nhập trên 26300.10251

Ngày 31/12/2026, Windows 11 26H2 x64 trên VMware. Phiên 1 là phiên Windows hiện tại với Explorer đã khởi động lại, không nạp DLL thử và không chạy CustomizeWindows. Có một cửa sổ thư mục đã thu nhỏ trước khi đo. Giữ một cửa sổ mẫu làm mốc, mở và đóng thêm 6 đợt × 20 cửa sổ. Mỗi thư mục mẫu có 40 tệp. Đo Private Bytes và handle sau 60 giây nghỉ mỗi đợt. Một PID Explorer xuyên suốt, 42 mốc ghi trong CSV ngoài kho.

| Cửa sổ đã đóng | 0 | 20 | 40 | 60 | 80 | 100 | 120 |
|---|---:|---:|---:|---:|---:|---:|---:|
| RAM riêng (MiB) | 108,17 | 150,84 | 147,21 | 174,62 | 175,18 | 178,07 | 171,81 |
| Handle | 4.134 | 4.324 | 4.704 | 5.134 | 5.545 | 5.977 | 6.382 |

Mốc 40 tăng 39,04 MiB và 570 handle so với đầu lượt. Từ 40 đến 120 tăng thêm 24,61 MiB và 1.678 handle. GDI giữ ở 251 từ mốc 20 đến 120. Đợi thêm 120 giây rồi đóng cửa sổ mẫu cố định. Sau 180 giây không còn cửa sổ mẫu, RAM riêng từ 86,81 lên 169,31 MiB và handle từ 3.232 lên 5.779 so với trước khi mở mẫu. Đây là mức tăng còn lại ở đối chứng, chưa xác nhận nguyên nhân hoặc rò rỉ do ứng dụng.

Phiên 2 (Trong Explorer) và phiên 3 (Cả thanh lệnh) chờ hai lần đăng nhập Windows khác nhau. Kiểm tra mã đăng nhập riêng, cùng bộ Release và đúng DLL đã nạp. So mức tăng ở 40 cửa sổ với đối chứng theo ngưỡng 15 MiB. Đối chiếu riêng chênh lệch 40 → 120 và chênh lệch trước khi mở mẫu → 180 giây sau khi đóng hết mẫu. Không trộn số liệu của ba PID trong cùng phiên ở mục dưới vào phép đo này.

### Đối chứng handle và RAM trên 26300.10251

Ngày 31/12/2026, Windows 11 26H2 x64 trên VMware. Đo lại GL-15, GL-16 và GL-19 sau khi thấy số handle tăng trong phiên trước.

**Phân tách nguyên nhân.** Ép công cụ PowerShell thu gom các đối tượng COM sau 12 cửa sổ không làm thay đổi ngay số handle của Explorer (9.534 trước và sau). Đã khởi động lại Explorer giữa các chế độ và kiểm tra chưa nạp `customize_explorer_glass.dll`. Khi ứng dụng chưa chạy, sau 40 cửa sổ số handle loại Process tăng từ 16 lên 56, Composition từ 21 lên 61. Đây là số handle trong một tiến trình, không phải số tiến trình Explorer. Trong một phép đối chứng bổ sung, dùng tên thư mục mẫu duy nhất để xác nhận đúng cửa sổ mới, đóng bằng `WM_CLOSE` thay cho đọc `Document` và gọi `Quit`. Sau 12 cửa sổ và 12 giây chờ, Process tăng 60 → 72 và Composition tăng 62 → 74. Mẫu tăng này tái hiện độc lập với DLL và cách đóng cửa sổ. Chưa xác định thành phần nội bộ nào giữ từng handle.

**Hai đường giữ tài nguyên trong DLL.**

- Sau thông báo gỡ của WinUI, nếu không còn khung vẽ thì không có lượt `show` tiếp theo để dọn danh sách. Trước sửa, `idle_reports_discard_removed_elements_without_another_paint` còn 50 mục nền sau 50 lần gỡ. Sau sửa, cả hai danh sách trả hết dung lượng khi trống. `idle_cleanup_preserves_rollback_and_reused_handles` xác nhận giữ được cọ chờ trả và phần tử mới dùng cùng mã.
- Nếu tạo luồng chờ thất bại sau khi mở tiến trình, handle thô không được đóng. Chuyển sang `OwnedHandle` và chỉ ghi nhận chủ sở hữu khi khởi tạo thành công. `failed_owner_wait_cannot_publish_a_frame_or_poison_a_retry` thử PID không hợp lệ và thử lại. Chưa ép Windows từ chối tạo luồng. Không quy mức tăng trong phiên cũ cho hai lỗi này.

**Cách đo.** Dùng bản Release, một PID Explorer mới cho mỗi chế độ trong cùng phiên đăng nhập. Kiểm tra đường dẫn DLL đã nạp ở hai chế độ kính. Mở sẵn một thư mục 40 tệp mẫu, chờ 9 giây sau khi đạt trạng thái yêu cầu. Mở từng cửa sổ khác bằng `Shell.Application.Open`, kiểm tra PID, đường dẫn, vật liệu và hai vùng kính khi bật, đóng đúng cửa sổ và đợi HWND biến mất. Đọc `PrivateMemorySize64`, `HandleCount` và `GetGuiResources` sau 60 giây nghỉ ở các mốc 20 và 40. Phân nhóm loại handle từ số đếm trong ảnh chụp bảng handle tại chỗ, không lưu giá trị handle, nội dung hay tên đối tượng.

**Kiểm tra mã nguồn.** `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings`, `cargo test --workspace --locked --target x86_64-pc-windows-msvc` và cùng lệnh với `--release`. Mỗi cấu hình đạt 198, bỏ qua 18 ca cần môi trường riêng. `cargo build --release --locked --workspace --target x86_64-pc-windows-msvc` tạo DLL 285.696 byte so với 282.624 byte trước sửa, tăng 3 KiB. Không thêm phụ thuộc.

**Kết quả bản cuối.** Private Bytes tính bằng MiB. Mức tăng tính từ số đã làm tròn đến hai chữ số thập phân. Mỗi dòng dùng tiến trình Explorer khác nhau, cùng bản Windows, chủ đề sáng và mức màu 20% khi bật kính.

| Chế độ | Ban đầu | Sau 20 | Sau 40 | Tăng sau 40 | Handle ban đầu → sau 40 | Tăng handle |
|---|---:|---:|---:|---:|---:|---:|
| Tắt ứng dụng, chưa nạp DLL | 98,39 | 151,50 | 152,21 | +53,82 | 4.080 → 4.444 | +364 |
| Trong Explorer | 98,76 | 145,57 | 148,47 | +49,71 | 4.124 → 4.413 | +289 |
| Cả thanh lệnh | 100,15 | 156,75 | 152,96 | +52,81 | 4.136 → 4.418 | +282 |

- Ở mốc 40, cả ba lượt đều tăng 40 handle Process, 40 Composition và 40 IoCompletionReserve. WaitCompletionPacket tăng lần lượt 273, 271, 270. Tổng handle còn phụ thuộc các nhóm khác và số luồng thay đổi khi Explorer rảnh. Không thấy mức tăng riêng theo từng cửa sổ do bật kính trong phép đo này. Không đóng hộ handle của Explorer.
- Phần lớn RAM tăng trong 20 cửa sổ đầu, kể cả khi chưa nạp DLL. Từ 20 đến 40, RAM thay đổi lần lượt +0,71, +2,90 và −3,79 MiB. So với đối chứng, mức tăng sau 40 cửa sổ của hai chế độ kính thấp hơn 4,11 và 1,01 MiB. Đây là một lượt cho mỗi chế độ, chưa thay thế ba phiên đăng nhập độc lập của GL-19 và chưa chứng minh hết rò rỉ dài hạn.
- Cả thanh lệnh sau 50 cửa sổ và 60 giây nghỉ còn 164,59 MiB và 4.625 handle. Không phát hiện `held` hoặc `mixed` khi xác nhận từng cửa sổ mới. Sau phép đo, buộc dừng ứng dụng khi có hai cửa sổ. Quan sát cả hai trả DWM 4 và gỡ hai mốc trong 41 ms với Trong Explorer và 56 ms với Cả thanh lệnh. PID và HWND không đổi khi kiểm tra lại sau 2 giây.
- Sau khi đóng hết cửa sổ thử và chờ 10 giây, Explorer còn 142,33 MiB và 3.826 handle khi tắt ứng dụng, 143,92 MiB và 3.816 handle với Trong Explorer, 138,50 MiB và 4.018 handle với Cả thanh lệnh. Lượt cuối có thêm 10 cửa sổ. Các số sau khi đóng chỉ để theo dõi vì số cửa sổ đã mở khác nhau.

**Hồi quy sau sửa.** Chạy `./tools/test-explorer-glass.ps1` trên bản Release cuối. GL-15, GL-16 và GL-17 đều đạt. Thanh lệnh báo `bar: true`, `held: false`, `mixed: false`. Home 139/144 và Gallery 80/144, không giảm sau khi đổi kích thước. Đã kiểm tra lại `glass_status --ignored --nocapture` sau khi dọn các cửa sổ mẫu, không còn khung nào báo gắn kính.

### Giai đoạn 1 ngày 31/12/2026 — kiểm thử biệt lập

Windows 11 26H2 x64 **26300.10251**, một màn hình 1920 × 1080, 96 DPI. Nền `d8c8a3a`, Rust 1.101.0, SDK 10.0.26100.0, `rust-lld` vì thiếu `link.exe` x64. Dùng `LOCALAPPDATA` riêng cho tiến trình thử. Không nạp DLL vào Explorer hoặc các bảng thật, không đổi chủ đề Windows. Không có kết quả mới trên 26300.9974.

| Ca | Bằng chứng trước sửa | Phần dùng lại và cách kiểm tra | Kết quả và phần còn thiếu |
|---|---|---|---|
| GL-17, Grid | Báo con 11 của cha 10, con 21 của cha 20, gỡ 11, thêm 12 dưới 10. Danh sách vẫn có 11 đứng trước 12. | Chuyển [quy tắc Remove của Windhawk](../../THIRD_PARTY_NOTICES.md) vào `explorer_glass.rs` và `bar.rs`. Mô phỏng callback chỉ có handle, gỡ cha, gỡ lặp và dùng lại handle giữa lượt quét. | Ghép 12, giữ 21, đăng ký cũ hết hiệu lực. Chưa xác định đây có phải nguyên nhân 0/144 của bản 11. Cần kiểm tra đọc lại cọ, trả cọ và nền GDI cha trên Explorer thật. |
| GL-17, phép đo | `verdict` trả Ok khi 144 điểm thay đổi dù mất tiêu điểm. Hai lưới khác độ dài có thể bị cắt khi ghép. | `glass/lab.rs` kiểm tra tiêu điểm trước và sau lấy mẫu, đủ điểm trên hai nền, thử tối đa ba lần. `glass.rs` hỏi lại trạng thái sau mỗi lưới. | Mất tiêu điểm, bị che, thiếu mẫu trả INCONCLUSIVE. 48/144 trượt, 49/144 đạt. Từ 96 xuống 78 đạt, xuống 77 trượt. Cần đo cả Home và Gallery thật. |
| GL-18, Start và Win+A | Ca XAML riêng giả định luôn đọc được `SystemUsesLightTheme`. Khi không có giá trị, ca thử đòi thay cọ dù chưa biết chủ đề. | `taskbar_xaml/brush.rs` thử Border và Grid ở từng mức màu. Truyền chủ đề cho ca thử, giữ cách đọc thật khi chạy ứng dụng. | Đạt khi thiếu thông tin, cùng chủ đề, sáng sang tối, tối sang sáng và bật lại. Chưa đối chiếu chữ trên bảng thật. |
| GL-07, Win+N | Cần phân biệt phép đo bán kính với kết quả trên bảng thật. | Cửa sổ riêng chạy ba vòng tạo và hủy bộ kết xuất. Thử thêm mẫu đen trắng ở mức 20%. | Đạt cả hai ca. Hai đầu mẫu tối 0 và 204, sáng 51 và 255. Bán kính 12, 24, 36, 48 DIP cho tổng độ tương phản lần lượt 142, 140, 134, 128. |

Đạt 192 ca mặc định (core 75, DLL Explorer 3, XAML 10, ứng dụng 104). Có 18 ca đánh dấu bỏ qua, trong đó 3 ca đã chạy riêng và đạt. Đã dùng `then_some` trong `desktop/paint.rs` để qua Clippy 1.101.0. Lệnh kiểm tra cuối đều đạt.

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings
cargo clippy --release --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings
cargo test --workspace --locked --target x86_64-pc-windows-msvc
cargo build --release --workspace --locked --target x86_64-pc-windows-msvc
./tools/test-start-glass.ps1
cargo test --locked --target x86_64-pc-windows-msvc -p customize-windows --bin customize-windows notification_composition_on_private_windows -- --ignored --nocapture
cargo test --locked --target x86_64-pc-windows-msvc -p customize-windows --bin customize-windows notification_radius_on_test_edge -- --ignored --nocapture
```

So cùng toolchain trước và sau, DLL Explorer 275.968 → 281.600 byte, EXE 1.711.616 → 1.712.128 byte, DLL XAML giữ 211.968 byte. Thêm trạng thái theo handle nền và control trên từng luồng, thêm lượt đọc khi thay cọ và dọn khi gỡ phần tử. Không thêm crate, luồng hay hẹn giờ định kỳ. Chưa đo RAM, CPU hoặc handle của Explorer thật theo GL-19 và PF-02.

**Còn chờ trên máy thử có snapshot.** Chạy GL-15 → GL-16 → GL-17 trên 26300.9974 rồi 26300.10251, giữ kết quả từng trang trước và sau đổi kích thước. Khi INCONCLUSIVE, bỏ vật che, đưa cửa sổ lên trước và chạy lại. Khi thanh lệnh trong nhưng trang đặc, so `parts`, `page`, bản đồ 12 × 12 và lớp cửa sổ cha. Thử chuyển tab, thu nhỏ và khôi phục, đổi chủ đề, tắt và thoát. Chạy GL-18, GL-19, GL-20 và kiểm tra Win+N trên các bảng thật. Chưa mở khóa `native::VERIFIED`.

### Rà soát bổ sung ngày 31/12/2026

Trên cùng máy 26300.10251, chạy lại chương trình kiểm thử của `customize-explorer-glass` 100 lần với `--test-threads=1` và 100 lần với `--test-threads=3`. Trước sửa có 0 và 22 lượt lỗi. Ca cố ý gây panic đã vô hiệu hóa callback của ca khác. Sau khi dùng cờ riêng cho ca panic trong `lib.rs`, có 0 lượt lỗi ở cả hai cấu hình. Chạy lại 192 ca mặc định, hai ca riêng về XAML và composition, fmt, Clippy Debug/Release và build Release đều đạt.

Ba ca âm tính dưới đây chạy riêng trên các hàm Rust trích từ bản đang sửa, ngoài 192 ca mặc định. Chưa chạy trên Explorer thật.

| Ca | Tái hiện biệt lập | Kết quả trước khi sửa |
|---|---|---|
| GL-16, GL-17 | Giả lập cọ gốc 44, áp cọ 77, cho lần ghi khôi phục đầu tiên thất bại rồi cho phép ghi và gọi lại `Frame::restore_bar`. | Vẫn là 77. Lần đầu đã tắt cờ `bar` nên lần sau bỏ qua. Đối chứng trả bình thường và giữ cọ bên ngoài đều đạt. Cần xác nhận hoàn tác trước khi báo tháo thành công. |
| GL-17 | Gọi `bar_part` với Grid tên `UnrelatedLayout` bên trong GalleryViewControl. | Nhận `GalleryFrame` dù quy tắc suy từ cha chỉ dành cho Grid không tên. |
| GL-17 | Hai lượt đủ 144 điểm, có tiêu điểm. Thanh lệnh sáng lên từ 32 đến 224 khi đổi nền đen sang trắng, toàn bộ điểm của trang tối đi từ 224 xuống 32. | `verdict` báo đạt do dùng trị tuyệt đối. Cần phân biệt đúng chiều thay đổi độ sáng. |

**Kết quả sau sửa trên 26300.10251.** Đã thêm ca hồi quy vào core, DLL và ứng dụng. Kiểm thử biệt lập trên cùng cấu hình 96 DPI, một màn hình.

- GL-16 và GL-17. `failed_bar_restore_can_be_retried_without_reapplying_glass` xác nhận khung ngừng áp cọ, từ chối khôi phục lồng nhau, thử lại được và dừng sau khi thành công. Sáu ca riêng trên hàm Rust với đối tượng WinUI giả đều đạt. Lỗi ghi lần đầu giữ 77, lần sau trả 44. Khi cọ ngoài là 88, giữ 88 kể cả khi xuất hiện giữa hai lượt. Đã thử lỗi đọc tạm thời, lỗi nhận diện đối tượng và mất kết quả đọc lại sau ghi.
- GL-17. `named_grid_cannot_take_the_place_of_an_unnamed_child` chọn Grid không tên 12 dù Grid tên lạ 11 đến trước. `only_the_backgrounds_of_the_command_bar_are_selected` vẫn nhận các tên hợp lệ. `a_darker_page_on_white_does_not_prove_glass` loại chiều 224 → 32. Khi thanh lệnh cũng tối đi, phép đo trả INCONCLUSIVE. GL-15, GL-16 và GL-17 cùng yêu cầu kênh đỏ tăng trên 4 đơn vị khi chuyển từ nền đen sang trắng. Loại giá trị đọc điểm ảnh lỗi.
- Chạy lại các lệnh ở mục kiểm thử biệt lập phía trên. Format, Clippy Debug và Release, build Release, 195 ca mặc định (core 76, DLL Explorer 4, XAML 10, ứng dụng 105) và 3 ca riêng đều đạt. Còn 15 ca đánh dấu bỏ qua chưa chạy. Chương trình kiểm thử DLL đạt 100/100 lượt ở mỗi cấu hình 1 luồng và 3 luồng.
- So với lần kiểm tra trước sửa, DLL Explorer tăng từ 281.600 lên 282.624 byte. EXE giữ 1.712.128 byte và DLL XAML giữ 211.968 byte. Không thêm phụ thuộc, luồng hay bộ hẹn giờ. Chưa đo RAM và CPU của Explorer thật.

Trên máy thử có snapshot, bổ sung thao tác **Trả nền gốc** hai lần khi gặp lỗi, kiểm tra mốc vẫn còn ở lượt lỗi và mất sau lượt thành công. Thử tắt riêng thanh lệnh rồi tắt toàn bộ, chuyển chế độ vẽ và kết thúc ứng dụng đột ngột. Chưa xác nhận các thao tác này trên Explorer thật, chưa mở khóa bản dựng.

### Lịch sử thử nghiệm Explorer

**DLL vẽ trong Explorer ngày 25/12/2026.** Chạy trên Linux với Wine 9.0, Rust 1.97.1 cho target windows-gnu, và một host giả tên explorer.exe có cùng tên lớp cửa sổ, vẽ bằng GDI và AlphaBlend. Host giả không thay cho duser, dui70, DWM và XAML thật.

- Đạt fmt và Clippy cho x86_64-pc-windows-msvc ở Debug và Release. Test workspace chạy trên Wine: core 63 ca, DLL 1 ca, XAML 9 ca, ứng dụng 100/102 ca. Hai ca biểu tượng không đạt vì môi trường đó dùng tệp biểu tượng trống.
- So từng điểm ảnh của danh sách 640 × 380 với công thức viết riêng, khớp toàn bộ khi gắn, rê chuột, chọn, cuộn bằng ScrollWindowEx, đổi 20 thư mục, đổi mức màu, đổi sáng tối, ẩn và hiện tab. Đạt cả khi chặn được BeginPaint và khi phải chỉnh sau.
- Tháo ra trả đúng điểm ảnh gốc. 16.000 lượt vẽ và 200 lần gắn tháo không lỗi. Hai cửa sổ trên hai luồng, 400 vòng gắn tháo chồng nhau trong lúc vẽ không lỗi. Kết thúc đột ngột ứng dụng thì DLL tự trả nền, lề và vật liệu.
- Chạy trọn luồng trên giao diện với dwmapi giả: chọn cách vẽ, Áp dụng, đổi qua lại, Trả nền gốc, mở lại, bỏ biến thử nghiệm.
- Vẽ lại cả vùng 640 × 380 mất 0,82 ms khi không có DLL và 1,71 ms khi có, trên máy Linux 2 nhân.
- **Phần tự động của GL-15 đạt trên Windows 26300.9974 thật**, Explorer sáng, vật liệu gốc 4. Dùng bản build sẵn từ `5b20a4f` cho windows-gnu, script làm cùng các bước với `tools/test-explorer-glass.ps1` nhưng bỏ bước biên dịch. Danh sách và thanh bên đều nhận diện được, `captured: true`, không có khung `opaque`. Màu nền hai khung khớp công thức ở mức 50, 0 và 80. Đổi nền phía sau từ đen sang trắng làm khung đổi C3 → F1, 87 → E3 và E7 → F9. Tháo ra trả đúng nền và vật liệu gốc cả ba lần.
- **Ảnh chụp trên 26300.9974 ngày 25/12/2026** là cách vẽ Bên ngoài: chữ ClearType giữ ruột trắng, dòng vừa rê chuột và thanh trạng thái còn điểm ảnh gốc. Ảnh cho thấy Explorer dùng ClearType, điều host giả trước đó không mô phỏng. DLL vì vậy để lại viền màu quanh chữ, làm chữ trên dòng đang chọn bị nhòe, và coi hàng tiêu đề cột là ảnh.
- Đã sửa trong `glass_ink`: gộp ba kênh ClearType thành một độ phủ theo màu quanh điểm ảnh, giữ độ phủ của vùng chọn dưới chữ, xử lý SysHeader32 mà không dựa vào alpha. `Status` thêm cờ `flat` khi danh sách hoặc thanh bên không có alpha. Host giả có thêm ClearType, dòng chọn màu đặc và hàng tiêu đề. Khớp từng điểm ảnh với công thức viết riêng ở sáng, tối, cuộn và mức 0, 50. Core 67, DLL 1, XAML 9, ứng dụng 102 ca đạt trên Wine. Vẽ lại 640 × 380 mất 1,63 ms.
- **Ảnh chụp với DLL trên 26300.9974, giao diện sáng, mức 0**: danh sách, thanh bên, tiêu đề nhóm và thanh trạng thái là kính, chữ không còn viền trắng. Còn trắng đặc: ô tiêu đề cột, vạch chia giữa thanh bên và danh sách, thanh lệnh New/Sort/View. Hai mục đầu là ảnh có alpha 255 do Explorer vẽ trong cùng khung, thanh lệnh là XAML và nằm ngoài DLL.
- Đã sửa ô tiêu đề (vùng đặc chạm góc trên trái của danh sách, `header_rows`) và vạch chia (khe tối đa 32 px giữa hai khung, `divider_in`). Host giả vẽ hai phần này như Explorer: DLL trước để trắng, DLL mới khớp công thức ở sáng, tối, rê chuột, chọn, đổi thư mục, mức 0 và 50. Core 68, DLL 1, XAML 9, ứng dụng 102 ca đạt trên Wine. Vẽ lại 640 × 380 mất 1,53 ms. Chưa chạy phần sửa này trên Windows thật.
- **Thanh New, Sort, View ngày 25/12/2026.** Thêm chế độ thứ ba ở mục **Vẽ**, mặc định tắt. Thử trên Wine với một WinUI giả lập viết theo thứ tự hàm trong Microsoft.UI.winmd, có đếm tham chiếu và kiểm tra luồng: nối ở cổng thứ 7, áp dụng, đổi mức, đổi sáng tối, Explorer đặt lại nền, thêm và đóng 31 thẻ, tắt, bật lại, tháo DLL, ứng dụng bị kết thúc đột ngột, Explorer không có WinUI. Không gọi sai hàm, không còn tham chiếu thừa. Phần nền dưới thanh khớp từng điểm ảnh. Đi hết luồng trên giao diện. Core 70, DLL 1, XAML 9, ứng dụng 102 ca đạt trên Wine. **Chưa chạy trên Windows thật**, WinUI giả lập không thay được bản thật.
- **Ảnh chụp bản 4 trên 26300.9974**: hàng tiêu đề cột và vạch chia đã là kính, thanh New, Sort, View vẫn trắng. Kích thước ket-qua.txt khớp với GL-16 đạt, tức Explorer đã nhận nền mới, nhưng GL-16 lúc đó chưa đo màu nhìn thấy. Chưa rõ người thử đã chọn mục mới hay chưa.
- Bản 5 dọn nền trắng của ShellTabWindowClass và DUIViewWndClassName ở dải dưới thanh (`clear_under`), vì GDI để alpha 0 và DWM cộng màu trắng đó vào kính. Host giả có dải trắng này: bản 4 để trắng, bản 5 trong, kể cả sau khi Explorer xóa nền và vẽ lại. GL-16 giờ đo màu của thanh trên nền đen và trắng, in từng lớp cửa sổ bên dưới nếu thanh không đổi theo nền. Core 70, DLL 1, XAML 9, ứng dụng 102 ca đạt trên Wine. Chưa chạy trên Windows thật.
- **Người dùng xác nhận File Explorer đã ổn trên 26300.9974**, gồm cả thanh New, Sort, View. Chưa có ket-qua.txt của bản 5 và chưa làm các bước tay bên dưới.
- **Báo cáo bản 6 trên 26300.9974, chưa đạt để phát hành.** Đạt 4/7: cuộn và nội dung, đổi tên và kéo thả, ngăn chi tiết và menu, kết thúc ứng dụng đột ngột (gỡ mốc sau 102 ms, nền đặc trở lại sau 1,9 s). Bốn vùng của Explorer đều chênh 92 mức giữa nền đen và trắng. Không có crash. Không đạt: chữ ở danh sách và tiêu đề cột khó đọc trong giao diện tối, trả nền Start và Win+A trong giao diện tối để lại chữ trắng trên nền sáng, Home và Gallery còn trắng đặc. Explorer dùng khoảng 235 MiB Private Bytes sau khi đóng cửa sổ thử, chưa có số nền để kết luận rò rỉ. Độ nhòe của Win+N chưa đo.
- **Bản 7 ngày 25/12/2026.** Sửa ba lỗi trên. Chữ giao diện tối có hai nguyên nhân: kính quá trong khi phía sau là nền trắng (tính từ số đo thật), và DLL giữ màu nền sáng cũ khi chữ trắng chiếm hơn 2% vùng (tái hiện được bằng bản 6 trên host giả với chữ dày, chưa xác nhận là đã xảy ra trên máy thật). Host giả có thêm trang Home, Gallery và lượt đổi sáng tối chỉ báo cửa sổ ngoài. Core 73, DLL 1, XAML 10, ứng dụng 102 ca đạt trên Wine, Clippy MSVC Debug và Release đạt. Các kịch bản danh sách, thanh lệnh, trang, đổi chủ đề, kết thúc đột ngột và giao diện đạt. Kịch bản tiêu đề cột vẫn báo lệch 4.512 điểm ở lượt cuộn, giống bản 6, do cách host giả cuộn. Vẽ lại 640 × 380 mất 1,70 ms, không có DLL 0,84 ms. **Chưa chạy trên Windows thật.** Phần trả nền Start và Win+A chỉ có ca kiểm tra quy tắc, vì Wine không có XAML hệ thống.
- **Báo cáo bản 7 trên 26300.9974.** Đạt GL-15, GL-16, Home (140 đến 144 trên 144 điểm), chữ giao diện tối trên nền trắng (tên tệp 9,74:1, ngày và tiêu đề 7,59:1), Start và Win+A đọc được ở bốn lượt bật tắt, cuộn, đổi tên, kéo thả, menu, kết thúc đột ngột (thuộc tính gốc sau 50 ms). Không có crash. Không đạt: Gallery thật 0/144 điểm ở cả bốn cấu hình. GL-17 báo đạt nhầm vì định danh Gallery trong script sai, script đo lại trang Home. RAM: 20 cửa sổ làm Explorer tăng 46,30 MiB ở Trong Explorer và 302,91 MiB ở Cả thanh lệnh, chưa có nhóm tắt kính để so.
- **Bản 8 ngày 25/12/2026.** Nguyên nhân cả hai lỗi đọc được trong mã nguồn WinUI. WinUI giả lập trước đó báo cha trước con và không giữ tham chiếu, nên không lộ lỗi. Sau khi sửa cho giống bản thật, bản 7 để lớp ngoài của Gallery trắng và giữ 428 phần tử sau 40 cửa sổ, bản 8 làm trong cả hai lớp và trở về 8 phần tử. Riêng phần vẽ của DLL không làm tăng bộ nhớ: 60 cửa sổ cuối trong 90 cửa sổ tăng 0,3 MiB khi có kính và 0,2 MiB khi không, trên Wine và không có WinUI. GL-17 giờ chỉ đo khi Explorer báo đúng định danh trang và DLL báo đúng phần tử của trang đó. Core 73, DLL 1, XAML 10, ứng dụng 102 ca đạt trên Wine, Clippy MSVC Debug và Release đạt. Lượt cuộn của kịch bản tiêu đề cột vẫn lệch 4.512 điểm như bản 6 và 7. **Chưa chạy trên Windows thật**, chưa biết mức RAM thật sau khi sửa.
- **Báo cáo bản 8 trên 26300.9974.** Đạt GL-15, GL-16 (`held: false`), GL-17 Home 140/144 và Gallery thật 80/144 theo script, đo riêng Gallery 96 đến 102 trên 144 ở cả sáng lẫn tối. RAM sau 40 cửa sổ tăng 60,65 MiB khi không bật kính, 60,31 MiB ở Trong Explorer và 59,26 MiB ở Cả thanh lệnh, mỗi chế độ một phiên riêng. GL-19 đạt trong lần đo này. Không có crash sau 40 lượt chậm, 20 cửa sổ và 15 thẻ mở đóng nhanh. Không đạt: trên một cửa sổ mở lâu, đổi sang tối để lại danh sách sáng và tiêu đề tối, tiêu đề Name còn 1,77:1. Lỗi gián đoạn. Khi kết thúc ứng dụng ở trạng thái đó, danh sách và chỗ trống của thanh lệnh vẫn tối trong giao diện sáng.
- **Bản 9 ngày 25/12/2026.** Tính lại từ công thức vẽ cho đúng ba màu đo được (danh sách #363636 → #919191, tiêu đề #050505 → #0E0E0E, thanh bên #222222 → #434343, lệch tối đa 1 mức), nên trong lần lỗi Explorer vẫn vẽ danh sách sáng còn tiêu đề đã tối. Danh sách vẫn tối sau khi tháo kính và vẽ lại toàn bộ, tức trạng thái cũ nằm ở Explorer. Chưa biết Explorer không bật kính có gặp lỗi này không, cần nhóm đối chứng. Host giả thêm danh sách hoặc tiêu đề ở lại chủ đề cũ: bản 8 cho tiêu đề 1,7:1 và thanh lệnh sai màu, bản 9 đạt ở cả hai chiều, mức 0 và 50, kể cả khi Explorer không bao giờ cập nhật. Core 74, DLL 1, XAML 10, ứng dụng 102 ca đạt trên Wine, Clippy MSVC Debug và Release đạt. Lượt cuộn của kịch bản tiêu đề cột vẫn lệch 4.512 điểm như các bản trước. **Chưa chạy trên Windows thật**, chưa biết lời nhắc có làm Explorer thật cập nhật không.
- **Báo cáo bản 9 ngày 26/12/2026 trên 26300.9974.** GL-15 báo hỏng ở mức 50%: danh sách #8C8072 (thứ tự BGR) thay vì #7F7F7F, nên chưa thử kính. Màu này đúng bằng kết quả công thức cho dòng đang rê chuột #E5F3FF, tức DLL vẽ đúng và bài thử chỉ lấy một điểm trúng dòng đó. Tái hiện được trên host giả khi đặt chuột lên dòng ở vị trí đo. **Nhóm đối chứng khi không chạy ứng dụng:** 20 lượt đổi sáng tối, 85 lần quan sát, 9 lần lệch chủ đề ở 3 cửa sổ, đều ở danh sách và tiêu đề cột, thanh lệnh luôn đúng. Vậy trạng thái lệch chủ đề là của chính Explorer, xảy ra ở khoảng 10,6% lần quan sát.
- **Bản 10 ngày 26/12/2026.** Ứng dụng và hai DLL giống bản 9 từng byte. Chỉ đổi `lab_backgrounds` và `Scene::read` sang đo 30 điểm mỗi khung trên sáu hàng và lấy màu xuất hiện nhiều nhất. Trên host giả, bài thử của bản 9 hỏng khi chuột nằm trên dòng, bản 10 đạt cả khi có và không có chuột. Core 74, DLL 1, XAML 10, ứng dụng 103 ca đạt trên Wine, Clippy MSVC Debug và Release đạt. **Phần sửa lệch chủ đề của bản 9 vẫn chưa chạy trên Windows thật.**
- **Báo cáo bản 10 ngày 26/12/2026 trên 26300.9974.** GL-15, GL-16, GL-17 Home và Gallery đạt. Đổi sáng tối 40 lượt với kính: 0 lần lệch từng vùng trong 170 lần quan sát ở mốc 5 giây (riêng 20 lượt đầu 0/85, so với 9/85 khi không chạy ứng dụng, p khoảng 0,002 theo Fisher nếu coi các lần quan sát là độc lập, thực tế chúng lặp trên cùng cửa sổ). Kết thúc đột ngột về gốc trong 90,5 ms, thanh lệnh đúng màu. Home 144/144, Gallery 96/144 ở cả sáng và tối. Cuộn, F2, kéo thả, menu, 20 cửa sổ và 15 thẻ, Win+A đạt. Không có crash. Start chưa thử được ở lượt này vì không mở được bảng, mã phần Start không đổi từ bản 7. Cửa sổ không có tiêu điểm hiện nền đều #D3D3D3 hoặc #2D2D2D, do Acrylic của Windows tắt khi mất tiêu điểm. Sáu mẫu trong 0,5 đến 2,5 giây sau khi chuyển sang tối còn cả bốn vùng ở màu sáng trên vật liệu đã tối (#373737 → #929292), hết trước mốc 5 giây.
- **Bản 11 ngày 26/12/2026.** Sáu mẫu trên khớp với việc DLL chỉ vẽ lại sau khi Explorer xử lý xong. Host giả chụp màn hình đúng lúc Explorer bắt đầu xử lý: bản 10 để chữ 1,9:1 khi chuyển sang tối, bản 11 để nền đặc 21:1, kể cả khi khung DWM còn báo chủ đề cũ. Thanh New, Sort, View là WinUI trên cùng luồng nên vẫn có thể sai màu trong lúc Explorer bận. Thêm bộ đếm nhắc và sửa, cùng `glass_status` để đọc. Core 74, DLL 1, XAML 10, ứng dụng 103 ca đạt trên Wine, Clippy MSVC Debug và Release đạt. Lượt cuộn của kịch bản tiêu đề cột vẫn lệch 4.512 điểm như các bản trước. **Chưa chạy trên Windows thật.**
- **Báo cáo bản 11 ngày 26/12/2026 trên 26300.9974.** Đạt GL-15, GL-16, GL-20 (0 lần lệch trong 85 lần quan sát, không cần nhắc), chuyển sáng tối không còn chữ xám trên kính tối ở ba vùng, kết thúc đột ngột, Start hai chiều, cuộn, F2, kéo thả, menu, 20 cửa sổ và 15 thẻ. Không đạt GL-17: Home và Gallery 0/144 theo script, lưới tự đo Home 94/144 và Gallery 31/144. Phần đặt cọ của trang không đổi từ bản 10. Báo cáo thiếu nguyên văn ket-qua.txt nên chưa xác định được nguyên nhân.
- **Bản 12 ngày 26/12/2026.** Host giả tái hiện một lỗi của bản 11: khi cửa sổ to ra hoặc Explorer vẽ nền muộn, phần trắng của cửa sổ cha nằm lại dưới trang. Bản 12 dọn sau mỗi lần quét và thêm một lần sau 300 ms. Lỗi này có thể giải thích 94/144 và 31/144, chưa chắc là nguyên nhân của 0/144. GL-17 đo cả thanh lệnh, kiểm tra tiêu điểm, in bản đồ 12 × 12, đo lại sau khi thu nhỏ rồi phóng to, và báo INCONCLUSIVE khi cửa sổ bị che, mất tiêu điểm hoặc không có kính ở đâu. File Explorer bỏ mức Kính trong, trong nhất là 80%. GL-15 dùng 50, 20 và 80%, GL-16 và GL-17 dùng 20%. Trên host giả ở mức 20%, danh sách, thanh lệnh, Home và Gallery cùng độ đậm 20% khi sáng và 68% khi tối. Core 74, DLL 1, XAML 10, ứng dụng 104 ca đạt trên Wine, Clippy MSVC Debug và Release đạt. Lượt cuộn của kịch bản tiêu đề cột vẫn lệch 4.512 điểm như các bản trước. **Chưa chạy trên Windows thật.**
- Còn lại của GL-15: các bước làm tay (GL-05, GL-09, GL-11, GL-14, đổi tên, kéo thả, ngăn chi tiết và xem trước, nhiều tab, thư mục lớn, hai cửa sổ, kết thúc ứng dụng, RAM), giao diện tối, bản build MSVC và bản 26300.10251. `native::VERIFIED` vẫn trống. PF-02 chưa chạy.

**Sửa nháy, vệt nền và mất kính ngày 25/12/2026.** Rust 1.100.1. Mới kiểm tra mã nguồn từ Linux, chưa chạy trên Windows hoặc Explorer thật.

- Đạt `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings` và 57 test của `customize-windows-core`. Phần hàng đợi trong `watch.rs` được tách riêng để chạy, đạt 5 ca.
- Trước khi sửa, dữ liệu mẫu tái hiện được ba lỗi của `glass_mask`: để lại 1.024/4.096 điểm đục khi nền tối có cả alpha 0 và 255, từ chối cả vùng vì một ảnh đen 48 × 48, không nhận ra nền khi ảnh che 60% danh sách. Cả ba đã có ca hồi quy.
- Một lượt phân loại, áp dụng và tính số băm trên mẫu 1600 × 850 mất khoảng 10 ms, lượt không đổi khoảng 2 ms, chưa gồm BitBlt. Đo trên máy Linux 2 nhân nên chỉ dùng để so tương đối.
- Chưa chạy: test của crate `customize-windows` trên Windows, `glass_live_explorer_round_trip`, `test-start-glass.ps1`, `shell_glass_live_round_trip`, GL-05, GL-06, GL-09, GL-11 đến GL-14, PF-01 và PF-02.

**Sửa mất nền, màu và biểu tượng · Windows 11 26H2 x64 26300.9974.** Dùng Rust 1.100.1, `CARGO_TARGET_DIR=target/glass-fixes`. Các lệnh sau đạt, 159 ca mặc định mỗi cấu hình, 12 ca tách riêng. EXE 1.697.280 byte và DLL 208.896 byte, tăng 11.264 và 1.024 byte so với `target/glass-radius`. Bản thử chưa ký. Chưa đo lại PF-01 và PF-02.

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings
cargo test --workspace --locked --target x86_64-pc-windows-msvc
cargo test --profile dev --workspace --locked --target x86_64-pc-windows-msvc
cargo test --profile release --workspace --locked --target x86_64-pc-windows-msvc
cargo build --release --workspace --locked --target x86_64-pc-windows-msvc
.\tools\test-start-glass.ps1
cargo test --release -p customize-windows --bin customize-windows --locked --target x86_64-pc-windows-msvc notifications::blur::tests -- --ignored --nocapture --test-threads=1
```

- **GL-02, GL-05, GL-12, phần vẽ lại GL-13.** Chạy `glass_live_explorer_round_trip` theo lệnh bên dưới trên một cửa sổ Explorer riêng. Từng lượt yêu cầu Explorer vẽ lại cả hai vùng rồi cập nhật kính. Bốn lượt xen kẽ 50% và Kính trong đều trả DWM 4 → 3 → 4, gỡ mốc và giữ nguyên 64/64 điểm nội dung mỗi vùng trước và sau khi vẽ lại. Chênh lệch độ sáng trên nền đen và trắng lần lượt 46 và 92. Mẫu này chưa bao quát mọi biểu tượng, cuộn nhanh, chuyển tab hoặc nhiều màn hình.
- **GL-06, kiểm tra cọ riêng.** Script dùng `mt.exe` của Windows SDK để thêm khai báo phiên bản Windows cho bản sao tệp kiểm thử. Trên hai Border XAML riêng, cả sáu mức qua hai chu kỳ áp dụng và khôi phục giá trị cục bộ và kế thừa. Chưa thử lại vòng đời bảng Start thật do phiên hiện có đang sử dụng bảng.
- **GL-07, GL-08, kiểm tra riêng.** Kiểm tra hình học từ chối cặp bảng chồng nhau. Ở 96 DPI trên mẫu đen và trắng, lớp màu 20% trả 0 và 204 với màu đen, 51 và 255 với màu trắng. Độ tương phản cạnh giảm từ 12 đến 48 DIP. Chưa thử trực tiếp khi mở lại Win+N, đổi chủ đề hay thu gọn lịch trong phiên đang chạy. Không đọc nội dung thông báo.

**Kính trong, tự lưu và cửa sổ mới trên Windows 11 Pro 26H2 x64 26300.9974.** Một màn hình 1920 × 1080, 96 DPI, hiệu ứng Windows bật, tương phản cao tắt. Đã chạy lại các lệnh fmt, Clippy, test workspace Debug và Release, build Release trong khối bên dưới với `CARGO_TARGET_DIR=target/glass-radius`. Đạt 157 ca mặc định mỗi cấu hình, 11 ca tương tác tách riêng. EXE 1.686.016 byte, DLL 207.872 byte, chưa ký hoặc đóng gói. Không thêm phụ thuộc cho tự lưu và Kính trong.

- **GL-02, GL-05 và GL-12.** Chạy `glass_live_explorer_round_trip` như bên dưới. Xen kẽ 50% và Kính trong hai lần trên cùng khung. Bốn lượt DWM 4 → 3 → 4, không WS_EX_LAYERED, gỡ sạch mốc và trở về #FFFFFF. Cả danh sách và thanh bên đọc BGRA 0x7F7F7F7F ở 50% và 0x01010101 ở Kính trong. Sau tổng hợp, đổi nền đen sang trắng cho #C3C3C3 → #F1F1F1 ở 50% và #878787 → #E3E3E3 ở Kính trong. Chênh lệch mức sáng tăng từ 46 lên 92 trên thang 255. Mỗi vùng giữ nguyên 64/64 mẫu nội dung mỗi lượt trong bộ đệm và trên màn hình. Không so sánh trực tiếp với phần mềm khác.
- **Start không đọc được chữ, 25/12/2026.** Ảnh trên 26300.9974, hệ thống sáng, Kính trong, nền desktop đen: bảng gần như đen (2, 2, 2) nên chữ đen biến mất. TintLuminosityOpacity khi đó bằng 0. Đã đặt mức tối thiểu 0,64 trong `glass::luminosity`, có test tương phản cho hai chủ đề trên nền đen, xám và trắng. Áp dụng cho cả Win+A. Người dùng xác nhận Start đã ổn với bản thử 6. Chưa có số đo màu, chưa thử giao diện tối và Win+A.
- **GL-06.** Dùng LOCALAPPDATA thử riêng, mở từng bảng. Chạy lệnh dưới đây lần lượt với CW_GLASS_LAB bằng Start và Quick. Cả hai xác nhận cọ nền Kính trong, chuyển sang khôi phục và trả cọ thành công (1 → 2 → 3). Không còn mốc dở dang. Sau khi mở hỗ trợ 26300.9974, trên giao diện Release cả hai cùng báo Khôi phục khi Win+N và Explorer cũng đang bật. Chưa đo điểm màu nội dung trên hai bảng XAML.

```powershell
cargo test --release -p customize-windows --bin customize-windows --locked --target x86_64-pc-windows-msvc shell_glass_live_round_trip -- --ignored --nocapture
```

- **GL-07 và GL-08.** Chạy lại `notification_live_round_trip` như bên dưới. Gốc 65%, 24 DIP 65% và 24 DIP Kính trong đều xác nhận hai lớp 336 × 900 và 336 × 100 sau bảng, không nhận chuột, giữ tiêu điểm và kiểu. Mức Kính trong 24 DIP có alpha cọ 0, alpha cửa sổ phụ 255. Còn 0 lớp sau từng lượt. Khi mở lại ứng dụng cũng có hai lớp và còn 0 sau khi đóng bảng. Không đọc nội dung thông báo.
- **GL-10.** Trên giao diện Release đã thử lưu Explorer 50% và Win+N 24 DIP 65%, tắt riêng từng mục, mở lại khi cả hai đã tắt, sau đó lưu cả hai ở Kính trong với Win+N 24 DIP. Thoát hẳn trả DWM 4 và không còn mốc trên hai khung, giữ nguyên 10 byte cấu hình. Mở lại tự bật đúng hai mục, khung hiện có DWM 3 và hai vùng, khung thu nhỏ chờ hiện. Mốc Taskbar không đổi. Tệp thiếu, hỏng và mức không hợp lệ đã kiểm tra tự động.
- **GL-09 và GL-11, đạt một phần.** Trước khi sửa có lần mất hai vùng sau thu nhỏ. Sau khi bỏ dữ liệu nền cũ lúc hiện lại, khung mới với 85 tệp mẫu tự nhận DWM 3 và hai vùng, giữ đủ mốc sau khi gửi 40 sự kiện con lăn, chuyển thư mục con và trở về, thu nhỏ và hiện lại 5/5 lần. Đã đóng khung thử. Chưa đo chuyển động từng khung hình, tải dài hạn, nhiều màn hình, nhiều PID hoặc khởi động lại Explorer. Chưa thử trực tiếp lỗi ghi, thay đổi tương phản cao hoặc khởi động không có cửa sổ.

**Bán kính Win+N và tối ưu Explorer trên Windows 11 26H2 x64 26300.9974.** Rust 1.100.1, thư mục build `target/glass-radius`. Đã chạy các lệnh sau, với `CARGO_TARGET_DIR` trỏ tới thư mục build này.

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings
cargo test --workspace --locked --target x86_64-pc-windows-msvc
cargo test --release --workspace --locked --target x86_64-pc-windows-msvc
cargo test -p customize-windows --bin customize-windows --locked --target x86_64-pc-windows-msvc notifications::blur::tests -- --ignored --nocapture --test-threads=1
cargo test --release -p customize-windows --bin customize-windows --locked --target x86_64-pc-windows-msvc notifications::blur::tests -- --ignored --nocapture --test-threads=1
cargo build --release --workspace --locked --target x86_64-pc-windows-msvc
```

Định dạng, Clippy và build đạt. Sau khi tách điều kiện hỗ trợ, mỗi cấu hình Debug và Release đạt 151 ca mặc định, 11 ca tách riêng. EXE 1.675.264 byte và DLL 207.872 byte. Chưa ký hay đóng gói.

**Thử trực tiếp trước khi mở hỗ trợ 26300.9974.** Một màn hình 1920 × 1080, 96 DPI. Tương phản cao tắt, hiệu ứng trong suốt bật sẵn. Dùng cửa sổ Explorer mới có 5 tệp mẫu và một thư mục con. Chỉ truyền HWND vừa tạo, đóng cửa sổ thử sau khi xác nhận khôi phục. Thử Win+N khi chưa có phiên hiệu ứng khác trên bảng, không đọc nội dung hay lưu ảnh.

```powershell
# CW_GLASS_TEST_HWND là HWND thập phân của cửa sổ Explorer thử riêng.
$env:CW_VISUAL = "1"
$env:CW_REQUIRE_PANES = "1"
cargo test --release -p customize-windows --bin customize-windows --locked --target x86_64-pc-windows-msvc glass_live_explorer_round_trip -- --ignored --nocapture
$env:CW_GLASS_LAB = "Notifications"
cargo test --release -p customize-windows --bin customize-windows --locked --target x86_64-pc-windows-msvc notification_live_round_trip -- --ignored --nocapture
```

- **GL-02 và GL-05 đạt trên cửa sổ thử.** Hai lượt 4 → 3 → 4, không có WS_EX_LAYERED, gỡ sạch mốc. DirectUIHWND 804 × 452 và SysTreeView32 154 × 452 ở 50% đọc lại BGRA 0x7F7F7F7F. Màu nền ở cả hai vùng lần lượt #FFFFFF → #C3C3C3 → #F1F1F1 → #FFFFFF khi thử nền đen, trắng và khôi phục. Mỗi vùng mỗi lượt giữ nguyên 64/64 mẫu nội dung trong bộ đệm và trên màn hình.
- **GL-07 và phần tích hợp GL-08 đạt ở mức Gốc và 24 DIP, màu 65%.** Lần đầu đo sớm khi bảng còn trượt, chiều rộng chỉ 232 px. Sau khi giữ đủ thời gian chờ 550 ms, hai lớp 336 × 900 và 336 × 100 khớp ở cả hai mức, ở sau bảng, không nhận chuột, giữ tiêu điểm và kiểu mở rộng của bảng. Mức Gốc đọc alpha 165. Mức 24 DIP dùng alpha cửa sổ 255 và alpha cọ màu 165. Còn 0 lớp sau khi dừng phiên Gốc và đóng Win+N ở mức 24 DIP.
- **Xác nhận trên giao diện Release sau khi mở hỗ trợ.** Hai lớp Win+N thật xuất hiện rồi tự gỡ khi đóng. Trả nền gốc Explorer xác nhận vật liệu 4 và không còn mốc. Áp dụng lại 50% trên hai cửa sổ đọc vật liệu 3 cùng hai mốc vùng mỗi cửa sổ. Một cửa sổ được thu nhỏ trở lại. Công tắc Windows vẫn bật và mốc Taskbar giữ nguyên. Start và Win+A vẫn bị khóa trên 26300.9974.

- **GL-08, đạt phần đo lớp nền.** Dùng hai cửa sổ ẩn trong mỗi lần khởi tạo WinRT, lặp lại ba lần trước khi đo trong cùng tiến trình. Trước khi sửa, lần khởi tạo lại bộ tổng hợp gặp lỗi truy cập bộ nhớ. Sau khi tạo mới bộ tổng hợp qua RoActivateInstance và xử lý hết thông điệp đóng hàng đợi, cả hai cấu hình đều đạt.
- Cửa sổ thử 320 × 240 ở 96 DPI dùng cọ đen và trắng cố định. Kiểm tra sáu điểm trước và sau gỡ lớp đều cho 0, 0, 0, 255, 255, 255. Khi đặt màu đen 20%, hai điểm cách cạnh 100 px giữ giá trị 0 và 204. Tổng chênh lệch kênh đỏ của hai cặp điểm cách cạnh 8 và 20 px giảm lần lượt **142, 140, 134, 128** tại **12, 24, 36, 48 DIP** trên cả Debug và Release. Số nhỏ hơn tương ứng chuyển sắc mềm hơn. Chưa đo trực tiếp trên bảng Win+N, ở 144 DPI hoặc khi dùng pin.
- **GL-09, đạt phần mô phỏng.** Kiểm tra hạn vẽ riêng của từng khung, gộp sự kiện cuộn, giới hạn thử lại, bỏ lượt ghi khi nội dung đổi và giữ RGB của nội dung mới nhất. Đã kiểm tra hai khung thật và thu nhỏ trên một màn hình. Chưa nghiệm thu cuộn nhanh, chuyển thư mục, nhiều màn hình hay tải dài hạn.

**Bằng chứng trước khi thêm bán kính Win+N và tối ưu Explorer.** Các kết quả GL-05 và GL-07 dưới đây chưa xác nhận GL-08 hoặc GL-09.

Windows 11 26H2 x64 **26300.10251**, target x86_64-pc-windows-msvc. Bản nội bộ đã chạy `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings`, `cargo test --workspace --locked --target x86_64-pc-windows-msvc` (145 đạt, 8 ca tách riêng) và `cargo build --release --workspace --locked --target x86_64-pc-windows-msvc` trong target/live-glass. EXE 1.602.560 byte, giảm 512 byte so với target/glass-x64. DLL vẫn 208.896 byte. Vẫn có cảnh báo LNK4104 trên hai export COM. Chưa nghiệm thu PF-01, PF-02.

- GL-01 và GL-03 đạt phần giao dịch giả lập, tìm kiếm và chặn quy tắc .exe. Công tắc Windows đã bật sẵn trên máy thử, không đổi giá trị thật.
- GL-02 và GL-05 trên Release với thư mục có 5 tệp mẫu và một thư mục con. Chạy `cargo test --release -p customize-windows --bin customize-windows --locked --target x86_64-pc-windows-msvc glass_live_explorer_round_trip -- --ignored --nocapture` với CW_GLASS_TEST_HWND của khung Explorer thử riêng, CW_REQUIRE_PANES=1. Đặt thêm CW_VISUAL=1 trên màn hình đã mở khóa để kiểm tra màu sau tổng hợp. Khi màn hình bị khóa phép thử hiển thị không hợp lệ. Không lưu ảnh Explorer.
- Hai lượt **4 → 3 → 4** (Tabbed → Acrylic → Tabbed) đều gỡ mốc sau hoàn tác. WS_EX_LAYERED không bật. Khi chỉ ghi alpha và gọi DwmEnableBlurBehindWindow, màu lúc đổi nền đen và trắng giống nhau, không đạt. Với phần mở rộng DWM từ mép dưới đến đầu hai vùng, cửa sổ thử 980 × 620 có DirectUIHWND 423 × 452 và SysTreeView32 156 × 452. Mức 50% đọc lại BGRA 0x7F0C0C0C. Ở cả hai vùng, màu nền điểm đo chuyển **#191919 → #272727 → #555555 → #191919** trước bật, khi có cửa sổ đen, khi đổi sang cửa sổ trắng và sau khôi phục. Xác minh màu cửa sổ đối chứng. Mỗi vùng, mỗi lượt có 64/64 điểm ngoài nền giữ nguyên màu ở cả bộ đệm và màn hình. Chưa nghiệm thu cuộn nhanh, đổi thư mục, đa màn hình và công cụ tùy biến khác.
- GL-06 đã thử ở bản trước với hồ sơ riêng bằng `cargo test -p customize-windows --bin customize-windows --locked --target x86_64-pc-windows-msvc shell_glass_live_round_trip -- --ignored --nocapture` với CW_GLASS_LAB=Start. Trên giao diện Release, Start và Win+A cùng xác nhận cọ và khôi phục. Win+N không nạp DLL trong bản thử cũ, đã tách khỏi XAML Diagnostics.
- GL-07 thử Win+N qua nút Áp dụng của bản Release, đọc vị trí và alpha cửa sổ của riêng ứng dụng, đóng bảng rồi kiểm tra không còn lớp. Bản dùng hit-test tạo một lớp phủ cả khe giữa hai bảng, đã thay bằng đọc riêng hai khung qua UI Automation. Bản cuối 96 DPI, khi Win+N có tiêu điểm, ghi nhận hai lớp 336 × 232 và 336 × 455 nằm dưới bảng, khe giữa hai lớp 12 px. Mức 65% đọc lại alpha 165/255 trên cả hai. Sau ẩn còn 0 lớp và ứng dụng thoát mã 0. Mẫu khi Win+N mất tiêu điểm đã bị loại. Không đọc chữ hay lưu ảnh thông báo. Chưa đo từng điểm màu trên bảng hay mức nhòe do Windows quyết định.
- GL-04 và UI-08 đạt một phần trên Release x64 với hồ sơ riêng ở 1200 × 680 giao diện tối. Bản trước xác nhận đồng thời Start và Win+A ở mức 50%. Bản mới có hàng màu riêng cho Win+N. Chưa đo tải dài hạn hay DPI cao. DLL được giữ trong tiến trình chủ cho tới khi kết thúc phiên nên build lại ở thư mục mới. Không lưu ảnh trong kho.

| Mã | Thao tác | Kết quả mong đợi |
|---|---|---|
| GL-01 | Tạo thay đổi Taskbar chờ ghi. Bật và khôi phục hiệu ứng Windows trong Kính mờ, thử xung đột bên ngoài, tương phản cao và mốc lỗi. Mở Start, Win+A và Win+N. | Chỉ giao dịch Transparency thay đổi. Giữ bản nháp khác, đọc lại CWT2. Đối chiếu chữ, biểu tượng và nền sáng/tối. |
| GL-02 | Trong môi trường thử, xác định HWND Explorer riêng, so sánh vật liệu và kiểu trước, sau bật, tắt, khôi phục khi gián đoạn và khi thoát. Thử bản dựng lạ, khung bị từ chối, đổi nền từ ngoài. | Chỉ đổi nền khung đủ điều kiện. Không đổi alpha, không chạm Taskbar. Giữ mốc nếu thao tác dở dang. Ghi riêng kết quả đọc lại và kết quả quan sát. |
| GL-03 | Xóa ngoại lệ tùy chỉnh, thử Alt + con lăn, chuyển tiêu điểm và thêm tên tiến trình hệ thống. Tìm File Explorer, Menu Start và Win+A bằng Ctrl+K. | Bỏ qua mọi chế độ làm mờ toàn cửa sổ trên các đích hệ thống. Tìm kiếm mở đúng tab Kính mờ. |
| GL-04 | Mở Kính mờ và chọn từng mức 20–80% ở mỗi hàng, thử DPI cao và hai chủ đề, thiếu DLL, bản dựng không hỗ trợ. | Điều khiển không chồng, mỗi hàng giữ mức riêng. Không yêu cầu công cụ ngoài. Tính năng không khả dụng không khóa Taskbar. |
| GL-05 | Trên khung thử có tệp và hình thu nhỏ, áp dụng cho danh sách và thanh bên, thử chọn, cuộn, đổi tab, di chuyển màn hình, đóng ứng dụng và khôi phục sau gián đoạn. | Ghi riêng số vùng, màu nền và mẫu nội dung trước/sau. Ghi rõ nguồn nền, hiện tượng nháy hoặc vẽ đè. Không tô lên chữ, hình, vùng chọn. Trả nền gốc gỡ mốc cả hai vùng và khung. |
| GL-06 | Chọn áp dụng, mở Start và Win+A trong 20 giây. Thử nhiều phiên, hủy, xung đột, thay chủ đề, tắt hiệu ứng và thoát ứng dụng. | Chỉ xác nhận khi đọc lại đúng cọ chính. Ghi riêng kết quả từng bảng, quan sát chữ và biểu tượng. Ở mỗi chủ đề, đọc được chữ trên nền desktop đen và trắng với mức Kính trong. Trả cọ cũ hoặc giá trị kế thừa. Không xóa mốc phiên còn dở. |
| GL-07 | Chọn màu riêng và áp dụng Win+N. Mở bảng, thu gọn lịch, chuyển tiêu điểm, đóng mở và khôi phục. Lặp lại các mức và DPI. | Lớp màu đúng thứ tự, không che nội dung hoặc nhận chuột. Xác minh alpha, hình học, tự gỡ, trạng thái sau thoát. Không nạp DLL vào ShellExperienceHost hoặc thay công tắc chung. |
| GL-08 | Chọn Nhòe Gốc, 12, 24, 36 và 48 DIP với cùng mức màu trên nền thử có cạnh tương phản. Mở Win+N, so ở 96 và 144 DPI, đổi màu, đóng mở, mất tiêu điểm, thử lỗi tạo lớp thứ hai và thoát. | So độ rộng chuyển sắc sau bảng, giữ nguyên chữ, biểu tượng, khe giữa hai bảng, Start và Win+A. Gốc giữ alpha cũ. Với nhòe thêm, xác minh nguồn cọ, alpha lớp màu và thứ tự. Không lấy ảnh thông báo. Gỡ cả hai lớp khi dừng hoặc lỗi. Đo RAM, CPU và GPU DWM. |
| GL-09 | Trên bản dựng đạt GL-05, mở hai khung ở hai màn hình khác DPI, gồm màn hình có tọa độ âm. Cuộn nhanh liên tục ở khung không có tiêu điểm, đổi thư mục và tab khi tải hình thu nhỏ, kéo qua lại, ngắt màn hình, thu nhỏ và khôi phục. Thử ẩn thanh bên và đổi nền từ ngoài. | Mỗi khung tự cập nhật. Ghi độ trễ trong và sau cuộn, hiện tượng nháy, tải CPU, RAM, số handle. Đối chiếu màu chữ, biểu tượng, vùng chọn và lỗ kín như GL-05. Không lưu nội dung cũ, không trễ vô hạn do sự kiện mới. Thiếu vùng kéo dài thì trả cả hai, giữ thay đổi ngoài. Trả nền gốc phải gỡ mốc và dừng hẹn giờ. |
| GL-10 | Bật Win+N 24 DIP màu 65%, Explorer 50%. Chọn mức khác nhưng chưa áp dụng. Thoát hẳn và mở lại. Thử tắt từng mục, Trả nền các bảng, chế độ Chỉ khung, tệp thiếu hoặc lỗi, tương phản cao, tắt trong suốt Windows và bản dựng lạ. | Thoát trả nền và gỡ hook, không xóa lựa chọn đã áp dụng. Khi mở lại chỉ bật mục đủ điều kiện. Khôi phục tắt tự bật đúng mục. Không thay đổi CWT2, Start hay Win+A. Tệp lỗi không bật hiệu ứng, lỗi ghi có cảnh báo. |
| GL-11 | Khi đã bật Explorer, mở cửa sổ mới với tệp mẫu, thu nhỏ và hiện lại, đóng ngay lúc đang chờ. Thử khởi động không có Explorer, nhiều tiến trình, khởi động lại Explorer và tắt hiệu ứng trong khi đang chờ. | Mỗi khung đủ điều kiện tự nhận đúng mức, mốc và hai vùng khi có. Đối chiếu RGB chữ và biểu tượng theo GL-05. Không tạo nền đục cho cửa sổ khác hoặc chạm vật liệu ngoài. Hoàn tác gỡ mốc và hủy các lượt đang chờ. Không còn bộ hẹn giờ khi rảnh. |
| GL-12 | So sánh 20% với 50% trên cùng khung Explorer theo GL-05 hai lần. Menu màu của File Explorer không có Kính trong, đổi nền đen và trắng. Thử cuộn với chữ đen, áp dụng lại khi mở ứng dụng, thử Start, Win+A và Win+N theo GL-06 đến GL-08. | Chênh lệch mức sáng sau tổng hợp phải tăng ở cả hai vùng Explorer. Mẫu nội dung không đổi. Không ghi đè nền ngoài, không giảm alpha của cửa sổ hệ thống. Tắt từng mục phải trả nền. |
| GL-13 | Đổi sáng và tối riêng cho ứng dụng và hệ thống. Buộc Explorer vẽ lại, đổi tab khi tải biểu tượng, ẩn rồi hiện thanh bên sau 2 giây. Mở lại Start nhiều lần. Thu gọn lịch, đổi DPI khi Win+N đang mở, thử Kính trong với Nhòe Gốc. | Không có khối đen do vùng chưa vẽ, giữ RGB nội dung, nhận lại cặp vùng khi có đủ. Start chỉ xóa màu phủ khi cọ chính đã áp dụng. Win+N giữ lớp đúng vị trí khi đo lại, không nhân đôi màu. Kính trong với Nhòe Gốc không lập hook hay cửa sổ Win+N. Tắt từng mục phải hoàn tác và dừng hẹn giờ. |
| GL-14 | Ở cả sáng và tối, cuộn liên tục trên 2 giây, chuyển thư mục nhanh, rê chuột qua nhiều dòng rồi rời cửa sổ. Mở thư mục có ảnh đen và thư mục ảnh thu nhỏ lớn. Đổi sáng tối khi Explorer đang mở, cả ở chế độ Chỉ khung. Mở Win+A khi đang phát nhạc và đổi bài. | Không gỡ kính cả khung trong lúc cuộn hoặc chuyển thư mục. Không để lại vệt ở dòng đã rê qua. Ảnh đen đặc lại trong khoảng 1 giây và kính vẫn giữ. Kính tự trở lại sau khi đổi chủ đề. Start và Win+A nhòe nền ở mọi mức. Thẻ media cùng kiểu với bảng, đổi bài không kết thúc phiên. Ghi CPU khi rê chuột và khi cuộn. |
| GL-15 | Lưu công việc, chạy `tools/test-explorer-glass.ps1 -Run`. Khi đạt, chọn **Vẽ → Trong Explorer** rồi **Áp dụng**. Lặp lại GL-05, GL-09, GL-11 và GL-14. Thêm đổi tên tệp, kéo khung chọn, kéo thả, ngăn chi tiết và xem trước, nhiều tab, thư mục rất lớn, hai cửa sổ cùng lúc. Kết thúc ứng dụng trong Task Manager khi đang bật. | Script báo đạt và ghi trạng thái captured hoặc corrected. Không nháy khi cuộn, viền chữ mịn, ảnh và giấy trắng không thủng. Hộp đổi tên đọc được. Kết thúc ứng dụng thì nền gốc trở lại. Explorer không khởi động lại. RAM riêng của Explorer tăng không quá 15 MiB. Chỉ thêm bản dựng vào `native::VERIFIED` sau khi đạt. |
| GL-16 | Sau GL-15, script tự thử thanh lệnh trong cùng cửa sổ. Khi đạt, chọn **Vẽ → Trong Explorer và thanh New, Sort, View** rồi **Áp dụng**. Mở thẻ mới, cửa sổ mới, đóng thẻ, vào Home và Gallery, đổi sáng tối, đổi mức màu, chọn tệp để nút sáng lên, mở menu New, Sort, View và dấu ba chấm, dùng Alt để hiện phím tắt. Trả nền gốc rồi bật lại. Kết thúc ứng dụng trong Task Manager. Theo dõi RAM riêng của Explorer khi mở và đóng 50 cửa sổ. | Script báo `bar: true` và màu của thanh đổi theo nền đen, trắng phía sau. Thanh cùng độ trong với danh sách, nút và chữ rõ, menu không đổi. Cửa sổ và thẻ mới không nháy trắng lâu. Tắt đi thì nền gốc trở lại. Explorer không khởi động lại. Ghi mức RAM tăng, vì dịch vụ chẩn đoán XAML chỉ dừng khi Explorer khởi động lại. |
| GL-17 | Sau GL-16, script chuyển cửa sổ đó tới Home rồi Gallery, chờ Explorer báo đúng định danh trang rồi đo lưới 144 điểm trên nền đen, trắng, sau đó thu nhỏ, phóng to và đo lại. Làm tay ở cả sáng và tối: mở Home, Gallery, chuyển qua lại với thư mục, mở trong thẻ mới, tắt ngăn điều hướng, đổi sáng tối khi trang đang mở, cuộn Gallery, kết thúc ứng dụng. | Script báo `page: true` và hơn một phần ba số điểm đổi theo nền, sau khi phóng to không giảm quá 18 điểm. INCONCLUSIVE không phải là lỗi của trang, chạy lại. Thẻ, ảnh và chữ rõ. Không có vùng đen. Chuyển về thư mục thì danh sách vẫn là kính. Tắt đi thì nền gốc trở lại. Nếu không đạt, gửi phần liệt kê lớp cửa sổ trong kết quả. |
| GL-18 | Với Start và Win+A, thử bốn lượt: bật ở sáng rồi trả nền ở tối, bật ở tối rồi trả nền ở sáng, bật và trả cùng chủ đề, bật lại sau khi đã trả. Sau mỗi lượt mở bảng ở chủ đề hiện tại. | Chữ đọc được ở mọi lượt. Trả cùng chủ đề cho đúng nền gốc. Ghi lại trường hợp trả nền rồi mới đổi chủ đề, đây là giới hạn đã biết. |
| GL-20 | Mở năm cửa sổ ở Details, một cửa sổ thu nhỏ. Đổi sáng tối 20 lượt, mỗi lượt chờ 5 giây, xen kẽ mở và đóng cửa sổ, thẻ. Sau mỗi lượt đo tên tệp, ngày, tiêu đề cột và thanh lệnh của mọi cửa sổ trên nền đen và trắng. Làm lại y hệt khi không chạy ứng dụng. Kết thúc ứng dụng nếu gặp cửa sổ lệch màu. | Mọi chữ đạt ít nhất 4,5:1 ở giao diện tối và 3:1 ở giao diện sáng. Phần còn ở chủ đề cũ hiện nền đặc, không trộn màu. Thanh lệnh đúng chủ đề. Số cửa sổ lệch màu khi bật kính không nhiều hơn khi không chạy ứng dụng. Mốc không chạy ứng dụng ngày 26/12/2026: 9 trên 85 lần quan sát. Đọc `reminders`, `repairs` và `mixed` bằng `glass_status`: `mixed: false` ở mọi cửa sổ sau 5 giây. |
| GL-19 | Đo Private Bytes của mọi explorer.exe ở ba phiên đăng nhập riêng: không bật kính, Trong Explorer, Cả thanh lệnh. Mỗi phiên mở sẵn một cửa sổ, ghi mốc, mở và đóng 20 cửa sổ, chờ 60 giây, lặp lại thêm 20 cửa sổ. | Mức tăng ở Trong Explorer và Cả thanh lệnh so với phiên không bật kính không quá 15 MiB sau 40 cửa sổ. Kết quả GL-16 báo `held: false`. |

## Trong suốt cửa sổ

Windows 11 26H2 x64 **26300.10251**. Đã kiểm tra tự động một phần WM-07 đến WM-09 gồm tìm kiếm, quy tắc ưu tiên, giới hạn, ngoại lệ, lưu mốc, thay đổi và khôi phục kiểu cùng alpha trên cửa sổ Win32 ẩn do bài kiểm thử tạo. Đã mô phỏng gián đoạn giữa hai lần ghi và xung đột alpha. Chưa xác nhận trên cửa sổ của tiến trình khác. Chờ nghiệm thu tương tác WM-07 đến WM-10 và kiểm tra khác biệt trên 25H2. Dùng cửa sổ thử riêng.

Đã chạy `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings`, `cargo test --workspace --locked --target x86_64-pc-windows-msvc` (137 đạt, 6 bỏ qua cần WinGet hoặc Explorer thật) và `cargo build --release --workspace --locked --target x86_64-pc-windows-msvc`. Bản thử trong target/window-opacity có EXE 1.545.216 byte và DLL 196.608 byte. Linker còn báo LNK4104 ở hai hàm COM của DLL Taskbar. Chưa đo RAM và CPU.

| Mã | Thao tác | Kết quả mong đợi |
|---|---|---|
| WM-07 | Tìm “trong suot cua so” qua Ctrl+K. Chỉnh ba thanh bằng kéo và ±, thử 20%, 85%, 100%. Áp dụng, đổi tiêu điểm, phóng to, thu nhỏ, hiện lại và mở cửa sổ mới. | Trước khi áp dụng chưa đổi cửa sổ khác. Mức phóng to ưu tiên hơn tiêu điểm. 100% trả kiểu gốc. Hai lối mở hiệu ứng Windows và Taskbar không tự ghi cài đặt. |
| WM-08 | Mở hai cửa sổ cùng tên .exe, thêm quy tắc rồi chọn lại cùng tên. Bật Alt + con lăn, thử cuộn hai chiều, cuộn thường và Ctrl + cuộn. Áp dụng lại, xóa quy tắc, thêm ngoại lệ khi đang chạy. | Một quy tắc cho cả hai. Alt chỉ đổi cửa sổ đang dùng, mỗi nấc 5 điểm trong khoảng 20–100%. Các tổ hợp khác vẫn hoạt động. Áp dụng lại bỏ mức chỉnh tay. Ngoại lệ được hoàn tác. |
| WM-09 | Ghi kiểu và alpha trước, sau ghi, khi tắt và khi thoát. Thử mất quyền, kiểu layered có sẵn, đổi alpha từ ngoài, cửa sổ đóng và mở lại, ngắt tiến trình giữa chừng rồi mở lại và khôi phục. | Không ghi khi thiếu mốc, không sửa cửa sổ tự có layered. Giữ thay đổi bên ngoài. Mốc theo HWND gốc, còn khi ghi dở và mất khi hủy cửa sổ. Khôi phục chỉ bỏ bit do ứng dụng thêm. |
| WM-10 | Thử tương phản cao, bản dựng ngoài phạm vi, popup, toàn màn hình, khay và thoát hẳn. Đo CPU, RAM ứng dụng và DWM khi chờ, đổi tiêu điểm liên tục và kéo cửa sổ, so sánh dung lượng Release. | Chặn áp dụng khi không hỗ trợ. Khay duy trì phiên. Không thăm dò định kỳ. Tắt hoặc thoát hẳn gỡ toàn bộ hook và bộ hẹn giờ. Ghi số đo cùng PF-01, PF-02. |

## Quản lý cửa sổ và khôi phục Explorer cũ

Kiểm tra **Quản lý cửa sổ**, **Giây đồng hồ Taskbar** và khả năng hoàn tác cài đặt Explorer đã lưu từ phiên bản cũ. Dùng hồ sơ thử riêng và snapshot cho FE-01 và FE-02.

Trên Windows 11 26H2 x64 bản dựng 26300.10248, các test Rust xác nhận đọc mốc CWE1, xử lý xung đột, giữ mốc khi xác minh thất bại, đọc hồ sơ CWPR1 cũ và loại kết quả File Explorer khỏi tìm kiếm. BA-04, FE-01, FE-02 và PR-01 còn chờ nghiệm thu tương tác trên Windows thật.

| Mã | Thao tác | Kết quả mong đợi |
|---|---|---|
| WM-01 | Chọn **98% Gần đầy**, bật **Tự căn giữa cửa sổ mới** rồi mở Notepad và File Explorer trên màn hình chính và màn hình phụ có tọa độ âm. Thử các mức lề 0/12/24 px, mở lại ứng dụng và kiểm tra cấu hình cũ đang lưu 90%. | Cửa sổ mới được căn giữa, rộng và cao 98% vùng làm việc khi lề là 0. Lề lớn hơn giới hạn kích thước trong `rcWork`, chừa Taskbar và AppBar. Ứng dụng lưu đúng lựa chọn, giữ mức 90% của cấu hình cũ và cho phép đổi cỡ bằng tay sau khi cửa sổ mở. |
| WM-02 | Bật tự căn giữa, mở lại một game ở chế độ **Windowed** có thể đổi cỡ, rồi thử mở game hoặc video toàn màn hình, game **Borderless Fullscreen**, hộp thoại modal, cửa sổ cố định và `Taskmgr.exe`. Đổi cỡ bằng tay một cửa sổ đang mở, sau đó ẩn/hiện lại cùng cửa sổ và bật/tắt tự ẩn Taskbar. | Cửa sổ game đủ điều kiện được căn giữa và đổi cỡ một lần. Cửa sổ hiện lại giữ kích thước đã chọn. Các cửa sổ toàn màn hình, popup, cố định và ngoại lệ giữ vị trí gốc. Ghi tên game và chế độ đã thử. |
| WM-03 | Bật **Ghim cửa sổ nổi trên cùng (`Ctrl+Alt+T`)**, bấm phím tắt trên một cửa sổ, sau đó bấm lại hoặc tắt công tắc / thoát ứng dụng. | Cửa sổ chuyển giữa `HWND_TOPMOST` và `HWND_NOTOPMOST` đúng lượt; khi tắt tính năng hoặc thoát ứng dụng, toàn bộ cửa sổ do ứng dụng ghim được gỡ `HWND_TOPMOST` an toàn. |
| WM-04 | Bật **Mở rộng có lề (`Ctrl+Alt+M`)** và bấm phím tắt trên cửa sổ có thể đổi cỡ. | Cửa sổ mở rộng trong `rcWork` chừa tối thiểu 12 px (hoặc đúng `gap_px`) mỗi cạnh; nút Maximize gốc của Windows giữ nguyên hành vi. |
| FE-01 | Trên bản cũ, thay đổi năm mục Explorer để tạo mốc rồi mở bản mới với cùng hồ sơ thử. Vào **Khôi phục an toàn**, chọn bộ lọc mốc Explorer cũ và bấm **Khôi phục Explorer**. | Mốc explorer-restore-v1.bin (CWE1) đọc được. Năm giá trị Hidden, HideFileExt, UseCompactMode, LaunchTo và HideIcons trở về mốc gốc, gồm cả mục chưa thiết lập. Mốc và nút biến mất sau khi tất cả mục đã được khôi phục. |
| FE-02 | Sau khi tạo mốc bằng bản cũ, đổi lại một tùy chọn Explorer ngoài ứng dụng. Trong bản mới, bấm **Khôi phục Explorer**, từ chối xác nhận rồi thử lại và chấp nhận. Thử thêm lỗi ghi hoặc đọc lại. | Ứng dụng hỏi trước khi ghi đè. Khi từ chối hoặc khôi phục lỗi, mục liên quan vẫn có mốc để thử lại. Khi chấp nhận, ứng dụng đọc lại và xác minh giá trị gốc. |
| FE-03 | Bật/tắt **Hiện giây đồng hồ** (`ShowSecondsInSystemClock`) trên trang **Taskbar nâng cao**, sau đó khôi phục từ mốc Taskbar; kiểm tra đọc lại tệp mốc `CWT2` 8 hàng cũ. | Đồng hồ khay hệ thống hiện/ẩn giây đúng trên 25H2/26H2; mốc `CWT2` cũ vẫn đọc được không lỗi và nâng cấp an toàn sang 19 hàng. |
| TE-01 | Trong phần mở rộng của **Taskbar**, thử các công tắc. Mở danh sách cho `MMTaskbarMode`, `ExtendedUIHoverTime` và `JumpListItems_Maximum`. Chọn trực tiếp một mục, rồi bấm **Áp dụng** và **Khôi phục**. | Ba danh sách đánh dấu giá trị hiện tại hoặc giá trị đang chờ áp dụng. Registry đọc lại khớp từng mục. Aero Peek ghi `0` khi Bật và `1` khi Tắt. Khôi phục trả đúng giá trị gốc hoặc xóa khóa vốn chưa thiết lập. |
| TH-09 | Trên trang **Chủ đề Windows**, bật/tắt **Màu nhấn thanh tiêu đề & viền cửa sổ** (`DWM\ColorPrevalence`) và công tắc **Tự động theo nền** (`AutoColorization`), kiểm tra tương thích ngược mốc `CWH1` cũ và khôi phục riêng từng mục. | Thanh tiêu đề cửa sổ phản ánh màu nhấn, bật/tắt `AutoColorization` đọc lại khớp `1`/`0`, mốc `CWH1` cũ nạp không lỗi và nâng cấp an toàn sang `CWH2`. |
| IC-04 | Mở tab **Biểu tượng hệ thống (CLSID)** trên trang **Biểu tượng**, đổi biểu tượng `.ico` cho **This PC**, **Thư mục người dùng**, **Mạng**, **Thùng rác (trống/đầy)** rồi khôi phục từng mục và **Khôi phục tất cả**. | Khóa `HKCU\...\Explorer\CLSID\{...}\DefaultIcon` cập nhật kèm `SHChangeNotify`; mốc `system-icons-v1.bin` (`CWSI1`) bảo toàn kiểu `REG_EXPAND_SZ` hoặc xóa giá trị nếu ban đầu chưa thiết lập; mục xuất hiện trong **Khôi phục an toàn**. |
| WM-05 | Trên trang **Quản lý cửa sổ**, thêm tiến trình ngoại lệ bằng nhập tay (`notepad`) và **Chọn .exe…**, bấm dấu `×` để xóa từng mục (kể cả xóa hết toàn bộ), mở lại ứng dụng và bấm **Mặc định**. | Danh sách ngoại lệ lưu chuẩn xác kể cả khi rỗng (`exceptions_explicit=1`), tiến trình vừa thêm bị bỏ qua ngay khi mở cửa sổ mới. |
| WM-06 | Ghi trạng thái màu nhấn viền và thanh tiêu đề trong Windows Settings. Bật rồi tắt **Viền cửa sổ ứng dụng** từ **Quản lý cửa sổ**, kiểm tra mốc `CWB1` trong trung tâm khôi phục, sau đó bấm **Khôi phục viền cửa sổ**. | Quản lý cửa sổ và Windows Settings phản ánh cùng một giá trị (`DWM\ColorPrevalence`). Cửa sổ do Windows vẽ viền hiển thị màu nhấn. Khôi phục trả chính xác trạng thái ban đầu và xóa mốc `window-border-restore-v1.bin`. |
| WD-06 | Trên trang **Widget desktop**, bật **Đồng hồ desktop** rồi đổi lần lượt 4 góc, 3 cỡ chữ (`Nhỏ`/`Vừa`/`Lớn`) và **Hiện ngày / Chỉ giờ**; đóng rồi mở lại ứng dụng. | Đồng hồ di chuyển đúng 4 góc trong `rcWork` theo DPI, co giãn kích thước khi ẩn ngày, tùy chọn lưu trong `clock-widget-v1.txt` (`CWCK1`) trong khi trạng thái bật widget vẫn mặc định tắt ở phiên mới. |
| PR-01 | Tạo và chuyển hai hồ sơ Taskbar và Quản lý cửa sổ. Mở thêm một hồ sơ CWPR1 cũ có các dòng explorer.*, áp dụng, cập nhật rồi mở lại. | Taskbar và Quản lý cửa sổ tiếp tục đọc và áp dụng từ hồ sơ cũ. Các giá trị Explorer không được áp dụng hoặc ghi vào hồ sơ mới. Thay đổi Taskbar qua hồ sơ vẫn có mốc CWT2. |
| PR-02 | Chọn Chi tiết. Thử mục mặc định, giá trị ngoài miền và tự ẩn tạm. Tạo bản sao CWPR1 có mã hồ sơ trùng hoặc mục Taskbar lặp. | Phân biệt mặc định và mục bị bỏ qua. Không lưu tự ẩn tạm. Từ chối hồ sơ trùng. |
| PR-03 | Dùng mốc CWT2 dở có giá trị khớp đích. Giả lập lỗi đọc lại mục khác. Chặn ghi window-manager-v1.txt và đổi phím tắt. | Hoàn tất mục khớp, giữ mốc gốc và mục lỗi. Chi tiết nêu lỗi. Không hiện Đang dùng khi có cảnh báo. Không thay phím tắt nếu lưu thất bại. |
| PR-04 | Trên build hỗ trợ, bật tự ẩn, Hiện nhanh và theo dõi Alt+Tab. Chuyển sang hồ sơ tắt tự ẩn. | Đọc lại tự ẩn đã tắt, ngừng theo dõi chuột và Alt+Tab. Kiểm tra đăng ký Raw Input và thử bật lại. |

Windows 11 26H2 x64 **26300.10251**. Kiểm tra một phần PR-01 bằng bản Release chạy ẩn với LocalAppData biệt lập. Hồ sơ CWPR1 có cấu hình cửa sổ và dòng Explorer cũ. Xác nhận có nút Chi tiết, áp dụng ghi chiều rộng 85% và lề 12 px, thoát bình thường. Lệnh --probe nhận diện Taskbar với tự ẩn tắt. Kiểm thử Rust xác nhận phần giải mã và xem trước của PR-02, xử lý mốc dở và lỗi đọc lại của PR-03, cùng TS-09, TB-04, RV-02, RV-06 ở mức giả lập hoặc định dạng tệp. Chưa xác nhận thay đổi trên Explorer thật, lỗi ghi cấu hình cửa sổ, PR-04, DPI, tài nguyên và 25H2.


Hồi quy WM-02 trên Windows 11 26H2 x64 **26300.10248**: ẩn rồi hiện lại cùng HWND sau khi đặt kích thước 640 × 360. Bản trước sửa đổi cỡ thành 1882 × 1027. Bản Release `target/taskbar-window-lifecycle` giữ kích thước 640 × 360 và tọa độ ban đầu. Test `existing_or_reshown_windows_do_not_get_another_resize` xác nhận chỉ lần hiện đầu tiên sau sự kiện tạo được xét để đổi cỡ.
