# TODO

Danh sách việc còn lại của CustomizeWindows, sắp theo thứ tự nên làm. Thứ tự chạy và nghiệm thu từng chức năng, từ đơn giản tới phức tạp, ở [kế hoạch chạy tuần tự](docs/plans/ke-hoach-chay-tung-chuc-nang.md). Nguồn: [kế hoạch triển khai](docs/plans/ke-hoach-trien-khai.md), [bộ ca QA/BA](docs/plans/kiem-thu-qa-ba.md) và rà soát mã nguồn ngày 11/12/2026.

Quy ước: `[ ]` chưa làm · `[~]` làm một phần, còn điều kiện chưa đạt · mã ca QA trong ngoặc.

---

## Giai đoạn 0 — Dựng lại môi trường build

Chặn mọi việc còn lại. Máy hiện tại không có `cargo` và `rustc` trong PATH, không có `~/.cargo` lẫn `~/.rustup`. Bản `target/release` cuối là 08/12/2026, cũ hơn commit `e4b4f7d` (sync Desktop Suite với Figma, 10/12/2026), nên đợt thay đổi giao diện gần nhất chưa từng được biên dịch hay chạy thử.

- [ ] Cài lại Rust toolchain x64 MSVC và đưa vào PATH
- [ ] Mở Developer PowerShell của Windows SDK, hoặc đặt biến `RC`, vì `crates/app/build.rs` gọi `rc.exe` để nhúng tài nguyên
- [ ] `cargo check --workspace` trên commit hiện tại
- [ ] `cargo test --workspace` — 48 test đơn vị hiện có phải xanh
- [ ] `cargo clippy --workspace -- -D warnings`
- [ ] Build `--release` và mở ứng dụng, đối chiếu từng trang với Figma để chốt danh sách lỗi giao diện thật

---

## Giai đoạn 1 — Vỏ giao diện

Commit `a8aa713` đã thêm `crates/app/resources/app.manifest`, `app.rc`, `app.ico` và `build.rs`. Manifest khai báo Common Controls v6, Per-Monitor V2, `longPathAware` và `asInvoker`. Còn lại là đối chiếu xem 7 control Win32 gốc đã ăn theo theme hay chưa. Toàn bộ mã nguồn vẫn không gọi `OpenThemeData` hay `DrawThemeBackground` lần nào.

- [x] Thêm manifest cho `crates/app`, khai báo Common Controls v6, DPI và `longPathAware` — xong ở `a8aa713`
- [x] Nhúng version info và icon ứng dụng vào cùng resource — xong ở `a8aa713`, `app.rc` lấy số từ `CARGO_PKG_VERSION`
- [ ] Đối chiếu lại 7 control native sau khi có manifest; cái nào vẫn lệch thì chuyển sang tự vẽ như phần còn lại
- [ ] Rà hai trang mới nhất (Chế độ Desktop, Cài đặt) với [thiết kế Figma](https://www.figma.com/design/f2YdZuXl84Rxt7ujsdbd93?node-id=2-27) sau đợt sync chưa chạy thử

Prompt dùng được ngay cho giai đoạn này, cùng với hover và tooltip, ở [kế hoạch prompt cho hover và tooltip](docs/plans/prompt-hover-giao-dien.md). Manifest là giai đoạn 0 trong đó.

Không nằm trong phạm vi bản đầu, chỉ ghi lại: kính mờ và bóng nhiều lớp cần renderer có compositor, hiện `desktop_mode.rs:1087` ghi rõ GDI bỏ qua hai hiệu ứng này.

DPI đã xong: `PER_MONITOR_AWARE_V2` được đặt ở `desktop.rs:2241`.

---

## Giai đoạn 2 — Mở khóa hai preset Taskbar

Hiện hai nút **Gọn** và **Làm việc** bị khóa và danh sách mục để trống, vì TS-01, TS-02 và TS-07 chưa đạt trên cả hai phiên bản mục tiêu. Đây là tính năng đầu bảng của bản đầu mà người dùng bấm vào không thấy gì xảy ra.

- [ ] Chạy TS-01 đến TS-10 trên một bản dựng của 25H2 và một của 26H2
- [ ] TS-01 (căn nút `TaskbarAl`), TS-02 (gộp nút `TaskbarGlomLevel`) và TS-07 (kiểu Search) phải đạt trên cả hai phiên bản
- [ ] Mục nào không đạt thì rút khỏi preset và ghi lý do vào kế hoạch, thay vì giữ trong preset ở trạng thái khóa
- [ ] Mở khóa hai nút preset và bỏ câu nêu lý do khi đã có ít nhất một mục đạt
- [ ] TS-09: giả lập bộ chuyển báo ghi thành công nhưng đọc lại giữ giá trị cũ, kiểm tra ứng dụng báo mục đó chưa đạt

---

## Giai đoạn 3 — Hiện nhanh và Alt+Tab

Prototype đã đo 25 lượt bằng chuột thật trên Windows 11 26H2 x64 **26300.9974**. Nghiệm thu yêu cầu nhiều hơn.

- [ ] Đo lại ≥30 lượt mỗi cấu hình, lấy p95 cho cả hai mốc: phản hồi đầu tiên và sẵn sàng thao tác
- [ ] Đo đối chứng **KDE Plasma 6** trên cùng phần cứng, màn hình và chuột; ghi phiên bản Plasma, chế độ tự ẩn, cài đặt hoạt ảnh và tần số màn hình
- [ ] Đo trên ít nhất một bản dựng của **25H2** — hiện chưa có số nào
- [ ] Chốt ngưỡng nghiệm thu từ dữ liệu bản thử
- [ ] Thử hai màn hình, DPI khác nhau, rê vào rồi rời cạnh nhanh, Snap và ứng dụng toàn màn hình (TB-13 đến TB-21)
- [ ] TB-17: hồi quy RAM và CPU khi bật Hiện nhanh
- [ ] TB-04: mô phỏng bộ chuyển báo đã nhận lệnh nhưng trạng thái đọc lại giữ nguyên
- [ ] TB-22 đến TB-25: nghiệm thu công tắc thử nghiệm **Hiện Taskbar sau Alt+Tab**
- [ ] Xác minh hủy đăng ký Raw Input sau khi tắt công tắc hoặc bấm Khôi phục

---

## Giai đoạn 4 — Preset File Explorer

Mô-đun E đang ở trạng thái "chờ xác nhận bản dựng". Chưa có bản dựng nào được đánh dấu đủ điều kiện.

- [ ] Thử preset trên máy ảo Windows 11 x64 có snapshot, ghi số bản dựng và bản cập nhật tích lũy
- [ ] Đổi màu nền và đường phân cách của dải tab, thanh địa chỉ và thanh lệnh
- [ ] Xác nhận hiển thị trên cửa sổ đang mở và cửa sổ mới
- [ ] Bật, tắt rồi bật lại
- [ ] Ctrl+L, điều hướng bằng bàn phím, tab và các nút lệnh vẫn hoạt động
- [ ] Sau khi Explorer khởi động lại, vẫn mở được ứng dụng và tắt được preset
- [ ] Chỉ đánh dấu bản dựng đủ điều kiện sau khi kiểm thử khôi phục
- [ ] Trên bản dựng chưa xác nhận, Explorer phải dùng giao diện Windows mặc định

---

## Giai đoạn 5 — Nghiệm thu các mô-đun đã code xong

Cả năm mô-đun đều ở trạng thái "đã triển khai, chờ nghiệm thu trên máy mục tiêu". Mã nguồn không có một `TODO`, `FIXME` hay `unimplemented!()` nào, nên phần việc ở đây là chứng minh trên máy thật, không phải viết thêm.

- [ ] **Hình nền tĩnh** (mô-đun A) — `IDesktopWallpaper`, dự phòng `SPI_SETDESKWALLPAPER`, cả ca COM không khả dụng
- [ ] **Hình nền động** — renderer gắn `WorkerW`; đã xác nhận MP4, GIF hai khung và chuỗi BMP trên 26300.9974 ngày 08/12, cần lặp lại trên 25H2
- [ ] **Biểu tượng** (mô-đun B) — `IShellLink` và `desktop.ini`; đã thử bản Release ngày 08/12, cần đủ ca
- [ ] **Chủ đề Windows** (mô-đun C) — sáng/tối và màu nhấn, đối chiếu với Settings, cả ca chính sách khóa màu
- [ ] **Widget desktop** (mô-đun F) — đồng hồ cố định
- [ ] **Chế độ Desktop** (mô-đun G) — đủ ca DT-01 đến DT-09, gồm DT-06 đo RAM, CPU, số handle và DT-09 đối chiếu biểu tượng Figma

Thiếu dữ liệu, chưa có nguồn: đo sáng, thông tin pin và thời tiết trong Figma cần tích hợp riêng. Quyết định cắt khỏi bản đầu hay làm thêm.

- [ ] Chốt: cắt ba ô thiếu dữ liệu khỏi Chế độ Desktop, hay tìm nguồn dữ liệu

---

## Giai đoạn 6 — Khôi phục và tài nguyên

- [ ] RV-06 và RV-15: ghi mốc hoặc đọc lại mốc thất bại thì không thay đổi gì, giao diện nêu lý do
- [ ] Thử áp dụng hai lần, chuyển qua lại hai preset, đóng đột ngột giữa chừng, mở lại rồi khôi phục
- [ ] Đổi cài đặt từ Windows rồi áp dụng lại, kiểm tra báo xung đột trước khi ghi đè
- [ ] Gỡ cài đặt khi preset đang bật
- [ ] Đọc được mốc `CWT1` cũ bằng định dạng `CWT2`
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
- [ ] Kiểm thử **Smart App Control ở trạng thái On** trên 25H2 và 26H2, từ tài khoản người dùng thường, đi hết luồng cài → bật tắt từng tùy chọn → khôi phục → gỡ
- [ ] Đọc nhật ký Code Integrity nếu thành phần nào bị chặn
- [ ] Xác nhận lại độ phản hồi taskbar từ bộ cài đã ký

---

## Điều kiện ra mắt bản đầu

Giữ gói ở giai đoạn kiểm thử khi còn một điều kiện chưa đạt:

- [ ] Taskbar và hai preset qua QA trên **cả** 25H2 và 26H2 x64
- [ ] Hiện nhanh đạt trên ít nhất một bản dựng của **mỗi** phiên bản
- [ ] Preset Explorer áp dụng và khôi phục được trên ít nhất một bản dựng mục tiêu
- [ ] Công bố rõ bản dựng nào bật được từng tính năng
- [ ] Gói đã ký vượt qua toàn bộ luồng với Smart App Control On

Rủi ro: nếu TS-01, TS-02 và TS-07 không đạt trên 25H2, phải chọn giữa cắt hai preset Taskbar khỏi bản đầu hay hạ phạm vi bản đầu xuống chỉ 26H2.
