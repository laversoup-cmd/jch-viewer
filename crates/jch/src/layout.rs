//! 花回平铺：把源位平面按自身尺寸为步距重复，铺满目标画布。
//!
//! 1bpp 位平面，行序与 `Plane` 一致（自底向上）。平铺在**位**上连续
//! 进行，不要求宽度是 8 的倍数，也不要求目标尺寸是花回的整数倍
//! （最后一行/列不足一个花回时截断）。

use crate::Plane;

/// 从位平面裁出视觉坐标 `(x0, y0)` 起、`w × h` 的区域（位级裁切，不要求字节对齐）。
///
/// 用于“只取净花回”——把图名、色标这类周边内容排除在平铺单元之外。
pub fn crop_plane(src: &Plane, x0: i32, y0: i32, w: u32, h: u32) -> Plane {
    let w = w.max(1);
    let h = h.max(1);
    let rb = ((w as usize) + 7) / 8;
    let mut out = Plane {
        width: w,
        height: h,
        rowbytes: rb,
        data: vec![0u8; rb * h as usize],
    };
    for y in 0..h {
        let sy = y0 + y as i32;
        if sy < 0 || sy >= src.height as i32 {
            continue;
        }
        let raw = src.row(sy as u32);
        let dst_off = (h as usize - 1 - y as usize) * rb;
        for x in 0..w {
            let sx = x0 + x as i32;
            if sx < 0 || sx >= src.width as i32 {
                continue;
            }
            let sx = sx as usize;
            let bit = (raw[sx / 8] >> (7 - (sx % 8))) & 1;
            if bit == 1 {
                out.data[dst_off + (x as usize) / 8] |= 0x80 >> (x % 8);
            }
        }
    }
    out
}

/// 把源平面的 `(x0,y0) cw×ch` 区域装进 `dst_w × dst_h` 的新平面。
///
/// - 尺寸相同：位级 1:1 拷贝（**不重采样**，网点一个不动）；
/// - 尺寸不同：按面积平均后取半阈值，再落回 1-bit（缩小成小片时网点会优质地并起来，
///   而不是像最近邻那样出现断线/噪点）。
pub fn fit_plane(
    src: &Plane,
    x0: i32,
    y0: i32,
    cw: u32,
    ch: u32,
    dst_w: u32,
    dst_h: u32,
) -> Plane {
    let cw = cw.max(1);
    let ch = ch.max(1);
    let dst_w = dst_w.max(1);
    let dst_h = dst_h.max(1);
    let rb = ((dst_w as usize) + 7) / 8;
    let mut out = Plane {
        width: dst_w,
        height: dst_h,
        rowbytes: rb,
        data: vec![0u8; rb * dst_h as usize],
    };

    if cw == dst_w && ch == dst_h {
        for y in 0..dst_h {
            let sy = y0 + y as i32;
            if sy < 0 || sy >= src.height as i32 {
                continue;
            }
            let raw = src.row(sy as u32);
            let drow = (dst_h - 1 - y) as usize * rb;
            for x in 0..dst_w {
                let sx = x0 + x as i32;
                if sx < 0 || sx >= src.width as i32 {
                    continue;
                }
                let sx = sx as usize;
                if (raw[sx / 8] >> (7 - (sx % 8))) & 1 == 1 {
                    out.data[drow + (x as usize) / 8] |= 0x80 >> (x % 8);
                }
            }
        }
        return out;
    }

    let fx = cw as f32 / dst_w as f32;
    let fy = ch as f32 / dst_h as f32;
    for dy in 0..dst_h {
        let y_lo = y0 as f32 + dy as f32 * fy;
        let y_hi = y_lo + fy;
        let drow = (dst_h - 1 - dy) as usize * rb;
        let ys = y_lo.floor() as i32;
        let ye = y_hi.ceil() as i32;
        for dx in 0..dst_w {
            let x_lo = x0 as f32 + dx as f32 * fx;
            let x_hi = x_lo + fx;
            let xs = x_lo.floor() as i32;
            let xe = x_hi.ceil() as i32;
            let mut ink = 0u32;
            let mut tot = 0u32;
            for yy in ys..ye {
                if yy < 0 || yy >= src.height as i32 {
                    continue;
                }
                let raw = src.row(yy as u32);
                for xx in xs..xe {
                    if xx < 0 || xx >= src.width as i32 {
                        continue;
                    }
                    let ux = xx as usize;
                    tot += 1;
                    ink += ((raw[ux / 8] >> (7 - (ux % 8))) & 1) as u32;
                }
            }
            if tot > 0 && ink * 2 >= tot {
                out.data[drow + (dx as usize) / 8] |= 0x80 >> (dx % 8);
            }
        }
    }
    out
}

/// 推荐的花回取样起点：能退一个整周期就退，避开图片自身的外边缘。
///
/// 图像左右/上下最外几列常带扫描或裁切产生的软边（不是图案的一部分），
/// 若直接从 0 开始取单元，每次连晒都会把这个软边复制成一条空白缝。
/// 周期是相位无关的，所以往内退整数个周期不改变画面。
pub fn safe_origin(src: &Plane, uw: u32, uh: u32) -> (i32, i32) {
    let x = if uw > 0 && src.width >= uw.saturating_mul(2) {
        uw as i32
    } else {
        0
    };
    let y = if uh > 0 && src.height >= uh.saturating_mul(2) {
        uh as i32
    } else {
        0
    };
    (x, y)
}

/// 以 `(x0,y0)` 起 `uw × uh` 为**循环单元**，按该单元为步距铺满 `dst_w × dst_h`。
///
/// 语义（印花行业口径）：
/// - 横向 = 布面门幅：花回按 `uw` 步进续接，右侧不足一个花回时**直接裁断**，
///   不要求门幅是花回的整数倍；
/// - 纵向 = 圆网滚筒周长：按 `uh` 步进续接，目标高度取周长的整数倍。
pub fn tile_unit(
    src: &Plane,
    x0: i32,
    y0: i32,
    uw: u32,
    uh: u32,
    dst_w: u32,
    dst_h: u32,
) -> Plane {
    let uw = uw.max(1);
    let uh = uh.max(1);
    let unit = crop_plane(src, x0, y0, uw, uh);
    tile_plane(&unit, dst_w, dst_h)
}

/// 用墨量投影（行/列墨点数）的位移自相关找循环周期，返回 `(横向, 纵向)`。
///
/// 1-bit 版里网点位置在重复块之间并不逐位相同（调频网点），所以不能拿像素
/// 直接比，只能比宏观的投影剖面。识别不出时该方向给 `None`。
pub fn detect_repeat(p: &Plane) -> (Option<u32>, Option<u32>) {
    let col = col_profile(p);
    let row = row_profile(p);
    (best_period(&col), best_period(&row))
}

/// 每行着墨像素数（视觉行序，与图一致）。
fn row_profile(p: &Plane) -> Vec<f32> {
    let h = p.height as usize;
    let mut out = vec![0f32; h];
    for y in 0..h {
        let row = p.raw_row(y as u32);
        let mut s = 0u32;
        let mut i = 0usize;
        while i + 8 <= row.len() {
            let mut b = [0u8; 8];
            b.copy_from_slice(&row[i..i + 8]);
            s += u64::from_le_bytes(b).count_ones();
            i += 8;
        }
        while i < row.len() {
            s += row[i].count_ones();
            i += 1;
        }
        out[h - 1 - y] = s as f32;
    }
    out
}

/// 每列着墨像素数（大图按行抽样，省时且不影响周期判断）。
fn col_profile(p: &Plane) -> Vec<f32> {
    let w = p.width as usize;
    let h = p.height as usize;
    let rb = p.rowbytes;
    let mut out = vec![0f32; w];
    let step = if h > 4096 { 4 } else { 1 };
    let mut y = 0usize;
    while y < h {
        let row = p.raw_row(y as u32);
        for bx in 0..rb {
            let byte = row[bx];
            if byte == 0 {
                continue;
            }
            let base = bx * 8;
            for k in 0..8 {
                if base + k >= w {
                    break;
                }
                if (byte >> (7 - k)) & 1 == 1 {
                    out[base + k] += 1.0;
                }
            }
        }
        y += step;
    }
    out
}

/// 在 `[64, n/2]` 里找使剖面错开 `p` 后 L1 差异最小的 `p`；不够显著就给 `None`。
fn best_period(prof: &[f32]) -> Option<u32> {
    let n = prof.len();
    if n < 160 {
        return None;
    }
    let mean = prof.iter().sum::<f32>() / n as f32;
    let d: Vec<f32> = prof.iter().map(|v| v - mean).collect();
    let lo = 64usize;
    let hi = n / 2;
    if hi <= lo + 16 {
        return None;
    }
    // 注意 `hi` 要取到 n/2：圆网周长常常正好等于图高的一半（纵向 2 个循环）。
    let mut best = (f32::MAX, 0usize);
    let mut total = 0f64;
    let mut cnt = 0u64;
    for p in lo..=hi {
        let mut s = 0f32;
        let mut i = 0usize;
        while i + p < n {
            s += (d[i] - d[i + p]).abs();
            i += 1;
        }
        let sc = s / (n - p) as f32;
        total += sc as f64;
        cnt += 1;
        if sc < best.0 {
            best = (sc, p);
        }
    }
    let avg = (total / cnt as f64) as f32;
    if best.1 == 0 || best.0 > avg * 0.5 {
        return None;
    }
    Some(best.1 as u32)
}

/// 把 `src` 按「一个花回 = 源图尺寸」平铺到 `dst_w × dst_h`（仅供实验/自检用）。
pub fn tile_plane(src: &Plane, dst_w: u32, dst_h: u32) -> Plane {
    let dst_w = dst_w.max(1);
    let dst_h = dst_h.max(1);
    let dst_rowbytes = ((dst_w as usize) + 7) / 8;
    let mut dst = Plane {
        width: dst_w,
        height: dst_h,
        rowbytes: dst_rowbytes,
        data: vec![0u8; dst_rowbytes * dst_h as usize],
    };

    if src.width == 0 || src.height == 0 {
        return dst;
    }
    if src.width == dst_w && src.height == dst_h {
        dst.data.copy_from_slice(&src.data);
        return dst;
    }

    let w = src.width as usize;
    let h = src.height as usize;
    let pbytes = (w + 7) / 8;
    let tail_bits = w % 8;
    // 位序是 MSB 优先，所以末尾字节里“有效位”在**高位**，要抹掉的是低位。
    let last_mask: u16 = if tail_bits == 0 {
        0xFF
    } else {
        (0xFFu16 << (8 - tail_bits)) & 0xFF
    };

    // 每条源行做成“抹掉尾部多余位”的花回样板，避免重复时位渗漏。
    let mut pattern: Vec<u8> = vec![0u8; pbytes * h];
    for y in 0..h {
        let srow = &src.data[y * src.rowbytes..y * src.rowbytes + pbytes];
        let prow = &mut pattern[y * pbytes..(y + 1) * pbytes];
        prow.copy_from_slice(srow);
        if tail_bits != 0 {
            let last = pbytes - 1;
            prow[last] &= last_mask as u8;
        }
    }

    let repeats = (dst_w as usize + w - 1) / w;
    for y in 0..dst_h as usize {
        let sy = y % h;
        let prow = &pattern[sy * pbytes..(sy + 1) * pbytes];
        let drow = &mut dst.data[y * dst_rowbytes..(y + 1) * dst_rowbytes];
        for r in 0..repeats {
            let bitoff = r * w;
            let byteoff = bitoff / 8;
            let shift = (bitoff % 8) as u32;
            if byteoff >= dst_rowbytes {
                break;
            }
            for i in 0..pbytes {
                let v = if i == pbytes - 1 {
                    (prow[i] as u16) & last_mask
                } else {
                    prow[i] as u16
                };
                let hi = (v >> shift) as u8;
                let di = byteoff + i;
                if di < dst_rowbytes {
                    drow[di] |= hi;
                }
                if shift != 0 {
                    let lo = ((v << (8 - shift)) & 0xFF) as u8;
                    let dj = di + 1;
                    if dj < dst_rowbytes {
                        drow[dj] |= lo;
                    }
                }
            }
        }
    }
    dst
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 按**视觉坐标**造位平面（y=0 是画面上边）。
    fn plane_from_px(w: u32, h: u32, f: impl Fn(u32, u32) -> u8) -> Plane {
        let rb = ((w as usize) + 7) / 8;
        let mut p = Plane {
            width: w,
            height: h,
            rowbytes: rb,
            data: vec![0u8; rb * h as usize],
        };
        for y in 0..h {
            for x in 0..w {
                if f(x, y) != 0 {
                    let ry = (h - 1 - y) as usize;
                    p.data[ry * rb + (x as usize) / 8] |= 0x80 >> (x % 8);
                }
            }
        }
        p
    }

    fn plane_from_bits(w: u32, h: u32, bits: &[u8]) -> Plane {        let rb = ((w as usize) + 7) / 8;
        let mut p = Plane {
            width: w,
            height: h,
            rowbytes: rb,
            data: vec![0u8; rb * h as usize],
        };
        for (i, b) in bits.iter().enumerate() {
            let x = i as u32 % w;
            let y = i as u32 / w;
            if *b != 0 {
                p.data[y as usize * rb + (x as usize) / 8] |= 0x80 >> (x % 8);
            }
        }
        p
    }

    #[test]
    fn tile_repeats_periodically() {
        // 3×2 花回：行 0 = 101, 行 1 = 010
        let src = plane_from_bits(3, 2, &[1, 0, 1, 0, 1, 0]);
        let out = tile_plane(&src, 7, 4);
        let expect = [
            1, 0, 1, 1, 0, 1, 1, // y=0: 101 101 1
            0, 1, 0, 0, 1, 0, 0, // y=1: 010 010 0
            1, 0, 1, 1, 0, 1, 1, // y=2 回到行 0
            0, 1, 0, 0, 1, 0, 0,
        ];
        let rb = out.rowbytes;
        for y in 0..4usize {
            for x in 0..7usize {
                let bit = (out.data[y * rb + x / 8] >> (7 - (x % 8))) & 1;
                assert_eq!(bit, expect[y * 7 + x], "y={y} x={x}");
            }
        }
    }

    #[test]
    fn tile_unit_uses_given_repeat() {
        // 真循环是 2×2：左上 2×2 全 1，其余为 0 → 取该单元铺 3×3 应全 1
        let src = plane_from_px(4, 4, |x, y| u8::from(x < 2 && y < 2));
        let out = tile_unit(&src, 0, 0, 2, 2, 3, 3);
        for y in 0..3u32 {
            for x in 0..3u32 {
                assert!(out.get(x, y), "y={y} x={x}");
            }
        }
    }

    #[test]
    fn tile_unit_crops_like_copy() {
        // 单元 = 整幅 → 目标比单元小，等于左上角裁切（不缩放）
        let src = plane_from_px(6, 2, |x, _| u8::from(x % 3 == 0));
        let out = tile_unit(&src, 0, 0, 6, 2, 4, 2);
        for y in 0..2u32 {
            for x in 0..4u32 {
                assert_eq!(out.get(x, y), x % 3 == 0, "y={y} x={x}");
            }
        }
    }

    #[test]
    fn detect_repeat_finds_known_period() {
        // 周期 100：横向 20 列墨带 + 纵向 10 行墨带（保证列/行投影都有 100 的周期）
        let src = plane_from_px(400, 400, |x, y| {
            u8::from(x % 100 < 20 || y % 100 < 10)
        });
        assert_eq!(detect_repeat(&src), (Some(100), Some(100)));
    }

    #[test]
    fn tile_same_size_is_copy() {
        let src = plane_from_bits(9, 3, &[1; 27]);
        let out = tile_plane(&src, 9, 3);
        assert_eq!(out.data, src.data);
    }
}

#[cfg(test)]
mod flip_probe {
    use super::*;

    fn mk(w: u32, h: u32, f: impl Fn(u32, u32) -> u8) -> Plane {
        let rb = ((w as usize) + 7) / 8;
        let mut p = Plane { width: w, height: h, rowbytes: rb, data: vec![0u8; rb * h as usize] };
        for y in 0..h {
            for x in 0..w {
                if f(x, y) != 0 {
                    let ry = (h - 1 - y) as usize;
                    p.data[ry * rb + (x as usize) / 8] |= 0x80 >> (x % 8);
                }
            }
        }
        p
    }

    #[test]
    fn probe_crop_identity() {
        // 只有上半身有墨：能看出是否上下翻转
        let src = mk(8, 4, |_, y| u8::from(y < 2));
        let out = crop_plane(&src, 0, 0, 8, 4);
        let mut bad = 0;
        for y in 0..4 { for x in 0..8 { if out.get(x, y) != src.get(x, y) { bad += 1; } } }
        println!("crop 整幅相同位 = {} / 32", 32 - bad);
        assert_eq!(bad, 0, "crop_plane 整幅裁切应等于原图");
    }

    #[test]
    fn probe_fit_identity() {
        let src = mk(8, 4, |_, y| u8::from(y < 2));
        let out = fit_plane(&src, 0, 0, 8, 4, 8, 4);
        let mut bad = 0;
        for y in 0..4 { for x in 0..8 { if out.get(x, y) != src.get(x, y) { bad += 1; } } }
        println!("fit 整幅相同位 = {} / 32", 32 - bad);
        assert_eq!(bad, 0, "fit_plane 同尺寸应等于原图");
    }
}
