//! 印花分色工作站 —— 主程序。
//!
//! JCH 里的「通道」是**套色版**（一个通道 = 一套颜色 / 一块网版），
//! 数量随花型变化，不是固定的 CMYK。

// release 版是纯 GUI 程序，双击不弹控制台黑框；debug 版仍保留控制台，便于看调试输出。
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;

mod pantone;
mod printmeta;

use eframe::egui;
use jch::edit::{self, Rect, Snapshot};
use jch::{Jch, Palette};
#[cfg(not(windows))]
use print::Canvas as PrintCanvas;



/// 彩稿打印取景框的实际尺寸（毫米）：花型按 1:1 印出来。
const PRINT_BOX_MM: f32 = 200.0;

/// 从一个字体文件里挑一个「真的含汉字」的 face，返回 face 索引。
///
/// `.ttc`（字体集合）里 face 0 未必是中文那一个，PingFang.ttc 就是先英文后中文，
/// 所以逐个索引试，并要求 `中` 有字形（glyph id 非 0），避免选中只有拉丁字符的 face。
fn pick_cjk_face(bytes: &[u8]) -> Option<u32> {
    use ab_glyph::Font as _;
    for index in 0..8u32 {
        let Ok(face) = ab_glyph::FontVec::try_from_vec_and_index(bytes.to_vec(), index) else {
            // ttf 只有 face 0，索引越界即结束；ttc 则继续试下一个
            if index == 0 {
                continue;
            }
            break;
        };
        if face.glyph_id('中').0 != 0 {
            return Some(index);
        }
    }
    None
}

/// 界面中文字体：按顺序找第一个「能解析且含汉字」的，不是写死某一个。
///
/// 这个程序要拷到别的电脑上用，系统字体路径各家不同，一旦全都读不到，
/// egui 默认字体没有汉字，整个界面会变成方块。所以：
///
/// * Windows：等线 → 雅黑 → 黑体 → 楷体 → 仿宋 → 宋体
/// * macOS：苹方 → 冬青黑 → 华文黑体 → 宋体-简 → Hiragino Sans GB → Arial Unicode
///   （macOS 上系统字体都是 `.ttc`，且没有 `C:\Windows\Fonts`，缺了这段界面必是方块）
///
/// 另外把任意 ttf/otf/ttc 丢进「可执行文件同目录的 `fonts/`」或「.app 的
/// `Contents/Resources/fonts/`」会优先于系统字体被使用——换机器时随包带走。
/// 装上中文字体。返回 false 表示一个可用字体都没找到（界面会是方块），
/// 由调用方把这件事写到状态栏上——release 版没有控制台，打印也看不到。
fn install_fonts(ctx: &egui::Context) -> bool {
    let mut cands: Vec<PathBuf> = Vec::new();

    // ① 环境变量（调试/强制指定用）
    if let Ok(p) = std::env::var("EX9000_FONT") {
        cands.push(PathBuf::from(p));
    }
    // ② 随包字体：exe 同目录 fonts/，以及 .app 的 Contents/Resources/fonts/
    //    （放 Contents/MacOS/ 下会破坏 bundle 结构导致 codesign 失败，所以两个位置都看）
    if let Some(exe_dir) = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()))
    {
        for dir in [exe_dir.join("fonts"), exe_dir.join("../Resources/fonts")] {
            let Ok(rd) = std::fs::read_dir(&dir) else {
                continue;
            };
            let mut v: Vec<PathBuf> = rd
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    p.extension()
                        .and_then(|e| e.to_str())
                        .map(|e| {
                            e.eq_ignore_ascii_case("ttf")
                                || e.eq_ignore_ascii_case("otf")
                                || e.eq_ignore_ascii_case("ttc")
                        })
                        .unwrap_or(false)
                })
                .collect();
            v.sort();
            cands.extend(v);
        }
    }
    // ③ Windows 系统字体，按「装得多 → 装得少」排
    let win = PathBuf::from(r"C:\Windows\Fonts");
    for f in [
        "Deng.ttf",     // 等线，Win10 起
        "msyh.ttc",     // 微软雅黑，Win8 起
        "msyh.ttf",     // 微软雅黑，Win7
        "simhei.ttf",   // 黑体，几乎必有
        "simkai.ttf",   // 楷体
        "simfang.ttf",  // 仿宋
        "simsun.ttc",   // 宋体
    ] {
        cands.push(win.join(f));
    }
    // ④ macOS 系统字体（macOS 11+ 必带苹方；后面几项是旧系统/精简安装的退让）
    for f in [
        "/System/Library/Fonts/PingFang.ttc",                     // 苹方，10.11 起
        "/System/Library/Fonts/STHeiti Light.ttc",                // 华文黑体-简
        "/System/Library/Fonts/STHeiti Medium.ttc",
        "/System/Library/Fonts/Hiragino Sans GB.ttc",             // 冬青黑体简体中文
        "/System/Library/Fonts/Supplemental/Songti.ttc",          // 宋体-简
        "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",   // 保底：单 face ttf，汉字全覆盖
    ] {
        cands.push(PathBuf::from(f));
    }

    for path in cands {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        // .ttc 是字体集合，要按 face 索引取；解析不了的直接跳过，别交给 egui
        let Some(index) = pick_cjk_face(&bytes) else {
            continue;
        };
        let mut fonts = egui::FontDefinitions::default();
        let mut data = egui::FontData::from_owned(bytes);
        data.index = index;
        fonts.font_data.insert("cjk".to_owned(), data.into());
        for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
            fonts
                .families
                .entry(family)
                .or_default()
                .insert(0, "cjk".to_owned());
        }
        ctx.set_fonts(fonts);
        return true;
    }
    false
}

/// 一个通道在 EX9000 里的套色号（1 起，与通道序相反）。
#[inline]
fn plate_no(ch: usize, nch: usize) -> usize {
    jch::plate_no(ch, nch)
}

/// 把打印单（0.1 mm 逻辑坐标）直接画到 egui 画笔上。
///
/// 为什么不在 macOS 上走位图：`print::render_preview` 只有 GDI 实现，而 mac 打印走的是
/// PDF 矢量链路，再为预览造一套位图后端等于多养一份会漂移的绘制代码。
/// 排版层已经是 `Canvas` 抽象，这里只加一个 egui 后端——花型用纹理，文字/线条用矢量，
/// 窗口里看到的就是 `draw_sheet` 真实排出来的那张单子。
#[cfg(not(windows))]
struct SheetPainter<'a> {
    p: &'a egui::Painter,
    /// 纸张左上角在屏幕上的位置。
    o: egui::Pos2,
    /// 1 个逻辑单位（0.1 mm）= 多少屏幕点。
    k: f32,
    /// 当前文字颜色。
    color: egui::Color32,
    /// 花型位图纹理。
    tex: Option<egui::TextureId>,
}

#[cfg(not(windows))]
impl SheetPainter<'_> {
    #[inline]
    fn pos(&self, x: i32, y: i32) -> egui::Pos2 {
        self.o + egui::vec2(x as f32 * self.k, y as f32 * self.k)
    }

    #[inline]
    fn rect(&self, x: i32, y: i32, w: i32, h: i32) -> egui::Rect {
        egui::Rect::from_min_max(self.pos(x, y), self.pos(x + w, y + h))
    }

    #[inline]
    fn stroke(&self, width: i32, c: egui::Color32) -> egui::Stroke {
        egui::Stroke::new((width as f32 * self.k).max(0.6), c)
    }

    fn galley(&self, s: &str, size: i32, color: egui::Color32) -> std::sync::Arc<egui::Galley> {
        let px = (size as f32 * self.k).max(3.0);
        self.p
            .layout_no_wrap(s.to_owned(), egui::FontId::proportional(px), color)
    }
}

#[cfg(not(windows))]
impl PrintCanvas for SheetPainter<'_> {
    fn text(&mut self, s: &str, x: i32, y: i32, size: i32, bold: bool) -> i32 {
        if s.is_empty() {
            return 0;
        }
        let c = self.color;
        let g = self.galley(s, size, c);
        let w = g.size().x;
        let at = self.pos(x, y);
        if bold {
            // 界面里没有粗体字形，用微位移重画一遍模拟（预览够用）
            let off = egui::vec2(0.5, 0.0);
            self.p.galley(at + off, g.clone(), c);
        }
        self.p.galley(at, g, c);
        (w / self.k).round() as i32
    }

    fn text_width(&mut self, s: &str, size: i32, _bold: bool) -> i32 {
        if s.is_empty() {
            return 0;
        }
        let g = self.galley(s, size, self.color);
        (g.size().x / self.k).round() as i32
    }

    fn set_text_color(&mut self, c: print::Rgb) {
        self.color = egui::Color32::from_rgb(c.0, c.1, c.2);
    }

    fn fill_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: print::Rgb) {
        let r = self.rect(x, y, w, h);
        self.p
            .rect_filled(r, 0.0, egui::Color32::from_rgb(c.0, c.1, c.2));
    }

    fn frame_rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: print::Rgb, width: i32) {
        let col = egui::Color32::from_rgb(c.0, c.1, c.2);
        let r = self.rect(x, y, w, h);
        let st = self.stroke(width, col);
        for (a, b) in [
            (r.left_top(), r.right_top()),
            (r.right_top(), r.right_bottom()),
            (r.right_bottom(), r.left_bottom()),
            (r.left_bottom(), r.left_top()),
        ] {
            self.p.line_segment([a, b], st);
        }
    }

    fn line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: print::Rgb, width: i32) {
        let col = egui::Color32::from_rgb(c.0, c.1, c.2);
        let st = self.stroke(width, col);
        self.p.line_segment([self.pos(x0, y0), self.pos(x1, y1)], st);
    }

    fn polygon(&mut self, pts: &[(i32, i32)], c: print::Rgb, width: i32) {
        if pts.len() < 2 {
            return;
        }
        let col = egui::Color32::from_rgb(c.0, c.1, c.2);
        let st = self.stroke(width, col);
        let v: Vec<egui::Pos2> = pts.iter().map(|&(x, y)| self.pos(x, y)).collect();
        self.p.add(egui::Shape::closed_line(v, st));
    }

    fn ellipse(&mut self, x: i32, y: i32, w: i32, h: i32, c: print::Rgb, width: i32) {
        let col = egui::Color32::from_rgb(c.0, c.1, c.2);
        let st = self.stroke(width, col);
        let (cx, cy) = (x as f32 + w as f32 / 2.0, y as f32 + h as f32 / 2.0);
        let (rx, ry) = (w as f32 / 2.0, h as f32 / 2.0);
        // 采样成闭合折线：48 段在预览尺度下看不出多边形
        let v: Vec<egui::Pos2> = (0..48)
            .map(|i| {
                let t = i as f32 / 48.0 * std::f32::consts::TAU;
                self.pos(
                    (cx + rx * t.cos()).round() as i32,
                    (cy + ry * t.sin()).round() as i32,
                )
            })
            .collect();
        self.p.add(egui::Shape::closed_line(v, st));
    }

    fn image(&mut self, _dib: &[u8], _w: u32, _h: u32, x: i32, y: i32, wu: i32, hu: i32) -> bool {
        // 位图已经提前传成纹理了，这里只负责把它按 1:1 的纸上尺寸贴上去
        let Some(id) = self.tex else {
            return false;
        };
        self.p.image(
            id,
            self.rect(x, y, wu, hu),
            egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
            egui::Color32::WHITE,
        );
        true
    }
}

/// 装 panic 钩子：release 版是纯 GUI，没有控制台，panic 信息默认直接消失，
/// 系统崩溃报告里只剩一句 `abort()`。这里把它同时写进
/// `~/Library/Logs/JCH查看器-panic.log`，下次出问题能直接看到原因。
fn install_panic_log() {
    let path = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join("Library/Logs/JCH查看器-panic.log"))
        .unwrap_or_else(|| std::env::temp_dir().join("JCH查看器-panic.log"));
    let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
    std::panic::set_hook(Box::new(move |info| {
        let secs = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        let text = format!("[{secs}] {info}\n");
        eprintln!("{text}");
        if let Ok(mut f) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)
        {
            use std::io::Write as _;
            let _ = f.write_all(text.as_bytes());
        }
    }));
}

fn main() -> eframe::Result {
    install_panic_log();
    let args: Vec<String> = std::env::args().collect();
    let initial = args
        .get(1)
        .filter(|a| !a.starts_with('-'))
        .map(PathBuf::from);

    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1440.0, 900.0])
            .with_min_inner_size([900.0, 600.0])
            .with_title("印花分色工作站"),
        ..Default::default()
    };

    eframe::run_native(
        "ex9000",
        options,
        Box::new(move |cc| {
            let font_ok = install_fonts(&cc.egui_ctx);
            Ok(Box::new(App::new(initial, font_ok)))
        }),
    )
}

struct App {
    doc: Option<Jch>,
    /// 各通道的缩小显示金字塔。
    pyr: Vec<jch::PlanePyramid>,
    path: Option<PathBuf>,
    /// 每套色是否显示。
    on: Vec<bool>,
    /// 屏幕点 / 图像像素。
    zoom: f32,
    /// 视图中心对应的图像坐标。
    center: egui::Vec2,
    tex: Option<egui::TextureHandle>,
    dirty: bool,
    fit_pending: bool,
    status: String,
    render_ms: f64,
    cursor_world: Option<(u32, u32)>,
    /// 打开文件弹窗是否可见。
    open_dialog: bool,
    /// 弹窗里的路径输入。
    path_input: String,
    /// 套色配色（文件内不存颜色，全靠它）。
    pal: Palette,
    /// 工具。
    tool: Tool,
    /// 画笔半径（图像像素），0 = 单像素。
    brush: i32,
    /// 当前编辑的通道（= 当前套色）。
    active: usize,
    /// 撤销 / 重做栈。
    undo: Vec<Op>,
    redo: Vec<Op>,
    /// 撤销栈占用的字节数（超限丢弃最旧的）。
    undo_bytes: usize,
    /// 笔画开始前整通道的副本（只在一次笔画内存在）。
    stroke_base: Option<Vec<u8>>,
    stroke_rect: Option<Rect>,
    stroke_last: Option<(i32, i32)>,
    /// 本次拖拽累计的屏幕位移（像素），用于防误触：不足 2px 视为没动。
    stroke_moved: f32,
    /// 各通道着墨像素数（缓存，避免每帧全图扫）。
    ink: Vec<u64>,
    /// 各通道金字塔是否失效。
    pyr_stale: Vec<bool>,
    /// 矩形工具的起点 / 当前点（图像坐标）。
    rect_anchor: Option<(f32, f32)>,
    rect_preview: Option<(f32, f32)>,
    /// 出片设置窗口。
    cut_open: bool,
    /// 目标尺寸（毫米），出片时按当前 dpi 换算像素。
    cut_w_mm: f32,
    cut_h_mm: f32,
    /// 出片窗口里的提示。
    cut_msg: String,
    /// 净花回框（图像坐标，视觉原点左上）；出片只平铺这块。
    tile_box: Option<Rect>,
    /// 正在画布上框选花回。
    picking_tile: bool,
    /// 循环单元尺寸（像素）：横 = 横向花回，纵 = 圆网周长。
    rep_w: u32,
    rep_h: u32,
    /// 是否按花回连晒铺满（关 = 直接把有效区按幅面 1:1/缩放输出）。
    tile_on: bool,
    /// 四边裁切量（毫米），用于剪掉图名、色标等周边。
    cut_l: f32,
    cut_t: f32,
    cut_r: f32,
    cut_b: f32,
    /// 彩稿打印窗口。
    print_open: bool,
    /// 彩稿打印取景框（图像坐标，视觉原点左上），尺寸固定 `PRINT_BOX_MM`。
    print_box: Option<Rect>,
    /// 正在画布上拖动取景框。
    picking_print: bool,
    /// 打印单上的文字信息。
    pm_filename: String,
    /// 印花工厂（文件名上面那一栏）。
    pm_factory: String,
    pm_breed: String,
    pm_light: String,
    pm_craft: String,
    pm_head: String,
    /// 份数（抬头下面那一栏）。
    pm_copies: String,
    /// 工厂花号（份数下面那一栏）。
    pm_style_no: String,
    /// 每套色的色号（按配色行顺序），印在「配色 N：」后面。
    pm_codes: Vec<String>,
    /// 打印单缩略预览（签名, 纹理）：设置一变就重画。仅 Windows 用 GDI 位图预览。
    #[cfg(windows)]
    print_prev: Option<(String, egui::TextureHandle)>,
    /// 非 Windows 预览：花型位图纹理（签名, 纹理）。
    #[cfg(not(windows))]
    print_prev_img: Option<(String, egui::TextureHandle)>,
    /// 非 Windows 预览：花型像素尺寸与实际毫米尺寸。
    #[cfg(not(windows))]
    print_prev_meta: Option<(u32, u32, f32, f32)>,
    /// 纸张：0=A5 1=A4 2=A3 3=A2 4=自定义。
    print_paper: usize,
    /// 自定义纸张尺寸（毫米）。
    print_pw_mm: f32,
    print_ph_mm: f32,
    /// 页边距（毫米）。
    print_margin_mm: f32,
    /// true = 等比缩放到纸张内；false = 原始尺寸 1:1（可能超出纸面）。
    print_fit: bool,
    /// 打印窗口里的提示。
    print_msg: String,
    /// 打印任务正在进行（模态面板还开着）：防重复点「打印…」。
    print_busy: bool,
    /// 异步打印的回报（主队列里写的，下一帧取走）。
    print_out: std::sync::Arc<std::sync::Mutex<Option<String>>>,
}

/// 编辑工具。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Tool {
    Pan,
    Brush,
    Eraser,
    FillRect,
    ClearRect,
}

/// 一步可撤销的编辑：某通道某矩形区域的前后像素。
struct Op {
    ch: usize,
    before: Snapshot,
    after: Snapshot,
}

impl App {
    fn new(initial: Option<PathBuf>, font_ok: bool) -> Self {
        let mut app = App {
            doc: None,
            pyr: Vec::new(),
            path: None,
            on: Vec::new(),
            zoom: 1.0,
            center: egui::Vec2::ZERO,
            tex: None,
            dirty: true,
            fit_pending: true,
            status: if font_ok {
                "拖入 .JCH 文件，或按 Ctrl+O 打开".to_owned()
            } else {
                "未找到中文字体：把任意 ttf/otf/ttc 放进程序目录的 fonts 文件夹里再启动".to_owned()
            },
            render_ms: 0.0,
            cursor_world: None,
            open_dialog: false,
            path_input: String::new(),
            pal: Palette::pseudo(4),
            tool: Tool::Pan,
            brush: 1,
            active: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            undo_bytes: 0,
            stroke_base: None,
            stroke_rect: None,
            stroke_last: None,
            stroke_moved: 0.0,
            ink: Vec::new(),
            pyr_stale: Vec::new(),
            rect_anchor: None,
            rect_preview: None,
            cut_open: false,
            cut_w_mm: 400.0,
            cut_h_mm: 400.0,
            cut_msg: String::new(),
            tile_box: None,
            picking_tile: false,
            rep_w: 0,
            rep_h: 0,
            tile_on: true,
            cut_l: 0.0,
            cut_t: 0.0,
            cut_r: 0.0,
            cut_b: 0.0,
            print_open: false,
            print_box: None,
            picking_print: false,
            pm_filename: String::new(),
            pm_factory: String::new(),
            pm_breed: String::new(),
            pm_light: String::new(),
            pm_craft: String::new(),
            pm_head: String::new(),
            pm_copies: String::new(),
            pm_style_no: String::new(),
            pm_codes: Vec::new(),
            #[cfg(windows)]
            print_prev: None,
            #[cfg(not(windows))]
            print_prev_img: None,
            #[cfg(not(windows))]
            print_prev_meta: None,
            print_paper: 1,
            print_pw_mm: 210.0,
            print_ph_mm: 297.0,
            print_margin_mm: 4.0,
            print_fit: true,
            print_msg: String::new(),
            print_busy: false,
            print_out: std::sync::Arc::new(std::sync::Mutex::new(None)),
        };
        if let Some(p) = initial {
            app.open(p);
        }
        app
    }

    fn open(&mut self, path: PathBuf) {
        let t0 = std::time::Instant::now();
        match Jch::open(&path) {
            Ok(doc) => {
                let t0_decode = t0.elapsed().as_secs_f64();
                let pyr = doc.build_pyramids(64);
                let secs = t0.elapsed().as_secs_f64();
                let h = &doc.header;
                let nch = doc.planes.len();
                // 配色优先级：同名侧车（用户手工调过）> 文件内嵌颜色 > 伪彩
                self.pal = match Palette::load_for(&path) {
                    Some(p) if p.len() == nch => p,
                    _ => Palette::from_file(&doc.colors).unwrap_or_else(|| Palette::pseudo(nch)),
                };
                self.status = format!(
                    "{}   {}×{}   {} 套色   {:.0} dpi   解码 {:.2}s / 建塔 {:.2}s   配色：{}",
                    path.file_name()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_default(),
                    h.width,
                    h.height,
                    h.channels,
                    h.dpi,
                    t0_decode,
                    secs - t0_decode,
                    self.pal.source
                );
                self.ink = doc.planes.iter().map(|p| p.ink_count()).collect();
                self.pyr_stale = vec![false; nch];
                self.undo.clear();
                self.redo.clear();
                self.undo_bytes = 0;
                self.stroke_base = None;
                self.stroke_rect = None;
                // 默认停在「第 1 套」（通道序最大的那个），与套色版从上到下的排列一致
                self.active = jch::channel_of(1, nch);
                // 换文件：重认循环（花回 / 圆网周长）
                self.tile_box = None;
                let (rw, rh) = jch::detect_repeat(&doc.planes[0]);
                self.rep_w = rw.unwrap_or(0);
                self.rep_h = rh.unwrap_or(0);
                // 只有横纵都认出循环才默认打开连晒；认不出（如小片样张）默认按有效区直出
                self.tile_on = self.rep_w > 0 && self.rep_h > 0;
                self.path = Some(path);
                // 打印单默认用文件名（不带扩展名），可以改
                self.pm_filename = self
                    .path
                    .as_ref()
                    .and_then(|p| p.file_stem())
                    .map(|s| s.to_string_lossy().to_string())
                    .unwrap_or_default();
                self.print_box = None;
                self.pm_codes = vec![String::new(); doc.planes.len()];
                // 换文件：先回到默认值，避免上一个稿件填的内容串过来
                self.pm_factory.clear();
                self.pm_breed.clear();
                self.pm_light.clear();
                self.pm_craft.clear();
                self.pm_head.clear();
                self.pm_copies.clear();
                self.pm_style_no.clear();
                self.print_paper = 1;
                self.print_pw_mm = 210.0;
                self.print_ph_mm = 297.0;
                self.print_margin_mm = 4.0;
                self.print_fit = true;
                // 同一稿件上次打印彩稿填过的内容、取景框、纸张：有 `.jchprint` 侧车就带出
                self.restore_print_meta(doc.planes.len(), h.width, h.height);
                self.center = egui::vec2(h.width as f32 / 2.0, h.height as f32 / 2.0);
                self.on = vec![true; doc.planes.len()];
                self.pyr = pyr;
                self.doc = Some(doc);
                self.fit_pending = true;
                self.dirty = true;
            }
            Err(e) => {
                self.status = format!("打开失败：{e}");
            }
        }
    }

    /// 读取 `<稿件>.jchprint`：上次打印彩稿填的信息 + 取景框 + 纸张设置。
    ///
    /// 侧车跟着稿件走（和 `.jchpal` 一样），换电脑、挪目录后照样带出来。
    fn restore_print_meta(&mut self, nch: usize, img_w: u32, img_h: u32) {
        let Some(p) = self.path.as_ref() else {
            return;
        };
        let Some(m) = printmeta::load(p) else {
            return;
        };
        if let Some(f) = m.filename {
            self.pm_filename = f;
        }
        self.pm_factory = m.factory;
        self.pm_breed = m.breed;
        self.pm_light = m.light;
        self.pm_craft = m.craft;
        self.pm_head = m.head;
        self.pm_copies = m.copies;
        self.pm_style_no = m.style_no;
        let mut codes = vec![String::new(); nch.max(1)];
        for (dst, src) in codes.iter_mut().zip(m.codes) {
            *dst = src;
        }
        self.pm_codes = codes;
        if let Some(k) = m.paper {
            if k <= 4 {
                self.print_paper = k;
            }
        }
        if let Some(v) = m.paper_w {
            if v.is_finite() && (20.0..=2000.0).contains(&v) {
                self.print_pw_mm = v;
            }
        }
        if let Some(v) = m.paper_h {
            if v.is_finite() && (20.0..=2000.0).contains(&v) {
                self.print_ph_mm = v;
            }
        }
        if let Some(v) = m.margin {
            if v.is_finite() && (0.0..=40.0).contains(&v) {
                self.print_margin_mm = v;
            }
        }
        if let Some(v) = m.fit {
            self.print_fit = v;
        }
        if let Some(b) = m.print_box {
            let r = Rect::new(b[0], b[1], b[2].max(0) as u32, b[3].max(0) as u32);
            // 稿件换过（图变小）框会越界：宁可不带出，也不能拿错位的框去打印
            if let Some(c) = r.clipped(img_w, img_h) {
                if c.w == r.w && c.h == r.h {
                    self.print_box = Some(r);
                }
            }
        }
    }

    /// 当前打印窗口里的全部设置（用于存盘与判断有没有改动）。
    fn print_meta(&self) -> printmeta::PrintMeta {
        printmeta::PrintMeta {
            filename: Some(self.pm_filename.clone()),
            factory: self.pm_factory.clone(),
            breed: self.pm_breed.clone(),
            light: self.pm_light.clone(),
            craft: self.pm_craft.clone(),
            head: self.pm_head.clone(),
            copies: self.pm_copies.clone(),
            style_no: self.pm_style_no.clone(),
            codes: self.pm_codes.clone(),
            paper: Some(self.print_paper),
            paper_w: Some(self.print_pw_mm),
            paper_h: Some(self.print_ph_mm),
            margin: Some(self.print_margin_mm),
            fit: Some(self.print_fit),
            print_box: self.print_box.map(|r| [r.x, r.y, r.w as i32, r.h as i32]),
        }
    }

    /// 把当前打印设置写入 `<稿件>.jchprint`。失败（如目录只读）只在打印窗口提示。
    fn save_print_meta(&mut self) {
        let Some(p) = self.path.clone() else {
            return;
        };
        if let Err(e) = printmeta::save(&p, &self.print_meta()) {
            self.print_msg = format!("打印配置未保存：{e}");
        }
    }

    /// 当前套色（通道序号）。
    fn active_ch(&self) -> usize {
        let n = self.doc.as_ref().map(|d| d.planes.len()).unwrap_or(0);
        self.active.min(n.saturating_sub(1))
    }

    fn tool_name(&self) -> &'static str {
        match self.tool {
            Tool::Pan => "平移",
            Tool::Brush => "画笔",
            Tool::Eraser => "橡皮",
            Tool::FillRect => "矩形填墨",
            Tool::ClearRect => "矩形清墨",
        }
    }

    /// 开始一次笔画：整通道先存一份底稿（撤销时按包围盒取用）。
    fn begin_stroke(&mut self, x: i32, y: i32) {
        if !matches!(self.tool, Tool::Brush | Tool::Eraser) {
            return;
        }
        if self.stroke_base.is_some() {
            self.end_stroke();
        }
        let ch = self.active_ch();
        let on = self.tool == Tool::Brush;
        let r = self.brush;
        let Some(base) = self.doc.as_ref().map(|d| d.planes[ch].data.clone()) else {
            return;
        };
        let bbox = match self.doc.as_mut() {
            Some(doc) => edit::disc(&mut doc.planes[ch], x, y, r, on),
            None => return,
        };
        self.stroke_base = Some(base);
        self.stroke_last = Some((x, y));
        self.stroke_rect = Some(bbox);
        self.dirty = true;
    }

    /// 笔画进行中。
    fn extend_stroke(&mut self, x: i32, y: i32) {
        let Some(last) = self.stroke_last else { return };
        if (x, y) == last {
            return;
        }
        let ch = self.active_ch();
        let (on, r) = match self.tool {
            Tool::Brush => (true, self.brush),
            Tool::Eraser => (false, self.brush),
            _ => return,
        };
        let bbox = match self.doc.as_mut() {
            Some(doc) => edit::stroke(&mut doc.planes[ch], last, (x, y), r, on),
            None => return,
        };
        self.stroke_rect = Some(match self.stroke_rect {
            Some(r0) if r0.w > 0 => r0.union(bbox),
            _ => bbox,
        });
        self.stroke_last = Some((x, y));
        self.dirty = true;
    }

    /// 结束笔画：压入撤销栈并重建该通道金字塔。
    fn end_stroke(&mut self) {
        let (Some(base), Some(rect)) = (self.stroke_base.take(), self.stroke_rect.take()) else {
            return;
        };
        self.stroke_last = None;
        let ch = self.active_ch();
        let Some((before, after, ink)) = self.doc.as_ref().and_then(|doc| {
            let cl = rect.clipped(doc.planes[ch].width, doc.planes[ch].height)?;
            let before = edit::snap_bytes(&doc.planes[ch], cl, &base);
            let after = edit::snap(&doc.planes[ch], cl);
            let ink = doc.planes[ch].ink_count();
            Some((before, after, ink))
        }) else {
            return;
        };
        self.push_op(Op { ch, before, after });
        self.ink[ch] = ink;
        self.rebuild_pyr(ch);
        self.dirty = true;
    }

    /// 放弃本次笔画：把整通道恢复成落笔前的底稿，不进撤销栈。
    fn cancel_stroke(&mut self) {
        let Some(base) = self.stroke_base.take() else {
            self.stroke_rect = None;
            self.stroke_last = None;
            return;
        };
        self.stroke_rect = None;
        self.stroke_last = None;
        let ch = self.active_ch();
        if let Some(doc) = self.doc.as_mut() {
            let p = &mut doc.planes[ch];
            if p.data.len() == base.len() {
                p.data.copy_from_slice(&base);
            }
        }
        self.rebuild_pyr(ch);
        if let Some(doc) = self.doc.as_ref() {
            self.ink[ch] = doc.planes[ch].ink_count();
        }
        self.dirty = true;
    }

    /// 矩形工具：一次拖拽即完成一笔。
    fn apply_rect(&mut self, a: (f32, f32), b: (f32, f32)) {
        let on = match self.tool {
            Tool::FillRect => true,
            Tool::ClearRect => false,
            _ => return,
        };
        let ch = self.active_ch();
        let Some((cl, before)) = self.doc.as_ref().and_then(|doc| {
            let p = &doc.planes[ch];
            let cl = Rect::from_points(a, b).clipped(p.width, p.height)?;
            Some((cl, edit::snap(p, cl)))
        }) else {
            return;
        };
        let Some((after, ink)) = self.doc.as_mut().map(|doc| {
            edit::fill_rect(&mut doc.planes[ch], cl, on);
            (edit::snap(&doc.planes[ch], cl), doc.planes[ch].ink_count())
        }) else {
            return;
        };
        self.push_op(Op { ch, before, after });
        self.ink[ch] = ink;
        self.rebuild_pyr(ch);
        self.dirty = true;
    }

    fn push_op(&mut self, op: Op) {
        let bytes = op.before.bytes.len() + op.after.bytes.len();
        self.undo.push(op);
        self.undo_bytes += bytes;
        self.redo.clear();
        // 上限 512 MB，超了从最旧的丢
        const LIMIT: usize = 512 << 20;
        while self.undo_bytes > LIMIT && self.undo.len() > 1 {
            if let Some(old) = self.undo.first() {
                self.undo_bytes -= old.before.bytes.len() + old.after.bytes.len();
            }
            self.undo.remove(0);
        }
    }

    fn undo(&mut self) {
        let Some(op) = self.undo.pop() else { return };
        let Op { ch, before, .. } = &op;
        if let Some(doc) = &mut self.doc {
            edit::restore(&mut doc.planes[*ch], before);
        }
        self.ink[op.ch] = self.doc.as_ref().map(|d| d.planes[op.ch].ink_count()).unwrap_or(0);
        self.undo_bytes = self.undo_bytes.saturating_sub(op.before.bytes.len() + op.after.bytes.len());
        let ch = op.ch;
        self.redo.push(op);
        self.rebuild_pyr(ch);
        self.dirty = true;
    }

    fn redo(&mut self) {
        let Some(op) = self.redo.pop() else { return };
        let Op { ch, after, .. } = &op;
        if let Some(doc) = &mut self.doc {
            edit::restore(&mut doc.planes[*ch], after);
        }
        self.ink[op.ch] = self.doc.as_ref().map(|d| d.planes[op.ch].ink_count()).unwrap_or(0);
        let ch = op.ch;
        self.undo.push(op);
        self.rebuild_pyr(ch);
        self.dirty = true;
    }

    fn rebuild_pyr(&mut self, ch: usize) {
        if let Some(doc) = &self.doc {
            if let Some(plane) = doc.planes.get(ch) {
                let p = jch::PlanePyramid::build(plane, 64);
                if let Some(slot) = self.pyr.get_mut(ch) {
                    *slot = p;
                }
            }
        }
        if let Some(v) = self.pyr_stale.get_mut(ch) {
            *v = false;
        }
    }

    /// 另存为 JCH：基于源文件结构重编码当前位平面。
    ///
    /// 输出到源文件同目录的 `<原名>_out.JCH`，不覆盖原件。
    fn save_as(&mut self) {
        let Some(src) = self.path.clone() else {
            self.status = "没有打开的文件".to_owned();
            return;
        };
        let Some(doc) = &self.doc else {
            return;
        };
        let t0 = std::time::Instant::now();
        let data = match std::fs::read(&src) {
            Ok(d) => d,
            Err(e) => {
                self.status = format!("读取源文件失败：{e}");
                return;
            }
        };
        let planes: Vec<Vec<u8>> = doc.planes.iter().map(|p| p.data.clone()).collect();
        let (bytes, report) = match jch::rewrite(&data, &planes) {
            Ok(v) => v,
            Err(e) => {
                self.status = format!("编码失败：{e}");
                return;
            }
        };
        let out = src.with_file_name(format!(
            "{}_out.JCH",
            src.file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_else(|| "jch".into())
        ));
        if let Err(e) = std::fs::write(&out, &bytes) {
            self.status = format!("写出失败：{e}");
            return;
        }
        self.status = format!(
            "已写出 {}  {} 字节（原 {}，{:.2}%）耗时 {:.2}s",
            out.file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default(),
            report.size,
            report.source_size,
            report.ratio(),
            t0.elapsed().as_secs_f64()
        );
    }

    /// 出片：把「有效区」（花回框 − 四边裁切）按目标幅面输出成新的 JCH。
    ///
    /// 不做任何拼接/连晒：大片、循环都在原始描稿里，这里只负责
    /// 剪掉周边、按幅面输出。尺寸相同则 1:1 搬位（网点不动）；
    /// 尺寸不同则面积平均后半阈值，得到干净的缩小样张。
    fn cut_out(&mut self, dst_w: u32, dst_h: u32, cycle: bool) {
        let Some(src) = self.path.clone() else {
            self.cut_msg = "没有打开的文件".to_owned();
            return;
        };
        let Some(doc) = self.doc.as_ref() else {
            return;
        };
        let sw = doc.header.width;
        let sh = doc.header.height;
        let dpi = if doc.header.dpi > 1.0 { doc.header.dpi } else { 360.0 };
        let px_mm = dpi / 25.4;

        // 有效区：花回框（画布框选）→ 再减四边裁切量
        let base = self
            .tile_box
            .unwrap_or(Rect::new(0, 0, sw, sh))
            .clipped(sw, sh)
            .unwrap_or(Rect::new(0, 0, sw, sh));
        let l = (self.cut_l * px_mm).round() as i32;
        let t = (self.cut_t * px_mm).round() as i32;
        let r = (self.cut_r * px_mm).round() as i32;
        let b = (self.cut_b * px_mm).round() as i32;
        let cx = base.x + l.max(0);
        let cy = base.y + t.max(0);
        let cw = (base.w as i32 - l - r).max(1) as u32;
        let chh = (base.h as i32 - t - b).max(1) as u32;

        let data = match std::fs::read(&src) {
            Ok(d) => d,
            Err(e) => {
                self.cut_msg = format!("读取源文件失败：{e}");
                return;
            }
        };
        let t0 = std::time::Instant::now();
        let cycle = cycle && self.rep_w > 0 && self.rep_h > 0;
        let planes: Vec<Vec<u8>> = doc
            .planes
            .iter()
            .map(|p| {
                if cycle {
                    // 横向按门幅续接裁断，纵向按圆网周长续接；
                    // 起点往内退一个整周期，避免把图片外缘的软边复制成缝
                    let (ox, oy) = jch::safe_origin(p, self.rep_w, self.rep_h);
                    jch::tile_unit(p, cx + ox, cy + oy, self.rep_w, self.rep_h, dst_w, dst_h)
                        .data
                } else {
                    jch::fit_plane(p, cx, cy, cw, chh, dst_w, dst_h).data
                }
            })
            .collect();
        let (bytes, rep) = match jch::rewrite_resized(&data, dst_w, dst_h, &planes) {
            Ok(v) => v,
            Err(e) => {
                self.cut_msg = format!("出片失败：{e}");
                return;
            }
        };
        let stem = src
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "jch".into());
        let mode = if cycle {
            format!(
                "连晒 {}×{}，横 {:+.2} 个花回、纵 {:+.2} 个",
                self.rep_w,
                self.rep_h,
                dst_w as f32 / self.rep_w as f32,
                dst_h as f32 / self.rep_h as f32
            )
        } else if cw == dst_w && chh == dst_h {
            "1:1".to_owned()
        } else {
            "缩放".to_owned()
        };
        let out = src.with_file_name(format!("{}_{}x{}.JCH", stem, dst_w, dst_h));
        if let Err(e) = std::fs::write(&out, &bytes) {
            self.cut_msg = format!("写出失败：{e}");
            return;
        }
        self.cut_msg = format!(
            "已出片（{}）：有效区 {}×{} → 输出 {}×{}，{}  共 {} 字节，用时 {:.2}s",
            mode,
            cw,
            chh,
            dst_w,
            dst_h,
            out.file_name()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default(),
            rep.size,
            t0.elapsed().as_secs_f64()
        );
        self.status = self.cut_msg.clone();
    }

    /// 把指定区域叠印成 24 位 DIB（走 `jch::render`，与命令行自检共用一套算法）。
    fn compose_dib_scaled(
        &self,
        pal: &Palette,
        rx: u32,
        ry: u32,
        rw: u32,
        rh: u32,
        out_w: u32,
        out_h: u32,
    ) -> Option<(u32, u32, Vec<u8>)> {
        let doc = self.doc.as_ref()?;
        Some(jch::render::composite_dib(
            doc, pal, rx, ry, rw, rh, out_w, out_h,
        ))
    }

    /// 打印单右栏「配色」行数 = 稿件实际套色数。
    fn pm_rows(&self) -> usize {
        self.doc
            .as_ref()
            .map(|d| d.planes.len())
            .unwrap_or(0)
            .max(1)
    }

    /// 彩稿打印取景框（图像像素）。
    fn print_box_region(&self) -> Option<(u32, u32, u32, u32)> {
        let doc = self.doc.as_ref()?;
        let (sw, sh) = (doc.header.width, doc.header.height);
        let r = self.print_box.and_then(|r| r.clipped(sw, sh))?;
        Some((r.x as u32, r.y as u32, r.w as u32, r.h as u32))
    }

    /// 进入取景模式：画布上出现一个固定尺寸的框，拖着选要打印的花型。
    fn start_pick_print(&mut self) {
        let Some(d) = self.doc.as_ref() else {
            return;
        };
        let dpi = if d.header.dpi > 1.0 { d.header.dpi } else { 360.0 };
        let (sw, sh) = (d.header.width, d.header.height);
        let side = (PRINT_BOX_MM / 25.4 * dpi).round() as i32;
        let w = side.min(sw as i32).max(8) as u32;
        let h = side.min(sh as i32).max(8) as u32;
        // 以当前视图中心为框心；缩放过就落在看的位置上
        let cx = self.center.x.round() as i32;
        let cy = self.center.y.round() as i32;
        let x = (cx - w as i32 / 2).clamp(0, (sw as i32 - w as i32).max(0));
        let y = (cy - h as i32 / 2).clamp(0, (sh as i32 - h as i32).max(0));
        self.print_box = Some(Rect::new(x, y, w, h));
        self.picking_print = true;
        self.picking_tile = false;
        self.print_open = false;
        self.rect_anchor = None;
        self.rect_preview = None;
        self.status = format!(
            "拖动橙色框选择要打印的花型（{:.0}×{:.0} mm，Enter 确认，Esc 取消）",
            w as f32 / dpi * 25.4,
            h as f32 / dpi * 25.4
        );
        self.dirty = true;
    }

    /// 纸张（毫米）。打印单必须竖放：表头和填写区都在花型下面。
    fn sheet_paper_mm(&self) -> (f32, f32) {
        match self.print_paper {
            0 => (148.0, 210.0),
            1 => (210.0, 297.0),
            2 => (297.0, 420.0),
            3 => (420.0, 594.0),
            _ => (self.print_pw_mm.max(20.0), self.print_ph_mm.max(20.0)),
        }
    }

    /// 按当前设置算「花型在纸上多大」，返回 (缩放, 宽mm, 高mm, 是否放不下)。
    fn sheet_layout(&self) -> Option<(f32, f32, f32, bool)> {
        let d = self.doc.as_ref()?;
        let dpi = if d.header.dpi > 1.0 { d.header.dpi } else { 360.0 };
        let (rx, ry, rw, rh) = self.print_box_region()?;
        let _ = (rx, ry);
        let mm_w = rw as f32 / dpi * 25.4;
        let mm_h = rh as f32 / dpi * 25.4;
        let (pw, ph) = self.sheet_paper_mm();
        let m = self.print_margin_mm;
        let avail_w = (pw - 2.0 * m).max(5.0);
        let reserved = 16.0 + (self.pm_rows() as f32 * 7.0).max(70.0);
        let avail_h = (ph - 2.0 * m - reserved).max(20.0);
        let fit = (avail_w / mm_w).min(avail_h / mm_h);
        let scale = if self.print_fit { fit.min(1.0) } else { 1.0 };
        let over = mm_w * scale > avail_w + 0.01 || mm_h * scale > avail_h + 0.01;
        Some((scale, mm_w * scale, mm_h * scale, over))
    }

    /// 合成打印单里的花型位图（备料 300 dpi）。
    fn sheet_bitmap(&self) -> Option<(u32, u32, Vec<u8>, f32, f32)> {
        let dpi = match self.doc.as_ref() {
            Some(d) => {
                if d.header.dpi > 1.0 {
                    d.header.dpi
                } else {
                    360.0
                }
            }
            None => return None,
        };
        let (rx, ry, rw, rh) = self.print_box_region()?;
        let (scale, mm_w, mm_h, _) = self.sheet_layout()?;
        let _ = scale;
        let out_w = ((mm_w / 25.4 * 300.0).round() as u32).clamp(1, rw.max(1));
        let out_h = ((mm_h / 25.4 * 300.0).round() as u32).clamp(1, rh.max(1));
        let _ = dpi;
        let pal = self.print_palette();
        let (w, h, dib) = self.compose_dib_scaled(&pal, rx, ry, rw, rh, out_w, out_h)?;
        Some((w, h, dib, mm_w, mm_h))
    }

    /// 打印 / 主画布用的调色板：某套色填了能认出的潘通色号，就用该色替换原色。
    ///
    /// 只改显示与打印，不改源文件，也不写回 `self.pal`（基础调色板）。
    fn print_palette(&self) -> Palette {
        let nch = self.doc.as_ref().map(|d| d.planes.len()).unwrap_or(0);
        let mut pal = self.pal.clone();
        for p in 1..=nch {
            let Some(code) = self.pm_codes.get(p - 1) else {
                continue;
            };
            let Some(rgb) = pantone::lookup(code) else {
                continue;
            };
            let ch = jch::channel_of(p, nch);
            if ch < pal.colors.len() {
                pal.colors[ch] = rgb;
            }
        }
        pal
    }

    /// 色块（按第 1..N 套顺序）：填了潘通色号就是色号对应的颜色。
    fn sheet_chips(&self) -> Vec<(u8, u8, u8)> {
        let nch = self.doc.as_ref().map(|d| d.planes.len()).unwrap_or(0);
        let pal = self.print_palette();
        (1..=nch)
            .map(|p| {
                let c = pal.color(jch::channel_of(p, nch));
                (c[0], c[1], c[2])
            })
            .collect()
    }

    /// 预览缓存签名里的颜色指纹（色块解析后的 RGB）。
    fn chips_sig(&self) -> String {
        let chips = self.sheet_chips();
        let mut out = String::with_capacity(chips.len() * 6);
        for c in &chips {
            out.push_str(&format!("{:02x}{:02x}{:02x}", c.0, c.1, c.2));
        }
        out
    }

    fn sheet_rows(&self) -> Vec<(String, String)> {
        vec![
            ("印花工厂".to_owned(), self.pm_factory.clone()),
            ("布种".to_owned(), self.pm_breed.clone()),
            ("光源".to_owned(), self.pm_light.clone()),
            ("印花工艺".to_owned(), self.pm_craft.clone()),
            ("抬头".to_owned(), self.pm_head.clone()),
            ("份数".to_owned(), self.pm_copies.clone()),
            ("工厂花号".to_owned(), self.pm_style_no.clone()),
        ]
    }

    /// 彩稿打印：花型 1:1 + 表头 + 填写栏，走系统打印对话框。
    ///
    /// macOS 上**必须异步**：同步调 `NSPrintOperation.runOperation()` 会在本帧内进模态循环，
    /// 循环里 winit 的排队 block 会重入 `update()` → panic → 不能 unwind → abort（崩溃报告 2026-12-07）。
    fn print_sheet_now(&mut self, ctx: &egui::Context) {
        if self.print_busy {
            return;
        }
        if self.print_box_region().is_none() {
            self.print_msg = "还没选打印区：先点「在画布上选打印区」".to_owned();
            return;
        }
        let t0 = std::time::Instant::now();
        // 先落盘：填过的信息/取景框不依赖这次打印成不成
        self.save_print_meta();
        let Some((w, h, dib, mm_w, mm_h)) = self.sheet_bitmap() else {
            self.print_msg = "彩色合成失败".to_owned();
            return;
        };
        let t_compose = t0.elapsed().as_secs_f64();
        let (pw, ph) = self.sheet_paper_mm();
        let chips = self.sheet_chips();
        let rows = self.sheet_rows();
        let fname = self.pm_filename.clone();
        let sheet = print::Sheet {
            img_w: w,
            img_h: h,
            dib: &dib,
            img_mm_w: mm_w,
            img_mm_h: mm_h,
            page_mm_w: pw,
            page_mm_h: ph,
            margin_mm: self.print_margin_mm,
            filename: &fname,
            chips: &chips,
            rows: &rows,
            codes: &self.pm_codes,
            color_rows: self.pm_rows(),
        };

        #[cfg(target_os = "macos")]
        {
            let slot = self.print_out.clone();
            let ctx2 = ctx.clone();
            match print::print_sheet_async(&sheet, move |res| {
                let msg = match res {
                    Ok(m) => format!("{m}（合成 {t_compose:.2}s）"),
                    Err(e) => format!("打印：{e}"),
                };
                if let Ok(mut g) = slot.lock() {
                    *g = Some(msg);
                }
                // 打印面板关掉后界面要立刻重画，否则可能停在一帧没刷新的画面上
                ctx2.request_repaint();
            }) {
                Ok(()) => {
                    self.print_busy = true;
                    self.print_msg = format!("已调起系统打印面板（合成 {t_compose:.2}s）");
                    self.status = self.print_msg.clone();
                }
                Err(e) => {
                    self.print_msg = format!("打印：{e}");
                    self.status = self.print_msg.clone();
                }
            }
        }

        #[cfg(not(target_os = "macos"))]
        {
            match print::print_sheet(&sheet) {
                Ok(m) => {
                    self.print_msg = format!("{m}（合成 {t_compose:.2}s）");
                    self.status = self.print_msg.clone();
                }
                Err(e) => {
                    self.print_msg = format!("打印：{e}");
                    self.status = self.print_msg.clone();
                }
            }
            // 系统打印对话框是模态的，关掉那一刻 winit 不一定有新事件，
            // 不主动要一帧的话界面会停在「对话框打开前」那幅画面上（按钮发灰、提示不出现）。
            ctx.request_repaint();
        }
    }

    /// 导出打印单 PDF：和打印完全同一份排版，只是落成文件（mac 打印也走这条链路）。
    fn export_pdf_now(&mut self) {
        if self.print_box_region().is_none() {
            self.print_msg = "还没选打印区：先点「在画布上选打印区」".to_owned();
            return;
        }
        let Some((w, h, dib, mm_w, mm_h)) = self.sheet_bitmap() else {
            self.print_msg = "彩色合成失败".to_owned();
            return;
        };
        let (pw, ph) = self.sheet_paper_mm();
        let chips = self.sheet_chips();
        let rows = self.sheet_rows();
        let fname = self.pm_filename.clone();
        let sheet = print::Sheet {
            img_w: w,
            img_h: h,
            dib: &dib,
            img_mm_w: mm_w,
            img_mm_h: mm_h,
            page_mm_w: pw,
            page_mm_h: ph,
            margin_mm: self.print_margin_mm,
            filename: &fname,
            chips: &chips,
            rows: &rows,
            codes: &self.pm_codes,
            color_rows: self.pm_rows(),
        };
        match print::build_pdf(&sheet) {
            Ok(bytes) => {
                let out = self
                    .path
                    .as_ref()
                    .map(|p| p.with_extension("打印单.pdf"))
                    .unwrap_or_else(|| std::path::PathBuf::from(format!("{fname}_打印单.pdf")));
                match std::fs::write(&out, &bytes) {
                    Ok(_) => {
                        self.print_msg = format!("已导出 PDF：{}", out.display());
                        self.status = self.print_msg.clone();
                    }
                    Err(e) => {
                        self.print_msg = format!("写 PDF 失败：{e}");
                        self.status = self.print_msg.clone();
                    }
                }
            }
            Err(e) => {
                self.print_msg = format!("生成 PDF 失败：{e}");
                self.status = self.print_msg.clone();
            }
        }
    }

    /// 打印单缩略预览（改了纸张/边距/信息就重画）。仅 Windows：走 GDI 位图，与打印件逐像素一致。
    #[cfg(windows)]
    fn sheet_preview(&mut self, ctx: &egui::Context) -> Option<(u32, u32)> {
        let (scale, mm_w, mm_h, over) = self.sheet_layout()?;
        let (pw, ph) = self.sheet_paper_mm();
        let (rx, ry, rw, rh) = self.print_box_region()?;
        let sig = format!(
            "{}|{}|{}|{}|{}|{:.1}|{:.1}|{:.1}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{:.2}|{}|{}",
            rx,
            ry,
            rw,
            rh,
            self.print_paper,
            pw,
            ph,
            self.print_margin_mm,
            self.pm_rows(),
            self.pm_filename,
            self.pm_factory,
            self.pm_breed,
            self.pm_light,
            self.pm_craft,
            self.pm_head,
            self.pm_copies,
            self.pm_style_no,
            self.print_fit,
            scale,
            self.pm_codes.join("\u{1f}"),
            self.chips_sig()
        );
        if let Some((s, tex)) = &self.print_prev {
            if *s == sig {
                return Some((tex.size()[0] as u32, tex.size()[1] as u32));
            }
        }
        let (w, h, dib, mm_w2, mm_h2) = self.sheet_bitmap()?;
        let _ = (mm_w, mm_h);
        let chips = self.sheet_chips();
        let rows = self.sheet_rows();
        let fname = self.pm_filename.clone();
        let sheet = print::Sheet {
            img_w: w,
            img_h: h,
            dib: &dib,
            img_mm_w: mm_w2,
            img_mm_h: mm_h2,
            page_mm_w: pw,
            page_mm_h: ph,
            margin_mm: self.print_margin_mm,
            filename: &fname,
            chips: &chips,
            rows: &rows,
            codes: &self.pm_codes,
            color_rows: self.pm_rows(),
        };
        let px_w = 640u32;
        let (pw2, ph2, px) = print::render_preview(&sheet, px_w)?;
        // DIB 是 BGR、自底向上 → egui 要 RGBA、自上而下
        let mut img = egui::ColorImage::new(
            [pw2 as usize, ph2 as usize],
            vec![egui::Color32::WHITE; pw2 as usize * ph2 as usize],
        );
        let stride = ((pw2 as usize * 3) + 3) / 4 * 4;
        for y in 0..ph2 as usize {
            let src_row = (ph2 as usize - 1 - y) * stride;
            for x in 0..pw2 as usize {
                let o = src_row + x * 3;
                img.pixels[y * pw2 as usize + x] = egui::Color32::from_rgb(px[o + 2], px[o + 1], px[o]);
            }
        }
        let tex = ctx.load_texture("print_sheet_prev", img, egui::TextureOptions::LINEAR);
        self.print_prev = Some((sig, tex));
        let _ = over;
        Some((pw2, ph2))
    }

    /// 非 Windows：准备预览要用的花型纹理（取景/纸张/边距一变就重新合成并重传）。
    ///
    /// 合成一次约 0.3~0.5 s，所以必须按签名缓存，不能每帧重算。
    #[cfg(not(windows))]
    fn ensure_sheet_prev(&mut self, ctx: &egui::Context) -> bool {
        let Some((_, mm_w, mm_h, _)) = self.sheet_layout() else {
            return false;
        };
        let Some((rx, ry, rw, rh)) = self.print_box_region() else {
            return false;
        };
        let sig = format!(
            "{rx}|{ry}|{rw}|{rh}|{mm_w:.2}|{mm_h:.2}|{}|{}",
            printmeta::to_json(&self.print_meta()),
            self.chips_sig()
        );
        if let Some((s, _)) = &self.print_prev_img {
            if *s == sig && self.print_prev_meta.is_some() {
                return true;
            }
        }
        let Some((w, h, dib, mmw, mmh)) = self.sheet_bitmap() else {
            return false;
        };
        let (wu, hu) = (w as usize, h as usize);
        if wu == 0 || hu == 0 {
            return false;
        }
        let stride = (wu * 3 + 3) / 4 * 4;
        if dib.len() < stride * hu {
            return false;
        }
        // DIB 是 24 位 BGR、自底向上 → egui 要 RGBA、自上而下
        let mut img = egui::ColorImage::new([wu, hu], vec![egui::Color32::WHITE; wu * hu]);
        for y in 0..hu {
            let src_row = (hu - 1 - y) * stride;
            for x in 0..wu {
                let o = src_row + x * 3;
                img.pixels[y * wu + x] =
                    egui::Color32::from_rgb(dib[o + 2], dib[o + 1], dib[o]);
            }
        }
        let tex = ctx.load_texture("print_sheet_img", img, egui::TextureOptions::LINEAR);
        self.print_prev_img = Some((sig, tex));
        self.print_prev_meta = Some((w, h, mmw, mmh));
        true
    }

    /// 非 Windows：把整张打印单按矢量画进 `ui`（花型是纹理，文字线条是矢量）。
    #[cfg(not(windows))]
    fn draw_sheet_preview(&self, ui: &mut egui::Ui, max_w: f32, max_h: f32) {
        let Some((img_w, img_h, mm_w, mm_h)) = self.print_prev_meta else {
            return;
        };
        let (pw, ph) = self.sheet_paper_mm();
        let sc = (max_w / pw).min(max_h / ph).max(0.05);
        let (rect, _resp) = ui.allocate_exact_size(
            egui::vec2(pw * sc, ph * sc),
            egui::Sense::hover(),
        );
        let p = ui.painter_at(rect);
        // 纸面 + 一圈细边框
        p.rect_filled(rect, 0.0, egui::Color32::WHITE);
        let st = egui::Stroke::new(1.0, egui::Color32::from_gray(190));
        p.line_segment([rect.left_top(), rect.right_top()], st);
        p.line_segment([rect.right_top(), rect.right_bottom()], st);
        p.line_segment([rect.right_bottom(), rect.left_bottom()], st);
        p.line_segment([rect.left_bottom(), rect.left_top()], st);

        let chips = self.sheet_chips();
        let rows = self.sheet_rows();
        let fname = self.pm_filename.clone();
        let sheet = print::Sheet {
            img_w,
            img_h,
            dib: &[],
            img_mm_w: mm_w,
            img_mm_h: mm_h,
            page_mm_w: pw,
            page_mm_h: ph,
            margin_mm: self.print_margin_mm,
            filename: &fname,
            chips: &chips,
            rows: &rows,
            codes: &self.pm_codes,
            color_rows: self.pm_rows(),
        };
        let mut cv = SheetPainter {
            p: &p,
            o: rect.min,
            k: sc / 10.0, // 1 逻辑单位 = 0.1 mm
            color: egui::Color32::from_rgb(0x20, 0x20, 0x20),
            tex: self.print_prev_img.as_ref().map(|(_, t)| t.id()),
        };
        if let Err(e) = print::draw_sheet(&mut cv, &sheet) {
            p.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                format!("预览失败：{e}"),
                egui::FontId::proportional(12.0),
                egui::Color32::from_rgb(200, 60, 60),
            );
        }
    }

    fn print_window(&mut self, ctx: &egui::Context) {
        if !self.print_open {
            return;
        }
        // 进来时拍个快照：窗口里改过任何一项就在结尾落盘
        let before = self.print_meta();
        let mut open_flag = true;
        let mut go = false;
        let mut repick = false;
        // 窗口高度压在屏幕内，保证底部的「打印…」永远点得到
        let max_h = (ctx.screen_rect().height() - 80.0).max(420.0);
        egui::Window::new("彩稿打印")
            .collapsible(false)
            .resizable(false)
            .default_width(800.0)
            .max_height(max_h)
            .open(&mut open_flag)
            .show(ctx, |ui| {
                if self.doc.is_none() {
                    ui.label("没有打开的文件");
                    return;
                }
                // 左：设置项　右：打印单预览
                ui.horizontal_top(|ui| {
                    ui.allocate_ui_with_layout(
                        egui::vec2(300.0, 0.0),
                        egui::Layout::top_down(egui::Align::LEFT),
                        |ui| {
                            if let Some((rx, ry, rw, rh)) = self.print_box_region() {
                                let dpi = self
                                    .doc
                                    .as_ref()
                                    .map(|d| if d.header.dpi > 1.0 { d.header.dpi } else { 360.0 })
                                    .unwrap_or(360.0);
                                ui.horizontal(|ui| {
                                    ui.label(format!(
                                        "打印区 {:.1}×{:.1} mm（{}×{} px）",
                                        rw as f32 / dpi * 25.4,
                                        rh as f32 / dpi * 25.4,
                                        rw,
                                        rh
                                    ));
                                    if ui.button("重新选…").clicked() {
                                        repick = true;
                                    }
                                });
                                ui.weak(format!("取景起点 ({rx},{ry})"));
                            } else {
                                ui.horizontal(|ui| {
                                    ui.label("还没有选打印区");
                                    if ui.button("在画布上选…").clicked() {
                                        repick = true;
                                    }
                                });
                            }
                            ui.separator();
                            ui.horizontal(|ui| {
                                ui.label("纸张");
                                egui::ComboBox::from_id_salt("paper")
                                    .selected_text(match self.print_paper {
                                        0 => "A5 148×210",
                                        1 => "A4 210×297",
                                        2 => "A3 297×420",
                                        3 => "A2 420×594",
                                        _ => "自定义",
                                    })
                                    .show_ui(ui, |ui| {
                                        let names = [
                                            "A5 148×210",
                                            "A4 210×297",
                                            "A3 297×420",
                                            "A2 420×594",
                                            "自定义",
                                        ];
                                        for (i, t) in names.iter().enumerate() {
                                            ui.selectable_value(&mut self.print_paper, i, *t);
                                        }
                                    });
                                ui.label("边距");
                                ui.add(
                                    egui::DragValue::new(&mut self.print_margin_mm)
                                        .speed(0.5)
                                        .range(0.0..=40.0)
                                        .suffix(" mm"),
                                );
                            });
                            if self.print_paper == 4 {
                                ui.horizontal(|ui| {
                                    ui.label("自定义 宽");
                                    ui.add(
                                        egui::DragValue::new(&mut self.print_pw_mm)
                                            .speed(1.0)
                                            .range(20.0..=2000.0),
                                    );
                                    ui.label("高");
                                    ui.add(
                                        egui::DragValue::new(&mut self.print_ph_mm)
                                            .speed(1.0)
                                            .range(20.0..=2000.0),
                                    );
                                    ui.label("mm");
                                });
                            }
                            ui.checkbox(
                                &mut self.print_fit,
                                "放不下时自动缩小（关 = 严格 1:1）",
                            );
                            ui.separator();
                            ui.weak("打印单信息（留空就只印标签，手写填）");
                            egui::Grid::new("pm")
                                .num_columns(2)
                                .spacing([8.0, 4.0])
                                .show(ui, |ui| {
                                    ui.label("印花工厂");
                                    ui.add_sized(
                                        [165.0, 20.0],
                                        egui::TextEdit::singleline(&mut self.pm_factory),
                                    );
                                    ui.end_row();
                                    ui.label("文件名");
                                    ui.add_sized(
                                        [165.0, 20.0],
                                        egui::TextEdit::singleline(&mut self.pm_filename),
                                    );
                                    ui.end_row();
                                    ui.label("布种");
                                    ui.add_sized(
                                        [165.0, 20.0],
                                        egui::TextEdit::singleline(&mut self.pm_breed),
                                    );
                                    ui.end_row();
                                    ui.label("光源");
                                    ui.add_sized(
                                        [165.0, 20.0],
                                        egui::TextEdit::singleline(&mut self.pm_light),
                                    );
                                    ui.end_row();
                                    ui.label("印花工艺");
                                    ui.add_sized(
                                        [165.0, 20.0],
                                        egui::TextEdit::singleline(&mut self.pm_craft),
                                    );
                                    ui.end_row();
                                    ui.label("抬头");
                                    ui.add_sized(
                                        [165.0, 20.0],
                                        egui::TextEdit::singleline(&mut self.pm_head),
                                    );
                                    ui.end_row();
                                    ui.label("份数");
                                    ui.add_sized(
                                        [165.0, 20.0],
                                        egui::TextEdit::singleline(&mut self.pm_copies),
                                    );
                                    ui.end_row();
                                    ui.label("工厂花号");
                                    ui.add_sized(
                                        [165.0, 20.0],
                                        egui::TextEdit::singleline(&mut self.pm_style_no),
                                    );
                                    ui.end_row();
                                    ui.label("配色行数");
                                    ui.weak(format!(
                                        "{}（按稿件套色数）",
                                        self.pm_rows()
                                    ));
                                    ui.end_row();
                                });
                            ui.separator();
                            if let Some((_sc, w, h, over)) = self.sheet_layout() {
                                let (pw, ph) = self.sheet_paper_mm();
                                ui.label(format!(
                                    "花型 {:.1}×{:.1} mm 于 {:.0}×{:.0} mm 纸",
                                    w, h, pw, ph
                                ));
                                if over {
                                    ui.colored_label(
                                        egui::Color32::from_rgb(200, 60, 60),
                                        "纸面放不下（花型+表头+填写区）",
                                    );
                                }
                            }
                            ui.separator();
                            ui.weak("每套色色号（印在配色行后面；填潘通色号后花型与色块按该色打印）");
                            let n_rows = self.pm_rows();
                            if self.pm_codes.len() < n_rows {
                                self.pm_codes.resize(n_rows, String::new());
                            }
                            // 从上到下编号（1,2,3…），一列竖不下再在右边加新列
                            let per_col =
                                (((max_h - 380.0) / 24.0).floor() as i64).clamp(6, 12) as usize;
                            let n_cols = (n_rows + per_col - 1) / per_col;
                            egui::Grid::new("codes_grid")
                                .num_columns(n_cols * 3)
                                .spacing([4.0, 3.0])
                                .show(ui, |ui| {
                                    for r in 0..per_col.min(n_rows) {
                                        for c in 0..n_cols {
                                            let i = c * per_col + r;
                                            if i >= n_rows {
                                                break;
                                            }
                                            ui.label(format!("{}", i + 1));
                                            let resp = ui.add_sized(
                                                [104.0, 20.0],
                                                egui::TextEdit::singleline(&mut self.pm_codes[i])
                                                    .hint_text("色号"),
                                            );
                                            if resp.changed() {
                                                // 主画布也按色号着色：改了色号要立刻重绘
                                                self.dirty = true;
                                            }
                                            match pantone::lookup(&self.pm_codes[i]) {
                                                Some(rgb) => {
                                                    ui.colored_label(
                                                        egui::Color32::from_rgb(
                                                            rgb[0], rgb[1], rgb[2],
                                                        ),
                                                        "■",
                                                    )
                                                    .on_hover_text("已认出该潘通色号，打印按此色");
                                                }
                                                None => {
                                                    ui.weak("·")
                                                        .on_hover_text("未识别（按原调色板颜色）");
                                                }
                                            }
                                        }
                                        ui.end_row();
                                    }
                                });
                        },
                    );
                    // 这里不能用 ui.separator()：横向布局里的竖分隔线会撑满整窗高度，
                    // 把下面的按钮行挤出裁剪区（表现为「按钮消失」）。
                    ui.add_space(12.0);
                    // 右：整张单子的缩略预览
                    ui.vertical(|ui| {
                        ui.weak("预览");
                        let rest = (max_h - 140.0).max(160.0);
                        #[cfg(windows)]
                        {
                            if let Some((w, h)) = self.sheet_preview(ctx) {
                                let sc = (430.0 / w as f32).min(rest / h as f32).min(1.0);
                                if let Some((_, tex)) = &self.print_prev {
                                    ui.add(egui::Image::new(tex).fit_to_exact_size(egui::vec2(
                                        w as f32 * sc,
                                        h as f32 * sc,
                                    )));
                                }
                            } else {
                                ui.label(
                                    egui::RichText::new("预览生成失败").size(12.0).weak(),
                                );
                            }
                        }
                        // 非 Windows：排版层直接画到 egui 画笔上，和 PDF 打印件同一份 draw_sheet
                        #[cfg(not(windows))]
                        {
                            if self.ensure_sheet_prev(ctx) {
                                self.draw_sheet_preview(ui, 430.0, rest);
                            } else {
                                ui.label(
                                    egui::RichText::new(
                                        "还没有选打印区：先点「在画布上选打印区」",
                                    )
                                    .size(12.0)
                                    .weak(),
                                );
                            }
                        }
                    });
                });

                ui.separator();
                ui.horizontal(|ui| {
                    if ui
                        .add_sized(
                            [120.0, 32.0],
                            egui::Button::new(egui::RichText::new("打印…").size(16.0).strong()),
                        )
                        .clicked()
                    {
                        go = true;
                    }
                    if ui.button("关闭").clicked() {
                        self.print_open = false;
                    }
                    if !self.print_msg.is_empty() {
                        ui.label(&self.print_msg);
                    }
                });
                ui.label("纸张最终以打印对话框里选的为准；两边不一致会缩放或裁切。");
                ui.weak("以上内容随稿件保存到同目录的 .jchprint 文件，下次打开自动带出");
            });
        // 窗口里改过任何一项（文字/色号/纸张/取景框）立刻写入侧车，关窗也不丢
        if self.print_meta() != before {
            self.save_print_meta();
        }
        if repick {
            self.start_pick_print();
            return;
        }
        if go {
            self.print_sheet_now(ctx);
        }
        if !open_flag {
            self.print_open = false;
        }
    }

    fn cut_window(&mut self, ctx: &egui::Context) {
        if !self.cut_open {
            return;
        }
        let (dpi, sw, sh) = match self.doc.as_ref() {
            Some(d) => (
                if d.header.dpi > 1.0 { d.header.dpi } else { 360.0 },
                d.header.width,
                d.header.height,
            ),
            None => (360.0, 0, 0),
        };
        let mut open_flag = true;
        let mut do_small = false;
        let mut do_big = false;
        let mut do_print = false;

        egui::Window::new("出片")
            .collapsible(false)
            .resizable(false)
            .open(&mut open_flag)
            .show(ctx, |ui| {
                ui.label(format!(
                    "当前 {}×{} 像素（{:.1}×{:.1} mm，{:.0} dpi）",
                    sw,
                    sh,
                    sw as f32 / dpi * 25.4,
                    sh as f32 / dpi * 25.4,
                    dpi
                ));
                ui.separator();
                // 有效区
                ui.horizontal(|ui| {
                    match self.tile_box.and_then(|r| r.clipped(sw, sh)) {
                        Some(r) => {
                            ui.label(format!(
                                "花回框：{}×{} px（{:.1}×{:.1} mm）",
                                r.w,
                                r.h,
                                r.w as f32 / dpi * 25.4,
                                r.h as f32 / dpi * 25.4
                            ));
                        }
                        None => {
                            ui.label("花回框：未框选（按整幅算）");
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("在画布上框选  K").clicked() {
                        self.start_pick_tile();
                    }
                    if ui.button("清除花回框").clicked() {
                        self.tile_box = None;
                        self.cut_msg = String::new();
                    }
                });
                egui::Grid::new("cut_margin")
                    .num_columns(4)
                    .spacing([6.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("裁切 上");
                        ui.add(egui::DragValue::new(&mut self.cut_t).speed(0.5).range(0.0..=2000.0));
                        ui.label("下");
                        ui.add(egui::DragValue::new(&mut self.cut_b).speed(0.5).range(0.0..=2000.0));
                        ui.end_row();
                        ui.label("左");
                        ui.add(egui::DragValue::new(&mut self.cut_l).speed(0.5).range(0.0..=2000.0));
                        ui.label("右");
                        ui.add(egui::DragValue::new(&mut self.cut_r).speed(0.5).range(0.0..=2000.0));
                        ui.end_row();
                    });
                ui.separator();
                ui.checkbox(&mut self.tile_on, "按花回连晒铺满（关 = 直接输出有效区）");
                egui::Grid::new("cut_rep")
                    .num_columns(4)
                    .spacing([6.0, 4.0])
                    .show(ui, |ui| {
                        ui.label("循环 横");
                        ui.add(
                            egui::DragValue::new(&mut self.rep_w)
                                .speed(1.0)
                                .range(8u32..=200000u32),
                        );
                        ui.label(if self.rep_w > 0 {
                            format!("= {:.1} mm 花回", self.rep_w as f32 / dpi * 25.4)
                        } else {
                            "= 未设".to_owned()
                        });
                        ui.label("门幅方向不要求整循环");
                        ui.end_row();
                        ui.label("纵");
                        ui.add(
                            egui::DragValue::new(&mut self.rep_h)
                                .speed(1.0)
                                .range(8u32..=200000u32),
                        );
                        ui.label(if self.rep_h > 0 {
                            format!("= {:.1} mm 圆网周长", self.rep_h as f32 / dpi * 25.4)
                        } else {
                            "= 未设".to_owned()
                        });
                        ui.label("应为周长的整数倍");
                        ui.end_row();
                    });
                ui.horizontal(|ui| {
                    if ui.button("自动检测循环").clicked() {
                        let det = self.doc.as_ref().map(|d| jch::detect_repeat(&d.planes[0]));
                        if let Some((rw, rh)) = det {
                            if let Some(v) = rw {
                                self.rep_w = v;
                            }
                            if let Some(v) = rh {
                                self.rep_h = v;
                            }
                            self.cut_msg = format!(
                                "检测到循环 横 {:?} 纵 {:?} px",
                                rw.map(|v| v as f32 / dpi * 25.4),
                                rh.map(|v| v as f32 / dpi * 25.4)
                            );
                        } else {
                            self.cut_msg = "检测失败".to_owned();
                        }
                    }
                    if ui.button("纵 = 320 mm").clicked() {
                        self.rep_h = (320.0 / 25.4 * dpi).round() as u32;
                        self.cut_h_mm = 320.0;
                    }
                    if ui.button("本图尺寸").clicked() {
                        self.rep_w = sw;
                        self.rep_h = sh;
                    }
                });
                ui.separator();
                egui::Grid::new("cut_grid")
                    .num_columns(4)
                    .spacing([8.0, 6.0])
                    .show(ui, |ui| {
                        ui.label("输出宽 (mm)");
                        ui.add(egui::DragValue::new(&mut self.cut_w_mm).speed(1.0).range(10.0..=20000.0));
                        ui.label(format!("= {} px", (self.cut_w_mm / 25.4 * dpi).round() as u32));
                        ui.label("");
                        ui.end_row();
                        ui.label("输出高 (mm)");
                        ui.add(egui::DragValue::new(&mut self.cut_h_mm).speed(1.0).range(10.0..=20000.0));
                        ui.label(format!("= {} px", (self.cut_h_mm / 25.4 * dpi).round() as u32));
                        let dst_h = (self.cut_h_mm / 25.4 * dpi).round().max(1.0) as f32;
                        ui.label(if self.rep_h > 0 {
                            let n = dst_h / self.rep_h as f32;
                            let snap = (n.round() * self.rep_h as f32 - dst_h).abs() as u32;
                            if snap <= 1 {
                                format!("= {} 个周长整", n.round() as u32)
                            } else {
                                format!("= {n:.2} 个周长，差 {snap} px 补齐")
                            }
                        } else {
                            String::new()
                        });
                        ui.end_row();
                    });
                ui.horizontal(|ui| {
                    if self.rep_h > 0 {
                        let cyc = self.rep_h as f32 / dpi * 25.4;
                        for n in 1..=4u32 {
                            if ui.button(format!("{n}×{:.0}mm", cyc)).clicked() {
                                self.cut_h_mm = cyc * n as f32;
                            }
                        }
                    }
                });
                ui.horizontal(|ui| {
                    if ui.button("套用当前文件尺寸").clicked() {
                        self.cut_w_mm = sw as f32 / dpi * 25.4;
                        self.cut_h_mm = sh as f32 / dpi * 25.4;
                    }
                    if ui.button("有效区尺寸").clicked() {
                        if let Some(r) = self
                            .tile_box
                            .unwrap_or(Rect::new(0, 0, sw, sh))
                            .clipped(sw, sh)
                        {
                            let px_mm = dpi / 25.4;
                            self.cut_w_mm = (r.w as f32 - (self.cut_l + self.cut_r) * px_mm)
                                .max(1.0)
                                / px_mm;
                            self.cut_h_mm = (r.h as f32 - (self.cut_t + self.cut_b) * px_mm)
                                .max(1.0)
                                / px_mm;
                        }
                    }
                });
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.button("出片到文件").clicked() {
                        do_small = true;
                    }
                    if ui.button("彩稿打印…").clicked() {
                        do_print = true;
                    }
                });
                ui.add_space(4.0);
                ui.label("输出与原文件同结构的 .JCH。勾选连晒时：横向按门幅裁断，纵向吸附到圆网周长整数倍。");
                if !self.cut_msg.is_empty() {
                    ui.separator();
                    ui.label(&self.cut_msg);
                }
            });

        self.cut_open = open_flag;
        if do_print {
            // 先到画布上选 200×200 mm 的打印区
            self.start_pick_print();
        } else if do_small || do_big {
            let w = (self.cut_w_mm / 25.4 * dpi).round().max(1.0) as u32;
            let mut h = (self.cut_h_mm / 25.4 * dpi).round().max(1.0) as u32;
            // 纵向吸附到圆网周长的整数倍：半个循环没法上机
            if self.tile_on && self.rep_h > 0 {
                let n = (h as f32 / self.rep_h as f32).round().max(1.0);
                h = n as u32 * self.rep_h;
            }
            self.cut_out(w, h, self.tile_on);
        }
    }

    fn menu(&mut self, ui: &mut egui::Ui) {
        egui::menu::bar(ui, |ui| {
            ui.menu_button("文件", |ui| {
                if ui.button("打开…  Ctrl+O").clicked() {
                    ui.close();
                    self.open_dialog = true;
                }
                let has = self.doc.is_some();
                if ui.add_enabled(has, egui::Button::new("另存为 JCH  Ctrl+S")).clicked() {
                    ui.close();
                    self.save_as();
                }
                if ui.add_enabled(has, egui::Button::new("关闭")).clicked() {
                    self.doc = None;
                    self.path = None;
                    self.tex = None;
                    self.on.clear();
                    ui.close();
                }
                ui.separator();
                if ui.button("退出").clicked() {
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });

            let has = self.doc.is_some();
            ui.menu_button("出片", |ui| {
                if ui
                    .add_enabled(has, egui::Button::new("出片设置…"))
                    .clicked()
                {
                    ui.close();
                    self.cut_open = true;
                }
                if ui
                    .add_enabled(has, egui::Button::new("在画布上框选花回  K"))
                    .clicked()
                {
                    ui.close();
                    self.start_pick_tile();
                }
                ui.separator();
                if ui
                    .add_enabled(has, egui::Button::new("彩稿打印…  Ctrl+P（先选 200×200mm 打印区）"))
                    .clicked()
                {
                    ui.close();
                    self.start_pick_print();
                }
                if ui
                    .add_enabled(has, egui::Button::new("导出打印单 PDF（同打印版式）"))
                    .clicked()
                {
                    ui.close();
                    self.export_pdf_now();
                }
                ui.separator();
                if ui
                    .add_enabled(has, egui::Button::new("按当前尺寸出片"))
                    .clicked()
                {
                    ui.close();
                    if let Some(d) = self.doc.as_ref() {
                        let (w, h) = (d.header.width, d.header.height);
                        self.cut_out(w, h, false);
                    }
                }
            });

            ui.menu_button("视图", |ui| {
                if ui.button("适应窗口  F").clicked() {
                    self.fit_pending = true;
                    ui.close();
                }
                if ui.button("实际像素  1").clicked() {
                    self.zoom = 1.0;
                    self.dirty = true;
                    ui.close();
                }
                if ui.button("放大  +").clicked() {
                    self.zoom *= 1.25;
                    self.dirty = true;
                }
                if ui.button("缩小  -").clicked() {
                    self.zoom /= 1.25;
                    self.dirty = true;
                }
                ui.separator();
                if ui.button("显示全部套色").clicked() {
                    self.on.iter_mut().for_each(|v| *v = true);
                    self.dirty = true;
                    ui.close();
                }
            });

            if let Some(doc) = &self.doc {
                ui.separator();
                ui.label(format!("{} 套色", doc.channel_count()));
            }
        });
    }

    fn toolbar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            let nch = self.doc.as_ref().map(|d| d.planes.len()).unwrap_or(0);
            let has = nch > 0;
            let plate = if has { plate_no(self.active_ch(), nch) } else { 0 };
            ui.label("当前套色");
            egui::ComboBox::from_id_salt("plate_pick")
                .width(96.0)
                .selected_text(if has {
                    format!("第 {plate} 套")
                } else {
                    "—".to_owned()
                })
                .show_ui(ui, |ui| {
                    // 下拉也按第 1…N 套的顺序列，和左栏套色版一致
                    for p in 1..=nch {
                        let ch = jch::channel_of(p, nch);
                        if ui
                            .selectable_label(self.active_ch() == ch, format!("第 {p} 套"))
                            .clicked()
                        {
                            self.active = ch;
                        }
                    }
                });
            ui.separator();

            for (t, label, key) in [
                (Tool::Pan, "平移", "H"),
                (Tool::Brush, "画笔", "B"),
                (Tool::Eraser, "橡皮", "E"),
                (Tool::FillRect, "矩形填墨", "R"),
                (Tool::ClearRect, "矩形清墨", "T"),
            ] {
                if ui
                    .selectable_label(self.tool == t, label)
                    .on_hover_text(format!("快捷键 {key}"))
                    .clicked()
                {
                    self.tool = t;
                }
            }

            ui.separator();
            ui.label("笔尖");
            ui.add(
                egui::DragValue::new(&mut self.brush)
                    .clamp_range(0..=64)
                    .suffix(" 像素"),
            );
            ui.separator();
            if ui
                .add_enabled(!self.undo.is_empty(), egui::Button::new("撤销"))
                .on_hover_text("Ctrl+Z")
                .clicked()
            {
                self.undo();
            }
            if ui
                .add_enabled(!self.redo.is_empty(), egui::Button::new("重做"))
                .on_hover_text("Ctrl+Y")
                .clicked()
            {
                self.redo();
            }
            ui.separator();
            ui.weak(format!("撤销 {} 步 / {:.0} MB", self.undo.len(), self.undo_bytes as f64 / 1048576.0));
        });
    }

    fn channel_panel(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.heading("套色版");
        ui.separator();
        let Self {
            doc, on, dirty, pal, ink, active, ..
        } = self;
        let act = active;
        let Some(doc) = doc else {
            ui.label("未打开文件");
            return;
        };
        let nch = doc.planes.len();
        let total = doc.header.width as f64 * doc.header.height as f64;
        let mut changed = false;
        egui::ScrollArea::vertical().show(ui, |ui| {
            let active = *act;
            // 列表按**套色号从小到大**排（第 1 套在最上），与文件里的通道序相反：
            // 文件第 0 通道 = 第 N 套，所以这里按 plate 循环、再换算成通道号。
            for plate in 1..=nch {
                let i = jch::palette::channel_of(plate, nch);
                let pct = ink.get(i).copied().unwrap_or(0) as f64 * 100.0 / total;
                let col = pal.color(i);
                ui.horizontal(|ui| {
                    if ui.checkbox(&mut on[i], "").changed() {
                        changed = true;
                    }
                    let mut rgb = col;
                    if ui
                        .color_edit_button_srgb(&mut rgb)
                        .on_hover_text("点此取色（真实色卡颜色）")
                        .changed()
                    {
                        pal.set(i, rgb);
                        changed = true;
                    }
                    let sel = ui
                        .selectable_label(active == i, format!("第 {plate} 套"))
                        .on_hover_text(format!("点选为当前编辑套色（{}）", jch::palette::hex(col)));
                    if sel.clicked() {
                        *act = i;
                        changed = true;
                    }
                });
                ui.horizontal(|ui| {
                    ui.add_space(20.0);
                    ui.weak(format!("着墨 {pct:.2}%"));
                });
                ui.add_space(4.0);
            }
        });
        if changed {
            *dirty = true;
        }
        ui.separator();
        ui.weak(format!("配色 {}", pal.source));
        ui.weak(format!("版本 0x{:X}", doc.header.version));
        ui.weak(format!("行宽 {} 字节", doc.header.row_bytes()));
    }

    fn status_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal(|ui| {
            ui.label(&self.status);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if let Some((x, y)) = self.cursor_world {
                    ui.monospace(format!("x={x} y={y}"));
                }
                ui.monospace(format!("{:.0}%", self.zoom * 100.0));
                if self.render_ms > 0.0 {
                    ui.monospace(format!("{:.1} ms", self.render_ms));
                }
                ui.separator();
                let dirty_mark = if self.undo.is_empty() { "" } else { " ●" };
                ui.monospace(format!(
                    "撤销 {} / 重做 {}{}",
                    self.undo.len(),
                    self.redo.len(),
                    dirty_mark
                ));
            });
        });
    }

    fn open_dialog_window(&mut self, ctx: &egui::Context) {
        if !self.open_dialog {
            return;
        }
        let mut open_flag = true;
        let mut cancel = false;
        let mut submit = false;
        let mut path = std::mem::take(&mut self.path_input);

        egui::Window::new("打开文件")
            .collapsible(false)
            .resizable(false)
            .open(&mut open_flag)
            .show(ctx, |ui| {
                ui.label("输入 .JCH 完整路径，或直接把文件拖进窗口");
                let resp = ui.add(
                    egui::TextEdit::singleline(&mut path)
                        .desired_width(560.0)
                        .hint_text(r"D:\xxx.JCH"),
                );
                ui.horizontal(|ui| {
                    if ui.button("打开").clicked() {
                        submit = true;
                    }
                    if ui.button("取消").clicked() {
                        cancel = true;
                    }
                });
                if resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                    submit = true;
                }
            });

        self.path_input = path;
        self.open_dialog = open_flag && !cancel && !submit;
        if submit {
            let p = self.path_input.trim().trim_matches('"').to_string();
            if !p.is_empty() {
                self.open(PathBuf::from(p));
            }
        }
    }

    fn canvas(&mut self, ui: &mut egui::Ui) {
        let avail = ui.available_size();
        let (rect, resp) = ui.allocate_exact_size(avail, egui::Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        painter.rect_filled(rect, 0.0, egui::Color32::from_gray(46));

        if self.doc.is_none() {
            painter.text(
                rect.center(),
                egui::Align2::CENTER_CENTER,
                "拖入 .JCH 文件开始",
                egui::FontId::proportional(20.0),
                egui::Color32::from_gray(120),
            );
            return;
        }

        let (w, h) = {
            let hd = &self.doc.as_ref().unwrap().header;
            (hd.width as f32, hd.height as f32)
        };

        if self.fit_pending && rect.width() > 10.0 {
            let z = (rect.width() / w).min(rect.height() / h) * 0.96;
            self.zoom = z.max(0.0005);
            self.center = egui::vec2(w / 2.0, h / 2.0);
            self.fit_pending = false;
            self.dirty = true;
        }

        // 框选花回 / 拖动打印取景框：左键专用于这件事，不能再顺手把画面拖走
        let picking = self.picking_tile || self.picking_print;
        if picking {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Crosshair);
        }

        // 平移：中键 / 右键拖动，或工具为“平移”时左键拖动（框选模式下左键让位给拉框）
        let pan_drag = resp.dragged_by(egui::PointerButton::Middle)
            || resp.dragged_by(egui::PointerButton::Secondary)
            || (!picking && self.tool == Tool::Pan && resp.dragged_by(egui::PointerButton::Primary));
        if pan_drag {
            self.center -= resp.drag_delta() / self.zoom;
            self.dirty = true;
        }
        if resp.hovered() {
            let scroll = ui.input(|i| i.raw_scroll_delta.y);
            if scroll.abs() > 0.01 {
                let p = ui.input(|i| i.pointer.hover_pos()).unwrap_or(rect.center());
                let before = self.screen_to_world(p, rect);
                self.zoom = (self.zoom * (scroll * 0.0018).exp()).clamp(0.0005, 64.0);
                let after = self.screen_to_world(p, rect);
                self.center += before - after;
                self.dirty = true;
            }
        }

        if resp.hovered() {
            if let Some(p) = ui.input(|i| i.pointer.hover_pos()) {
                let wpt = self.screen_to_world(p, rect);
                self.cursor_world =
                    if wpt.x >= 0.0 && wpt.y >= 0.0 && wpt.x < w && wpt.y < h {
                        Some((wpt.x as u32, wpt.y as u32))
                    } else {
                        None
                    };
            }
        }

        // ---- 编辑事件 ----
        // ---- 打印取景框：拖动整框（尺寸固定），Enter 确认 / Esc 取消 ----
        if self.picking_print && self.doc.is_some() {
            let primary = egui::PointerButton::Primary;
            let (sw, sh) = match self.doc.as_ref() {
                Some(d) => (d.header.width as i32, d.header.height as i32),
                None => (0, 0),
            };
            if resp.hovered() {
                ui.ctx().set_cursor_icon(if resp.dragged_by(primary) {
                    egui::CursorIcon::Grabbing
                } else {
                    egui::CursorIcon::Grab
                });
            }
            if resp.dragged_by(primary) {
                if let Some(mut r) = self.print_box {
                    let d = resp.drag_delta() / self.zoom;
                    r.x = (r.x + d.x.round() as i32).clamp(0, (sw - r.w as i32).max(0));
                    r.y = (r.y + d.y.round() as i32).clamp(0, (sh - r.h as i32).max(0));
                    self.print_box = Some(r);
                    self.dirty = true;
                }
            }
            if ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                self.picking_print = false;
                self.print_open = true;
                self.status = "打印区已确定".to_owned();
                self.dirty = true;
                // 取景框位置也一起记进侧车
                self.save_print_meta();
            }
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.picking_print = false;
                self.print_open = true;
                self.status = "已取消，保留原打印区".to_owned();
                self.dirty = true;
            }
        } else if self.picking_tile && self.doc.is_some() {
            let primary = egui::PointerButton::Primary;
            let ptr = ui.input(|i| i.pointer.interact_pos());
            if resp.drag_started_by(primary) {
                if let Some(p) = ptr {
                    let w = self.screen_to_world(p, rect);
                    self.rect_anchor = Some((w.x, w.y));
                    self.rect_preview = Some((w.x, w.y));
                }
            }
            if resp.dragged_by(primary) {
                if let Some(p) = ptr {
                    let w = self.screen_to_world(p, rect);
                    self.rect_preview = Some((w.x, w.y));
                    self.dirty = true;
                }
            }
            if resp.drag_stopped_by(primary) {
                let mut done = false;
                if let (Some(a), Some(p)) = (self.rect_anchor.take(), ptr) {
                    let w = self.screen_to_world(p, rect);
                    self.rect_preview = None;
                    let (sw, sh, dpi) = match self.doc.as_ref() {
                        Some(d) => (
                            d.header.width,
                            d.header.height,
                            if d.header.dpi > 1.0 { d.header.dpi } else { 360.0 },
                        ),
                        None => (0, 0, 360.0),
                    };
                    let px_mm = dpi / 25.4;
                    match Rect::from_points(a, (w.x, w.y)).clipped(sw, sh) {
                        Some(r) if r.w >= 8 && r.h >= 8 => {
                            self.tile_box = Some(r);
                            self.cut_msg = format!(
                                "花回框 {}×{} px（{:.1}×{:.1} mm）",
                                r.w,
                                r.h,
                                r.w as f32 / px_mm,
                                r.h as f32 / px_mm
                            );
                            self.status = self.cut_msg.clone();
                            done = true;
                        }
                        _ => {
                            // 框太小不算数，继续留在框选模式，免得用户还得再点一次菜单
                            self.cut_msg = "框太小，请在画布上重新拖一个更大的框（Esc 取消）".to_owned();
                            self.status = self.cut_msg.clone();
                        }
                    }
                }
                if done {
                    self.picking_tile = false;
                    self.cut_open = true; // 框完把出片窗口叫回来
                }
                self.dirty = true;
            }
            // Esc 取消框选
            if ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                self.picking_tile = false;
                self.rect_anchor = None;
                self.rect_preview = None;
                self.cut_open = true;
                self.status = "已取消框选".to_owned();
                self.dirty = true;
            }
        } else if self.tool != Tool::Pan && self.doc.is_some() {
            let primary = egui::PointerButton::Primary;
            let ptr = ui.input(|i| i.pointer.interact_pos());
            let rect_tool = matches!(self.tool, Tool::FillRect | Tool::ClearRect);

            // 防误触：不再让“单击”落笔。单击（含抖动不足 2px 的拖拽）什么都不做，
            // 必须真正拖动才落墨；想画一个点就拖一小段。
            const MIN_MOVE: f32 = 2.0;

            if resp.drag_started_by(primary) {
                if let Some(p) = ptr {
                    self.stroke_moved = 0.0;
                    let w = self.screen_to_world(p, rect);
                    if rect_tool {
                        self.rect_anchor = Some((w.x, w.y));
                        self.rect_preview = Some((w.x, w.y));
                    } else {
                        self.begin_stroke(w.x.floor() as i32, w.y.floor() as i32);
                    }
                }
            }

            if resp.dragged_by(primary) {
                self.stroke_moved += resp.drag_delta().length();
                if let Some(p) = ptr {
                    let w = self.screen_to_world(p, rect);
                    match self.tool {
                        Tool::FillRect | Tool::ClearRect => {
                            if self.rect_anchor.is_some() {
                                self.rect_preview = Some((w.x, w.y));
                                self.dirty = true;
                            }
                        }
                        _ => self.extend_stroke(w.x.floor() as i32, w.y.floor() as i32),
                    }
                }
            }

            if resp.drag_stopped_by(primary) {
                let moved = self.stroke_moved;
                self.stroke_moved = 0.0;
                if moved < MIN_MOVE {
                    // 位移不够：整体回滚，不留痕迹、不占撤销栈。
                    self.rect_anchor = None;
                    self.rect_preview = None;
                    self.cancel_stroke();
                    self.status = "位移不足 2 像素，已忽略（防误触）".to_owned();
                } else if let (Some(a), Some(p)) = (self.rect_anchor.take(), ptr) {
                    let w = self.screen_to_world(p, rect);
                    self.rect_preview = None;
                    self.apply_rect(a, (w.x, w.y));
                } else {
                    self.end_stroke();
                }
                self.dirty = true;
            }
        }

        if self.dirty {
            self.rerender(ui, rect);
            self.dirty = false;
        }

        if let Some(tex) = &self.tex {
            painter.image(
                tex.id(),
                rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                egui::Color32::WHITE,
            );
        }

        // 已设定的花回框（出片有效区）
        if let Some(r) = self.tile_box {
            let z = self.zoom;
            let c = self.center;
            let p0 = rect.center() + egui::vec2(r.x as f32 - c.x, r.y as f32 - c.y) * z;
            let p1 = p0 + egui::vec2(r.w as f32, r.h as f32) * z;
            let sel = egui::Rect::from_min_max(p0, p1);
            painter.rect_stroke(
                sel,
                0.0,
                egui::Stroke::new(1.5, egui::Color32::from_rgb(255, 170, 60)),
                egui::StrokeKind::Inside,
            );
        }

        // 打印取景框（200×200 mm）：虚线内缩 + 半透明遮罩压暗框外
        if let Some(r) = self.print_box {
            let z = self.zoom;
            let c = self.center;
            let p0 = rect.center() + egui::vec2(r.x as f32 - c.x, r.y as f32 - c.y) * z;
            let p1 = p0 + egui::vec2(r.w as f32, r.h as f32) * z;
            let sel = egui::Rect::from_min_max(p0, p1);
            let active = self.picking_print;
            let col = egui::Color32::from_rgb(255, 140, 40);
            if active {
                // 框外压暗，一眼看出会印哪一块
                let dim = egui::Color32::from_black_alpha(70);
                let mut draw = |a: egui::Rect| {
                    if a.width() > 0.5 && a.height() > 0.5 {
                        painter.rect_filled(a, 0.0, dim);
                    }
                };
                draw(egui::Rect::from_min_max(rect.left_top(), egui::pos2(rect.right(), sel.top())));
                draw(egui::Rect::from_min_max(egui::pos2(rect.left(), sel.bottom()), rect.right_bottom()));
                draw(egui::Rect::from_min_max(egui::pos2(rect.left(), sel.top()), egui::pos2(sel.left(), sel.bottom())));
                draw(egui::Rect::from_min_max(egui::pos2(sel.right(), sel.top()), egui::pos2(rect.right(), sel.bottom())));
            }
            painter.rect_stroke(
                sel,
                0.0,
                egui::Stroke::new(if active { 2.5 } else { 1.5 }, col),
                egui::StrokeKind::Inside,
            );
            let dpi = self
                .doc
                .as_ref()
                .map(|d| if d.header.dpi > 1.0 { d.header.dpi } else { 360.0 })
                .unwrap_or(360.0);
            let px_mm = dpi / 25.4;
            let label = format!(
                "{:.1}×{:.1} mm  {}×{} px",
                r.w as f32 / px_mm,
                r.h as f32 / px_mm,
                r.w,
                r.h
            );
            let tp = sel.left_top() + egui::vec2(4.0, -20.0);
            let galley = painter.layout_no_wrap(
                label,
                egui::FontId::proportional(13.0),
                egui::Color32::from_rgb(255, 200, 120),
            );
            painter.rect_filled(
                egui::Rect::from_min_size(tp, galley.size() + egui::vec2(8.0, 4.0)),
                3.0,
                egui::Color32::from_black_alpha(170),
            );
            painter.galley(tp + egui::vec2(4.0, 2.0), galley, egui::Color32::WHITE);
        }

        // 矩形工具的实时框 / 框选花回时的实时框
        if let (Some(a), Some(b)) = (self.rect_anchor, self.rect_preview) {
            let r = Rect::from_points(a, b);
            let z = self.zoom;
            let c = self.center;
            let p0 = rect.center() + egui::vec2(r.x as f32 - c.x, r.y as f32 - c.y) * z;
            let p1 = p0 + egui::vec2(r.w as f32, r.h as f32) * z;
            let sel = egui::Rect::from_min_max(p0, p1);
            let picking = self.picking_tile;
            let col = if picking {
                egui::Color32::from_rgb(255, 140, 40)
            } else {
                egui::Color32::from_rgb(90, 200, 255)
            };
            painter.rect_stroke(
                sel,
                0.0,
                egui::Stroke::new(if picking { 2.0 } else { 1.0 }, col),
                egui::StrokeKind::Inside,
            );
            if picking || self.tool == Tool::FillRect {
                painter.rect_filled(sel, 0.0, egui::Color32::from_rgba_unmultiplied(col.r(), col.g(), col.b(), 28));
            }
            if picking {
                let dpi = self
                    .doc
                    .as_ref()
                    .map(|d| if d.header.dpi > 1.0 { d.header.dpi } else { 360.0 })
                    .unwrap_or(360.0);
                let px_mm = dpi / 25.4;
                painter.text(
                    sel.left_top() + egui::vec2(4.0, -18.0),
                    egui::Align2::LEFT_TOP,
                    format!("{}×{} px  {:.1}×{:.1} mm", r.w, r.h, r.w as f32 / px_mm, r.h as f32 / px_mm),
                    egui::FontId::proportional(13.0),
                    egui::Color32::from_rgb(255, 140, 40),
                );
            }
        }

        // 框选模式提示条
        if self.picking_tile {
            let bar = egui::Rect::from_min_size(
                rect.left_top() + egui::vec2(10.0, 10.0),
                egui::vec2(430.0, 26.0),
            );
            painter.rect_filled(bar, 4.0, egui::Color32::from_black_alpha(170));
            painter.text(
                bar.center(),
                egui::Align2::CENTER_CENTER,
                "框选花回：按住左键在画布上拖一个框（Esc 取消）",
                egui::FontId::proportional(14.0),
                egui::Color32::from_rgb(255, 200, 120),
            );
        }
        // 打印取景提示条
        if self.picking_print {
            let bar = egui::Rect::from_min_size(
                rect.left_top() + egui::vec2(10.0, 10.0),
                egui::vec2(560.0, 26.0),
            );
            painter.rect_filled(bar, 4.0, egui::Color32::from_black_alpha(180));
            painter.text(
                bar.center(),
                egui::Align2::CENTER_CENTER,
                "彩稿打印：拖动橙框选要打印的花型（Enter 确认 · Esc 取消）",
                egui::FontId::proportional(14.0),
                egui::Color32::from_rgb(255, 200, 120),
            );
        }
    }

    /// 进入框选花回模式：先收起出片窗口，免得它挡住要拖的画布。
    fn start_pick_tile(&mut self) {
        if self.doc.is_none() {
            return;
        }
        self.picking_tile = true;
        self.cut_open = false;
        self.rect_anchor = None;
        self.rect_preview = None;
        self.cut_msg = "在画布上拖一个框，圈住净花回（不含图名/色标）；Esc 取消".to_owned();
        self.status = self.cut_msg.clone();
        self.dirty = true;
    }

    fn screen_to_world(&self, p: egui::Pos2, rect: egui::Rect) -> egui::Vec2 {
        self.center + (p - rect.center()) / self.zoom
    }

    fn rerender(&mut self, ui: &egui::Ui, rect: egui::Rect) {
        let Some(doc) = &self.doc else { return };
        let t0 = std::time::Instant::now();

        let ow = rect.width().max(1.0).min(4096.0) as u32;
        let oh = rect.height().max(1.0).min(4096.0) as u32;
        let ww = ow as f32 / self.zoom;
        let wh = oh as f32 / self.zoom;
        let x0 = self.center.x - ww / 2.0;
        let y0 = self.center.y - wh / 2.0;

        let pal = self.print_palette();
        let img = render_viewport(doc, &self.pyr, &self.on, &pal, x0, y0, ww, wh, ow, oh);
        self.tex = Some(ui.ctx().load_texture(
            "viewport",
            img,
            egui::TextureOptions::NEAREST,
        ));
        self.render_ms = t0.elapsed().as_secs_f64() * 1000.0;
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        // 异步打印的回执：主队列里写的，这里取走
        if let Ok(mut g) = self.print_out.lock() {
            if let Some(m) = g.take() {
                self.print_msg = m.clone();
                self.status = m;
                self.print_busy = false;
            }
        }
        let dropped = ctx.input(|i| {
            i.raw
                .dropped_files
                .first()
                .and_then(|f| f.path.clone())
        });
        if let Some(p) = dropped {
            self.open(p);
        }

        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::O)) {
            self.open_dialog = true;
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::S)) {
            self.save_as();
        }
        if ctx.input(|i| i.key_pressed(egui::Key::F)) {
            self.fit_pending = true;
        }
        if ctx.input(|i| i.key_pressed(egui::Key::Num1)) {
            self.zoom = 1.0;
            self.dirty = true;
        }
        // 框选花回：K 进入（Esc 在画布里取消）
        if ctx.input(|i| i.key_pressed(egui::Key::K)) && !ctx.wants_keyboard_input() {
            self.start_pick_tile();
        }
        // 彩稿打印：Ctrl+P —— 没选过打印区就先让选，选过就直接开打印窗口
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::P))
            && self.doc.is_some()
        {
            if self.print_box.is_some() {
                self.print_open = true;
            } else {
                self.start_pick_print();
            }
        }
        // 工具快捷键
        let shift = ctx.input(|i| i.modifiers.shift);
        if !ctx.wants_keyboard_input() {
            for (k, t) in [
                (egui::Key::H, Tool::Pan),
                (egui::Key::B, Tool::Brush),
                (egui::Key::E, Tool::Eraser),
                (egui::Key::R, Tool::FillRect),
                (egui::Key::T, Tool::ClearRect),
            ] {
                if ctx.input(|i| i.key_pressed(k)) {
                    self.tool = t;
                }
            }
            if ctx.input(|i| i.key_pressed(egui::Key::OpenBracket)) {
                self.brush = (self.brush - if shift { 4 } else { 1 }).max(0);
            }
            if ctx.input(|i| i.key_pressed(egui::Key::CloseBracket)) {
                self.brush = (self.brush + if shift { 4 } else { 1 }).min(64);
            }
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Z)) {
            if shift {
                self.redo();
            } else {
                self.undo();
            }
        }
        if ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::Y)) {
            self.redo();
        }

        egui::TopBottomPanel::top("menubar").show(ctx, |ui| self.menu(ui));
        egui::TopBottomPanel::top("toolbar").show(ctx, |ui| self.toolbar(ui));
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| self.status_bar(ui));
        egui::SidePanel::left("channels")
            .exact_width(190.0)
            .show(ctx, |ui| self.channel_panel(ui));
        egui::CentralPanel::default()
            .frame(egui::Frame::NONE)
            .show(ctx, |ui| self.canvas(ui));

        self.open_dialog_window(ctx);
        self.cut_window(ctx);
        self.print_window(ctx);
    }
}

/// 把可见世界区域采样成 RGBA 图。
///
/// 合成模型：白纸为底，按套色顺序逐版叠加，按覆盖率做 alpha 混合。
/// 缩小时走金字塔，避免直接抽样把网点丢掉（否则一片彩色噪点）。
fn render_viewport(
    doc: &Jch,
    pyr: &[jch::PlanePyramid],
    on: &[bool],
    pal: &Palette,
    x0: f32,
    y0: f32,
    ww: f32,
    wh: f32,
    ow: u32,
    oh: u32,
) -> egui::ColorImage {
    let mut data = vec![255u8; (ow as usize) * (oh as usize) * 4];
    let iw = doc.header.width as f32;
    let ih = doc.header.height as f32;
    let sx = ww / ow as f32;
    let sy = wh / oh as f32;

    // 每个屏幕像素覆盖多少图像像素 → 选择金字塔层级（取最接近 1:1 的一级）
    let max_lv = pyr.iter().map(|p| p.max_level()).max().unwrap_or(0);
    let lv = if sx <= 1.0 {
        0
    } else {
        (sx.log2().round() as usize).min(max_lv)
    };

    let active: Vec<(usize, [u8; 3])> = (0..doc.planes.len())
        .filter(|&i| on.get(i).copied().unwrap_or(false))
        .map(|i| (i, pal.color(i)))
        .collect();

    for j in 0..oh {
        let wy = y0 + (j as f32 + 0.5) * sy;
        if wy < 0.0 || wy >= ih {
            continue;
        }
        let iy = wy as u32;
        let row_base = (j as usize) * (ow as usize) * 4;
        for i in 0..ow {
            let wx = x0 + (i as f32 + 0.5) * sx;
            if wx < 0.0 || wx >= iw {
                continue;
            }
            let ix = wx as u32;
            let mut px = [255u32, 255, 255];
            for &(ch, col) in &active {
                let cover = if lv == 0 {
                    if doc.planes[ch].get(ix, iy) {
                        255u32
                    } else {
                        0
                    }
                } else {
                    pyr.get(ch)
                        .and_then(|p| p.level(lv))
                        .map(|l| l.at(ix >> lv, iy >> lv) as u32)
                        .unwrap_or(0)
                };
                if cover > 0 {
                    let a = cover;
                    let inv = 255 - a;
                    px[0] = (col[0] as u32 * a + px[0] * inv) / 255;
                    px[1] = (col[1] as u32 * a + px[1] * inv) / 255;
                    px[2] = (col[2] as u32 * a + px[2] * inv) / 255;
                }
            }
            let o = row_base + (i as usize) * 4;
            data[o] = px[0] as u8;
            data[o + 1] = px[1] as u8;
            data[o + 2] = px[2] as u8;
        }
    }

    egui::ColorImage::from_rgba_unmultiplied([ow as usize, oh as usize], &data)
}
