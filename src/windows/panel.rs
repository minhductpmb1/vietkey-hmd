//! Cửa sổ cài đặt dạng thẻ kính nhỏ gọn.
//!
//! Mọi hình khối và chữ được vẽ bằng GDI+ (có sẵn trong Windows) vào bộ đệm
//! 32-bit có kênh alpha, nên viền bo tròn mượt và nền Acrylic hiện xuyên qua.
//! Các nút vẫn là cửa sổ con thật để giữ thứ tự Tab, phím Space/Enter và trình
//! đọc màn hình.

use std::cell::Cell;
use std::mem::size_of;
use std::ptr::{null, null_mut};

use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus as gp;
use windows_sys::Win32::UI::Accessibility::{HCF_HIGHCONTRASTON, HIGHCONTRASTW};
use windows_sys::Win32::UI::Controls::*;

use super::*;

const WIDTH: i32 = 460;
const HEIGHT: i32 = 172;
const STYLE: u32 = WS_POPUP | WS_THICKFRAME | WS_MINIMIZEBOX | WS_CLIPCHILDREN;

const POWER: usize = 201;
const TELEX: usize = 202;
const VNI: usize = 203;
const PLACEMENT: usize = 204;
const PRACTICE: usize = 205;
const PIN: usize = 206;
const MORE: usize = 207;
const MINIMIZE: usize = 208;
const HIDE: usize = 209;

const MENU_STARTUP: usize = 301;
const MENU_HIDE: usize = 302;
const MENU_QUIT: usize = 303;
const MENU_ABOUT: usize = 304;

/// PixelFormat32bppPARGB: cùng bố cục với DIB mà DWM dùng cho vùng kính.
const PARGB: i32 = 0x000E_200B;

const FIELD: COLORREF = rgb(24, 29, 38);
const INK: COLORREF = rgb(244, 247, 251);
const INK_MUTED: COLORREF = rgb(184, 192, 206);

#[derive(Clone, Copy)]
struct Bounds(i32, i32, i32, i32);

const TILE: Bounds = Bounds(14, 14, 64, 64);
const CHIP: Bounds = Bounds(90, 16, 0, 20);
const TITLE: Bounds = Bounds(90, 39, 356, 22);
const SUBTITLE: Bounds = Bounds(90, 60, 356, 18);
const FIELD_PILL: Bounds = Bounds(258, 124, 188, 32);
const KEYBOARD: Bounds = Bounds(230, 124, 24, 32);

/// Thứ tự trong mảng là thứ tự phím Tab.
const CONTROLS: [(usize, *const u16, Bounds); 9] = [
    (POWER, w!("Tiếng Việt"), Bounds(84, 120, 40, 40)),
    (TELEX, w!("Kiểu gõ Telex"), Bounds(14, 124, 62, 32)),
    (VNI, w!("Kiểu gõ VNI"), Bounds(132, 124, 62, 32)),
    (PRACTICE, w!(""), Bounds(274, 130, 160, 20)),
    (PLACEMENT, w!("Vị trí dấu thanh"), Bounds(14, 90, 432, 22)),
    (PIN, w!("Ghim trên cùng"), Bounds(322, 14, 28, 28)),
    (MORE, w!("Tùy chọn khác"), Bounds(354, 14, 28, 28)),
    (MINIMIZE, w!("Thu nhỏ"), Bounds(386, 14, 28, 28)),
    (HIDE, w!("Ẩn xuống khay hệ thống"), Bounds(418, 14, 28, 28)),
];

thread_local! {
    static GLASS: Cell<bool> = const { Cell::new(false) };
    static HIGH_CONTRAST: Cell<bool> = const { Cell::new(false) };
    static SAVE_FAILED: Cell<bool> = const { Cell::new(false) };
    static STARTUP_ENABLED: Cell<Option<bool>> = const { Cell::new(None) };
    static CHROME: Cell<(HFONT, HBRUSH)> = const { Cell::new((null_mut(), null_mut())) };
    static HOVER: Cell<usize> = const { Cell::new(0) };
    static GDIPLUS: Cell<usize> = const { Cell::new(0) };
    static FAMILIES: Cell<[*mut gp::GpFontFamily; 3]> = const { Cell::new([null_mut(); 3]) };
}

const fn rgb(r: u8, g: u8, b: u8) -> COLORREF {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}

const fn argb(a: u8, r: u8, g: u8, b: u8) -> u32 {
    (a as u32) << 24 | (r as u32) << 16 | (g as u32) << 8 | b as u32
}

fn from_colorref(color: COLORREF, alpha: u8) -> u32 {
    (alpha as u32) << 24 | (color & 0xff) << 16 | (color & 0xff00) | (color >> 16) & 0xff
}

fn system(index: SYS_COLOR_INDEX) -> u32 {
    from_colorref(unsafe { GetSysColor(index) }, 255)
}

fn unit(value: i32, dpi: u32) -> i32 {
    (value * dpi as i32 + 48) / 96
}

fn rect(Bounds(x, y, width, height): Bounds, dpi: u32) -> RECT {
    RECT {
        left: unit(x, dpi),
        top: unit(y, dpi),
        right: unit(x + width, dpi),
        bottom: unit(y + height, dpi),
    }
}

fn area(Bounds(x, y, width, height): Bounds) -> gp::RectF {
    gp::RectF {
        X: x as f32,
        Y: y as f32,
        Width: width as f32,
        Height: height as f32,
    }
}

fn inflate(r: gp::RectF, by: f32) -> gp::RectF {
    gp::RectF {
        X: r.X - by,
        Y: r.Y - by,
        Width: r.Width + 2.0 * by,
        Height: r.Height + 2.0 * by,
    }
}

fn bounds_of(id: usize) -> Bounds {
    CONTROLS
        .iter()
        .find(|(control, _, _)| *control == id)
        .map_or(Bounds(0, 0, 0, 0), |&(_, _, bounds)| bounds)
}

fn gdi_font(size: i32, weight: i32, dpi: u32) -> HFONT {
    unsafe {
        CreateFontW(
            -unit(size, dpi),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            u32::from(DEFAULT_CHARSET),
            0,
            0,
            u32::from(CLEARTYPE_QUALITY),
            0,
            w!("Segoe UI"),
        )
    }
}

fn use_system_colors() -> bool {
    let mut hc = HIGHCONTRASTW {
        cbSize: size_of::<HIGHCONTRASTW>() as u32,
        ..Default::default()
    };
    unsafe {
        SystemParametersInfoW(
            SPI_GETHIGHCONTRAST,
            hc.cbSize,
            (&mut hc as *mut HIGHCONTRASTW).cast(),
            0,
        ) != 0
            && hc.dwFlags & HCF_HIGHCONTRASTON != 0
    }
}

// ---------------------------------------------------------------------------
// Màu sắc

#[derive(Clone, Copy)]
struct Palette {
    top: u32,
    bottom: u32,
    rim: u32,
    text: u32,
    muted: u32,
    accent: u32,
    accent_deep: u32,
    on_accent: u32,
    chip: u32,
    control: u32,
    control_hover: u32,
    control_pressed: u32,
    edge: u32,
    track: u32,
    field: u32,
    danger: u32,
    focus: u32,
}

fn palette() -> Palette {
    if HIGH_CONTRAST.get() {
        let window = system(COLOR_WINDOW);
        let text = system(COLOR_WINDOWTEXT);
        let highlight = system(COLOR_HIGHLIGHT);
        return Palette {
            top: window,
            bottom: window,
            rim: text,
            text,
            muted: system(COLOR_GRAYTEXT),
            accent: highlight,
            accent_deep: highlight,
            on_accent: system(COLOR_HIGHLIGHTTEXT),
            chip: text,
            control: system(COLOR_BTNFACE),
            control_hover: system(COLOR_BTNFACE),
            control_pressed: system(COLOR_BTNFACE),
            edge: system(COLOR_BTNTEXT),
            track: text,
            field: window,
            danger: highlight,
            focus: text,
        };
    }
    let glass = GLASS.get();
    Palette {
        top: if glass {
            argb(150, 46, 52, 64)
        } else {
            argb(255, 70, 78, 92)
        },
        bottom: if glass {
            argb(205, 18, 21, 28)
        } else {
            argb(255, 30, 35, 45)
        },
        rim: argb(56, 255, 255, 255),
        text: from_colorref(INK, 255),
        muted: from_colorref(INK_MUTED, 255),
        accent: argb(255, 72, 160, 255),
        accent_deep: argb(255, 34, 104, 222),
        on_accent: argb(255, 255, 255, 255),
        chip: argb(255, 112, 210, 255),
        control: argb(30, 255, 255, 255),
        control_hover: argb(54, 255, 255, 255),
        control_pressed: argb(16, 255, 255, 255),
        edge: argb(64, 255, 255, 255),
        track: argb(78, 255, 255, 255),
        field: from_colorref(FIELD, 255),
        danger: argb(230, 210, 48, 60),
        focus: argb(235, 255, 255, 255),
    }
}

// ---------------------------------------------------------------------------
// GDI+

fn start_gdiplus() {
    let input = gp::GdiplusStartupInput {
        GdiplusVersion: 1,
        ..Default::default()
    };
    let mut token = 0;
    let mut output = gp::GdiplusStartupOutput::default();
    if unsafe { gp::GdiplusStartup(&mut token, &input, &mut output) } != 0 {
        return;
    }
    GDIPLUS.set(token);
    let family = |name: *const u16| {
        let mut family = null_mut();
        unsafe { gp::GdipCreateFontFamilyFromName(name, null_mut(), &mut family) };
        family
    };
    FAMILIES.set([
        family(w!("Segoe UI")),
        family(w!("Segoe UI Semibold")),
        family(w!("Segoe MDL2 Assets")),
    ]);
}

fn stop_gdiplus() {
    for family in FAMILIES.replace([null_mut(); 3]) {
        if !family.is_null() {
            unsafe { gp::GdipDeleteFontFamily(family) };
        }
    }
    let token = GDIPLUS.replace(0);
    if token != 0 {
        unsafe { gp::GdiplusShutdown(token) };
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Face {
    Regular,
    Semibold,
    Icons,
}

#[derive(Clone, Copy)]
enum Align {
    Near,
    Center,
    Far,
}

struct Gfx {
    g: *mut gp::GpGraphics,
    pal: Palette,
}

impl Gfx {
    fn path(r: gp::RectF, radius: f32) -> *mut gp::GpPath {
        let radius = radius.min(r.Width / 2.0).min(r.Height / 2.0);
        let mut path = null_mut();
        unsafe {
            gp::GdipCreatePath(gp::FillModeAlternate, &mut path);
            if path.is_null() {
                return path;
            }
            if radius <= 0.0 {
                gp::GdipAddPathRectangle(path, r.X, r.Y, r.Width, r.Height);
            } else {
                let d = radius * 2.0;
                let (right, bottom) = (r.X + r.Width - d, r.Y + r.Height - d);
                gp::GdipAddPathArc(path, r.X, r.Y, d, d, 180.0, 90.0);
                gp::GdipAddPathArc(path, right, r.Y, d, d, 270.0, 90.0);
                gp::GdipAddPathArc(path, right, bottom, d, d, 0.0, 90.0);
                gp::GdipAddPathArc(path, r.X, bottom, d, d, 90.0, 90.0);
            }
            gp::GdipClosePathFigure(path);
        }
        path
    }

    fn with_brush(brush: *mut gp::GpBrush, paint: impl FnOnce(*mut gp::GpBrush)) {
        if !brush.is_null() {
            paint(brush);
            unsafe { gp::GdipDeleteBrush(brush) };
        }
    }

    fn solid(color: u32) -> *mut gp::GpBrush {
        let mut brush = null_mut();
        unsafe { gp::GdipCreateSolidFill(color, &mut brush) };
        brush.cast()
    }

    fn gradient(r: gp::RectF, top: u32, bottom: u32) -> *mut gp::GpBrush {
        if top == bottom {
            return Self::solid(top);
        }
        // Mở rộng 1px để tránh đường viền lặp lại ở mép gradient.
        let span = inflate(r, 1.0);
        let mut brush = null_mut();
        unsafe {
            gp::GdipCreateLineBrushFromRect(
                &span,
                top,
                bottom,
                gp::LinearGradientModeVertical,
                gp::WrapModeTileFlipXY,
                &mut brush,
            )
        };
        brush.cast()
    }

    fn fill(&self, r: gp::RectF, radius: f32, top: u32, bottom: u32) {
        let path = Self::path(r, radius);
        if path.is_null() {
            return;
        }
        Self::with_brush(Self::gradient(r, top, bottom), |brush| unsafe {
            gp::GdipFillPath(self.g, brush, path);
        });
        unsafe { gp::GdipDeletePath(path) };
    }

    fn stroke(&self, r: gp::RectF, radius: f32, color: u32, width: f32) {
        let path = Self::path(r, radius);
        let mut pen = null_mut();
        unsafe {
            gp::GdipCreatePen1(color, width, gp::UnitWorld, &mut pen);
            if !pen.is_null() && !path.is_null() {
                gp::GdipDrawPath(self.g, pen, path);
            }
            if !pen.is_null() {
                gp::GdipDeletePen(pen);
            }
            if !path.is_null() {
                gp::GdipDeletePath(path);
            }
        }
    }

    fn circle(&self, cx: f32, cy: f32, radius: f32, color: u32) {
        Self::with_brush(Self::solid(color), |brush| unsafe {
            gp::GdipFillEllipse(
                self.g,
                brush,
                cx - radius,
                cy - radius,
                radius * 2.0,
                radius * 2.0,
            );
        });
    }

    fn focus_ring(&self, r: gp::RectF, radius: f32) {
        self.stroke(inflate(r, 2.5), radius + 2.5, self.pal.focus, 1.5);
    }

    fn text(&self, label: &str, r: gp::RectF, size: f32, face: Face, color: u32, align: Align) {
        let families = FAMILIES.get();
        let (family, style) = match face {
            Face::Regular => (families[0], gp::FontStyleRegular),
            Face::Semibold if !families[1].is_null() => (families[1], gp::FontStyleRegular),
            Face::Semibold => (families[0], gp::FontStyleBold),
            Face::Icons => (families[2], gp::FontStyleRegular),
        };
        if family.is_null() {
            return;
        }
        let wide: Vec<u16> = label.encode_utf16().collect();
        unsafe {
            let mut font = null_mut();
            let mut format = null_mut();
            gp::GdipCreateFont(family, size, style, gp::UnitPixel, &mut font);
            gp::GdipCreateStringFormat(gp::StringFormatFlagsNoWrap, 0, &mut format);
            if !font.is_null() && !format.is_null() {
                gp::GdipSetStringFormatAlign(
                    format,
                    match align {
                        Align::Near => gp::StringAlignmentNear,
                        Align::Center => gp::StringAlignmentCenter,
                        Align::Far => gp::StringAlignmentFar,
                    },
                );
                gp::GdipSetStringFormatLineAlign(format, gp::StringAlignmentCenter);
                gp::GdipSetStringFormatTrimming(format, gp::StringTrimmingEllipsisCharacter);
                Self::with_brush(Self::solid(color), |brush| {
                    gp::GdipDrawString(
                        self.g,
                        wide.as_ptr(),
                        wide.len() as i32,
                        font,
                        &r,
                        format,
                        brush,
                    );
                });
            }
            if !format.is_null() {
                gp::GdipDeleteStringFormat(format);
            }
            if !font.is_null() {
                gp::GdipDeleteFont(font);
            }
        }
    }

    /// Biểu tượng Segoe MDL2 Assets, có ký tự thay thế nếu thiếu phông.
    fn icon(&self, glyph: char, fallback: &str, r: gp::RectF, size: f32, color: u32) {
        if FAMILIES.get()[2].is_null() {
            self.text(fallback, r, size + 2.0, Face::Semibold, color, Align::Center);
        } else {
            let mut buffer = [0u8; 4];
            self.text(
                glyph.encode_utf8(&mut buffer),
                r,
                size,
                Face::Icons,
                color,
                Align::Center,
            );
        }
    }
}

/// Vẽ `area` (toạ độ của `hdc`) vào bộ đệm ARGB. `origin` là vị trí góc trái
/// trên của cửa sổ đang vẽ trong toạ độ của bảng, nên hàm vẽ luôn dùng toạ độ
/// logic 96 DPI của bảng và nền khớp liền mạch giữa bảng và các nút.
fn render(hdc: HDC, area: &RECT, origin: POINT, dpi: u32, draw: impl FnOnce(&Gfx)) {
    let width = area.right - area.left;
    let height = area.bottom - area.top;
    if width <= 0 || height <= 0 || GDIPLUS.get() == 0 {
        return;
    }
    unsafe {
        let mut buffer_dc = null_mut();
        let buffer = BeginBufferedPaint(hdc, area, BPBF_TOPDOWNDIB, null(), &mut buffer_dc);
        if buffer == 0 {
            return;
        }
        let mut bits = null_mut();
        let mut stride = 0;
        if GetBufferedPaintBits(buffer, &mut bits, &mut stride) >= 0 && stride >= width {
            let mut bitmap = null_mut();
            gp::GdipCreateBitmapFromScan0(width, height, stride * 4, PARGB, bits.cast(), &mut bitmap);
            if !bitmap.is_null() {
                let mut g = null_mut();
                gp::GdipGetImageGraphicsContext(bitmap.cast(), &mut g);
                if !g.is_null() {
                    let scale = dpi as f32 / 96.0;
                    gp::GdipGraphicsClear(g, 0);
                    gp::GdipTranslateWorldTransform(
                        g,
                        -(area.left + origin.x) as f32,
                        -(area.top + origin.y) as f32,
                        gp::MatrixOrderPrepend,
                    );
                    gp::GdipScaleWorldTransform(g, scale, scale, gp::MatrixOrderPrepend);
                    gp::GdipSetSmoothingMode(g, gp::SmoothingModeAntiAlias);
                    gp::GdipSetPixelOffsetMode(g, gp::PixelOffsetModeHalf);
                    gp::GdipSetTextRenderingHint(g, gp::TextRenderingHintAntiAliasGridFit);
                    draw(&Gfx { g, pal: palette() });
                    gp::GdipDeleteGraphics(g);
                }
                gp::GdipDisposeImage(bitmap.cast());
            }
        }
        EndBufferedPaint(buffer, 1);
    }
}

// ---------------------------------------------------------------------------
// Cửa sổ

fn configure_backdrop(hwnd: HWND) {
    let high_contrast = use_system_colors();
    HIGH_CONTRAST.set(high_contrast);
    let kind = if high_contrast {
        DWMSBT_NONE
    } else {
        DWMSBT_TRANSIENTWINDOW
    };
    let dark = i32::from(!high_contrast);
    let enabled = unsafe {
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE as u32,
            (&dark as *const i32).cast(),
            size_of::<i32>() as u32,
        );
        let corner = DWMWCP_ROUND;
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE as u32,
            (&corner as *const DWM_WINDOW_CORNER_PREFERENCE).cast(),
            size_of_val(&corner) as u32,
        );
        let border = if high_contrast {
            DWMWA_COLOR_DEFAULT
        } else {
            DWMWA_COLOR_NONE
        };
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR as u32,
            (&border as *const u32).cast(),
            size_of_val(&border) as u32,
        );
        DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE as u32,
            (&kind as *const i32).cast(),
            size_of::<i32>() as u32,
        ) >= 0
            && !high_contrast
    };
    let margin = if enabled { -1 } else { 0 };
    let margins = MARGINS {
        cxLeftWidth: margin,
        cxRightWidth: margin,
        cyTopHeight: margin,
        cyBottomHeight: margin,
    };
    let extended = unsafe { DwmExtendFrameIntoClientArea(hwnd, &margins) >= 0 };
    GLASS.set(enabled && extended);
}

fn load_position() -> Option<POINT> {
    let mut packed = 0u64;
    let mut size = size_of::<u64>() as u32;
    let status = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            SETTINGS_KEY,
            w!("Position"),
            RRF_RT_REG_QWORD,
            null_mut(),
            (&mut packed as *mut u64).cast(),
            &mut size,
        )
    };
    (status == ERROR_SUCCESS).then_some(POINT {
        x: packed as u32 as i32,
        y: (packed >> 32) as u32 as i32,
    })
}

fn save_position(hwnd: HWND) {
    let mut bounds = RECT::default();
    unsafe {
        if GetWindowRect(hwnd, &mut bounds) == 0 {
            return;
        }
        let packed = u64::from(bounds.left as u32) | u64::from(bounds.top as u32) << 32;
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            SETTINGS_KEY,
            w!("Position"),
            REG_QWORD,
            (&packed as *const u64).cast(),
            size_of::<u64>() as u32,
        );
    }
}

/// Đặt cửa sổ ở vị trí đã lưu, luôn kẹp gọn trong vùng làm việc của màn hình
/// gần nhất để không bao giờ "mất" cửa sổ khi rút bớt màn hình.
fn place(hwnd: HWND) {
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        let (width, height) = (unit(WIDTH, dpi), unit(HEIGHT, dpi));
        let saved = load_position();
        let probe = saved.map_or(RECT::default(), |p| RECT {
            left: p.x,
            top: p.y,
            right: p.x + width,
            bottom: p.y + height,
        });
        let monitor = if saved.is_some() {
            MonitorFromRect(&probe, MONITOR_DEFAULTTONEAREST)
        } else {
            MonitorFromWindow(hwnd, MONITOR_DEFAULTTOPRIMARY)
        };
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let work = if GetMonitorInfoW(monitor, &mut info) != 0 {
            info.rcWork
        } else {
            let mut work = RECT::default();
            SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut work as *mut RECT).cast(), 0);
            work
        };
        let (x, y) = match saved {
            Some(p) => (p.x, p.y),
            None => (
                work.left + (work.right - work.left - width) / 2,
                work.top + (work.bottom - work.top - height) / 2,
            ),
        };
        let x = x.min(work.right - width).max(work.left);
        let y = y.min(work.bottom - height).max(work.top);
        SetWindowPos(
            hwnd,
            null_mut(),
            x,
            y,
            width,
            height,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

pub(super) fn apply_pin(hwnd: HWND) {
    let order = if SETTINGS.get().pinned {
        HWND_TOPMOST
    } else {
        HWND_NOTOPMOST
    };
    unsafe {
        SetWindowPos(
            hwnd,
            order,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
        );
    }
}

pub(super) fn create(instance: HINSTANCE) -> HWND {
    start_gdiplus();
    unsafe {
        BufferedPaintInit();
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW | WS_EX_CONTROLPARENT,
            CLASS,
            NAME,
            STYLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            WIDTH,
            HEIGHT,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            BufferedPaintUnInit();
            stop_gdiplus();
            return hwnd;
        }
        place(hwnd);
        apply_pin(hwnd);
        configure_backdrop(hwnd);
        layout_controls(hwnd);
        refresh(hwnd, true);
        hwnd
    }
}

fn layout_controls(hwnd: HWND) {
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        for (id, _, bounds) in CONTROLS {
            let RECT {
                left,
                top,
                right,
                bottom,
            } = rect(bounds, dpi);
            MoveWindow(
                GetDlgItem(hwnd, id as i32),
                left,
                top,
                right - left,
                bottom - top,
                1,
            );
        }
        let field_font = gdi_font(14, 400, dpi);
        let brush = CreateSolidBrush(field_color());
        let (previous_font, previous_brush) = CHROME.replace((field_font, brush));
        SendMessageW(
            GetDlgItem(hwnd, PRACTICE as i32),
            WM_SETFONT,
            field_font as WPARAM,
            1,
        );
        if !previous_font.is_null() {
            DeleteObject(previous_font);
        }
        if !previous_brush.is_null() {
            DeleteObject(previous_brush);
        }
    }
}

fn field_color() -> COLORREF {
    if HIGH_CONTRAST.get() {
        unsafe { GetSysColor(COLOR_WINDOW) }
    } else {
        FIELD
    }
}

pub(super) fn refresh(hwnd: HWND, saved: bool) {
    SAVE_FAILED.set(!saved);
    let settings = SETTINGS.get();
    let names = [
        (
            POWER,
            if settings.enabled {
                w!("Tiếng Việt: đang bật")
            } else {
                w!("Tiếng Việt: đang tắt")
            },
        ),
        (
            TELEX,
            if settings.method == Method::Telex {
                w!("Kiểu gõ Telex (đang dùng)")
            } else {
                w!("Kiểu gõ Telex")
            },
        ),
        (
            VNI,
            if settings.method == Method::Vni {
                w!("Kiểu gõ VNI (đang dùng)")
            } else {
                w!("Kiểu gõ VNI")
            },
        ),
        (
            PLACEMENT,
            match settings.placement {
                Placement::Classic => w!("Vị trí dấu thanh: cổ điển, hòa"),
                Placement::Modern => w!("Vị trí dấu thanh: hiện đại, hoà"),
            },
        ),
        (
            PIN,
            if settings.pinned {
                w!("Ghim trên cùng: đang bật")
            } else {
                w!("Ghim trên cùng: đang tắt")
            },
        ),
    ];
    unsafe {
        for (id, name) in names {
            SetWindowTextW(GetDlgItem(hwnd, id as i32), name);
        }
        InvalidateRect(hwnd, null(), 0);
        for (id, _, _) in CONTROLS {
            InvalidateRect(GetDlgItem(hwnd, id as i32), null(), 0);
        }
    }
}

pub(super) fn refresh_startup(_hwnd: HWND) {
    STARTUP_ENABLED.set(startup::enabled().ok());
}

fn invalidate_hint(hwnd: HWND) {
    let parent = unsafe { GetParent(hwnd) };
    let target = if parent.is_null() { hwnd } else { parent };
    unsafe {
        let bounds = rect(SUBTITLE, GetDpiForWindow(target));
        InvalidateRect(target, &bounds, 0);
    }
}

// ---------------------------------------------------------------------------
// Vẽ

fn draw_background(gfx: &Gfx) {
    let pal = gfx.pal;
    let whole = gp::RectF {
        X: -2.0,
        Y: -2.0,
        Width: WIDTH as f32 + 4.0,
        Height: HEIGHT as f32 + 4.0,
    };
    gfx.fill(whole, 0.0, pal.top, pal.bottom);
    let radius = if GLASS.get() { 8.0 } else { 0.0 };
    gfx.stroke(
        gp::RectF {
            X: 0.5,
            Y: 0.5,
            Width: WIDTH as f32 - 1.0,
            Height: HEIGHT as f32 - 1.0,
        },
        radius,
        pal.rim,
        1.0,
    );
}

fn hint(id: usize) -> Option<&'static str> {
    let settings = SETTINGS.get();
    Some(match id {
        POWER if settings.enabled => "Tắt tiếng Việt để gõ tiếng Anh",
        POWER => "Bật tiếng Việt",
        TELEX => "Telex: tieengs Vieetj → tiếng Việt",
        VNI => "VNI: tie6ng1 Vie6t5 → tiếng Việt",
        PLACEMENT => "Vị trí dấu: cổ điển hòa, khỏe · hiện đại hoà, khoẻ",
        PRACTICE => "Gõ thử để kiểm tra bộ gõ",
        PIN if settings.pinned => "Bỏ ghim khỏi trên cùng",
        PIN => "Ghim cửa sổ luôn ở trên cùng",
        MORE => "Khởi động cùng Windows, giới thiệu, thoát…",
        MINIMIZE => "Thu nhỏ xuống thanh tác vụ",
        HIDE => "Ẩn xuống khay · bộ gõ vẫn chạy",
        _ => return None,
    })
}

fn active_hint(hwnd: HWND) -> Option<&'static str> {
    let hovered = HOVER.get();
    if hovered != 0 {
        return hint(hovered);
    }
    unsafe {
        let focus = GetFocus();
        if !focus.is_null() && GetParent(focus) == hwnd {
            return hint(GetDlgCtrlID(focus) as usize);
        }
    }
    None
}

fn draw_panel(gfx: &Gfx, hwnd: HWND) {
    let pal = gfx.pal;
    let settings = SETTINGS.get();
    draw_background(gfx);

    // Ô biểu tượng trạng thái, giống ảnh bìa.
    let tile = area(TILE);
    let (top, bottom) = if HIGH_CONTRAST.get() {
        if settings.enabled {
            (pal.accent, pal.accent)
        } else {
            (pal.control, pal.control)
        }
    } else if settings.enabled {
        (argb(255, 92, 180, 255), argb(255, 30, 96, 210))
    } else {
        (argb(255, 104, 114, 132), argb(255, 52, 60, 76))
    };
    gfx.fill(tile, 14.0, top, bottom);
    if !HIGH_CONTRAST.get() {
        let mut sheen = tile;
        sheen.Height /= 2.0;
        gfx.fill(sheen, 14.0, argb(40, 255, 255, 255), argb(0, 255, 255, 255));
    }
    gfx.stroke(inflate(tile, -0.5), 13.5, pal.edge, 1.0);
    let tile_ink = if settings.enabled || !HIGH_CONTRAST.get() {
        pal.on_accent
    } else {
        pal.text
    };
    gfx.text(
        if settings.enabled { "Vi" } else { "En" },
        gp::RectF { Y: tile.Y - 1.0, ..tile },
        27.0,
        Face::Semibold,
        tile_ink,
        Align::Center,
    );

    // Chip kiểu gõ.
    let (label, width) = match settings.method {
        Method::Telex => ("TELEX", 56.0),
        Method::Vni => ("VNI", 42.0),
    };
    let chip = gp::RectF {
        Width: width,
        ..area(CHIP)
    };
    gfx.fill(chip, 10.0, argb(36, 112, 210, 255), argb(36, 112, 210, 255));
    gfx.stroke(inflate(chip, -0.5), 9.5, pal.chip, 1.0);
    gfx.text(label, chip, 10.5, Face::Semibold, pal.chip, Align::Center);

    // Tiêu đề và dòng phụ (hiện gợi ý khi rê chuột / di chuyển bằng Tab).
    gfx.text(
        if settings.enabled {
            "Tiếng Việt · Đang bật"
        } else {
            "Tiếng Anh · Đã tắt"
        },
        area(TITLE),
        17.0,
        Face::Semibold,
        pal.text,
        Align::Near,
    );
    let (subtitle, color) = if SAVE_FAILED.get() {
        ("Windows chưa lưu được cài đặt", pal.chip)
    } else if let Some(text) = active_hint(hwnd) {
        (text, pal.text)
    } else if HOTKEY_AVAILABLE.get() {
        ("Ctrl + Shift + F8 để chuyển Việt / Anh", pal.muted)
    } else {
        ("Chuyển Việt / Anh bằng nút nguồn hoặc khay", pal.muted)
    };
    gfx.text(subtitle, area(SUBTITLE), 12.5, Face::Regular, color, Align::Near);

    // Dải chấm trang trí và ô gõ thử.
    for index in 0..4 {
        gfx.circle(
            205.0 + index as f32 * 6.0,
            140.0,
            1.5,
            if HIGH_CONTRAST.get() {
                pal.muted
            } else {
                argb(200, 72, 160, 255)
            },
        );
    }
    gfx.icon('\u{E765}', "⌨", area(KEYBOARD), 15.0, pal.muted);
    let pill = area(FIELD_PILL);
    gfx.fill(pill, 16.0, pal.field, pal.field);
    let focused = unsafe { GetFocus() == GetDlgItem(hwnd, PRACTICE as i32) };
    gfx.stroke(
        inflate(pill, -0.5),
        15.5,
        if focused { pal.accent } else { pal.edge },
        if focused { 1.5 } else { 1.0 },
    );
}

fn paint(hwnd: HWND) {
    unsafe {
        let mut info = PAINTSTRUCT::default();
        let target = BeginPaint(hwnd, &mut info);
        let mut client = RECT::default();
        GetClientRect(hwnd, &mut client);
        render(
            target,
            &client,
            POINT::default(),
            GetDpiForWindow(hwnd),
            |gfx| draw_panel(gfx, hwnd),
        );
        EndPaint(hwnd, &info);
    }
}

fn draw_button(hwnd: HWND, item: &DRAWITEMSTRUCT) {
    let mut origin = POINT::default();
    let dpi = unsafe {
        MapWindowPoints(item.hwndItem, hwnd, &mut origin, 1);
        GetDpiForWindow(hwnd)
    };
    render(item.hDC, &item.rcItem, origin, dpi, |gfx| {
        draw_background(gfx);
        draw_control(gfx, item);
    });
}

fn draw_control(gfx: &Gfx, item: &DRAWITEMSTRUCT) {
    let pal = gfx.pal;
    let settings = SETTINGS.get();
    let id = item.CtlID as usize;
    let shape = area(bounds_of(id));
    let pressed = item.itemState & ODS_SELECTED != 0;
    let focused = item.itemState & ODS_FOCUS != 0 && item.itemState & ODS_NOFOCUSRECT == 0;
    let hovered = HOVER.get() == id;
    let surface = if pressed {
        pal.control_pressed
    } else if hovered {
        pal.control_hover
    } else {
        pal.control
    };
    let radius = shape.Height / 2.0;

    match id {
        PLACEMENT => {
            let modern = settings.placement == Placement::Modern;
            let label = |text, x, active, align| {
                gfx.text(
                    text,
                    gp::RectF {
                        X: x,
                        Width: 36.0,
                        ..shape
                    },
                    12.5,
                    if active { Face::Semibold } else { Face::Regular },
                    if active { pal.text } else { pal.muted },
                    align,
                );
            };
            label("hòa", shape.X, !modern, Align::Near);
            label("hoà", shape.X + shape.Width - 36.0, modern, Align::Far);
            let (left, right) = (shape.X + 46.0, shape.X + shape.Width - 46.0);
            let cy = shape.Y + shape.Height / 2.0;
            let track = gp::RectF {
                X: left,
                Y: cy - 2.0,
                Width: right - left,
                Height: 4.0,
            };
            gfx.fill(track, 2.0, pal.track, pal.track);
            let thumb = if modern { right } else { left };
            gfx.fill(
                gp::RectF {
                    Width: thumb - left,
                    ..track
                },
                2.0,
                pal.accent,
                pal.accent,
            );
            let size = if hovered || pressed { 8.0 } else { 7.0 };
            if !HIGH_CONTRAST.get() {
                gfx.circle(thumb, cy + 1.0, size + 1.5, argb(60, 0, 0, 0));
            }
            gfx.circle(thumb, cy, size, pal.text);
            if focused {
                let knob = gp::RectF {
                    X: thumb - size,
                    Y: cy - size,
                    Width: size * 2.0,
                    Height: size * 2.0,
                };
                gfx.focus_ring(knob, size);
            }
        }
        POWER => {
            if settings.enabled {
                let (top, bottom) = if pressed {
                    (pal.accent_deep, pal.accent_deep)
                } else {
                    (pal.accent, pal.accent_deep)
                };
                gfx.fill(shape, radius, top, bottom);
                gfx.stroke(inflate(shape, -0.75), radius, argb(120, 255, 255, 255), 1.5);
            } else {
                gfx.fill(shape, radius, surface, surface);
                gfx.stroke(inflate(shape, -0.75), radius, pal.text, 1.5);
            }
            gfx.icon(
                '\u{E7E8}',
                "⏻",
                shape,
                17.0,
                if settings.enabled {
                    pal.on_accent
                } else {
                    pal.text
                },
            );
            if focused {
                gfx.focus_ring(shape, radius);
            }
        }
        TELEX | VNI => {
            let active = (id == TELEX) == (settings.method == Method::Telex);
            if active {
                gfx.fill(shape, radius, pal.accent, pal.accent_deep);
            } else {
                gfx.fill(shape, radius, surface, surface);
                gfx.stroke(inflate(shape, -0.5), radius, pal.edge, 1.0);
            }
            gfx.text(
                if id == TELEX { "Telex" } else { "VNI" },
                shape,
                13.0,
                if active { Face::Semibold } else { Face::Regular },
                if active { pal.on_accent } else { pal.text },
                Align::Center,
            );
            if focused {
                gfx.focus_ring(shape, radius);
            }
        }
        _ => {
            let pinned = id == PIN && settings.pinned;
            let fill = if id == HIDE && (hovered || pressed) && !HIGH_CONTRAST.get() {
                pal.danger
            } else if pinned {
                if HIGH_CONTRAST.get() {
                    pal.accent
                } else {
                    argb(70, 72, 160, 255)
                }
            } else {
                surface
            };
            gfx.fill(shape, radius, fill, fill);
            gfx.stroke(
                inflate(shape, -0.5),
                radius,
                if pinned { pal.accent } else { pal.edge },
                1.0,
            );
            let (glyph, fallback) = match id {
                PIN if pinned => ('\u{E840}', "•"),
                PIN => ('\u{E718}', "•"),
                MORE => ('\u{E713}', "⋯"),
                MINIMIZE => ('\u{E921}', "−"),
                _ => ('\u{E8BB}', "×"),
            };
            let ink = if pinned && HIGH_CONTRAST.get() {
                pal.on_accent
            } else {
                pal.text
            };
            gfx.icon(glyph, fallback, shape, 11.0, ink);
            if focused {
                gfx.focus_ring(shape, radius);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Ô gõ thử

/// Vẽ bằng GDI vào bộ đệm rồi đặt alpha = 255, vì GDI không ghi kênh alpha
/// và nền ô gõ thử vốn đục.
fn opaque_surface(hdc: HDC, bounds: &RECT, paint: impl FnOnce(HDC)) {
    unsafe {
        let mut buffer_dc = null_mut();
        let buffer = BeginBufferedPaint(hdc, bounds, BPBF_TOPDOWNDIB, null(), &mut buffer_dc);
        if buffer == 0 {
            paint(hdc);
            return;
        }
        paint(buffer_dc);
        GdiFlush();
        let mut pixels = null_mut();
        let mut stride = 0;
        let width = bounds.right - bounds.left;
        if GetBufferedPaintBits(buffer, &mut pixels, &mut stride) >= 0 && stride >= width {
            for y in 0..bounds.bottom - bounds.top {
                let row =
                    std::slice::from_raw_parts_mut(pixels.add((y * stride) as usize), width as usize);
                for pixel in row {
                    pixel.rgbReserved = 255;
                }
            }
        }
        EndBufferedPaint(buffer, 1);
    }
}

unsafe extern "system" fn practice_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _data: usize,
) -> LRESULT {
    unsafe {
        match message {
            WM_PAINT => {
                let mut info = PAINTSTRUCT::default();
                let target = BeginPaint(hwnd, &mut info);
                let mut bounds = RECT::default();
                GetClientRect(hwnd, &mut bounds);
                let dpi = GetDpiForWindow(hwnd);
                opaque_surface(target, &bounds, |hdc| {
                    let brush = CreateSolidBrush(field_color());
                    FillRect(hdc, &bounds, brush);
                    DeleteObject(brush);
                    DefSubclassProc(hwnd, WM_PRINTCLIENT, hdc as WPARAM, PRF_CLIENT as LPARAM);
                    if GetWindowTextLengthW(hwnd) == 0 && GetFocus() != hwnd {
                        let font = gdi_font(14, 400, dpi);
                        let old = SelectObject(hdc, font);
                        SetTextColor(
                            hdc,
                            if HIGH_CONTRAST.get() {
                                GetSysColor(COLOR_GRAYTEXT)
                            } else {
                                INK_MUTED
                            },
                        );
                        SetBkMode(hdc, TRANSPARENT as i32);
                        let mut text = bounds;
                        text.left += unit(1, dpi);
                        DrawTextW(
                            hdc,
                            w!("Gõ thử tại đây…"),
                            -1,
                            &mut text,
                            DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_LEFT,
                        );
                        SelectObject(hdc, old);
                        DeleteObject(font);
                    }
                });
                EndPaint(hwnd, &info);
                return 0;
            }
            WM_ERASEBKGND => return 1,
            WM_NCDESTROY => {
                RemoveWindowSubclass(hwnd, Some(practice_proc), id);
            }
            _ => {}
        }
        let result = DefSubclassProc(hwnd, message, wparam, lparam);
        if matches!(message, WM_SETFOCUS | WM_KILLFOCUS) {
            InvalidateRect(hwnd, null(), 0);
            let parent = GetParent(hwnd);
            let pill = rect(FIELD_PILL, GetDpiForWindow(parent));
            InvalidateRect(parent, &pill, 0);
            invalidate_hint(hwnd);
        }
        result
    }
}

/// Theo dõi rê chuột trên các nút để tô sáng và hiện gợi ý ở dòng phụ.
unsafe extern "system" fn button_proc(
    hwnd: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    id: usize,
    _data: usize,
) -> LRESULT {
    unsafe {
        match message {
            WM_MOUSEMOVE if HOVER.get() != id => {
                HOVER.set(id);
                let mut track = TRACKMOUSEEVENT {
                    cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                    dwFlags: TME_LEAVE,
                    hwndTrack: hwnd,
                    dwHoverTime: 0,
                };
                TrackMouseEvent(&mut track);
                InvalidateRect(hwnd, null(), 0);
                invalidate_hint(hwnd);
            }
            WM_MOUSELEAVE if HOVER.get() == id => {
                HOVER.set(0);
                InvalidateRect(hwnd, null(), 0);
                invalidate_hint(hwnd);
            }
            WM_NCDESTROY => {
                if HOVER.get() == id {
                    HOVER.set(0);
                }
                RemoveWindowSubclass(hwnd, Some(button_proc), id);
            }
            _ => {}
        }
        let result = DefSubclassProc(hwnd, message, wparam, lparam);
        if matches!(message, WM_SETFOCUS | WM_KILLFOCUS) {
            invalidate_hint(hwnd);
        }
        result
    }
}

// ---------------------------------------------------------------------------
// Menu và lệnh

fn options_menu(hwnd: HWND, at: Option<POINT>) {
    refresh_startup(hwnd);
    unsafe {
        let menu = CreatePopupMenu();
        if menu.is_null() {
            return;
        }
        let startup_flags = match STARTUP_ENABLED.get() {
            Some(true) => MF_STRING | MF_CHECKED,
            Some(false) => MF_STRING,
            None => MF_STRING | MF_GRAYED,
        };
        AppendMenuW(menu, startup_flags, MENU_STARTUP, w!("Khởi động cùng Windows"));
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, MENU_ABOUT, w!("Giới thiệu"));
        AppendMenuW(menu, MF_SEPARATOR, 0, null());
        AppendMenuW(menu, MF_STRING, MENU_HIDE, w!("Ẩn xuống khay hệ thống"));
        AppendMenuW(menu, MF_STRING, MENU_QUIT, w!("Thoát VietKey HMD"));
        let (point, flags) = match at {
            Some(point) => (point, TPM_LEFTALIGN | TPM_TOPALIGN),
            None => {
                let mut button = RECT::default();
                GetWindowRect(GetDlgItem(hwnd, MORE as i32), &mut button);
                (
                    POINT {
                        x: button.right,
                        y: button.bottom + unit(4, GetDpiForWindow(hwnd)),
                    },
                    TPM_RIGHTALIGN | TPM_TOPALIGN,
                )
            }
        };
        let action = TrackPopupMenu(
            menu,
            flags | TPM_RIGHTBUTTON | TPM_RETURNCMD | TPM_NONOTIFY,
            point.x,
            point.y,
            0,
            hwnd,
            null(),
        ) as usize;
        DestroyMenu(menu);
        match action {
            MENU_STARTUP => {
                if startup::toggle().is_err() {
                    MessageBoxW(
                        hwnd,
                        w!("Không thể đổi tùy chọn khởi động cùng Windows."),
                        NAME,
                        MB_OK | MB_ICONERROR,
                    );
                }
                refresh_startup(hwnd);
            }
            MENU_ABOUT => show_about(hwnd),
            MENU_HIDE => {
                SendMessageW(hwnd, WM_CLOSE, 0, 0);
            }
            MENU_QUIT => {
                DestroyWindow(hwnd);
            }
            _ => {}
        }
    }
}

fn show_about(hwnd: HWND) {
    let text = format!(
        "VietKey HMD {}\nBộ gõ tiếng Việt Telex và VNI cho Windows\n\n\
         Tác giả: Hà Minh Đức\nĐiện thoại: 0966801928",
        env!("CARGO_PKG_VERSION")
    );
    let text: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe {
        MessageBoxW(
            hwnd,
            text.as_ptr(),
            w!("Giới thiệu VietKey HMD"),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

fn choose_placement(hwnd: HWND, control: HWND) {
    // Bấm chuột vào nửa trái/phải chọn trực tiếp; phím Space thì đảo trạng thái.
    let mut target = match SETTINGS.get().placement {
        Placement::Classic => Placement::Modern,
        Placement::Modern => Placement::Classic,
    };
    unsafe {
        let mut cursor = POINT::default();
        let mut bounds = RECT::default();
        if GetKeyState(VK_SPACE as i32) >= 0
            && GetCursorPos(&mut cursor) != 0
            && GetWindowRect(control, &mut bounds) != 0
            && PtInRect(&bounds, cursor) != 0
        {
            target = if cursor.x < (bounds.left + bounds.right) / 2 {
                Placement::Classic
            } else {
                Placement::Modern
            };
        }
    }
    if target != SETTINGS.get().placement {
        apply_settings(hwnd, |settings| settings.placement = target);
    }
}

pub(super) fn message(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> Option<LRESULT> {
    match message {
        WM_NCCALCSIZE | WM_NCPAINT => return Some(0),
        WM_NCACTIVATE => return Some(unsafe { DefWindowProcW(hwnd, message, wparam, -1) }),
        WM_NCHITTEST => unsafe {
            // Kéo được cửa sổ từ mọi chỗ trống, như một widget.
            let mut point = POINT {
                x: lparam as i16 as i32,
                y: (lparam >> 16) as i16 as i32,
            };
            ScreenToClient(hwnd, &mut point);
            let empty = ChildWindowFromPointEx(hwnd, point, CWP_SKIPINVISIBLE) == hwnd;
            return Some(if empty { HTCAPTION } else { HTCLIENT } as LRESULT);
        },
        // Không phóng to khi nhấp đúp hay kéo lên mép màn hình.
        WM_NCLBUTTONDBLCLK => return Some(0),
        WM_GETMINMAXINFO => unsafe {
            let info = &mut *(lparam as *mut MINMAXINFO);
            let dpi = GetDpiForWindow(hwnd);
            let size = POINT {
                x: unit(WIDTH, dpi),
                y: unit(HEIGHT, dpi),
            };
            info.ptMinTrackSize = size;
            info.ptMaxTrackSize = size;
            info.ptMaxSize = size;
        },
        WM_EXITSIZEMOVE => save_position(hwnd),
        WM_CONTEXTMENU => {
            let at = (lparam != -1).then_some(POINT {
                x: lparam as i16 as i32,
                y: (lparam >> 16) as i16 as i32,
            });
            options_menu(hwnd, at);
        }
        WM_CREATE => unsafe {
            let instance = (*(lparam as *const CREATESTRUCTW)).hInstance;
            for (id, title, _) in CONTROLS {
                let (class, style) = if id == PRACTICE {
                    (w!("EDIT"), ES_AUTOHSCROLL as u32)
                } else {
                    (w!("BUTTON"), BS_OWNERDRAW as u32)
                };
                let child = CreateWindowExW(
                    0,
                    class,
                    title,
                    WS_CHILD | WS_VISIBLE | WS_TABSTOP | style,
                    0,
                    0,
                    0,
                    0,
                    hwnd,
                    id as HMENU,
                    instance,
                    null(),
                );
                if child.is_null() {
                    return Some(-1);
                }
                if id == PRACTICE {
                    SendMessageW(child, EM_SETLIMITTEXT, 512, 0);
                    SetWindowSubclass(child, Some(practice_proc), id, 0);
                } else {
                    SetWindowSubclass(child, Some(button_proc), id, 0);
                }
            }
        },
        WM_COMMAND if wparam & 0xffff == IDCANCEL as usize => unsafe {
            SendMessageW(hwnd, WM_CLOSE, 0, 0);
        },
        WM_COMMAND if lparam != 0 => match wparam & 0xffff {
            POWER => toggle(hwnd),
            TELEX => apply_settings(hwnd, |settings| settings.method = Method::Telex),
            VNI => apply_settings(hwnd, |settings| settings.method = Method::Vni),
            PLACEMENT => choose_placement(hwnd, lparam as HWND),
            PIN => {
                apply_settings(hwnd, |settings| settings.pinned = !settings.pinned);
                apply_pin(hwnd);
            }
            MORE => options_menu(hwnd, None),
            MINIMIZE => unsafe {
                ShowWindow(hwnd, SW_MINIMIZE);
            },
            HIDE => unsafe {
                SendMessageW(hwnd, WM_CLOSE, 0, 0);
            },
            PRACTICE if (wparam >> 16) as u16 == EN_CHANGE as u16 => unsafe {
                InvalidateRect(lparam as HWND, null(), 0);
            },
            _ => return None,
        },
        WM_PAINT => paint(hwnd),
        WM_ERASEBKGND => return Some(1),
        WM_DRAWITEM => {
            draw_button(hwnd, unsafe { &*(lparam as *const DRAWITEMSTRUCT) });
            return Some(1);
        }
        WM_CTLCOLOREDIT => unsafe {
            let hdc = wparam as HDC;
            let high_contrast = HIGH_CONTRAST.get();
            SetTextColor(
                hdc,
                if high_contrast {
                    GetSysColor(COLOR_WINDOWTEXT)
                } else {
                    INK
                },
            );
            SetBkColor(hdc, field_color());
            return Some(CHROME.get().1 as LRESULT);
        },
        WM_DPICHANGED => unsafe {
            let bounds = &*(lparam as *const RECT);
            SetWindowPos(
                hwnd,
                null_mut(),
                bounds.left,
                bounds.top,
                bounds.right - bounds.left,
                bounds.bottom - bounds.top,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            layout_controls(hwnd);
            InvalidateRect(hwnd, null(), 0);
        },
        WM_DWMCOMPOSITIONCHANGED | WM_SETTINGCHANGE | WM_SYSCOLORCHANGE => {
            configure_backdrop(hwnd);
            layout_controls(hwnd);
            refresh(hwnd, !SAVE_FAILED.get());
        }
        WM_NCDESTROY => unsafe {
            let (field_font, brush) = CHROME.replace((null_mut(), null_mut()));
            if !field_font.is_null() {
                DeleteObject(field_font);
            }
            if !brush.is_null() {
                DeleteObject(brush);
            }
            BufferedPaintUnInit();
            stop_gdiplus();
            return None;
        },
        _ => return None,
    }
    Some(0)
}
