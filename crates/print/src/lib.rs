//! 彩稿打印单：跨平台打印层。
//!
//! 分三层：
//!
//! * `sheet`  —— 排版（唯一一份，纯逻辑，0.1 mm 坐标）
//! * `canvas` —— 绘制原语抽象
//! * 后端     —— `gdi`（Windows 打印机 DC）/ `pdf`（通用 PDF）/ `cups`（macOS 直打）
//!
//! 换平台只换后端，排版和界面都不用动。

pub mod canvas;
pub mod font;
pub mod pdf;
pub mod sheet;

#[cfg(windows)]
pub mod gdi;

#[cfg(target_os = "macos")]
pub mod cups;

#[cfg(target_os = "macos")]
pub mod macos;

pub use canvas::{u, Canvas, Rgb};
pub use sheet::{draw_sheet, Sheet};

/// 把打印单排成 PDF 字节（三端都能调；Windows 上用「导出 PDF」自检版式）。
pub fn build_pdf(s: &Sheet) -> Result<Vec<u8>, String> {
    let (bytes, idx) = font::system_cjk_font().ok_or("找不到中文字体，无法生成 PDF")?;
    let p = pdf::Pdf::new(&bytes, idx)?;
    Ok(p.finish(s))
}

/// 把打印单画成位图（窗口预览 / 自检用），返回 `(宽, 高, 24 位 BGR 自底向上像素)`。
#[cfg(windows)]
pub fn render_preview(s: &Sheet, out_px_w: u32) -> Option<(u32, u32, Vec<u8>)> {
    gdi::render_preview(s, out_px_w)
}

/// macOS 预览待补：改成用 egui 直接画（排版层已经是 `Canvas`，加个 egui 后端即可）。
#[cfg(not(windows))]
pub fn render_preview(_s: &Sheet, _out_px_w: u32) -> Option<(u32, u32, Vec<u8>)> {
    None
}

/// 本平台「点一下就出纸」的入口。
///
/// * Windows：弹系统打印对话框，GDI 直接送打印机
/// * macOS：排成 PDF（矢量、1:1），交给 `NSPrintOperation` 弹系统打印面板；失败自动回退 CUPS
#[cfg(windows)]
pub fn print_sheet(s: &Sheet) -> Result<String, String> {
    gdi::print_sheet(s)
}

#[cfg(target_os = "macos")]
pub fn print_sheet(s: &Sheet) -> Result<String, String> {
    let pdf = build_pdf(s)?;
    macos::print_pdf(&pdf, "彩稿打印单", true)
}

/// 异步版 `print_sheet`：排好 PDF 后把弹面板投到主队列，**帧外**再弹。
///
/// 界面线程（egui `update()`）必须用这个：同步版会进模态循环，导致帧内重入 → panic → abort。
/// 排版在调用线程同步完成（快），只有「弹面板 + 出纸」被延后。
#[cfg(target_os = "macos")]
pub fn print_sheet_async<F>(s: &Sheet, done: F) -> Result<(), String>
where
    F: FnOnce(Result<String, String>) + 'static,
{
    let pdf = build_pdf(s)?;
    macos::print_pdf_async(pdf, "彩稿打印单".to_owned(), true, done);
    Ok(())
}
