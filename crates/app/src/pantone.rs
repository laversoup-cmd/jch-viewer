//! 潘通色号 → RGB（彩稿打印时按色号着色用）。
//!
//! 覆盖印花厂常用的两套色卡：
//! - **PANTONE FHI Cotton TCX**（纺织棉布卡）：`19-0323 TCX`、`19-0323` 这种写法；
//! - **PANTONE+ Solid Coated / Uncoated**：`534 C`、`534 U`、`Black C`、`Warm Red C`。
//!
//! 数据是离线的 sRGB 近似换算值，只用于屏幕 / 彩稿预览与打印定位，不能替代实物色卡对色。
//! 认不出的输入返回 `None`，调用方保留原来的调色板颜色。

use std::collections::HashMap;
use std::sync::OnceLock;

const TCX: &str = include_str!("pantone_tcx.txt");
const SOLID: &str = include_str!("pantone_solid.txt");

fn table() -> &'static HashMap<&'static str, [u8; 3]> {
    static T: OnceLock<HashMap<&'static str, [u8; 3]>> = OnceLock::new();
    T.get_or_init(|| {
        let mut m = HashMap::with_capacity(6000);
        for src in [TCX, SOLID] {
            for line in src.lines() {
                let mut it = line.split_whitespace();
                let (Some(k), Some(v)) = (it.next(), it.next()) else {
                    continue;
                };
                if k.is_empty() || v.len() != 6 {
                    continue;
                }
                let b = v.as_bytes();
                let hex2 = |i: usize| -> Option<u8> {
                    u8::from_str_radix(std::str::from_utf8(&b[i..i + 2]).ok()?, 16).ok()
                };
                if let (Some(r), Some(g), Some(bl)) = (hex2(0), hex2(2), hex2(4)) {
                    m.insert(k, [r, g, bl]);
                }
            }
        }
        m
    })
}

/// 把用户填的色号解析成 RGB。支持 `PANTONE 19-0323 TCX` / `19-0323` / `534C` / `534 C` /
/// `Black C` 等写法；认不出（含空串、非潘通词）返回 `None`。
pub fn lookup(input: &str) -> Option<[u8; 3]> {
    let t = table();
    for k in candidates(input) {
        if let Some(rgb) = t.get(k.as_str()) {
            return Some(*rgb);
        }
    }
    None
}

/// 输入 → 候选键（按优先级）。
fn candidates(input: &str) -> Vec<String> {
    let up: String = input
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect();
    let mut s = up.as_str();
    // 去掉常见前缀
    loop {
        if let Some(r) = s.strip_prefix("PANTONE") {
            s = r;
        } else if let Some(r) = s.strip_prefix("PMS") {
            s = r;
        } else {
            break;
        }
    }
    // 去掉尾部色卡类别（TPG/TPX 与 TCX 视为同一号，纺织卡近似色）
    for suf in ["TCX", "TPG", "TPX"] {
        if let Some(r) = s.strip_suffix(suf) {
            s = r;
            break;
        }
    }
    let mut out = Vec::new();
    if s.is_empty() {
        return out;
    }
    if s.as_bytes()[0].is_ascii_digit() {
        let n = s.bytes().take_while(|c| c.is_ascii_digit()).count();
        let digits = &s[..n];
        let rest = &s[n..];
        if n >= 6 {
            // TCX：NN-NNNN（失掉连字符后为 6 位数字）；后面多出的文字忽略
            out.push(digits[..6].to_owned());
        } else if rest.starts_with('C') || rest.starts_with('U') {
            // Solid Coated / Uncoated：NNN C / NNN U
            out.push(format!("{digits}{}", &rest[..1]));
        } else {
            // 只写了数字（534）：先当 Coated，再试 Uncoated
            out.push(format!("{digits}C"));
            out.push(format!("{digits}U"));
        }
    } else if s.ends_with('C') || s.ends_with('U') {
        // 特殊名：BLACKC / WARMREDC / YELLOW012C / WARMGRAY5C
        out.push(s.to_owned());
    } else {
        // 只写了名字（Black / Warm Red）：默认 Coated
        out.push(format!("{s}C"));
        out.push(format!("{s}U"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tcx_variants() {
        // 19-0323 TCX = Chive #4A5335
        assert_eq!(lookup("19-0323"), Some([0x4A, 0x53, 0x35]));
        assert_eq!(lookup("PANTONE 19-0323 TCX"), Some([0x4A, 0x53, 0x35]));
        assert_eq!(lookup("pantone 19-0323 tpg"), Some([0x4A, 0x53, 0x35]));
        assert_eq!(lookup("19-4052 TCX"), Some([0x0F, 0x4C, 0x81]));
        assert_eq!(lookup("PANTONE 16-3320 TCX"), Some([0xC1, 0x7F, 0xB5]));
    }

    #[test]
    fn solid_variants() {
        assert_eq!(lookup("534 C"), Some([0x1B, 0x36, 0x5D]));
        assert_eq!(lookup("534C"), Some([0x1B, 0x36, 0x5D]));
        assert_eq!(lookup("PANTONE 534 C"), Some([0x1B, 0x36, 0x5D]));
        assert_eq!(lookup("534"), Some([0x1B, 0x36, 0x5D]));
        // 534 U 与 534 C 不同色
        assert_ne!(lookup("534 U"), lookup("534 C"));
        // 特殊名
        assert_eq!(lookup("Black C"), Some([0x2D, 0x29, 0x26]));
        assert_eq!(lookup("Pantone Warm Red C"), Some([0xF9, 0x42, 0x3A]));
        assert_eq!(lookup("Warm Gray 5 C"), lookup("WARMGRAY5C"));
    }

    #[test]
    fn unknown_is_none() {
        for s in ["", "   ", "白", "白墨", "蓝", "abc", "PANTONE", "19-9999 TCX", "99999"] {
            assert_eq!(lookup(s), None, "{s:?}");
        }
    }
}
