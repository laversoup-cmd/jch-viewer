//! 段内行程编码（PackBits 变体）的定位与解码。
//!
//! 令牌规则（实测）：
//! - `0x00`：后跟 u16 小端长度，再跟该长度的字面量
//! - `0x01..=0x7F`：后跟该数值长度的字面量
//! - `0x80..=0xFE`：后跟 1 个字节值，重复 `0xFF - 令牌` 次
//! - `0xFF`：后跟 1 个字节值 + u16 小端重复次数

/// 在段内搜索流起点时扫描的最大字节数。
pub const DEFAULT_WINDOW: usize = 300_000;
/// 判定候选起点时需要连续成功解码的行数。
pub const DEFAULT_ROWS: usize = 4;

/// 读一个令牌，返回（输出字节数，下一个令牌位置）。
/// 越界返回 `None`。
#[inline]
fn token(d: &[u8], p: usize) -> Option<(u64, usize)> {
    let c = *d.get(p)?;
    match c {
        0x00 => {
            let lo = *d.get(p + 1)? as u64;
            let hi = *d.get(p + 2)? as u64;
            let n = lo | (hi << 8);
            Some((n, p + 3 + n as usize))
        }
        0x01..=0x7F => Some((c as u64, p + 1 + c as usize)),
        0xFF => {
            let lo = *d.get(p + 2)? as u64;
            let hi = *d.get(p + 3)? as u64;
            Some((lo | (hi << 8), p + 4))
        }
        _ => Some(((0xFF - c) as u64, p + 2)),
    }
}

/// 从 `p` 起解出恰好 `rowbytes` 字节，成功则返回下一行起点。
fn row_ok(d: &[u8], mut p: usize, rowbytes: u32) -> Option<usize> {
    let mut out: u64 = 0;
    while out < rowbytes as u64 {
        let (n, np) = token(d, p)?;
        out += n;
        if out > rowbytes as u64 {
            return None;
        }
        p = np;
    }
    if out == rowbytes as u64 {
        Some(p)
    } else {
        None
    }
}

/// 把 `[s, e)` 整段解一遍，返回（输出长度，结束位置，是否恰好收尾）。
fn stream_len(d: &[u8], s: usize, e: usize) -> (u64, usize, bool) {
    let mut p = s;
    let mut out: u64 = 0;
    while p < e {
        match token(d, p) {
            Some((n, np)) => {
                out += n;
                p = np;
            }
            None => return (out, p + 1, false),
        }
        if p > e {
            return (out, p, false);
        }
    }
    (out, p, true)
}

/// 在段 `[a, b)` 内定位编码流起点。
///
/// 判据：从候选点起连续 `need` 行都能精确解出 `rowbytes`；并且整段解码长度
/// 等于 `target`、终点正好落在段尾。
pub fn find_stream_start(
    d: &[u8],
    a: usize,
    b: usize,
    rowbytes: u32,
    target: u64,
    span: usize,
    need: usize,
) -> Option<usize> {
    if b > d.len() || a >= b {
        return None;
    }
    let limit = (a + span).min(b);
    let from = a + 128;
    if from >= limit {
        return None;
    }
    for s in from..limit {
        let mut p = s;
        let mut ok = 0usize;
        for _ in 0..need {
            match row_ok(d, p, rowbytes) {
                Some(q) => {
                    p = q;
                    ok += 1;
                }
                None => break,
            }
        }
        if ok < need {
            continue;
        }
        let (len, ep, valid) = stream_len(d, s, b);
        if valid && len == target && ep == b {
            return Some(s);
        }
    }
    None
}

/// 顺序走一遍行边界，返回每行的字节长度（用于校验行表结构）。
pub fn row_lengths(d: &[u8], s: usize, e: usize, rowbytes: u32) -> Vec<u16> {
    let mut p = s;
    let mut out = Vec::new();
    while p < e {
        match row_ok(d, p, rowbytes) {
            Some(q) => {
                out.push((q - p).min(u16::MAX as usize) as u16);
                p = q;
            }
            None => break,
        }
    }
    out
}

/// 短重复令牌能表达的最大次数。
pub const MAX_SHORT: usize = 127;
/// 游程达到该长度才使用重复编码；实测原编码器阈值为 5。
///
/// 更短的游程并入字面量——虽然多占几字节，但与原程序的编码习惯一致，
/// 可降低写回文件被原软件拒绝的风险。
pub const MIN_RUN: usize = 5;

/// 写一个重复令牌。超过 127 次时退化为长格式（最多 65535 次）。
pub fn emit_repeat(out: &mut Vec<u8>, val: u8, mut run: usize) {
    while run > 0 {
        if run <= MAX_SHORT {
            out.push((0xFF - run) as u8);
            out.push(val);
            return;
        }
        let n = run.min(0xFFFF);
        out.push(0xFF);
        out.push(val);
        out.extend_from_slice(&(n as u16).to_le_bytes());
        run -= n;
    }
}

/// 写一段字面量。
///
/// 与原编码器一致：长度 ≤ 127 用单字节长度；超过 127 改用长格式
/// `0x00 + u16 长度 + 数据`（不拆成多个短块）。单字节字面量不会出现，
/// 因为孤立单字节一律走重复令牌，见 [`encode_row`]。
pub fn emit_literal(out: &mut Vec<u8>, data: &[u8]) {
    let mut i = 0;
    while i < data.len() {
        let remain = data.len() - i;
        if remain <= MAX_SHORT {
            out.push(remain as u8);
            out.extend_from_slice(&data[i..i + remain]);
            i += remain;
        } else {
            let k = remain.min(0xFFFF);
            out.push(0x00);
            out.extend_from_slice(&(k as u16).to_le_bytes());
            out.extend_from_slice(&data[i..i + k]);
            i += k;
        }
    }
}

/// 编码一行（不跨行，行边界独立）。
///
/// 原版规则（逐字节拟合所得，5 个样本流 100% 复现）：
/// - 单个游程长度 ≥ 5 → 重复令牌；
/// - 相邻若干个短游程（< 5）连成一段“空隙”：
///   - 空隙只含 1 个游程 → 仍用重复令牌（哪怕只有 1 字节）；
///   - 空隙含多个游程（混值）→ 整体写成字面量。
pub fn encode_row(row: &[u8], out: &mut Vec<u8>) {
    let n = row.len();
    if n == 0 {
        return;
    }
    // 先切出游程表
    let mut runs: Vec<(u8, usize)> = Vec::with_capacity(16);
    let mut i = 0;
    while i < n {
        let mut j = i + 1;
        while j < n && row[j] == row[i] {
            j += 1;
        }
        runs.push((row[i], j - i));
        i = j;
    }

    let mut k = 0;
    while k < runs.len() {
        let (v, c) = runs[k];
        if c >= MIN_RUN {
            emit_repeat(out, v, c);
            k += 1;
            continue;
        }
        // 聚合同段连续短游程
        let mut e = k;
        while e < runs.len() && runs[e].1 < MIN_RUN {
            e += 1;
        }
        if e - k == 1 {
            emit_repeat(out, v, c);
        } else {
            let mut buf: Vec<u8> = Vec::with_capacity(32);
            for &(rv, rc) in &runs[k..e] {
                buf.resize(buf.len() + rc, rv);
            }
            emit_literal(out, &buf);
        }
        k = e;
    }
}

/// 把整张位平面编码成行程流，并返回每行的编码长度（写回时用于重建行表）。
pub fn encode_plane_lens(raw: &[u8], rowbytes: usize) -> (Vec<u8>, Vec<u16>) {
    let mut out = Vec::with_capacity(raw.len() / 3 + 4096);
    if rowbytes == 0 {
        return (out, Vec::new());
    }
    let rows = raw.len() / rowbytes;
    let mut lens = Vec::with_capacity(rows + 1);
    for line in raw.chunks_exact(rowbytes) {
        let before = out.len();
        encode_row(line, &mut out);
        lens.push((out.len() - before).min(u16::MAX as usize) as u16);
    }
    let rem = raw.len() % rowbytes;
    if rem != 0 {
        let before = out.len();
        encode_row(&raw[raw.len() - rem..], &mut out);
        lens.push((out.len() - before).min(u16::MAX as usize) as u16);
    }
    (out, lens)
}

/// 把整张位平面编码成行程流。`rowbytes` 为每行字节数。
pub fn encode_plane(raw: &[u8], rowbytes: usize) -> Vec<u8> {
    encode_plane_lens(raw, rowbytes).0
}

/// 解码 `[s, e)` 区间内的行程流。
pub fn decode(d: &[u8], s: usize, e: usize) -> Vec<u8> {
    let cap = (e.saturating_sub(s)).saturating_mul(4).min(1 << 30);
    let mut out: Vec<u8> = Vec::with_capacity(cap);
    let mut p = s;
    let end = e.min(d.len());
    while p < end {
        let c = d[p];
        match c {
            0x00 => {
                if p + 2 >= end {
                    break;
                }
                let n = (d[p + 1] as usize) | ((d[p + 2] as usize) << 8);
                let body = p + 3;
                let stop = (body + n).min(end);
                out.extend_from_slice(&d[body..stop]);
                p = body + n;
            }
            0x01..=0x7F => {
                let n = c as usize;
                let body = p + 1;
                let stop = (body + n).min(end);
                out.extend_from_slice(&d[body..stop]);
                p = body + n;
            }
            0xFF => {
                if p + 3 >= end {
                    break;
                }
                let v = d[p + 1];
                let n = (d[p + 2] as usize) | ((d[p + 3] as usize) << 8);
                if n > 0 {
                    out.resize(out.len() + n, v);
                }
                p += 4;
            }
            _ => {
                if p + 1 >= end {
                    break;
                }
                let v = d[p + 1];
                let n = (0xFF - c) as usize;
                out.resize(out.len() + n, v);
                p += 2;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn literal_run() {
        // 3 字节字面量 1,2,3
        let d = [0x03, 1, 2, 3];
        assert_eq!(decode(&d, 0, 4), vec![1, 2, 3]);
    }

    #[test]
    fn repeat_short_form() {
        // 0xFC -> 0xFF-0xFC = 3 次
        let d = [0xFC, 0xAA];
        assert_eq!(decode(&d, 0, 2), vec![0xAA, 0xAA, 0xAA]);
    }

    #[test]
    fn repeat_long_form() {
        let d = [0xFF, 0x55, 0x05, 0x00];
        assert_eq!(decode(&d, 0, 4), vec![0x55; 5]);
    }

    #[test]
    fn literal_long_form() {
        let d = [0x00, 0x03, 0x00, 7, 8, 9];
        assert_eq!(decode(&d, 0, 6), vec![7, 8, 9]);
    }

    #[test]
    fn row_ok_exact() {
        // 一行 4 字节：字面量 4 字节
        let d = [0x04, 1, 2, 3, 4, 0x02, 9, 9];
        assert_eq!(row_ok(&d, 0, 4), Some(5));
        assert_eq!(row_ok(&d, 5, 2), Some(8));
    }

    #[test]
    fn row_ok_rejects_overshoot() {
        let d = [0x04, 1, 2, 3, 4];
        assert_eq!(row_ok(&d, 0, 3), None);
    }

    /// 编码后再解码必须完全还原，且不产生 1 字节字面量。
    #[test]
    fn encode_decode_roundtrip() {
        let cases: Vec<Vec<u8>> = vec![
            vec![],
            vec![0],
            vec![7, 7],
            vec![1, 2, 3, 4, 5, 6, 7, 8, 9],
            vec![0xAA; 3],
            vec![0xAA; 5],
            vec![0xAA; 127],
            vec![0xAA; 200],
            vec![0xAA; 70_000],
            {
                let mut v = vec![0u8; 300];
                v[10] = 0xFF;
                v[200] = 0x01;
                v
            },
        ];
        for (idx, case) in cases.iter().enumerate() {
            let mut enc = Vec::new();
            encode_row(case, &mut enc);
            // 不允许出现 0x01（1 字节字面量令牌）
            assert!(
                !(enc.len() >= 1 && enc[0] == 0x01 && case.len() > 1),
                "case {idx} 出现了 1 字节字面量"
            );
            let back = decode(&enc, 0, enc.len());
            assert_eq!(&back, case, "case {idx} 往返不一致");
        }
    }

    /// 每行独立编码：逐行拼接后整体解码应等于原平面。
    #[test]
    fn encode_plane_rows_are_independent() {
        let rowbytes = 16;
        let rows = 7;
        let mut raw = vec![0u8; rowbytes * rows];
        for y in 0..rows {
            for x in 0..rowbytes {
                raw[y * rowbytes + x] = ((y * 31 + x * 7) % 256) as u8;
            }
        }
        let enc = encode_plane(&raw, rowbytes);
        assert_eq!(decode(&enc, 0, enc.len()), raw);
    }
}
