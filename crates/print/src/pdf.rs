//! 通用后端：把打印单写成 PDF。
//!
//! 两个关键决定：
//!
//! 1. **文字转矢量轮廓**，不嵌字体。PDF 里不需要 CID 字体、不用子集化，
//!    也不会因为目标机器缺字体而变方块；打印出来是纯矢量，比 GDI 位图还清楚。
//!    一张单子只有几十个字，路径体积可以忽略。
//! 2. **图片走 FlateDecode 的 Image XObject**，不重新采样，1:1 送进打印机。
//!
//! 这个后端不依赖任何平台 API，Windows 上也能生成，用来验证版式。

use crate::canvas::{Canvas, Rgb};
use crate::sheet::{draw_sheet, Sheet};
use ab_glyph::{Font, FontVec, OutlineCurve};
use std::fmt::Write as _;

/// 1 个逻辑单位（0.1 mm）等于多少 PDF 点。
const U2PT: f32 = 72.0 / 254.0;

/// 逻辑单位 → PDF 点。
#[inline]
fn pt(v: f32) -> f32 {
    v * U2PT
}

fn f2(v: f32) -> String {
    let mut s = format!("{v:.2}");
    if s.contains('.') {
        while s.ends_with('0') {
            s.pop();
        }
        if s.ends_with('.') {
            s.pop();
        }
    }
    if s == "-0" {
        s = "0".to_owned();
    }
    s
}

struct Img {
    w: u32,
    h: u32,
    rgb: Vec<u8>,
}

/// PDF 画布。
pub struct Pdf {
    font: FontVec,
    page_w: f32,
    page_h: f32,
    content: String,
    images: Vec<Img>,
    text_color: Rgb,
}

impl Pdf {
    /// 从 TTF/TTC 里取一个 face 当字体（`.ttc` 要指定 face 索引）。
    pub fn new(font_bytes: &[u8], face_index: u32) -> Result<Self, String> {
        let font = FontVec::try_from_vec_and_index(font_bytes.to_vec(), face_index)
            .map_err(|e| format!("字体解析失败：{e:?}"))?;
        let mut p = Pdf {
            font,
            page_w: 595.28,
            page_h: 841.89,
            content: String::new(),
            images: Vec::new(),
            text_color: (0, 0, 0),
        };
        // 纸张尺寸稍后按 Sheet 设定，这里先占位
        p.reset_page(210.0, 297.0);
        Ok(p)
    }

    fn reset_page(&mut self, w_mm: f32, h_mm: f32) {
        self.page_w = pt(w_mm * 10.0);
        self.page_h = pt(h_mm * 10.0);
        self.content.clear();
        // 全局翻转：PDF 原点在左下、y 向上；排版是左上、y 向下。
        // 翻转后所有坐标直接按「向下为正」写。
        let _ = write!(
            self.content,
            "1 J 1 j\nq 1 0 0 -1 0 {} cm\n",
            f2(self.page_h)
        );
    }

    fn set_fill(&mut self, c: Rgb) {
        let _ = write!(
            self.content,
            "{} {} {} rg\n",
            f2(c.0 as f32 / 255.0),
            f2(c.1 as f32 / 255.0),
            f2(c.2 as f32 / 255.0)
        );
    }

    fn set_stroke(&mut self, c: Rgb) {
        let _ = write!(
            self.content,
            "{} {} {} RG\n",
            f2(c.0 as f32 / 255.0),
            f2(c.1 as f32 / 255.0),
            f2(c.2 as f32 / 255.0)
        );
    }

    /// 把一串字追加成一条路径（不落笔），返回宽度（逻辑单位）。
    fn glyph_path(&mut self, s: &str, x: i32, y: i32, size: i32) -> i32 {
        let upem = self.font.units_per_em().unwrap_or(1000.0).max(1.0);
        let scale = size as f32 / upem; // 逻辑单位 / 字体单位
        let ascent = self.font.ascent_unscaled() * scale;
        let base_y = y as f32 + ascent; // 基线（y 向下）
        let mut pen = x as f32;

        for ch in s.chars() {
            let gid = self.font.glyph_id(ch);
            let adv = self.font.h_advance_unscaled(gid) * scale;
            if let Some(outline) = self.font.outline(gid) {
                let mut cur = (0.0f32, 0.0f32);
                let mut started = false;
                for c in &outline.curves {
                    match *c {
                        OutlineCurve::Line(p0, p1) => {
                            let (x0, y0) = (pen + p0.x * scale, base_y - p0.y * scale);
                            let (x1, y1) = (pen + p1.x * scale, base_y - p1.y * scale);
                            if !started || (x0 - cur.0).abs() > 0.01 || (y0 - cur.1).abs() > 0.01 {
                                let _ = write!(self.content, "{} {} m\n", f2(pt(x0)), f2(pt(y0)));
                            }
                            let _ = write!(self.content, "{} {} l\n", f2(pt(x1)), f2(pt(y1)));
                            cur = (x1, y1);
                        }
                        OutlineCurve::Cubic(p0, p1, p2, p3) => {
                            let (x0, y0) = (pen + p0.x * scale, base_y - p0.y * scale);
                            let (x1, y1) = (pen + p1.x * scale, base_y - p1.y * scale);
                            let (x2, y2) = (pen + p2.x * scale, base_y - p2.y * scale);
                            let (x3, y3) = (pen + p3.x * scale, base_y - p3.y * scale);
                            if !started || (x0 - cur.0).abs() > 0.01 || (y0 - cur.1).abs() > 0.01 {
                                let _ = write!(self.content, "{} {} m\n", f2(pt(x0)), f2(pt(y0)));
                            }
                            let _ = write!(
                                self.content,
                                "{} {} {} {} {} {} c\n",
                                f2(pt(x1)),
                                f2(pt(y1)),
                                f2(pt(x2)),
                                f2(pt(y2)),
                                f2(pt(x3)),
                                f2(pt(y3))
                            );
                            cur = (x3, y3);
                        }
                        OutlineCurve::Quad(p0, p1, p2) => {
                            // 二次贝塞尔 → 三次
                            let (x0, y0) = (pen + p0.x * scale, base_y - p0.y * scale);
                            let (qx, qy) = (pen + p1.x * scale, base_y - p1.y * scale);
                            let (x1, y1) = (pen + p2.x * scale, base_y - p2.y * scale);
                            if !started || (x0 - cur.0).abs() > 0.01 || (y0 - cur.1).abs() > 0.01 {
                                let _ = write!(self.content, "{} {} m\n", f2(pt(x0)), f2(pt(y0)));
                            }
                            let c1 = (x0 + 2.0 / 3.0 * (qx - x0), y0 + 2.0 / 3.0 * (qy - y0));
                            let c2 = (x1 + 2.0 / 3.0 * (qx - x1), y1 + 2.0 / 3.0 * (qy - y1));
                            let _ = write!(
                                self.content,
                                "{} {} {} {} {} {} c\n",
                                f2(pt(c1.0)),
                                f2(pt(c1.1)),
                                f2(pt(c2.0)),
                                f2(pt(c2.1)),
                                f2(pt(x1)),
                                f2(pt(y1))
                            );
                            cur = (x1, y1);
                        }
                    }
                    started = true;
                }
            }
            pen += adv;
        }
        (pen - x as f32).round() as i32
    }

    /// 生成 PDF 字节。
    pub fn finish(mut self, sheet: &Sheet) -> Vec<u8> {
        self.reset_page(sheet.page_mm_w, sheet.page_mm_h);
        let _ = draw_sheet(&mut self, sheet);
        self.assemble()
    }

    fn assemble(&mut self) -> Vec<u8> {
        let content = std::mem::take(&mut self.content);
        let mut out: Vec<u8> = Vec::with_capacity(4096 + content.len());
        let mut offsets: Vec<usize> = Vec::new();

        fn put(out: &mut Vec<u8>, s: &str) {
            out.extend_from_slice(s.as_bytes());
        }

        put(&mut out, "%PDF-1.4\n%\u{00E2}\u{00E3}\u{00CF}\u{00D3}\n");

        let n_img = self.images.len();
        let first_img = 5usize;
        let mut kids = String::new();
        for i in 0..n_img {
            let _ = write!(kids, "/Im{i} {} 0 R ", first_img + i);
        }

        // 1: Catalog
        offsets.push(out.len());
        put(&mut out, "1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n");

        // 2: Pages
        offsets.push(out.len());
        put(
            &mut out,
            "2 0 obj\n<< /Type /Pages /Kids [3 0 R] /Count 1 >>\nendobj\n",
        );

        // 3: Page
        offsets.push(out.len());
        let res = if n_img == 0 {
            "<< >>".to_owned()
        } else {
            format!("<< /XObject << {kids}>> >>")
        };
        put(
            &mut out,
            &format!(
                "3 0 obj\n<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {} {}] /Resources {} /Contents 4 0 R >>\nendobj\n",
                f2(self.page_w),
                f2(self.page_h),
                res
            ),
        );

        // 4: 内容流
        offsets.push(out.len());
        put(
            &mut out,
            &format!("4 0 obj\n<< /Length {} >>\nstream\n", content.len()),
        );
        put(&mut out, &content);
        put(&mut out, "endstream\nendobj\n");

        // 5..: 图片（FlateDecode）
        for (i, img) in self.images.iter().enumerate() {
            let z = miniz_oxide::deflate::compress_to_vec_zlib(&img.rgb, 6);
            offsets.push(out.len());
            put(
                &mut out,
                &format!(
                    "{} 0 obj\n<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode /Length {} >>\nstream\n",
                    first_img + i,
                    img.w,
                    img.h,
                    z.len()
                ),
            );
            out.extend_from_slice(&z);
            put(&mut out, "\nendstream\nendobj\n");
        }

        // xref
        let xref_pos = out.len();
        let count = offsets.len() + 1;
        put(&mut out, &format!("xref\n0 {count}\n0000000000 65535 f \n"));
        for o in &offsets {
            put(&mut out, &format!("{o:010} 00000 n \n"));
        }
        put(
            &mut out,
            &format!("trailer\n<< /Size {count} /Root 1 0 R >>\nstartxref\n{xref_pos}\n%%EOF\n"),
        );
        out
    }
}

impl Canvas for Pdf {
    fn text(&mut self, s: &str, x: i32, y: i32, size: i32, bold: bool) -> i32 {
        let c = self.text_color;
        self.set_fill(c);
        let w = self.glyph_path(s, x, y, size);
        self.content.push_str("f\n");
        if bold {
            // 用描边加粗（系统没有粗体字形时也能有粗细对比）
            self.set_stroke(c);
            let _ = write!(self.content, "{} w\nS\n", f2(pt(size as f32 * 0.032)));
        }
        w
    }

    fn text_width(&mut self, s: &str, size: i32, _bold: bool) -> i32 {
        let upem = self.font.units_per_em().unwrap_or(1000.0).max(1.0);
        let scale = size as f32 / upem;
        let mut w = 0.0f32;
        for ch in s.chars() {
            w += self.font.h_advance_unscaled(self.font.glyph_id(ch)) * scale;
        }
        w.round() as i32
    }

    fn set_text_color(&mut self, c: Rgb) {
        self.text_color = c;
    }

    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb) {
        self.set_fill(c);
        let _ = write!(
            self.content,
            "{} {} {} {} re f\n",
            f2(pt(x as f32)),
            f2(pt(y as f32)),
            f2(pt(w as f32)),
            f2(pt(h as f32))
        );
    }

    fn frame_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb, width: i32) {
        self.set_stroke(c);
        let _ = write!(
            self.content,
            "{} w\n{} {} {} {} re S\n",
            f2(pt(width as f32).max(0.2)),
            f2(pt(x as f32)),
            f2(pt(y as f32)),
            f2(pt(w as f32)),
            f2(pt(h as f32))
        );
    }

    fn line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: Rgb, width: i32) {
        self.set_stroke(c);
        let _ = write!(
            self.content,
            "{} w\n{} {} m {} {} l S\n",
            f2(pt(width as f32).max(0.2)),
            f2(pt(x0 as f32)),
            f2(pt(y0 as f32)),
            f2(pt(x1 as f32)),
            f2(pt(y1 as f32))
        );
    }

    fn polygon(&mut self, pts: &[(i32, i32)], c: Rgb, width: i32) {
        if pts.len() < 3 {
            return;
        }
        self.set_stroke(c);
        let _ = write!(self.content, "{} w\n", f2(pt(width as f32).max(0.2)));
        for (i, (x, y)) in pts.iter().enumerate() {
            let op = if i == 0 { "m" } else { "l" };
            let _ = write!(
                self.content,
                "{} {} {}\n",
                f2(pt(*x as f32)),
                f2(pt(*y as f32)),
                op
            );
        }
        self.content.push_str("h S\n");
    }

    fn ellipse(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb, width: i32) {
        self.set_stroke(c);
        let (cx, cy) = (x as f32 + w as f32 / 2.0, y as f32 + h as f32 / 2.0);
        let (rx, ry) = (w as f32 / 2.0, h as f32 / 2.0);
        let k = 0.5523f32;
        let _ = write!(self.content, "{} w\n", f2(pt(width as f32).max(0.2)));
        let _ = write!(
            self.content,
            "{} {} m\n",
            f2(pt(cx + rx)),
            f2(pt(cy))
        );
        let seg = |c: &mut String, x1: f32, y1: f32, x2: f32, y2: f32, x3: f32, y3: f32| {
            let _ = write!(
                c,
                "{} {} {} {} {} {} c\n",
                f2(pt(x1)),
                f2(pt(y1)),
                f2(pt(x2)),
                f2(pt(y2)),
                f2(pt(x3)),
                f2(pt(y3))
            );
        };
        seg(&mut self.content, cx + rx, cy + k * ry, cx + k * rx, cy + ry, cx, cy + ry);
        seg(&mut self.content, cx - k * rx, cy + ry, cx - rx, cy + k * ry, cx - rx, cy);
        seg(&mut self.content, cx - rx, cy - k * ry, cx - k * rx, cy - ry, cx, cy - ry);
        seg(&mut self.content, cx + k * rx, cy - ry, cx + rx, cy - k * ry, cx + rx, cy);
        self.content.push_str("h S\n");
    }

    fn image(&mut self, dib: &[u8], w: u32, h: u32, x: i32, y: i32, wu: i32, hu: i32) -> bool {
        let stride = ((w as usize * 3) + 3) / 4 * 4;
        if dib.len() < stride * h as usize {
            return false;
        }
        // BGR、自底向上 → RGB、自上而下
        let mut rgb = Vec::with_capacity(w as usize * h as usize * 3);
        for row in (0..h as usize).rev() {
            let base = row * stride;
            for col in 0..w as usize {
                let p = base + col * 3;
                rgb.push(dib[p + 2]);
                rgb.push(dib[p + 1]);
                rgb.push(dib[p]);
            }
        }
        let idx = self.images.len();
        self.images.push(Img { w, h, rgb });
        let (wpt, hpt) = (pt(wu as f32), pt(hu as f32));
        let (xpt, ypt) = (pt(x as f32), pt(y as f32));
        let _ = write!(
            self.content,
            "q {} 0 0 {} {} {} cm /Im{} Do Q\n",
            f2(wpt),
            f2(-hpt),
            f2(xpt),
            f2(ypt + hpt),
            idx
        );
        true
    }
}
