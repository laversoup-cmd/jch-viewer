//! Windows 后端：直接用 Win32 GDI 画到打印机 DC（或内存 DC）。
//!
//! 不引第三方 crate —— 只用 `extern "system"` 声明几个 gdi32/comdlg32 函数，
//! 避免给 GNU 工具链引入 import-library 依赖。

use crate::canvas::{Canvas, Rgb};
use crate::sheet::{draw_sheet, Sheet};
use std::ffi::c_void;

type Hdc = *mut c_void;
type Hglobal = *mut c_void;
type Hwnd = *mut c_void;
type Hinstance = *mut c_void;
type Hfont = *mut c_void;
type Hpen = *mut c_void;
type Hbrush = *mut c_void;
type Hgdiobj = *mut c_void;
type Hbitmap = *mut c_void;

#[repr(C)]
struct Rect {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
struct Size2 {
    cx: i32,
    cy: i32,
}

#[repr(C)]
struct Point2 {
    x: i32,
    y: i32,
}

#[repr(C)]
struct DocInfoW {
    cb_size: i32,
    doc_name: *const u16,
    output: *const u16,
    datatype: *const u16,
    fw_type: u32,
}

#[repr(C)]
struct PrintDlgW {
    lstruct_size: u32,
    hwnd_owner: Hwnd,
    h_dev_mode: Hglobal,
    h_dev_names: Hglobal,
    h_dc: Hdc,
    flags: u32,
    from_page: u16,
    to_page: u16,
    min_page: u16,
    max_page: u16,
    copies: u16,
    h_instance: Hinstance,
    cust_data: isize,
    print_hook: *mut c_void,
    setup_hook: *mut c_void,
    print_template_name: *const u16,
    setup_template_name: *const u16,
    h_print_template: Hglobal,
    h_setup_template: Hglobal,
}

#[repr(C)]
struct BitmapInfoHeader {
    bi_size: u32,
    bi_width: i32,
    bi_height: i32,
    bi_planes: u16,
    bi_bit_count: u16,
    bi_compression: u32,
    bi_size_image: u32,
    bi_x_pels: i32,
    bi_y_pels: i32,
    bi_clr_used: u32,
    bi_clr_important: u32,
}

#[repr(C)]
struct RgbQuad {
    b: u8,
    g: u8,
    r: u8,
    _pad: u8,
}

#[repr(C)]
struct BitmapInfo {
    header: BitmapInfoHeader,
    colors: [RgbQuad; 1],
}

#[link(name = "gdi32")]
extern "system" {
    fn CreateDCW(
        driver: *const u16,
        device: *const u16,
        port: *const u16,
        init: *const c_void,
    ) -> Hdc;
    fn DeleteDC(hdc: Hdc) -> i32;
    fn StartDocW(hdc: Hdc, di: *const DocInfoW) -> i32;
    fn EndDoc(hdc: Hdc) -> i32;
    fn StartPage(hdc: Hdc) -> i32;
    fn EndPage(hdc: Hdc) -> i32;
    fn SetMapMode(hdc: Hdc, mode: i32) -> i32;
    fn SetWindowExtEx(hdc: Hdc, x: i32, y: i32, old: *mut i32) -> i32;
    fn SetViewportExtEx(hdc: Hdc, x: i32, y: i32, old: *mut i32) -> i32;
    fn SetViewportOrgEx(hdc: Hdc, x: i32, y: i32, old: *mut i32) -> i32;
    fn GetDeviceCaps(hdc: Hdc, index: i32) -> i32;
    fn SetStretchBltMode(hdc: Hdc, mode: i32) -> i32;
    fn SetBrushOrgEx(hdc: Hdc, x: i32, y: i32, old: *mut i32) -> i32;
    fn StretchDIBits(
        hdc: Hdc,
        x_dst: i32,
        y_dst: i32,
        w_dst: i32,
        h_dst: i32,
        x_src: i32,
        y_src: i32,
        w_src: i32,
        h_src: i32,
        bits: *const c_void,
        bmi: *const BitmapInfo,
        usage: u32,
        rop: u32,
    ) -> i32;
    fn AbortDoc(hdc: Hdc) -> i32;
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike_out: u32,
        char_set: u32,
        out_precision: u32,
        clip_precision: u32,
        quality: u32,
        pitch_and_family: u32,
        face: *const u16,
    ) -> Hfont;
    fn SelectObject(hdc: Hdc, obj: Hgdiobj) -> Hgdiobj;
    fn DeleteObject(obj: Hgdiobj) -> i32;
    fn SetTextColor(hdc: Hdc, color: u32) -> u32;
    fn SetBkMode(hdc: Hdc, mode: i32) -> i32;
    fn TextOutW(hdc: Hdc, x: i32, y: i32, s: *const u16, n: i32) -> i32;
    fn GetTextExtentPoint32W(hdc: Hdc, s: *const u16, n: i32, size: *mut Size2) -> i32;
    fn CreateSolidBrush(color: u32) -> Hbrush;
    fn CreatePen(style: i32, width: i32, color: u32) -> Hpen;
    fn Rectangle(hdc: Hdc, l: i32, t: i32, r: i32, b: i32) -> i32;
    fn Polygon(hdc: Hdc, pts: *const Point2, n: i32) -> i32;
    fn Ellipse(hdc: Hdc, l: i32, t: i32, r: i32, b: i32) -> i32;
    fn MoveToEx(hdc: Hdc, x: i32, y: i32, old: *mut Point2) -> i32;
    fn LineTo(hdc: Hdc, x: i32, y: i32) -> i32;
    fn GetStockObject(index: i32) -> Hgdiobj;
    fn CreateCompatibleDC(hdc: Hdc) -> Hdc;
    fn CreateDIBSection(
        hdc: Hdc,
        bmi: *const BitmapInfo,
        usage: u32,
        bits: *mut *mut c_void,
        section: Hglobal,
        offset: u32,
    ) -> Hbitmap;
}

#[link(name = "comdlg32")]
extern "system" {
    fn PrintDlgW(pd: *mut PrintDlgW) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GlobalFree(h: Hglobal) -> Hglobal;
}

const PD_RETURNDC: u32 = 0x0000_0100;
const MM_ANISOTROPIC: i32 = 8;
const LOGPIXELSX: i32 = 88;
const LOGPIXELSY: i32 = 90;
const DIB_RGB_COLORS: u32 = 0;
const SRCCOPY: u32 = 0x00CC_0020;
/// 走 HALFTONE：彩色稿缩小时做平均，不会像默认的 COLORONCOLOR 那样直接丢像素
/// （1-bit 分色稿的细线一丢就断）。
const HALFTONE: i32 = 4;
const TRANSPARENT: i32 = 1;
const PS_SOLID: i32 = 0;
const FW_NORMAL: i32 = 400;
const FW_BOLD: i32 = 700;
const DEFAULT_CHARSET: u32 = 1;
const ANTIALIASED_QUALITY: u32 = 4;
const HOLLOW_BRUSH: i32 = 5;
const NULL_PEN: i32 = 8;

fn colorref(rgb: Rgb) -> u32 {
    (rgb.0 as u32) | ((rgb.1 as u32) << 8) | ((rgb.2 as u32) << 16)
}

fn bitmap_info(w: i32, h: i32) -> BitmapInfo {
    BitmapInfo {
        header: BitmapInfoHeader {
            bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
            bi_width: w,
            bi_height: h, // 正数 = 自底向上
            bi_planes: 1,
            bi_bit_count: 24,
            bi_compression: 0,
            bi_size_image: 0,
            bi_x_pels: 0,
            bi_y_pels: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        },
        colors: [RgbQuad {
            b: 0,
            g: 0,
            r: 0,
            _pad: 0,
        }],
    }
}

/// GDI 画布：把 0.1 mm 逻辑坐标映射到目标 DC。
pub struct Gdi {
    hdc: Hdc,
}

impl Gdi {
    /// `page` 是整张纸的逻辑单位尺寸，`dev` 是对应的设备像素数。
    ///
    /// 打印机 DC 的 `dev` 由 GetDeviceCaps 算；内存 DC 必须显式给位图尺寸
    /// （内存 DC 的 LOGPIXELS 是屏幕的 96，用它算会把整张单子画小一半）。
    pub fn new(hdc: Hdc, page: (i32, i32), dev: (i32, i32)) -> Self {
        unsafe {
            SetMapMode(hdc, MM_ANISOTROPIC);
            SetWindowExtEx(hdc, page.0, page.1, std::ptr::null_mut());
            SetViewportExtEx(hdc, dev.0.max(1), dev.1.max(1), std::ptr::null_mut());
            SetViewportOrgEx(hdc, 0, 0, std::ptr::null_mut());
            SetBkMode(hdc, TRANSPARENT);
            SetTextColor(hdc, colorref(crate::canvas::BLACK));
        }
        Self { hdc }
    }

    unsafe fn font(&self, size: i32, bold: bool) -> Hfont {
        let face: Vec<u16> = "Microsoft YaHei\0".encode_utf16().collect();
        CreateFontW(
            -size,
            0,
            0,
            0,
            if bold { FW_BOLD } else { FW_NORMAL },
            0,
            0,
            0,
            DEFAULT_CHARSET,
            0,
            0,
            ANTIALIASED_QUALITY,
            0,
            face.as_ptr(),
        )
    }
}

impl Canvas for Gdi {
    fn text(&mut self, s: &str, x: i32, y: i32, size: i32, bold: bool) -> i32 {
        unsafe {
            let f = self.font(size, bold);
            let old = SelectObject(self.hdc, f);
            let w: Vec<u16> = s.encode_utf16().collect();
            TextOutW(self.hdc, x, y, w.as_ptr(), w.len() as i32);
            let mut sz = Size2 { cx: 0, cy: 0 };
            GetTextExtentPoint32W(self.hdc, w.as_ptr(), w.len() as i32, &mut sz);
            SelectObject(self.hdc, old);
            DeleteObject(f);
            sz.cx
        }
    }

    fn text_width(&mut self, s: &str, size: i32, bold: bool) -> i32 {
        unsafe {
            let f = self.font(size, bold);
            let old = SelectObject(self.hdc, f);
            let w: Vec<u16> = s.encode_utf16().collect();
            let mut sz = Size2 { cx: 0, cy: 0 };
            GetTextExtentPoint32W(self.hdc, w.as_ptr(), w.len() as i32, &mut sz);
            SelectObject(self.hdc, old);
            DeleteObject(f);
            sz.cx
        }
    }

    fn set_text_color(&mut self, c: Rgb) {
        unsafe {
            SetTextColor(self.hdc, colorref(c));
        }
    }

    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb) {
        unsafe {
            let b = CreateSolidBrush(colorref(c));
            let old_b = SelectObject(self.hdc, b);
            let old_p = SelectObject(self.hdc, GetStockObject(NULL_PEN));
            Rectangle(self.hdc, x, y, x + w, y + h);
            SelectObject(self.hdc, old_b);
            SelectObject(self.hdc, old_p);
            DeleteObject(b);
        }
    }

    fn frame_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb, width: i32) {
        unsafe {
            let old_b = SelectObject(self.hdc, GetStockObject(HOLLOW_BRUSH));
            let p = CreatePen(PS_SOLID, width, colorref(c));
            let old_p = SelectObject(self.hdc, p);
            Rectangle(self.hdc, x, y, x + w, y + h);
            SelectObject(self.hdc, old_p);
            SelectObject(self.hdc, old_b);
            DeleteObject(p);
        }
    }

    fn line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: Rgb, width: i32) {
        unsafe {
            let p = CreatePen(PS_SOLID, width, colorref(c));
            let old_p = SelectObject(self.hdc, p);
            MoveToEx(self.hdc, x0, y0, std::ptr::null_mut());
            LineTo(self.hdc, x1, y1);
            SelectObject(self.hdc, old_p);
            DeleteObject(p);
        }
    }

    fn polygon(&mut self, pts: &[(i32, i32)], c: Rgb, width: i32) {
        unsafe {
            let p: Vec<Point2> = pts.iter().map(|&(x, y)| Point2 { x, y }).collect();
            let old_b = SelectObject(self.hdc, GetStockObject(HOLLOW_BRUSH));
            let pen = CreatePen(PS_SOLID, width, colorref(c));
            let old_p = SelectObject(self.hdc, pen);
            Polygon(self.hdc, p.as_ptr(), p.len() as i32);
            SelectObject(self.hdc, old_p);
            SelectObject(self.hdc, old_b);
            DeleteObject(pen);
        }
    }

    fn ellipse(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb, width: i32) {
        unsafe {
            let old_b = SelectObject(self.hdc, GetStockObject(HOLLOW_BRUSH));
            let p = CreatePen(PS_SOLID, width, colorref(c));
            let old_p = SelectObject(self.hdc, p);
            Ellipse(self.hdc, x, y, x + w, y + h);
            SelectObject(self.hdc, old_p);
            SelectObject(self.hdc, old_b);
            DeleteObject(p);
        }
    }

    fn image(&mut self, dib: &[u8], w: u32, h: u32, x: i32, y: i32, wu: i32, hu: i32) -> bool {
        unsafe {
            // 先切 HALFTONE 再刷画刷原点，否则 GDI 会回落成丢像素的模式
            SetStretchBltMode(self.hdc, HALFTONE);
            SetBrushOrgEx(self.hdc, 0, 0, std::ptr::null_mut());
            let bmi = bitmap_info(w as i32, h as i32);
            StretchDIBits(
                self.hdc,
                x,
                y,
                wu,
                hu,
                0,
                0,
                w as i32,
                h as i32,
                dib.as_ptr() as *const c_void,
                &bmi,
                DIB_RGB_COLORS,
                SRCCOPY,
            ) != 0
        }
    }
}

fn page_u(s: &Sheet) -> (i32, i32) {
    (crate::canvas::u(s.page_mm_w), crate::canvas::u(s.page_mm_h))
}

/// 弹系统打印对话框，按打印单版式出一张纸。
pub fn print_sheet(s: &Sheet) -> Result<String, String> {
    unsafe {
        let mut pd = PrintDlgW {
            lstruct_size: std::mem::size_of::<PrintDlgW>() as u32,
            hwnd_owner: std::ptr::null_mut(),
            h_dev_mode: std::ptr::null_mut(),
            h_dev_names: std::ptr::null_mut(),
            h_dc: std::ptr::null_mut(),
            flags: PD_RETURNDC,
            from_page: 0,
            to_page: 0,
            min_page: 0,
            max_page: 0,
            copies: 0,
            h_instance: std::ptr::null_mut(),
            cust_data: 0,
            print_hook: std::ptr::null_mut(),
            setup_hook: std::ptr::null_mut(),
            print_template_name: std::ptr::null(),
            setup_template_name: std::ptr::null(),
            h_print_template: std::ptr::null_mut(),
            h_setup_template: std::ptr::null_mut(),
        };
        if PrintDlgW(&mut pd) == 0 {
            return Err("已取消打印".to_owned());
        }
        if pd.h_dc.is_null() {
            return Err("没有取到打印机 DC".to_owned());
        }
        let hdc = pd.h_dc;
        let name: Vec<u16> = "彩稿打印单\0".encode_utf16().collect();
        let di = DocInfoW {
            cb_size: std::mem::size_of::<DocInfoW>() as i32,
            doc_name: name.as_ptr(),
            output: std::ptr::null(),
            datatype: std::ptr::null(),
            fw_type: 0,
        };
        let mut err = String::new();
        if StartDocW(hdc, &di) <= 0 {
            DeleteDC(hdc);
            return Err("启动打印作业失败".to_owned());
        }
        if StartPage(hdc) <= 0 {
            EndDoc(hdc);
            DeleteDC(hdc);
            return Err("打印机拒绝新页".to_owned());
        }
        let dpi_x = GetDeviceCaps(hdc, LOGPIXELSX).max(1) as f32;
        let dpi_y = GetDeviceCaps(hdc, LOGPIXELSY).max(1) as f32;
        let dev = (
            (s.page_mm_w / 25.4 * dpi_x).round().max(1.0) as i32,
            (s.page_mm_h / 25.4 * dpi_y).round().max(1.0) as i32,
        );
        {
            let mut cv = Gdi::new(hdc, page_u(s), dev);
            if let Err(e) = draw_sheet(&mut cv, s) {
                err = e;
            }
        }
        EndPage(hdc);
        if !err.is_empty() {
            AbortDoc(hdc);
        }
        EndDoc(hdc);
        DeleteDC(hdc);
        if !pd.h_dev_mode.is_null() {
            GlobalFree(pd.h_dev_mode);
        }
        if !pd.h_dev_names.is_null() {
            GlobalFree(pd.h_dev_names);
        }
        if err.is_empty() {
            Ok(format!(
                "已发送打印：花型 {:.1}×{:.1} mm 于 {:.0}×{:.0} mm 纸",
                s.img_mm_w, s.img_mm_h, s.page_mm_w, s.page_mm_h
            ))
        } else {
            Err(err)
        }
    }
}

/// 不打印，只把整张单子画到内存位图上（自检 / 窗口预览用）。
/// 返回 24 位 BGR、自底向上的像素，可直接交给 `jch::render::dib_to_bmp`。
pub fn render_preview(s: &Sheet, out_px_w: u32) -> Option<(u32, u32, Vec<u8>)> {
    unsafe {
        let mem = CreateCompatibleDC(std::ptr::null_mut());
        if mem.is_null() {
            return None;
        }
        let h = ((out_px_w as f32 * s.page_mm_h / s.page_mm_w).round() as u32).max(1);
        let bmi = bitmap_info(out_px_w as i32, h as i32);
        let mut bits: *mut c_void = std::ptr::null_mut();
        let hb = CreateDIBSection(
            mem,
            &bmi,
            DIB_RGB_COLORS,
            &mut bits,
            std::ptr::null_mut(),
            0,
        );
        if hb.is_null() || bits.is_null() {
            DeleteDC(mem);
            return None;
        }
        let old = SelectObject(mem, hb);
        let stride = ((out_px_w as usize * 3) + 3) / 4 * 4;
        let bytes = stride * h as usize;
        // 白纸
        std::ptr::write_bytes(bits as *mut u8, 0xFF, bytes);
        {
            let mut cv = Gdi::new(mem, page_u(s), (out_px_w as i32, h as i32));
            let _ = draw_sheet(&mut cv, s);
        }
        let data = std::slice::from_raw_parts(bits as *const u8, bytes).to_vec();
        SelectObject(mem, old);
        DeleteObject(hb);
        DeleteDC(mem);
        Some((out_px_w, h, data))
    }
}
