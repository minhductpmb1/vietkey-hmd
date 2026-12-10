# VietKey HMD

Bộ gõ tiếng Việt viết bằng Rust cho Windows 10 và Windows 11 x64. Ứng dụng hỗ trợ Telex, VNI và văn bản Unicode. Cửa sổ cài đặt là một thẻ kính nhỏ gọn, bo tròn, điểm nhấn xanh dương, vẽ khử răng cưa bằng GDI+ có sẵn trong Windows. Hiệu ứng Desktop Acrylic có trên Windows 11 phiên bản 22H2 trở lên. [Tài liệu Desktop Acrylic của Microsoft](https://learn.microsoft.com/en-us/windows/win32/api/dwmapi/ne-dwmapi-dwm_systembackdrop_type)

## Cài đặt và sử dụng

1. Mở [VietKey-HMD-Setup-0.4.0-x64.msi](https://github.com/minhductpmb1/vietkey-hmd/releases/latest/download/VietKey-HMD-Setup-0.4.0-x64.msi). Gói MSI cài cho tài khoản Windows hiện tại và tạo lối tắt trong Start. Nếu đang dùng bản cài cũ, hãy chọn **Thoát** trước khi nâng cấp.
2. Mở **VietKey HMD** từ Start. Ô lớn bên trái cho biết trạng thái: **Vi** là tiếng Việt, **En** là tiếng Anh. Chọn **Telex** hoặc **VNI** ở hàng dưới rồi gõ thử trong ô bên phải.
3. Nhấn **Ctrl + Shift + F8**, bấm nút nguồn tròn ở giữa, hoặc dùng menu chuột phải ở khay hệ thống để chuyển Việt/Anh.
4. Thanh trượt **hòa — hoà** chọn vị trí dấu thanh: bấm bên trái cho kiểu cổ điển, bên phải cho kiểu hiện đại.
5. Các nút tròn góc phải: **ghim** giữ cửa sổ luôn ở trên cùng, **bánh răng** mở menu (khởi động cùng Windows, giới thiệu, thoát), **−** thu nhỏ, **×** hoặc phím **Esc** ẩn xuống khay mà bộ gõ vẫn chạy. Rê chuột lên nút để xem gợi ý ở dòng phụ.
6. Kéo cửa sổ từ chỗ trống bất kỳ; vị trí được nhớ cho lần mở sau và luôn được kéo về trong màn hình. Bấm chuột phải vào chỗ trống cũng mở menu.
7. **Khởi động cùng Windows** trong menu bánh răng mặc định tắt và áp dụng cho tài khoản Windows hiện tại.

Bạn cũng có thể chạy trực tiếp [VietKey-HMD-0.4.0.exe](https://github.com/minhductpmb1/vietkey-hmd/releases/latest/download/VietKey-HMD-0.4.0.exe). Với bản chạy trực tiếp, hãy tắt rồi bật lại tùy chọn khởi động nếu bạn chuyển EXE sang vị trí khác. Bản phát hành này chưa ký số.

## Cách gõ

| Nội dung | Telex | VNI |
| --- | --- | --- |
| Sắc, huyền, hỏi, ngã, nặng | `s f r x j` | `1 2 3 4 5` |
| â, ê, ô | `aa ee oo` | `a6 e6 o6` |
| ă, ơ, ư | `aw ow uw` | `a8 o7 u7` |
| ươ, đ | `uow dd` | `uo7 d9` |
| Bỏ dấu trong từ đang gõ | `z` | `0` |
| **tiếng Việt** | `tieengs Vieetj` | `tie6ng1 Vie6t5` |

**Cổ điển** dùng *hòa, khỏe, thủy* và **Hiện đại** dùng *hoà, khoẻ, thuỷ*. Nhấn lại ngay phím tạo dấu để nhập ký tự đó theo nghĩa đen, ví dụ Telex `ass` thành `as`.

VietKey HMD phù hợp với ô nhập văn bản hỗ trợ phím Backspace và Unicode. Ứng dụng mở với quyền quản trị có thể chặn ký tự do bộ gõ gửi. [Giới hạn của SendInput trong Windows](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-sendinput)

Để gỡ bản MSI, chọn **Thoát** trong VietKey HMD rồi mở **Settings → Apps → Installed apps** và gỡ **VietKey HMD**.

## Giới thiệu

Tác giả: **Hà Minh Đức** · Điện thoại: 0966801928

Thông tin này cũng có trong mục **Giới thiệu** ở menu bánh răng của ứng dụng.

## Biên dịch

Cần Rust với đích `x86_64-pc-windows-msvc`, MSVC Build Tools và Windows SDK.

```powershell
cargo test --locked
cargo clippy --locked --all-targets -- -D warnings
.\scripts\build-installer.ps1
```

Script tạo MSI và EXE trong `dist`. Thêm `-Offline` khi Cargo đã có các gói phụ thuộc trong bộ nhớ đệm.
