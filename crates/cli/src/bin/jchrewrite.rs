//! JCH 写回验证工具。
//!
//! 用法：`jchrewrite <in.jch> <out.jch>`
//!
//! 读入文件，按原样重编码后写出，并重新解析新文件逐通道比对像素，
//! 用于确认「写回 → 再读」完全自洽。

use std::process::ExitCode;
use std::time::Instant;

use jch::Jch;

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 3 {
        eprintln!("用法: jchrewrite <in.jch> <out.jch>");
        return ExitCode::from(2);
    }
    let (inp, outp) = (&args[1], &args[2]);

    let t0 = Instant::now();
    let data = match std::fs::read(inp) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("读取失败: {e}");
            return ExitCode::from(1);
        }
    };
    let src = match Jch::from_bytes(&data) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("源文件解析失败: {e}");
            return ExitCode::from(1);
        }
    };
    let t_read = t0.elapsed();

    let planes: Vec<Vec<u8>> = src.planes.iter().map(|p| p.data.clone()).collect();
    let (out, report) = match jch::rewrite(&data, &planes) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("重编码失败: {e}");
            return ExitCode::from(1);
        }
    };
    let t_enc = t0.elapsed();

    if let Err(e) = std::fs::write(outp, &out) {
        eprintln!("写出失败: {e}");
        return ExitCode::from(1);
    }

    // 回读校验
    let back = match Jch::from_bytes(&out) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("新文件无法解析: {e}");
            return ExitCode::from(1);
        }
    };
    let mut all_same = back.planes.len() == src.planes.len();
    for (i, (a, b)) in src.planes.iter().zip(back.planes.iter()).enumerate() {
        let same = a.data == b.data;
        all_same &= same;
        println!(
            "  ch{i} 原流={} 新流={} 像素一致={}",
            src.header.segs[i + 1].end - src.stream_starts[i],
            report.stream_sizes[i],
            same
        );
    }

    println!(
        "写出 {} ({} 字节，原 {} 字节，{:.2}%)",
        outp,
        report.size,
        report.source_size,
        report.ratio()
    );
    for (i, (s, e)) in report.segs.iter().enumerate() {
        println!("  seg[{i}] 0x{s:X}..0x{e:X} len={}", e - s);
    }
    println!(
        "读 {:.3}s  编码 {:.3}s  总计 {:.3}s  像素全一致={}",
        t_read.as_secs_f64(),
        (t_enc - t_read).as_secs_f64(),
        t0.elapsed().as_secs_f64(),
        all_same
    );
    if all_same {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    }
}
