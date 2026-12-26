# Ứng dụng tùy biến Windows bằng Rust

CustomizeWindows dùng Rust và Win32 để tùy chỉnh Taskbar và khôi phục từng mục theo tài khoản. Ưu tiên hiện tại là kiểm thử Taskbar, khôi phục, Tải ứng dụng, giao diện và tài nguyên trước khi phát hành. [Danh sách công việc](../../TODO.md) ghi các điều kiện còn thiếu.

Giữ Quản lý cửa sổ, Hồ sơ cá nhân và khả năng khôi phục mốc Explorer cũ. Dừng mở rộng ở giai đoạn 4 và 5. Các mục đã gỡ trong bảng dưới chỉ còn là tài liệu lịch sử. Tách cài đặt dùng API công khai khỏi mod phụ thuộc bản dựng để các mục còn lại vẫn dùng được khi mod bị khóa.

## Lộ trình theo mô-đun

| Giai đoạn | Nội dung | Cơ chế chính | Trạng thái |
|---|---|---|---|
| 1 | Taskbar cơ bản | AppBar, Registry theo tài khoản | Đang triển khai, chi tiết ở [các bước triển khai và nghiệm thu](#các-bước-triển-khai-và-nghiệm-thu) |
| 2 | [Hình nền tĩnh](#hình-nền-tĩnh) | `IDesktopWallpaper`, dự phòng bằng `SPI_SETDESKWALLPAPER` cho ảnh dùng chung | Đã gỡ khỏi giao diện và xóa mã nguồn liên quan |
| 3 | [Biểu tượng shortcut và thư mục](#mô-đun-b--biểu-tượng-ứng-dụng-và-thư-mục) | `IShellLink`, `desktop.ini` | Đã gỡ khỏi giao diện và xóa mã nguồn liên quan |
| 4 | [Chủ đề Windows cơ bản](#mô-đun-c--chủ-đề-windows) | Sáng/tối và màu nhấn thủ công, xác minh với Settings và giao diện Windows | Đã gỡ khỏi giao diện và xóa mã nguồn liên quan |
| Sau giai đoạn 4 | [Hình nền động](#hình-nền-động) | Tiến trình kết xuất riêng gắn vào `WorkerW` | Đã gỡ khỏi giao diện và xóa crate `wallpaper-renderer` cùng mã nguồn liên quan |
| Sau giai đoạn 4 | [Taskbar nâng cao](#mô-đun-d--taskbar-nâng-cao) | Theo dõi sự kiện cửa sổ và kiểm chứng riêng cơ chế đổi nền taskbar XAML | Thử nghiệm hiệu ứng riêng theo bản dựng |
| E | [Start tự ghi cài đặt](#mô-đun-e--start-tự-ghi-cài-đặt) | Registry `Explorer\Advanced`, mốc `start-restore-v1.bin` có khóa và đọc lại xác minh | Đã gỡ khỏi giao diện và xóa mã nguồn liên quan |
| F | [Widget desktop](#mô-đun-f--widget-desktop-kiểu-rainmeter) | Cửa sổ Win32 riêng và định dạng ngày giờ theo Windows | Đã gỡ khỏi giao diện và xóa mã nguồn liên quan |
| G | [Chế độ Desktop](#chế-độ-desktop) | Win32 AppBar, Core Audio, Windows Media Control và GDI+ | Đã gỡ khỏi giao diện và xóa mã nguồn liên quan |
| H | Quản lý cửa sổ (Smart Window Manager) | `SetWinEventHook` (`WINEVENT_OUTOFCONTEXT`), `GetMonitorInfoW` (`rcWork`), `SetWindowPos`, `RegisterHotKey` (`Ctrl+Alt+T`, `Ctrl+Alt+M`) | Tự căn giữa và đổi cỡ cửa sổ mới ở mức 98%/90%/85%/80%, lề 0/12/24 px, Always on Top, Smart Maximize và ngoại lệ. **98% Gần đầy** mặc định cho cấu hình mới. Cấu hình đã lưu tiếp tục dùng tỷ lệ đã chọn. Chờ nghiệm thu trên máy mục tiêu. |
| I | Giây đồng hồ Taskbar và khôi phục Explorer cũ | Registry HKCU, mốc CWT2 và CWE1 | Giây đồng hồ nằm trong Taskbar. Trang File Explorer đã được gỡ. Còn đường hoàn tác cho các thay đổi đã lưu mốc. |
| J | Mở rộng rủi ro thấp–trung bình thấp (Taskbar HKCU, Viền cửa sổ DWM, Ngoại lệ WM & Hồ sơ cá nhân) | HKCU Registry công khai (`ColorPrevalence`, `TaskbarAnimations`, `TaskbarBadges`, `TaskbarSd`, `DisablePreviewDesktop`, `TaskbarEndTask`, `MMTaskbarEnabled`, `MMTaskbarMode`, `ExtendedUIHoverTime`, `JumpListItems_Maximum`, `DWM\ColorPrevalence`), `window-border-restore-v1.bin` (`CWB1`), `profiles-v1.txt` (`CWPR1`) | Đã triển khai trên nhánh `feat/low-risk-customizer`; các phần Menu Start, Hình nền, Chủ đề Windows, Biểu tượng, Con trỏ chuột và Widget desktop đã được gỡ bỏ và xóa mã nguồn. Chờ nghiệm thu trên máy mục tiêu. |

Mỗi giai đoạn chỉ được công bố sau khi có bằng chứng áp dụng, đọc lại và khôi phục trên các bản dựng mục tiêu. Các mô-đun độc lập nhau: một mô-đun bị khóa vì bản dựng không hỗ trợ thì các mô-đun còn lại vẫn dùng được.

**Quản lý cửa sổ** có công tắc **Viền cửa sổ ứng dụng** (`HKCU\Software\Microsoft\Windows\DWM\ColorPrevalence`), tự lưu mốc khôi phục `window-border-restore-v1.bin` (`CWB1`) trước khi ghi và khôi phục trực tiếp từ **Khôi phục an toàn**. Tự đổi cỡ áp dụng khi game mở một cửa sổ thường có thể đổi cỡ và đáp ứng điều kiện của các cửa sổ khác. Cửa sổ toàn màn hình, cửa sổ kiểu popup và tiến trình trong danh sách ngoại lệ được bỏ qua. [Cài đặt màu của Windows](https://support.microsoft.com/en-au/windows/experience/personalization/personalize-your-colors-in-windows)

Tự căn giữa chỉ xét lần hiện đầu tiên của cửa sổ được ghi nhận từ sự kiện tạo. Cửa sổ đang mở và cửa sổ vừa hiện lại giữ kích thước đang dùng khi Taskbar thay đổi vùng làm việc. App giữ một danh sách giới hạn gồm các cửa sổ mới chưa hiện để tránh ghi nhớ toàn bộ cửa sổ đã xử lý.

## Phạm vi giai đoạn 1

- **Windows mục tiêu.** Nghiệm thu chính trên Windows 11 26H2 x64 (Intel và AMD). Giữ phạm vi tương thích 25H2 hiện có. Chỉ thử thêm các ca có khác biệt đáng kể theo [quy tắc chọn phiên bản](kiem-thu-qa-ba.md#chọn-phiên-bản-windows). Chỉ bật mod giao diện Explorer trên các bản dựng đã xác nhận. [Thông tin phát hành Windows 11](https://learn.microsoft.com/en-us/windows/release-health/windows11-release-information)

- **Taskbar tự ẩn và hiện nhanh.** Bản đầu có tùy chọn **Hiện nhanh** khi bật tự ẩn. Khi con trỏ chạm cạnh kích hoạt, taskbar bắt đầu hiện và sẵn sàng bấm với độ trễ tương đương KDE Plasma theo phép đo bên dưới. Người dùng có thể tắt tùy chọn hoặc khôi phục về hành vi tự ẩn của Windows.

- **Hiệu ứng trong suốt.** Bản đầu bật hoặc tắt hiệu ứng trong suốt của Windows. Đây là cài đặt toàn hệ thống, có thể ảnh hưởng đến Start và các bề mặt hệ thống khác. [Tài liệu cài đặt Windows](https://learn.microsoft.com/en-us/windows/apps/develop/settings/settings-common)

- **Tùy chọn Taskbar.** Người dùng chỉnh trực tiếp căn nút, gộp nút trên màn hình chính và phụ, kiểu Search, Widgets và Task View. Hai preset **Gọn** và **Làm việc** đã được gỡ. Kiểm tra từng tùy chọn theo [bộ ca TS-01 đến TS-10](./kiem-thu-qa-ba.md#năm-tùy-chọn-taskbar-của-bản-đầu).

- **Điều kiện ra mắt.** Phần Taskbar phải qua QA trên Windows 11 26H2 x64 và các ca bổ sung có khác biệt đáng kể. Chế độ **Hiện nhanh** phải đạt trên ít nhất một bản dựng 26H2 và được xác nhận riêng trên từng bản dựng công bố. Công bố rõ các bản dựng bật được từng tính năng. Bản build phải qua nghiệm thu QA và BA trước đóng gói. Gói phát hành phải qua kiểm thử Smart App Control sau khi ký.

- **Khôi phục.** Người dùng có thể quay lại trạng thái trước khi áp dụng thay đổi. Mỗi thao tác chỉ bắt đầu sau khi mốc khôi phục đã ghi xong và đọc lại được. Không ghi được mốc thì không thay đổi gì.

- **Chạy nền.** Ứng dụng Windows native, thao tác dễ hiểu, dùng ít RAM và CPU khi thu về khay. Đo dung lượng gói cài và tài nguyên phát sinh trong Explorer khi bật hiệu ứng nền Taskbar.

- **Phân phối.** Bản đầu là bộ cài Win32 tải trực tiếp. Bộ cài cần cài đặt và gỡ cài đặt qua luồng quen thuộc của Windows.

- **Smart App Control.** Ký Authenticode và đóng dấu thời gian cho bộ cài cùng các tệp thực thi phân phối, gồm ứng dụng, DLL mod và trình gỡ cài đặt nếu có. Xác minh chữ ký rồi thử đúng gói tải xuống trên Windows 11 với Smart App Control ở trạng thái On. Kiểm thử cài đặt, khởi chạy, bật mod, khôi phục và gỡ cài đặt. [Hướng dẫn ký số](https://learn.microsoft.com/en-us/windows/apps/develop/smart-app-control/code-signing-for-smart-app-control) · [Quy trình kiểm thử](https://learn.microsoft.com/en-us/windows/apps/develop/smart-app-control/test-your-app-with-smart-app-control)

- **Phương án ký số.** Chọn nhà cung cấp và xác minh danh tính nhà phát hành trước khi phát hành công khai. Có thể thiết kế ứng dụng và kiểm thử chức năng trong lúc chuẩn bị ký. Kiểm thử Smart App Control dùng gói phát hành có chữ ký đáng tin cậy.

## Sau bản đầu

- Các mô-đun personalize còn lại ở [các mô-đun personalize](#các-mô-đun-personalize), theo thứ tự của bảng lộ trình.

- Hiệu ứng trong suốt dành riêng cho taskbar, các kiểu hiển thị nâng cao và chế độ Né cửa sổ nằm trong [mô-đun D](#mô-đun-d--taskbar-nâng-cao).

- Các tùy chọn taskbar bổ sung và chi phí triển khai của từng nhóm ở [Mở rộng tùy biến Taskbar](#mở-rộng-tùy-biến-taskbar).

## Điều hướng Trang chủ và Cài đặt

Thanh bên có hai mục **Trang chủ** và **Cài đặt**, cùng ô tìm kiếm **Ctrl+K**. Trang chủ mở thẳng tab **Thanh tác vụ** và có thêm **Quản lý cửa sổ**, **Trong suốt**, **Kính mờ** và **Tải ứng dụng**. Cài đặt có ba tab **Ứng dụng**, **Hồ sơ cá nhân** và **Khôi phục**. Huy hiệu trên Cài đặt báo số mốc khôi phục. Tùy chọn **Khôi phục Taskbar** mở thẳng tab Khôi phục.

Trong **Tùy chọn bổ sung** của Thanh tác vụ, bảy nhóm luôn có nút chuyển trên cùng một hàng. Nhóm **Hiện nhanh** mở mặc định. **Tự ẩn**, **Nền Taskbar**, **Ứng dụng** và **Dock & cỡ** có lối vào trực tiếp từ tìm kiếm. Điều hướng giữ các thay đổi Taskbar đang chờ **Áp dụng**. Các điều kiện theo bản dựng và cơ chế lưu mốc tiếp tục được kiểm tra ở mô-đun tương ứng. Bố cục dùng các điều khiển Win32 hiện có, giữ một nhóm tùy chọn hiển thị tại một thời điểm và không thêm phụ thuộc, luồng hay bộ hẹn giờ. [Ca UI-06 và UI-08](kiem-thu-qa-ba.md#giao-diện-native-và-chạy-nền)

**Tìm kiếm.** Ctrl+K so khớp từ đầu mỗi từ, cho phép nhập một phần và bỏ dấu tiếng Việt. “Hình nền” không khớp với “Chỉnh độ đậm nền”. “Biểu tượng” mở **Dock & cỡ** để chỉnh cỡ biểu tượng Taskbar. “Biểu tượng Desktop” không trả về trang đã gỡ. Các cụm có dấu câu như `Alt+Tab` và `.exe` vẫn tìm được.

**Thoát ứng dụng.** Khi hủy cửa sổ chính, ứng dụng gỡ hook, hủy phím tắt và gỡ ghim các cửa sổ do ứng dụng quản lý trong lúc HWND và dữ liệu của luồng giao diện còn dùng được. Sau khi vòng lặp kết thúc, ứng dụng giải phóng trạng thái giao diện trước khi nhả khóa phiên. Thu về khay vẫn giữ phiên hoạt động. Kiểm tra theo UI-03 và WM-03.

## Độ trong suốt cửa sổ

**Trang chủ → Trong suốt** dùng [độ đậm toàn cửa sổ Win32](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setlayeredwindowattributes) trên Windows 11 x64 họ 26200 và 26300. Mặc định tắt. Sau khi chọn **Áp dụng**, mức mặc định cho cửa sổ đang dùng, mất tiêu điểm và phóng to là 100%, 85%, 100%. Thanh trượt và nút ± đặt 20–100% theo bước 5 điểm. Độ đậm tác động cả chữ, biểu tượng và nền. Hai lối mở trên đầu trang dẫn đến Kính mờ và nền Taskbar. Bỏ qua toàn bộ tiến trình giao diện hệ thống trong glass::background_only, kể cả khi ngoại lệ tùy chỉnh bị xóa.

Mức theo tên .exe (tối đa 32 tên) ưu tiên hơn mức phóng to, sau đó mới xét tiêu điểm. Tùy chọn **Alt + con lăn chuột** ưu tiên cao nhất, chỉnh riêng cửa sổ đang dùng đến lần áp dụng tiếp theo hoặc khi cửa sổ không còn đủ điều kiện. Bỏ qua ngoại lệ của Quản lý cửa sổ, chính ứng dụng, cửa sổ có chủ, popup, công cụ, cửa sổ ẩn, thu nhỏ, toàn màn hình không phóng to và cửa sổ đã dùng WS_EX_LAYERED. Tương phản cao ngăn áp dụng và dừng phiên khi Windows báo thay đổi.

Chỉ bật hook WinEvent khi áp dụng. Gộp sự kiện 60 ms trên luồng giao diện, giới hạn 512 HWND chờ. Duyệt lại các cửa sổ khi áp dụng, khôi phục, đổi ngoại lệ hoặc tràn hàng chờ. Chỉ đăng ký [hook chuột](https://learn.microsoft.com/en-us/windows/win32/winmsg/lowlevelmouseproc) khi bật phím tắt. Không thêm crate, luồng hay vòng thăm dò. Đo CPU, RAM, chi phí kết xuất của DWM và dung lượng theo WM-10.

Mốc CustomizeWindows.WindowOpacity.v1 là thuộc tính số thuộc vòng đời HWND, chỉ dành cho cửa sổ ban đầu không có WS_EX_LAYERED. Ghi và đọc lại trước khi đổi kiểu hoặc alpha. Xác minh sau ghi, giữ mốc khi cần thử lại, giữ thay đổi alpha bên ngoài khi phát hiện xung đột. **Tắt và khôi phục** hoặc thoát hẳn gỡ hook và trả kiểu ban đầu. Sau gián đoạn, mở lại tab và chọn **Tắt và khôi phục** khi cửa sổ đích vẫn tồn tại. Cấu hình chỉ tồn tại trong phiên.

## Kính mờ nền Windows

Đã xác nhận bật và trả nền File Explorer, Start, Win+A và Win+N trên Windows 11 26H2 x64 **26300.9974** và **26300.10251** theo [GL-02, GL-05, GL-06 và GL-07](kiem-thu-qa-ba.md#kính-mờ-nền-windows). Kiểm tra riêng từng bảng tại giao diện và khi thực thi. Giữ các bản dựng khác ở công tắc chung của Windows. Xác nhận Start và Win+A không thay đổi điều kiện hỗ trợ nền Taskbar.

**Trang chủ → Kính mờ** giữ nguyên nội dung. Cả chế độ tự động, quy tắc .exe và Alt + con lăn của tab Trong suốt đều bỏ qua Explorer, Start, Search và các tiến trình bảng hệ thống. Không thay đổi độ đậm toàn cửa sổ để giả lập kính mờ.

- **Bật hiệu ứng** cho Start, thông báo, cài đặt nhanh và các vùng hỗ trợ dùng chung [công tắc của Windows](https://support.microsoft.com/en-us/windows/experience/personalization/personalize-your-colors-in-windows). Có thể ảnh hưởng Taskbar. Chỉ áp dụng hoặc khôi phục Setting::Transparency theo mốc CWT2. Từ chối khi chính mục này có bản nháp. Các bản nháp khác giữ nguyên. Windows quyết định mức Acrylic và khi nào thay bằng màu đặc.
- **Khung File Explorer** dùng [DWMWA_SYSTEMBACKDROP_TYPE](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwmwindowattribute) với DWMSBT_TRANSIENTWINDOW trên CabinetWClass thuộc explorer.exe. Chỉ cho phép bản dựng có bằng chứng đọc, ghi và hoàn tác trên Explorer. Áp dụng cho khung đang hiện và tự nhận khung mới khi mở hoặc khi hiện lại sau thu nhỏ. Ghi và đọc lại mốc nguyên gốc CustomizeWindows.ExplorerBackdrop.v1 gắn với HWND trước khi ghi, đối chiếu sau ghi, trả nền gốc khi thoát hoặc chuyển tương phản cao, không ghi đè thay đổi ngoài. Sau gián đoạn mở tab và chọn **Trả nền gốc** khi cửa sổ còn tồn tại. Thuộc tính DWM được xác nhận chưa đảm bảo nền bên trong nhìn xuyên được. Không nạp thêm DLL.
- **Danh sách tệp và thanh bên** dùng [DwmExtendFrameIntoClientArea](https://learn.microsoft.com/en-us/windows/desktop/api/dwmapi/nf-dwmapi-dwmextendframeintoclientarea) từ cạnh dưới đến đầu hai vùng khi khung gốc là Tabbed trên bản đã xác nhận GL-05. Không dùng ảnh nền desktop. Đánh dấu khung và từng HWND trước khi ghi. Chỉ xét DirectUIHWND hoặc SysListView32 trong SHELLDLL_DefView và SysTreeView32 trong NamespaceTreeControl cùng tiến trình. Tô màu BGRA nhân trước alpha trên nền phẳng trung tính nối với cạnh, giữ RGB và đặt alpha đục cho chữ, biểu tượng, vùng chọn và lỗ khép kín. Đọc lại đủ bốn kênh. Thiếu một trong hai vùng thì trả cả hai và giữ riêng hiệu ứng khung. Không áp dụng lên khung có nền gốc khác Tabbed. Khi trả nền, gỡ phần mở rộng, yêu cầu Explorer tự vẽ lại và khôi phục vật liệu gốc. Windows không cung cấp giá trị lề tùy chỉnh trước đó qua API này nên chỉ nghiệm thu với Explorer mặc định. Không dùng đồng thời công cụ đổi lề. Explorer có thể vẽ đè tạm thời khi cuộn hoặc đổi thư mục.
- **Tự lưu và bật lại** lưu riêng chế độ Explorer (tắt, chỉ khung hoặc cả hai vùng), màu Explorer, trạng thái Win+N, màu và bán kính trong `%LOCALAPPDATA%\CustomizeWindows\glass-v1.bin`. Bản ghi CWG1 10 byte có tổng kiểm tra, khóa ghi và đọc lại sau thay thế. Mặc định tắt khi chưa có tệp hoặc tệp lỗi. Chỉ ghi lựa chọn đã áp dụng, tách khỏi bản nháp và các mốc khôi phục. Khi mở ứng dụng, kiểm tra từng bản dựng, trạng thái trong suốt Windows và tương phản cao. Không tự sửa công tắc Windows, không đăng ký chạy cùng Windows. Thoát hẳn hoàn tác nền đang dùng và giữ cấu hình. **Trả nền gốc**, **Khôi phục** ở hàng Win+N và **Trả nền các bảng** tắt tự bật tương ứng. Start và Win+A chỉ dùng trong phiên.
- **Cửa sổ Explorer mới** dùng ba hook WinEvent ngoài tiến trình cho sự kiện hiện, kết thúc thu nhỏ và chuyển tiêu điểm. Đăng ký khi bật chế độ Explorer, kể cả lúc chưa có cửa sổ. Gộp tối đa 128 cặp HWND và PID, hẹn một lần sau 350 ms rồi thử lại sau 450 và 900 ms nếu Explorer chưa sẵn sàng. Kiểm tra lại HWND, PID, lớp cửa sổ, tiến trình, kiểu và vật liệu trước khi đổi. Chỉ tự nhận khung Tabbed gốc hoặc tiếp tục khung Acrylic đã có mốc tương ứng. Dùng lại bộ vẽ giữ nguyên nội dung và hook theo tiến trình. Gỡ theo dõi vùng khi hết cửa sổ tương ứng. Khi tắt, hủy cả các lượt đang chờ. Không thêm luồng, vòng quét định kỳ hay phụ thuộc. Đo chi phí khởi động, bộ nhớ, CPU và handle theo GL-10, GL-11, PF-01 và PF-02.
- **Cuộn, điều hướng và nhiều màn hình** theo dõi từng khung được áp dụng, kể cả khung không có tiêu điểm và các tiến trình Explorer khác nhau. Gộp sự kiện 32 ms từ lần đầu, giãn tới 180 ms theo ba lần thời gian vẽ của lượt trước, xử lý một khung mỗi lượt và kiểm tra lại sau 180 ms. Khi xác định được vùng cuộn, chỉ vẽ vùng đó nếu bố cục còn hợp lệ. Đo lại lề theo tọa độ client và DPI, tính lại khi cấu hình màn hình thay đổi. Nhận diện lại HWND khi chuyển tab, thư mục và gỡ mốc vùng cũ. Nếu thiếu vùng hoặc nội dung đang đổi, thử lại sau 100, 220 và 450 ms khi không có sự kiện mới. Khi kính đã hiện, giữ nguyên trong lúc thử lại và chỉ trả cả hai vùng về Explorer khi hết lượt. Đọc lại vào cùng DIB ngay trước khi vẽ, đọc thêm một lần nếu ranh giới nội dung đã đổi và chỉ ghi vùng có thay đổi. Giữa hai sự kiện chỉ giữ một số băm 64 bit của lần vẽ trước để bỏ qua lượt không đổi, không giữ bản sao điểm ảnh.
- **Rê chuột.** Explorer vẽ lại dòng khi con trỏ vào và ra nhưng không báo WinEvent. Dùng thêm một hook EVENT_OBJECT_LOCATIONCHANGE của [OBJID_CURSOR](https://devblogs.microsoft.com/oldnewthing/20151116-00/?p=92091) ngoài tiến trình, tối đa một lần mỗi 50 ms, chỉ khi con trỏ ở trong hoặc vừa rời vùng đang theo dõi. Gỡ cùng lúc với các hook khác. Đo CPU theo GL-14
- **Vẽ trong Explorer (thử nghiệm)** dùng `customize_explorer_glass.dll`, crate `crates/explorer-glass`. Mục **Vẽ** ở hàng **Danh sách tệp và thanh bên** chỉ hiện khi bản dựng có trong `native::VERIFIED` hoặc trùng biến `CUSTOMIZE_WINDOWS_EXPLORER_GLASS_LAB`. Danh sách đang trống vì GL-15 mới đạt phần tự động trên 26300.9974, chưa làm các bước tay. Ứng dụng nạp DLL vào đúng luồng của từng khung bằng [SetWindowsHookEx](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowshookexw) WH_CALLWNDPROC trong một thông điệp rồi gỡ hook. Không đăng ký hệ thống, không sửa mã hay tệp của Explorer.
  - **Cách vẽ.** Trong lúc một vùng xử lý WM_PAINT, BeginPaint trả về DC bộ nhớ và EndPaint ghi kết quả ra cửa sổ một lần. Chỉ đổi mục nhập BeginPaint và EndPaint của duser, dui70, comctl32, explorerframe và uxtheme. Vùng vẽ theo đường khác được chỉnh ngay sau WM_PAINT trên cùng luồng.
  - **Tính điểm ảnh.** Alpha 0 là nền và chữ GDI, alpha lớn hơn 0 là ảnh đã hòa. Tách tỉ lệ che phủ rồi thay phần nền bằng màu kính, nên viền chữ trong dần và ảnh giữ nguyên. Vùng không nhận ra nền giữ đục hoàn toàn. Hộp đổi tên tệp luôn đục.
  - **Khôi phục.** Tháo DLL trả lề, bảng nhập và yêu cầu Explorer vẽ lại. DLL chờ tiến trình ứng dụng, nếu ứng dụng kết thúc đột ngột thì tự tháo và trả vật liệu theo mốc. Khi Explorer kết thúc với mã ngoại lệ sau khi nhận DLL, chuyển về vẽ bên ngoài và lưu lại. Không nạp được DLL thì vẽ bên ngoài. DLL ở lại trong Explorer tới khi Explorer khởi động lại.
  - **Tài nguyên.** Không có hẹn giờ lặp lại. Chỉ có hẹn giờ một lần sau một sự kiện: nhắc khi lệch chủ đề (400 ms), dọn nền muộn (300 ms) và trả phần tử WinUI (50 ms). Giữ tối đa hai bộ đệm, tổng 8 MiB mỗi luồng cửa sổ, và một luồng chờ ứng dụng. Đo theo GL-15 và PF-02.
  - **Thanh New, Sort, View (tùy chọn riêng, mặc định tắt).** Thanh này là WinUI 3 nên không có WM_PAINT để chặn. DLL gọi `InitializeXamlDiagnosticsEx` của `Microsoft.Internal.FrameworkUdk.dll` đã có sẵn trong Explorer, đăng ký `IVisualTreeServiceCallback2` một lần cho mỗi tiến trình, rồi đặt Background của Grid `CommandBarControlRootGrid` và CommandBar `FileExplorerCommandBar`, `FileExplorerSecondaryCommandBar`. Xóa về 0 phần nền của ShellTabWindowClass và DUIViewWndClassName nằm dưới thanh. Chỉ giữ tham chiếu yếu, chỉ ghi trên luồng sở hữu, sau khi dịch vụ duyệt xong cây. Lưu giá trị cục bộ trước khi ghi, trả lại khi tắt nếu cọ hiện tại vẫn là của ứng dụng. Không hủy đăng ký, vì dịch vụ xóa con trỏ trong lúc luồng khác có thể đang dùng. Mỗi tiến trình chỉ có một bên dùng được dịch vụ này, nên không dùng cùng File Explorer Styler của Windhawk hoặc ExplorerBlurMica. Đọc cọ gốc làm mất liên kết với chủ đề. Nếu chủ đề đã đổi khi trả nền, đặt màu đặc của chủ đề hiện tại thay cho cọ cũ. Màu này giữ nguyên cho tới khi mở cửa sổ mới. Biến `CUSTOMIZE_WINDOWS_EXPLORER_GLASS_LAB_MODE=bar` chọn sẵn chế độ này một lần khi bản dựng đã được mở khóa, dùng cho gói thử. Kiểm tra theo GL-16.
  - **Home và Gallery (cùng tùy chọn với thanh lệnh).** Hai trang này cũng là WinUI 3. Đặt Background của Grid `HomeViewRootGrid` ở Home. Gallery có hai lớp lồng nhau: Grid không tên nằm ngay trong `FileExplorerExtensions.GalleryViewControl` và `GalleryRootGrid` bên trong. Cả hai được làm trong, chỉ lớp trong mang màu. WinUI báo phần tử con trước phần tử cha khi một cây được gắn vào cửa sổ, nên DLL nhớ Grid không tên cho tới khi thấy phần tử cha. Xóa về 0 phần nền GDI dưới cửa sổ `Microsoft.UI.Content.DesktopChildSiteBridge` cao hơn nửa vùng nội dung, lặp lại khi cửa sổ cha vẽ, sau mỗi lần cửa sổ đổi kích thước hoặc bố cục, và thêm một lần sau đó 300 ms. Chỉ làm khi trang đang hiện, và chỉ báo `page` khi cọ đã được đặt. Kiểm tra theo GL-17.
  - **Bộ nhớ của dịch vụ chẩn đoán.** Dịch vụ giữ tham chiếu mạnh tới mọi phần tử đã báo và chỉ nhả khi phần tử được gỡ riêng. Cửa sổ bị hủy cả cây không báo gỡ, nên bộ nhớ của nó ở lại. DLL trả từng phần tử đã báo bằng `UnregisterInstance` của `IXamlDiagnosticsTestHooks`, trên đúng luồng, 50 ms sau lần báo cuối hoặc khi khung đóng, không bao giờ trong lúc WinUI đang duyệt cây. Vẫn chạy sau khi tắt tùy chọn, vì dịch vụ không ngắt được. Đây là giao diện nội bộ của WinUI. Nếu không có, `Status.held` là true, kính vẫn chạy và RAM tăng như bản 7.
  - **Đổi sáng tối.** Explorer có thể chỉ báo cho cửa sổ ngoài cùng, nên khung bỏ màu nền đã nhớ của mọi vùng rồi yêu cầu vẽ lại. Khi vẽ lại cả vùng, màu nền cũ chỉ được giữ nếu còn chiếm ít nhất một phần năm màu chiếm đa số. Nếu không, chữ trắng của giao diện tối bị nhận nhầm là nền trắng cũ.
  - **Khung lệch chủ đề.** Sau khi đổi sáng tối, Explorer có thể để danh sách hoặc tiêu đề cột ở giao diện cũ trên cửa sổ đang mở. Chủ đề của cửa sổ lấy từ `AppsUseLightTheme`. Chỉ theo màu các khung khi danh sách, thanh bên và khung DWM cùng nói khác cài đặt (`window_light`), và chỉ khi cài đặt chưa đổi lần nào từ lúc bật kính. Khi nhận thông báo đổi chủ đề, DLL vẽ đặc các khung trước rồi mới chuyển thông báo cho Explorer, vì vật liệu DWM đổi màu trước nội dung và Explorer có thể bận vài giây. Tiêu đề cột có nền riêng, không dùng chung với danh sách. Phần nào lệch chủ đề thì giữ nguyên điểm ảnh Explorer vẽ, đục hoàn toàn, vì chữ của nó không đọc được trên vật liệu của chủ đề kia. Màu thanh lệnh theo chủ đề của cửa sổ, không theo khung bị lệch. Sau 400 ms, DLL gửi lại WM_SETTINGCHANGE `ImmersiveColorSet` cho khung cửa sổ, hai lần sau gửi thêm WM_THEMECHANGED xuống tới khung bị lệch. Tối đa ba lần cho mỗi lần cài đặt đổi, không lặp vô hạn. `Status.mixed` báo còn phần bị lệch, `reminders` và `repairs` đếm số lần nhắc và số lần các khung cùng chủ đề trở lại sau khi nhắc.
- **Start Menu** và **Cài đặt nhanh** dùng DLL XAML của ứng dụng qua [XAML Diagnostics](https://learn.microsoft.com/en-us/windows/win32/api/_xaml_diagnostics/). Không cần Windhawk. Mỗi đích có đường dẫn hệ thống, danh sách phần tử cho phép và khóa CWX1 riêng. Chỉ sửa Background trên luồng sở hữu bằng [AcrylicBrush](https://learn.microsoft.com/en-us/uwp/api/windows.ui.xaml.media.acrylicbrush?view=winrt-22621), tôn trọng màu chủ đề. Lưu giá trị cục bộ trước khi ghi. Kiểm tra lại cọ cục bộ và cọ hiệu lực, bỏ qua binding không an toàn và không ghi đè cọ thay từ ngoài. Phải nhận được xác nhận cọ chính mới báo thành công. Khôi phục riêng từng phiên, khi tắt hiệu ứng, tương phản cao hoặc thoát. Windows có thể dùng màu đặc thay cho Acrylic. Chọn **Áp dụng** rồi mở bảng trong 20 giây. DLL phải xác nhận kết nối trước khi sửa cọ. Nếu không có xác nhận, khi dừng sẽ hủy yêu cầu mà không đợi một luồng khôi phục chưa được tạo. DLL có thể còn được Windows giữ trong tiến trình tới khi phiên kết thúc.
- **Thông báo và lịch** có mức màu độc lập. Không dùng DLL trong ShellExperienceHost. Sau khi xác nhận tiến trình và tiêu điểm, dùng [UI Automation trên luồng MTA](https://learn.microsoft.com/en-us/windows/win32/winauto/uiauto-threading) để đọc mã và tọa độ của NotificationCenterGrid và CalendarCenterGrid ngay dưới cửa sổ Win+N. Không duyệt nội dung thông báo. Chờ ít nhất 550 ms từ lúc nhận diện bảng trước khi đo. Sự kiện di chuyển trong lúc mở không được rút ngắn thời gian này. Ứng dụng tạo tối đa hai lớp màu không nhận chuột hoặc tiêu điểm, đặt phía sau các bảng và kiểm tra thứ tự, độ đậm. Gỡ khi mất tiêu điểm, đóng bảng, hủy, chuyển tương phản cao hoặc thoát. Không sửa alpha của chính Win+N. Mục **Nhòe** mặc định **Gốc** giữ hiệu ứng Windows và lớp màu cũ. Các bán kính bổ sung 12, 24, 36 và 48 DIP chỉ tác động phía sau Win+N, không giảm độ nhòe gốc. [Host backdrop](https://learn.microsoft.com/en-us/uwp/api/windows.ui.composition.compositor.createhostbackdropbrush) trên cửa sổ của ứng dụng cấp nền cho [Gaussian blur](https://learn.microsoft.com/en-us/windows/win32/direct2d/gaussian-blur) với độ lệch chuẩn bằng một phần ba bán kính sau quy đổi DPI. Lớp màu nằm phía trên hiệu ứng. Xác minh đích và nguồn cọ, alpha của lớp màu. Nếu không tạo được hiệu ứng thì hủy cả hai lớp. Khôi phục rồi chọn mức khác để áp dụng lại. Windows có thể giới hạn hiệu ứng theo nguồn điện và cài đặt.
- **Màu** của File Explorer chọn 20, 35, 50, 65 hoặc 80% (`EXPLORER_TINTS`), áp dụng chung cho danh sách, thanh bên, thanh lệnh, Home và Gallery. File Explorer không có mức Kính trong: trong nhất là 80%, tức Màu 20%. Cấu hình cũ lưu Kính trong được đọc thành 20%. Start, Win+A và Win+N vẫn chọn riêng **Kính trong**, 20, 35, 50, 65 hoặc 80%. Kính trong giữ Acrylic của Windows. DLL vẫn nhận mức 0 cho kịch bản thử, khi đó dùng alpha 1/255 để phân biệt với nét đen GDI có alpha bằng 0 khi cuộn. Start và Win+A dùng TintOpacity bằng 0 và TintLuminosityOpacity 0,64, tăng đều tới 0,93 ở mức 80%. Với màu trung tính, độ sáng của Acrylic chỉ do TintLuminosityOpacity quyết định. Mức 0,64 lấy theo GL-15 trên 26300.9974, nơi vật liệu DWM của Explorer cho 36% nền phía sau đi qua, và giữ tương phản chữ trên 4,4:1 ở cả hai chủ đề với nền đen hoặc trắng. Vùng tối của Explorer dùng độ đậm từ 68% ở mức 20 tới 80% ở mức 80 (`glass_mask::strength`). Vật liệu tối của DWM để lọt nền trắng tới xám 145, khi đó chữ trắng chỉ còn 3,2:1 và chữ xám 2,1:1. Với mức tối thiểu này cả hai đạt ít nhất 4,5:1. Vùng sáng không đổi. Win+N bỏ lớp màu bổ sung, giữ bán kính đã chọn. Không lưu hình, văn bản, tên tệp hoặc ảnh màn hình.
- **Vẽ lại Explorer.** Chuẩn bị và kiểm tra cả hai vùng trước khi mở rộng lề DWM lần đầu. Không lấy màu đã pha alpha làm nền mới. Khối điểm ảnh đang trống được để trong suốt trong lúc phần còn lại vẫn cập nhật, đến lượt thử cuối mới coi là nội dung đen như ảnh tối. Nền tối nhận cả alpha 0 và 255, nền sáng so đúng alpha để giữ ảnh và biểu tượng giấy trắng. Khi ảnh che phần lớn danh sách, dùng màu nền đã xác nhận ở thanh bên nếu còn ít nhất 1/8 vùng. Kiểm tra lại vùng chờ vẽ, vật liệu, kích thước và trạng thái hiển thị ngay trước khi ghi. Khi đổi màu, đổi chủ đề ứng dụng hoặc hiện lại sau thu nhỏ, bỏ màu cũ và yêu cầu Explorer vẽ lại. Khi vẽ lỗi, trả ngay hai vùng rồi thử lại có giới hạn. Nếu hết lượt, giữ theo dõi sự kiện để nhận lại cặp vùng khi chuyển tab hoặc mở lại thanh bên. Không quét khi rảnh. Nếu Explorer tự đặt lại đúng vật liệu gốc đã lưu, chẳng hạn khi đổi sáng tối, đặt lại Acrylic và lề. Giá trị khác mốc vẫn được coi là thay đổi từ bên ngoài. Việc vẽ diễn ra ngoài tiến trình Explorer nên vẫn có độ trễ ngắn giữa lúc Explorer vẽ nền gốc và lúc phủ kính.
- **Start.** Lưu cọ của AcrylicOverlay ngay cả khi lớp này xuất hiện trước AcrylicBorder. Chỉ xóa màu phủ sau khi xác minh nền chính trong cùng phiên và luồng XAML. Khi nền chính bị gỡ, trả màu phủ và chờ nền mới. Start và Win+A dùng AcrylicBrush với BackgroundSource Backdrop, TintOpacity theo mức đã chọn và TintLuminosityOpacity theo `glass::luminosity`, không dưới 0,64. Start không đặt màu dự phòng, Win+A giữ màu dự phòng theo chủ đề. Thẻ media của Win+A chờ nền chính ControlCenterRegion như lớp phủ của Start, kể cả khi xuất hiện trước. ReadLocalValue trả về cọ đã phân giải, không còn liên kết chủ đề. DLL nhớ cọ gốc thuộc chủ đề nào. Khi trả nền ở đúng chủ đề đó, đặt lại đúng cọ gốc. Khi chủ đề đã đổi, đặt AcrylicBrush gần giống bảng gốc và tự theo chủ đề, lớp phủ để trong. Còn thiếu: nếu trả cọ gốc rồi mới đổi chủ đề, bảng giữ cọ cũ tới khi tiến trình của nó khởi động lại. Tham khảo [các lớp của Start trong Windhawk](https://github.com/ramensoftware/windows-11-start-menu-styling-guide/blob/main/Themes/TranslucentStartMenu/README.md) và [AcrylicBrush](https://learn.microsoft.com/en-us/uwp/api/windows.ui.xaml.media.acrylicbrush?view=winrt-26100).
- **Win+N.** Dùng cùng màu đen hoặc trắng cho lớp nhòe và lớp màu gốc. Chỉ chờ 550 ms khi nhận diện cửa sổ mới. Giữ lớp còn đúng tọa độ, DPI, chủ đề và thứ tự khi đo lại. Bỏ kết quả cũ khi có yêu cầu mới trong lúc đo. Nếu hai vùng chồng nhau hoặc chưa sẵn sàng thì gỡ lớp và thử lại tối đa hai lần cách nhau 160 ms. Kính trong với Nhòe Gốc giữ nguyên Win+N và không tạo lớp, hook hay luồng đo.

Các thay đổi trên dùng lại phụ thuộc hiện có. Mỗi khung Explorer có thêm lượt kiểm tra ngắn sau khi bật, khi thiếu vùng vẫn giữ hook theo tiến trình đến khi đóng khung hoặc tắt tính năng. Kiểm tra ô trống dùng bộ nhớ cố định. Win+N đăng ký tối đa hai lớp cửa sổ khi cần, dùng cọ GDI có sẵn. Đo theo GL-05 đến GL-09, GL-13, PF-01 và PF-02.

Thêm binding Rust windows 0.61.3, windows-core và windows-numerics cho Windows Composition, không cần cài Win2D. Chỉ tạo hàng đợi trên luồng giao diện khi dùng bán kính bổ sung lần đầu, dùng lại đến khi thoát. Bộ tổng hợp chỉ tồn tại trong phiên nhòe bổ sung. Đo thêm chi phí GPU và bộ nhớ của DWM. Explorer bỏ qua lượt ghi nếu nền còn nguyên và dùng lại DIB cho lần đọc thứ hai khi cần ghi. DIB 4 byte và cờ thăm 1 byte mỗi điểm ảnh khi vẽ, tối đa 9 triệu điểm mỗi vùng, cộng bộ nhớ hàng đợi. Hook WinEvent ngoài tiến trình chỉ dùng trong phiên, gom sự kiện bằng hẹn giờ một lần. Win+N có luồng tạm để lấy kích thước khi mở bảng. Mỗi phiên XAML có một worker chờ sự kiện và giữ cọ gốc đến khi trả nền. Đo CPU, RAM, dung lượng theo GL-01 đến GL-11, PF-01 và PF-02.

**Kết quả bản nội bộ.** Trên 26300.9974, phép đo GL-08 trên mẫu thử ở 96 DPI xác nhận độ tương phản cạnh giảm khi tăng bán kính. Mỗi lần khởi tạo lại WinRT tạo mới bộ tổng hợp. Trước khi nhả WinRT, luồng giao diện [xử lý thông điệp đến khi hàng đợi đã đóng](https://learn.microsoft.com/en-us/windows/win32/api/dispatcherqueue/nf-dispatcherqueue-createdispatcherqueuecontroller). So với số đo cũ trong target/live-glass, EXE tăng 72.704 byte và DLL giảm 1.024 byte. Thử trực tiếp trên 26300.9974 xác nhận hai chu kỳ khôi phục Explorer và gỡ hết lớp Win+N ở mức Gốc và 24 DIP. Chưa nghiệm thu đa màn hình. [Kết quả GL-08 và GL-09](kiem-thu-qa-ba.md#kính-mờ-nền-windows)

## Tải ứng dụng trên máy mới

**Trang chủ → Tải ứng dụng → Kho bộ cài** cho chọn nhiều ứng dụng từ 60 mục thuộc 10 nhóm. Lọc ngoại tuyến theo nhóm, tên, ID, trang hãng và nguồn bộ cài. Nút **Trang hãng** mở liên kết HTTPS cố định. Tham khảo cách tổ chức [danh mục WinUtil](https://github.com/ChrisTitusTech/winutil/blob/main/config/applications.json). Danh mục tích hợp được duy trì tại `crates/core/src/app_catalog.rs`.

**Biểu tượng ứng dụng.** Kho bộ cài và danh sách đã chọn dùng chung logo màu theo ID WinGet. Mục ngoài kho dùng biểu tượng màn hình và giữ cảnh báo nguồn. EXE nhúng 60 [biểu tượng có ghi nguồn](../../crates/app/assets/desktop/apps/ICON-SOURCES.md) dạng BGRA 32 × 32, tổng cộng 246.240 byte. GDI chỉ vẽ các hàng đang hiện, dùng lại bộ vẽ ảnh có sẵn. Không thêm crate, luồng, bộ hẹn giờ hoặc yêu cầu mạng. Kiểm tra theo AD-11. Khi đóng gói, kèm ICON-SOURCES.md và LICENSE-Dashboard-Icons.txt.

Lưu tối đa 50 mục trong `%LOCALAPPDATA%\CustomizeWindows\apps-v1.txt`, có khóa, so sánh bản đang lưu và đọc lại sau khi ghi. Mã `CW1` giữ 18 tên viết tắt cũ, dùng ID đầy đủ cho mục mới và tổng kiểm tra để phát hiện sai sót khi chép. Mã có thể đọc được, không xác thực người gửi. Nhập mã hợp lệ sẽ giữ danh sách cũ và bổ sung mục mới. Mã không chứa URL, tệp, phiên bản, tài khoản hoặc cài đặt ứng dụng.

**Tải tất cả** kiểm tra Windows 11 và khả năng dùng [WinGet download](https://learn.microsoft.com/en-us/windows/package-manager/winget/download). Tải lần lượt theo ID chính xác từ nguồn `winget`, không tự chấp thuận điều khoản hoặc chạy bộ cài. Mỗi lượt dùng thư mục mới trong Downloads của tài khoản, kiểm tra mã thoát và tệp tải về. Có thể dừng sau gói hiện tại và thử lại các gói lỗi trong phiên. Không thay đổi Registry hoặc mốc khôi phục. Người dùng có thể xóa các bộ cài đã tải.

Tiến độ của từng lượt tính theo danh sách gói được chọn ở lượt đó. Khi thử lại duy nhất một gói lỗi, hiển thị 1/1 dù gói ở cuối danh sách. Giữ kết quả ở đúng dòng cũ. Dừng sau khi xử lý gói hiện tại và không bắt đầu gói mới khi giao diện đã ngừng nhận kết quả.

Với ID trong kho, kể cả ID nhập tay hay từ mã, [WinGet show](https://learn.microsoft.com/en-us/windows/package-manager/winget/show) dùng `--output-locale en-US`. Yêu cầu một phiên bản, URL HTTPS trùng tiền tố theo sản phẩm và trường SHA-256 hợp lệ. Kiểm tra cả chủ sở hữu và tên dự án với GitHub Releases. Thiếu dữ liệu hoặc nguồn lệch thì dừng riêng gói đó. Khi tải, chỉ định phiên bản vừa đối chiếu, bỏ qua phụ thuộc và giữ kiểm tra hàm băm của WinGet. Đối chiếu áp dụng cho URL ban đầu trong [kho cộng đồng WinGet](https://github.com/microsoft/winget-pkgs). WinGet quản lý chuyển hướng và kiểm tra tệp. ID ngoài kho có cảnh báo riêng và tiếp tục dùng luồng WinGet thông thường.

**Chọn vị trí cài.** Hai hộp chọn thư mục Win32 giữ riêng vị trí cài và nơi tải trong phiên. Không đưa đường dẫn máy vào mã CW1. **Nơi tải…** đổi đích của **Tải tất cả**. **Cài…** và **Cài danh sách…** yêu cầu chọn thư mục gốc và xác nhận ID trước khi gọi [WinGet install](https://learn.microsoft.com/en-us/windows/package-manager/winget/install). Mỗi gói dùng `--location <thư mục gốc>\<ID>`, không nâng cấp ứng dụng đã cài, không tải thêm phụ thuộc và không tự chấp nhận điều khoản. Luồng cài lấy gói trực tiếp qua WinGet. Cảnh báo trước khi cài ID ngoài kho.

Kiểm tra Windows 11, các cờ WinGet và nguồn gói trước khi chạy. Hỗ trợ chọn vị trí cho các loại có tham số mặc định trong [WinGet](https://github.com/microsoft/winget-cli/blob/master/src/AppInstallerCommonCore/Manifest/ManifestCommon.cpp) gồm Inno, Nullsoft, MSI, WiX và Burn. Nhà phát hành có thể bỏ qua lựa chọn. Tránh ghi đè đích đã tồn tại. Nếu [WinGet list](https://learn.microsoft.com/en-us/windows/package-manager/winget/list) không xác định được trạng thái trước khi cài, dừng riêng gói đó.

Giữ khóa cài đặt từ lúc đọc trạng thái gói. Trước khi cài gói chưa có trên máy, ghi và đọc lại nhật ký `CWAI1` trong `%LOCALAPPDATA%\CustomizeWindows\install-history` với ID, phiên bản, đường dẫn đích và trạng thái ban đầu. Kiểm tra lại đích ngay trước khi chạy WinGet. Chỉ báo thành công sau khi kiểm tra mã thoát, WinGet list và tìm thấy tệp thường khác rỗng trong cây thư mục mới. Bỏ qua reparse point. Nếu không xác minh được vị trí, giữ nhật ký để kiểm tra. Không tự cài lại, xóa tệp hoặc tự gỡ ứng dụng. Người dùng có thể đối chiếu nhật ký và gỡ qua **Ứng dụng đã cài đặt** của Windows.

Bật thêm binding `Win32_UI_Shell_Common` của windows-sys, giữ nguyên Cargo.lock. Không thêm crate hay bộ hẹn giờ. Khởi tạo hai ô nhập khi mở tab và ô tìm kiếm khi mở kho. Dùng chung một luồng xử lý theo lượt tải hoặc cài. Tài nguyên khi cài phụ thuộc WinGet và bộ cài bên ngoài. Đo RAM, CPU lúc chờ và lúc xử lý theo [AD-04 và AD-10](kiem-thu-qa-ba.md#tải-ứng-dụng-trên-máy-mới).

## Khôi phục cài đặt Explorer cũ

Trang **File Explorer & Biểu tượng Desktop** đã được gỡ. Tìm File Explorer và Menu Start trong **Ctrl+K** chỉ mở tab Kính mờ. Hồ sơ cá nhân chỉ chụp và áp dụng Taskbar cùng Quản lý cửa sổ. Các dòng explorer.* trong hồ sơ CWPR1 cũ được bỏ qua khi đọc.

**Hồ sơ cá nhân.** Chọn **Chi tiết** để xem cấu hình trước khi chuyển hoặc xem cảnh báo sau khi áp dụng. Không đánh dấu đang dùng nếu có lỗi. Từ chối mã hồ sơ trùng và mục Taskbar lặp. Không chụp tự ẩn tạm. Khi cập nhật, giữ lựa chọn cũ nếu chính sách chặn mục đó. Khi chuyển hồ sơ, đối chiếu mốc CWT2 dở dang và dừng Hiện nhanh cùng theo dõi Alt+Tab nếu tự ẩn đã tắt. Quản lý cửa sổ chỉ đổi hook và phím tắt sau khi ghi và đọc lại cấu hình thành công. Không thêm crate hoặc bộ định giờ. Chỉ sao chép cấu hình và tạo nội dung xem trước khi người dùng thao tác.

Trên Windows 11 25H2 và 26H2 x64, **Khôi phục an toàn** đọc mốc cũ `explorer-restore-v1.bin` (`CWE1`) để hoàn tác các giá trị `Hidden`, `HideFileExt`, `UseCompactMode`, `LaunchTo` và `HideIcons`. Nút **Khôi phục Explorer** xuất hiện khi có mục trong mốc. Ứng dụng chỉ ghi Registry sau khi người dùng yêu cầu khôi phục và giữ mốc nếu đọc lại thất bại hoặc người dùng từ chối ghi đè. Thay đổi này bỏ 5.192 byte tài nguyên biểu tượng nhúng và bỏ lượt đọc các tùy chọn Explorer khi lưu hồ sơ. Đường khôi phục dùng luồng công việc theo yêu cầu và bộ phụ thuộc Cargo hiện có. [Ca kiểm thử FE-01, FE-02 và PR-01](./kiem-thu-qa-ba.md#quản-lý-cửa-sổ-và-khôi-phục-explorer-cũ)

## Chế độ Desktop

Ứng dụng thêm **Chế độ Desktop** vào menu khay trên Windows 11 25H2 và 26H2 x64 (họ bản dựng 26200 và 26300). Mặc định tắt khi mở ứng dụng. Khi bật, AppBar ở cạnh trên màn hình chính hiển thị ba cụm nổi. Cụm trái có nút biểu tượng Windows mở danh sách ứng dụng, Tìm kiếm và tối đa ba đại diện cửa sổ đang mở. Một nút liền kề hiện tên bài do phiên phát Windows cung cấp hoặc chữ **Trình phát** khi chưa có tên bài. Đồng hồ đứng một mình ở giữa. Bấm đồng hồ hoặc nút bài hát mở **Tổng quan Desktop**. Cụm phải gom biểu tượng Wi-Fi, âm lượng và pin vào một nút mở **Điều khiển nhanh**. Khi chiều ngang giảm, ứng dụng bỏ bớt biểu tượng cửa sổ và các cụm chật chỗ. Điều khiển nhanh có biểu tượng gọn ở chiều rộng nhỏ nhất. Bảng Tìm kiếm vẫn mở được danh sách ứng dụng và Tài liệu. Cài đặt thông báo nằm trong bảng Điều khiển nhanh. AppBar chừa vùng làm việc, hạ thứ tự hiển thị khi Windows báo toàn màn hình và đăng ký lại khi nhận `TaskbarCreated`. Tắt chế độ hoặc thoát sẽ gỡ đăng ký. Explorer tiếp tục chạy làm shell mặc định.

Bảng điều khiển đọc âm lượng của đầu ra mặc định và hỗ trợ tăng/giảm theo bước 5%, tắt/bật tiếng. Đọc lại giá trị sau khi người dùng chỉnh. Các nút bài trước, phát/tạm dừng và bài sau dựa trên khả năng của phiên phát hiện tại do Windows cung cấp. Tên bài và nghệ sĩ hiển thị khi trình phát cung cấp dữ liệu. Các ô lối tắt mở Windows Settings (Wi-Fi, Bluetooth, VPN, Chiếu, Ánh sáng đêm, Tiết kiệm pin) và nút Cài đặt thông báo đã được rút khỏi bảng Điều khiển nhanh vì nằm ngoài phạm vi làm đẹp và không tự đổi trạng thái. Đóng bảng bằng Esc hoặc chuyển tiêu điểm.

Khi mở Điều khiển nhanh, tiêu điểm bắt đầu ở nút giảm âm lượng (`−5%`), Tab đi qua các nút âm lượng và các nút trình phát khả dụng. Trong lúc chờ kết quả lệnh nhạc, bảng giữ tiêu điểm trên nút và chỉ gửi một lệnh tại một thời điểm. Ô nhập Tìm kiếm giữ điều khiển `EDIT` của Windows và vẽ chữ gợi ý theo bảng màu của bảng khi ô trống.

GDI+ lấy màu từ ảnh nền tĩnh trên màn hình chính. Màu ảnh được pha vào các lớp nền, viền và màu nhấn của Chế độ Desktop. Khi ảnh không đọc được, giao diện dùng đúng bảng tối của mockup và lấy màu DWM để pha viền focus nếu Windows cung cấp. Kiểm tra khi Windows báo đổi hình nền và theo chu kỳ một phút để bắt thay đổi trong trình chiếu. Luồng nền lưu màu theo đường dẫn và thời điểm sửa tệp; chỉ đọc phiên nhạc khi bảng mở. Tính năng dùng các thư viện hệ thống Windows qua phụ thuộc `windows-sys` hiện có. Đo RAM, CPU, số handle và kích thước bản release theo [DT-06](kiem-thu-qa-ba.md#chế-độ-desktop).

AppBar chừa dải cao 48 px ở 100% DPI. Các cụm cao 34 px, bo tròn và có khoảng trống xuyên thao tác. **Tổng quan Desktop** dùng bảng nền kem, chỉ báo gạch chân của tab và bốn trang. **Tổng quan** hiển thị ngày giờ, lịch tháng, âm lượng và bài đang phát. **Trình phát** dùng lại điều khiển phiên nhạc Windows. **Hiệu năng** đọc CPU và RAM trên máy và chia đều hai cột toàn bề ngang (đã bỏ ô GPU chưa có nguồn đọc). **Bàn làm việc** hiển thị cửa sổ thật để chuyển tiêu điểm. Việc đổi desktop ảo nằm ngoài phạm vi hiện tại. Đóng bảng bằng Esc, chuyển tiêu điểm hoặc đưa con trỏ ra ngoài sau khi đã vào bảng. [Prototype Desktop](https://www.figma.com/design/f2YdZuXl84Rxt7ujsdbd93?node-id=128-286)

Biểu tượng cửa sổ dùng icon lớp của Windows và biểu tượng mặc định khi thiếu icon. Cụm trạng thái dùng mặt nạ BGRA có sẵn. Biểu tượng Wi-Fi là lối vào Điều khiển nhanh. Biểu tượng pin giảm độ nổi khi thiết bị thiếu dữ liệu pin. Vòng làm mới 5 giây hiện có lấy tối đa ba cửa sổ đại diện theo tiến trình, trạng thái pin và phiên phát cho thanh. Chỉ đọc CPU và RAM trên tab Hiệu năng trong vòng làm mới của bảng. Tái sử dụng Win32, Core Audio, WinRT và phụ thuộc hiện có. Đo tác động RAM, CPU, handle và dung lượng ở DT-06. Đối chiếu hình thức và tương tác ở DT-09 và DT-11. [Các ca Chế độ Desktop](kiem-thu-qa-ba.md#chế-độ-desktop)

### Đối chiếu với DuxLabs

Bản thiết kế mô tả đích trải nghiệm cho các nhóm chức năng của Dux Modular Shell và các công cụ đi kèm. Các chức năng của Wayland, trình đăng nhập `greetd` và kho gói Linux được đối chiếu với cơ chế của Windows. [Thiết kế Figma](https://www.figma.com/design/f2YdZuXl84Rxt7ujsdbd93?node-id=2-22) · [Tổng quan Dux](https://duxlabs.dev/docs/) · [Dux Modular Shell](https://duxlabs.dev/docs/dms/overview)

| Nhóm | Có trong CustomizeWindows | Phần mở rộng trên Windows |
|---|---|---|
| Thanh Desktop, khay, điều khiển nhanh | AppBar trên màn hình chính, bật/tắt từ khay, đầu ra âm lượng mặc định, phiên nhạc hiện tại, lối mở trang kết nối, hiển thị và nguồn | Thanh theo từng màn hình, trạng thái mạng và pin, thiết bị âm thanh theo phiên, đồng hồ và dashboard mở rộng |
| Giao diện, hình nền, widget | Hình nền tĩnh và động, chế độ chủ đề Windows, màu theo hình nền trong panel, biểu tượng và đồng hồ desktop | Hồ sơ phối màu, bố trí widget, tích hợp chủ đề cho từng ứng dụng có cấu hình hỗ trợ |
| Launcher, Dux Search và clipboard | Nhập truy vấn bằng bàn phím, xem kết quả tệp trong Explorer bằng Windows Search, mở danh sách ứng dụng hoặc thư mục Tài liệu | Tìm và lọc ứng dụng trực tiếp, bộ lọc/tìm gần đúng, web, emoji, tính toán, clipboard có quyền, chọn trình duyệt cho liên kết |
| Thông báo | Lối mở Cài đặt thông báo của Windows | Bảng thông báo riêng cần xin quyền đọc và gom theo ứng dụng |
| Dux GOP, lịch và thời tiết | Đồng hồ hiện tại | CPU/GPU/RAM/ổ đĩa/mạng/tiến trình, lịch cục bộ và tài khoản được người dùng kết nối, nhà cung cấp thời tiết |
| Dux Files và không gian làm việc | Mở và dùng File Explorer, thay đổi một số mục Taskbar | Tab/chia đôi và tìm kiếm trong giao diện tệp riêng, dock, bố trí cửa sổ và workspace qua khả năng Windows |
| Phiên, Greeter, cài đặt và plugin | Explorer làm shell, cơ chế khôi phục theo mô-đun, ứng dụng chạy trong tài khoản Windows hiện tại | Dùng xác thực và màn hình khóa Windows, quản lý nguồn và tự khởi động, gói cài/cập nhật Windows, quyền và vòng đời plugin |

Theo [TODO](../../TODO.md), dừng triển khai giai đoạn 4 và 5 của danh sách đó (File Explorer, Hồ sơ cá nhân và Quản lý cửa sổ). Giữ tính năng và dữ liệu khôi phục hiện có.

### Giao diện và năm tùy chọn Taskbar

Bản desktop sử dụng BUTTON và LISTBOX do ứng dụng vẽ, nhãn GDI và EDIT có gợi ý theo bảng màu. Các ô nhập giữ phông chữ riêng theo kích thước DPI. Khi Windows bật tương phản cao, dùng màu nền, chữ và vùng chọn hệ thống. Trang Cài đặt dùng cùng phép quy đổi khi kéo và vẽ thanh độ mờ 20–100%. RAM riêng lấy từ PrivateWorkingSetSize. CPU tính theo thời gian tiến trình giữa hai lần đo, quy về một bộ xử lý logic. Chỉ lấy mẫu CPU khi vào Cài đặt hoặc nhấn Đo lại. Bật tính năng Win32_System_ProcessStatus trong windows-sys hiện có, không thêm crate hoặc bộ định giờ.

Căn nút không chọn sẵn Giữa khi đọc phải DWORD lạ hoặc thiếu. Khi ẩn nút Search, giải thích Win+S vẫn mở tìm kiếm. Giá trị chưa thiết lập và giá trị ngoài miền được giữ nguyên cho đến khi người dùng chọn thay đổi. Chỉ công bố hỗ trợ sau khi kiểm tra cả Settings và Explorer trên máy mục tiêu.

## Taskbar hiện nhanh

### Hành vi và tương thích

**Hiện nhanh** chỉ hoạt động khi Taskbar tự ẩn. Giao diện cho chọn rồi bấm **Áp dụng** trên Windows 11 26H2 x64 đúng bản dựng **26300.9974**, dựa trên kết quả đo và khôi phục bằng chuột thật của prototype. Bấm **Áp dụng** sau khi tắt công tắc hoặc bấm **Khôi phục** để ngừng gửi yêu cầu hiện nhanh và xác minh đã hủy đăng ký Raw Input. Thao tác này giữ nguyên giá trị tự ẩn của Windows, trừ trường hợp Khôi phục đồng thời trả một thay đổi tự ẩn do ứng dụng lưu về giá trị ban đầu. Nếu bản dựng khác, tự ẩn tắt hoặc Taskbar chưa sẵn sàng, Windows điều khiển việc hiện thanh theo cơ chế sẵn có. Hiện nhanh hoạt động khi ứng dụng ở khay và mặc định tắt sau khi thoát rồi mở lại.

Trên Windows 11 26H2 x64 đúng bản dựng **26300.9974**, trang **Taskbar** có công tắc thử nghiệm **Hiện Taskbar sau Alt+Tab** khi tự ẩn đã bật. Công tắc có hiệu lực ngay khi bấm và hoạt động độc lập với Hiện nhanh bằng chuột. Khi Windows hoàn tất chuyển ứng dụng, ứng dụng yêu cầu hiện Taskbar tự ẩn trên màn hình của cửa sổ đích nếu cửa sổ đó vẫn giữ tiêu điểm và không ở toàn màn hình. Công tắc hoạt động khi thu về khay và tắt khi bỏ chọn, bấm Khôi phục, phát hiện tự ẩn đã tắt hoặc thoát ứng dụng. Phiên mới luôn bắt đầu với công tắc tắt. Phạm vi thử nghiệm của giao diện desktop chờ nghiệm thu TB-22 đến TB-25. [Sự kiện chuyển ứng dụng của Windows](https://learn.microsoft.com/en-us/windows/win32/winauto/event-constants)

Khi thu nhỏ cửa sổ CustomizeWindows trên Windows 11 25H2 hoặc 26H2, ứng dụng đánh dấu nút của mình nếu Taskbar trên màn hình đó đang tự ẩn. Thao tác dùng FlashWindowEx, chạy một lần kể cả khi Hiện nhanh theo chuột tắt và giữ nguyên tiêu điểm hiện tại. Windows quyết định thời gian hiển thị dấu hiệu. Ứng dụng xóa dấu khi mở lại cửa sổ hoặc thoát. Thu về khay vẫn ẩn cửa sổ. [FlashWindowEx và dấu hiệu trên Taskbar](https://learn.microsoft.com/en-us/windows/win32/api/winuser/ns-winuser-flashwinfo)

`SHAppBarMessage` cung cấp trạng thái tự ẩn. Tập lệnh AppBar công khai không có tham số điều chỉnh độ trễ kích hoạt hay tốc độ trượt của taskbar Windows. Kiểm chứng phương án theo bản dựng trước khi chọn kỹ thuật triển khai. Nếu phải tích hợp với Explorer, tách phần này khỏi luồng đổi cài đặt và dùng vòng lặp chờ sự kiện. Kiểm tra sớm khả năng ký và hoạt động với Smart App Control đang bật. [Win32 AppBar](https://learn.microsoft.com/en-us/windows/win32/shell/abm-setstate) · [Tham khảo điều chỉnh hoạt ảnh](https://github.com/ramensoftware/windhawk-mods/blob/main/mods/taskbar-auto-hide-speed.wh.cpp) · [Tham khảo độ trễ khi hiện](https://github.com/Bo0ii/windhawk-mods/blob/main/taskbar-autohide-instant-show/taskbar-autohide-instant-show.wh.cpp)

### Đo độ phản hồi

Chọn KDE Plasma 6 làm mốc so sánh và ghi phiên bản Plasma, chế độ tự ẩn, cài đặt hoạt ảnh cùng tần số màn hình. So sánh ba cấu hình trên cùng phần cứng, màn hình và chuột: KDE Plasma tự ẩn, Windows tự ẩn mặc định và Windows bật **Hiện nhanh**. Đo ít nhất 30 lượt mỗi cấu hình sau khi taskbar đã ẩn ổn định.

| Phép đo | Mốc bắt đầu và kết thúc |
|---|---|
| Phản hồi đầu tiên | Từ lúc con trỏ chạm cạnh kích hoạt đến khung hình đầu tiên có chuyển động taskbar. |
| Sẵn sàng thao tác | Từ cùng thời điểm chạm cạnh đến khi taskbar hiện đầy đủ và nút thử nhận được cú bấm. |

Đề xuất lấy phân vị 95 (p95) cho cả hai phép đo. Mỗi số đo của chế độ **Hiện nhanh** nên tương đương hoặc nhanh hơn KDE Plasma, với sai số tối đa một chu kỳ làm tươi của màn hình. Chốt ngưỡng từ dữ liệu bản thử trước khi nghiệm thu. Thử thêm hai màn hình, DPI khác nhau, rê vào rồi rời cạnh nhanh, Snap và ứng dụng toàn màn hình để phát hiện hiện nhầm, nhấp nháy và ảnh hưởng vùng làm việc. [Bộ ca TB-13 đến TB-21](./kiem-thu-qa-ba.md#taskbar-và-hiệu-ứng-hệ-thống)

## RAM, CPU và dung lượng

Các con số dưới đây là mốc đề xuất cho bản đầu x64. Đo trên bản thử chạy đủ luồng trước khi chốt ngưỡng nghiệm thu, ghi lại cả dữ liệu thô và cấu hình máy.

### RAM

Dùng điều khiển Win32 và giữ một tiến trình chính cho mỗi phiên Windows. Tạo cửa sổ cấu hình khi người dùng mở. Khi thu về khay, giữ biểu tượng và trạng thái cần để khôi phục, đồng thời giải phóng tài nguyên giao diện có thể dựng lại. Chỉ khởi tạo phần tích hợp Explorer khi bật preset trên bản dựng đã xác nhận. Khi tắt preset, gỡ đăng ký sự kiện và giải phóng tài nguyên mà phần tích hợp quản lý.

Mốc tham chiếu khi ở khay với **Hiện nhanh** tắt là **tối đa 15 MiB RAM riêng đang cư trú** và **25 MiB bộ nhớ riêng đã cam kết** của các tiến trình ứng dụng. Đo riêng tác động của **Hiện nhanh** ở ca TB-17. Đọc `PrivateWorkingSetSize` để đo RAM riêng đang cư trú và `PrivateUsage` để đo bộ nhớ riêng đã cam kết. [Bộ đếm bộ nhớ tiến trình Win32](https://learn.microsoft.com/en-us/windows/win32/api/psapi/ns-psapi-process_memory_counters_ex2)

Tiến trình kết xuất hình nền động được đo riêng và **không có mốc đặt trước**. Ngân sách của nó được chốt từ số đo của bản thử, vì nó phụ thuộc vào định dạng nội dung, độ phân giải và GPU. Hai điều kiện bắt buộc thay cho một con số: khi tạm dừng, tiến trình trả RAM và tài nguyên GPU về gần mức vừa khởi động, và khi hình nền động tắt, tiến trình không còn tồn tại. Mốc ở khay phía trên áp dụng cho tiến trình khay khi hình nền động tắt.

### CPU khi chạy nền

Dùng vòng lặp thông điệp Win32 chờ bằng `GetMessageW`. Đọc trạng thái khi người dùng mở cửa sổ hoặc khi có thông báo liên quan. Gỡ đăng ký theo dõi khi tính năng không còn hoạt động. Mốc tham chiếu cho tiến trình ứng dụng ở khay với **Hiện nhanh** tắt là **tối đa 0,5% của một bộ xử lý logic** trong 5 phút chờ, tính bằng chênh lệch thời gian CPU user và kernel chia cho thời gian thực. Ghi thêm số liệu khi bật từng tính năng và dùng WPR/WPA để truy nguyên nếu có hoạt động lặp khi đang chờ. Với hình nền động, đo CPU, GPU và mức tiêu thụ pin ở ba trạng thái phát, tạm dừng và tắt, theo PF-07 và PF-08. [Vòng lặp Win32](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getmessage) · [Đo thời gian CPU](https://learn.microsoft.com/en-us/windows/win32/api/processthreadsapi/nf-processthreadsapi-getprocesstimes) · [Phân tích CPU bằng WPR/WPA](https://learn.microsoft.com/en-us/windows-hardware/test/wpt/cpu-analysis)

### Dung lượng bộ cài

Chỉ bật tính năng Cargo cần dùng trong thư viện Win32 và đóng gói tài nguyên cần cho giao diện. Mốc tham chiếu là **tối đa 10 MiB cho bộ cài đã ký** và **20 MiB cho tệp do app cài trên máy sạch**, gồm EXE, DLL, tài nguyên và runtime phân phối kèm nếu có. Dữ liệu người dùng được ghi nhận riêng và log chẩn đoán có giới hạn.

Đo cấu hình release chuẩn trước. So sánh với `opt-level = "s"` hoặc `"z"` và Thin LTO trên cùng mã nguồn. Chọn cấu hình theo dung lượng thực và kết quả hồi quy vì tối ưu kích thước của Cargo có thể cho tệp lớn hơn. Lưu PDB khớp bản phát hành riêng để phân tích crash. Hoàn tất các thay đổi vào tệp thực thi trước khi ký Authenticode. [Cargo release profiles](https://doc.rust-lang.org/cargo/reference/profiles.html) · [Tính năng Windows bindings](https://microsoft.github.io/windows-rs/features/) · [PDB cho release](https://learn.microsoft.com/en-us/visualstudio/debugger/how-to-set-debug-and-release-configurations)

Ngày 24/12/2026, tổng EXE và DLL là 1.674.752 byte ở Release chuẩn và 1.447.424 byte với `opt-level=s`, Thin LTO và một codegen unit. Giữ Release chuẩn đến khi bản nhỏ hơn qua hồi quy. DLL XAML được nạp động, dùng `/NOIMPLIB` riêng cho cdylib để giữ hai hàm COM trong DLL và tránh sinh thư viện nhập thừa. Cần kiểm tra LNK4104 trên link.exe. [Đo tài nguyên và phạm vi kiểm thử](../benchmarks/2026-12-24-taskbar-resources.md)

## Các bước triển khai và nghiệm thu

Phần taskbar của bản đầu được chia thành các giai đoạn nhỏ kèm prompt dùng được ngay ở [kế hoạch prompt theo từng giai đoạn](./prompt-theo-giai-doan.md). Các ca cần máy ảo có snapshot và phần phủ bản 25H2 dùng [prompt kiểm thử trên máy ảo](./prompt-kiem-thu-may-ao.md). Phần phản hồi khi rê chuột và tooltip dùng [kế hoạch prompt cho hover và tooltip](./prompt-hover-giao-dien.md). Thứ tự chạy và nghiệm thu từng chức năng đang có ở [kế hoạch chạy tuần tự](./ke-hoach-chay-tung-chuc-nang.md).

### 1. Kiểm chứng chế độ Hiện nhanh

Thử chế độ **Hiện nhanh** trên ít nhất một bản dựng 26H2 x64. Đo hai mốc phản hồi và kiểm tra khôi phục trước khi chọn cách tích hợp. Nếu kết quả đạt trên một phiên bản, tiếp tục kiểm chứng phiên bản còn lại trước khi công bố hỗ trợ cả hai. Xác nhận khả năng ký và thử với Smart App Control trên ứng viên đầu tiên có chữ ký đáng tin cậy.

**Nghiệm thu Taskbar.** Có số đo đối chứng với KDE Plasma cho cả hai mốc, kết quả trên từng bản dựng công bố Hiện nhanh và bằng chứng khôi phục về cơ chế Windows. Ghi bản dựng cụ thể, cấu hình màn hình và điều kiện thử.

Đã tạo [prototype Hiện nhanh](../prototype-taskbar.md) và đo 25 lượt bằng chuột thật trên Windows 11 26H2 x64, gồm Windows mặc định, Hiện nhanh và sau khi tắt. Đã kiểm tra trạng thái tự ẩn sau thử nghiệm. Nghiệm thu vẫn chờ hai mốc khung hình và nhận thao tác trên các máy mục tiêu, đối chứng KDE Plasma và ứng viên ký số.

### 2. Xây dựng phần Taskbar bằng Win32

Dùng `SHAppBarMessage` để đọc và đổi tự ẩn. Trang Taskbar cho chỉnh theo tài khoản hiện tại gồm căn nút `TaskbarAl`, gộp nút `TaskbarGlomLevel` và `MMTaskbarGlomLevel` độc lập, kiểu hiển thị Search `SearchboxTaskbarMode`, hiện Widgets `TaskbarDa` và hiện nút Task View `ShowTaskViewButton`. **Hiệu ứng trong suốt** áp dụng cho các bề mặt Windows. Adapter giới hạn các mục mới ở nhóm build 26200 và 26300 có Taskbar sẵn sàng, kiểm tra chính sách Search, Widgets và Task View, và kiểm tra Web Experience Pack của tài khoản trước khi cho chỉnh Widgets. Các mục Registry dùng chung một hàm gửi thông báo thay đổi trên luồng công việc, rồi đọc lại giá trị. Việc đối chiếu thay đổi nhìn thấy trong Taskbar và Settings thuộc ca nghiệm thu trên Windows thật. [Win32 Taskbar](https://learn.microsoft.com/en-us/windows/win32/shell/taskbar) · [Chính sách Taskbar](https://learn.microsoft.com/en-us/windows/configuration/taskbar/policy-settings)

**Nghiệm thu.** Trên Windows 11 26H2 x64, kiểm tra hai chiều bật và tắt, đọc lại giá trị và đối chiếu với giao diện Windows. Xác nhận **Hiện nhanh** đạt các mốc phản hồi trên bản dựng đã kiểm thử và quay lại tự ẩn của Windows khi tắt. Kiểm tra các thành phần thay đổi trực tiếp trên taskbar và đối chiếu với Settings. Chạy TS-01 đến TS-10 cho năm tùy chọn Taskbar, trong đó TS-01, TS-02 và TS-07 phải đạt trên 26H2. Chỉ lặp các ca liên quan trên 25H2 khi có khác biệt đáng kể.

### 3. Hoàn thiện áp dụng và khôi phục

Các ô có mũi tên xuống trên trang Taskbar mở danh sách Win32 góc vuông, cùng bảng màu Sáng/Tối với cửa sổ chính và đánh dấu giá trị đang hiển thị. Taskbar, Hình nền và Con trỏ chuột dùng chung kiểu danh sách này. Người dùng chọn bằng chuột hoặc phím mũi tên và Enter, bấm Esc hoặc bấm ra ngoài để đóng. Nếu giá trị Taskbar gốc là **Mặc định Windows** hoặc nằm ngoài danh sách, có thể chọn lại giá trị đó để bỏ thay đổi đang chờ. Bấm **Áp dụng** để ghi các giá trị đã chọn. [Bằng chứng Taskbar trên 26H2](./kiem-thu-qa-ba.md#đối-chiếu-taskbar-ngày-11122026)

Ứng dụng ghi các giá trị người dùng đã chọn. Mốc trong LocalAppData được lưu trước lần ghi đầu tiên và giữ qua các lần áp dụng và mở lại. Định dạng `CWT2` phân biệt trạng thái thiếu giá trị, công tắc và DWORD, đồng thời đọc được mốc `CWT1` cũ. Khi người dùng chủ động thay một DWORD ngoài miền, mốc giữ nguyên giá trị đó để khôi phục. Khôi phục trạng thái chưa thiết lập xóa giá trị Registry ứng dụng đã tạo. Nếu đọc lại sai, bị gián đoạn hoặc gặp xung đột, ứng dụng giữ dữ liệu cần cho lần khôi phục sau.

Khi khôi phục, từng mục xung đột có hộp thoại ghi giá trị Windows đang hiển thị và mốc gốc. Mặc định chọn **Không** để giữ giá trị Windows và mốc. Nếu chọn **Có**, luồng thực thi đối chiếu lại cả bản ghi và giá trị Windows trước khi ghi. Gặp thay đổi mới, dừng riêng mục đó và yêu cầu xem lại. Khi **Áp dụng**, giữ nguyên cơ chế chặn xung đột.

Áp dụng và khôi phục chạy trên luồng công việc khởi tạo khi cần. Trong lúc xử lý, cửa sổ vẫn nhận thao tác điều hướng và chỉ chạy một giao dịch Taskbar tại một thời điểm. Lỗi của từng mục hiển thị trong trang tương ứng. Yêu cầu thoát được xử lý sau khi giao dịch trả kết quả.

Lưu trạng thái ban đầu theo từng cài đặt trước khi sửa. Với thay đổi tồn tại sau khi thoát, ghi trạng thái khôi phục trước khi áp dụng để xử lý được trường hợp ứng dụng bị đóng giữa chừng. Nếu thao tác dừng ở giữa, hoàn tác những gì ứng dụng đã áp dụng được hoặc giữ lại thông tin để thử khôi phục. Khi phát hiện người dùng đã đổi cùng cài đặt từ Windows sau đó, báo xung đột trước khi ghi đè.

### Mốc khôi phục trước mọi thay đổi

Mọi thao tác thay đổi hệ thống bị chặn lại nếu mốc khôi phục chưa ghi xong. Thứ tự bắt buộc là đọc trạng thái hiện tại, ghi mốc xuống đĩa, đọc lại mốc vừa ghi, rồi mới thực hiện thay đổi đầu tiên. Ghi hoặc đọc lại mốc thất bại thì không thay đổi gì và giao diện nêu lý do, theo ca RV-06 và RV-15.

Nội dung mốc theo từng loại thay đổi:

- **Cài đặt Registry và AppBar.** Giá trị gốc của từng mục trong tệp mốc ở LocalAppData, gồm cả trạng thái chưa thiết lập. Đối chiếu lại từng bản ghi dưới khóa khi khôi phục. Nếu một mục mới xuất hiện hoặc mốc đã đổi trong lúc chờ xác nhận mục khác, bỏ qua mục đó, báo kiểm tra lại và tiếp tục những mục độc lập. Nếu đọc lại thất bại, bỏ danh sách cũ khỏi giao diện, báo lỗi đọc mốc và cho phép kiểm tra lại. Tệp trên đĩa vẫn được giữ nguyên.
- **Tự ẩn tạm thời.** Dùng chung khóa Taskbar nhưng lưu riêng `taskbar-adaptive-v1.bin`. Không bật quy tắc mới khi mốc chính hỏng, tự ẩn còn thao tác dở hoặc mốc tạm chưa xử lý. Nếu mốc chính hỏng, vẫn cho khôi phục riêng tự ẩn từ mốc tạm hợp lệ. Từ chối mốc tạm chứa mục khác hoặc chuyển trạng thái không thể do quy tắc tạo ra. Khi Windows vốn tự ẩn, không tạo mốc mới để tắt tự ẩn lúc thoát.
- **Hiện nhanh và Alt+Tab trên giao diện desktop.** Trước khi đăng ký Raw Input hoặc WinEvent, lưu và xác minh riêng `taskbar-fast-v1.txt` và `taskbar-alt-tab-v1.txt` (CWS1). Giữ khóa từng mục đến khi dừng. Đăng ký kết thúc cùng tiến trình. Phiên mới bắt đầu với hai công tắc tắt kể cả khi còn mốc cũ.
- **Nền và bố cục XAML.** Trước khi kết nối Explorer, lưu và xác minh `taskbar-xaml-v1.txt` (CWX1) gồm PID và thời điểm tạo Explorer, bản dựng Windows, phiên bản ứng dụng, giá trị nền và bố cục ban đầu của yêu cầu cùng cách khôi phục. Các thuộc tính gốc vẫn nằm trên luồng XAML. Không lưu tên ứng dụng. Thoát bình thường chờ kết quả, lỗi khôi phục cho phép thử lại. Nếu còn mốc chưa xác nhận trên cùng tiến trình Explorer, chặn phiên mới và hướng dẫn khởi động lại Explorer. Chỉ người dùng chủ động bật lại sau khi Explorer đổi mới tạo phiên khác.

Đọc đủ các trường CWX1 trước khi quyết định Explorer đã đổi. Thời điểm tạo bị cắt dở vẫn có thể là một số hợp lệ. Nếu tệp thiếu trường, sai định dạng hoặc chứa bố cục không hợp lệ, giữ tệp và chặn kết nối mới.

Mỗi tính năng trên giữ thêm một handle khóa trong phiên. Không thêm crate, luồng hoặc chu kỳ thăm dò. Ghi mốc khi bắt đầu phiên, không ghi theo chuyển động chuột hay từng bước kéo thanh trượt. Kiểm tra RV-05, RV-06, RV-15, RV-16, TB-20, TB-23, TA-03, PF-01 đến PF-06.

**Nghiệm thu.** Thử áp dụng hai cấu hình Taskbar liên tiếp, đóng đột ngột giữa chừng, mở lại rồi khôi phục, đổi cài đặt từ Windows và gỡ cài đặt khi còn thay đổi Taskbar. Khôi phục trả đúng giá trị cũ cho các mục ứng dụng đã đổi. Khi khôi phục một mục thất bại, giao diện nêu rõ mục đó và cho phép thử lại.

### 4. Hoàn thiện cửa sổ native và chế độ chạy nền

Bản x64 MSVC nhúng manifest Win32 với Common Controls v6, Per-Monitor V2, `longPathAware` và mức chạy theo tài khoản hiện tại. Tài nguyên PE chứa phiên bản từ Cargo và biểu tượng ứng dụng dùng cho cửa sổ và khay. Bước build dùng `rc.exe` của Windows SDK. Kiểm tra tài nguyên nhúng khi build và đối chiếu giao diện theo UI-08, UI-09 và DT-10.

Thanh bên mở 6 mục điều hướng nhóm gọn cùng ô **Tìm cài đặt (Ctrl+K)** theo [thiết kế lại Cài đặt · Material 3 (Win11 + PowerToys UX)](https://www.figma.com/design/f2YdZuXl84Rxt7ujsdbd93/CustomizeWindows-%C2%B7-Desktop-Suite?node-id=161-1076). Cửa sổ chuẩn có kích thước 1200 × 680 DIP, thanh bên toàn chiều cao rộng 252 DIP khi mở (64 DIP khi thu gọn thành dải biểu tượng), thanh tiêu đề cao 44 DIP (`surfaceContainerLowest`, chỉ kéo cửa sổ từ vùng nội dung bên phải thanh bên) và chân cửa sổ cao 54 DIP (`surfaceContainerLow`). Nút **Phóng to** trả `HTTRANSPARENT` để thanh tiêu đề tự nhận `HTMAXBUTTON`, nên rê chuột lên nút mở được bảng **Snap Layouts** của Windows 11; thanh tiêu đề giữ luôn phần hover, con trỏ bàn tay và cú bấm của nút đó. Vì cả giao diện là một bố cục 1200 × 680 DIP co giãn đồng nhất, cửa sổ không thu nhỏ quá kích thước đó (trừ khi vùng làm việc của màn hình nhỏ hơn) để chữ 11 DIP không tụt xuống dưới 11 px, thông báo kết quả nhiều dòng được xuống dòng trong vùng ba dòng thay vì cắt bằng dấu ba chấm, và biểu tượng 36 px được lấy trung bình theo ô trước khi vẽ vào ô nhỏ hơn. Hiện nhanh và Hiện sau Alt+Tab nằm trong nhóm **Hiện nhanh, Alt+Tab & nút Taskbar** cùng Search, đồng hồ, Widgets và Task View. Ctrl+K mở đúng nhóm này. Hai công tắc chỉ khả dụng trên Windows 11 26H2 x64 26300.9974. Bản khác hiển thị lý do khóa. Khi tự ẩn ngừng, khôi phục hoặc kết thúc phiên, gỡ đăng ký chuột và theo dõi Alt+Tab. Khi xử lý sự kiện chuyển cửa sổ, kiểm tra lại tiêu điểm trước khi yêu cầu hiện thanh tác vụ. Trang **Trang chủ** gồm thẻ mở đầu, 4 công tắc bật nhanh và 3 lối tắt. Trang **Khôi phục an toàn** được đưa ra trực tiếp trên thanh bên kèm huy hiệu đếm số mốc, bộ lọc đa mô-đun và bảng 4 cột. Bảng tự co chiều cao dòng từ 44 xuống 34 DIP. Nếu vẫn thiếu chỗ, hàng cuối hiển thị phạm vi mốc, số trang và hai nút **Trang trước**, **Trang sau**. Đổi bộ lọc đưa về trang đầu. Khi số mốc giảm, trang hiện tại được giới hạn theo số trang mới. Nút **Mở thư mục mốc** nằm cạnh bộ lọc để không che trạng thái. Thẻ ghi chú CWT2 nhường chỗ cho bảng dài. Phân trang chỉ thay đổi cách xem, lệnh khôi phục vẫn xử lý toàn bộ mốc của mô-đun đã chọn bằng nút khôi phục tương ứng. Trang **Cài đặt ứng dụng** gộp lựa chọn chủ đề (**Theo hệ thống** / **Sáng** / **Tối**), thanh **Độ mờ cửa sổ** (20–100%), hành vi nút đóng (**Thu về khay** / **Thoát hẳn** lưu trong `appearance-v1.bin` tương thích ngược) và thẻ đo RAM tiến trình trực tiếp (`K32GetProcessMemoryInfo`). Phím tắt **Ctrl+K** (hoặc nút tìm kiếm) mở bảng tìm kiếm cài đặt tức thì hỗ trợ tiếng Việt có dấu và không dấu cùng điều hướng bàn phím (`↑`/`↓`/`Enter`/`Esc`). Hình khối và màu bám hệ thống Windows 11 thay cho bảng Material: nút, ô chọn và ô nhập bo 4 DIP, thẻ và khối mở rộng bo 8 DIP (`fluent_radius` chuẩn hóa mọi lời gọi vẽ, giữ dạng viên thuốc cho công tắc, huy hiệu và chip lọc), còn bảng màu sáng/tối dùng đúng token Fluent của WinUI 3 (`SolidBackgroundFill*`, `CardBackgroundFillColorDefault`, `ControlStrokeColorDefault`, `TextFillColor*`, `SystemFillColor*`) còn màu nhấn bám theo accent của người dùng: ramp `AccentPalette` của shell được đọc qua tầng registry sẵn có và cache theo luồng vẽ, lấy `Light2` cho nền tối và `Dark1` cho nền sáng đúng cách WinUI ghép, trả về `#4CC2FF` / `#0067C0` khi Windows chưa có giá trị. Cache được bỏ và mọi điều khiển vẽ lại khi Windows báo `WM_SETTINGCHANGE`, `WM_SYSCOLORCHANGE`, `WM_THEMECHANGED` hoặc `WM_DWMCOLORIZATIONCOLORCHANGED`. Cửa sổ dùng vẽ hai bộ đệm (`BitBlt` + `WM_ERASEBKGND`), theo dõi hover (`TrackMouseEvent`) và con trỏ bàn tay (`IDC_HAND`) cho nút đang bật. Tệp thực thi dùng Windows GUI subsystem, thay thế 18 biểu tượng cũ (~90 KB) bằng 33 biểu tượng vector M3 v2 (~161 KB, bản release x64 đạt ~1,90 MiB), giữ nguyên bộ phụ thuộc Cargo (`--locked`) và không thêm vòng lặp thăm dò. Đo lại CPU, RAM và kích thước bản dựng theo PF-01, PF-02 và PF-06 trước phát hành.

Thanh bên bám thiết kế Material 3 v2 với chiều rộng 252 DIP khi mở và 64 DIP khi thu gọn. Chiều rộng quy đổi theo DPI của màn hình chứa cửa sổ khi kéo giãn hoặc chuyển màn hình. Nhấn vùng nhận diện ứng dụng ở đỉnh thanh bên để thu gọn hoặc mở rộng; ở chế độ thu gọn 64 DIP, dải biểu tượng của ô tìm kiếm và 6 mục điều hướng vẫn hiển thị, bấm được và có phản hồi hover/chọn. Thanh bên dùng bảng màu Windows 11 sáng/tối theo chủ đề ứng dụng và tự chuyển sang màu hệ thống trong chế độ tương phản cao.

Thanh bên gồm Trang chủ, Taskbar, Quản lý cửa sổ, Hồ sơ cá nhân, Khôi phục và Cài đặt. Menu Start, Hình nền (tĩnh và động, gồm crate `wallpaper-renderer`), Chủ đề Windows (gồm gói `.theme`), Biểu tượng, Con trỏ chuột và Widget desktop (gồm Đồng hồ desktop và Chế độ Desktop AppBar) đã được gỡ hoàn toàn khỏi thanh bên, tìm kiếm `Ctrl+K` và xóa toàn bộ tệp mã nguồn cùng tài nguyên không còn dùng. Kiểm tra điều hướng theo BA-04.

Nhóm chọn chủ đề và hành vi nút đóng trong trang Cài đặt dùng nền bo tròn theo Figma. Nhóm căn nút Taskbar, ô chọn và tab lọc Khôi phục giữ nền và viền tiêu điểm góc vuông. Màu chọn, rê chuột và tiêu điểm bàn phím tiếp tục theo bảng màu của từng cửa sổ. Kiểm tra ở nhiều DPI theo UI-08.

Công tắc dùng thanh bo tròn 42 × 22 DIP và núm tròn cùng kích thước ở hai trạng thái. Núm nằm bên trái khi tắt và bên phải khi bật. Màu bật theo màu nhấn của Windows, còn cạnh thanh và núm được khử răng cưa theo DPI khi vẽ. Vùng bấm vẫn là cả hàng. Công tắc dùng bộ đệm ảnh nhỏ trong lúc vẽ, không thêm phụ thuộc hoặc công việc chạy nền. Kiểm tra theo UI-14.

Cửa sổ dùng GDI, điều khiển Win32 và tài nguyên Figma nhúng cục bộ. Alpha toàn cửa sổ dùng bộ đệm kết xuất của Windows. Thanh bên dùng lại các nút Win32, thêm biểu tượng mở rộng 5.192 byte và binding DWM trong crate Win32 hiện có. Màu thanh bên được lưu trong bộ nhớ và chỉ cần đọc lại theo sự kiện giao diện. Bản cập nhật trước đó bỏ tài nguyên xem trước preset khỏi tệp thực thi và đăng ký Raw Input theo sự kiện chỉ khi Hiện nhanh bật. Đo RAM, CPU và dung lượng theo PF-01, PF-02, PF-04 và PF-06, cùng hồi quy khi bật Hiện nhanh theo TB-17.

Một mutex theo phiên Windows giữ một cửa sổ desktop khi người dùng mở nhiều lần cùng lúc. Kéo cạnh hoặc góc để đổi kích thước trong giới hạn của màn hình. Các nút tiêu đề và thanh thao tác bám theo biên cửa sổ. Khi đổi Opacity, Windows cập nhật alpha của toàn cửa sổ và ứng dụng chỉ vẽ lại vùng thanh trượt. Giao diện dùng cùng crate Win32, thêm binding bảo mật cho mutex và vẫn chờ sự kiện khi rảnh. Kiểm tra lại chi phí mở cửa sổ theo PF-01 và dung lượng theo PF-06.

Cửa sổ chính hiển thị trạng thái và lựa chọn preset theo từng trang. Trang **Taskbar** có nút **Áp dụng** và **Khôi phục** riêng. Dùng biểu tượng khay hệ thống để mở lại hoặc thoát ứng dụng. Ứng dụng chờ sự kiện Win32 khi không có việc và đăng ký lại biểu tượng khay khi Windows tạo lại taskbar. Sau mỗi lần đăng ký, ứng dụng yêu cầu giao thức thông báo phiên bản 4 để nhận thao tác mở bằng bàn phím và đặt menu cạnh biểu tượng. Nếu Windows báo tạo lại taskbar trong lúc một menu đang xử lý, cửa sổ xử lý thông báo ngay sau khi menu đóng. [Win32 Taskbar và khay hệ thống](https://learn.microsoft.com/en-us/windows/win32/shell/taskbar)

**Nghiệm thu.** Người dùng mở lại ứng dụng từ khay, thao tác bằng bàn phím, biết vì sao một tùy chọn Taskbar không bật được và thoát được từ menu. Kiểm tra biểu tượng khay sau khi Explorer khởi động lại. Đo RAM và CPU theo các ca PF phù hợp với tùy chọn đang hỗ trợ.

### 5. Nghiệm thu QA và BA trước đóng gói

BA kiểm tra sự phù hợp của luồng sử dụng và hành vi đã chốt. QA chạy bộ ca theo ma trận Windows, ghi bằng chứng trước và sau, kiểm tra lỗi giữa chừng và chạy hồi quy trên cùng bản build ứng viên. Bộ ca chi tiết gồm 16 ca nghiệp vụ và các ca kỹ thuật theo từng tính năng, gồm hiện nhanh, Alt+Tab, Taskbar cơ bản và nâng cao, hình nền, biểu tượng, chủ đề, tài nguyên và dung lượng. Các ca của mô-đun chưa triển khai được ghi **Không áp dụng** kèm lý do. [Bộ kiểm thử QA và BA trước đóng gói](./kiem-thu-qa-ba.md)

**Nghiệm thu.** Tất cả ca bắt buộc áp dụng cho bản phát hành phải đạt. Dừng đóng gói nếu còn lỗi ở chức năng bắt buộc, ứng dụng thay đổi sai phạm vi, Taskbar hoặc Explorer bị gián đoạn, hoặc khôi phục thất bại. Mỗi lỗi đã sửa có bằng chứng kiểm thử lại. Chuyển đúng bản build QA/BA đã xác nhận sang bước đóng gói.

### 6. Đóng gói và kiểm tra chữ ký

Tạo bộ cài Win32 x64 tải trực tiếp. Chọn nhà cung cấp sau khi xác định danh tính nhà phát hành. Áp dụng chữ ký Authenticode và dấu thời gian cho bộ cài và các thành phần thực thi phân phối. Xác minh chữ ký bằng SignTool và giữ danh sách bản dựng Windows hỗ trợ từng tùy chọn Taskbar. [Ký cho Smart App Control](https://learn.microsoft.com/en-us/windows/apps/develop/smart-app-control/code-signing-for-smart-app-control) · [Tài liệu SignTool](https://learn.microsoft.com/en-us/windows/win32/seccrypto/signtool)

**Nghiệm thu.** Cài đặt và gỡ cài đặt qua luồng Windows. Xác minh chữ ký và dấu thời gian của đúng bộ cài và các tệp sẽ phát hành. Ghi dung lượng bộ cài đã ký và dung lượng các tệp được cài trên máy sạch. Gói phát hành chờ đến khi có phương án ký đáng tin cậy.

### 7. Kiểm thử Smart App Control và quyết định phát hành

Dùng đúng gói tải xuống trên Windows 11 26H2 x64 với **Smart App Control ở trạng thái On**. Từ một tài khoản người dùng thông thường, đi qua cài đặt, mở ứng dụng, bật và tắt tự ẩn, **Hiện nhanh** và hiệu ứng trong suốt, đổi tùy chọn Taskbar, khôi phục, thoát và gỡ cài đặt. Xác nhận lại độ phản hồi của taskbar từ bộ cài đã ký trên bản dựng công bố. Kiểm tra chế độ mặc định khi bản dựng chưa hỗ trợ từng tùy chỉnh và đọc nhật ký Code Integrity nếu thành phần nào bị chặn. [Quy trình kiểm thử Smart App Control của Microsoft](https://learn.microsoft.com/en-us/windows/apps/develop/smart-app-control/test-your-app-with-smart-app-control)

**Nghiệm thu.** Gói cài đã ký vượt qua toàn bộ luồng trên với Smart App Control đang bật. Taskbar đạt trên 26H2 và các ca bổ sung theo ma trận QA. Khi một trong các điều kiện này chưa đạt, giữ gói ở giai đoạn kiểm thử.

## Mở rộng tùy biến Taskbar

Các tùy chọn dưới đây là đề xuất bổ sung, chưa thuộc phạm vi bản đầu trừ khi được nêu rõ. Mô hình giao dịch hiện có đã đủ cho phần lớn mục: `Value::Missing` thể hiện đúng trạng thái khóa chưa tồn tại, tức là Windows đang dùng giá trị mặc định. Trên máy thử Windows 11 26H2 x64 bản dựng 26300, `TaskbarAl`, `TaskbarDa`, `TaskbarGlomLevel`, `MMTaskbarEnabled`, `MMTaskbarMode` và `ShowSecondsInSystemClock` chưa có giá trị, trong khi `ShowTaskViewButton`, `TaskbarAnimations`, `DisablePreviewDesktop`, `TaskbarEndTask` và `SearchboxTaskbarMode` đã được ghi.

`Records` lấy số mục từ `Setting::ALL.len()`. Các mục Registry đã triển khai dùng chung cơ chế gửi thông báo thay đổi cho Explorer và lưu mốc theo từng mục.

Nguyên tắc nhận diện: với mọi tùy chọn, ghi rồi đọc lại trạng thái thực tế và đối chiếu giao diện Windows. Không coi giá trị đã ghi trong Registry là bằng chứng tính năng còn hoạt động, vì Microsoft đã vô hiệu hóa một số khóa giữa các bản dựng.

Mọi tùy chọn trong phần này chỉ được ghi sau khi mốc khôi phục đã lưu xong, theo [mốc khôi phục trước mọi thay đổi](#mốc-khôi-phục-trước-mọi-thay-đổi).

### Nhóm bool theo tài khoản

Các khóa sau nằm trong `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced`, dùng cùng luồng đọc, ghi, xác minh và khôi phục như **Hiệu ứng trong suốt của Windows**.

| Tùy chọn | Khóa | Ghi chú |
|---|---|---|
| Hiện nút Task View | `ShowTaskViewButton` | Đã có giá trị trên máy thử, phù hợp làm mục kiểm chứng đầu tiên. |
| Hiện Widgets | `TaskbarDa` | Có thể bật hoặc tắt riêng. |
| Hiện nút Chat hoặc Copilot | `TaskbarMn` | Tên và sự tồn tại của nút đổi theo bản dựng, cần nhận diện trước khi hiện tùy chọn. |
| Giây trên đồng hồ khay | `ShowSecondsInSystemClock` | Làm tăng hoạt động của Explorer khi chờ, đo theo PF-02. |
| Nút Show desktop ở góc | `TaskbarSd` | |
| Hoạt ảnh taskbar | `TaskbarAnimations` | Ảnh hưởng trực tiếp cảm giác của **Hiện nhanh**, đo cùng hai mốc phản hồi. |
| Badge số thông báo | `TaskbarBadges` | |
| Taskbar trên mọi màn hình | `MMTaskbarEnabled` | Điều kiện cho các mục đa màn hình bên dưới. |
| Aero Peek xem desktop | `DisablePreviewDesktop` | Nghĩa đảo so với nhãn hiển thị. |
| End task trong menu chuột phải | `TaskbarDeveloperSettings\TaskbarEndTask` | Nằm trong khóa con của `Advanced`. |

### Nhóm cần giá trị số

Thêm biến thể số vào `Value` là thay đổi mã đáng kể duy nhất của đề xuất này. Nó mở ra cả nhóm dưới đây.

- **Gộp nút cửa sổ.** `TaskbarGlomLevel` và `MMTaskbarGlomLevel` với ba mức luôn gộp, gộp khi thanh đầy và không gộp. Đây đúng là điểm khác nhau giữa **Gọn** và **Làm việc** đã nêu ở phạm vi.
- **Căn trái hoặc căn giữa.** `TaskbarAl` với hai giá trị. Tùy biến gần nhất với cảm giác panel của KDE Plasma.
- **Kiểu hiển thị Search.** `Search\SearchboxTaskbarMode` với bốn mức ẩn, biểu tượng, ô tìm kiếm và biểu tượng kèm nhãn.
- **Taskbar nào nhận nút cửa sổ.** `MMTaskbarMode` với ba mức, chỉ có nghĩa khi `MMTaskbarEnabled` đang bật.
- **Độ trễ hiện thumbnail.** `ExtendedUIHoverTime` tính bằng mili giây. Dùng đúng dụng cụ đo của **Hiện nhanh**.
- **Số mục trong jump list.** `JumpListItems_Maximum`.
- **Cỡ taskbar.** `TaskbarSi` với ba mức. Khóa này đã bị vô hiệu hóa trên nhiều bản dựng Windows 11, chỉ hiện tùy chọn khi đọc lại xác nhận thay đổi có hiệu lực.
- **Màu nhấn trên taskbar.** `Themes\Personalize\ColorPrevalence`, cùng đường dẫn với `EnableTransparency` đang dùng.

### Nhóm hành vi của ứng dụng

Hành vi chỉ theo dõi cửa sổ hoặc con trỏ dùng các đăng ký theo phiên. Hành vi đổi tự ẩn qua AppBar phải lưu và đọc lại mốc trước lần ghi đầu tiên. Mô-đun dùng lại hạ tầng Raw Input, AppBar và khóa giao dịch của Taskbar.

- **Ẩn khi cửa sổ phóng to.** Bước đầu của **Né cửa sổ** đã nêu ở mục ý tưởng KDE. Chỉ cần theo dõi sự kiện cửa sổ cộng `ABM_SETSTATE`, nên đề xuất làm trước các ý tưởng còn lại của nhóm đó.
- **Phím tắt bật tắt tự ẩn.** Một lần `RegisterHotKey`, hủy đăng ký khi tắt tùy chọn hoặc thoát.
- **Hiện nhanh theo từng màn hình.** Chỉ hiện taskbar trên màn hình đang có con trỏ thay vì mọi màn hình.
- **Ẩn ngay không trượt.** Mặt đối xứng của **Hiện nhanh**, dùng cùng hai mốc phản hồi và cùng bộ ca TB.
- **Giữ ẩn khi có ứng dụng toàn màn hình.** Giảm rủi ro hiện nhầm đã nêu ở phần đo độ phản hồi.
- **Lăn chuột trên taskbar để đổi âm lượng.** Cần hook chuột toàn cục, nên có rủi ro cho CPU khi chờ và cho kiểm thử Smart App Control. Chỉ xem xét sau khi có số đo ở ca PF-02 và kết quả bước 7.

### Không đề xuất đưa vào

- **Ghim và sắp xếp ứng dụng ghim.** Windows 11 giữ danh sách trong dữ liệu nhị phân của Start và chính sách, không có API công khai, nên khôi phục không bảo đảm.
- **Chọn biểu tượng khay nào hiện.** `HKCU\Control Panel\NotifyIconSettings` lưu theo GUID của từng ứng dụng, dễ khôi phục sai mục.
- **Panel nổi, vừa nội dung và đổi cạnh.** Giữ ở mục ý tưởng KDE dưới dạng nghiên cứu riêng.

### Năm mục đã vào bản đầu

Năm mục `TaskbarAl`, `TaskbarGlomLevel` cùng `MMTaskbarGlomLevel`, `SearchboxTaskbarMode`, `TaskbarDa` và `ShowTaskViewButton` đã thuộc phạm vi bản đầu. Chi tiết triển khai ở [bước 2](#2-xây-dựng-phần-taskbar-bằng-win32) và điều kiện nghiệm thu ở [bộ ca TS-01 đến TS-10](./kiem-thu-qa-ba.md#năm-tùy-chọn-taskbar-của-bản-đầu). Các mục còn lại trong ba nhóm trên vẫn là đề xuất cho bản sau.

## Các mô-đun personalize

Các mô-đun dưới đây là phạm vi sản phẩm sau giai đoạn 1. Mỗi mô-đun ghi rõ cơ chế dự kiến, giới hạn đã biết, nội dung mốc khôi phục và nhóm ca kiểm thử. Mọi thay đổi hệ thống trong các mô-đun này đều tuân theo [mốc khôi phục trước mọi thay đổi](#mốc-khôi-phục-trước-mọi-thay-đổi) và quy tắc đọc lại trạng thái thực tế sau khi ghi.

### Mô-đun A — Hình nền

#### Hình nền tĩnh

Dùng `IDesktopWallpaper` để đặt ảnh theo từng màn hình, chọn kiểu khớp ảnh, màu nền desktop và chế độ trình chiếu theo thư mục. Giao diện liệt kê màn hình theo thứ tự Windows báo và cho đặt ảnh khác nhau cho từng màn hình. Sau khi ghi qua COM, đọc lại ảnh, kiểu khớp và các cài đặt đã sửa. Khi COM không khả dụng, chỉ dùng `SystemParametersInfo(SPI_SETDESKWALLPAPER)` cho một ảnh dùng chung nếu có thể lưu đủ trạng thái để khôi phục và đọc lại ảnh đã đặt. [IDesktopWallpaper](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nn-shobjidl_core-idesktopwallpaper) · [SystemParametersInfo](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-systemparametersinfow)

Ứng dụng không sao chép ảnh của người dùng vào kho dữ liệu riêng. Mốc khôi phục ghi đường dẫn ảnh gốc theo ID màn hình, `WallpaperStyle` và `TileWallpaper`, màu nền desktop và trạng thái trình chiếu, gồm cả trường hợp giá trị chưa thiết lập. Khi ảnh gốc đã bị xóa khỏi đĩa lúc khôi phục, ứng dụng nêu rõ và để người dùng chọn tiếp thay vì đặt ảnh mặc định.

Trang **Hình nền**, mở từ Trang chủ hoặc **Ctrl+K**, hỗ trợ đặt ảnh chung hoặc theo từng màn hình, sáu kiểu khớp, màu nền và trình chiếu theo thư mục với chu kỳ và thứ tự ảnh. Kiểu Trải rộng dùng ảnh chung. Khi chuyển từ Trình chiếu sang Ảnh, chọn tất cả màn hình trước rồi áp ảnh riêng theo nhu cầu. Với Windows Spotlight, nền chưa nhận diện hoặc khi chuyển từ Nền màu sang nguồn ảnh, chọn chế độ Ảnh trong Windows Settings trước. Vẫn đổi được màu khi Windows đang dùng Nền màu. Tính năng xuất hiện trên Windows 11 x64 nhóm bản dựng 26200 và 26300.

Mốc `wallpaper.bin` trong LocalAppData có khóa riêng và được xác minh trước khi ghi cài đặt. Trước khi lưu mốc cho lần áp dụng mới, ứng dụng kiểm tra tệp ảnh cục bộ đọc được, đúng đầu tệp định dạng ảnh hỗ trợ, không nằm trên đường dẫn UNC hay ổ mạng (`DRIVE_REMOTE`) và không vượt quá giới hạn 259 ký tự của Windows/SPI; lỗi được báo ngay trên giao diện mà không ghi mốc dở dang. Nếu Windows đổi hình nền ngay giữa bước ghi mốc và bước ghi hệ thống, mốc được hoàn nguyên về trạng thái trước đó. Khôi phục ảnh riêng dùng ID màn hình và giữ các lần đổi ảnh bên ngoài trên màn hình khác. Khi Windows báo cấu hình màn hình khác trong thao tác, ứng dụng dừng và giữ mốc. Nếu mục cần khôi phục đã đổi ngoài ứng dụng hoặc lần ghi trước dở dang, ứng dụng hỏi xác nhận ngoài vùng mượn trạng thái giao diện trước khi ghi đè. Ô xem trước màu nền desktop vẽ đúng `COLORREF` gốc ở cả chế độ sáng và tối. Đường SPI được chọn khi COM không khả dụng và xác nhận được đúng một màn hình, chế độ Ảnh và đường dẫn BMP gốc ngoài bộ nhớ đệm (so khớp đường dẫn không phân biệt hoa thường và xử lý `ERROR_MORE_DATA`). Ứng dụng khôi phục theo cơ chế đã lưu trong mốc và bỏ qua mã không tồn tại khi xóa khóa bố cục vốn chưa thiết lập. Nhánh SPI giữ nguyên kiểu khớp và màu nền.

Trang **Hình nền** xem trước ảnh đọc được hoặc màu nền thực tế. Khi không có nội dung để hiển thị, ô báo **Chưa có bản xem trước**. Người dùng chọn ảnh từ máy, chọn thư mục trình chiếu hoặc mở hộp chọn màu qua **Màu đặc**.

Trang Hình nền chỉ mở COM trên luồng công việc khi cần đọc, áp dụng hoặc khôi phục. Thay đổi dùng thêm binding COM và hộp thoại Win32 từ crate hiện có. Luồng chính tiếp tục chờ sự kiện khi ứng dụng ở khay. Bản release x64 tăng từ 699.904 byte trên nhánh tích hợp UI lên 954.368 byte khi có trang Hình nền. Đo RAM, CPU và dung lượng gói ứng viên theo PF-01, PF-02 và PF-06.

**Nghiệm thu giai đoạn 2.** Đặt và khôi phục ảnh trên một và hai màn hình với hai mức DPI, qua cả sáu kiểu khớp ảnh, trên Windows 11 25H2 và 26H2 x64. Kiểm tra trạng thái trình chiếu, màn hình thay đổi khi đang áp dụng và đường dự phòng cho ảnh dùng chung. [BA-13, WP-01 đến WP-05 và WP-13](./kiem-thu-qa-ba.md#hình-nền-tĩnh-và-động)

#### Hình nền động

Hình nền động chạy trong **một tiến trình kết xuất riêng**. Hướng thử nghiệm là gắn cửa sổ kết xuất vào lớp `WorkerW` phía sau biểu tượng desktop, dùng thông điệp `0x052C` gửi tới `Progman` để yêu cầu Explorer tạo lớp này. Cấu trúc cửa sổ và khả năng gắn lại sau khi Explorer khởi động lại cần kiểm chứng theo bản dựng. Lively ghi nhận lỗi gắn cửa sổ trên 25H2 `26200.9711` dù video giải mã được. Khi gắn hoặc gắn lại thất bại, kết thúc tiến trình kết xuất và trả desktop về hình nền tĩnh đã lưu. [Báo cáo Lively](https://github.com/lively-community/lively/issues/3339)

Nguồn nội dung của bản đầu mô-đun là **video cục bộ** giải mã bằng Media Foundation và **chuỗi ảnh hoặc GIF**. Nội dung web, shader và nội dung tải từ mạng để giai đoạn sau, vì chúng thêm bề mặt bảo mật, thêm phụ thuộc runtime và làm tăng dung lượng gói. Ứng dụng không có cửa hàng nội dung và không tải nội dung của bên thứ ba.

Các quy tắc tạm dừng là bắt buộc, mỗi quy tắc là một tùy chọn riêng và một ca kiểm thử riêng: có cửa sổ toàn màn hình hoặc ứng dụng độc quyền đang chạy, phiên bị khóa hay đang dùng qua Remote Desktop, máy chạy pin hoặc đang bật tiết kiệm pin, và desktop không còn nhìn thấy được. Khi tạm dừng, tiến trình kết xuất giải phóng decoder và tài nguyên GPU chứ không chỉ ngừng vẽ. [Trạng thái nguồn điện](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-getsystempowerstatus) · [Thông báo phiên làm việc](https://learn.microsoft.com/en-us/windows/win32/termserv/wm-wtssession-change)

Mốc khôi phục ghi bản dựng Windows, phiên bản mô-đun, hình nền tĩnh trước đó và đường tắt hình nền động. Mô-đun không tự nạp lại ở lần mở sau nếu mốc cho thấy lần trước chưa tắt sạch. Tiến trình kết xuất bị kết thúc bất thường thì tiến trình khay phát hiện và trả desktop về hình nền tĩnh.

Trang **Hình nền động** được gắn nhãn thử nghiệm và cho phép chạy trên nhóm bản dựng mục tiêu Windows 11 25H2 và 26H2 x64 (họ bản dựng `26200` và `26300`), ghi đúng số bản dựng và revision thực tế vào mốc `live-wallpaper.bin`. Tiến trình khay ghi và đọc lại mốc trước khi yêu cầu Explorer tạo WorkerW. Renderer chỉ hiện cửa sổ sau khi xác minh nó nằm giữa lớp biểu tượng và WorkerW; nếu gắn thất bại thì dừng renderer và giữ nguyên nền tĩnh của Windows. Bản dựng ngoài phạm vi hiển thị nút **Mở Hình nền tĩnh** chuyển ngay sang trang **Hình nền** bên trong ứng dụng thay vì mở Windows Settings.

`customize-wallpaper-renderer.exe` giải mã video cục bộ không tiếng bằng Media Foundation, GIF theo thời gian từng khung và chuỗi ảnh PNG, JPEG hoặc BMP theo tên tệp, mỗi ảnh hai giây. Tiến trình khay giữ renderer trong Job Object để đóng cả renderer khi ứng dụng thoát bất thường. Bảy quy tắc tạm dừng có công tắc riêng. Khi tạm dừng, ứng dụng kết thúc renderer để giải phóng bộ nhớ và tài nguyên kết xuất rồi phát lại từ đầu khi điều kiện hết. Sau khi Explorer khởi động lại, ứng dụng thử gắn lại lớp còn tương thích. Sau một phiên chưa tắt sạch, người dùng dọn mốc trước khi bật lại. Bản thử không đăng ký tự mở sau đăng nhập.

Renderer dùng các thư viện Windows có sẵn và một bộ đệm GDI theo kích thước desktop khi phát. Tiến trình khay dùng thông báo từ Windows và renderer. Đo CPU, GPU, RAM, pin và dung lượng đầu ra ở PF-06 đến PF-08 trước khi công bố hỗ trợ.

Hai trang hình nền xử lý lần lượt các thao tác có thể ảnh hưởng đến mốc gốc. Khi hình nền động đang chạy, người dùng tắt nó trước khi áp dụng hoặc khôi phục hình nền tĩnh. Giao dịch hình nền tĩnh đang chạy cần hoàn tất trước khi bật hình nền động.

**Nghiệm thu.** Trên ít nhất một bản dựng của mỗi phiên bản mục tiêu: bật, tắt, bật lại, khởi động lại Explorer, đăng xuất rồi đăng nhập, kết thúc cưỡng chế tiến trình kết xuất, và xác minh từng quy tắc tạm dừng. Ghi CPU, GPU, RAM và mức tiêu thụ pin khi phát và khi tạm dừng. [Bộ ca WP-06 đến WP-12 và WP-14](./kiem-thu-qa-ba.md#hình-nền-tĩnh-và-động)

### Mô-đun B — Biểu tượng ứng dụng và thư mục

Giai đoạn 3 ưu tiên hai nhóm người dùng có quyền ghi. Biểu tượng hệ thống là phần mở rộng được xác minh và phát hành riêng.

- **Shortcut `.lnk`** trên desktop, trong Start và các mục đã ghim: đổi biểu tượng qua `IShellLink::SetIconLocation`. Đây là nhóm chính và an toàn nhất. [IShellLink](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nn-shobjidl_core-ishelllinkw)
- **Thư mục** ghi `IconResource` vào `desktop.ini` của thư mục người dùng chọn. [Tùy chỉnh thư mục bằng Desktop.ini](https://learn.microsoft.com/en-us/windows/win32/shell/how-to-customize-folders-with-desktop-ini)
- **Biểu tượng hệ thống** như This PC, Thùng rác và Mạng cần thử riêng `Shell Icons` hoặc `DefaultIcon` theo CLSID cho từng mục và vị trí hiển thị. Dùng `SHChangeNotify` để thông báo thay đổi và xác minh bằng giao diện Explorer. [SHChangeNotify](https://learn.microsoft.com/en-us/windows/win32/api/shlobj_core/nf-shlobj_core-shchangenotify)

Người dùng nhập bộ biểu tượng từ tệp `.ico` hoặc một thư mục chứa `.ico`. Ứng dụng lưu bảng ánh xạ tên mục sang đường dẫn tệp trong LocalAppData và không sao chép tệp của người dùng. Áp dụng theo từng mục, không có thao tác đổi hàng loạt toàn hệ thống trong bản đầu của mô-đun.

Trang **Biểu tượng** hỗ trợ shortcut `.lnk` có sẵn trong Desktop hoặc Start của tài khoản và thư mục cục bộ người dùng chọn. Tệp ICO được kiểm tra cấu trúc (hỗ trợ ICO nhiều kích thước gồm khung DIB và PNG, từ chối khung hỏng, tệp vượt 8 MiB hoặc đường dẫn vượt 259 ký tự của Windows Shell) và khả năng mở qua Win32 trước khi ghi. Bộ chọn tệp và thư mục dùng bộ đệm 32.768 ký tự UTF-16 để đường dẫn dài luôn đi qua kiểm tra kèm thông báo rõ thay vì mã lỗi hộp thoại chung. Danh sách ICO nhập từ thư mục dùng trong phiên hiện tại. Ánh xạ của các mục đã áp dụng và mốc gốc nằm trong `icons.bin` theo tài khoản. Các vị trí hệ thống (`Windows`, `Program Files`, `Program Files (x86)`), thư mục gói Store/MSIX (`%LOCALAPPDATA%\Packages`, `%LOCALAPPDATA%\Microsoft\WindowsApps`), mục dùng chung (`ProgramData`, `CommonPrograms`, `CommonStartMenu`, `Public`) cùng tệp thực thi/gói (`.exe`, `.dll`, `.msi`, `.msix`, `.appx`) và shortcut thiếu quyền ghi đều bị từ chối trước khi ghi mốc. Tính năng khả dụng trên Windows 11 x64 nhóm bản dựng 26200 và 26300.

Khi chọn lại ICO từ bộ chọn tệp hoặc bộ đã nhập, trang xóa thông báo của lần thao tác trước. Bấm **Áp dụng** để kiểm tra lựa chọn mới và ghi thay đổi khi tệp hợp lệ.

Ứng dụng đọc lại mốc đã lưu trước lần ghi đầu tiên, kiểm tra kết quả rồi mới đánh dấu hoàn tất; nếu mục đổi ngay giữa bước ghi mốc và bước ghi đích, mốc được hoàn nguyên để tránh để lại trạng thái dở dang giả. Mốc gồm đường dẫn và chỉ số biểu tượng gốc của shortcut hoặc nội dung, thuộc tính của `desktop.ini` và trạng thái chỉ đọc của thư mục. Khi khôi phục thư mục vốn không có `desktop.ini`, ứng dụng gỡ thuộc tính ẩn/hệ thống/chỉ đọc trước khi xóa tệp và trả lại thuộc tính chỉ đọc ban đầu của thư mục; tệp tạm bị hủy cũng được gỡ chỉ đọc trước khi dọn. Nút **Khôi phục tất cả** khôi phục hàng loạt các mục đã lưu: mục thành công được xóa khỏi mốc, mục lỗi được giữ lại, liệt kê riêng trong **Chi tiết** và tự chọn sẵn để thử lại. Khi mở trang, danh sách kiểm tra thực tế và đếm shortcut cần áp dụng lại. **Áp dụng lại** lưu biểu tượng mà mục đang dùng làm mốc mới. Nút **Làm mới biểu tượng** yêu cầu Explorer cập nhật bộ đệm.

Ứng dụng chỉ chạy COM và đọc các mục đã lưu khi mở trang hoặc có thao tác. Thay đổi dùng thêm binding Win32 trong crate hiện có. EXE Release x64 tăng từ 699.904 byte ở nhánh tích hợp UI lên 854.528 byte. Đo RAM, CPU và dung lượng gói ứng viên theo PF-01, PF-02 và PF-06.

#### Ứng dụng mặc định của Windows

Với ứng dụng mặc định dạng MSIX, Windows lấy biểu tượng của mục ứng dụng gốc từ tài sản trong gói. Phạm vi thay đổi phụ thuộc vào mục Explorer thực sự hiển thị.

| Mức | Việc làm được | Trạng thái |
|---|---|---|
| Shortcut trỏ tới ứng dụng | Tạo hoặc sửa một `.lnk` trỏ tới ứng dụng, kể cả ứng dụng MSIX qua `shell:AppsFolder\<PackageFamilyName>!App`, rồi đặt biểu tượng riêng cho shortcut đó. | Trong phạm vi ở cấp tệp shortcut. Khả năng hiện ở từng bề mặt được xác minh riêng. |
| Mục trong namespace của shell | Thử thay biểu tượng cho từng mục hệ thống, chẳng hạn This PC, Thùng rác và Mạng. | Phần mở rộng sau giai đoạn 3 |
| Chính gói ứng dụng | Thay tài sản hình ảnh trong gói MSIX. | Không đưa vào |

Lý do không làm mức thứ ba: thư mục gói do `TrustedInstaller` sở hữu, sửa tài sản làm gói lệch chữ ký nên Windows có thể tự sửa chữa hoặc chặn chạy, và mỗi lần Store cập nhật ứng dụng là mất thay đổi. Không có API công khai nào cho việc này, và không có đường khôi phục bảo đảm.

Ba giới hạn phải nói rõ trong giao diện, vì người dùng sẽ gặp ngay:

- **Danh sách tất cả ứng dụng trong Start** lấy mục của ứng dụng MSIX từ `AppsFolder`, không lấy từ shortcut của người dùng. Shortcut có biểu tượng riêng xuất hiện như một mục thêm vào, chứ không thay mục gốc.
- **Kết quả tìm kiếm trong Start** theo đúng nguồn của mục đó, nên kết quả khác nhau theo loại ứng dụng. Với ứng dụng MSIX mặc định của Windows, mục khớp nhất đến từ `AppsFolder` và giữ **biểu tượng gốc**; shortcut của người dùng chỉ hiện thêm thành một kết quả riêng mang biểu tượng mới, nên tìm kiếm là nơi cách làm theo shortcut lộ rõ giới hạn nhất. Với ứng dụng Win32 mà mục trong Start chính là một `.lnk` trong `%AppData%\Microsoft\Windows\Start Menu\Programs` hoặc `%ProgramData%`, kết quả tìm kiếm dùng luôn biểu tượng mới, nhưng có thể chậm vì Start giữ cache biểu tượng riêng và Windows Search cần lập chỉ mục lại. Mô-đun sửa shortcut sẵn có thay vì tạo bản trùng tên, để tìm kiếm không ra hai kết quả giống nhau. [Windows Search và mục ứng dụng](https://learn.microsoft.com/en-us/windows/win32/search/-search-indexing-process-overview)
- **Nút trên taskbar khi ứng dụng đang chạy** dùng biểu tượng của chính cửa sổ, không dùng biểu tượng của shortcut đã ghim. Vì vậy biểu tượng riêng hiện khi ứng dụng chưa chạy và có thể trở về biểu tượng gốc khi cửa sổ mở, tùy ứng dụng khai báo `AppUserModelID` thế nào. Giao diện nói trước điều này thay vì để người dùng tưởng là lỗi. [Định danh ứng dụng trên taskbar](https://learn.microsoft.com/en-us/windows/win32/shell/appids)

Với ứng dụng MSIX mặc định, phạm vi cam kết là biểu tượng trên shortcut desktop. Mục ghim khi ứng dụng chưa chạy cần xác minh theo cách ghim và bản dựng. Giao diện giải thích các giới hạn ở Start, tìm kiếm và nút đang chạy. Ghi kết quả trên Explorer thật ở IC-09 trước khi công bố phạm vi hỗ trợ.

**Không đưa vào.** Sửa tài nguyên bên trong tệp thực thi của ứng dụng khác, vì việc này phá chữ ký số và không khôi phục được. Thay tài sản hình ảnh trong gói MSIX của ứng dụng mặc định, theo bảng trên.

#### Ứng dụng của bên thứ ba

Đây là nhóm mô-đun hỗ trợ đầy đủ nhất, nhưng điều quyết định là **cách ứng dụng được phân phối, không phải ai phát hành nó**. Mô-đun phân loại từng mục theo nguồn của nó chứ không theo tên nhà phát hành:

| Dạng phân phối | Ví dụ | Mức hỗ trợ |
|---|---|---|
| Bộ cài Win32 hoặc MSI tạo shortcut `.lnk` trong Start | Chrome, Firefox, VS Code, Steam, Notepad++ | Đầy đủ: biểu tượng mới hiện ở desktop, danh sách tất cả ứng dụng, kết quả tìm kiếm và mục ghim khi chưa chạy |
| Gói MSIX từ Store | Ứng dụng Store của bên thứ ba | Chỉ như ứng dụng mặc định: shortcut riêng, kèm ba giới hạn ở trên |
| Tệp thực thi mang theo, không có shortcut | Bản portable | Đầy đủ sau khi người dùng tạo shortcut |

Khác biệt chính so với ứng dụng MSIX mặc định: mục trong Start của ứng dụng Win32 **chính là** tệp `.lnk`, nên đổi biểu tượng của nó là đổi ở mọi nơi Windows hiển thị mục đó, gồm cả ô tìm kiếm.

Hai vấn đề riêng của nhóm này:

- **Quyền ghi theo phạm vi shortcut.** Shortcut dùng chung cho mọi tài khoản nằm trong `%ProgramData%\Microsoft\Windows\Start Menu\Programs` và tài khoản thường không ghi được, trong khi shortcut theo tài khoản nằm trong `%AppData%\Microsoft\Windows\Start Menu\Programs`. Bản đầu của mô-đun chỉ đổi các shortcut theo tài khoản và các shortcut trên desktop của người dùng. Mục nằm ở phạm vi dùng chung được đánh dấu **cần quyền quản trị** và bị khóa, kèm lý do. Mô-đun không tự sao chép mục dùng chung sang thư mục người dùng, vì việc đó tạo bản trùng tên và làm tìm kiếm ra hai kết quả.
- **Cập nhật ứng dụng ghi lại shortcut.** Nhiều ứng dụng tự cập nhật và tạo lại `.lnk` của mình, nên biểu tượng trở về bản gốc. Mô-đun không tự áp dụng lại, vì như vậy là ghi vào hệ thống khi người dùng không yêu cầu. Thay vào đó, khi mở ứng dụng, mô-đun so biểu tượng hiện tại với bảng ánh xạ đã lưu và báo số mục đã trở về biểu tượng gốc, kèm nút áp dụng lại. Khi người dùng áp dụng lại, mốc khôi phục của mục đó được cập nhật theo giá trị mà bộ cài vừa ghi, chứ không giữ giá trị cũ đã lỗi thời.

Rủi ro đã biết là cache biểu tượng của Explorer: biểu tượng có thể chưa đổi cho đến khi Explorer khởi động lại hoặc đăng nhập lại. Mô-đun có lệnh làm mới cache và ca kiểm thử xác nhận trạng thái sau cả hai mốc đó. Mốc khôi phục ghi `IconLocation` cùng chỉ số biểu tượng gốc của từng shortcut đã đổi, nội dung `desktop.ini` gốc hoặc việc tệp đó chưa tồn tại, và giá trị `Shell Icons` gốc gồm trạng thái chưa thiết lập.

**Nghiệm thu giai đoạn 3.** Đổi và khôi phục shortcut và thư mục trên tài khoản thường ở 25H2 và 26H2 x64. Kiểm tra việc làm mới cache, khởi động lại Explorer, đăng nhập lại, shortcut có đích đã bị xóa và giới hạn của ứng dụng MSIX. Chạy IC-04 riêng khi có phần mở rộng biểu tượng hệ thống. [BA-15 và bộ ca IC](./kiem-thu-qa-ba.md#biểu-tượng-ứng-dụng-và-thư-mục)

### Mô-đun C — Chủ đề Windows

Giai đoạn 4 bắt đầu với hai cài đặt có thể áp dụng và khôi phục riêng. Giá trị Registry là cơ chế cần kiểm chứng, cùng với kết quả trong Settings và trên bề mặt Windows chịu tác động.

- **Chế độ sáng và tối** riêng cho ứng dụng và cho hệ thống: `AppsUseLightTheme` và `SystemUsesLightTheme` trong `HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize`.
- **Màu nhấn thủ công** dùng các giá trị DWM và Shell. Cần đối chiếu với Settings và giao diện thật trên cả hai phiên bản mục tiêu trước khi công bố hỗ trợ. Mốc khôi phục lưu cả chế độ màu nhấn tự động nếu đó là trạng thái ban đầu.

Trang **Chủ đề Windows** cho áp dụng và khôi phục riêng sáng/tối của ứng dụng Windows, sáng/tối của hệ thống và màu nhấn. Hộp chọn màu tạo màu cơ sở và các sắc độ của bảng màu Shell. Adapter ghi màu và chế độ tự động ở các khóa Desktop, DWM và Explorer Accent, đọc lại Registry rồi gửi thông báo đổi cài đặt tới Windows. Giá trị do DWM đang báo được hiển thị riêng nếu khác màu đã lưu. Ô xem trước màu nhấn vẽ đúng màu RGB gốc ở cả chế độ sáng và tối. Lối mở `ms-settings:colors` dùng chung đường khởi tạo COM của cửa sổ chính. Tính năng chỉ khả dụng trên Windows 11 x64 nhóm bản dựng 26200 và 26300, với tùy chọn bị khóa kèm lý do trên từng thẻ và trong hộp thoại **Chi tiết** khi định dạng Registry không nhận diện được, chủ đề tương phản cao đang bật hoặc có chính sách khóa màu và chủ đề (`NoDispAppearancePage`, `NoColorChoice`, `NoVisualStyleChoice`, `NoThemesTab`, `PersonalColors_Accent`, `NoChangingStartMenuBackground`, `NoChangingColor` ở cả HKCU và HKLM). [Cài đặt màu trong Windows](https://learn.microsoft.com/en-us/windows/apps/develop/settings/settings-common#personalization---colors) · [Đọc màu DWM hiện hành](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/nf-dwmapi-dwmgetcolorizationcolor)

Mốc trong `theme.bin` được khóa, ghi và đọc lại trước khi đổi cài đặt. Mốc giữ giá trị thiếu và nguyên bảng màu gốc. Khôi phục màu tự động trả lại các giá trị gốc trước khi giao lại quyền chọn màu cho Windows. Nếu Windows đã đổi cùng một mục bên ngoài, giao diện đánh dấu xung đột và hiện hộp thoại xác nhận trước khi ghi đè ở cả thao tác áp dụng lại lẫn khôi phục; khi người dùng từ chối, giá trị hiện tại của Windows và mốc gốc vẫn được giữ. Khi thao tác áp dụng bị gián đoạn giữa chừng, người dùng vẫn có thể khôi phục hoặc thử lại ngay cả với màu nhấn đang chờ. Hai chế độ sáng/tối và màu nhấn có nút khôi phục riêng.

Trang Chủ đề Windows chỉ đọc và ghi trên luồng công việc theo yêu cầu hoặc khi nhận thông báo liên quan. Tính năng dùng thêm binding hộp thoại chọn màu trong crate Win32 hiện có. EXE Release x64 tăng từ 699.904 byte ở nhánh tích hợp UI lên 764.416 byte. Đo tiếp RAM, CPU và dung lượng gói ứng viên theo PF-01, PF-02 và PF-06.

Phần mở rộng gồm các cài đặt sau. Mỗi nhóm có điều kiện nghiệm thu riêng.

- **Màu nhấn mở rộng** gồm đọc màu Windows chọn theo hình nền và kiểm tra riêng `ColorPrevalence` trên taskbar, Start và thanh tiêu đề.
- **Con trỏ chuột**: đã triển khai trang **Con trỏ chuột** ghi đủ 17 giá trị string trong `HKCU\Control Panel\Cursors` (`Arrow`..`Person` cùng tên bộ ở giá trị mặc định) rồi gọi `SystemParametersInfo(SPI_SETCURSORS, 0, null, SPIF_SENDCHANGE)`. Trang cho chọn bộ con trỏ Windows sẵn có hoặc tệp `.cur`/`.ani` cục bộ từng vai trò (kiểm tra định dạng đầu tệp, đường dẫn <= 259 ký tự, chặn UNC/ổ mạng), lưu mốc độc lập `cursors-restore-v1.bin` (`CWC1`) có khóa `cursors-restore.lock` giữ cả trạng thái chưa thiết lập và phát hiện/xác nhận xung đột. Lưu ý trên giao diện: đổi con trỏ không cần khởi động lại nhưng một số ứng dụng giữ cache con trỏ tới khi mở lại.
- **Bộ âm thanh**: nằm ngoài phạm vi làm đẹp (không triển khai).
- **Gói chủ đề `.theme`**: đã triển khai trong trang **Chủ đề Windows** (`crates/core/src/theme_pack.rs`, `crates/app/src/windows/theme_pack.rs`, `crates/app/src/windows/desktop/theme_pack.rs`). Hỗ trợ chọn tệp `.theme` cục bộ hoặc đóng gói cấu hình hiện tại (hình nền, sáng/tối, màu nhấn, 17 khóa con trỏ; không đụng bộ âm thanh), hiển thị cảnh báo phạm vi trước khi áp dụng, lưu mốc tổng hợp `theme-pack-v1.bin` (`CWP1`) có khóa độc quyền `theme-pack.lock` cùng `CurrentTheme` gốc, khóa chéo với các trang **Hình nền**, **Chủ đề Windows** (mục lẻ), **Con trỏ chuột** và **Hình nền động** trong khi gói đang bật hoặc thao tác lẻ đang chạy, và khôi phục bằng cách trả `CurrentTheme` cũ rồi chỉ ghi lại các khóa còn lệch. [Định dạng tệp chủ đề Windows](https://learn.microsoft.com/en-us/windows/win32/controls/themesfileformat-overview)

Giao diện hiện hộp thoại xác nhận phạm vi nêu rõ gói chủ đề thay đổi đồng thời hình nền, màu sắc và con trỏ chuột (giữ nguyên âm thanh hệ thống) trước khi áp dụng. Chủ đề của chính cửa sổ ứng dụng giữ lựa chọn **Theo Windows** bên cạnh **Sáng** và **Tối**.

Mốc khôi phục cho từng cài đặt ghi các giá trị sắp sửa, gồm cả trạng thái chưa thiết lập. Với cả gói, ghi thêm chủ đề đang dùng và trạng thái các thành phần chịu tác động. Khi khôi phục cả gói, áp lại chủ đề cũ trước rồi chỉ ghi lại các giá trị còn lệch.

**Nghiệm thu giai đoạn 4.** Đổi và khôi phục riêng sáng/tối và màu nhấn thủ công trên 25H2 và 26H2 x64. Kiểm tra xung đột với Settings, tương phản cao và chủ đề do người dùng lưu. Chạy thêm ca đúng phạm vi khi phát hành phần mở rộng. [BA-16 và bộ ca TH](./kiem-thu-qa-ba.md#chủ-đề-windows)

### Mô-đun D — Taskbar nâng cao

Mô-đun này tiếp tục phần taskbar của giai đoạn 1 và nhận cả các nhóm ở [Mở rộng tùy biến Taskbar](#mở-rộng-tùy-biến-taskbar).

Phần **Tùy chọn bổ sung** có bảy nhóm trên một hàng. **Nền Taskbar**, **Ứng dụng** và **Dock & cỡ** dùng chung phiên XAML. Nút **Áp dụng** ở chân trang dành cho các cài đặt Windows đang chờ.

- **Bật nền và bố cục** nằm ở **Taskbar → Tùy chọn bổ sung → Nền Taskbar**. Hai thanh trượt chỉnh riêng độ đậm nền và viền từ 0 đến 100%, nút −/+ thay đổi 5 điểm phần trăm. Mặc định 0% cho cả hai giữ hành vi trong suốt trước đây. 100% là độ đậm tối đa của lớp XAML, vật liệu Windows bên dưới vẫn có thể trong suốt. Mọi thay đổi chỉ có hiệu lực trong phiên, áp dụng ngay khi công tắc chính bật. Tắt công tắc, dùng Khôi phục hoặc thoát hẳn sẽ trả giá trị ban đầu.
- **Nền thích ứng** dùng mức riêng cho desktop (0%), cửa sổ thường (35%) và phóng to hoặc toàn màn hình (85%). Có thể chỉnh từng mức khi đang dùng. Viền và các mức dùng chung cho mọi Taskbar nhận diện được. Khi thanh nhận tiêu điểm, giữ trạng thái của cửa sổ nguồn nếu vẫn hiển thị. Tắt thích ứng sẽ dùng lại mức cố định. Theo dõi cửa sổ đang dùng, không quét các cửa sổ bên dưới. Không thay đổi tự ẩn hoặc độ trong suốt toàn Windows.
- DLL `customize_taskbar_xaml.dll` dùng [XAML Diagnostics](https://learn.microsoft.com/en-us/windows/win32/api/xamlom/nf-xamlom-initializexamldiagnosticsex) và giữ mốc cục bộ gốc cho BackgroundFill và BackgroundStroke trên luồng sở hữu. Mỗi lần cập nhật đối chiếu giá trị ghi gần nhất, đọc lại sau ghi và dừng phiên nếu lỗi. Khi có thay đổi bên ngoài, giữ nguyên giá trị đó. Giữ mốc còn lỗi để thử lại. Explorer tự trả mốc nếu ứng dụng kết thúc. Khi Explorer tạo lại Taskbar, cần bật lại. EXE và DLL phải được build cùng phiên bản giao thức.
- Ngay trước lần ghi đầu của từng thuộc tính, so lại giá trị cục bộ với mốc đã lưu. Nếu ghi Width làm thay đổi Height, dừng trước khi ghi Height. Khi hàm ghi báo lỗi, kiểm tra cả khả năng giá trị đã thay đổi. Lúc hoàn tác, trả từng thuộc tính còn thuộc phiên, giữ thay đổi ngoài và chỉ thử lại các mục chưa xác minh được. Với lần đổi độ đậm bị lỗi, đối chiếu cả mức vừa yêu cầu và mức trước đó.
- Phạm vi bản dựng giữ nguyên Windows 11 26H2 x64 **26300.10248** và **26300.10251**. Bằng chứng cũ xác nhận bật, tắt và khôi phục nền trong suốt. Mức trung gian, viền và nền thích ứng đang chờ TA-01 đến TA-04 trên Explorer thật.
- **Ứng dụng**. Chọn một hoặc nhiều tệp .exe lần lượt và đặt mức nền, viền riêng theo bước 5%. Khi tên tiến trình trùng quy tắc, hai mức thay thế cấu hình chung. Khi đổi cửa sổ, quay lại quy tắc mới hoặc nền thích ứng hay cố định. Tiến trình không đọc được tên dùng mức chung. Chỉ lưu trong phiên.
- **Dock & cỡ**. Có các mẫu Windows, Dock nổi, Gọn và Biểu tượng lớn cùng các giá trị riêng. Khung Taskbar có lề ngang 0–96 DIP, lề dưới 0–10 DIP và chiều cao 36–48 DIP. Bo góc nền tới 24 DIP. Nút ứng dụng có chiều rộng 32–64 DIP, cách nhau tối đa 12 DIP và biểu tượng 16–32 DIP. Giá trị Windows giữ thuộc tính gốc. Kiểm tra tổng chiều cao và lề dưới tối đa 48 DIP, cỡ nút và khung lớn hơn biểu tượng ít nhất 4 DIP khi đặt thủ công. Không ghi TaskbarSi, không thay đổi vùng làm việc của Windows. Không đổi cỡ Start, Search hay biểu tượng khay.
- **Chỉ bật bố cục** giữ nguyên độ đậm của Windows. **Bật nền và bố cục** áp cả quy tắc. Chỉ sửa bố cục và danh sách ứng dụng khi phiên đã dừng. DLL nhận diện TaskbarFrame, BackgroundFill, BackgroundStroke, TaskListButton và Icon trong IconPanel của nút. Đối chiếu [cấu trúc Taskbar](https://github.com/ramensoftware/windows-11-taskbar-styling-guide) và [cách nhận diện biểu tượng](https://github.com/ramensoftware/windhawk-mods/blob/main/mods/taskbar-icon-size.wh.cpp). Nếu thiếu loại phần tử bắt buộc lúc khởi tạo, dừng và hoàn tác. Không dùng bằng chứng nền trong suốt để công bố tương thích bố cục. Chờ TA-10 đến TA-13 và UI-08.
- **Hành vi kiểu KDE và GNOME**: ẩn khi cửa sổ phóng to, phím tắt bật tắt tự ẩn, hiện nhanh theo từng màn hình, ẩn ngay không trượt, giữ ẩn khi có ứng dụng toàn màn hình.
- **Cảm giác Dock của macOS**: phần căn giữa, gộp theo ứng dụng và ẩn nhãn đã có ở giai đoạn 1. Hiệu ứng phóng to biểu tượng khi trỏ vào và thanh nổi vừa nội dung cần mod Explorer, nên chỉ nghiên cứu.

Trang **Taskbar** có công tắc **Tự động ẩn Taskbar** của Windows, xác nhận bằng nút **Áp dụng**. Trong nhóm **Tự ẩn theo cửa sổ**, **Ẩn thông minh (Intelligent Hide)** kích hoạt khi cửa sổ đang dùng phóng to hoặc phủ toàn màn hình. **Né cửa sổ đang dùng (Dodge Active Window)** kích hoạt khi khung nhìn thấy của cửa sổ có phần nằm trong vùng Taskbar trên màn hình của nó. Quy tắc **Tự ẩn khi toàn màn hình** vẫn có thể bật riêng. Nếu bật nhiều quy tắc, chỉ cần một điều kiện đúng để yêu cầu tự ẩn.

Bản triển khai kiểm tra Windows 11 x64 ở nhóm bản dựng 26200 và 26300 và chỉ dùng AppBar khi Taskbar đã sẵn sàng. Phím tắt **Ctrl+Alt+Shift+F9** dùng chung mốc của mục tự ẩn cơ bản. Các quy tắc dùng chung một mốc tạm thời riêng và theo dõi cửa sổ đang giữ tiêu điểm. Vì tự ẩn là thiết lập chung của Windows, quy tắc có thể tác động trên nhiều màn hình. Khi điều kiện cuối cùng hết, tắt các quy tắc hoặc thoát ứng dụng, chương trình yêu cầu trả về trạng thái trước quy tắc. Sau sự cố, người dùng có thể khôi phục mốc tạm thời từ trang này. Phím tắt và các quy tắc mặc định tắt ở phiên ứng dụng mới.

Khi cửa sổ vào toàn màn hình, app kiểm tra ba điểm trong vùng Taskbar trên màn hình của cửa sổ. Nếu cả ba điểm đã thuộc cửa sổ toàn màn hình và tự ẩn đang tắt, app để Explorer giữ thanh phía sau cửa sổ. Cách này tránh hoạt ảnh trượt thanh và để Explorer hiện lại thanh khi thoát toàn màn hình. Nếu Explorer chưa hạ thanh, app cho tối đa một khoảng chờ 40 ms để thử lại trước khi dùng tự ẩn AppBar. Các sự kiện tiếp theo không kéo dài khoảng chờ. Thao tác ghi vẫn đi qua mốc khôi phục và có thể tác động nhiều màn hình. Bộ chờ gộp 125 ms vẫn xử lý thay đổi hình học thông thường và khi thoát toàn màn hình. Kiểm tra độ phản hồi theo TA-07. [Thứ tự hiển thị Taskbar khi có cửa sổ toàn màn hình](https://learn.microsoft.com/en-us/windows/win32/api/shobjidl_core/nf-shobjidl_core-itaskbarlist2-markfullscreenwindow)

Nếu người dùng thu nhỏ cửa sổ đang kích hoạt tự ẩn và tiêu điểm về Taskbar, app trả lại trạng thái tự ẩn trước quy tắc. Khi tiêu điểm chuyển sang cửa sổ khác, các quy tắc được đánh giá theo cửa sổ đó.

**Hiện nhanh** dùng Taskbar của màn hình có con trỏ trên bản dựng đã xác nhận cho giai đoạn 1. Đổi vùng làm việc và ẩn tức thì chưa thuộc phạm vi. Theo dõi cửa sổ dùng WinEvent và bộ hẹn giờ một lần để gộp sự kiện liên tiếp. Khi tắt hết quy tắc, ứng dụng gỡ theo dõi. Né cửa sổ chỉ đọc khung cửa sổ và vị trí thanh khi đánh giá sự kiện, dùng binding Win32 hiện có và không thêm vòng thăm dò. Hiệu ứng nền dùng callback XAML và sự kiện Win32, chỉ khởi tạo khi người dùng bật, dùng thêm tính năng Win32_System_Memory của windows-sys hiện có. Mỗi phiên có thêm một vùng nhớ chia sẻ chứa 8 byte dữ liệu và một sự kiện tự đặt lại để gộp yêu cầu. Nền thích ứng dùng chung WinEvent và bộ hẹn giờ 125 ms với quy tắc tự ẩn, không thêm luồng hay vòng thăm dò. DLL vẫn được nạp đến khi Explorer kết thúc. Mỗi phần tử chỉ giữ mốc cho thuộc tính được chỉnh. Bản Release x64 trong target/taskbar-dock có EXE 975.872 byte và DLL 196.608 byte. So với target/taskbar-adaptive tăng tương ứng 18.432 và 10.752 byte. Đo RAM, CPU của cả hai tiến trình và dung lượng gói theo TA-04, TA-09, PF-01, PF-02 và PF-06. [Sự kiện cửa sổ Win32](https://learn.microsoft.com/en-us/windows/win32/winauto/event-constants) · [Đăng ký phím tắt](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey)

**Nghiệm thu.** Mỗi tùy chọn Taskbar nâng cao cần xác minh bật, tắt và khôi phục trên ít nhất một bản dựng của mỗi phiên bản Windows mục tiêu trước khi công bố hỗ trợ cả hai phiên bản. Với hiệu ứng nền, kiểm tra thêm khởi động lại Explorer, độ đọc của biểu tượng và CPU, RAM của ứng dụng và Explorer. Chỉ bật hiệu ứng trên các bản dựng có bằng chứng đạt. Trên bản dựng chưa xác nhận hoặc khi hiệu ứng lỗi, dùng diện mạo Windows và giữ khả dụng các điều khiển Taskbar cơ bản. [TA-01 đến TA-09](./kiem-thu-qa-ba.md#hiệu-ứng-nền-taskbar-nâng-cao)

Khi Explorer từ chối đăng ký theo dõi cây XAML với mã `0x8000FFFF`, công tắc hiển thị mã lỗi và trả về trạng thái tắt. Khi dừng một phiên đã đăng ký, chỉ báo khôi phục hoàn tất sau khi gỡ đăng ký thành công và trả độ mờ về mốc. Nếu một bước chưa hoàn tất, phiên giữ tài nguyên cần thiết và chờ yêu cầu thử lại. Giao thức dùng thêm một sự kiện Win32 khi phiên hoạt động.

### Mô-đun E — Start tự ghi cài đặt

Trang **Start** đọc và ghi trực tiếp bốn khóa DWORD theo tài khoản trong `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced`: **Bố cục Start** (`Start_Layout`: `0` mặc định, `1` nhiều ghim hơn, `2` nhiều đề xuất hơn), **Theo dõi ứng dụng đã mở** (`Start_TrackProgs`), **Mục mở gần đây** (`Start_TrackDocs`) và **Ứng dụng mới thêm** (`Start_ShowRecentList`), sau đó gửi thông báo thay đổi (`WM_SETTINGCHANGE` · `"TraySettings"`) tới Windows và đọc lại để xác minh.

Mô-đun dùng cùng mô hình giao dịch với `taskbar_settings.rs`: khóa độc quyền `start-restore.lock` và tệp mốc `start-restore-v1.bin` (`CWS1`) trong LocalAppData, ghi và đọc lại mốc trước khi đổi Registry, phân biệt rõ trạng thái **chưa thiết lập** (`Value::Missing`) để xóa lại khóa khi khôi phục, kiểm tra chính sách `NoInstrumentation` / `NoRecentDocsHistory` trên HKLM và HKCU, và hiện hộp thoại xác nhận khi phát hiện Windows đổi cùng mục bên ngoài. Tính năng khả dụng trên Windows 11 25H2 và 26H2 x64 (họ bản dựng `26200` và `26300`).

Trang mockup **File Explorer** (cùng hàng Preset Explorer ở trang Chạy nền và mục menu khay) và lối mở **Thông báo** (`ms-settings:notifications`) đã được rút khỏi giao diện. Danh sách ứng dụng ghim trong `start2.bin` là dữ liệu nhị phân không có API công khai nên nằm ngoài phạm vi và được nêu rõ ngay trên trang **Start**.

### Mô-đun F — Widget desktop kiểu Rainmeter

Đồng hồ cố định hiển thị ở góc trên bên phải vùng làm việc của màn hình chính, với ngày và giờ địa phương theo định dạng Windows. Bật hoặc tắt đồng hồ từ trang **Widget desktop** hay menu khay. Lựa chọn áp dụng trong phiên ứng dụng, nên widget mặc định tắt khi mở lại. Cửa sổ độc lập tiếp tục chạy khi ứng dụng thu về khay, nằm dưới các cửa sổ làm việc và cho phép chuột thao tác với nội dung bên dưới. Ứng dụng dùng API công khai và giới hạn tùy chọn ở nhóm bản dựng mục tiêu 26200 và 26300. [Cửa sổ phân lớp Win32](https://learn.microsoft.com/en-us/windows/win32/winmsg/window-features) · [Định dạng giờ Win32](https://learn.microsoft.com/en-us/windows/win32/api/datetimeapi/nf-datetimeapi-gettimeformatex)

Widget dùng một cửa sổ và một bộ hẹn giờ trên luồng Win32 hiện có. Đồng hồ đọc định dạng **Giờ ngắn** và **Ngày ngắn** của tài khoản Windows. Đồng hồ lên lịch ở mốc 100 ms sau đầu phút, với độ trễ tối thiểu một giây, để bù làm tròn của bộ hẹn giờ Win32. Widget đọc lại ngày giờ khi Windows báo thay đổi hoặc thức dậy. Tắt widget hủy bộ hẹn giờ và cửa sổ. Nếu Windows từ chối đặt lại hẹn giờ, ứng dụng dọn widget và cho bật lại từ trang **Widget desktop**. Mô-đun dùng binding `windows-sys` hiện có. Đo RAM, CPU và dung lượng theo WD-05. [Bộ hẹn giờ Win32](https://learn.microsoft.com/en-us/windows/win32/winmsg/about-timers) · [Các ca widget desktop](./kiem-thu-qa-ba.md#widget-desktop)

Skin, bố cục tùy chỉnh, nhiều nguồn dữ liệu và script kiểu Rainmeter vẫn ở phạm vi nghiên cứu. Windows App SDK có API dành cho Widgets Board. [Tài liệu Rainmeter](https://docs.rainmeter.net/manual/skins/) · [Windows Widget providers](https://learn.microsoft.com/en-us/windows/apps/develop/widgets/widget-providers)

## Ý tưởng taskbar từ KDE Plasma

Các ý tưởng dưới đây có thể xem xét sau bản đầu.

- **Tùy chọn theo màn hình và desktop ảo.** Plasma lọc cửa sổ theo desktop hiện tại và có widget để chuyển desktop. Windows cũng cho phép giới hạn các cửa sổ hiển thị theo desktop và điều chỉnh taskbar trên các màn hình phụ. Đề xuất gom các tùy chọn này vào mục nâng cao nếu người dùng cần, sau khi kiểm chứng thao tác đọc và khôi phục. [Sổ tay panel KDE](https://docs.kde.org/stable_kf6/en/plasma-desktop/plasma-desktop/panel.html) · [Desktop ảo Windows](https://support.microsoft.com/en-au/windows/experience/configure-multiple-desktops-in-windows)

- **Né cửa sổ.** Trong Plasma, panel hiện khi có chỗ và ẩn khi một cửa sổ chạm vào vùng panel. Đề xuất cho bản sau bắt đầu bằng **Ẩn khi cửa sổ phóng to**. Win32 có thể nhận sự kiện cửa sổ nhưng lệnh tự ẩn công khai chỉ thay đổi chế độ chung của taskbar. Thử nhiều màn hình, Snap, toàn màn hình và kiểm tra bố cục để tránh taskbar hiện rồi ẩn lặp lại. Tách phép đo độ trễ trước khi hiện khỏi thời gian trượt, vì hai thông số này quyết định cảm giác khi chạm mép. [Plasma 6](https://kde.org/announcements/megarelease/6/#floating-panel) · [Win32 AppBar](https://learn.microsoft.com/en-us/windows/win32/shell/abm-setstate)

- **Nền taskbar thích ứng.** Plasma có thể dùng nền trong khi nhìn desktop rồi chuyển sang nền đục khi có cửa sổ phóng to. Với Windows, thử nghiệm này phụ thuộc vào kết quả xác minh hiệu ứng nền và độ đọc trên từng bản dựng ở [mô-đun D](#mô-đun-d--taskbar-nâng-cao). [Tài liệu giao diện KDE](https://develop.kde.org/docs/plasma/theme/theme-elements/)

- **Panel nổi, vừa nội dung và đổi cạnh.** Plasma cho phép để panel nổi và đặt chiều dài vừa nội dung. Windows đã bắt đầu triển khai tùy chọn đổi cạnh và taskbar nhỏ. Khả năng xuất hiện của tùy chọn phụ thuộc vào bản cập nhật và đợt triển khai, nên nhận diện tính năng trước khi đưa vào preset. Panel nổi và vừa nội dung là đề xuất nghiên cứu riêng vì thay đổi cả kích thước, vùng tương tác và hành vi nhiều màn hình. [Cấu hình panel KDE](https://github.com/KDE/plasma-desktop/blob/master/desktoppackage/contents/configuration/PanelConfiguration.qml) · [Bản cập nhật Windows 25H2](https://support.microsoft.com/en-us/servicing/os/windows-11/2026/08/kb5120998-windows-11-24h2-25h2-update) · [Tổng quan bản cập nhật 26H2](https://support.microsoft.com/en-us/windows/deployment/updates-lifecycle/inside-this-update)

Trang **Taskbar** đã mở rộng thêm 10 khóa HKCU công khai trong cùng giao dịch `CWT2` (tương thích ngược với mốc `CWT1`, `CWT2` 8 hàng và 9 hàng): **Màu nhấn Taskbar & Start** (`Themes\Personalize\ColorPrevalence`), **Hoạt ảnh Taskbar** (`TaskbarAnimations`), **Huy hiệu số thông báo** (`TaskbarBadges`), **Nút Show Desktop** (`TaskbarSd`), **Aero Peek** (`DisablePreviewDesktop`, ánh xạ đảo nghĩa 0=Bật/1=Tắt), **End Task chuột phải** (`TaskbarDeveloperSettings\TaskbarEndTask`), **Taskbar màn hình phụ** (`MMTaskbarEnabled`, `MMTaskbarMode`), **Độ trễ hiện hình thu nhỏ** (`ExtendedUIHoverTime`) và **Số mục tối đa Jump List** (`JumpListItems_Maximum`).

Trang **Chủ đề Windows** bổ sung **Màu nhấn trên thanh tiêu đề & viền cửa sổ** (`DWM\ColorPrevalence`, nâng cấp mốc `theme.bin` từ `CWH1` sang `CWH2` tương thích ngược) và công tắc chủ động **Tự động theo nền** (`AutoColorization`).

Trang **Biểu tượng** bổ sung tab **Biểu tượng hệ thống (CLSID)** đổi **This PC**, **Thư mục người dùng**, **Mạng**, **Thùng rác (trống/đầy)** qua `HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\CLSID\{...}\DefaultIcon` kèm mốc `system-icons-v1.bin` (`CWSI1`, bảo toàn `REG_EXPAND_SZ` và trạng thái chưa thiết lập) và gọi `SHChangeNotify`.

Trang **Quản lý cửa sổ** bổ sung giao diện thêm (nhập tay hoặc chọn `.exe`), xóa từng chip và đặt lại danh sách ứng dụng ngoại lệ (`window-manager-v1.txt`). Trang **Widget desktop** bổ sung tùy chỉnh 4 góc, 3 cỡ chữ (`Nhỏ`/`Vừa`/`Lớn`) và ẩn/hiện ngày cho **Đồng hồ desktop** (`clock-widget-v1.txt`, cập nhật tức thì khi đồng hồ đang bật). Trang **Hồ sơ cá nhân** mới (`profiles-v1.txt`, định dạng `CWPR1`) cho phép chụp, cập nhật, xóa và chuyển nhanh cấu hình Taskbar và Quản lý cửa sổ. Thay đổi Taskbar qua hồ sơ được ghi mốc CWT2 trước khi áp dụng. Không thêm phụ thuộc Cargo (`--locked`) và giữ vòng lặp chờ sự kiện Win32 không polling.

## Câu hỏi mở

Danh tính nhà phát hành và nhà cung cấp ký số sẽ được xác định trước khi phát hành công khai.
