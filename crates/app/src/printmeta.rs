//! 彩稿打印配置侧车文件：`<稿件名>.jchprint`（UTF-8 JSON，可手改）。
//!
//! 和配色侧车 `.jchpal` 同思路，跟着稿件走：稿件挪到哪，配置也跟到哪。
//! 存的是打印窗口里填过的内容（文件名 / 印花工厂 / 布种 / 光源 / 印花工艺 / 抬头 /
//! 份数 / 工厂花号 / 每条配色行的色号）以及取景框、纸张设置，下次打开同一稿件自动带出。
//!
//! 字段很少且结构固定，这里自带一个极小的 JSON 读写，不额外引依赖。

use std::fmt::Write as _;
use std::path::{Path, PathBuf};

pub const EXT: &str = ".jchprint";

/// 一份打印配置。`None` 的字段表示侧车里没写（沿用程序默认值）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PrintMeta {
    pub filename: Option<String>,
    /// 印花工厂（在文件名上面那一栏）。
    pub factory: String,
    pub breed: String,
    pub light: String,
    pub craft: String,
    pub head: String,
    /// 份数（抬头下面那一栏）。
    pub copies: String,
    /// 工厂花号（份数下面那一栏）。
    pub style_no: String,
    pub codes: Vec<String>,
    pub paper: Option<usize>,
    pub paper_w: Option<f32>,
    pub paper_h: Option<f32>,
    pub margin: Option<f32>,
    pub fit: Option<bool>,
    /// 打印取景框（图像像素）：[x, y, w, h]。
    pub print_box: Option<[i32; 4]>,
}

pub fn sidecar_path(jch: &Path) -> PathBuf {
    let mut s = jch.as_os_str().to_owned();
    s.push(EXT);
    PathBuf::from(s)
}

pub fn load(jch: &Path) -> Option<PrintMeta> {
    let text = std::fs::read_to_string(sidecar_path(jch)).ok()?;
    let v = parse(&text)?;
    let Val::Obj(o) = &v else {
        return None;
    };
    let s = |k: &str| get(o, k).and_then(|x| x.as_str()).map(str::to_owned);
    let n = |k: &str| get(o, k).and_then(|x| x.as_num());
    let codes = match get(o, "codes") {
        Some(Val::Arr(a)) => a
            .iter()
            .map(|x| x.as_str().unwrap_or_default().to_owned())
            .collect(),
        _ => Vec::new(),
    };
    let print_box = match get(o, "print_box") {
        Some(Val::Arr(a)) if a.len() == 4 => {
            let nums: Option<Vec<f64>> = a.iter().map(|x| x.as_num()).collect();
            nums.and_then(|n| {
                if n[2] > 0.0 && n[3] > 0.0 && n[2] <= 1e6 && n[3] <= 1e6 {
                    Some([
                        n[0].round() as i32,
                        n[1].round() as i32,
                        n[2].round() as i32,
                        n[3].round() as i32,
                    ])
                } else {
                    None
                }
            })
        }
        _ => None,
    };
    Some(PrintMeta {
        filename: s("filename"),
        factory: s("factory").unwrap_or_default(),
        breed: s("breed").unwrap_or_default(),
        light: s("light").unwrap_or_default(),
        craft: s("craft").unwrap_or_default(),
        head: s("head").unwrap_or_default(),
        copies: s("copies").unwrap_or_default(),
        style_no: s("style_no").unwrap_or_default(),
        codes,
        paper: n("paper").filter(|x| *x >= 0.0).map(|x| x as usize),
        paper_w: n("paper_w").map(|x| x as f32),
        paper_h: n("paper_h").map(|x| x as f32),
        margin: n("margin").map(|x| x as f32),
        fit: match get(o, "fit") {
            Some(Val::Bool(b)) => Some(*b),
            _ => None,
        },
        print_box,
    })
}

pub fn save(jch: &Path, m: &PrintMeta) -> std::io::Result<()> {
    std::fs::write(sidecar_path(jch), to_json(m))
}

fn opt_num(v: Option<f64>) -> String {
    match v {
        Some(x) if x.is_finite() => format!("{x}"),
        _ => "null".to_owned(),
    }
}

pub fn to_json(m: &PrintMeta) -> String {
    let mut s = String::new();
    s.push_str("{\n");
    s.push_str("  \"v\": 1,\n");
    match &m.filename {
        Some(f) => {
            let _ = writeln!(s, "  \"filename\": {},", quote(f));
        }
        None => s.push_str("  \"filename\": null,\n"),
    }
    let _ = writeln!(s, "  \"factory\": {},", quote(&m.factory));
    let _ = writeln!(s, "  \"breed\": {},", quote(&m.breed));
    let _ = writeln!(s, "  \"light\": {},", quote(&m.light));
    let _ = writeln!(s, "  \"craft\": {},", quote(&m.craft));
    let _ = writeln!(s, "  \"head\": {},", quote(&m.head));
    let _ = writeln!(s, "  \"copies\": {},", quote(&m.copies));
    let _ = writeln!(s, "  \"style_no\": {},", quote(&m.style_no));
    let codes: Vec<String> = m.codes.iter().map(|c| quote(c)).collect();
    let _ = writeln!(s, "  \"codes\": [{}],", codes.join(", "));
    let _ = writeln!(s, "  \"paper\": {},", opt_num(m.paper.map(|x| x as f64)));
    let _ = writeln!(s, "  \"paper_w\": {},", opt_num(m.paper_w.map(|x| x as f64)));
    let _ = writeln!(s, "  \"paper_h\": {},", opt_num(m.paper_h.map(|x| x as f64)));
    let _ = writeln!(s, "  \"margin\": {},", opt_num(m.margin.map(|x| x as f64)));
    let _ = writeln!(
        s,
        "  \"fit\": {},",
        match m.fit {
            Some(true) => "true",
            Some(false) => "false",
            None => "null",
        }
    );
    match m.print_box {
        Some([x, y, w, h]) => {
            let _ = writeln!(s, "  \"print_box\": [{x}, {y}, {w}, {h}]");
        }
        None => s.push_str("  \"print_box\": null\n"),
    }
    s.push_str("}\n");
    s
}

fn quote(t: &str) -> String {
    let mut o = String::with_capacity(t.len() + 2);
    o.push('"');
    for c in t.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(o, "\\u{:04x}", c as u32);
            }
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

// ───────────────────────── 极简 JSON 解析 ─────────────────────────

#[derive(Debug, Clone, PartialEq)]
enum Val {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Val>),
    Obj(Vec<(String, Val)>),
}

impl Val {
    fn as_str(&self) -> Option<&str> {
        match self {
            Val::Str(s) => Some(s),
            _ => None,
        }
    }

    fn as_num(&self) -> Option<f64> {
        match self {
            Val::Num(n) => Some(*n),
            _ => None,
        }
    }
}

fn get<'a>(o: &'a [(String, Val)], k: &str) -> Option<&'a Val> {
    o.iter().find(|(a, _)| a == k).map(|(_, v)| v)
}

fn parse(text: &str) -> Option<Val> {
    let mut p = P {
        b: text.as_bytes(),
        i: 0,
    };
    p.ws();
    let v = p.value()?;
    p.ws();
    // 顶层对象之后不能有多余内容
    if p.i == p.b.len() {
        Some(v)
    } else {
        None
    }
}

struct P<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> P<'a> {
    fn ws(&mut self) {
        while let Some(&c) = self.b.get(self.i) {
            if matches!(c, b' ' | b'\n' | b'\r' | b'\t') {
                self.i += 1;
            } else {
                break;
            }
        }
    }

    fn peek(&self) -> Option<u8> {
        self.b.get(self.i).copied()
    }

    fn value(&mut self) -> Option<Val> {
        self.ws();
        match self.peek()? {
            b'{' => self.object(),
            b'[' => self.array(),
            b'"' => Some(Val::Str(self.string()?)),
            b't' => {
                self.lit(b"true")?;
                Some(Val::Bool(true))
            }
            b'f' => {
                self.lit(b"false")?;
                Some(Val::Bool(false))
            }
            b'n' => {
                self.lit(b"null")?;
                Some(Val::Null)
            }
            _ => self.number(),
        }
    }

    fn lit(&mut self, w: &[u8]) -> Option<()> {
        if self.b.get(self.i..self.i + w.len())? == w {
            self.i += w.len();
            Some(())
        } else {
            None
        }
    }

    fn number(&mut self) -> Option<Val> {
        let start = self.i;
        while let Some(&c) = self.b.get(self.i) {
            if c.is_ascii_digit() || matches!(c, b'-' | b'+' | b'.' | b'e' | b'E') {
                self.i += 1;
            } else {
                break;
            }
        }
        if self.i == start {
            return None;
        }
        let s = std::str::from_utf8(&self.b[start..self.i]).ok()?;
        s.parse::<f64>().ok().filter(|v| v.is_finite()).map(Val::Num)
    }

    fn string(&mut self) -> Option<String> {
        if self.peek()? != b'"' {
            return None;
        }
        self.i += 1;
        let mut out = String::new();
        let mut start = self.i;
        loop {
            let c = self.peek()?;
            match c {
                b'"' => {
                    out.push_str(std::str::from_utf8(&self.b[start..self.i]).ok()?);
                    self.i += 1;
                    return Some(out);
                }
                b'\\' => {
                    out.push_str(std::str::from_utf8(&self.b[start..self.i]).ok()?);
                    self.i += 1;
                    let e = self.peek()?;
                    self.i += 1;
                    match e {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let cp = self.hex4()?;
                            let ch = if (0xD800..0xDC00).contains(&cp) {
                                // 代理对：必须是 \uXXXX 形式的高位+低位
                                if self.peek()? != b'\\' || self.b.get(self.i + 1) != Some(&b'u') {
                                    return None;
                                }
                                self.i += 2;
                                let lo = self.hex4()?;
                                if !(0xDC00..0xE000).contains(&lo) {
                                    return None;
                                }
                                char::from_u32(0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00))?
                            } else {
                                char::from_u32(cp)?
                            };
                            out.push(ch);
                        }
                        _ => return None,
                    }
                    start = self.i;
                }
                0..=0x1F => return None,
                _ => self.i += 1,
            }
        }
    }

    fn hex4(&mut self) -> Option<u32> {
        let s = std::str::from_utf8(self.b.get(self.i..self.i + 4)?).ok()?;
        let v = u32::from_str_radix(s, 16).ok()?;
        self.i += 4;
        Some(v)
    }

    fn object(&mut self) -> Option<Val> {
        self.i += 1; // '{'
        let mut out = Vec::new();
        self.ws();
        if self.peek()? == b'}' {
            self.i += 1;
            return Some(Val::Obj(out));
        }
        loop {
            self.ws();
            let k = self.string()?;
            self.ws();
            if self.peek()? != b':' {
                return None;
            }
            self.i += 1;
            let v = self.value()?;
            out.push((k, v));
            self.ws();
            match self.peek()? {
                b',' => {
                    self.i += 1;
                }
                b'}' => {
                    self.i += 1;
                    return Some(Val::Obj(out));
                }
                _ => return None,
            }
        }
    }

    fn array(&mut self) -> Option<Val> {
        self.i += 1; // '['
        let mut out = Vec::new();
        self.ws();
        if self.peek()? == b']' {
            self.i += 1;
            return Some(Val::Arr(out));
        }
        loop {
            let v = self.value()?;
            out.push(v);
            self.ws();
            match self.peek()? {
                b',' => {
                    self.i += 1;
                }
                b']' => {
                    self.i += 1;
                    return Some(Val::Arr(out));
                }
                _ => return None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PrintMeta {
        PrintMeta {
            filename: Some("dr261204冬荣小片".into()),
            factory: "绍兴冬荣印染厂".into(),
            breed: "75D涤纶 氨纶".into(),
            light: "D65".into(),
            craft: "数码直喷".into(),
            head: "绍兴冬荣纺织品有限公司".into(),
            copies: "2".into(),
            style_no: "DR-261204-1".into(),
            codes: vec![
                "PANTONE 19-4052 TCX".into(),
                String::new(),
                "含\"引号\"\\反斜杠\n换行".into(),
            ],
            paper: Some(1),
            paper_w: Some(210.0),
            paper_h: Some(297.0),
            margin: Some(4.0),
            fit: Some(true),
            print_box: Some([100, 200, 1200, 1200]),
        }
    }

    #[test]
    fn json_roundtrip() {
        let m = sample();
        let text = to_json(&m);
        let v = parse(&text).expect("parse");
        let Val::Obj(o) = &v else { panic!("not object") };
        // 直接复用 load 的字段提取逻辑：写临时侧车文件验证
        let dir = std::env::temp_dir().join("jchprint-test");
        std::fs::create_dir_all(&dir).unwrap();
        let jch = dir.join("样本.JCH");
        save(&jch, &m).unwrap();
        let back = load(&jch).unwrap();
        assert_eq!(back, m);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(get(o, "filename").is_some());
    }

    #[test]
    fn empty_saves_as_null_and_restores() {
        let mut m = sample();
        m.filename = None;
        m.codes = Vec::new();
        m.print_box = None;
        m.paper = None;
        m.fit = None;
        let text = to_json(&m);
        let Val::Obj(o) = parse(&text).unwrap() else { panic!() };
        assert!(matches!(get(&o, "filename"), Some(Val::Null)));
        assert!(matches!(get(&o, "print_box"), Some(Val::Null)));
        // 手改过的乱值不应让 load 崩
        assert!(parse("{\"a\": ").is_none());
        assert!(parse("not json").is_none());
        assert!(parse("[1,2,3]").is_some());
    }

    #[test]
    fn unicode_escape_parses() {
        let v = parse(r#"{"k":"\u4e2d\u6587 \ud83d\ude00"}"#).unwrap();
        let Val::Obj(o) = v else { panic!() };
        assert_eq!(get(&o, "k").and_then(|x| x.as_str()), Some("中文 😀"));    }
}
