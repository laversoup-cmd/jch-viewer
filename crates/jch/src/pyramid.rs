//! 缩小显示用的覆盖率金字塔。
//!
//! 1bpp 网点图直接抽样会把网点丢掉，缩小时必须做面积平均，
//! 否则整幅图会变成彩色噪点。

use crate::Plane;

/// 一级灰度覆盖率图（0 = 无墨，255 = 满版）。
pub struct Level {
    pub width: u32,
    pub height: u32,
    /// 逐像素覆盖率，长度 `width * height`。
    pub data: Vec<u8>,
}

impl Level {
    #[inline]
    pub fn at(&self, x: u32, y: u32) -> u8 {
        if x >= self.width || y >= self.height {
            return 0;
        }
        self.data[(y as usize) * (self.width as usize) + x as usize]
    }
}

/// 单个通道的多级金字塔。`levels[0]` 是 1/2，`levels[1]` 是 1/4，依此类推。
pub struct PlanePyramid {
    pub levels: Vec<Level>,
}

impl PlanePyramid {
    /// 逐级对半降采样，直到长边不超过 `min_side`。
    pub fn build(plane: &Plane, min_side: u32) -> Self {
        let mut levels = Vec::new();
        let mut cur = downsample_plane(plane);
        while cur.width > min_side || cur.height > min_side {
            let next = half(&cur);
            if next.width == cur.width && next.height == cur.height {
                break;
            }
            levels.push(cur);
            cur = next;
        }
        levels.push(cur);
        PlanePyramid { levels }
    }

    /// 取 1/2^lv 级别的图（`lv >= 1`）。超出范围时返回最粗一级。
    pub fn level(&self, lv: usize) -> Option<&Level> {
        if self.levels.is_empty() {
            return None;
        }
        self.levels.get(lv.saturating_sub(1)).or_else(|| self.levels.last())
    }

    pub fn max_level(&self) -> usize {
        self.levels.len()
    }

    /// 金字塔总字节数，用于观察内存占用。
    pub fn bytes(&self) -> usize {
        self.levels.iter().map(|l| l.data.len()).sum()
    }
}

fn downsample_plane(p: &Plane) -> Level {
    let w = (p.width + 1) / 2;
    let h = (p.height + 1) / 2;
    let mut data = vec![0u8; (w as usize) * (h as usize)];
    for y in 0..h {
        for x in 0..w {
            let mut sum = 0u32;
            let mut n = 0u32;
            for dy in 0..2u32 {
                for dx in 0..2u32 {
                    let sx = x * 2 + dx;
                    let sy = y * 2 + dy;
                    if sx < p.width && sy < p.height {
                        n += 1;
                        if p.get(sx, sy) {
                            sum += 255;
                        }
                    }
                }
            }
            data[(y as usize) * (w as usize) + x as usize] = if n == 0 {
                0
            } else {
                (sum / n) as u8
            };
        }
    }
    Level {
        width: w,
        height: h,
        data,
    }
}

fn half(src: &Level) -> Level {
    let w = (src.width + 1) / 2;
    let h = (src.height + 1) / 2;
    let mut data = vec![0u8; (w as usize) * (h as usize)];
    for y in 0..h {
        for x in 0..w {
            let mut sum = 0u32;
            let mut n = 0u32;
            for dy in 0..2u32 {
                for dx in 0..2u32 {
                    let sx = x * 2 + dx;
                    let sy = y * 2 + dy;
                    if sx < src.width && sy < src.height {
                        sum += src.at(sx, sy) as u32;
                        n += 1;
                    }
                }
            }
            data[(y as usize) * (w as usize) + x as usize] =
                if n == 0 { 0 } else { (sum / n) as u8 };
        }
    }
    Level {
        width: w,
        height: h,
        data,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn half_of_2x2_full_is_255() {
        let lv = Level {
            width: 2,
            height: 2,
            data: vec![255, 255, 255, 255],
        };
        let h = half(&lv);
        assert_eq!(h.width, 1);
        assert_eq!(h.at(0, 0), 255);
    }

    #[test]
    fn half_of_2x2_quarter_is_63() {
        let lv = Level {
            width: 2,
            height: 2,
            data: vec![255, 0, 0, 0],
        };
        let h = half(&lv);
        assert_eq!(h.at(0, 0), 63);
    }
}
