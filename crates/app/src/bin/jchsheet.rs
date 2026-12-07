//! 打印单自检：不连打印机，把「彩稿打印单」画到内存位图存成 BMP，肉眼核对版式。
//!
//! 用法：jchsheet <文件.JCH> <输出.bmp> [花型毫米=200] [预览宽像素=1400] [x] [y]

use jch::Palette;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 2 {
        eprintln!("用法：jchsheet <文件.JCH> <输出.bmp> [花型mm] [预览宽] [x] [y]");
        std::process::exit(2);
    }
    let path = &a[0];
    let out = &a[1];
    let mm: f32 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(200.0);
    let pw: u32 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(1400);

    let doc = match jch::Jch::open(path) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("解析失败：{e}");
            std::process::exit(1);
        }
    };
    let dpi = if doc.header.dpi > 1.0 {
        doc.header.dpi
    } else {
        360.0
    };
    let (sw, sh) = (doc.header.width, doc.header.height);
    let side = ((mm / 25.4 * dpi).round() as u32).min(sw.min(sh)).max(8);

    // 取景位置：默认居中，也可命令行指定
    let x = a
        .get(4)
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(((sw - side) / 2) as i32)
        .clamp(0, (sw - side) as i32);
    let y = a
        .get(5)
        .and_then(|s| s.parse::<i32>().ok())
        .unwrap_or(((sh - side) / 2) as i32)
        .clamp(0, (sh - side) as i32);

    let pal = Palette::from_file(&doc.colors).unwrap_or_else(|| Palette::pseudo(doc.planes.len()));
    // 备料 300 dpi
    let out_px = ((mm / 25.4 * 300.0).round() as u32).clamp(1, side);
    let (w, h, dib) = jch::render::composite_dib(&doc, &pal, x as u32, y as u32, side, side, out_px, out_px);

    let chips: Vec<(u8, u8, u8)> = (0..doc.planes.len())
        .map(|i| {
            let c = pal.color(i);
            (c[0], c[1], c[2])
        })
        .collect();
    let fname = std::path::Path::new(path)
        .file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default();
    let rows = vec![
        ("布种".to_owned(), String::new()),
        ("光源".to_owned(), String::new()),
        ("印花工艺".to_owned(), String::new()),
        ("抬头".to_owned(), String::new()),
    ];
    // 自检用：给前几套填个色号，验证「配色 N：色号」的排版
    let demo = ["19-1533TCX", "18-1652TCX", "16-6318TCX", "14-0827TCX"];
    let codes: Vec<String> = (0..chips.len())
        .map(|i| demo.get(i).map(|s| s.to_string()).unwrap_or_default())
        .collect();
    let sheet = print::Sheet {
        img_w: w,
        img_h: h,
        dib: &dib,
        img_mm_w: mm,
        img_mm_h: mm,
        page_mm_w: 210.0,
        page_mm_h: 297.0,
        margin_mm: 4.0,
        filename: &fname,
        chips: &chips,
        rows: &rows,
        codes: &codes,
        color_rows: chips.len().max(1),
    };
    let Some((pw2, ph2, px)) = print::render_preview(&sheet, pw) else {
        eprintln!("内存位图创建失败");
        std::process::exit(1);
    };
    let bmp = jch::render::dib_to_bmp(pw2, ph2, &px);
    if let Err(e) = std::fs::write(out, &bmp) {
        eprintln!("写文件失败：{e}");
        std::process::exit(1);
    }
    println!(
        "花型 {:.1}×{:.1} mm（源 {}×{} px @{:.0}dpi，取景 {},{}）→ 预览 {}×{} px → {}",
        mm, mm, w, h, dpi, x, y, pw2, ph2, out
    );
}
