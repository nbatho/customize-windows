# TODO

Cập nhật ngày 31/12/2026. Ưu tiên nghiệm thu Taskbar và khôi phục trước khi mở rộng tính năng. Xem [kết quả trên 26300.9974](docs/plans/kiem-thu-qa-ba.md#hồi-quy-taskbar-và-khôi-phục-ngày-24122026), [kế hoạch triển khai](docs/plans/ke-hoach-trien-khai.md) và [quy trình phát hành](docs/releasing.md).

`[x]` đã xác nhận trong phạm vi ghi ở dòng đó · `[~]` còn thiếu bằng chứng · `[ ]` chưa làm.

---

## Phạm vi nghiệm thu Windows

Dùng Windows 11 26H2 x64 làm mốc chính. Bỏ qua việc chạy lại trên 25H2 khi không có khác biệt đáng kể. Nếu có thay đổi phụ thuộc phiên bản hoặc lỗi riêng trên 25H2, chỉ chạy lại các ca bị ảnh hưởng theo [quy tắc chọn phiên bản](docs/plans/kiem-thu-qa-ba.md#chọn-phiên-bản-windows).

## Giai đoạn 1 theo kế hoạch hoàn thiện — Kính mờ

Theo [prompt cập nhật](docs/plans/prompt-hoan-thien-app.md). Các mục đánh số bên dưới lưu tiến độ theo kế hoạch cũ.

- [x] GL-17 biệt lập trên 26300.10251. Tái hiện và sửa lỗi ghép Grid đã gỡ, kiểm tra định danh dùng lại, tiêu điểm, số điểm và ngưỡng sau đổi kích thước. [Nguồn và quyết định tái sử dụng](docs/plans/nghien-cuu-tai-su-dung.md).
- [x] GL-15 đến GL-17 biệt lập. Khôi phục lại sau lỗi trả cọ, bỏ qua Grid có tên lạ và chỉ tính điểm sáng lên khi đổi nền đen sang trắng. [Kết quả trước và sau sửa](docs/plans/kiem-thu-qa-ba.md#rà-soát-bổ-sung-ngày-31122026).
- [x] Thử cọ Start, Win+A trên XAML riêng và Win+N trên cửa sổ mẫu. [Lệnh và kết quả](docs/plans/kiem-thu-qa-ba.md#kính-mờ-nền-windows).
- [x] [GL-15 đến GL-17 tự động trên Explorer thật](docs/plans/kiem-thu-qa-ba.md#explorer-thật-trên-2630010251-ngày-31122026). Home đạt 139/144 ở sáng và 137/144 ở tối. Gallery đạt 80/144 ở cả hai chủ đề. Không giảm sau khi đổi kích thước. Đã xác nhận menu Vẽ trong phiên thử.
- [x] GL-15 và GL-16 trên 26300.10251. Buộc dừng ứng dụng khi còn hai cửa sổ mẫu, thử cả hai chế độ trước và sau đo RAM. Cả bốn lần đều trả vật liệu, gỡ mốc và giữ nguyên tiến trình Explorer.
- [x] [Dọn tài nguyên Explorer trên 26300.10251](docs/plans/kiem-thu-qa-ba.md#đối-chứng-handle-và-ram-trên-2630010251). Dọn mục WinUI đã gỡ khi không có lượt vẽ tiếp theo, giữ dữ liệu hoàn tác và dùng handle có chủ sở hữu khi tạo luồng chờ. Đã thử lại khôi phục sau khi buộc dừng ứng dụng.
- [~] GL-19 trên 26300.10251. Đã đo 40 cửa sổ mỗi chế độ trên ba tiến trình Explorer mới, thêm 10 với Cả thanh lệnh. Tăng cùng 40 handle Process và 40 Composition ở cả ba chế độ. Chưa thấy RAM tăng vượt đối chứng do bật kính. Cần lặp ở ba phiên đăng nhập riêng và theo dõi dài hạn.
- [~] [GL-19 dài hạn theo phiên đăng nhập](docs/plans/kiem-thu-qa-ba.md#gl-19-dài-hạn-theo-phiên-đăng-nhập-trên-2630010251). Đã đo đối chứng 120 cửa sổ. Sau dọn 180 giây còn tăng 82,50 MiB và 2.547 handle khi tắt app. Chờ hai lượt đăng nhập tiếp theo để đánh giá phần tăng do từng chế độ kính.
- [~] GL-20 trên 26300.10251. Đổi sáng tối 20 lượt mỗi chế độ trên năm cửa sổ. Khi bật kính, 100/100 lần không báo trộn màu. Buộc dừng ứng dụng đã trả cả năm khung, gồm một cửa sổ thu nhỏ. Cần đo tương phản từng vùng và thử thêm thẻ.
- [x] GL-17 trên 26300.10251. Chuyển Home và Gallery qua lại với thư mục ở giao diện tối, buộc dừng ứng dụng và xác nhận cả hai cửa sổ tự trả nền gốc.
- [~] GL-15 đến GL-20. Cần thử lại bản sửa trên 26300.9974, kiểm tra bảng hệ thống qua nhiều chủ đề, thẻ, thao tác tệp và độ tương phản. Giữ khóa mặc định đến khi đủ bằng chứng thủ công.

## Giai đoạn 0 — Dựng lại môi trường build

Đã kiểm tra trên Windows 11 26H2 x64 26300.10251 và 26300.9974.

- [x] Dùng Rust MSVC x64, SDK và rc.exe trong target/build-tools cùng linker Visual Studio.
- [x] Cargo check, fmt và Clippy với cảnh báo là lỗi theo CONTRIBUTING.md.
- [x] [Hồi quy bảo vệ mốc Taskbar](docs/plans/kiem-thu-qa-ba.md#kiểm-tra-bảo-vệ-mốc-taskbar-ngày-24122026) trên 26300.9974 đạt 127 test Rust và 6 test Python. Chủ động loại 4 test ghi HKCU tạm, giữ 6 ca chuyên biệt chạy riêng.
- [ ] Chạy đủ 131 test Rust mặc định trên máy thử cho phép ghi khóa HKCU tạm.
- [~] Release chạy với hồ sơ biệt lập trên 26300.9974. Dùng `/NOIMPLIB` riêng cho DLL XAML. Rust 1.100.1 và rust-lld giữ đủ hai hàm COM, không sinh .dll.lib. Cần dựng lại bằng link.exe để kiểm tra LNK4104.

---

## Giai đoạn 1 — Vỏ giao diện

Đã đối chiếu bản Release trên Windows 11 26H2 x64 26300.10251. Danh sách 4 BUTTON, 1 EDIT và 2 STATIC thuộc giao diện cũ. Bản desktop hiện tại tự vẽ BUTTON và LISTBOX, vẽ nhãn bằng GDI và dùng EDIT có màu nền, chữ gợi ý và phông chữ theo DPI.

- [x] Manifest Common Controls v6, DPI, longPathAware, thông tin phiên bản và biểu tượng.
- [x] Kiểm tra nút, ô tìm kiếm, nhãn và danh sách thả xuống. Sửa chữ gợi ý khó đọc trên nền tối và vòng đời phông chữ.
- [x] Đối chiếu Cài đặt sáng/tối với [khung Figma 165:2107](https://www.figma.com/design/f2YdZuXl84Rxt7ujsdbd93?node-id=165-2107). Giữ màu Windows và sáu trang hiện hành. Không thêm chức năng khởi động cùng Windows từ bản vẽ.
- [x] Sửa ánh xạ thanh độ mờ từ 20% đến 100%. Hiển thị RAM riêng và CPU theo hai lần đo.
- [~] Đã kiểm tra 96 DPI và vòng đời cửa sổ. Còn Narrator, tương phản cao, DPI 150%/200%, logo và menu khay bằng chuột, đăng ký lại biểu tượng sau khi khởi động lại Explorer (UI-01 đến UI-09, AD-11).

---

## Giai đoạn 2 — Nghiệm thu tùy chọn Taskbar

Hai preset cũ của Taskbar cơ bản đã gỡ. Preset **Gọn** trong phần bố cục Dock vẫn còn. Xem [kết quả TS-01 đến TS-10](docs/plans/kiem-thu-qa-ba.md#năm-tùy-chọn-taskbar-của-bản-đầu) cho phạm vi từng ca.

- [x] Windows 11 26H2 x64 26300.10251, khóa HKCU thử riêng. Kiểm tra căn nút, gộp chính/phụ, Search, Widgets, Task View qua toàn bộ giá trị, đọc lại CWT2 và khôi phục.
- [x] Bản Release kiểm tra tạo/hủy thay đổi và phím Esc, Space trên ba danh sách. Xác nhận Widgets bị khóa riêng khi thiếu gói.
- [x] TS-07, TS-09 và TS-10 kiểm tra xung đột, sai lệch sau ghi và hoàn trả DWORD ngoài miền.
- [x] Trên 26300.9974 kiểm tra đủ 18 mục Registry ở HKCU riêng, đọc lại sau từng giá trị, khôi phục và kiểm tra mốc rỗng.
- [~] TS-01, TS-02, TS-07 cần đối chiếu cả hai chiều giữa ứng dụng, Settings và Taskbar thật, kể cả mục vốn thiếu giá trị. Giữ riêng bằng chứng cho từng ca.
- [~] TS-03 đến TS-06, TS-08 cần hai màn hình, các mức gộp và Search, Win+S, Win+Tab, căn nút khi tự ẩn, chính sách và khởi động lại Explorer. TS-09, TS-10 đã có mô phỏng lỗi và HKCU biệt lập.

### Taskbar nâng cao

- [~] TA-01 đến TA-04 trên **26300.10248 và 26300.10251** mới có bằng chứng nền trong suốt cơ bản. Đo các mức nền, viền, thích ứng, khả năng đọc và bấm, RAM và CPU. Thử tắt, khôi phục, đóng đột ngột, Explorer tạo lại Taskbar. Đã kiểm tra khóa XAML riêng trên 26300.9974.
- [x] TA-09 trên 26300.9974 xác nhận vùng Taskbar chính khi tự ẩn và khôi phục đúng trạng thái ban đầu. Đã đối chiếu mốc tạm sau khôi phục.
- [~] TA-05 đến TA-09 đã kiểm tra 64 tổ hợp quy tắc và trạng thái cửa sổ. TA-08 đã thử mốc không ghi được, xung đột và thoát ở 4 thời điểm với AppBar giả. Còn phím tắt, kéo cửa sổ, toàn màn hình, cạnh chung và sự cố thật trên máy có snapshot.
- [~] TA-10 đã kiểm tra hai quy tắc .exe, chọn trùng tên khác hoa thường ASCII, xóa và trở về nền chung hoặc thích ứng. Còn chuyển tiêu điểm thật, phóng to và thu nhỏ trên bản hỗ trợ.
- [~] TA-11, TA-12 đã kiểm tra 4 preset và 2.116.800 tổ hợp lựa chọn Dock qua mã hóa và giải mã. Còn đối chiếu nền, viền, lề, bo góc, chiều cao, biểu tượng, vùng bấm và nút ở nhiều DPI trên Explorer thật.
- [~] TA-13 đã thử thiếu phần tử, cây sai, lỗi trước và sau ghi, thay đổi Height, Margin và Opacity bên ngoài, hoàn tác từng mục và thử lại bằng bộ giả lập. Còn kiểm tra COM thật, cây XAML tạo lại và thoát bất thường trên bản hỗ trợ.

---

## Giai đoạn 3 — Hiện nhanh và Alt+Tab

Hai công tắc trong **Taskbar → Hiện nhanh** và tìm kiếm Ctrl+K chỉ bật trên Windows 11 26H2 x64 **26300.9974**. Dữ liệu cũ có 10 lượt mặc định, 10 lượt Hiện nhanh và 5 lượt sau khi tắt, chỉ đo hình học. Chỉ mở thêm bản dựng khi có bằng chứng bật, tắt và khôi phục trên đúng bản đó.

- [x] TB-18 kiểm tra khóa cả hai công tắc trên 26300.10251 và giữ các tùy chọn Taskbar tương thích.
- [x] TB-20 kiểm tra 20 vòng đăng ký/gỡ Raw Input thật qua các hàm Áp dụng và dừng, cùng giải phóng khi thoát. Chưa chạy toàn bộ luồng GUI trên bản hỗ trợ.
- [x] TB-23 kiểm tra bỏ qua sự kiện cũ sau tắt, bật lại và độc lập giữa đăng ký chuột với theo dõi Alt+Tab.
- [x] Kiểm tra công cụ đo giữ mốc khi Explorer khởi động lại hoặc có xung đột. Kiểm tra tính p95 và từ chối dữ liệu thiếu mẫu. Chặn dùng lại cùng tệp cho nhiều cấu hình, kiểm tra độc lập cả hai mốc ở sát ngưỡng một khung hình.

- [ ] Đo lại ≥30 lượt mỗi cấu hình, lấy p95 cho cả hai mốc: phản hồi đầu tiên và sẵn sàng thao tác
- [ ] Đo đối chứng **KDE Plasma 6** trên cùng phần cứng, màn hình và chuột; ghi phiên bản Plasma, chế độ tự ẩn, cài đặt hoạt ảnh và tần số màn hình
- [ ] Đo trên bản dựng 26H2 hỗ trợ Hiện nhanh. Chỉ đo thêm trên 25H2 nếu mở hỗ trợ cho bản dựng đó.
- [ ] Chốt ngưỡng nghiệm thu từ dữ liệu bản thử
- [~] Đã giả lập cạnh chung và hai kích thước Taskbar. Thử hai màn hình, DPI khác nhau, rê vào rồi rời cạnh nhanh, Snap và ứng dụng toàn màn hình (TB-13 đến TB-21)
- [ ] TB-17: hồi quy RAM và CPU khi bật Hiện nhanh
- [x] TB-04: mô phỏng bộ chuyển báo đã nhận lệnh nhưng trạng thái đọc lại giữ nguyên
- [~] TB-22 đến TB-25 đã thử nhận diện toàn màn hình với HWND ẩn và hai vùng màn hình giả. Còn chuyển tiêu điểm và kiểm tra Taskbar đích thật khi bật **Hiện Taskbar sau Alt+Tab**.
- [~] Xác nhận lại TB-20 qua giao diện trên bản hỗ trợ, gồm tự ẩn ban đầu tắt và bật, tắt riêng và Khôi phục.

---

## Giai đoạn 4 và 5 — Đã dừng

Giữ Quản lý cửa sổ, Hồ sơ cá nhân và đường khôi phục mốc Explorer cũ (FE-01, FE-02). Dừng mở rộng hai mô-đun đầu. Hình nền, biểu tượng ứng dụng và thư mục, chủ đề, Start, widget desktop, chế độ Desktop và trang File Explorer đã gỡ.

---

## Giai đoạn 6 — Khôi phục, Tải ứng dụng và hiệu năng

- [~] RV-01 đến RV-04, RV-07 đến RV-11 đã có ca tắt tiến trình con giữa hai lần áp dụng, nạp lại mốc, khôi phục lặp và từ chối tệp hỏng. Còn chạy trọn luồng trên giao diện với snapshot.
- [~] RV-05, TS-07 đã kiểm tra từ chối ghi đè và bỏ qua mốc mới hoặc bị thay trong lúc chờ xác nhận mục khác. Còn đổi trực tiếp từ Settings rồi xác nhận từng mục.
- [~] RV-06, RV-15, RV-16 đã chặn ghi tệp tạm, kiểm tra đọc lại, khóa và mốc CWX1 bị cắt dở. Còn kiểm tra luồng bật từng công tắc trên giao diện thật và đóng đột ngột khi có phiên XAML.
- [~] RV-12, RV-13 đã mở Release hai lần trên desktop thử không có Taskbar, giữ nguyên cửa sổ đầu và mốc giả. Còn khởi động lại Explorer thật và thử Áp dụng, Khôi phục sát nhau.
- [x] RV-14 giả lập từ chối ghi tại từng mục trong 19 mục Taskbar khi áp dụng và khôi phục. Đã kiểm tra tên mục lỗi, mốc chờ, các mục khác và thử lại.
- [x] RV-17 trên 26300.9974 ở 96 DPI, Release phân trang đủ 25 mốc giả trong 3 nhóm. Lọc riêng 19 mốc Taskbar, chuyển trang và đọc lại khi số mốc giảm.
- [ ] Gỡ ứng dụng khi còn thay đổi Taskbar trên máy thử có snapshot.
- [x] Đọc được mốc `CWT1` cũ bằng định dạng `CWT2`

### Tải ứng dụng

- [x] AD-03, AD-06 đối chiếu 60/60 nguồn WinGet và tải riêng 7-Zip. Có đủ 60 logo cho 10 nhóm.
- [~] AD-01, AD-02, AD-05, AD-07, AD-11 đã thử hai hồ sơ tạm trên cùng máy, ID ngoài kho, nhập CW1, lỗi dữ liệu, lọc, phân trang và mở lại ở 96 DPI. Còn clipboard hai máy, sáng/tối, logo và các DPI còn lại.
- [~] AD-03, AD-04 đã giả lập tải hỗn hợp, lỗi ngoại tuyến, thử lại riêng gói lỗi và dừng giữa lượt. Còn thử WinGet thật với lỗi mạng, chuyển tab, thoát và đo tài nguyên khi tải.
- [~] AD-08 đến AD-10 đã kiểm tra điều kiện WinGet, xác minh thư mục đích và nhật ký CWAI1. Trên VM có snapshot, thử đổi ổ, đường dẫn tiếng Việt, từ chối UAC, ổ rời, gói đã có, gói bỏ qua vị trí, cài và gỡ thực tế.

### Hiệu năng

- [x] [PF-01 ở khay và PF-04](docs/benchmarks/2026-12-24-taskbar-resources.md) trên 26300.9974, ba lượt 5 phút. RAM riêng cao nhất 1,746 MiB, commit 2,383 MiB, CPU 0,00000% theo bộ đếm. Trong các mốc 15 MiB, 25 MiB và 0,5% khi Hiện nhanh và XAML tắt.
- [~] [PF-01 khi mở](docs/benchmarks/2026-12-24-taskbar-resources.md#pf-01-khi-mở-trên-desktop-biệt-lập) đã đo 3 lượt 5 phút trên bản trung gian ở desktop biệt lập và 15 giây trên bản cuối. Còn đo đủ thời gian trên desktop có Explorer với bản cuối.
- [x] [PF-03 khi tắt hiệu ứng](docs/benchmarks/2026-12-24-taskbar-resources.md#pf-03-sau-khi-thêm-phân-trang). Đã lấy mẫu từng vòng mở và thu về khay, 20 vòng sau làm nóng. RAM riêng tối đa 1,723 MiB, commit 2,355 MiB và 198 handle.
- [ ] PF-02, PF-03, PF-05 đo trên bản hỗ trợ XAML khi tắt, bật và sau khôi phục. RAM riêng tăng thêm của Explorer ≤ 15 MiB.
- [~] PF-06 đã so Release chuẩn và bản tối ưu kích thước. Còn kiểm tra đủ luồng, lưu PDB tương ứng và đo gói đã ký.

---

## Giai đoạn 7 — Ký số, đóng gói, phát hành

Đang treo ở câu hỏi mở của kế hoạch: danh tính nhà phát hành và nhà cung cấp ký số chưa chốt.

- [ ] Xác định danh tính nhà phát hành
- [ ] Chọn nhà cung cấp chứng thư
- [ ] Tạo bộ cài Win32 x64 tải trực tiếp
- [ ] Kèm GPL-3.0-only và thông báo bên thứ ba, dựng thử từ gói nguồn sạch và cung cấp miễn phí mã nguồn tương ứng cạnh từng bản tải theo [quy trình phát hành](docs/releasing.md).
- [ ] Kèm `ICON-SOURCES.md` và `LICENSE-Dashboard-Icons.txt` cùng EXE, DLL đúng phiên bản
- [ ] Ký Authenticode và đóng dấu thời gian cho bộ cài, ứng dụng, DLL mod và trình gỡ cài đặt
- [ ] Xác minh chữ ký và dấu thời gian bằng SignTool
- [ ] Cài đặt và gỡ cài đặt qua luồng Windows trên máy sạch, ghi dung lượng
- [ ] Kiểm thử **Smart App Control ở trạng thái On** trên 26H2 x64, từ tài khoản người dùng thường, đi hết luồng cài → bật tắt từng tùy chọn → khôi phục → gỡ
- [ ] Đọc nhật ký Code Integrity nếu thành phần nào bị chặn
- [ ] Xác nhận lại độ phản hồi taskbar từ bộ cài đã ký

---

## Điều kiện ra mắt bản đầu

Giữ gói ở giai đoạn kiểm thử khi còn một điều kiện chưa đạt:

- [ ] Taskbar qua QA trên 26H2 x64 và các ca bổ sung khi có khác biệt đáng kể
- [ ] Hiện nhanh đạt trên ít nhất một bản dựng 26H2 x64 và có bằng chứng cho từng bản dựng công bố
- [ ] Công bố rõ bản dựng nào bật được từng tính năng
- [ ] Gói đã ký vượt qua toàn bộ luồng với Smart App Control On

Ghi riêng kết quả TS-01, TS-02 và TS-07 trên 26H2 và các phiên bản đã thử bổ sung.
