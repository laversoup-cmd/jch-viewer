//! JCH 写回：重编码通道流、重建行长度表、重建段表、重加密头部。
//!
//! 通道段布局（实测）：
//! ```text
//! [128B 描述区(加密)] [定长块 ~4.18KB] [行长度表 2B/行(字链加密)] [RLE 编码流]
//! ```
//! 原程序**依靠行长度表逐行定位**编码流，因此重编码后必须同步重建该表，
//! 否则行边界错位，表现为满屏横向错位条纹并触发越界访问。
//!
//! 写回策略（尽量少改动）：
//! - `0x00..0x200` 的文件头原样保留（含 `GTAP` 魔数、版本、哨兵）；
//! - **head 段**（`segs[0]`，内含加密缩略图）原样搬运，绝不重写；
//! - 每个通道段保留描述区与定长块，替换行长度表与编码流；
//! - 段尾之后的尾部数据（哈希/签名）原样搬运；
//! - 最后按新布局改写段表，并用原始首字 `c[0]` 重新加密头部。

use crate::header::{self, HEAD_ENC_END, HEAD_ENC_START, SEG_TABLE_OFF};
use crate::{rle, Error, Header, Result};

/// 通道段内描述区的字节数。
pub const DESC_LEN: usize = 128;

/// 写回结果统计，便于上层展示与自检。
#[derive(Debug, Clone)]
pub struct WriteReport {
    /// 新文件总字节数。
    pub size: usize,
    /// 原文件总字节数。
    pub source_size: usize,
    /// 每个通道编码流的新长度。
    pub stream_sizes: Vec<usize>,
    /// 新段表（含 head 段）。
    pub segs: Vec<(usize, usize)>,
}

impl WriteReport {
    /// 新文件相对原文件的体积比。
    pub fn ratio(&self) -> f64 {
        if self.source_size == 0 {
            return 0.0;
        }
        self.size as f64 * 100.0 / self.source_size as f64
    }
}

/// 依据原文件与新的位平面，生成完整的新文件字节。
///
/// `planes[i]` 是第 i 个通道的 1bpp 位平面，长度必须等于
/// `ceil(width/8) * height`，行序与读取时一致（自底向上）。
pub fn rewrite(data: &[u8], planes: &[Vec<u8>]) -> Result<(Vec<u8>, WriteReport)> {
    let header: Header = header::parse(data)?;
    let nch = header.channels as usize;
    if planes.len() != nch {
        return Err(Error::BadChannelCount(planes.len() as u32));
    }
    let rowbytes = header.row_bytes();
    let target = header.plane_bytes();
    for (i, p) in planes.iter().enumerate() {
        if p.len() as u64 != target {
            return Err(Error::LengthMismatch {
                channel: i,
                expected: target,
                got: p.len() as u64,
            });
        }
    }

    // 定位各通道的流起点：描述区+定长块原样保留；行长度表在可识别时重建，
    // 否则（个别通道用了不同编码）整体原样保留，避免写坏。
    let rows = header.height as usize;
    let mut blocks: Vec<&[u8]> = Vec::with_capacity(nch);
    let mut known: Vec<bool> = Vec::with_capacity(nch);
    let mut old_tables: Vec<&[u8]> = Vec::with_capacity(nch);
    for i in 0..nch {
        let seg = header.segs[i + 1];
        if seg.start + DESC_LEN > seg.end || seg.end > data.len() {
            return Err(Error::BadSegmentTable { index: i + 1 });
        }
        let s = rle::find_stream_start(
            data,
            seg.start,
            seg.end,
            rowbytes as u32,
            target,
            rle::DEFAULT_WINDOW,
            rle::DEFAULT_ROWS,
        )
        .ok_or(Error::StreamNotFound {
            channel: i,
            window: rle::DEFAULT_WINDOW,
        })?;
        let pre = &data[seg.start + DESC_LEN..s];
        let tbl_len = (rows * 2).min(pre.len());
        let (blk, tbl) = pre.split_at(pre.len() - tbl_len);
        let decoded = header::decode_row_table(tbl, rows);
        let orig_lens = rle::row_lengths(data, s, seg.end, rowbytes as u32);
        let ok = decoded.len() == rows && decoded == orig_lens;
        // 行表解不出（另一种排布）时，逐行走出的行长度可作真值：长度与流长严格相等即采信
        let sum: u64 = orig_lens.iter().map(|v| *v as u64).sum();
        let ok = ok || (orig_lens.len() == rows && sum == (seg.end - s) as u64);
        blocks.push(blk);
        known.push(ok);
        old_tables.push(tbl);
    }

    let head_seg = &data[header.segs[0].start..header.segs[0].end];
    let tail = &data[header.segs[nch].end..];

    let mut out: Vec<u8> = Vec::with_capacity(data.len() + (64 << 10));
    out.extend_from_slice(&data[..HEAD_ENC_END]);

    let mut new_segs: Vec<(usize, usize)> = Vec::with_capacity(nch + 1);
    out.extend_from_slice(head_seg);
    new_segs.push((HEAD_ENC_END, out.len()));

    let mut stream_sizes = Vec::with_capacity(nch);
    for i in 0..nch {
        let seg = header.segs[i + 1];
        let start = out.len();
        // 描述区保持原密文，定长块原样搬运
        out.extend_from_slice(&data[seg.start..seg.start + DESC_LEN]);
        out.extend_from_slice(blocks[i]);
        // 行长度表按新编码结果重建
        let (stream, lens) = rle::encode_plane_lens(&planes[i], rowbytes);
        if lens.len() != rows {
            return Err(Error::LengthMismatch {
                channel: i,
                expected: rows as u64,
                got: lens.len() as u64,
            });
        }
        // 行长度表：结构可识别时按新编码结果重建，否则原样保留
        if known[i] {
            out.extend_from_slice(&header::encode_row_table(&lens));
        } else {
            out.extend_from_slice(old_tables[i]);
        }
        stream_sizes.push(stream.len());        out.extend_from_slice(&stream);
        new_segs.push((start, out.len()));
    }
    out.extend_from_slice(tail);

    // 改写段表并重加密头部
    let mut head_plain = header::decrypt_words(&data[HEAD_ENC_START..HEAD_ENC_END]);
    for (i, (s, e)) in new_segs.iter().enumerate() {
        let off = SEG_TABLE_OFF + i * 8;
        if off + 8 > head_plain.len() {
            return Err(Error::BadSegmentTable { index: i });
        }
        head_plain[off..off + 4].copy_from_slice(&(*s as u32).to_le_bytes());
        head_plain[off + 4..off + 8].copy_from_slice(&(*e as u32).to_le_bytes());
    }
    let c0 = u32::from_le_bytes([
        data[HEAD_ENC_START],
        data[HEAD_ENC_START + 1],
        data[HEAD_ENC_START + 2],
        data[HEAD_ENC_START + 3],
    ]);
    header::encrypt_words(&mut head_plain, c0);
    out[HEAD_ENC_START..HEAD_ENC_END].copy_from_slice(&head_plain);

    let report = WriteReport {
        size: out.len(),
        source_size: data.len(),
        stream_sizes,
        segs: new_segs,
    };
    Ok((out, report))
}

/// 读取文件、按原样重编码一遍再写回（用于验证编码器自洽性）。
pub fn roundtrip(data: &[u8]) -> Result<(Vec<u8>, WriteReport)> {
    let doc = crate::Jch::from_bytes(data)?;
    let planes: Vec<Vec<u8>> = doc.planes.into_iter().map(|p| p.data).collect();
    rewrite(data, &planes)
}

/// 以原文件为模板，按**新的宽高**重建一个完整 JCH（出片用）。
///
/// 与 `rewrite` 的差别：宽高变了，行数、行长度表、段表全部要重算，
/// 缩略图/定长块按原样搬运（内容尚未破解，先保证结构合法）。
/// `planes[i]` 长度必须等于 `ceil(width/8) * height`。
pub fn rewrite_resized(
    data: &[u8],
    width: u32,
    height: u32,
    planes: &[Vec<u8>],
) -> Result<(Vec<u8>, WriteReport)> {
    let header: Header = header::parse(data)?;
    let nch = header.channels as usize;
    if planes.len() != nch {
        return Err(Error::BadChannelCount(planes.len() as u32));
    }
    let rowbytes = ((width as usize) + 7) / 8;
    let target = rowbytes as u64 * height as u64;
    for (i, p) in planes.iter().enumerate() {
        if p.len() as u64 != target {
            return Err(Error::LengthMismatch {
                channel: i,
                expected: target,
                got: p.len() as u64,
            });
        }
    }

    let rows_old = header.height as usize;
    let rows_new = height as usize;
    let old_target = header.plane_bytes();

    // 逐通道拆出：描述区 128B、定长块（未破解，原样搬）、旧行长度表。
    // 描述区是同样字链加密的，前 12 个字里 [1]=宽 [2]=高 [10][11]=dpi，
    // 尺寸变了必须同步改，否则 EX9000 会按描述区的旧尺寸去读。
    let mut descs: Vec<Vec<u8>> = Vec::with_capacity(nch);
    let mut blocks: Vec<&[u8]> = Vec::with_capacity(nch);
    let mut known: Vec<bool> = Vec::with_capacity(nch);
    for i in 0..nch {
        let seg = header.segs[i + 1];
        if seg.start + DESC_LEN > seg.end || seg.end > data.len() {
            return Err(Error::BadSegmentTable { index: i + 1 });
        }
        let s = rle::find_stream_start(
            data,
            seg.start,
            seg.end,
            header.row_bytes() as u32,
            old_target,
            rle::DEFAULT_WINDOW,
            rle::DEFAULT_ROWS,
        )
        .ok_or(Error::StreamNotFound {
            channel: i,
            window: rle::DEFAULT_WINDOW,
        })?;
        let pre = &data[seg.start + DESC_LEN..s];
        let tbl_len = (rows_old * 2).min(pre.len());
        let (blk, tbl) = pre.split_at(pre.len() - tbl_len);
        let decoded = header::decode_row_table(tbl, rows_old);
        let orig = rle::row_lengths(data, s, seg.end, header.row_bytes() as u32);
        // 新行数下旧表必然作废，必须能重建，否则拒绝输出（不产出可疑文件）。
        // 少数通道（如大片 ch0）的行表用了另一种排布，解出来是乱码；这时退回
        // 以「逐行走流得到的行长度」为准——它与流长严格相等，本身就是真值。
        if decoded.len() != rows_old || decoded != orig {
            let sum: u64 = orig.iter().map(|v| *v as u64).sum();
            if orig.len() != rows_old || sum != (seg.end - s) as u64 {
                return Err(Error::Unsupported(format!(
                    "通道 {} 的行长度表结构无法识别，暂不能改尺寸输出",
                    i + 1
                )));
            }
        }
        let mut desc = data[seg.start..seg.start + DESC_LEN].to_vec();
        let mut dplain = header::decrypt_words(&desc);
        if dplain.len() >= 16 {
            // 字序：0=版本 1=宽 2=高 3=保留(0) 10/11=dpi(16.16)
            dplain[4..8].copy_from_slice(&width.to_le_bytes());
            dplain[8..12].copy_from_slice(&height.to_le_bytes());
            let dc0 = u32::from_le_bytes([desc[0], desc[1], desc[2], desc[3]]);
            header::encrypt_words(&mut dplain, dc0);
            desc.copy_from_slice(&dplain);
        }
        descs.push(desc);
        blocks.push(blk);
        known.push(true);
    }

    let head_seg = &data[header.segs[0].start..header.segs[0].end];
    let tail = &data[header.segs[nch].end..];

    let mut out: Vec<u8> = Vec::with_capacity(target as usize / 2 + (1 << 20));
    out.extend_from_slice(&data[..HEAD_ENC_END]);

    let mut new_segs: Vec<(usize, usize)> = Vec::with_capacity(nch + 1);
    out.extend_from_slice(head_seg);
    new_segs.push((HEAD_ENC_END, out.len()));

    let mut stream_sizes = Vec::with_capacity(nch);
    for i in 0..nch {
        let start = out.len();
        out.extend_from_slice(&descs[i]);
        out.extend_from_slice(blocks[i]);
        let (stream, lens) = rle::encode_plane_lens(&planes[i], rowbytes);
        if lens.len() != rows_new {
            return Err(Error::LengthMismatch {
                channel: i,
                expected: rows_new as u64,
                got: lens.len() as u64,
            });
        }
        out.extend_from_slice(&header::encode_row_table(&lens));
        stream_sizes.push(stream.len());
        out.extend_from_slice(&stream);
        new_segs.push((start, out.len()));
    }
    out.extend_from_slice(tail);

    // 改宽高 + 段表，再按原首字重加密头部。
    let mut head_plain = header::decrypt_words(&data[HEAD_ENC_START..HEAD_ENC_END]);
    for (i, (s, e)) in new_segs.iter().enumerate() {
        let off = SEG_TABLE_OFF + i * 8;
        if off + 8 > head_plain.len() {
            return Err(Error::BadSegmentTable { index: i });
        }
        head_plain[off..off + 4].copy_from_slice(&(*s as u32).to_le_bytes());
        head_plain[off + 4..off + 8].copy_from_slice(&(*e as u32).to_le_bytes());
    }
    head_plain[8..12].copy_from_slice(&width.to_le_bytes());
    head_plain[12..16].copy_from_slice(&height.to_le_bytes());
    let c0 = u32::from_le_bytes([
        data[HEAD_ENC_START],
        data[HEAD_ENC_START + 1],
        data[HEAD_ENC_START + 2],
        data[HEAD_ENC_START + 3],
    ]);
    header::encrypt_words(&mut head_plain, c0);
    out[HEAD_ENC_START..HEAD_ENC_END].copy_from_slice(&head_plain);

    let report = WriteReport {
        size: out.len(),
        source_size: data.len(),
        stream_sizes,
        segs: new_segs,
    };
    Ok((out, report))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 写回自洽性：密文 → 明文 → 重加密，必须逐字节回到原密文。
    ///
    /// 注意头部链是**正向**的（`c[i] = p[i-1] ^ f(c[i-1])`，末字存明文），
    /// 所以 `encrypt_words` 的逆只对“由 decrypt_words 产出的明文”成立，
    /// 对任意数据不成立——这里测的正是实际用到的那条性质。
    #[test]
    fn reencrypt_restores_original_cipher() {
        let src: Vec<u8> = (0..64u8).map(|i| i.wrapping_mul(37)).collect();
        let c0 = u32::from_le_bytes([src[0], src[1], src[2], src[3]]);
        let plain = header::decrypt_words(&src);
        let mut enc = plain.clone();
        header::encrypt_words(&mut enc, c0);
        assert_eq!(enc, src);
    }
}
