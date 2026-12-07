//! 彩稿打印自检：不连打印机，直接产出「将要送进 StretchDIBits 的那张位图」。
//!
//! 用法：jchproof <源.JCH> <输出.bmp> [纸宽mm] [纸高mm] [边距mm] [1:1]
//!
//! 与界面里「彩稿打印（小片）」用的是同一套合成与缩放代码，
//! 所以这张 bmp 就是打印机实际会收到的像素（物理尺寸另记在输出里）。

use std::process::ExitCode;

use jch::Palette;

fn main() -> ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 2 {
        eprintln!("用法：jchproof <源.JCH> <输出.bmp> [纸宽mm] [纸高mm] [边距mm] [1:1]");
        return ExitCode::from(2);
    }
    let src = std::path::Path::new(&a[0]);
    let paper_w: f32 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(210.0);
    let paper_h: f32 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(297.0);
    let margin: f32 = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(8.0);
    let native = a.get(5).map(|s| s == "1:1").unwrap_or(false);

    let data = match std::fs::read(src) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("读取失败：{e}");
            return ExitCode::FAILURE;
        }
    };
    let doc = match jch::Jch::from_bytes(&data) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("解码失败：{e}");
            return ExitCode::FAILURE;
        }
    };
    let dpi = if doc.header.dpi > 1.0 { doc.header.dpi } else { 360.0 };
    let (sw, sh) = (doc.header.width, doc.header.height);
    let src_mm_w = sw as f32 / dpi * 25.4;
    let src_mm_h = sh as f32 / dpi * 25.4;

    let (pw, ph) = {
        let s_port = ((paper_w - 2.0 * margin) / src_mm_w).min((paper_h - 2.0 * margin) / src_mm_h);
        let s_land = ((paper_h - 2.0 * margin) / src_mm_w).min((paper_w - 2.0 * margin) / src_mm_h);
        if s_land > s_port { (paper_h, paper_w) } else { (paper_w, paper_h) }
    };
    let avail_w = (pw - 2.0 * margin).max(5.0);
    let avail_h = (ph - 2.0 * margin).max(5.0);
    let scale = if native {
        1.0
    } else {
        (avail_w / src_mm_w).min(avail_h / src_mm_h)
    };
    let out_mm_w = src_mm_w * scale;
    let out_mm_h = src_mm_h * scale;
    let tgt = 300.0f32;
    let out_w = ((out_mm_w / 25.4 * tgt).round() as u32).clamp(1, sw);
    let out_h = ((out_mm_h / 25.4 * tgt).round() as u32).clamp(1, sh);

    let pal = Palette::load_for(src).unwrap_or_else(|| {
        if let Some(p) = jch::PRESETS.iter().find(|p| p.plates.len() == doc.planes.len()) {
            Palette::from_preset(p, doc.planes.len())
        } else {
            Palette::pseudo(doc.planes.len())
        }
    });

    println!(
        "源 {}×{} px = {:.1}×{:.1} mm @{:.0} dpi，{} 套色",
        sw, sh, src_mm_w, src_mm_h, dpi, doc.planes.len()
    );
    println!(
        "纸 {:.0}×{:.0} mm，边距 {:.1} mm，缩放 {:.1}%",
        pw, ph, margin, scale * 100.0
    );
    println!("输出 {:.1}×{:.1} mm → 位图 {}×{} px", out_mm_w, out_mm_h, out_w, out_h);

    let t0 = std::time::Instant::now();
    let (w, h, dib) = jch::render::composite_dib(&doc, &pal, 0, 0, sw, sh, out_w, out_h);
    println!("合成耗时 {:.2}s", t0.elapsed().as_secs_f64());
    let bmp = jch::render::dib_to_bmp(w, h, &dib);
    if let Err(e) = std::fs::write(&a[1], &bmp) {
        eprintln!("写出失败：{e}");
        return ExitCode::FAILURE;
    }
    println!("写出 {}（{} 字节）", &a[1], bmp.len());
    ExitCode::SUCCESS
}
