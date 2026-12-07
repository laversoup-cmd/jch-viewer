//! 找一份能写中文的系统字体，给 PDF 后端用。
//!
//! 优先用程序目录下的 `fonts/`（跟包带走的那份），再退到系统字体。
//! `.ttc` 是字体集合，要逐个 face 试，能解析且认得出「布」字才算数。

use ab_glyph::{Font, FontVec};

/// 候选：`(路径, 是否 ttc)`。
fn candidates() -> Vec<(std::path::PathBuf, bool)> {
    let mut v: Vec<(std::path::PathBuf, bool)> = Vec::new();

    // ① 程序目录 / 当前目录下的 fonts/
    for base in [std::env::current_exe().ok(), std::env::current_dir().ok()]
        .into_iter()
        .flatten()
    {
        let dir = base.parent().unwrap_or(&base).join("fonts");
        for name in [
            "Deng.ttf",
            "msyh.ttc",
            "simhei.ttf",
            "simsun.ttc",
            "NotoSansSC-Regular.otf",
            "NotoSansCJKsc-Regular.otf",
            "SourceHanSansSC-Regular.otf",
        ] {
            let p = dir.join(name);
            let ttc = name.ends_with(".ttc");
            v.push((p, ttc));
        }
    }

    #[cfg(windows)]
    {
        let win = std::path::PathBuf::from(r"C:\Windows\Fonts");
        for (name, ttc) in [
            ("Deng.ttf", false),
            ("msyh.ttc", true),
            ("msyh.ttf", false),
            ("simhei.ttf", false),
            ("simkai.ttf", false),
            ("simfang.ttf", false),
            ("simsun.ttc", true),
        ] {
            v.push((win.join(name), ttc));
        }
    }

    #[cfg(target_os = "macos")]
    {
        // Catalina 起很多字体挪到了 Supplemental，两处都要试。
        // PingFang 是 CFF 轮廓（三次曲线），pdf.rs 已经支持 Cubic。
        let names: [(&str, bool); 6] = [
            ("PingFang.ttc", true),
            ("Hiragino Sans GB.ttc", true),
            ("STHeiti Light.ttc", true),
            ("STHeiti Medium.ttc", true),
            ("Songti.ttc", true),
            ("Arial Unicode.ttf", false),
        ];
        for dir in ["/System/Library/Fonts", "/System/Library/Fonts/Supplemental"] {
            for (name, ttc) in names {
                v.push((std::path::PathBuf::from(dir).join(name), ttc));
            }
        }
        v.push((
            std::path::PathBuf::from("/Library/Fonts/Arial Unicode.ttf"),
            false,
        ));
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        for name in [
            "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/noto/NotoSansCJK-Regular.ttc",
            "/usr/share/fonts/truetype/wqy/wqy-zenhei.ttc",
        ] {
            v.push((std::path::PathBuf::from(name), true));
        }
    }

    v
}

/// 能认出这个字的 face 才算可用。
fn usable(bytes: &[u8], idx: u32) -> bool {
    match FontVec::try_from_vec_and_index(bytes.to_vec(), idx) {
        Ok(f) => f.glyph_id('布').0 != 0 && f.glyph_id('配').0 != 0,
        Err(_) => false,
    }
}

/// 返回 `(字体字节, face 索引)`。
pub fn system_cjk_font() -> Option<(Vec<u8>, u32)> {
    for (path, ttc) in candidates() {
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        if !ttc {
            if usable(&bytes, 0) {
                return Some((bytes, 0));
            }
            continue;
        }
        // .ttc：挨个 face 试（一般不超过 12 个）
        for idx in 0..12u32 {
            if usable(&bytes, idx) {
                return Some((bytes, idx));
            }
        }
    }
    None
}
