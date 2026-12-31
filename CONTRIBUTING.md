# Quy ước đóng góp

Luồng dự án dùng `main` làm nhánh tích hợp, nhánh công việc ngắn và pull request nhỏ. Người duy trì cấu hình các kiểm tra bắt buộc và bảo vệ `main` trên dịch vụ Git khi kho từ xa được thiết lập. [Tài liệu Git về nhánh theo chủ đề](https://git-scm.com/docs/gitworkflows)

## Tạo nhánh

Tạo nhánh từ `main` mới nhất. Dùng chữ thường, nối các từ bằng dấu gạch ngang. Mỗi nhánh xử lý một thay đổi có thể xem xét và kiểm thử.

| Nhánh | Ví dụ |
|---|---|
| `feat/<chu-de>` | `feat/taskbar-presets` |
| `fix/<chu-de>` | `fix/restore-after-explorer-restart` |
| `docs/<chu-de>` | `docs/update-installation` |
| `test/<chu-de>` | `test/taskbar-rollback` |
| `refactor/<chu-de>` | `refactor/win32-handle-lifetime` |
| `chore/<chu-de>` | `chore/update-windows-bindings` |

Sau khi đã có kho Git và remote `origin`, ví dụ tạo nhánh và đăng nhánh để mở PR:

```powershell
git switch main
git pull --ff-only origin main
git switch -c feat/taskbar-presets

# Sau khi commit thay đổi trên nhánh:
git push -u origin feat/taskbar-presets
```

Xóa nhánh công việc sau khi PR đã hợp nhất và nhóm không còn dùng nhánh đó. Bản sửa phát hành đi qua cùng quy trình PR. Chỉ mở nhánh bảo trì khi thực sự có dòng phát hành cần hỗ trợ riêng.

## Giấy phép đóng góp

Mã mới do bạn viết cho CustomizeWindows được đóng góp theo [GPL-3.0-only](LICENSE). Khi dùng lại mã ngoài, kể cả chuyển từ C++ sang Rust, hãy kiểm tra quyền phân phối cùng GPLv3 ở đúng phiên bản và từng tệp. Giữ thông báo bản quyền và điều khoản gốc. Ghi rõ nguồn, commit, tệp gốc, tệp đích, nội dung và ngày sửa. Xem [hướng dẫn tái sử dụng](docs/plans/nghien-cuu-tai-su-dung.md).

## Commit

Dùng [Conventional Commits 1.0.0](https://www.conventionalcommits.org/en/v1.0.0/). Scope tùy chọn và phản ánh phần thay đổi, chẳng hạn `taskbar`, `explorer`, `restore`, `tray`, `qa` hoặc `release`. Một commit mô tả một thay đổi. Thêm nội dung commit khi cần giải thích cách khôi phục, tác động tương thích hoặc lý do chọn phương án.

```text
feat(taskbar): add compact and work presets
fix(restore): preserve the first baseline across preset changes
test(explorer): verify unavailable builds keep the default appearance
docs(install): document verification of the signed installer
```

Dùng `!` hoặc footer `BREAKING CHANGE:` cho thay đổi phá tương thích. Ghi tác động và cách chuyển đổi nếu ảnh hưởng dữ liệu khôi phục, định dạng cài đặt hoặc hệ điều hành được hỗ trợ. Giữ `Cargo.lock` đồng bộ với thay đổi phụ thuộc sau khi workspace Rust được tạo.

## Pull request và hợp nhất

1. Đặt tiêu đề PR theo cùng quy ước commit. Nêu thay đổi nhìn thấy được hoặc lý do sửa.
2. Liên kết issue, yêu cầu hoặc ca QA/BA liên quan nếu có. Với thay đổi giao diện, đính kèm ảnh phù hợp. Với thay đổi Win32 hay Explorer, ghi bản Windows, bản dựng hoặc KB và cách khôi phục đã kiểm tra.
3. Chạy kiểm tra phù hợp trước khi đưa PR ra duyệt. Ghi kết quả thật và nêu ca chưa chạy cùng lý do. Thay đổi chỉ có tài liệu cần kiểm tra liên kết và sự nhất quán với kế hoạch.
4. Dùng squash merge theo mặc định. Dùng tiêu đề PR làm tiêu đề commit trên `main`. Nếu có cộng tác viên, yêu cầu một lượt review trước khi hợp nhất. Với kho do một người quản lý, lưu kết quả tự rà soát theo checklist. Điều kiện QA/BA và chữ ký của bản phát hành áp dụng riêng theo [quy trình phát hành](docs/releasing.md).

### Checklist PR

- [ ] Ghi mục tiêu, phạm vi và bằng chứng kiểm thử.
- [ ] Xác nhận áp dụng và khôi phục nếu PR thay đổi thiết lập Windows.
- [ ] Xác nhận hành vi ở bản dựng đã kiểm chứng và bản không khả dụng nếu PR chạm vào mod Explorer.
- [ ] Ghi tác động đến tài nguyên và phụ thuộc nếu có.
- [ ] Nếu dùng mã hoặc tài sản bên ngoài, ghi nguồn và giấy phép, kèm các thông báo cần phân phối.
- [ ] Cập nhật tài liệu hoặc ca QA/BA bị ảnh hưởng.

### Kiểm tra mã nguồn trên Windows

Chạy từ thư mục gốc sau khi `Cargo.toml` và `Cargo.lock` đã có. Dùng toolchain của dự án theo [hướng dẫn thiết lập](docs/installation.md).

```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked --target x86_64-pc-windows-msvc -- -D warnings
cargo test --workspace --locked --target x86_64-pc-windows-msvc
```

Các lệnh Cargo là kiểm tra mã nguồn. Dùng [bộ ca QA/BA](docs/plans/kiem-thu-qa-ba.md) để xác nhận thao tác thật trên Taskbar, Explorer, khay hệ thống và bộ cài.
