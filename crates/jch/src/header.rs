//! 头部解密与字段解析。

use crate::{Error, Result};

/// 头部 XOR 链的第一个密钥。
const K1: u32 = 0x8B45_E489;
/// 头部 XOR 链的第二个密钥。
const K2: u32 = 0x4508_6A02;

/// 头部密文区间：文件偏移 `0x0C` 起，到 `0x200`（不含）。
pub(crate) const HEAD_ENC_START: usize = 0x0C;
pub(crate) const HEAD_ENC_END: usize = 0x200;
/// 段表在解密后头部里的偏移。
pub(crate) const SEG_TABLE_OFF: usize = 0xD4;

/// 对一个 u32 序列做原地 XOR-CBC 反变换。
///
/// `p[i] = c[i+1] ^ ((c[i] ^ K1) - K2)`，末字保持不变。
/// 因为 `p[i]` 只依赖尚未被改写的 `c[i]` 与 `c[i+1]`，按下标递增处理是安全的。
pub fn decrypt_words(buf: &[u8]) -> Vec<u8> {
    let n = buf.len() / 4;
    let mut out = buf.to_vec();
    if n < 2 {
        return out;
    }
    for i in 0..n - 1 {
        let a = i * 4;
        let b = a + 4;
        let ci = u32::from_le_bytes([out[a], out[a + 1], out[a + 2], out[a + 3]]);
        let cn = u32::from_le_bytes([out[b], out[b + 1], out[b + 2], out[b + 3]]);
        let v = cn ^ (ci ^ K1).wrapping_sub(K2);
        out[a..b].copy_from_slice(&v.to_le_bytes());
    }
    out
}

/// `decrypt_words` 的逆变换，用于写回时重加密头部。
///
/// 首个密文字 `c[0]` 在解密时不参与运算，写回时沿用原值即可保持自洽；
/// 末字在解密时原样保留，因此加密时也直接取明文末字。
pub fn encrypt_words(buf: &mut [u8], c0: u32) {
    let n = buf.len() / 4;
    if n < 2 {
        return;
    }
    let plain: Vec<u32> = (0..n)
        .map(|i| u32::from_le_bytes([buf[i * 4], buf[i * 4 + 1], buf[i * 4 + 2], buf[i * 4 + 3]]))
        .collect();
    let mut c = vec![0u32; n];
    c[0] = c0;
    for i in 1..n - 1 {
        c[i] = plain[i - 1] ^ (c[i - 1] ^ K1).wrapping_sub(K2);
    }
    c[n - 1] = plain[n - 1];
    for i in 0..n {
        buf[i * 4..i * 4 + 4].copy_from_slice(&c[i].to_le_bytes());
    }
}

/// 由“每行编码长度”生成通道段内的行长度表（2 字节/行）。
///
/// 表中每 2 个 u16 打包成一个 u32，按同一 XOR-CBC 链加密，但方向相反：
/// 末字为明文，之后向前回推 `c[i] = f⁻¹(c[i+1] ^ p[i])`。
/// 行数为奇数时，最后一行的 2 字节明文附在表尾。
pub fn encode_row_table(lens: &[u16]) -> Vec<u8> {
    let n = lens.len() / 2;
    let mut out: Vec<u8> = Vec::with_capacity(lens.len());
    if n > 0 {
        let words: Vec<u32> = (0..n)
            .map(|i| lens[2 * i] as u32 | ((lens[2 * i + 1] as u32) << 16))
            .collect();
        let mut c = vec![0u32; n];
        c[n - 1] = words[n - 1];
        for i in (0..n - 1).rev() {
            let finv = (c[i + 1] ^ words[i]).wrapping_add(K2) ^ K1;
            c[i] = finv;
        }
        for v in c {
            out.extend_from_slice(&v.to_le_bytes());
        }
    }
    if lens.len() % 2 == 1 {
        out.extend_from_slice(&lens[lens.len() - 1].to_le_bytes());
    }
    out
}

/// 解出通道段内行长度表的内容；若表结构不符则返回不足 `rows` 个元素。
///
/// 与 [`encode_row_table`] 互逆。
pub fn decode_row_table(tail: &[u8], rows: usize) -> Vec<u16> {
    let n = rows / 2;
    let mut out: Vec<u16> = Vec::with_capacity(rows);
    if n > 0 && tail.len() >= n * 4 {
        let dec = decrypt_words(&tail[..n * 4]);
        for i in 0..n {
            let w = u32::from_le_bytes([dec[i * 4], dec[i * 4 + 1], dec[i * 4 + 2], dec[i * 4 + 3]]);
            out.push((w & 0xFFFF) as u16);
            out.push((w >> 16) as u16);
        }
    }
    if rows % 2 == 1 && tail.len() >= n * 4 + 2 {
        out.push(u16::from_le_bytes([tail[n * 4], tail[n * 4 + 1]]));
    }
    out
}

/// 文件里的一个通道段。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Seg {
    pub start: usize,
    pub end: usize,
}

impl Seg {
    pub fn len(&self) -> usize {
        self.end.saturating_sub(self.start)
    }
    pub fn is_empty(&self) -> bool {
        self.end <= self.start
    }
}

/// 解密后的文件头。
#[derive(Debug, Clone)]
pub struct Header {
    pub version: u32,
    pub width: u32,
    pub height: u32,
    pub channels: u32,
    pub dpi: f32,
    pub segs: Vec<Seg>,
}

impl Header {
    /// 每行字节数（1bpp）。
    pub fn row_bytes(&self) -> usize {
        ((self.width as usize) + 7) / 8
    }

    /// 单通道解码后的字节数。
    pub fn plane_bytes(&self) -> u64 {
        self.row_bytes() as u64 * self.height as u64
    }
}

fn read_u32(d: &[u8], off: usize) -> Option<u32> {
    d.get(off..off + 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

/// 通道描述区长度。
const DESC_LEN: usize = 128;
/// 描述区里「套色颜色」所在的字索引。
///
/// 实测（2026-12-06，三个文件 12 个通道全部吻合）：第 4 个字是 `0x01RRGGBB`，
/// 小端读出来字节序正好是 `R, G, B, 0x01`。高位不是 0x01 的视为无效。
const DESC_COLOR_WORD: usize = 4;

/// 从各通道 128 字节描述区读出**文件内嵌**的套色颜色。
///
/// 返回按通道序（ch0..chN）排列，读不到的通道给 `None`。
/// 注意通道序与套色号相反：`ch0` 是第 N 套。
pub fn channel_colors(data: &[u8], header: &Header) -> Vec<Option<[u8; 3]>> {
    let n = header.channels as usize;
    let mut out = Vec::with_capacity(n);
    for ch in 0..n {
        let Some(seg) = header.segs.get(ch + 1) else {
            out.push(None);
            continue;
        };
        let end = (seg.start + DESC_LEN).min(data.len());
        if seg.start + 4 > end {
            out.push(None);
            continue;
        }
        let mut buf = data[seg.start..end].to_vec();
        let pad = (4 - buf.len() % 4) % 4;
        buf.resize(buf.len() + pad, 0);
        let dec = decrypt_words(&buf);
        match read_u32(&dec, DESC_COLOR_WORD * 4) {
            Some(w) if (w >> 24) == 0x01 => out.push(Some([
                (w & 0xFF) as u8,
                ((w >> 8) & 0xFF) as u8,
                ((w >> 16) & 0xFF) as u8,
            ])),
            _ => out.push(None),
        }
    }
    out
}

/// 解析文件头。
pub fn parse(data: &[u8]) -> Result<Header> {
    if data.len() < HEAD_ENC_END {
        return Err(Error::Truncated {
            need: HEAD_ENC_END,
            got: data.len(),
        });
    }
    if &data[0..4] != b"GTAP" {
        return Err(Error::BadMagic);
    }

    let head = decrypt_words(&data[HEAD_ENC_START..HEAD_ENC_END]);

    let version = read_u32(&head, 0).unwrap_or(0);
    let width = read_u32(&head, 8).unwrap_or(0);
    let height = read_u32(&head, 12).unwrap_or(0);
    let channels = read_u32(&head, 16).unwrap_or(0) & 0xFFFF;
    let dpi_raw = read_u32(&head, 32).unwrap_or(0);

    if channels == 0 || channels > 16 {
        return Err(Error::BadChannelCount(channels));
    }
    if width == 0
        || height == 0
        || width > 200_000
        || height > 200_000
        || (width as u64) * (height as u64) > 4_000_000_000
    {
        return Err(Error::BadDimensions { width, height });
    }

    let mut segs = Vec::with_capacity(channels as usize + 1);
    for i in 0..=(channels as usize) {
        let off = SEG_TABLE_OFF + i * 8;
        let s = read_u32(&head, off).ok_or(Error::BadSegmentTable { index: i })? as usize;
        let e = read_u32(&head, off + 4).ok_or(Error::BadSegmentTable { index: i })? as usize;
        if e < s || e > data.len() {
            return Err(Error::BadSegmentTable { index: i });
        }
        segs.push(Seg { start: s, end: e });
    }

    Ok(Header {
        version,
        width,
        height,
        channels,
        dpi: dpi_raw as f32 / 65536.0,
        segs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decrypt_is_invertible_for_short_input() {
        // 少于两个字时原样返回
        let b = [1u8, 2, 3];
        assert_eq!(decrypt_words(&b), b.to_vec());
    }

    #[test]
    fn decrypt_changes_everything_but_last_word() {
        let src: Vec<u8> = (0..16u8).collect();
        let out = decrypt_words(&src);
        assert_eq!(&out[12..16], &src[12..16]);
        assert_ne!(&out[0..4], &src[0..4]);
    }
}
