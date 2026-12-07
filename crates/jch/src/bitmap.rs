//! 1bpp 位平面与 24 位 RGB 图，含 BMP 输出。

use std::io;
use std::path::Path;

/// 单通道 1bpp 位平面。bit = 1 表示该版有墨。
pub struct Plane {
    pub width: u32,
    pub height: u32,
    pub rowbytes: usize,
    pub data: Vec<u8>,
}

impl Plane {
    /// 取某像素（视觉坐标，原点在左上）。
    ///
    /// JCH 的行是**自底向上**存储的，与 BMP 一致；这里统一换算，
    /// 使上层拿到的坐标就是屏幕上看到的方向。
    #[inline]
    pub fn get(&self, x: u32, y: u32) -> bool {
        if x >= self.width || y >= self.height {
            return false;
        }
        let off = (self.height - 1 - y) as usize * self.rowbytes + (x as usize >> 3);
        match self.data.get(off) {
            Some(&b) => (b >> (7 - (x as u32 & 7))) & 1 == 1,
            None => false,
        }
    }

    /// 视觉第 `y` 行（packed），已按自底向上换算。
    #[inline]
    pub fn row(&self, y: u32) -> &[u8] {
        if y >= self.height {
            return &[];
        }
        let s = (self.height - 1 - y) as usize * self.rowbytes;
        let e = (s + self.rowbytes).min(self.data.len());
        &self.data[s..e]
    }

    /// 存储顺序的原始第 `y` 行，写回时使用（不做换算）。
    #[inline]
    pub fn raw_row(&self, y: u32) -> &[u8] {
        if y >= self.height {
            return &[];
        }
        let s = y as usize * self.rowbytes;
        let e = (s + self.rowbytes).min(self.data.len());
        &self.data[s..e]
    }

    /// 统计该通道的有墨像素数。
    pub fn ink_count(&self) -> u64 {
        self.data.iter().map(|b| b.count_ones() as u64).sum()
    }

    /// 按 `stride` 抽样成灰度 RGB（bit=1 → 0，bit=0 → 255）。
    pub fn to_gray_rgb(&self, stride: u32) -> Rgb24 {
        let w = (self.width / stride).max(1);
        let h = (self.height / stride).max(1);
        let mut img = Rgb24::new(w, h);
        for y in 0..h {
            let sy = y * stride;
            if sy >= self.height {
                break;
            }
            let row = self.row(sy);
            let base = (y * w * 3) as usize;
            for x in 0..w {
                let sx = x * stride;
                let bi = (sx >> 3) as usize;
                let bit = 7 - (sx & 7);
                let on = row.get(bi).map(|b| (b >> bit) & 1 == 1).unwrap_or(false);
                let v = if on { 0u8 } else { 255u8 };
                let o = base + (x * 3) as usize;
                img.data[o] = v;
                img.data[o + 1] = v;
                img.data[o + 2] = v;
            }
        }
        img
    }
}

/// 24 位 RGB 栅格图。
pub struct Rgb24 {
    pub width: u32,
    pub height: u32,
    /// 逐像素 RGB，长度 `width * height * 3`。
    pub data: Vec<u8>,
}

impl Rgb24 {
    pub fn new(width: u32, height: u32) -> Self {
        Rgb24 {
            width,
            height,
            data: vec![255u8; width as usize * height as usize * 3],
        }
    }

    /// 写 24 位 BMP（自底向上，与常见工具一致）。
    pub fn write_bmp<P: AsRef<Path>>(&self, path: P) -> io::Result<()> {
        let w = self.width as usize;
        let h = self.height as usize;
        let row = (w * 3 + 3) / 4 * 4;
        let data_len = row * h;
        let mut out = Vec::with_capacity(54 + data_len);

        out.extend_from_slice(b"BM");
        out.extend_from_slice(&((54 + data_len) as u32).to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&54u32.to_le_bytes());

        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&(self.width as i32).to_le_bytes());
        out.extend_from_slice(&(self.height as i32).to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&24u16.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&(data_len as u32).to_le_bytes());
        out.extend_from_slice(&2835i32.to_le_bytes());
        out.extend_from_slice(&2835i32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());
        out.extend_from_slice(&0u32.to_le_bytes());

        let pad = row - w * 3;
        for y in (0..h).rev() {
            let s = y * w * 3;
            out.extend_from_slice(&self.data[s..s + w * 3]);
            out.extend(std::iter::repeat(0u8).take(pad));
        }

        std::fs::write(path, out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plane_bit_order_is_msb_first() {
        let p = Plane {
            width: 8,
            height: 1,
            rowbytes: 1,
            data: vec![0b1000_0001],
        };
        assert!(p.get(0, 0));
        assert!(!p.get(1, 0));
        assert!(p.get(7, 0));
        assert_eq!(p.ink_count(), 2);
    }
}
