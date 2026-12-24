# Đo Taskbar trên Windows 11 26H2 ngày 24/12/2026

Windows 11 Pro x64 26300.9974, KB5137299 và KB5135565. Máy ảo VMware có 8 bộ xử lý logic, 8 GiB RAM, một màn hình 96 DPI. Dùng Release 0.1.0 chưa ký trên nhánh `feat/low-risk-customizer`, nền `0d9959e`. Mỗi tiến trình thử có LocalAppData riêng. Hiện nhanh, Alt+Tab và XAML tắt. Không đo độ trễ trên máy ảo.

## PF-01, PF-03 và PF-04

Sau khi làm nóng cửa sổ, gửi WM_CLOSE để thu về khay, mở lại qua thông điệp của biểu tượng khay, kiểm tra đúng PID và trạng thái hiển thị. Sau 20 vòng, lấy mẫu ứng dụng ở khay và Explorer đồng thời mỗi 5 giây bằng [công cụ đo](../../tools/measure-taskbar-resources.py). CPU là tổng thời gian user và kernel tăng thêm chia cho thời gian thực trên một bộ xử lý logic.

| Bản đo | Trạng thái | Khoảng đo | RAM riêng, trung vị / cao nhất (MiB) | Commit, trung vị / cao nhất (MiB) | CPU (%) |
|---|---|---|---:|---:|---:|
| Trước sửa | Cửa sổ mở | 5 giây | 1,742 / 1,742 | 2,395 / 2,395 | 0,00000 |
| Trước sửa | Ở khay | 300 giây | 1,344 / 1,832 | 2,301 / 2,457 | 0,00000 |
| Sau sửa | Cửa sổ mở | 5 giây | 1,676 / 1,676 | 2,316 / 2,316 | 0,00000 |
| Sau sửa | Ở khay, lượt 1 | 300 giây | 1,660 / 1,746 | 2,230 / 2,383 | 0,00000 |
| Sau sửa | Ở khay, lượt 2 | 300 giây | 1,684 / 1,734 | 2,230 / 2,320 | 0,00000 |
| Sau sửa | Ở khay, lượt 3 | 300 giây | 0,527 / 1,348 | 2,230 / 2,289 | 0,00000 |

**Kết quả ở khay.** 183 mẫu trên cùng tiến trình, 61 mẫu mỗi lượt. Trung vị và cực đại lần lượt là **1,660 và 1,746 MiB RAM riêng**, **2,230 và 2,383 MiB commit**. Cả ba lượt đều không ghi nhận tăng thời gian CPU theo bộ đếm tiến trình. Kết quả trong các mốc 15 MiB, 25 MiB và 0,5% một bộ xử lý logic khi các tính năng trên tắt. Tiến trình thoát mã 0. Không suy ra CPU bằng 0 tuyệt đối ngoài độ phân giải phép đo.

Trên bản sau sửa, từ mốc làm nóng đến hết vòng 20 đều có 198 handle, 21 đối tượng GDI và 45 đối tượng USER. Bản trước sửa có 204, 21 và 45. Hai lượt mở cửa sổ ngắn chỉ dùng để đối chiếu ban đầu. Chưa đủ dữ liệu để kết luận thay đổi mã làm giảm RAM hoặc số handle.

### PF-03 sau khi thêm phân trang

Lượt bổ sung trên cùng máy 26300.9974, nền `fb7f78e`, Release chuẩn và hồ sơ trống biệt lập. Bỏ vòng làm nóng. Mỗi vòng lấy mẫu khi mở trang Taskbar và khi thu về khay, chờ 300 ms sau mỗi lần chuyển trạng thái. Kiểm tra PID và trạng thái hiển thị trước khi đọc bộ đếm. Không bật Hiện nhanh, Alt+Tab hoặc XAML.

| Trạng thái | Mẫu | RAM riêng thấp nhất / trung vị / cao nhất (MiB) | Commit thấp nhất / trung vị / cao nhất (MiB) | Handle / GDI / USER |
|---|---:|---:|---:|---:|
| Mở | 20 | 1,688 / 1,723 / 1,723 | 2,332 / 2,355 / 2,355 | 198 / 21 / 45 |
| Khay | 20 | 1,688 / 1,723 / 1,723 | 2,332 / 2,355 / 2,355 | 198 / 21 / 45 |

Khi mở, RAM riêng và commit giữ nguyên từ vòng 6 đến vòng 20. Tiến trình thoát mã 0. SHA-256 của `pf03.csv` lưu ngoài kho là `feed577a5768d37f91f1d21b3b96ed79bd8e018c1ec145cf0ca64b7f1188a31e`. Lượt này chưa đo lại CPU hoặc PF-01 khi mở đủ 3 × 300 giây. Còn lặp PF-03 với bật và khôi phục XAML trên bản dựng tương thích.

### PF-01 khi mở trên desktop biệt lập

Chạy trên cùng máy Windows 11 Pro 26H2 x64 26300.9974, trang Taskbar mở ở 96 DPI. Lượt đầu trên desktop chính ngừng giữa chừng khi cửa sổ không còn ở trạng thái hiển thị cần đo. Loại toàn bộ mẫu của lượt đó.

Chạy lại trên desktop Win32 riêng, không chuyển desktop đang dùng. Không có `Shell_TrayWnd` trong desktop thử. Dùng hồ sơ tạm trống và giữ Hiện nhanh, Alt+Tab, XAML tắt. Kiểm tra PID, cửa sổ còn mở và không thu nhỏ mỗi 5 giây. Bản đo dài là bản trung gian trên nền `fff2945`, sau sửa khôi phục thuộc tính XAML và trước các sửa đổi tự ẩn, mốc chính và tiến độ tải. Đo thêm bản cuối trong 15 giây với cùng cách mở cửa sổ.

| Lượt | Mẫu | RAM riêng trung vị / cao nhất (MiB) | Commit trung vị / cao nhất (MiB) | CPU (%) |
|---|---:|---:|---:|---:|
| Trung gian 1, 300 giây | 61 | 1,535 / 1,621 | 2,078 / 2,230 | 0,00000 |
| Trung gian 2, 300 giây | 61 | 0,973 / 1,602 | 2,137 / 2,168 | 0,00000 |
| Trung gian 3, 300 giây | 61 | 0,672 / 0,988 | 2,078 / 2,164 | 0,00000 |
| Cả 3 lượt trung gian | 183 | 0,977 / 1,621 | 2,078 / 2,230 | 0,00000 |
| Bản cuối, 15 giây | 16 | 1,543 / 1,543 | 2,152 / 2,152 | 0,00000 |

Cả hai tiến trình thoát mã 0. Bộ đếm không ghi nhận thời gian CPU tăng trong các khoảng đo. Chưa xác định nguyên nhân RAM cư trú giảm. Không dùng các số này để kết luận mức tăng RAM của Explorer. Còn đo đủ 3 × 300 giây với bản cuối trên desktop có Explorer.

SHA-256 của EXE trung gian là `c52e2b5f4c4812ce9fe431ba97add301ed73f4634a3c5a64c1dd7b272c70b319`. CSV lưu tạm ngoài kho, SHA-256 của lượt 15 phút là `dc285f316e1bb280d4f15e847b5e45205defb1b31f18ef86e9995ce97f29463a` và lượt 15 giây là `7f59cf02dbd1cc17083e61c1da08d0ba96a1d6514f280b8654bd7c3d14606b7e`.

## PF-02 và PF-05

Explorer giữ nguyên PID trong ba lượt đồng thời với ứng dụng ở khay. Với 183 mẫu, RAM riêng có trung vị 40,539 MiB và cực đại 54,781 MiB. Commit là 115,852 và 116,992 MiB. CPU lần lượt là 0,03125%, 0,03125% và 0,00521% của một bộ xử lý logic. RAM cư trú của cả hai tiến trình giảm ở lượt cuối. Chưa xác định được nguyên nhân trên máy ảo.

Mốc ngắn 5 giây trước khi mở bản sau sửa là 54,531 MiB RAM riêng và 116,988 MiB commit của Explorer. Bản dựng này khóa XAML nên chưa đo được phần tăng khi bật hiệu ứng. Cần chạy cùng kịch bản 3 × 300 giây khi chưa mở ứng dụng, khi ở khay, khi bật hiệu ứng và sau khôi phục trên bản dựng tương thích. Giữ cùng tải, cửa sổ và màn hình. Ghi riêng lượt chuyển tab. Chưa kết luận về ngưỡng tăng 15 MiB của Explorer.

## PF-06

Rust 1.100.1, Windows SDK 10.0.26100.0 và rust-lld, cùng Cargo.lock. Kích thước tính theo byte. PDB lưu riêng.

| Bản dựng | EXE | DLL | Tổng hai tệp | PDB của EXE | PDB của DLL |
|---|---:|---:|---:|---:|---:|
| Trước sửa | 1.459.712 | 195.072 | 1.654.784 | 2.064.384 | 1.232.896 |
| Sau sửa, Release chuẩn | 1.479.680 | 195.072 | 1.674.752 | 2.064.384 | 1.232.896 |
| Sau sửa, `opt-level=s`, Thin LTO, một codegen unit | 1.273.856 | 173.568 | 1.447.424 | 1.789.952 | 966.656 |
| Thêm phân trang, Release chuẩn | 1.480.192 | 195.072 | 1.675.264 | 2.064.384 | 1.232.896 |
| Bảo vệ mốc Taskbar, Release chuẩn trên nền `fff2945` | 1.487.872 | 195.072 | 1.682.944 | 2.068.480 | 1.232.896 |

Lượt bảo vệ mốc và sửa tiến độ tải tăng EXE 7.680 byte so với bản phân trang. DLL giữ nguyên dung lượng. Không thêm crate, luồng nền hoặc bộ hẹn giờ. Chi phí đọc lại thuộc tính XAML trước ghi cần đo trên Explorer tương thích theo TA-04 và PF-02. SHA-256 của bản Release thử chưa ký là `1513795cacf407a62aeb7d41f181fcd6e1d11aa922488227b0d32445944630a7` cho EXE và `11a77c04e6ace49d1047e9315a66f53249647d9a4e0aa48a1b7af34bc467c5b0` cho DLL.

So với Release chuẩn ngay trước khi thêm phân trang, EXE tăng 512 byte và DLL giữ nguyên kích thước. Không thêm phụ thuộc hay vòng lặp thăm dò.

Release chuẩn tăng 19.968 byte so với trước sửa. Bản tối ưu nhỏ hơn bản chuẩn 227.328 byte (13,57%). Giữ nguyên cấu hình mặc định vì bản tối ưu chưa qua đầy đủ kiểm thử giao diện. Logo đã nhúng trong EXE. Khi đóng gói còn hai tệp thông tin nguồn và giấy phép biểu tượng. Chưa có số đo bộ cài đã ký và dung lượng sau cài.

Lượt đo sau sửa dùng EXE có SHA-256 `5a323a377fdd4f2b56883d81db3e9b5830209535e48f4c846b2a25f8bf88c208`. Sau đó bổ sung hai test vòng đời XAML và cờ `/NOIMPLIB` dành riêng cho cdylib. Lượt build sạch có cùng kích thước và cùng nội dung vùng mã `.text` cho cả EXE và DLL. DLL vẫn xuất đúng `DllCanUnloadNow` và `DllGetClassObject`, không sinh thư viện nhập. Cần đối chiếu [LNK4104](https://learn.microsoft.com/en-us/cpp/error-messages/tool-errors/linker-tools-warning-lnk4104) bằng MSVC link.exe. SignTool báo chưa có chữ ký. Kiểm thử lại đúng ứng viên phát hành sau khi ký.

## Lặp lại phép đo

CSV gốc lưu tạm ngoài kho mã. Mã SHA-256 của `tray.csv` là `EE2D337A1B130C76D4E0D7E92FBC3AC6290790598A7BF473D5B2A2F7CCE28C7F`, của `explorer.csv` là `D18284C8BCAC94EA4E204F1938BCAA051951FE7222FF8697313D9F3E00019076`.

Đặt `$appPid` và `$explorerPid` theo đúng hai tiến trình đang đo. Dùng thư mục bằng chứng `$qa` ngoài kho mã. Chạy hai lệnh lấy mẫu ở hai phiên PowerShell cùng thời điểm. Dùng đường dẫn CSV mới cho mỗi điều kiện.

```powershell
python tools/measure-taskbar-resources.py --pid $appPid --state tray --csv "$qa/tray.csv" --runs 3 --seconds 300 --interval 5
python tools/measure-taskbar-resources.py --pid $explorerPid --state explorer --csv "$qa/explorer.csv" --runs 3 --seconds 300 --interval 5
python tools/measure-taskbar-resources.py --summarize --csv "$qa/tray.csv"
python tools/measure-taskbar-resources.py --summarize --csv "$qa/explorer.csv"
```

Trung vị và cực đại bộ nhớ dùng toàn bộ mẫu. Với CPU, tính từng lượt trước khi lấy trung vị và cực đại của ba lượt. Công cụ từ chối dữ liệu thiếu lượt, lẫn trạng thái, đổi PID, thời gian sai thứ tự hoặc bộ đếm CPU giảm.
