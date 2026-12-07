//! 诊断：逐通道打印段范围、RLE 流起点、行长度表能否解开。
//!
//! 用法：jchprobe <文件.JCH>

use std::process::ExitCode;

fn main() -> ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.is_empty() {
        eprintln!("用法：jchprobe <文件.JCH>");
        return ExitCode::from(2);
    }
    let path = &a[0];
    let data = match std::fs::read(path) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("读取失败：{e}");
            return ExitCode::FAILURE;
        }
    };
    let hd = match jch::header::parse(&data) {
        Ok(h) => h,
        Err(e) => {
            eprintln!("解析头失败：{e}");
            return ExitCode::FAILURE;
        }
    };
    println!(
        "{}  {}x{}  {} 套色  {:.0} dpi  行字节 {}",
        path,
        hd.width,
        hd.height,
        hd.channels,
        hd.dpi,
        hd.row_bytes()
    );
    let rows = hd.height as usize;
    let target = hd.plane_bytes();
    for i in 0..hd.channels as usize {
        let seg = hd.segs[i + 1];
        println!(
            "--- ch{}  段 {:#x}..{:#x}  {} 字节",
            i,
            seg.start,
            seg.end,
            seg.end - seg.start
        );
        let s = match jch::rle::find_stream_start(
            &data,
            seg.start,
            seg.end,
            hd.row_bytes() as u32,
            target,
            jch::rle::DEFAULT_WINDOW,
            jch::rle::DEFAULT_ROWS,
        ) {
            Some(v) => v,
            None => {
                println!("    找不到 RLE 流起点");
                continue;
            }
        };
        let pre_len = s - (seg.start + 128);
        println!(
            "    流起点 {:#x}  流长 {}  定长块 {} 字节",
            s,
            seg.end - s,
            pre_len.saturating_sub(rows * 2)
        );
        let pre = &data[seg.start + 128..s];
        let tbl_len = (rows * 2).min(pre.len());
        let tbl = &pre[pre.len() - tbl_len..];
        let decoded = jch::header::decode_row_table(tbl, rows);
        let orig = jch::rle::row_lengths(&data, s, seg.end, hd.row_bytes() as u32);
        let same = decoded.iter().zip(orig.iter()).filter(|(a, b)| a == b).count();
        println!(
            "    表解开 {} 行 / 应有 {}；与流实测一致 {}/{}",
            decoded.len(),
            rows,
            same,
            orig.len().min(rows)
        );
        let mut shown = 0;
        for k in 0..rows.min(decoded.len()).min(orig.len()) {
            if decoded[k] != orig[k] {
                if shown < 6 {
                    println!("      ！行 {} 表 {} 实测 {}", k, decoded[k], orig[k]);
                }
                shown += 1;
            }
        }
        if shown > 6 {
            println!("      …… 共 {} 行不一致", shown);
        }
        let sum_dec: u64 = decoded.iter().map(|v| *v as u64).sum();
        let sum_orig: u64 = orig.iter().map(|v| *v as u64).sum();
        println!(
            "    表合计 {} / 实测合计 {} / 流长 {}",
            sum_dec,
            sum_orig,
            seg.end - s
        );
    }
    ExitCode::SUCCESS
}
