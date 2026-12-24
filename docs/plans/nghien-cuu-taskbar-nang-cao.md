# Tùy biến sâu Taskbar trên Windows 11

Đề xuất cho [mô-đun D](ke-hoach-trien-khai.md#mô-đun-d--taskbar-nâng-cao). Chưa thay đổi danh sách bản dựng hỗ trợ. Mục tiêu đầu tiên là cho người dùng điều chỉnh độ đậm của nền và viền mà vẫn đọc được đồng hồ, nhãn và biểu tượng trên hình nền sáng.

## Nên thử gì trước?

| Thứ tự | Trải nghiệm | Cách kiểm chứng và giới hạn |
|---|---|---|
| 1 | **Nền và viền riêng**. Chọn nền Windows, 0%, 25%, 50%, 75% hoặc 100%. Viền có ba lựa chọn theo Windows, ẩn hoặc theo mức nền. | Chỉ thay đổi hai hình chữ nhật nền và viền. Phần trăm là Opacity của lớp XAML. 100% vẫn có thể thấy vật liệu trong suốt bên dưới. Chế độ Windows trả giá trị gốc. |
| 2 | **Nền theo cửa sổ**. Ví dụ desktop 0%, cửa sổ thường 35%, phóng to 85%. | Thử nhận diện trước khi ghi. Dùng thanh trượt khi đã có phiên cập nhật ổn định. [TranslucentTB](https://github.com/TranslucentTB/TranslucentTB) là ví dụ về phân trạng thái cửa sổ, Start và Search. |
| 3 | **Ngoại lệ theo ứng dụng**. Giữ thanh khi dùng trình soạn thảo, để Windows xử lý toàn màn hình khi chơi game. | Dùng quy tắc tạm thời. Khi mất tiêu điểm, trả quyền cho quy tắc chung. Không áp cả hồ sơ Registry mỗi lần Alt+Tab. |
| 4 | **Biểu tượng nhỏ**. Luôn nhỏ, chỉ thu nhỏ khi đầy hoặc không thu nhỏ. | [Microsoft mô tả ba mức](https://blogs.windows.com/windows-insider/2025/07/11/announcing-windows-11-insider-preview-build-27898-canary-channel/) trên một bản Insider. Kiểm tra trên máy đích qua [ms-settings:taskbar](https://learn.microsoft.com/en-us/windows/uwp/launch-resume/launch-settings-app). Đối chiếu khi thanh trống và đầy. Chưa có cơ sở để ghi TaskbarSi. |
| 5 | **Dock nổi**. Nền bo góc, lề dưới, tách nền nhóm ứng dụng khỏi khay. | Thử thay hình nền trước, giữ vị trí và vùng bấm. [Taskbar Styler](https://windhawk.net/mods/windows-11-taskbar-styler) cho thấy khả năng tạo kiểu theo phần tử. Chưa có bằng chứng cây XAML hiện tại tách được hai vùng. |
| 6 | **Mật độ tùy chỉnh**. Chiều cao thanh, cỡ biểu tượng và chiều rộng nút độc lập. | [Windhawk](https://windhawk.net/mods/taskbar-icon-size) có mod riêng cho ba đại lượng. Cần kiểm tra vùng làm việc, Snap, menu bật lên và vùng bấm. Chỉ đổi hình vẽ có thể khiến chúng lệch nhau. |

## Thử nghiệm đầu tiên với nền và viền

[DLL hiện có](../../crates/app/src/windows/taskbar_xaml.rs) nhận diện BackgroundFill và BackgroundStroke dưới TaskbarFrame. [Opacity](../../crates/app/src/windows/taskbar_xaml/xaml_com.rs) ghi 0 và chỉ khôi phục khi giá trị cục bộ vẫn bằng 0. Nếu chỉ sửa hàm ghi thành 0,5 thì lúc tắt, mã có thể bỏ qua khôi phục vì tưởng công cụ khác đã can thiệp.

1. Thử mức cố định 50% cho nền, giữ nguyên viền. Lưu vai trò, giá trị cục bộ gốc kể cả UnsetValue và giá trị cuối đã ghi cho từng phần tử trên luồng XAML sở hữu nó. [XAML Diagnostics](https://learn.microsoft.com/en-us/windows/win32/api/_xaml_diagnostics/) cung cấp API quan sát cây. Tên phần tử thuộc Explorer vẫn cần xác nhận riêng.
2. Trước mỗi lần ghi tiếp, so giá trị cục bộ với lần ghi trước. Nếu khác, dừng điều khiển phần tử và giữ thay đổi bên ngoài. Nếu ghi thành công nhưng đọc lại lỗi, giữ mốc và giá trị vừa yêu cầu để thử phục hồi. Nếu lỗi giữa nền và viền, hoàn tác phần đã đổi và báo phần còn lỗi.
3. Kiểm tra chuỗi gốc → 50% → 25% → gốc. Không chụp lại 50% làm mốc. Khi Explorer thay phần tử, chụp mốc mới cho đối tượng mới. Khi Explorer khởi động lại, kết thúc phiên cũ.
4. [Giao thức hiện tại](../../crates/app/src/windows/taskbar_xaml_protocol.rs) chỉ có tín hiệu vòng đời. Muốn xem trước liên tục, cần truyền mức nền, chế độ viền và số thứ tự yêu cầu trong phiên, nhận xác nhận sau đọc lại. Gộp các lần kéo, bỏ phản hồi cũ, ưu tiên lệnh dừng. Tránh kết nối lại DLL mỗi lần kéo. Hủy xem trước trả mức đã áp dụng, Khôi phục trả mốc Windows.

## Quy tắc theo ngữ cảnh

Tách quyết định nền và tự ẩn trong core. Giữ WinEvent, AppBar và XAML trong phần tích hợp Windows. Tận dụng [sự kiện hiện có](../../crates/app/src/windows/advanced_events.rs) và [quy tắc tự ẩn](../../crates/app/src/windows/desktop/advanced.rs). Chỉ đăng ký khi bật, đánh giá lại sau nhóm sự kiện và bỏ qua kết quả trùng.

- **Ưu tiên** cho tạm dừng hoặc khôi phục, sau đó ngoại lệ ứng dụng, toàn màn hình, phóng to, cửa sổ thường, desktop. Khi tiêu điểm chuyển vào Taskbar, giữ trạng thái trước nếu cửa sổ nguồn còn hiển thị. Khi không xác định được ứng dụng, bỏ qua ngoại lệ.
- **Phân biệt tiêu điểm và độ che phủ**. Mở Notepad nhỏ trên trình duyệt phóng to sẽ cho hai kết quả khác nhau. Bản thử đầu ghi rõ “theo cửa sổ đang dùng”. Muốn giữ nền đậm khi phía sau còn cửa sổ phóng to, phải theo dõi thêm cửa sổ hiển thị trên từng màn hình, loại cửa sổ thu nhỏ và desktop ảo khác.
- **Nhiều màn hình**. Chỉ thử nền độc lập sau khi ánh xạ được từng TaskbarFrame tới màn hình. [ABM_SETSTATE](https://learn.microsoft.com/en-us/windows/win32/shell/abm-setstate) không cung cấp tham số chọn màn hình cho tự ẩn. Giữ một quyết định AppBar chung và lưu mốc trước lần ghi đầu.

## Điều kiện nghiệm thu

Theo [bộ QA/BA](kiem-thu-qa-ba.md), chọn Windows 11 26H2 x64 26300.10248 và 26300.10251 làm ứng viên vì đã có bằng chứng cho nền trong suốt. Kiểm tra riêng từng hiệu ứng và một bản chưa duyệt. Các ca dưới đây là đề xuất, chưa chạy trong đợt nghiên cứu này.

| Ca | Bằng chứng cần thu |
|---|---|
| TA-01, TA-03 | Ảnh trước, trong và sau trên hình nền sáng và tối. Đọc lại từng thuộc tính khi tắt, khi đóng đột ngột, khi công cụ khác đổi viền và khi Explorer khởi động lại. Bản chưa duyệt vẫn dùng được Taskbar cơ bản. |
| TA-02 | Ghi chuỗi quyết định khi Win+D, Alt+Tab, phóng to, thu nhỏ, mở Start, kéo sang màn hình DPI khác và rút màn hình. Đối chiếu với ảnh thực tế. |
| TA-05 đến TA-09 | Thử phím tắt và quy tắc né cửa sổ cùng ngoại lệ. Xác nhận không ghi lặp AppBar và không bỏ sót mốc tạm. |
| TA-04, PF-01, PF-02, PF-06 | Đo riêng ứng dụng và Explorer khi tắt, đứng yên, kéo thanh trượt, đổi cửa sổ và sau khôi phục. So RAM, CPU và kích thước gói với [mốc dự án](ke-hoach-trien-khai.md#ram-cpu-và-dung-lượng). |
