//! 跨平台画布抽象。
//!
//! 坐标系：整张纸用「0.1 mm」为逻辑单位，原点在左上角，y 轴向下。
//! 排版代码只认这套坐标，各后端自己翻译成设备坐标：
//!
//! * `gdi`  —— Windows：MM_ANISOTROPIC 映射，字和线由打印机出矢量笔画
//! * `pdf`  —— 通用：写 PDF 内容流，文字转成矢量轮廓（不嵌字体，三端一致）
//! * `cups` —— macOS：把 PDF 交给 CUPS 直打
//!
//! 这样换平台只需要换一个 `Canvas` 实现，排版一行不用动。

/// 8 位 RGB 颜色。
pub type Rgb = (u8, u8, u8);

/// 正文墨色（深灰近黑），和原来 GDI 的 0x00202020 一致。
pub const INK: Rgb = (0x20, 0x20, 0x20);
/// 辅助线灰色，和原来 0x00C0C0C0 一致。
pub const GRAY: Rgb = (0xC0, 0xC0, 0xC0);
/// 深色色块上的反白文字。
pub const WHITE: Rgb = (0xFF, 0xFF, 0xFF);
/// 黑色（色块编号等）。
pub const BLACK: Rgb = (0x00, 0x00, 0x00);

/// 每毫米多少个逻辑单位（0.1 mm 精度）。
pub const UPMM: f32 = 10.0;

/// 毫米 → 逻辑单位。
#[inline]
pub fn u(mm: f32) -> i32 {
    (mm * UPMM).round() as i32
}

/// 逻辑单位 → 毫米。
#[inline]
pub fn mm(v: i32) -> f32 {
    v as f32 / UPMM
}

/// 一张纸上的绘制原语。坐标一律是 0.1 mm 逻辑单位。
///
/// `text` 的 `y` 是文字单元格的**上沿**（和 Win32 `TextOutW` 一致），
/// 返回文字宽度（逻辑单位），排版用它做居中、右对齐和书写线起点。
pub trait Canvas {
    /// 画一行字，返回字宽。
    fn text(&mut self, s: &str, x: i32, y: i32, size: i32, bold: bool) -> i32;

    /// 只量宽，不画。
    fn text_width(&mut self, s: &str, size: i32, bold: bool) -> i32;

    /// 换文字颜色（色块里的反白字用）。
    fn set_text_color(&mut self, c: Rgb);

    /// 实心矩形。
    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb);

    /// 空心矩形边框。
    fn frame_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb, width: i32);

    /// 直线。
    fn line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: Rgb, width: i32);

    /// 空心多边形（首尾自动闭合）。
    fn polygon(&mut self, pts: &[(i32, i32)], c: Rgb, width: i32);

    /// 空心椭圆，`(x, y)` 是外接矩形的左上角。
    fn ellipse(&mut self, x: i32, y: i32, w: i32, h: i32, c: Rgb, width: i32);

    /// 贴一张 24 位 BGR、自底向上的 DIB，缩放到 `wu × hu`。
    /// 返回 false 表示后端贴图失败。
    fn image(&mut self, dib: &[u8], w: u32, h: u32, x: i32, y: i32, wu: i32, hu: i32) -> bool;

    /// 收尾（PDF 要在这里写 xref 和 trailer）。
    fn finish(&mut self) {}
}
