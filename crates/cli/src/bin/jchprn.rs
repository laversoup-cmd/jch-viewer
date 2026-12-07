//! 打印链路自检：不耗纸、不弹对话框，验证 GDI 那几个 FFI 声明和尺寸映射算得对。
//!
//! 用法：jchprn [mm宽] [mm高] [源dpi] [dlg]
//!   带 dlg 才测「弹系统打印对话框」那一步（会真弹窗，得手动关）。
//!
//! 做三件事：
//!   1. 取默认打印机名，CreateDCW 建 DC，读 LOGPIXELS / 物理纸面 —— 证明 gdi32 链接与
//!      「不弹框直连打印机」这条路是通的（不 StartDoc，不会出纸）。
//!   2. （可选 dlg）用 PrintDlgW 走一遍打印对话框 —— 证明 PRINTDLGW 结构体布局
//!      （120 字节）没写错；实测对话框能正常弹出，说明字段对得上。
//!   3. 在内存 DC 上跑一遍与 print_win 完全相同的映射（MM_ANISOTROPIC +
//!      window/viewport ext + HALFTONE + StretchDIBits），再把像素读回来量外框，
//!      证明 mm → 设备像素的换算与实际落点一致。

use std::ffi::c_void;
use std::process::ExitCode;

type Hdc = *mut c_void;
type Hglobal = *mut c_void;
type Hwnd = *mut c_void;
type Hinstance = *mut c_void;
type Hbitmap = *mut c_void;
type Hgdiobj = *mut c_void;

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
    fn CreateDCW(driver: *const u16, device: *const u16, port: *const u16, init: *const c_void) -> Hdc;
    fn DeleteDC(hdc: Hdc) -> i32;
    fn CreateCompatibleDC(hdc: Hdc) -> Hdc;
    fn CreateCompatibleBitmap(hdc: Hdc, w: i32, h: i32) -> Hbitmap;
    fn SelectObject(hdc: Hdc, obj: Hgdiobj) -> Hgdiobj;
    fn DeleteObject(obj: Hgdiobj) -> i32;
    fn PatBlt(hdc: Hdc, x: i32, y: i32, w: i32, h: i32, rop: u32) -> i32;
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
    fn GetDIBits(
        hdc: Hdc,
        hbm: Hbitmap,
        start: u32,
        lines: u32,
        bits: *mut c_void,
        bmi: *mut BitmapInfo,
        usage: u32,
    ) -> i32;
}

#[link(name = "comdlg32")]
extern "system" {
    fn PrintDlgW(pd: *mut PrintDlgW) -> i32;
}

#[link(name = "kernel32")]
extern "system" {
    fn GlobalFree(h: Hglobal) -> Hglobal;
}

#[link(name = "user32")]
extern "system" {
    fn GetDC(hwnd: Hwnd) -> Hdc;
    fn ReleaseDC(hwnd: Hwnd, hdc: Hdc) -> i32;
}

#[link(name = "winspool")]
extern "system" {
    fn GetDefaultPrinterW(buf: *mut u16, len: *mut u32) -> i32;
}

const PD_RETURNDEFAULT: u32 = 0x0000_0002;
const PD_RETURNDC: u32 = 0x0000_0100;
const MM_ANISOTROPIC: i32 = 8;
const LOGPIXELSX: i32 = 88;
const LOGPIXELSY: i32 = 90;
const HORZRES: i32 = 8;
const VERTRES: i32 = 10;
const PHYSICALWIDTH: i32 = 110;
const PHYSICALHEIGHT: i32 = 111;
const PHYSICALOFFSETX: i32 = 112;
const PHYSICALOFFSETY: i32 = 113;
const DIB_RGB_COLORS: u32 = 0;
const SRCCOPY: u32 = 0x00CC_0020;
const HALFTONE: i32 = 4;
const WHITENESS: u32 = 0x00FF_0062;

fn bmi(w: i32, h: i32) -> BitmapInfo {
    BitmapInfo {
        header: BitmapInfoHeader {
            bi_size: std::mem::size_of::<BitmapInfoHeader>() as u32,
            bi_width: w,
            bi_height: h,
            bi_planes: 1,
            bi_bit_count: 24,
            bi_compression: 0,
            bi_size_image: 0,
            bi_x_pels: 0,
            bi_y_pels: 0,
            bi_clr_used: 0,
            bi_clr_important: 0,
        },
        colors: [RgbQuad { b: 0, g: 0, r: 0, _pad: 0 }],
    }
}

/// 白底 + 黑边框的测试图，BGR 自底向上、行 4 字节对齐（与 render::composite_dib 同格式）。
fn test_dib(w: u32, h: u32) -> Vec<u8> {
    let stride = ((w * 3 + 3) / 4 * 4) as usize;
    let mut v = vec![0u8; stride * h as usize];
    for y in 0..h {
        for x in 0..w {
            let edge = x == 0 || y == 0 || x == w - 1 || y == h - 1;
            let val = if edge { 0u8 } else { 255u8 };
            let o = y as usize * stride + x as usize * 3;
            v[o] = val;
            v[o + 1] = val;
            v[o + 2] = val;
        }
    }
    v
}

fn main() -> ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let mm_w: f32 = a.first().and_then(|s| s.parse().ok()).unwrap_or(194.0);
    let mm_h: f32 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(194.0);
    let src_dpi: f32 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(360.0);

    let mut bad = 0;
    let want_dlg = a.iter().any(|s| s == "dlg");

    // ---------- 1. 默认打印机 DC（CreateDCW，不 StartDoc，不出纸） ----------
    unsafe {
        let mut len: u32 = 0;
        GetDefaultPrinterW(std::ptr::null_mut(), &mut len);
        if len == 0 {
            println!("[跳过] 系统里没有默认打印机");
            bad += 1;
        } else {
            let mut buf = vec![0u16; len as usize + 1];
            if GetDefaultPrinterW(buf.as_mut_ptr(), &mut len) == 0 {
                println!("[跳过] GetDefaultPrinterW 取名字失败");
                bad += 1;
            } else {
                let end = buf.iter().position(|c| *c == 0).unwrap_or(len as usize);
                let name = String::from_utf16_lossy(&buf[..end]);
                println!("默认打印机：{name}");
                let hdc = CreateDCW(std::ptr::null(), buf.as_ptr(), std::ptr::null(), std::ptr::null());
                if hdc.is_null() {
                    println!("  [错误] CreateDCW 建不出 DC");
                    bad += 1;
                } else {
                    let dx = GetDeviceCaps(hdc, LOGPIXELSX);
                    let dy = GetDeviceCaps(hdc, LOGPIXELSY);
                    println!(
                        "  dpi {dx}×{dy}，可打印区 {}×{} px，纸面 {}×{} px",
                        GetDeviceCaps(hdc, HORZRES),
                        GetDeviceCaps(hdc, VERTRES),
                        GetDeviceCaps(hdc, PHYSICALWIDTH),
                        GetDeviceCaps(hdc, PHYSICALHEIGHT),
                    );
                    println!(
                        "  纸面物理 {:.1}×{:.1} mm，不可打印边 {:.1}/{:.1} mm",
                        GetDeviceCaps(hdc, PHYSICALWIDTH) as f32 / dx.max(1) as f32 * 25.4,
                        GetDeviceCaps(hdc, PHYSICALHEIGHT) as f32 / dy.max(1) as f32 * 25.4,
                        GetDeviceCaps(hdc, PHYSICALOFFSETX) as f32 / dx.max(1) as f32 * 25.4,
                        GetDeviceCaps(hdc, PHYSICALOFFSETY) as f32 / dy.max(1) as f32 * 25.4,
                    );
                    println!("  → 打印机 DC 可用（未 StartDoc，未出纸）");
                    DeleteDC(hdc);
                }
            }
        }
    }

    // ---------- 1b.（可选）打印对话框：会真弹窗并要求手动关 ----------
    if want_dlg {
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
            println!("PRINTDLGW sizeof = {} 字节，弹对话框…", pd.lstruct_size);
            let r = PrintDlgW(&mut pd);
            println!("  PrintDlgW 返回 {r}（1=确定 0=取消 -1=出错），hDC 非空 = {}", !pd.h_dc.is_null());
            if !pd.h_dc.is_null() {
                DeleteDC(pd.h_dc);
            }
            if !pd.h_dev_mode.is_null() {
                GlobalFree(pd.h_dev_mode);
            }
            if !pd.h_dev_names.is_null() {
                GlobalFree(pd.h_dev_names);
            }
            if r < 0 {
                bad += 1;
            }
        }
    }

    // ---------- 2. 内存 DC 上跑一遍 print_win 的映射 ----------
    unsafe {
        let hdc_screen = GetDC(std::ptr::null_mut());
        let hdc_mem = CreateCompatibleDC(hdc_screen);
        let can_w = 1200;
        let can_h = 1200;
        let hbm = CreateCompatibleBitmap(hdc_screen, can_w, can_h);
        let old = SelectObject(hdc_mem, hbm);
        PatBlt(hdc_mem, 0, 0, can_w, can_h, WHITENESS);

        // 源图尺寸按 360 dpi 反算，保证 mm 与 print_small 一致
        let w_px = (mm_w / 25.4 * src_dpi).round().max(1.0) as u32;
        let h_px = (mm_h / 25.4 * src_dpi).round().max(1.0) as u32;
        let dib = test_dib(w_px, h_px);

        // 目标 dpi 取屏幕 DC 的（内存 DC 就是屏幕像素）
        let dpi_x = GetDeviceCaps(hdc_mem, LOGPIXELSX).max(1) as f32;
        let dpi_y = GetDeviceCaps(hdc_mem, LOGPIXELSY).max(1) as f32;
        let dst_w = (mm_w / 25.4 * dpi_x).round().max(1.0) as i32;
        let dst_h = (mm_h / 25.4 * dpi_y).round().max(1.0) as i32;
        SetMapMode(hdc_mem, MM_ANISOTROPIC);
        SetWindowExtEx(hdc_mem, w_px as i32, h_px as i32, std::ptr::null_mut());
        SetViewportExtEx(hdc_mem, dst_w, dst_h, std::ptr::null_mut());
        SetViewportOrgEx(hdc_mem, 0, 0, std::ptr::null_mut());
        SetStretchBltMode(hdc_mem, HALFTONE);
        SetBrushOrgEx(hdc_mem, 0, 0, std::ptr::null_mut());

        let bi = bmi(w_px as i32, h_px as i32);
        let ok = StretchDIBits(
            hdc_mem,
            0,
            0,
            w_px as i32,
            h_px as i32,
            0,
            0,
            w_px as i32,
            h_px as i32,
            dib.as_ptr() as *const c_void,
            &bi,
            DIB_RGB_COLORS,
            SRCCOPY,
        );
        println!(
            "StretchDIBits 返回 {ok}（源 {}×{} px @ {:.0} dpi → 目标 {}×{} px @ {:.0} dpi）",
            w_px, h_px, src_dpi, dst_w, dst_h, dpi_x
        );
        if ok == 0 {
            bad += 1;
        }

        // 读回画布，量墨迹外框
        let stride = ((can_w as u32 * 3 + 3) / 4 * 4) as usize;
        let mut back = vec![0u8; stride * can_h as usize];
        let mut bi2 = bmi(can_w, can_h);
        let lines = GetDIBits(
            hdc_mem,
            hbm,
            0,
            can_h as u32,
            back.as_mut_ptr() as *mut c_void,
            &mut bi2,
            DIB_RGB_COLORS,
        );
        println!("GetDIBits 读回 {lines} 行");
        // GetDIBits 正 biHeight 出来是自底向上，转成视觉行（top=0）
        let mut x0 = i32::MAX;
        let mut y0 = i32::MAX;
        let mut x1 = -1;
        let mut y1 = -1;
        let mut ink = 0u64;
        for vy in 0..can_h {
            let sy = can_h - 1 - vy; // 存储行
            for x in 0..can_w {
                let o = sy as usize * stride + x as usize * 3;
                let (b, g, r) = (back[o], back[o + 1], back[o + 2]);
                if (b as u32 + g as u32 + r as u32) / 3 < 200 {
                    ink += 1;
                    x0 = x0.min(x);
                    y0 = y0.min(vy);
                    x1 = x1.max(x);
                    y1 = y1.max(vy);
                }
            }
        }
        if x1 < 0 {
            println!("  [错误] 画布上一个墨点都没有");
            bad += 1;
        } else {
            let (ew, eh) = (x1 - x0 + 1, y1 - y0 + 1);
            println!(
                "  墨迹外框 x {}..{} y {}..{}（{}×{} px），墨量 {} 点",
                x0, x1, y0, y1, ew, eh, ink
            );
            let tol = 2;
            if (ew - dst_w).abs() > tol || (eh - dst_h).abs() > tol {
                println!("  [错误] 落点尺寸与 mm 换算不符：期望 {}×{}", dst_w, dst_h);
                bad += 1;
            } else {
                println!("  尺寸一致（±{tol} px），mm → 设备像素换算正确");
            }
            if x0 > tol || y0 > tol {
                println!("  [错误] 图像没有压在左上角原点");
                bad += 1;
            }
            // 四边边框都要有墨，说明方向没翻
            let mid_x = (x0 + x1) / 2;
            let px = |x: i32, y: i32| {
                let sy = can_h - 1 - y;
                let o = sy as usize * stride + x as usize * 3;
                back[o] as u32
            };
            let top_edge = px(mid_x, y0);
            let bottom_edge = px(mid_x, y1);
            let left_edge = px(x0, (y0 + y1) / 2);
            let right_edge = px(x1, (y0 + y1) / 2);
            let inner = px(mid_x, (y0 + y1) / 2 + 60);
            // 1px 边框在 3.75:1 缩小后被 HALFTONE 平均成中灰，不会是纯黑；
            // 判据用「明显比背景暗」而不是「等于 0」。
            let peri = 2 * (ew + eh) - 4;
            println!(
                "  边框采样 上{top_edge} 下{bottom_edge} 左{left_edge} 右{right_edge} 内{inner}（背景 255），\
                 墨量/周长 = {ink}/{peri} = {:.2}",
                ink as f64 / peri as f64
            );
            let edges_dark = [top_edge, bottom_edge, left_edge, right_edge]
                .iter()
                .all(|v| *v < 235);
            if !edges_dark || inner < 245 {
                println!("  [错误] 边框/内部采样不对，可能整幅翻转或位置偏移");
                bad += 1;
            } else if (ink as f64 / peri as f64 - 1.0).abs() > 0.25 {
                println!("  [错误] 墨量不等于一圈边框，图像可能被拉伸变形");
                bad += 1;
            } else {
                println!("  方向正确（四边有墨、内部白），没有上下翻转，也没有拉伸");
            }
        }

        SelectObject(hdc_mem, old);
        DeleteObject(hbm);
        DeleteDC(hdc_mem);
        ReleaseDC(std::ptr::null_mut(), hdc_screen);
    }

    if bad == 0 {
        println!("\n结果：全部通过");
        ExitCode::SUCCESS
    } else {
        println!("\n结果：{bad} 项异常");
        ExitCode::FAILURE
    }
}
