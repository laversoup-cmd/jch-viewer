//! 套色调色板。
//!
//! JCH 文件里**不存颜色**：每个通道只是一张 1 位网版（有墨 / 无墨），
//! 到底印什么颜色由外部色卡决定。所以调色板必须外挂：
//!
//! - 侧车文件 `<名字>.JCH.jchpal`（纯文本，UTF-8）：打开文件时自动读取；
//! - 内置几套实测预设，供快速套用；
//! - 界面上可逐版取色，改完即存侧车。
//!
//! **套色号与通道序相反**（实测 dr261104 / dr261103 两个文件，EX9000 中
//! 第 4 套色的显示色正好落在文件第 0 通道）：`套色号 = 通道数 - 通道序号`。

use std::path::{Path, PathBuf};

/// 一套配色：按**通道序号**排列的 RGB。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Palette {
    pub colors: Vec<[u8; 3]>,
    /// 来源说明（预设名 / 文件名），仅用于界面提示。
    pub source: String,
}

/// 通道序号 → 套色号（1 起）。
#[inline]
pub fn plate_no(channel: usize, channels: usize) -> usize {
    channels.saturating_sub(channel)
}

/// 套色号（1 起）→ 通道序号。
#[inline]
pub fn channel_of(plate: usize, channels: usize) -> usize {
    channels.saturating_sub(plate)
}

impl Palette {
    /// 按通道数生成一套可区分的伪彩色（真实色值未知时使用）。
    pub fn pseudo(channels: usize) -> Self {
        // 先按“套色号 1..N”给颜色，再反序落到通道上，保证界面上
        // 第 1 套色显示为深色、越大越浅，符合印花行业的套色习惯。
        let mut colors = Vec::with_capacity(channels);
        for ch in 0..channels {
            let plate = plate_no(ch, channels);
            colors.push(ramp_color(plate, channels));
        }
        Self {
            colors,
            source: "伪彩（未设色卡）".to_owned(),
        }
    }

    pub fn len(&self) -> usize {
        self.colors.len()
    }

    /// 用**文件内嵌**的套色颜色建配色（`Jch::colors`，按通道序）。
    ///
    /// 只要有一个通道读不到就返回 `None`，让调用方退到侧车/伪彩，
    /// 避免出现「一半真色一半乱色」的界面。
    pub fn from_file(colors: &[Option<[u8; 3]>]) -> Option<Self> {
        if colors.is_empty() {
            return None;
        }
        let mut out = Vec::with_capacity(colors.len());
        for c in colors {
            out.push((*c)?);
        }
        Some(Self {
            colors: out,
            source: "文件内嵌".to_owned(),
        })
    }

    pub fn is_empty(&self) -> bool {
        self.colors.is_empty()
    }

    /// 取第 `ch` 个通道的颜色；不足时按套色号补伪彩。
    pub fn color(&self, ch: usize) -> [u8; 3] {
        match self.colors.get(ch) {
            Some(c) => *c,
            None => ramp_color(plate_no(ch, ch + 1), ch + 1),
        }
    }

    /// 调整到指定通道数：保留已有颜色，补齐新通道。
    pub fn resize(&mut self, channels: usize) {
        if self.colors.len() == channels {
            return;
        }
        let mut next = Self::pseudo(channels);
        for ch in 0..channels.min(self.colors.len()) {
            next.colors[ch] = self.colors[ch];
        }
        if self.colors.len() < channels {
            // 新增的通道：保留伪彩
        }
        self.colors = next.colors;
    }

    pub fn set(&mut self, ch: usize, rgb: [u8; 3]) {
        if ch < self.colors.len() {
            self.colors[ch] = rgb;
            self.source = "手工设定".to_owned();
        }
    }
}

/// 按套色号给一个“由深到浅”的默认色。
fn ramp_color(plate: usize, channels: usize) -> [u8; 3] {
    const BASE: [[u8; 3]; 8] = [
        [60, 30, 20],   // 1 最深
        [120, 60, 40],
        [160, 60, 60],
        [180, 120, 60],
        [150, 150, 80],
        [90, 120, 90],
        [70, 90, 130],
        [110, 110, 110],
    ];
    let n = channels.max(1);
    let idx = if n <= 1 {
        0
    } else {
        ((plate.saturating_sub(1)) * (BASE.len() - 1)) / (n - 1).max(1)
    };
    BASE[idx.min(BASE.len() - 1)]
}

/// 实测预设：从 EX9000 界面色条采样的真实配色。
pub struct Preset {
    pub name: &'static str,
    /// 按**套色号 1..N** 排列
    pub plates: &'static [[u8; 3]],
}

pub const PRESETS: &[Preset] = &[
    Preset {
        name: "玫瑰四色（dr261104）",
        // 1 深红 / 2 大红 / 3 深橄榄 / 4 橄榄
        plates: &[
            [96, 24, 40],
            [160, 8, 48],
            [104, 104, 64],
            [136, 136, 80],
        ],
    },
    Preset {
        name: "棕调四色（dr261103）",
        // 1 深褐 / 2 中褐 / 3 浅褐 / 4 驼
        plates: &[
            [69, 41, 0],
            [127, 77, 49],
            [159, 103, 60],
            [175, 124, 91],
        ],
    },
];

impl Palette {
    /// 用预设生成（预设按套色号排列，内部转成通道序）。
    pub fn from_preset(p: &Preset, channels: usize) -> Self {
        let mut colors = Vec::with_capacity(channels);
        for ch in 0..channels {
            let plate = plate_no(ch, channels);
            let rgb = p
                .plates
                .get(plate.saturating_sub(1))
                .copied()
                .unwrap_or([128, 128, 128]);
            colors.push(rgb);
        }
        Self {
            colors,
            source: p.name.to_owned(),
        }
    }
}

/// 侧车文件路径：`xxx.JCH` → `xxx.JCH.jchpal`
pub fn sidecar_path(jch: &Path) -> PathBuf {
    let mut s = jch.as_os_str().to_owned();
    s.push(".jchpal");
    PathBuf::from(s)
}

impl Palette {
    /// 纯文本格式（便于手改）：
    ///
    /// ```text
    /// # 套色板 v1
    /// source=玫瑰四色
    /// 4 96,24,40 ;通道0=套色4
    /// 3 ...（省略，按通道序逐行）
    /// ```
    pub fn to_text(&self) -> String {
        let mut out = String::from("# jchpal v1\n");
        out.push_str(&format!("source={}\n", self.source));
        out.push_str(&format!("channels={}\n", self.colors.len()));
        for (ch, c) in self.colors.iter().enumerate() {
            out.push_str(&format!(
                "ch{}={},{},{}  #套色{}\n",
                ch,
                c[0],
                c[1],
                c[2],
                plate_no(ch, self.colors.len())
            ));
        }
        out
    }

    pub fn parse(text: &str) -> Option<Self> {
        let mut colors: Vec<Option<[u8; 3]>> = Vec::new();
        let mut source = String::from("侧车文件");
        let mut n = 0usize;
        for line in text.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if let Some(v) = line.strip_prefix("source=") {
                source = v.trim().to_owned();
                continue;
            }
            if let Some(v) = line.strip_prefix("channels=") {
                n = v.trim().parse().unwrap_or(0);
                colors.resize(n, None);
                continue;
            }
            if let Some(rest) = line.strip_prefix("ch") {
                let Some((idx, val)) = rest.split_once('=') else {
                    continue;
                };
                let Ok(idx) = idx.trim().parse::<usize>() else {
                    continue;
                };
                let val = val.split('#').next().unwrap_or(val);
                let parts: Vec<&str> = val.split(',').collect();
                if parts.len() != 3 {
                    continue;
                }
                let Ok(r) = parts[0].trim().parse::<u8>() else {
                    continue;
                };
                let Ok(g) = parts[1].trim().parse::<u8>() else {
                    continue;
                };
                let Ok(b) = parts[2].trim().parse::<u8>() else {
                    continue;
                };
                if colors.len() <= idx {
                    colors.resize(idx + 1, None);
                }
                colors[idx] = Some([r, g, b]);
            }
        }
        if colors.is_empty() {
            return None;
        }
        let colors: Vec<[u8; 3]> = colors
            .into_iter()
            .enumerate()
            .map(|(i, c)| c.unwrap_or_else(|| ramp_color(i + 1, n.max(1))))
            .collect();
        Some(Self { colors, source })
    }

    /// 读取侧车；不存在或解析失败返回 `None`。
    pub fn load_for(jch: &Path) -> Option<Self> {
        let p = sidecar_path(jch);
        let text = std::fs::read_to_string(p).ok()?;
        Self::parse(&text)
    }

    pub fn save_for(&self, jch: &Path) -> std::io::Result<()> {
        std::fs::write(sidecar_path(jch), self.to_text())
    }
}

/// 十六进制表示，便于界面显示。
pub fn hex(rgb: [u8; 3]) -> String {
    format!("#{:02X}{:02X}{:02X}", rgb[0], rgb[1], rgb[2])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbering_is_reversed() {
        assert_eq!(plate_no(0, 4), 4);
        assert_eq!(plate_no(3, 4), 1);
        assert_eq!(channel_of(4, 4), 0);
        assert_eq!(plate_no(0, 1), 1);
    }

    #[test]
    fn preset_lands_on_reversed_channels() {
        let p = Palette::from_preset(&PRESETS[0], 4);
        // 通道 0 = 套色 4 = 橄榄
        assert_eq!(p.color(0), [136, 136, 80]);
        // 通道 3 = 套色 1 = 深红
        assert_eq!(p.color(3), [96, 24, 40]);
    }

    #[test]
    fn text_roundtrip() {
        let p = Palette::from_preset(&PRESETS[1], 4);
        let back = Palette::parse(&p.to_text()).expect("parse");
        assert_eq!(back.colors, p.colors);
    }
}
