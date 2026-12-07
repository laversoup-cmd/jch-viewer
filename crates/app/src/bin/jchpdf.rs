//! PDF 后端自检：把打印单排成 PDF 存盘，用阅读器/渲染器核对版式与 1:1 尺寸。
//!
//! 用法：jchpdf <文件.JCH> <输出.pdf> [花型毫米=200] [位图px=2362] [x] [y]

use jch::Palette;

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 2 {
        eprintln!("用法：jchpdf <文件.JCH> <输出.pdf> [花型mm] [位图px] [x] [y]");
        std::process::exit(2);
    }
    let path = &a[0];
    let out = &a[1];
    let mm: f32 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(200.0);
    let px: u32 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(2362);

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
    let (w, h, dib) = jch::render::composite_dib(&doc, &pal, x as u32, y as u32, side, side, px, px);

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

    match print::build_pdf(&sheet) {
        Ok(bytes) => {
            if let Err(e) = std::fs::write(out, &bytes) {
                eprintln!("写文件失败：{e}");
                std::process::exit(1);
            }
            println!(
                "花型 {:.1}×{:.1} mm（源 {}×{} px @{:.0}dpi，取景 {},{}）→ PDF {} 字节 → {}",
                mm,
                mm,
                w,
                h,
                dpi,
                x,
                y,
                bytes.len(),
                out
            );
        }
        Err(e) => {
            eprintln!("生成 PDF 失败：{e}");
            std::process::exit(1);
        }
    }
}
