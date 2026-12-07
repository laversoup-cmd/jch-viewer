//! 编码器自检：把平面重新编码再解码，逐位比对，报第一个分歧点。
//!
//! 用法：jchrt <文件.JCH> [宽 高]

use std::process::ExitCode;

fn main() -> ExitCode {
    let a: Vec<String> = std::env::args().skip(1).collect();
    if a.is_empty() {
        eprintln!("用法：jchrt <文件.JCH> [宽 高]");
        return ExitCode::from(2);
    }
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
    let (w, h) = match (a.get(1), a.get(2)) {
        (Some(x), Some(y)) => (
            x.parse::<u32>().unwrap_or(doc.header.width),
            y.parse::<u32>().unwrap_or(doc.header.height),
        ),
        _ => (doc.header.width, doc.header.height),
    };
    let p = &doc.planes[0];
    eprintln!("平面 {}x{}  指定输出 {}x{}", p.width, p.height, w, h);
    let cut = jch::crop_plane(p, 0, 0, w.min(p.width), h.min(p.height));
    let rb = ((cut.width as usize) + 7) / 8;
    let (stream, lens) = jch::rle::encode_plane_lens(&cut.data, rb);
    let back = jch::rle::decode(&stream, 0, stream.len());
    println!("编码 {} 字节，行表 {} 行，解回 {} 字节", stream.len(), lens.len(), back.len());
    if back.len() != cut.data.len() {
        eprintln!("长度不符：{} vs {}", back.len(), cut.data.len());
    }
    let n = back.len().min(cut.data.len());
    match (0..n).find(|i| back[*i] != cut.data[*i]) {
        None => println!("逐字节一致 ✅"),
        Some(i) => {
            let row = i / rb;
            let col = i % rb;
            println!("首个分歧：字节 {i}（行 {row} 列字节 {col}）");
            for k in i.saturating_sub(8)..(i + 12).min(n) {
                println!("  {k:>8}: 原 {:02x} 回 {:02x}", cut.data[k], back[k]);
            }
            let bad = (0..n).filter(|i| back[*i] != cut.data[*i]).count();
            println!("共 {bad} 字节不同 / {n}");
        }
    }
    // 可选：与另一个文件逐位比对
    if let Some(other) = a.get(3) {
        if let Ok(od) = std::fs::read(other) {
            if let Ok(o) = jch::Jch::from_bytes(&od) {
                let q = &o.planes[0];
                let n = cut.width.min(q.width) as usize;
                let m = cut.height.min(q.height) as usize;
                let mut bad = 0u64;
                let mut first = None;
                for y in 0..m {
                    for x in 0..n {
                        if cut.get(x as u32, y as u32) != q.get(x as u32, y as u32) {
                            bad += 1;
                            if first.is_none() {
                                first = Some((x, y));
                            }
                        }
                    }
                }
                println!(
                    "与 {other} 比对：{}x{}，不同位 {bad}，首个 {:?}",
                    n, m, first
                );
                for y in [0u32, 2000] {
                    let a1: String = (0..48).map(|x| if cut.get(x, y) { '#' } else { '.' }).collect();
                    let b1: String = (0..48).map(|x| if q.get(x, y) { '#' } else { '.' }).collect();
                    println!("y={y:<5} 应有 {a1}");
                    println!("        实际 {b1}");
                }
            }
        }
    }

    // 裁切结果与原图逐像素比对（视觉行）
    for y in [0u32, 1, 2000] {
        let a: String = (0..48).map(|x| if p.get(x, y) { '#' } else { '.' }).collect();
        let b: String = (0..48)
            .map(|x| if cut.get(x, y) { '#' } else { '.' })
            .collect();
        println!("y={y:<5} 原 {a}");
        println!("        裁 {b}");
    }

    // 与文件里实际存放的 ch0 流比对
    let hd = jch::header::parse(&data).unwrap();
    let seg = hd.segs[1];
    let rs = ((hd.width as usize) + 7) / 8;
    if let Some(s0) = jch::rle::find_stream_start(
        &data,
        seg.start,
        seg.end,
        rs as u32,
        hd.plane_bytes(),
        jch::rle::DEFAULT_WINDOW,
        jch::rle::DEFAULT_ROWS,
    ) {
        let file_stream = &data[s0..seg.end];
        println!(
            "文件里 ch0 流：起点 {:#x} 长 {}；新编流长 {}",
            s0,
            file_stream.len(),
            stream.len()
        );
        let m = file_stream.len().min(stream.len());
        match (0..m).find(|i| file_stream[*i] != stream[*i]) {
            None => println!("流内容一致（前缀）"),
            Some(i) => {
                println!("流首个分歧 偏移 {i}");
                for k in i.saturating_sub(4)..(i + 8).min(m) {
                    println!("  {k:>8}: 文件 {:02x} 新编 {:02x}", file_stream[k], stream[k]);
                }
            }
        }
    }

    ExitCode::SUCCESS
}
