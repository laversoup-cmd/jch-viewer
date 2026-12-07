//! macOS 后端：把排好的 PDF 交给 CUPS 直接打印（`/usr/bin/lp`）。
//!
//! 为什么不走 GDI 那套：mac 没有 GDI，打印链路本来就是 PDF/PostScript，
//! `lp` 就是系统自带的 CUPS 客户端，交给它等于直接进打印队列，点一下就出纸。
//!
//! 后续要「系统打印对话框（选份数/页码范围）」时，把 `print_pdf` 换成
//! `NSPrintOperation` 即可 —— 排版和 PDF 生成都不用动。

use std::process::Command;

/// 列出本机打印机名（`lpstat -p`）。
pub fn list_printers() -> Vec<String> {
    let Ok(out) = Command::new("/usr/bin/lpstat").arg("-p").output() else {
        return Vec::new();
    };
    let text = String::from_utf8_lossy(&out.stdout);
    text.lines()
        .filter_map(|l| {
            // 格式：printer HP_LaserJet is idle.  enabled since ...
            let l = l.trim();
            l.strip_prefix("printer ")
                .and_then(|r| r.split_whitespace().next())
                .map(|s| s.to_owned())
        })
        .collect()
}

/// 把 PDF 直接送进打印队列。`printer` 为空则用系统默认打印机。
pub fn print_pdf(pdf: &[u8], job: &str, printer: Option<&str>) -> Result<String, String> {
    let mut path = std::env::temp_dir();
    path.push(format!("jch_print_{}.pdf", std::process::id()));
    std::fs::write(&path, pdf).map_err(|e| format!("写临时 PDF 失败：{e}"))?;

    let mut cmd = Command::new("/usr/bin/lp");
    cmd.arg("-o").arg("media=A4");
    cmd.arg("-t").arg(job);
    if let Some(p) = printer {
        if !p.trim().is_empty() {
            cmd.arg("-d").arg(p);
        }
    }
    cmd.arg(&path);

    let out = cmd.output().map_err(|e| format!("调用 lp 失败：{e}"))?;
    let _ = std::fs::remove_file(&path);
    if out.status.success() {
        let msg = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        Ok(if msg.is_empty() {
            "已送入打印队列".to_owned()
        } else {
            msg
        })
    } else {
        Err(String::from_utf8_lossy(&out.stderr).trim().to_owned())
    }
}
