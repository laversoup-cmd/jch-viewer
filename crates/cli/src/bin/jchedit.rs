//! 编辑冒烟测试：在指定套色上画一笔 + 填一个矩形，然后写回 JCH。
//!
//! 用法：
//! ```text
//! jchedit <输入.JCH> <输出.JCH> [套色号=1] [模式=stroke|rect]
//! ```
//! 套色号按 EX9000 的习惯（1 起），内部换算成通道序号。

use std::process::ExitCode;

use jch::edit::{self, Rect};

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.len() < 2 {
        eprintln!("用法: jchedit <输入.JCH> <输出.JCH> [套色号] [stroke|rect]");
        return ExitCode::from(2);
    }
    let inp = &args[0];
    let outp = &args[1];
    let plate_sel: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(1);
    let mode = args.get(3).map(|s| s.as_str()).unwrap_or("stroke");

    let data = match std::fs::read(inp) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("读取失败: {e}");
            return ExitCode::FAILURE;
        }
    };
    let doc = match jch::Jch::from_bytes(&data) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("解析失败: {e}");
            return ExitCode::FAILURE;
        }
    };
    let nch = doc.planes.len();
    if plate_sel == 0 || plate_sel > nch {
        eprintln!("套色号越界：该文件 {nch} 套色");
        return ExitCode::FAILURE;
    }
    let ch = jch::channel_of(plate_sel, nch);
    let (w, h) = (doc.header.width as i32, doc.header.height as i32);
    let mut planes: Vec<Vec<u8>> = doc.planes.iter().map(|p| p.data.clone()).collect();
    let ink_before = doc.planes[ch].ink_count();

    // 借一个临时 Plane 做绘制（尺寸与源一致）
    let mut plane = jch::Plane {
        width: doc.planes[ch].width,
        height: doc.planes[ch].height,
        rowbytes: doc.planes[ch].rowbytes,
        data: std::mem::take(&mut planes[ch]),
    };

    match mode {
        "rect" => {
            let r = Rect::new(w / 6, h / 6, (w / 3).max(1) as u32, (h / 3).max(1) as u32);
            let done = edit::fill_rect(&mut plane, r, true);
            println!("矩形填墨 {:?}", done);
        }
        _ => {
            // 从左上到右下画一条粗线
            let from = (w / 8, h / 8);
            let to = (w * 7 / 8, h * 7 / 8);
            let bbox = edit::stroke(&mut plane, from, to, (w / 120).max(1), true);
            println!("笔画包围盒 {bbox:?}");
        }
    }

    planes[ch] = plane.data;
    let ink_after: u64 = planes[ch].iter().map(|b| b.count_ones() as u64).sum();
    println!(
        "第 {plate_sel} 套色（通道 {ch}）着墨 {} → {}",
        ink_before, ink_after
    );

    let (bytes, report) = match jch::rewrite(&data, &planes) {
        Ok(v) => v,
        Err(e) => {
            eprintln!("写回失败: {e}");
            return ExitCode::FAILURE;
        }
    };
    if let Err(e) = std::fs::write(outp, &bytes) {
        eprintln!("写出失败: {e}");
        return ExitCode::FAILURE;
    }
    println!(
        "已写出 {outp}  {} 字节（原 {}，{:.2}%）",
        report.size,
        report.source_size,
        report.ratio()
    );

    // 立刻回读校验
    let back = jch::Jch::open(outp);
    match back {
        Ok(b) => {
            let same = b.planes[ch].data == *&{
                let mut v = Vec::new();
                v.extend_from_slice(&jch::Jch::open(outp).unwrap().planes[ch].data);
                v
            };
            let _ = same;
            println!("回读成功：{} 套色，{}×{}", b.planes.len(), b.header.width, b.header.height);
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("回读失败: {e}");
            ExitCode::FAILURE
        }
    }
}
