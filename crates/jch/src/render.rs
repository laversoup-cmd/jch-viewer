//! 彩色合成：把各套色的 1-bit 平面按落墨覆盖率叠印成 24 位 DIB。
//!
//! 输出格式直接对接 Win32 `StretchDIBits`：BGR、自底向上、行 4 字节对齐。
//! 缩小用面积平均（每套色先算该输出像素覆盖区内落墨的比例），
//! 所以 1-bit 网点缩到纸张尺寸时不会断成虚线。

use crate::{Jch, Palette};

/// 合成到 `out_w × out_h` 的 24 位 DIB。
///
/// `(rx, ry, rw, rh)` 是源图上的取用区域（视觉坐标，原点左上）。
/// 返回 `(宽, 高, 像素数据)`；像素数据长度 = 对齐后行宽 × 高。
pub fn composite_dib(
    doc: &Jch,
    pal: &Palette,
    rx: u32,
    ry: u32,
    rw: u32,
    rh: u32,
    out_w: u32,
    out_h: u32,
) -> (u32, u32, Vec<u8>) {
    let (w, h) = (doc.header.width, doc.header.height);
    let nch = doc.planes.len();
    let out_w = out_w.max(1);
    let out_h = out_h.max(1);
    let row = ((out_w as usize * 3) + 3) / 4 * 4;
    let mut data = vec![0u8; row * out_h as usize];
    let cols: Vec<[u8; 3]> = (0..nch).map(|i| pal.color(i)).collect();
    let planes: Vec<(&[u8], usize)> = doc
        .planes
        .iter()
        .map(|p| (p.data.as_slice(), p.rowbytes))
        .collect();

    for oy in 0..out_h {
        let sy0 = ry + (oy as u64 * rh as u64 / out_h as u64) as u32;
        let sy1 = (ry + ((oy as u64 + 1) * rh as u64 / out_h as u64) as u32)
            .clamp(sy0 + 1, (ry + rh).min(h));
        let doff = (out_h - 1 - oy) as usize * row;
        for ox in 0..out_w {
            let sx0 = rx + (ox as u64 * rw as u64 / out_w as u64) as u32;
            let sx1 = (rx + ((ox as u64 + 1) * rw as u64 / out_w as u64) as u32)
                .clamp(sx0 + 1, (rx + rw).min(w));
            let area = ((sx1 - sx0) as f32) * ((sy1 - sy0) as f32);
            let mut c = [255f32; 3];
            for (i, k) in cols.iter().enumerate() {
                let (d, rb) = planes[i];
                let mut cnt = 0u32;
                for sy in sy0..sy1 {
                    let base = (h - 1 - sy) as usize * rb; // 存储自底向上
                    for sx in sx0..sx1 {
                        let off = base + (sx >> 3) as usize;
                        if let Some(b) = d.get(off) {
                            if (b >> (7 - (sx & 7))) & 1 == 1 {
                                cnt += 1;
                            }
                        }
                    }
                }
                if cnt > 0 {
                    let f = cnt as f32 / area;
                    // 减色叠印：落墨比例 f 时透过率 = 1 - f·(1 - k/255)
                    for j in 0..3 {
                        c[j] *= (f * k[j] as f32 + (1.0 - f) * 255.0) / 255.0;
                    }
                }
            }
            let o = doff + ox as usize * 3;
            data[o] = c[2] as u8; // DIB 是 BGR
            data[o + 1] = c[1] as u8;
            data[o + 2] = c[0] as u8;
        }
    }
    (out_w, out_h, data)
}

/// 把 DIB 包成 .bmp 文件内容（BMP 与 DIB 的像素段格式一致，只多一个文件头）。
pub fn dib_to_bmp(w: u32, h: u32, data: &[u8]) -> Vec<u8> {
    let row = ((w as usize * 3) + 3) / 4 * 4;
    let img = row * h as usize;
    let mut out = Vec::with_capacity(54 + img);
    out.extend_from_slice(b"BM");
    out.extend_from_slice(&((54 + img) as u32).to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&54u32.to_le_bytes());
    out.extend_from_slice(&40u32.to_le_bytes()); // BITMAPINFOHEADER
    out.extend_from_slice(&(w as i32).to_le_bytes());
    out.extend_from_slice(&(h as i32).to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // planes
    out.extend_from_slice(&24u16.to_le_bytes()); // bitcount
    out.extend_from_slice(&0u32.to_le_bytes()); // BI_RGB
    out.extend_from_slice(&(img as u32).to_le_bytes());
    out.extend_from_slice(&2835i32.to_le_bytes()); // 72 dpi
    out.extend_from_slice(&2835i32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&data[..img]);
    out
}
