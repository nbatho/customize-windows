# Số đo bản release Taskbar ngày 05/12/2026

Máy đo chạy Windows 11 26H2 x64 build 26300.9974 với KB5132061, AMD Ryzen 9 8945HX có 32 bộ xử lý logic và RAM 32 GiB. Desktop đo thấy hai màn hình và DPI hệ thống 96.

## Dung lượng EXE

Cả hai bản dùng cùng mã nguồn, `Cargo.lock` và target `x86_64-pc-windows-msvc`, build bằng Rust 1.100.1, MSVC 14.52.37025 và Windows SDK 10.0.26100.9457.

| Cấu hình | EXE | PDB lưu riêng |
|---|---:|---:|
| Release chuẩn | 712.704 byte (0,680 MiB) | 1.601.536 byte |
| Release với `opt-level=z`, LTO và một codegen unit | 629.248 byte (0,600 MiB) | 1.159.168 byte |

Bản tối ưu giảm 83.456 byte (11,71%). Tài nguyên Win32 của giao diện nhúng trong EXE. Đây là phép đo tệp thực thi, phần dung lượng bộ cài đã ký và tổng dung lượng tệp cài đặt vẫn chờ gói phát hành. Giữ cấu hình release chuẩn cho đến khi bản tối ưu đạt kiểm tra giao diện.

Cả hai bản chạy được `--probe` và báo đúng build. Bản release chuẩn có trạng thái chữ ký `NotSigned`. Chưa có bộ cài Win32 x64 đã ký để đo theo hai mốc 10 MiB cho bộ cài và 20 MiB cho tệp đã cài.

## RAM và CPU

Dùng [công cụ lấy mẫu tiến trình](../../tools/measure-taskbar-resources.py) để đọc `PrivateWorkingSetSize`, `PrivateUsage` và tổng thời gian CPU user/kernel mỗi 5 giây. Tỷ lệ CPU tính trên một bộ xử lý logic. Mỗi trạng thái cần ba lượt 300 giây với cùng cấu hình tác vụ và màn hình. [Yêu cầu đo trong kế hoạch](../plans/ke-hoach-trien-khai.md#ram-cpu-và-dung-lượng)

`--probe` trả `taskbar_detected=false` trên desktop sandbox, và Computer Use từ chối quyền mở CustomizeWindows. Vì thế chưa có lượt đo ứng dụng khi mở cửa sổ hoặc chờ trong khay. Mốc tham chiếu ở khay là 15 MiB RAM riêng, 25 MiB bộ nhớ riêng đã cam kết và 0,5% một bộ xử lý logic.

### Mốc PF-02 khi ứng dụng chưa chạy

Đo `explorer.exe` PID 9900 từ 20:29 đến 20:44 giờ Việt Nam. Không ghi nhận đổi PID. Ba lượt đủ 300 giây, tổng 183 mẫu. Đây là số đo trên phiên desktop hiện có, với hoạt động tương tác của Explorer không được kiểm soát. Còn thiếu các lượt với ứng dụng ở khay, preset Explorer bật và sau khôi phục.

| Chỉ số Explorer | Trung vị | Cao nhất |
|---|---:|---:|
| RAM riêng đang cư trú | 141,555 MiB | 144,113 MiB |
| Bộ nhớ riêng đã cam kết | 427,156 MiB | 429,195 MiB |
| CPU trên một bộ xử lý logic, theo từng lượt 5 phút | 2,02604% | 2,03125% |

Dữ liệu thô lưu trong `target/2026-12-05-explorer-baseline.csv` với SHA-256 `DC7A104B491719290D7335FBBEA650DC8AD0AB4A4CA17FC947C961F873962621`.
