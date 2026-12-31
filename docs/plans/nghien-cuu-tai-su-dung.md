# Tận dụng dự án có sẵn cho CustomizeWindows

CustomizeWindows phát hành miễn phí theo [GPL-3.0-only](../../LICENSE). Bảng dưới liệt kê ứng viên cho [từng giai đoạn](prompt-hoan-thien-app.md). Khảo sát ban đầu đối chiếu với `aa1048a`.

## Giai đoạn 1 ngày 31/12/2026

- **Windhawk**. Đã chuyển phần xử lý gỡ phần tử và vòng đời định danh của File Explorer Styler 1.7.2. [Thông báo, hàm và commit](../../THIRD_PARTY_NOTICES.md) · [Bằng chứng GL-17](kiem-thu-qa-ba.md#kính-mờ-nền-windows). DLL dùng sẵn XAML Diagnostics, không gọi API `Wh_*`.
- **ExplorerBlurMica**. Đã đối chiếu [danh sách tệp](https://github.com/Maplespe/ExplorerBlurMica/tree/5fd0b0b83b3564f7d51c9be966ec190f5e70f0f9/ExplorerBlurMica) với [dự án Visual Studio](https://github.com/Maplespe/ExplorerBlurMica/blob/5fd0b0b83b3564f7d51c9be966ec190f5e70f0f9/ExplorerBlurMica/ExplorerBlurMica.vcxproj). [MiscTweaker.h](https://github.com/Maplespe/ExplorerBlurMica/blob/5fd0b0b83b3564f7d51c9be966ec190f5e70f0f9/ExplorerBlurMica/MiscTweaker.h) khai báo `OnVisualTreeChange`, `MyGetThemeColor_WinUI` và `MyGetThemeColor_WASDK`. [ThemeHelper.h](https://github.com/Maplespe/ExplorerBlurMica/blob/5fd0b0b83b3564f7d51c9be966ec190f5e70f0f9/ExplorerBlurMica/Helper/ThemeHelper.h) khai báo `ShouldAppsUseDarkMode`. Cả hai ghi LGPL-3.0-or-later. Commit này thiếu `MiscTweaker.cpp`, `visualtreewatcher.cpp` và `Helper/ThemeHelper.cpp` mà dự án tham chiếu. Phần lấy đối tượng từ handle trong [visualtreewatcher.h](https://github.com/Maplespe/ExplorerBlurMica/blob/5fd0b0b83b3564f7d51c9be966ec190f5e70f0f9/ExplorerBlurMica/visualtreewatcher.h) đã có chức năng tương ứng trong `Weak::of`. Giữ cơ chế đó và `window_light`. Chưa nhập mã, DLL hay phụ thuộc của ExplorerBlurMica.

## Có thể thử trực tiếp

| Nhu cầu | Dự án | Cách dùng và giới hạn |
|---|---|---|
| Tạo bộ cài Win32 x64 | [NSIS](https://nsis.sourceforge.io/Docs/Chapter4.html) | Dùng trình biên dịch NSIS khi đóng gói. [Hai chỉ thị ký](https://nsis.sourceforge.io/Docs/Chapter5.html) cho phép ký trình gỡ bằng `!uninstfinalize` trước khi nhúng và ký gói cuối bằng `!finalize`. Đề xuất thử zlib để đơn giản hóa việc rà soát [giấy phép từng thành phần](https://nsis.sourceforge.io/License). App vẫn phải xử lý mốc chờ khôi phục và DLL đang được Explorer sử dụng. |
| Gửi văn bản từ iPhone | [AirDropPro](https://github.com/simplenty/AirDropPro) | Dự án Rust công bố MIT. Thử tương thích với mẫu gửi `POST /clipboard`, dạng multipart, trường `clipboard`. README trỏ đến Phím tắt **AirDropPlus** của dự án khác và ghi tính năng `key` đang phát triển. Kiểm tra riêng quyền sử dụng Phím tắt và từng hành động của nó. Chỉ thử dữ liệu giả. Không bật nhận tệp, đọc ngược clipboard hay mở dịch vụ trên máy chính. |
| Ghi Unicode trên Windows | [clipboard-win](https://github.com/DoumanAsh/clipboard-win) | Crate Rust công bố BSL-1.0. [Hàm ghi](https://github.com/DoumanAsh/clipboard-win/blob/master/src/raw.rs) chuẩn bị bộ nhớ trước khi xóa nhưng bỏ qua kết quả của hàm xóa. Kiểm tra phiên bản định dùng với CLIP-04. So sánh với `windows-sys` sẵn có nếu cần phân biệt lỗi trước và sau xóa. [Tải ứng dụng](../../crates/app/src/windows/desktop/apps.rs) hiện dùng WM_COPY trên ô nhập. |

## Mã nguồn nên thử tích hợp

| Nhu cầu | Nguồn | Phần có thể tận dụng và cách kiểm chứng |
|---|---|---|
| Vòng đời XAML | [Windows 11 File Explorer Styler](https://github.com/ramensoftware/windhawk-mods/blob/main/mods/windows-11-file-explorer-styler.wh.cpp) | Tìm phần xử lý phần tử mới, theo dõi thay đổi và trả thuộc tính. Thử chuyển phần còn thiếu vào DLL hiện có. Kiểm tra GL-15 đến GL-17 và GL-20 khi mở lại tab. |
| Kính mờ Explorer | [ExplorerBlurMica](https://github.com/Maplespe/ExplorerBlurMica) | README trỏ tới `COPYING.LESSER` (LGPLv3). Kiểm tra từng tệp và phụ thuộc khi chọn mã xử lý nền WinUI. Giữ thông báo, giấy phép và mã nguồn phần đã sửa. Nếu phân phối dạng thư viện, kiểm tra [điều kiện liên kết và thay thế thư viện](https://opensource.org/license/lgpl-3-0). |
| Kính mờ Home và Gallery | [Hướng dẫn File Explorer của Windhawk](https://github.com/ramensoftware/windows-11-file-explorer-styling-guide#home-page) | Hướng dẫn chỉ ra một Grid của Home và hai Grid lồng nhau của Gallery. [Core](../../crates/core/src/explorer_glass.rs) đã nhận diện các phần tử này. [DLL](../../crates/explorer-glass/src/bar.rs) tránh tô màu hai lần. Ưu tiên kiểm tra vòng đời phần tử, nền cửa sổ cha, tiêu điểm và kết quả nhìn thấy khi đổi kích thước. Chưa đủ dữ liệu kết luận nguyên nhân GL-17. |
| Tốc độ Taskbar | [Taskbar auto-hide speed](https://github.com/ramensoftware/windhawk-mods/blob/main/mods/taskbar-auto-hide-speed.wh.cpp) | Mod điều chỉnh thời lượng hoạt ảnh. Đo riêng thời gian từ lúc chạm cạnh đến phản hồi đầu tiên và đến lúc bấm được. Rút ngắn hoạt ảnh có thể chỉ cải thiện mốc thứ hai. Giữ KDE Plasma 6 làm đối chứng đã quy định. |
| Né cửa sổ, Dock và cỡ | [Auto-hide when maximized](https://github.com/ramensoftware/windhawk-mods/blob/main/mods/taskbar-auto-hide-when-maximized.wh.cpp) và [Taskbar height and icon size](https://github.com/ramensoftware/windhawk-mods/blob/main/mods/taskbar-icon-size.wh.cpp) | Đối chiếu tình huống phóng to trên màn hình phụ, khay, menu và vùng bấm khi đổi cỡ. App dùng AppBar chung nên không hứa hẹn tự ẩn độc lập từng màn hình. |
| Nền thích ứng | [TranslucentTB](https://github.com/TranslucentTB/TranslucentTB) | Lập bảng ưu tiên khi có cửa sổ phóng to, Start, Search và Task View. Chạy riêng từng công cụ nếu cần so sánh trên máy thử để tránh cùng sửa Taskbar. |
| Thao tác trên iPhone | [Clipboard Bridge](https://github.com/Mattboxx/Clipboard-Bridge#license) | Mã dự án hiện tại dùng GPL-3.0-only. MIT chỉ áp dụng cho các bản cũ đã phát hành theo MIT. Kiểm tra quyền của Phím tắt gửi riêng và thử tương thích với bộ nhận. Không đưa thông tin xác thực vào URL của app. |

## Trước khi đưa mã ngoài vào bản phát hành

Bốn tệp mod Windhawk ở trên ghi GPLv3, dù [quy định chung của kho](https://github.com/ramensoftware/windhawk-mods) nêu MIT cho mod không chỉ định giấy phép. TranslucentTB công bố GPLv3. Có thể dùng trực tiếp phần phù hợp sau khi kiểm tra mã tại commit chọn dùng. Ưu tiên chuyển các phép tính và quy tắc trạng thái độc lập sang Rust. Chỉ giữ phần phụ thuộc hook hoặc runtime khi đã xác minh khả năng bật, tắt và khôi phục trên bản dựng đích.

### Mẫu ghi nhận mã đã sử dụng

Khi nhập mã ngoài lần đầu, tạo `THIRD_PARTY_NOTICES.md` ở thư mục gốc. Thêm một mục cho từng phần thực sự sử dụng, giữ thông báo ngay trong tệp gốc nếu có. Với mã chuyển sang Rust, ghi cả tệp nguồn và tệp đích. Lưu văn bản giấy phép liên quan cùng thông báo và đưa chúng vào gói phân phối theo điều kiện tương ứng.

| Trường | Nội dung cần ghi |
|---|---|
| Nguồn | Tác giả, dự án, liên kết cố định tới commit và tệp hoặc hàm, phiên bản crate nếu có |
| Quyền sử dụng | Giấy phép cụ thể của tệp, bản quyền gốc, đường dẫn tới văn bản giấy phép và thông báo cần kèm |
| Thay đổi | Đường dẫn trong CustomizeWindows, ngày sửa, mô tả phần giữ nguyên, phần chuyển ngôn ngữ và phần sửa |
| Kiểm chứng trong PR | Ca QA, kết quả trước và sau, chi phí RAM, CPU và dung lượng, cách bỏ phần tích hợp |

Tách công cụ build khỏi phụ thuộc chạy nền. So sánh với [mốc hiệu năng](../benchmarks/2026-12-24-taskbar-resources.md) và cung cấp mã nguồn tương ứng theo [quy trình phát hành](../releasing.md).
