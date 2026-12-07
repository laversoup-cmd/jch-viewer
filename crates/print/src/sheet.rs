//! 打印单排版：花型（1:1）+ 表头（印花方向 / 套色色块 / 文件名）
//! + 左栏填写项（布种、光源…）+ 右栏配色 1..N。
//!
//! 全部坐标用 0.1 mm 逻辑单位，只通过 `Canvas` 落笔，不含任何平台 API。

use crate::canvas::{u, Canvas, BLACK, GRAY, INK, UPMM, WHITE};

/// 一张打印单要画的东西。
pub struct Sheet<'a> {
    /// 花型位图（24 位 BGR、自底向上）与像素尺寸。
    pub img_w: u32,
    pub img_h: u32,
    pub dib: &'a [u8],
    /// 花型在纸上的实际尺寸（毫米）。
    pub img_mm_w: f32,
    pub img_mm_h: f32,
    /// 纸张尺寸（毫米）。
    pub page_mm_w: f32,
    pub page_mm_h: f32,
    /// 页边距（毫米）。
    pub margin_mm: f32,
    /// 文件名（不带路径）。
    pub filename: &'a str,
    /// 套色色块，按第 1..N 套顺序。
    pub chips: &'a [(u8, u8, u8)],
    /// 左栏填写项：(标签, 已填内容)。
    pub rows: &'a [(String, String)],
    /// 每套色的色号（按配色行顺序，印在右栏「配色 N：」后面）。
    pub codes: &'a [String],
    /// 右栏配色行数。
    pub color_rows: usize,
}

/// 圆网定位三角（空心，内部一个小圆）。
fn reg_triangle(cv: &mut dyn Canvas, x: i32, y: i32, size: i32, c: (u8, u8, u8), w: i32) {
    let pts = [(x + size / 2, y), (x + size, y + size), (x, y + size)];
    cv.polygon(&pts, c, w);
    let r = size / 5;
    cv.ellipse(x + size / 2 - r, y + size / 2 - r, r * 2, r * 2, c, w);
}

/// 向上箭头（印花方向）。
fn arrow_up(cv: &mut dyn Canvas, x: i32, y_top: i32, y_bottom: i32, c: (u8, u8, u8), w: i32) {
    cv.line(x, y_bottom, x, y_top, c, w);
    let head = (y_bottom - y_top) / 4;
    cv.line(x - head, y_top + head, x, y_top, c, w);
    cv.line(x, y_top, x + head, y_top + head, c, w);
}

/// 在任意画布上画整张打印单。
pub fn draw_sheet(cv: &mut dyn Canvas, s: &Sheet) -> Result<(), String> {
    let m = s.margin_mm;
    let (ix, iy) = (u(m), u(m));
    let (iw, ih) = (u(s.img_mm_w), u(s.img_mm_h));

    // ---- 1. 花型（1:1 实际尺寸）----
    if !cv.image(s.dib, s.img_w, s.img_h, ix, iy, iw, ih) {
        return Err("花型位图传输失败".to_owned());
    }

    // ---- 2. 表头：印花方向 / 套色色块 / 文件名 ----
    let left = m;
    let right = m + s.img_mm_w; // 内容右边界（与花型同宽）
    let hy = m + s.img_mm_h + 2.0;
    let hh = 9.0;
    let ink = INK;
    let w_thin = u(0.18).max(1);

    reg_triangle(cv, u(left), u(hy + 1.2), u(6.4), ink, w_thin);
    arrow_up(cv, u(left + 9.6), u(hy + 1.2), u(hy + 7.6), ink, w_thin);
    cv.text("圆网", u(left + 12.0), u(hy + 2.2), u(4.6), true);

    // 色块：至少 12 格（4 套色时后面留空，方便现场补色号）
    let chip_n = s.chips.len().max(12).min(14);
    let chip_w = 6.0;
    let chip_x0 = left + 24.0;
    let chip_h = 6.4;
    for i in 0..chip_n {
        let x = chip_x0 + i as f32 * chip_w;
        let y = hy + 1.0;
        match s.chips.get(i) {
            Some(c) => {
                cv.fill_rect(u(x), u(y), u(chip_w - 0.3), u(chip_h), *c);
                let lum = 0.299 * c.0 as f32 + 0.587 * c.1 as f32 + 0.114 * c.2 as f32;
                cv.set_text_color(if lum < 120.0 { WHITE } else { BLACK });
                let num = format!("{}", i + 1);
                let tw = cv.text_width(&num, u(3.4), true);
                cv.text(
                    &num,
                    u(x + (chip_w - 0.3) / 2.0) - tw / 2,
                    u(y + 1.4),
                    u(3.4),
                    true,
                );
                cv.set_text_color(BLACK);
            }
            None => {
                cv.fill_rect(u(x), u(y), u(chip_w - 0.3), u(chip_h), WHITE);
            }
        }
        cv.frame_rect(u(x), u(y), u(chip_w - 0.3), u(chip_h), ink, w_thin);
    }

    // 文件名（右对齐，过长就缩字号）
    let tail = 8.0; // 右侧定位三角占位
    let fname = format!("文件名：{}", s.filename);
    let mut fsz = 4.8f32;
    let avail = (right - tail - (chip_x0 + chip_n as f32 * chip_w) - 2.0).max(20.0);
    while fsz > 2.6 && cv.text_width(&fname, u(fsz), false) > u(avail) {
        fsz -= 0.2;
    }
    let fw = cv.text_width(&fname, u(fsz), false);
    cv.text(&fname, u(right - tail) - fw, u(hy + 2.2), u(fsz), false);
    reg_triangle(cv, u(right - 6.4), u(hy + 1.2), u(6.4), ink, w_thin);

    // 表头下的横线
    let y_line = u(hy + hh + 0.6);
    cv.line(u(left), y_line, u(right), y_line, ink, u(0.3).max(1));

    // ---- 3. 填写区：左栏项目 + 右栏配色 ----
    let body_y = hy + hh + 4.0;
    let bottom = s.page_mm_h - m;
    let mid_x = left + 76.0;
    let gray = GRAY;

    // 先算两栏各自的结束位置，竖线只画到内容底部
    let lh_l = 10.0f32;
    let left_end = body_y + s.rows.len().min(4) as f32 * lh_l;
    let n = s.color_rows.max(1);
    let rows_y = body_y + 6.0;
    let avail_h = (bottom - rows_y).max(10.0);
    let lh_r = (avail_h / n as f32).clamp(5.0, 9.0);
    let right_end = rows_y + n as f32 * lh_r;
    let div_bottom = bottom.min(left_end.max(right_end) + 2.0);
    cv.line(u(mid_x), u(body_y - 2.0), u(mid_x), u(div_bottom), gray, w_thin);

    for (i, (label, value)) in s.rows.iter().enumerate() {
        let y = body_y + i as f32 * lh_l;
        if y + 6.0 > bottom {
            break;
        }
        let lw = cv.text(&format!("{label}："), u(left), u(y), u(4.8), false);
        if !value.trim().is_empty() {
            cv.text(value, u(left) + lw + u(1.0), u(y), u(4.8), false);
        }
        cv.line(u(left), u(y + 6.2), u(mid_x - 3.0), u(y + 6.2), gray, w_thin);
    }

    // 右栏：配色 1..N（带小色块，写色号用）
    cv.text("配色", u(mid_x + 4.0), u(body_y - 0.5), u(4.4), false);
    for i in 0..n {
        let y = rows_y + i as f32 * lh_r;
        if y + 5.0 > bottom {
            break;
        }
        let x = mid_x + 4.0;
        if let Some(c) = s.chips.get(i) {
            cv.fill_rect(u(x), u(y + 0.6), u(4.0), u(3.6), *c);
            cv.frame_rect(u(x), u(y + 0.6), u(4.0), u(3.6), ink, w_thin);
        }
        let lx = x + 5.2;
        let lw = cv.text(&format!("{}：", i + 1), u(lx), u(y), u(4.4), false);
        // 填了色号就印在冒号后面，书写线从色号后面接着画
        let mut line_from = lx + lw as f32 / UPMM + 1.0;
        if let Some(code) = s.codes.get(i) {
            let code = code.trim();
            if !code.is_empty() {
                let cw = cv.text(code, u(lx) + lw, u(y), u(4.4), false);
                line_from = lx + (lw + cw) as f32 / UPMM + 1.5;
            }
        }
        cv.line(u(line_from), u(y + 5.6), u(right), u(y + 5.6), gray, w_thin);
    }

    Ok(())
}
