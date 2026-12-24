# TODO

Danh sách việc còn lại của CustomizeWindows, sắp theo thứ tự nên làm. Thứ tự chạy và nghiệm thu từng chức năng, từ đơn giản tới phức tạp, ở [kế hoạch chạy tuần tự](docs/plans/ke-hoach-chay-tung-chuc-nang.md). Nguồn: [kế hoạch triển khai](docs/plans/ke-hoach-trien-khai.md), [bộ ca QA/BA](docs/plans/kiem-thu-qa-ba.md) và rà soát mã nguồn ngày 11/12/2026.

Quy ước: `[ ]` chưa làm · `[~]` làm một phần, còn điều kiện chưa đạt · mã ca QA trong ngoặc.

---

## Phạm vi nghiệm thu Windows

Dùng Windows 11 26H2 x64 làm mốc chính. Bỏ qua việc chạy lại trên 25H2 khi không có khác biệt đáng kể. Nếu có thay đổi phụ thuộc phiên bản hoặc lỗi riêng trên 25H2, chỉ chạy lại các ca bị ảnh hưởng theo [quy tắc chọn phiên bản](docs/plans/kiem-thu-qa-ba.md#chọn-phiên-bản-windows).

## Giai đoạn 0 — Dựng lại môi trường build

Đã kiểm tra trên Windows 11 26H2 x64 26300.10251 với công cụ cục bộ trong thư mục build.

- [x] Dùng Rust MSVC x64, SDK và rc.exe trong target/build-tools cùng linker Visual Studio.
- [x] Cargo check, fmt và Clippy với cảnh báo là lỗi theo CONTRIBUTING.md.
- [x] Cargo test cho x86_64-pc-windows-msvc (77 đạt, 3 ca Explorer cần chạy riêng).
- [~] Build Release và chạy thử hồ sơ biệt lập. Còn đối chiếu giao diện và cảnh báo LNK4104 của DLL XAML.

---

## Giai đoạn 1 — Vỏ giao diện

Đã đối chiếu bản Release trên Windows 11 26H2 x64 26300.10251. Danh sách 4 BUTTON, 1 EDIT và 2 STATIC thuộc giao diện cũ. Bản desktop hiện tại tự vẽ BUTTON và LISTBOX, vẽ nhãn bằng GDI và dùng EDIT có màu nền, chữ gợi ý và phông chữ theo DPI.

- [x] Manifest Common Controls v6, DPI, longPathAware, thông tin phiên bản và biểu tượng.
- [x] Kiểm tra nút, ô tìm kiếm, nhãn và danh sách thả xuống. Sửa chữ gợi ý khó đọc trên nền tối và vòng đời phông chữ.
- [x] Đối chiếu Cài đặt sáng/tối với [khung Figma 165:2107](https://www.figma.com/design/f2YdZuXl84Rxt7ujsdbd93?node-id=165-2107). Giữ màu Windows và sáu trang hiện hành. Không thêm chức năng khởi động cùng Windows từ bản vẽ.
- [x] Sửa ánh xạ thanh độ mờ từ 20% đến 100%. Hiển thị RAM riêng và CPU theo hai lần đo.
- [ ] Kiểm tra bổ sung Narrator, tương phản cao thực tế và DPI 150%/200% trên máy tương tác.

---

## Giai đoạn 2 — Nghiệm thu tùy chọn Taskbar

Hai preset Gọn và Làm việc đã gỡ. Xem [kết quả TS-01 đến TS-10](docs/plans/kiem-thu-qa-ba.md#năm-tùy-chọn-taskbar-của-bản-đầu) cho phạm vi từng ca.

- [x] Windows 11 26H2 x64 26300.10251, khóa HKCU thử riêng. Kiểm tra căn nút, gộp chính/phụ, Search, Widgets, Task View qua toàn bộ giá trị, đọc lại CWT2 và khôi phục.
- [x] Bản Release kiểm tra tạo/hủy thay đổi và phím Esc, Space trên ba danh sách. Xác nhận Widgets bị khóa riêng khi thiếu gói.
- [x] TS-07, TS-09 và TS-10 kiểm tra xung đột, sai lệch sau ghi và hoàn trả DWORD ngoài miền.
- [~] Chưa nghiệm thu trọn bộ TS-01 đến TS-10 trên Explorer và Settings. Lượt này chỉ thử Registry riêng trên 26H2. Không yêu cầu chạy lặp trên 25H2 cho cùng luồng.

---

## Giai đoạn 3 — Hiện nhanh và Alt+Tab

Đã triển khai hai công tắc trong **Taskbar → Tùy chọn bổ sung & Quy tắc tự ẩn → Hiện nhanh, Alt+Tab & nút Taskbar** và tìm kiếm Ctrl+K. Chỉ cho bật trên Windows 11 26H2 x64 **26300.9974**. Dữ liệu cũ có 10 lượt mặc định, 10 lượt Hiện nhanh và 5 lượt sau khi tắt, chỉ đo hình học.

- [x] TB-18 kiểm tra khóa cả hai công tắc trên 26300.10251 và giữ các tùy chọn Taskbar tương thích.
- [x] TB-20 kiểm tra 20 vòng đăng ký/gỡ Raw Input thật qua các hàm Áp dụng và dừng, cùng giải phóng khi thoát. Chưa chạy toàn bộ luồng GUI trên bản hỗ trợ.
- [x] TB-23 kiểm tra bỏ qua sự kiện cũ sau tắt, bật lại và độc lập giữa đăng ký chuột với theo dõi Alt+Tab.
- [x] Kiểm tra công cụ đo giữ mốc khi Explorer khởi động lại hoặc có xung đột. Kiểm tra tính p95 và từ chối dữ liệu thiếu mẫu.

- [ ] Đo lại ≥30 lượt mỗi cấu hình, lấy p95 cho cả hai mốc: phản hồi đầu tiên và sẵn sàng thao tác
- [ ] Đo đối chứng **KDE Plasma 6** trên cùng phần cứng, màn hình và chuột; ghi phiên bản Plasma, chế độ tự ẩn, cài đặt hoạt ảnh và tần số màn hình
- [ ] Đo trên bản dựng 26H2 hỗ trợ Hiện nhanh. Chỉ đo thêm trên 25H2 nếu mở hỗ trợ cho bản dựng đó.
- [ ] Chốt ngưỡng nghiệm thu từ dữ liệu bản thử
- [~] Đã giả lập cạnh chung và hai kích thước Taskbar. Thử hai màn hình, DPI khác nhau, rê vào rồi rời cạnh nhanh, Snap và ứng dụng toàn màn hình (TB-13 đến TB-21)
- [ ] TB-17: hồi quy RAM và CPU khi bật Hiện nhanh
- [x] TB-04: mô phỏng bộ chuyển báo đã nhận lệnh nhưng trạng thái đọc lại giữ nguyên
- [~] TB-22 đến TB-25: nghiệm thu công tắc thử nghiệm **Hiện Taskbar sau Alt+Tab**
- [~] Xác nhận lại TB-20 qua giao diện trên bản hỗ trợ, gồm tự ẩn ban đầu tắt và bật, tắt riêng và Khôi phục.

---

## Giai đoạn 4 và 5 — Đã dừng

Không triển khai thêm File Explorer, Hồ sơ cá nhân và Quản lý cửa sổ trong hai giai đoạn này. Giữ nguyên chức năng và dữ liệu đã có, gồm đường khôi phục mốc Explorer cũ. Các ca còn lại của hai giai đoạn này không nằm trong danh sách công việc hiện tại.

---

## Giai đoạn 6 — Khôi phục và tài nguyên

- [ ] RV-06 và RV-15: ghi mốc hoặc đọc lại mốc thất bại thì không thay đổi gì, giao diện nêu lý do
- [ ] Áp dụng hai bộ giá trị Taskbar liên tiếp, đóng đột ngột giữa chừng, mở lại rồi khôi phục
- [ ] Đổi cài đặt từ Windows rồi áp dụng lại, kiểm tra báo xung đột trước khi ghi đè
- [ ] Gỡ cài đặt khi preset đang bật
- [x] Đọc được mốc `CWT1` cũ bằng định dạng `CWT2`
- [ ] PF-01 đến PF-06: RAM riêng ≤ 15 MiB và commit ≤ 25 MiB khi ở khay, phần tăng của `explorer.exe` ≤ 15 MiB khi bật preset, CPU nền, dung lượng bộ cài

---

## Giai đoạn 7 — Ký số, đóng gói, phát hành

Đang treo ở câu hỏi mở của kế hoạch: danh tính nhà phát hành và nhà cung cấp ký số chưa chốt.

- [ ] Xác định danh tính nhà phát hành
- [ ] Chọn nhà cung cấp chứng thư
- [ ] Tạo bộ cài Win32 x64 tải trực tiếp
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
