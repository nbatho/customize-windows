# Kế hoạch prompt cho hover và tooltip

[Kế hoạch triển khai](./ke-hoach-trien-khai.md) · [Bộ ca QA và BA](./kiem-thu-qa-ba.md) · [Quy ước đóng góp](../../CONTRIBUTING.md) · [TODO](../../TODO.md)

Tài liệu này chia phần phản hồi khi rê chuột thành các giai đoạn nhỏ, mỗi giai đoạn một prompt dùng được ngay trong phiên làm việc mới. Phạm vi là trạng thái hover và tooltip cho Chế độ Desktop và cửa sổ Cài đặt, bám [mockup desktop-suite](../design/desktop-suite.html) và kiểu chuyển động của [Dux Modular Shell](https://duxlabs.dev/docs/dms/overview).

## Hiện trạng

Rà soát ngày 11/12/2026:

- Hover **đã có** trong Chế độ Desktop: `button_hover` ở [desktop_mode.rs:1413](../../crates/app/src/windows/desktop/desktop_mode.rs) theo dõi `HOT_BUTTON` bằng `TrackMouseEvent` và vẽ lại nút đang trỏ.
- Cửa sổ Cài đặt **chưa có hover nào**. `WM_DRAWITEM` ở [desktop.rs:2051](../../crates/app/src/windows/desktop.rs) chỉ truyền `ODS_FOCUS` và `ODS_SELECTED` vào `canvas.button`.
- **Chưa có tooltip nào** trong toàn bộ mã nguồn, trong khi mockup đặt `title=` trên khoảng 20 nút, gồm hai nhãn mang giá trị động là âm lượng và pin.
- Mockup quy định hover là lớp màu 8% của Material 3. Dux dùng spring 450ms morph bo góc về pill, `scale` 1.012 đến 1.03 và bóng lan rộng.

## Quyết định phạm vi

GDI không có compositor, nên hai hiệu ứng sau **không** nằm trong phạm vi:

- `scale`. Phóng to buộc chữ phải render lại ở cỡ mới. Dựng font mỗi khung thì tốn, `StretchBlt` cả thẻ thì chữ nhòe.
- `box-shadow` có blur. Phải dựng sẵn bitmap bóng cho từng kích thước. Thay bằng viền ăn màu nhấn, giống cách Dux đổi viền cùng lúc với bóng.

Giữ lại: morph bo góc, đổi màu nền và viền, dịch icon con. Ba thứ này không chạm font và không cần tính lại layout.

## Cách dùng

- Mỗi giai đoạn là một nhánh và một pull request theo [quy ước đóng góp](../../CONTRIBUTING.md). Tên nhánh gợi ý ghi ở từng mục.
- Không giai đoạn nào ở đây ghi cài đặt Windows, nên không cần mốc khôi phục. Giai đoạn 4 đọc một cài đặt hệ thống nhưng chỉ đọc.
- Chạy đủ ba kiểm tra trước khi kết thúc giai đoạn:

```powershell
cargo fmt --all -- --check
```

```powershell
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings
```

```powershell
cargo test --workspace --locked --target x86_64-pc-windows-msvc
```

- Giai đoạn chỉ xong khi **Điều kiện xong** đạt đủ. Ca cần máy Windows thật ghi riêng ở cột ca QA.
- Prompt viết cho một phiên không có ngữ cảnh trước. Giữ nguyên câu cuối của mỗi prompt về tài liệu, vì [quy tắc dự án](../../AGENTS.md) yêu cầu cập nhật kế hoạch và bộ ca khi hành vi đổi.
- Thứ tự bắt buộc là 0 trước 1 và 2. Giai đoạn 2 và 3 độc lập nhau. Giai đoạn 4 cần 2 và 3 xong.

## Tổng quan

| Giai đoạn | Nội dung | Nhánh gợi ý | Ca QA liên quan |
|---|---|---|---|
| 0 | Manifest khai báo Common Controls v6, DPI và version info — **xong ở `a8aa713`** | — | UI-08, UI-09 |
| 1 | Tooltip cho nút chỉ-biểu-tượng của Chế độ Desktop | `feat/tooltip-desktop` | UI-14, UI-07 |
| 2 | Tách `button_hover` dùng chung và hover tức thì cho cửa sổ Cài đặt | `feat/hover-cua-so-cai-dat` | UI-15, UI-09 |
| 3 | Hover cho thẻ trong cửa sổ Cài đặt bằng hit-test | `feat/hover-the-cai-dat` | UI-16 |
| 4 | Morph bo góc có spring, tôn trọng cài đặt tắt animation | `feat/hover-morph-bo-goc` | UI-17, UI-18 |
| 5 | Đo lại tài nguyên sau khi thêm hover và tooltip | `docs/do-tai-nguyen-hover` | PF-01, PF-02, PF-06 |

## Giai đoạn 0 — Manifest

**Giai đoạn này đã xong ở commit `a8aa713`.** Kho đã có `crates/app/resources/app.manifest` khai báo Common Controls v6, Per-Monitor V2, `longPathAware` và `asInvoker`, cùng `app.rc`, `app.ico` và `build.rs` gọi `rc.exe`. Giữ mục này để biết điều kiện vào của giai đoạn 1 đã đủ. Lưu ý build từ nay cần `rc.exe` trên PATH hoặc biến `RC`.

```
Trong kho CustomizeWindows, thêm manifest và resource cho crates/app.

Yêu cầu:
- Thêm tệp manifest khai báo phụ thuộc Microsoft.Windows.Common-Controls phiên bản 6, dpiAwareness PerMonitorV2 và longPathAware.
- Nhúng manifest cùng version info và icon ứng dụng vào tệp thực thi. Dùng build script hoặc một crate build-dependency nhỏ, không thêm dependency vào phần chạy.
- Version info lấy số từ version.workspace trong Cargo.toml, không ghi số cứng.
- Giữ nguyên lời gọi SetProcessDpiAwarenessContext hiện có trong mã nguồn. Manifest và lời gọi phải cùng khai báo PerMonitorV2, không được lệch nhau.
- Không đổi giao diện nào trong giai đoạn này. Nếu control Win32 gốc đổi hình dạng sau khi có manifest, ghi lại danh sách control bị ảnh hưởng vào phần mô tả pull request.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Điều kiện xong.** Ba kiểm tra đạt. Bản Release có version info đọc được trong hộp Properties của Windows. Chạy UI-08 và UI-09 để xác nhận DPI và tương phản cao không hồi quy. Ghi danh sách control đổi hình dạng.

## Giai đoạn 1 — Tooltip cho nút chỉ-biểu-tượng

Các nút trên thanh Desktop hiện chỉ có biểu tượng, người dùng không có cách nào biết nút nào làm gì. Nhãn thì đã có sẵn: mỗi nút được tạo với window text đúng tên, nên không cần bảng nhãn mới.

```
Trong kho CustomizeWindows, thêm tooltip cho các nút chỉ-biểu-tượng của Chế độ Desktop trong crates/app/src/windows/desktop/desktop_mode.rs.

Yêu cầu:
- Tạo một cửa sổ tooltip dùng chung cho cả thanh và bảng Điều khiển nhanh. Dùng TOOLTIPS_CLASS của comctl32, đăng ký từng nút bằng TTM_ADDTOOL với cờ TTF_SUBCLASS.
- Lấy nội dung tooltip từ window text của chính nút, không thêm bảng nhãn thứ hai.
- Hai nút mang giá trị động là âm lượng và pin phải đọc giá trị lúc hiện tooltip, qua TTN_GETDISPINFO. Không dùng bộ đếm thời gian để cập nhật sẵn.
- Gỡ cửa sổ tooltip khi tắt Chế độ Desktop. Không để lại cửa sổ nào sau khi gỡ đăng ký AppBar.
- Không thêm crate. Bổ sung feature của windows-sys nếu cần.
- Thêm một unit test cho hàm dựng nội dung tooltip động, với trường hợp không đọc được giá trị.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Điều kiện xong.** Ba kiểm tra đạt. Có ca UI-14 mới trong bộ ca QA. Trên máy thật, tooltip hiện đúng tên cho mọi nút chỉ-biểu-tượng, hai nhãn động đọc đúng giá trị, và không còn cửa sổ tooltip nào sau khi tắt Chế độ Desktop. Chạy UI-07 để xác nhận Narrator vẫn đọc tên nút.

## Giai đoạn 2 — Hover cho cửa sổ Cài đặt

`button_hover` đã viết xong và chạy tốt trong Chế độ Desktop. Giai đoạn này chỉ mang nó sang chỗ dùng chung, chưa có animation.

```
Trong kho CustomizeWindows, đưa trạng thái hover vào cửa sổ Cài đặt, dùng lại cơ chế đã có của Chế độ Desktop.

Yêu cầu:
- Tách button_hover và HOT_BUTTON khỏi crates/app/src/windows/desktop/desktop_mode.rs sang một mô-đun dùng chung trong phần tích hợp Windows. Chế độ Desktop phải dùng bản tách ra, không nhân đôi mã.
- Gắn subclass đó cho các BUTTON của cửa sổ chính, gồm mục thanh bên và chip.
- Thêm tham số trạng thái hover vào canvas.button trong crates/app/src/windows/desktop/paint.rs, cạnh focus và pressed đang có.
- Hover vẽ theo mockup docs/design/desktop-suite.html: lớp màu 8% trên nền hiện tại. Đổi trạng thái tức thì, chưa làm animation.
- Mục thanh bên đang chọn giữ nguyên nền của trạng thái chọn, hover chỉ chồng thêm lớp 8%.
- Ở chế độ tương phản cao, dùng màu hệ thống thay vì lớp 8%.
- Khi thanh bên thu gọn, các mục bị bỏ qua khi Tab cũng không nhận hover.
- Chỉ vẽ lại đúng nút vào và nút ra, không invalidate cả trang.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Điều kiện xong.** Ba kiểm tra đạt. Có ca UI-15 mới. Chế độ Desktop không hồi quy hover sau khi tách mã. Chạy UI-09 cho tương phản cao và đổi màu nhấn khi cửa sổ đang mở.

## Giai đoạn 3 — Hover cho thẻ

Thẻ không phải child control nên không có `WM_DRAWITEM`. Đây là phần duy nhất phải viết hit-test mới.

```
Trong kho CustomizeWindows, thêm trạng thái hover cho các thẻ trong cửa sổ Cài đặt.

Yêu cầu:
- Theo dõi chuột trên cửa sổ chính bằng TrackMouseEvent với TME_LEAVE, hit-test vị trí con trỏ với rect của từng thẻ.
- Giữ chỉ số thẻ đang trỏ trong trạng thái cửa sổ. Khi nó đổi, chỉ invalidate rect của thẻ cũ và thẻ mới.
- Hover vẽ theo mockup: thẻ thường đổi nền sang surface-container, thẻ dạng trạng thái đổi sang surface-container-lowest. Đổi tức thì, chưa làm animation.
- Thẻ không nhận tiêu điểm bàn phím thì không được có trạng thái hover gây hiểu nhầm là bấm được. Nếu thẻ bấm được thì phải vào được bằng Tab.
- Khi cửa sổ mất tiêu điểm hoặc con trỏ rời cửa sổ, xóa trạng thái hover.
- Thêm unit test cho hàm hit-test, gồm trường hợp con trỏ nằm ngoài mọi thẻ và nằm trên mép giữa hai thẻ.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Điều kiện xong.** Ba kiểm tra đạt. Có ca UI-16 mới. Trên máy thật, rê nhanh qua nhiều thẻ không để lại thẻ nào sáng, và không thấy nháy. Chạy UI-06 để xác nhận thứ tự Tab không đổi.

## Giai đoạn 4 — Morph bo góc có spring

Đây là lớp chuyển động, chồng lên hai giai đoạn trước, không viết lại chúng. Bo góc là hiệu ứng duy nhất của Dux đáng làm trong GDI, vì nó không chạm font và không cần tính lại layout.

```
Trong kho CustomizeWindows, thêm chuyển động bo góc cho trạng thái hover của cửa sổ Cài đặt và bảng Điều khiển nhanh.

Yêu cầu:
- Khi con trỏ vào, bán kính bo góc chạy từ giá trị hiện tại tới giá trị hover trong 450 ms theo đường cong spring. Khi con trỏ ra, chạy ngược lại.
- Chỉ đổi bán kính, màu nền và màu viền. Không scale, không đổi vị trí, không vẽ bóng có blur.
- Đọc SystemParametersInfo với SPI_GETCLIENTAREAANIMATION. Khi người dùng đã tắt animation, đổi trạng thái tức thì, không chạy bộ đếm thời gian nào.
- Bộ đếm thời gian chỉ sống trong lúc có phần tử đang chuyển động. Khi mọi phần tử đã tới trạng thái cuối, hủy bộ đếm và quay lại chờ sự kiện.
- Mỗi khung chỉ invalidate rect của phần tử đang chuyển động.
- Nếu một khung vẽ không kịp, bỏ khung đó và nhảy tới trạng thái theo thời gian thực, không dồn khung.
- Thêm unit test cho hàm nội suy spring: giá trị tại thời điểm 0, tại thời điểm cuối, và tính đơn điệu khi đảo chiều giữa đường.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Điều kiện xong.** Ba kiểm tra đạt. Có ca UI-17 cho chuyển động và UI-18 cho trường hợp người dùng tắt animation. Trên máy thật, chuyển động không giật ở 100% và 200% DPI. Không có bộ đếm thời gian nào còn chạy khi con trỏ đứng yên, xác nhận bằng ca PF-02.

Nếu đo thấy không kịp 16 ms cho một thẻ lớn, hạ phương án về đổi trạng thái tức thì và ghi lý do vào kế hoạch, thay vì giữ chuyển động bị giật.

## Giai đoạn 5 — Đo lại tài nguyên

```
Trong kho CustomizeWindows, đo lại tài nguyên sau khi thêm hover và tooltip, rồi ghi kết quả vào tài liệu.

Yêu cầu:
- Chạy PF-01, PF-02 và PF-06 theo đúng quy trình trong docs/plans/kiem-thu-qa-ba.md, dùng công cụ đo có trong tools/.
- Đo PF-02 ở ba trạng thái: con trỏ đứng yên ngoài cửa sổ, con trỏ rê liên tục qua các mục, và trong lúc chuyển động bo góc đang chạy.
- So với mốc đã ghi trước khi thêm hover. Mốc RAM khi ở khay là 15 MiB riêng cư trú và 25 MiB đã cam kết.
- Ghi số bản dựng Windows, cấu hình máy và dữ liệu thô vào docs/benchmarks/.
- Nếu vượt mốc, ghi rõ phần nào gây tăng và đề xuất cắt, thay vì nới mốc.

Chạy cargo fmt, clippy và test theo CONTRIBUTING.md. Cập nhật mục liên quan trong docs/plans/ke-hoach-trien-khai.md và docs/plans/kiem-thu-qa-ba.md nếu hành vi hoặc điều kiện hỗ trợ đổi.
```

**Điều kiện xong.** Có dữ liệu thô trong `docs/benchmarks/` và kết luận đạt hoặc không đạt cho từng mốc. Kích thước bản Release ghi lại cùng phần tăng do manifest, icon và mã tooltip.

## Ca QA cần thêm

Năm ca dưới đây chưa có trong [bộ ca QA và BA](./kiem-thu-qa-ba.md), đánh số tiếp theo UI-13. Giai đoạn nào thêm hành vi thì giai đoạn đó viết ca tương ứng.

| Mã | Thao tác | Kết quả mong đợi |
|---|---|---|
| UI-14 | Rê qua từng nút chỉ-biểu-tượng trên thanh Desktop và trong bảng Điều khiển nhanh. Tắt Chế độ Desktop rồi kiểm tra cửa sổ còn lại. | Tooltip hiện đúng tên từng nút. Âm lượng và pin hiện giá trị hiện tại. Không còn cửa sổ tooltip sau khi tắt. |
| UI-15 | Rê qua mục thanh bên và chip trong cửa sổ Cài đặt, gồm mục đang chọn. Thu gọn thanh bên rồi rê lại. Thử ở chế độ tương phản cao. | Mục đang trỏ sáng lên, mục đang chọn vẫn phân biệt được. Mục bị bỏ qua khi Tab không nhận hover. Tương phản cao dùng màu hệ thống. |
| UI-16 | Rê nhanh qua nhiều thẻ, ra khỏi cửa sổ, chuyển cửa sổ khác lên trước. | Chỉ một thẻ sáng tại một thời điểm. Không thẻ nào sáng sau khi con trỏ rời cửa sổ hoặc cửa sổ mất tiêu điểm. Không nháy. |
| UI-17 | Rê vào rồi rời ngay giữa lúc chuyển động đang chạy, ở DPI 100% và 200%. | Chuyển động đảo chiều mượt từ vị trí hiện tại, không nhảy giật. Không có phần tử nào kẹt ở trạng thái giữa. |
| UI-18 | Tắt animation trong Windows, rồi rê qua mục thanh bên, chip và thẻ. | Trạng thái đổi tức thì. Không có bộ đếm thời gian nào chạy, xác nhận bằng mức CPU của PF-02. |
