//! 位编辑原语：描点、画笔、矩形填充，以及撤销用的区域快照。
//!
//! 所有坐标都是**视觉坐标**（原点左上），与 [`Plane::get`] 一致，
//! 存储层自底向上的换算由 `Plane` 自己处理。

use crate::bitmap::Plane;

/// 整数矩形（视觉坐标，半开区间 `[x, x+w) × [y, y+h)`）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
}

impl Rect {
    pub fn new(x: i32, y: i32, w: u32, h: u32) -> Self {
        Self { x, y, w, h }
    }

    /// 由两点构造（含端点）。
    pub fn from_points(a: (f32, f32), b: (f32, f32)) -> Self {
        let x0 = a.0.min(b.0).floor() as i32;
        let y0 = a.1.min(b.1).floor() as i32;
        let x1 = a.0.max(b.0).ceil() as i32;
        let y1 = a.1.max(b.1).ceil() as i32;
        Self {
            x: x0,
            y: y0,
            w: (x1 - x0).max(1) as u32,
            h: (y1 - y0).max(1) as u32,
        }
    }

    /// 裁剪到平面范围内；完全越界返回 `None`。
    pub fn clipped(self, w: u32, h: u32) -> Option<Self> {
        let x0 = self.x.max(0);
        let y0 = self.y.max(0);
        let x1 = (self.x + self.w as i32).min(w as i32);
        let y1 = (self.y + self.h as i32).min(h as i32);
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        Some(Self {
            x: x0,
            y: y0,
            w: (x1 - x0) as u32,
            h: (y1 - y0) as u32,
        })
    }

    pub fn union(self, other: Self) -> Self {
        let x0 = self.x.min(other.x);
        let y0 = self.y.min(other.y);
        let x1 = (self.x + self.w as i32).max(other.x + other.w as i32);
        let y1 = (self.y + self.h as i32).max(other.y + other.h as i32);
        Self {
            x: x0,
            y: y0,
            w: (x1 - x0) as u32,
            h: (y1 - y0) as u32,
        }
    }
}

/// 区域快照：仅保存该矩形覆盖的字节（按行、按字节边界外扩）。
#[derive(Clone)]
pub struct Snapshot {
    pub rect: Rect,
    /// 每行保存的字节数
    pub row_bytes: usize,
    pub bytes: Vec<u8>,
}

/// 矩形所需的行内字节范围 `[b0, b1)`。
#[inline]
fn byte_range(r: Rect) -> (usize, usize) {
    let b0 = (r.x >> 3) as usize;
    let b1 = (((r.x + r.w as i32 - 1) >> 3) + 1) as usize;
    (b0, b1.max(b0 + 1))
}

/// 抓取区域快照。
pub fn snap(p: &Plane, r: Rect) -> Snapshot {
    let Some(r) = r.clipped(p.width, p.height) else {
        return Snapshot {
            rect: Rect::new(0, 0, 0, 0),
            row_bytes: 0,
            bytes: Vec::new(),
        };
    };
    let (b0, b1) = byte_range(r);
    let n = b1 - b0;
    let mut bytes = Vec::with_capacity(n * r.h as usize);
    for y in r.y..r.y + r.h as i32 {
        let row = p.row(y as u32);
        let s = (p.height as i32 - 1 - y) as usize; // 仅为说明：row 已换算
        let _ = s;
        for k in b0..b1 {
            bytes.push(*row.get(k).unwrap_or(&0));
        }
    }
    Snapshot {
        rect: r,
        row_bytes: n,
        bytes,
    }
}

/// 从一份**外部**位图字节（与平面同尺寸同行宽）里抓取矩形快照。
///
/// 用于“笔画前整通道备份 → 按包围盒取底稿”的撤销实现。
pub fn snap_bytes(p: &Plane, r: Rect, src: &[u8]) -> Snapshot {
    let Some(r) = r.clipped(p.width, p.height) else {
        return Snapshot {
            rect: Rect::new(0, 0, 0, 0),
            row_bytes: 0,
            bytes: Vec::new(),
        };
    };
    let (b0, b1) = byte_range(r);
    let n = b1 - b0;
    let hb = p.height as usize;
    let mut bytes = Vec::with_capacity(n * r.h as usize);
    for y in r.y..r.y + r.h as i32 {
        let st = (hb - 1 - y as usize) * p.rowbytes;
        for k in b0..b1 {
            bytes.push(*src.get(st + k).unwrap_or(&0));
        }
    }
    Snapshot {
        rect: r,
        row_bytes: n,
        bytes,
    }
}

/// 把快照写回平面。
pub fn restore(p: &mut Plane, snap: &Snapshot) {
    if snap.rect.w == 0 || snap.rect.h == 0 {
        return;
    }
    let r = snap.rect;
    let (b0, b1) = byte_range(r);
    let n = b1 - b0;
    let hb = p.height as usize;
    for (i, y) in (r.y..r.y + r.h as i32).enumerate() {
        let st = (hb - 1 - y as usize) * p.rowbytes;
        for k in 0..n {
            let off = st + b0 + k;
            if off < p.data.len() {
                p.data[off] = snap.bytes[i * snap.row_bytes + k];
            }
        }
    }
}

/// 单点置位。
#[inline]
pub fn set_px(p: &mut Plane, x: i32, y: i32, on: bool) {
    if x < 0 || y < 0 || x >= p.width as i32 || y >= p.height as i32 {
        return;
    }
    let off = (p.height as usize - 1 - y as usize) * p.rowbytes + (x as usize >> 3);
    if off >= p.data.len() {
        return;
    }
    let bit = 1u8 << (7 - (x as u32 & 7));
    if on {
        p.data[off] |= bit;
    } else {
        p.data[off] &= !bit;
    }
}

/// 一整行上的水平区间置位（含端点，自动裁剪）。
pub fn set_span(p: &mut Plane, y: i32, x0: i32, x1: i32, on: bool) {
    if y < 0 || y >= p.height as i32 {
        return;
    }
    let a = x0.max(0).min(p.width as i32 - 1);
    let b = x1.max(0).min(p.width as i32 - 1);
    if a > b {
        return;
    }
    let base = (p.height as usize - 1 - y as usize) * p.rowbytes;
    // 简单可靠：逐像素置位（画笔半径通常很小）
    for x in a..=b {
        let off = base + (x as usize >> 3);
        if off >= p.data.len() {
            break;
        }
        let bit = 1u8 << (7 - (x as u32 & 7));
        if on {
            p.data[off] |= bit;
        } else {
            p.data[off] &= !bit;
        }
    }
}

/// 实心圆点（笔尖）。`r` = 半径（像素），0 表示单像素。
pub fn disc(p: &mut Plane, cx: i32, cy: i32, r: i32, on: bool) -> Rect {
    if r <= 0 {
        set_px(p, cx, cy, on);
        return Rect::new(cx, cy, 1, 1);
    }
    let r2 = r * r;
    let mut box_ = Rect::new(cx - r, cy - r, (2 * r + 1) as u32, (2 * r + 1) as u32);
    for dy in -r..=r {
        let y = cy + dy;
        // 该行圆的半宽
        let w = (((r2 - dy * dy) as f64).sqrt()) as i32;
        set_span(p, y, cx - w, cx + w, on);
    }
    box_ = box_.clipped(p.width, p.height).unwrap_or(box_);
    box_
}

/// 画笔连线（Bresenham），返回覆盖的包围盒。
pub fn stroke(p: &mut Plane, from: (i32, i32), to: (i32, i32), r: i32, on: bool) -> Rect {
    let (mut x0, mut y0) = from;
    let (x1, y1) = to;
    let dx = (x1 - x0).abs();
    let dy = -(y1 - y0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let sy = if y0 < y1 { 1 } else { -1 };
    let mut err = dx + dy;
    let mut bbox = disc(p, x0, y0, r, on);
    loop {
        if x0 == x1 && y0 == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x0 += sx;
        }
        if e2 <= dx {
            err += dx;
            y0 += sy;
        }
        bbox = bbox.union(disc(p, x0, y0, r, on));
    }
    bbox
}

/// 矩形填充 / 清除。
pub fn fill_rect(p: &mut Plane, r: Rect, on: bool) -> Rect {
    let Some(c) = r.clipped(p.width, p.height) else {
        return Rect::new(0, 0, 0, 0);
    };
    for y in c.y..c.y + c.h as i32 {
        set_span(p, y, c.x, c.x + c.w as i32 - 1, on);
    }
    c
}

/// 统计矩形内的有墨像素数（用于增量更新着墨率）。
pub fn ink_in(p: &Plane, r: Rect) -> u64 {
    let Some(c) = r.clipped(p.width, p.height) else {
        return 0;
    };
    let mut n = 0u64;
    for y in c.y..c.y + c.h as i32 {
        let row = p.row(y as u32);
        for x in c.x..c.x + c.w as i32 {
            let k = (x as usize) >> 3;
            if let Some(&b) = row.get(k) {
                if (b >> (7 - (x as u32 & 7))) & 1 == 1 {
                    n += 1;
                }
            }
        }
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plane(w: u32, h: u32) -> Plane {
        Plane {
            width: w,
            height: h,
            rowbytes: ((w as usize) + 7) / 8,
            data: vec![0u8; (((w as usize) + 7) / 8) * h as usize],
        }
    }

    #[test]
    fn set_and_get_roundtrip() {
        let mut p = plane(37, 11);
        set_px(&mut p, 5, 3, true);
        assert!(p.get(5, 3));
        assert!(!p.get(5, 4));
        set_px(&mut p, 5, 3, false);
        assert!(!p.get(5, 3));
    }

    #[test]
    fn snapshot_restores_exactly() {
        let mut p = plane(41, 9);
        for x in 0..41 {
            set_px(&mut p, x, 4, x % 3 == 0);
        }
        // 快照范围必须覆盖后续改动的包围盒（实际使用中由 stroke 返回的 bbox 保证）
        let s = snap(&p, Rect::new(0, 0, 41, 9));
        let before: Vec<u8> = p.data.clone();
        disc(&mut p, 12, 4, 3, true);
        restore(&mut p, &s);
        assert_eq!(p.data, before);
    }

    #[test]
    fn disc_fills_and_clips() {
        let mut p = plane(20, 20);
        disc(&mut p, 2, 2, 3, true); // 越界应被裁剪
        assert!(p.get(2, 2));
        assert!(p.get(0, 0));
        assert!(!p.get(19, 19));
    }

    #[test]
    fn ink_count_matches() {
        let mut p = plane(16, 4);
        fill_rect(&mut p, Rect::new(0, 0, 16, 4), true);
        assert_eq!(ink_in(&p, Rect::new(0, 0, 16, 4)), 64);
        assert_eq!(p.ink_count(), 64);
    }

    /// 复刻界面的撤销流程：整通道备份 → 画 → 取前后快照 → 还原。
    #[test]
    fn app_flow_undo_restores_exactly() {
        let mut p = plane(203, 137);
        for (i, b) in p.data.iter_mut().enumerate() {
            *b = (i.wrapping_mul(37) & 0xFF) as u8;
        }
        let orig = p.data.clone();
        let base = p.data.clone();
        let b1 = disc(&mut p, 30, 20, 5, true);
        let b2 = stroke(&mut p, (30, 20), (160, 120), 3, true);
        let rect = b1.union(b2);
        let cl = rect.clipped(p.width, p.height).unwrap();
        let before = snap_bytes(&p, cl, &base);
        let after = snap(&p, cl);
        // 撤销
        restore(&mut p, &before);
        assert_eq!(p.data, orig, "撤销未回到原样");
        // 重做
        restore(&mut p, &after);
        assert_ne!(p.data, orig);
    }
}
