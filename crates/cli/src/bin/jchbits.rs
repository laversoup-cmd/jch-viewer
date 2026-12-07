//! 诊断：打印指定通道前几行开头 24 个像素的墨点，用于比对解码是否对齐。
//!
//! 用法：jchbits <文件.JCH> [行数]

use std::process::ExitCode;

fn main() -> ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.is_empty() {
        eprintln!("用法：jchbits <文件.JCH> [行数]");
        return ExitCode::from(2);
    }
    let nrow: usize = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(3);
    let data = match std::fs::read(&a[0]) {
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
    println!("{}  {}x{}", a[0], doc.header.width, doc.header.height);
    for (ci, p) in doc.planes.iter().enumerate() {
        // 前 24 列的墨量（视觉列）
        let mut cols = vec![0u32; 24];
        for y in 0..p.height {
            for (x, c) in cols.iter_mut().enumerate() {
                if p.get(x as u32, y) {
                    *c += 1;
                }
            }
        }
        println!("ch{}  前24列墨量 {:?}", ci, cols);
        for y in 0..(nrow as u32).min(p.height) {
            let s: String = (0..24)
                .map(|x| if p.get(x, y) { '#' } else { '.' })
                .collect();
            println!("    行{y:>3} {s}");
        }
    }
    ExitCode::SUCCESS
}
