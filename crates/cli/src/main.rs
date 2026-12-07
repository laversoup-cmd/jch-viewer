//! JCH 解码验证工具。
//!
//! 用法：`jchdump <file.jch> [outdir] [stride]`
//!
//! 输出各通道灰度预览与四通道合成图，并打印结构信息与耗时。

use std::process::ExitCode;
use std::time::Instant;

use jch::bitmap::Rgb24;
use jch::Plane;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("用法: jchdump <file.jch> [outdir] [stride]");
        return ExitCode::from(2);
    }
    let path = &args[1];
    let outdir = args
        .get(2)
        .cloned()
        .unwrap_or_else(|| "jch_out".to_string());
    let stride: u32 = args
        .get(3)
        .and_then(|s| s.parse().ok())
        .filter(|&v| v > 0)
        .unwrap_or(8);

    let t0 = Instant::now();
    let doc = match jch::Jch::open(path) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("打开失败: {e}");
            return ExitCode::from(1);
        }
    };
    let dt = t0.elapsed();

    let h = &doc.header;
    println!(
        "file={} {}x{} ch={} dpi={:.1} version=0x{:X}",
        path, h.width, h.height, h.channels, h.dpi, h.version
    );
    println!(
        "rowbytes={} raw/ch={} decode={:.3}s",
        h.row_bytes(),
        h.plane_bytes(),
        dt.as_secs_f64()
    );

    for (i, seg) in h.segs.iter().enumerate() {
        let role = if i == 0 { "head" } else { "ch" };
        println!(
            "  seg[{i}] {role} 0x{:X}..0x{:X} len={}",
            seg.start,
            seg.end,
            seg.len()
        );
    }
    for (i, st) in doc.stream_starts.iter().enumerate() {
        let seg = h.segs[i + 1];
        println!(
            "  ch{i} stream@0x{st:X} (+{}) decoded={} exact={} ink={:.4}%",
            st - seg.start,
            doc.planes[i].data.len(),
            doc.planes[i].data.len() as u64 == h.plane_bytes(),
            doc.planes[i].ink_count() as f64 * 100.0
                / (h.width as f64 * h.height as f64)
        );
    }

    if let Err(e) = std::fs::create_dir_all(&outdir) {
        eprintln!("创建目录失败: {e}");
        return ExitCode::from(1);
    }

    for (i, p) in doc.planes.iter().enumerate() {
        let img = p.to_gray_rgb(stride);
        let f = format!("{outdir}/ch{i}.bmp");
        if let Err(e) = img.write_bmp(&f) {
            eprintln!("写 {f} 失败: {e}");
            return ExitCode::from(1);
        }
        println!("  wrote {f} ({}x{})", img.width, img.height);
    }

    if doc.planes.len() >= 4 {
        let img = composite_cmyk(&doc.planes, stride);
        let f = format!("{outdir}/composite.bmp");
        if let Err(e) = img.write_bmp(&f) {
            eprintln!("写 {f} 失败: {e}");
            return ExitCode::from(1);
        }
        println!("  wrote {f} ({}x{})", img.width, img.height);
    }

    println!("total {:.3}s", t0.elapsed().as_secs_f64());
    ExitCode::SUCCESS
}

/// 四通道按 C/M/Y/K 顺序合成（减法模型，暂定色序）。
fn composite_cmyk(planes: &[Plane], stride: u32) -> Rgb24 {
    let w = (planes[0].width / stride).max(1);
    let hh = (planes[0].height / stride).max(1);
    let mut img = Rgb24::new(w, hh);
    for y in 0..hh {
        let sy = y * stride;
        for x in 0..w {
            let sx = x * stride;
            let c = if planes[0].get(sx, sy) { 255u32 } else { 0 };
            let m = if planes[1].get(sx, sy) { 255u32 } else { 0 };
            let yy = if planes[2].get(sx, sy) { 255u32 } else { 0 };
            let k = if planes[3].get(sx, sy) { 255u32 } else { 0 };
            let o = ((y * w + x) * 3) as usize;
            img.data[o] = ((255 - c) * (255 - k) / 255) as u8;
            img.data[o + 1] = ((255 - m) * (255 - k) / 255) as u8;
            img.data[o + 2] = ((255 - yy) * (255 - k) / 255) as u8;
        }
    }
    img
}
