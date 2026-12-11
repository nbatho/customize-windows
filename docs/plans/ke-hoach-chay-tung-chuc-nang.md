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

## Ghi chú riêng từng chức năng

Phần này chỉ ghi điều đặc thù, ngoài cổng chung.

**1. Cửa sổ Cài đặt và chạy nền.** Kiểm tra mutex một phiên (UI-05), đăng ký lại biểu tượng khay sau khi Explorer khởi động lại (UI-04), khóa rồi mở khóa máy (UI-12). Đây cũng là lượt đầu đối chiếu 7 control Win32 gốc sau khi có manifest `a8aa713`, và đối chiếu thanh bên với component Figma ở 224 DIP và 64 DIP.

**2. Start và Trung tâm thông báo.** Thử trên bản dựng mà URI không mở được, giao diện phải nêu lý do thay vì im lặng.

**3. Widget desktop.** Đồng hồ phải theo định dạng ngày giờ của Windows, đổi theo vùng và đổi khi người dùng đổi định dạng trong lúc đang chạy.

**4. Chủ đề Windows.** Ca chính sách khóa màu và chủ đề. Khôi phục phải trả về cả trạng thái khóa chưa tồn tại, không chỉ giá trị cũ.

**5. Hình nền tĩnh.** Ba đường: COM `IDesktopWallpaper`, dự phòng `SPI_SETDESKWALLPAPER` khi COM không khả dụng, và trường hợp nhiều màn hình mà SPI chỉ dùng được với đúng một màn hình. Cả ba đường đều phải có bằng chứng.

**6. Biểu tượng.** Vị trí hệ thống và mục dùng chung bị khóa trong ứng dụng. Xác nhận ứng dụng từ chối đúng chỗ, không phải thất bại giữa đường. Khôi phục `desktop.ini` không được để lại tệp rác.

**7. Taskbar năm tùy chọn.** Đây là chức năng kéo theo nhiều ca RV nhất. Phải có ca TS-09 giả lập ghi thành công nhưng đọc lại giữ giá trị cũ, và ca đọc được mốc `CWT1` cũ bằng định dạng `CWT2`. TS-01, TS-02 và TS-07 là ba ca bắt buộc đạt trên cả hai phiên bản.

**8. Hai preset.** Chỉ bắt đầu khi chức năng 7 đã đạt. Danh sách mục trong preset hiện để trống; mục nào không đạt ở chức năng 7 thì rút khỏi preset kèm lý do, thay vì giữ trong preset ở trạng thái khóa. Chuyển qua lại hai preset và gỡ cài đặt khi preset đang bật.

**9. Hiện nhanh.** Cần đo, không chỉ cần chạy được. Ít nhất 30 lượt mỗi cấu hình, lấy p95 cho cả hai mốc, và có số đối chứng KDE Plasma 6 trên cùng phần cứng. Hiện chỉ có 25 lượt trên một bản dựng 26H2 và chưa có đối chứng. Xác minh hủy đăng ký Raw Input sau khi tắt.

**10. Hình nền động.** Kiểm tra cả ba nguồn đã thử được là MP4, GIF nhiều khung và chuỗi BMP. Xác nhận tiến trình kết xuất tắt hẳn khi tắt chức năng, không để lại tiến trình mồ côi. Đo riêng phần tăng RAM và CPU của tiến trình đó.

**11. Chế độ Desktop.** Nhiều hệ thống con nên tách thành các lượt nhỏ trong cùng chức năng: AppBar chừa vùng làm việc và đăng ký lại khi `TaskbarCreated`; hạ thứ tự khi Windows báo toàn màn hình; âm lượng đọc lại sau khi người dùng chỉnh; phiên nhạc chỉ đọc khi bảng mở; màu lấy từ hình nền và đường dự phòng khi ảnh không đọc được. Ba ô đo sáng, pin và thời tiết đã được hoãn tới sau bản đầu, ghi **Không áp dụng**.

**12. Taskbar nâng cao.** Chỉ bật trên bản dựng đã có bằng chứng áp dụng, tắt và khôi phục. Mốc phải ghi bản dựng, phiên bản mod, danh sách thay đổi và đường tắt trước lần can thiệp đầu tiên.

**13. Preset File Explorer.** Chạy trên máy ảo có snapshot trước khi chạy trên máy thật. Sau khi Explorer khởi động lại, người dùng vẫn phải mở được ứng dụng và tắt được preset. Ctrl+L, điều hướng bằng bàn phím, tab và các nút lệnh vẫn hoạt động. Trên bản dựng chưa xác nhận, Explorer dùng giao diện Windows mặc định.

## Sau khi hết hàng đợi

Khi cả 13 chức năng đạt cổng, phần còn lại của [TODO](../../TODO.md) là đo lại tài nguyên trên bản ứng viên, nghiệm thu BA theo BA-01 đến BA-16, rồi ký số, đóng gói và kiểm thử Smart App Control.

Chức năng nào bị rút khỏi bản đầu thì ghi vào [kế hoạch triển khai](./ke-hoach-trien-khai.md) kèm lý do và bản dựng đã thử, để phần công bố nói đúng những gì bật được.
