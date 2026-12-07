//! 出片：按「花回」连晒铺满指定幅面，生成新的 JCH。
//!
//! 用法：jchcut <源.JCH> <宽> <高> <输出.JCH> [横花回 纵花回]
//!
//! 横花回/纵花回不给（或给 0）= 自动检测循环周期。

use std::process::ExitCode;

fn main() -> ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.len() < 4 || a.len() > 6 {
        eprintln!("用法：jchcut <源.JCH> <宽> <高> <输出.JCH> [横花回 纵花回]");
        return ExitCode::from(2);
    }
    let src = &a[0];
    let w: u32 = match a[1].parse() {
        Ok(v) => v,
        Err(_) => {
            eprintln!("宽不是整数：{}", a[1]);
            return ExitCode::from(2);
        }
    };
    let h: u32 = match a[2].parse() {
        Ok(v) => v,
        Err(_) => {
            eprintln!("高不是整数：{}", a[2]);
            return ExitCode::from(2);
        }
    };
    let out = &a[3];
    let arg_rep = |idx: usize| -> Option<u32> {
        let s = a.get(idx)?;
        let v: u32 = s.parse().ok()?;
        if v > 0 { Some(v) } else { None }
    };
    let mut rep_w = arg_rep(4);
    let mut rep_h = arg_rep(5);

    let data = match std::fs::read(src) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("读取源文件失败：{e}");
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
    println!(
        "源：{} {}x{} {} 套色 {:.0} dpi",
        src,
        doc.header.width,
        doc.header.height,
        doc.planes.len(),
        doc.header.dpi
    );

    if rep_w.is_none() || rep_h.is_none() {
        let t = std::time::Instant::now();
        let (dw, dh) = jch::detect_repeat(&doc.planes[0]);
        println!("自动检测循环：横 {:?} 纵 {:?}（{:.2}s）", dw, dh, t.elapsed().as_secs_f64());
        rep_w = rep_w.or(dw);
        rep_h = rep_h.or(dh);
    }
    let (rw, rh) = (
        rep_w.unwrap_or(doc.header.width),
        rep_h.unwrap_or(doc.header.height),
    );
    println!("循环单元：{}x{} px", rw, rh);

    let (ox, oy) = jch::safe_origin(&doc.planes[0], rw, rh);
    println!("取样起点：({}, {})", ox, oy);

    let t0 = std::time::Instant::now();
    let planes: Vec<Vec<u8>> = doc
        .planes
        .iter()
        .map(|p| jch::tile_unit(p, ox, oy, rw, rh, w, h).data)
        .collect();
    println!("连晒耗时 {:.2}s", t0.elapsed().as_secs_f64());

    let t1 = std::time::Instant::now();
    let (bytes, rep) = match jch::rewrite_resized(&data, w, h, &planes) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("重建失败：{e}");
            return ExitCode::FAILURE;
        }
    };
    if let Err(e) = std::fs::write(out, &bytes) {
        eprintln!("写出失败：{e}");
        return ExitCode::FAILURE;
    }
    println!(
        "写出 {}  {} 字节（源 {}，{:.1}%）编码 {:.2}s",
        out,
        rep.size,
        rep.source_size,
        rep.ratio(),
        t1.elapsed().as_secs_f64()
    );

    // 回读自检：尺寸、通道、每通道墨量
    match jch::Jch::from_bytes(&bytes) {
        Ok(d2) => {
            let mut ok = d2.header.width == w && d2.header.height == h;
            if !ok {
                eprintln!(
                    "回读尺寸不符：{}x{}",
                    d2.header.width, d2.header.height
                );
            }
            for (i, p) in d2.planes.iter().enumerate() {
                let ink = p.ink_count();
                let orig = doc.planes[i].ink_count() as f64
                    * (w as f64 / doc.header.width as f64)
                    * (h as f64 / doc.header.height as f64);
                let diff = if orig > 0.0 {
                    (ink as f64 - orig).abs() / orig * 100.0
                } else {
                    0.0
                };
                if diff > 3.0 {
                    ok = false;
                    eprintln!(
                        "通道 {} 墨量偏差 {:.1}%：{} vs 预期 {:.0}",
                        i + 1,
                        diff,
                        ink,
                        orig
                    );
                }
        }
            println!(
                "回读 OK：{}x{} {} 套色 {} dpi",
                d2.header.width,
                d2.header.height,
                d2.planes.len(),
                d2.header.dpi
            );
            if ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        Err(e) => {
            eprintln!("回读失败：{e}");
            ExitCode::FAILURE
        }
    }
}
